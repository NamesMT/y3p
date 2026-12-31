//! The vault file (sections 3, 5 and 6 of the format): a header that anyone can
//! read, and the contents, padded and encrypted.

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::crypto::{
    Derived, FORMAT_VERSION, LABEL_PREFIX, TAG_BYTES, VaultKey, derive, open, seal_in_place,
};
use crate::limits::{MAX_LOCAL_FILE_BYTES, MAX_SLOTS_READ_BYTES};
use crate::slots::{random_salt_and_nonce, take};
use crate::{DeviceId, Env, Error, Slots, VaultId};

const MAGIC: &[u8; 4] = b"Y3PV";

/// The object type of a vault file, the only one there is.
const VAULT_FILE: u8 = 1;

/// The header up to the slots.
const FIXED_BYTES: usize = 101;

/// The length of the contents, at the start of the plain body.
const LENGTH_BYTES: usize = 4;

/// The plain body is one or more of these.
const BLOCK_BYTES: usize = 32 * 1024;

fn block_bytes() -> usize {
    #[cfg(feature = "test-tools")]
    return crate::test_tools::block_bytes(BLOCK_BYTES);
    #[cfg(not(feature = "test-tools"))]
    BLOCK_BYTES
}

/// What the writer of a file decides about its header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewHeader {
    pub min_reader: u16,
    pub vault: VaultId,
    pub device: DeviceId,
    pub sequence: u64,
    pub slots: Slots,
}

/// Everything before the encrypted body. Until the body has been opened, all of
/// it is hostile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    /// What a value above 1 means is up to the caller (section 8 of the format).
    pub min_reader: u16,
    pub vault: VaultId,
    pub device: DeviceId,
    pub sequence: u64,
    pub slots: Slots,
    salt: [u8; 32],
    nonce: [u8; 24],
    /// In bytes, with the slots.
    length: usize,
}

impl Header {
    /// Step 11 of reading a file. Apart from [`open_file`], so that a file in the
    /// wrong place can be refused before its slots are tried.
    pub(crate) fn check_place(&self, expect: Option<(VaultId, DeviceId)>) -> Result<(), Error> {
        if expect.is_some_and(|place| place != (self.vault, self.device)) {
            return Err(Error::WrongPlace);
        }
        Ok(())
    }
}

/// Whether this starts like a vault file of any version.
pub(crate) fn has_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

/// Steps 1 to 10 of reading a file. They need no key, so the result can be
/// forged: use it only to look for the vault key, until [`open_file`] succeeds.
/// The order of the checks is part of the format.
pub fn read_header(bytes: &[u8]) -> Result<Header, Error> {
    if bytes.len() > MAX_LOCAL_FILE_BYTES {
        return Err(Error::TooLarge);
    }
    // Compares only the bytes that are there.
    if bytes.iter().zip(MAGIC).any(|(byte, magic)| byte != magic) {
        return Err(Error::UnknownFormat);
    }
    let mut rest = bytes.get(MAGIC.len()..).ok_or(Error::Damaged)?;
    if u16::from_be_bytes(*take(&mut rest)?) != FORMAT_VERSION {
        return Err(Error::UnknownFormat);
    }
    if *take(&mut rest)? != [VAULT_FILE] {
        return Err(Error::NeedsNewerVersion);
    }

    let vault = VaultId(*take(&mut rest)?);
    let device = DeviceId(*take(&mut rest)?);
    let sequence = u64::from_be_bytes(*take(&mut rest)?);
    let min_reader = u16::from_be_bytes(*take(&mut rest)?);
    let salt = *take(&mut rest)?;
    let nonce = *take(&mut rest)?;
    let slots_length = u32::from_be_bytes(*take(&mut rest)?);
    if sequence == 0 || min_reader == 0 {
        return Err(Error::Damaged);
    }
    let slots_length = usize::try_from(slots_length)
        .ok()
        .filter(|length| *length <= MAX_SLOTS_READ_BYTES)
        .ok_or(Error::TooLarge)?;
    let (slots, body) = rest.split_at_checked(slots_length).ok_or(Error::Damaged)?;
    let whole_blocks = body
        .len()
        .checked_sub(TAG_BYTES)
        .is_some_and(|plain| plain >= block_bytes() && plain.is_multiple_of(block_bytes()));
    if !whole_blocks {
        return Err(Error::Damaged);
    }
    Ok(Header {
        min_reader,
        vault,
        device,
        sequence,
        slots: Slots::from_bytes(slots)?,
        salt,
        nonce,
        length: FIXED_BYTES.saturating_add(slots_length),
    })
}

/// Steps 4 and 5 of writing a file. `body` is the encoded contents.
///
/// The caller does the rest of section 5 of the format: refusing with
/// `ReadOnly`, choosing the next sequence, and reading the result back before it
/// replaces the saved vault.
///
/// Sequence 0, minimum reader version 0, and slots without a password or
/// recovery slot give `InvalidValue`, because a reader would refuse them. Slots
/// over 256 KiB or a file over 16 MiB give `TooLarge`.
///
/// Takes random bytes in this order: file salt (32), nonce (24).
pub fn seal_file(
    env: &mut dyn Env,
    header: &NewHeader,
    key: &VaultKey,
    body: &[u8],
) -> Result<Vec<u8>, Error> {
    let NewHeader {
        min_reader,
        vault,
        device,
        sequence,
        slots,
    } = header;
    let has_slots = slots.password().is_some() && slots.recovery().is_some();
    if *sequence == 0 || *min_reader == 0 || !has_slots {
        return Err(Error::InvalidValue);
    }

    // Before copying the slots: merging does not limit their size.
    let length = file_length(slots, body.len())?;
    let tag_at = length.saturating_sub(TAG_BYTES);
    let slots = slots.to_bytes();
    let slots_length = u32::try_from(slots.len()).map_err(|_| Error::TooLarge)?;
    let body_length = u32::try_from(body.len()).map_err(|_| Error::TooLarge)?;
    let header_length = FIXED_BYTES.saturating_add(slots.len());

    let (salt, nonce) = random_salt_and_nonce(env)?;
    // Encrypted in place, so there is no other copy of the plain body. Cleared
    // if that fails.
    let mut file = Zeroizing::new(Vec::new());
    file.try_reserve_exact(length)
        .map_err(|_| Error::OutOfMemory)?;
    for part in [
        &MAGIC[..],
        &FORMAT_VERSION.to_be_bytes(),
        &[VAULT_FILE],
        &vault.0,
        &device.0,
        &sequence.to_be_bytes(),
        &min_reader.to_be_bytes(),
        &salt,
        &nonce,
        &slots_length.to_be_bytes(),
        &slots,
        &body_length.to_be_bytes(),
        body,
    ] {
        file.extend_from_slice(part);
    }
    file.resize(tag_at, 0);

    let key = body_key(key, &salt, &body_info(*vault, *device, *sequence));
    let (header, plain) = file
        .split_at_mut_checked(header_length)
        .ok_or(Error::TooLarge)?;
    let tag = seal_in_place(&key, &nonce, header, plain)?;
    file.extend_from_slice(&tag);
    Ok(std::mem::take(&mut *file))
}

/// The length of a file with these slots and this many bytes of contents.
/// `TooLarge` for slots over 256 KiB or a file over 16 MiB.
pub(crate) fn file_length(slots: &Slots, body: usize) -> Result<usize, Error> {
    let slots = Some(slots.length()).filter(|length| *length <= MAX_SLOTS_READ_BYTES);
    slots
        .and_then(|slots| plain_length(body)?.checked_add(slots))
        .and_then(|length| length.checked_add(FIXED_BYTES)?.checked_add(TAG_BYTES))
        .filter(|length| *length <= MAX_LOCAL_FILE_BYTES)
        .ok_or(Error::TooLarge)
}

/// Steps 1 to 14 of reading a file, for a vault key that the client holds. Gives
/// the header, which is now genuine, and the encoded contents.
///
/// `expect` is where the client found the file. Another vault or device id gives
/// `WrongPlace`. A backup that the user picks has no expected place.
pub fn open_file(
    bytes: &[u8],
    key: &VaultKey,
    expect: Option<(VaultId, DeviceId)>,
) -> Result<(Header, Zeroizing<Vec<u8>>), Error> {
    let header = read_header(bytes)?;
    header.check_place(expect)?;
    let body = open_body(bytes, &header, key)?;
    Ok((header, body))
}

/// Steps 13 and 14, for the header that [`read_header`] gave for the same bytes.
/// Apart from [`open_file`], so that several keys can be tried on one file
/// without reading its header again.
pub(crate) fn open_body(
    bytes: &[u8],
    header: &Header,
    key: &VaultKey,
) -> Result<Zeroizing<Vec<u8>>, Error> {
    let (aad, sealed) = bytes
        .split_at_checked(header.length)
        .ok_or(Error::Damaged)?;
    let info = body_info(header.vault, header.device, header.sequence);
    let key = body_key(key, &header.salt, &info);
    let mut plain = open(&key, &header.nonce, aad, sealed)?;

    let (length, rest) = plain.split_first_chunk().ok_or(Error::Damaged)?;
    let length = usize::try_from(u32::from_be_bytes(*length)).map_err(|_| Error::Damaged)?;
    if plain_length(length) != Some(plain.len()) {
        return Err(Error::Damaged);
    }
    let padding = rest.get(length..).ok_or(Error::Damaged)?;
    if padding.iter().any(|byte| *byte != 0) {
        return Err(Error::Damaged);
    }
    // Moved to the front: another buffer would be a second copy.
    plain.drain(..LENGTH_BYTES);
    plain.truncate(length);
    Ok(plain)
}

/// SHA-256 of a whole file.
pub fn fingerprint(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// The first 8 bytes of a fingerprint.
pub(crate) fn short(fingerprint: &[u8; 32]) -> [u8; 8] {
    let [a, b, c, d, e, f, g, h, ..] = *fingerprint;
    [a, b, c, d, e, f, g, h]
}

/// The length of a plain body with this many bytes of contents, or `None` if it
/// is too much to count.
fn plain_length(contents: usize) -> Option<usize> {
    contents
        .checked_add(LENGTH_BYTES)?
        .checked_next_multiple_of(block_bytes())
}

fn body_info(vault: VaultId, device: DeviceId, sequence: u64) -> Vec<u8> {
    [
        LABEL_PREFIX,
        b"file",
        &vault.0,
        &device.0,
        &sequence.to_be_bytes(),
    ]
    .concat()
}

fn body_key(key: &VaultKey, salt: &[u8; 32], info: &[u8]) -> Derived {
    derive(&[key.as_bytes()], salt, &[info])
}

#[cfg(test)]
mod tests {
    use super::{
        Header, NewHeader, body_info, body_key, fingerprint, open_file, read_header, seal_file,
    };
    use crate::crypto::{VaultKey, open, seal};
    use crate::testing::{
        BODY, Bytes, PASSWORD_SLOT, RECOVERY_SLOT, example_slots, hex, up, with_lock,
    };
    use crate::{DeviceId, Error, Slots, VaultId};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const BLOCK: usize = 32_768;
    const MIB: usize = 1024 * 1024;

    // The worked example in section 12 of the format.
    const START: &str = "
        59335056000201000102030405060708090a0b0c0d0e0fa1a2a3a4a5a6a7a800
        000000000000010001c0c1c2c3c4c5c6c7c8c9cacbcccdcecfd0d1d2d3d4d5d6
        d7d8d9dadbdcdddedfe0e1e2e3e4e5e6e7e8e9eaebecedeeeff0f1f2f3f4f5f6
        f7000001ab";
    const INFO: &str =
        "7933702f312f66696c65000102030405060708090a0b0c0d0e0fa1a2a3a4a5a6a7a80000000000000001";
    const KEY: &str = "9d48a07f73f485786ba115d20b3f6925c60eec5ceeff982de46b1534b43a6740";

    /// The header of the example, slots included.
    const HEADER_BYTES: usize = 101 + 427;

    fn vault() -> VaultId {
        VaultId(up(0, 16).try_into().unwrap())
    }

    fn device() -> DeviceId {
        DeviceId(up(0xa1, 8).try_into().unwrap())
    }

    fn key() -> VaultKey {
        VaultKey::from_bytes(&up(0x20, 32)).unwrap()
    }

    fn other_key() -> VaultKey {
        VaultKey::from_bytes(&[7; 32]).unwrap()
    }

    fn new_header(slots: Slots) -> NewHeader {
        NewHeader {
            min_reader: 1,
            vault: vault(),
            device: device(),
            sequence: 1,
            slots,
        }
    }

    /// The random bytes of the example: file salt, nonce.
    fn example_random() -> Bytes {
        Bytes([up(0xc0, 32), up(0xe0, 24)].concat())
    }

    fn sealed(slots: Slots, body: &[u8]) -> Result<Vec<u8>, Error> {
        seal_file(&mut example_random(), &new_header(slots), &key(), body)
    }

    fn example() -> Vec<u8> {
        sealed(example_slots(), &hex(BODY)).unwrap()
    }

    /// The example's header with any plain body, encrypted with the right key.
    fn with_plain(plain: &[u8]) -> Vec<u8> {
        let mut file = example();
        file.truncate(HEADER_BYTES);
        let key = hex(KEY).try_into().unwrap();
        let nonce = up(0xe0, 24).try_into().unwrap();
        let body = seal(&key, &nonce, &file, plain).unwrap();
        file.extend(body);
        file
    }

    /// A plain body of any length, that declares `contents` bytes.
    fn plain(contents: u32, length: usize) -> Vec<u8> {
        let mut plain = contents.to_be_bytes().to_vec();
        plain.resize(length, 0);
        plain
    }

    /// The example, with these bytes from `at` on.
    fn changed(changes: &[(usize, &[u8])]) -> Vec<u8> {
        let mut file = example();
        for (at, bytes) in changes {
            file[*at..][..bytes.len()].clone_from_slice(bytes);
        }
        file
    }

    /// The example with other slots bytes, of the declared length.
    fn with_slots(slots: &[u8]) -> Vec<u8> {
        let mut file = example();
        let length = u32::try_from(slots.len()).unwrap().to_be_bytes();
        file.splice(97..HEADER_BYTES, [&length, slots].concat());
        file
    }

    /// The example's slots and an unknown one, `length` bytes together.
    fn long_slots(length: usize) -> Vec<u8> {
        let mut bytes = example_slots().to_bytes();
        let contents = u32::try_from(length - bytes.len() - 37).unwrap();
        bytes.push(9);
        bytes.extend([0; 16]);
        bytes.extend(1_u64.to_be_bytes());
        bytes.extend([0; 8]);
        bytes.extend(contents.to_be_bytes());
        bytes.resize(length, 7);
        bytes
    }

    /// The contents of a file that opens with the example's key at any place.
    fn opened(file: &[u8]) -> Result<Vec<u8>, Error> {
        open_file(file, &key(), None).map(|(_, body)| body.to_vec())
    }

    #[test]
    fn worked_example_writes_the_same_file() {
        let env = &mut example_random();
        let header = new_header(example_slots());
        let file = seal_file(env, &header, &key(), &hex(BODY)).unwrap();
        assert!(env.0.is_empty());
        assert_eq!(file[..101], hex(START));
        assert_eq!(file[101..HEADER_BYTES], example_slots().to_bytes());
        assert_eq!(
            file[HEADER_BYTES..][..32],
            hex("05957d8491a35d1586eeb7b6e4425c57d68679da5b202c76c32cc23bfe4cd289")
        );
        assert_eq!(
            file[file.len() - 16..],
            hex("71ebc74133aa51effa8a67e8c726e7c5")
        );
        assert_eq!(file.len(), 33_312);
        assert_eq!(
            fingerprint(&file)[..],
            hex("921ee3272c0e8c81fcbce64f07eb8de31ae205ecddedbcc812288a2589a37366")
        );
    }

    #[test]
    fn worked_example_has_the_same_steps() {
        let info = body_info(vault(), device(), 1);
        assert_eq!(info, hex(INFO));
        let key = body_key(&key(), &up(0xc0, 32).try_into().unwrap(), &info);
        assert_eq!(key[..], hex(KEY));

        let file = example();
        let (header, body) = file.split_at_checked(HEADER_BYTES).unwrap();
        let plain = open(&key, &up(0xe0, 24).try_into().unwrap(), header, body).unwrap();
        assert_eq!(hex(BODY).len(), 356);
        assert_eq!(plain[..4], hex("00000164"));
        assert_eq!(plain[4..360], hex(BODY));
        assert_eq!(plain[362..], [0; 32_406]);
    }

    #[test]
    fn worked_example_reads_back() {
        let file = example();
        let (header, body) = open_file(&file, &key(), Some((vault(), device()))).unwrap();
        assert_eq!(read_header(&file), Ok(header.clone()));
        assert_eq!(
            header,
            Header {
                min_reader: 1,
                vault: vault(),
                device: device(),
                sequence: 1,
                slots: example_slots(),
                salt: up(0xc0, 32).try_into().unwrap(),
                nonce: up(0xe0, 24).try_into().unwrap(),
                length: HEADER_BYTES,
            }
        );
        assert_eq!(**body, hex(BODY));
    }

    /// Reading only returns the minimum reader version: what a higher one means
    /// is up to the caller.
    #[test]
    fn numbers_of_the_header_round_trip() {
        for (min_reader, sequence) in [(2, 1), (u16::MAX, u64::MAX), (0x0102, 0x0304_0506_0708)] {
            let mut header = new_header(example_slots());
            (header.min_reader, header.sequence) = (min_reader, sequence);
            let file = seal_file(&mut example_random(), &header, &key(), b"body").unwrap();
            let (read, body) = open_file(&file, &key(), Some((vault(), device()))).unwrap();
            assert_eq!((read.min_reader, read.sequence), (min_reader, sequence));
            assert_eq!(**body, *b"body");
        }
    }

    #[test]
    fn sealing_again_changes_the_salt_and_nonce() {
        let env = &mut Bytes(up(0, 112));
        let header = new_header(example_slots());
        let mut seal = || seal_file(env, &header, &key(), b"body").unwrap();
        let (first, second) = (seal(), seal());
        assert!(env.0.is_empty());
        assert_eq!(first[..41], second[..41]);
        assert_ne!(first[41..73], second[41..73]);
        assert_ne!(first[73..97], second[73..97]);
        assert_ne!(first[HEADER_BYTES..], second[HEADER_BYTES..]);
        assert_eq!(opened(&first), opened(&second));
    }

    #[test]
    fn failed_random_source_gives_no_file() {
        for available in [0, 31, 32, 55] {
            let env = &mut Bytes(vec![0; available]);
            let result = seal_file(env, &new_header(example_slots()), &key(), b"");
            assert_eq!(result, Err(Error::RandomFailed), "{available}");
        }
    }

    /// The exact error for every bit of the header, and for a bit of every byte
    /// of the body.
    #[test]
    fn every_change_is_found() {
        let good = example();
        for at in 0..good.len() {
            let bits = if at < HEADER_BYTES { 0..8 } else { 0..1 };
            for bit in bits {
                let mut file = good.clone();
                file[at] ^= 1 << bit;
                let expected = match (at, bit) {
                    (0..6, _) => Error::UnknownFormat,
                    (6, _) => Error::NeedsNewerVersion,
                    // The length of the slots goes over 256 KiB.
                    (97, _) | (98, 2..) => Error::TooLarge,
                    _ => Error::Damaged,
                };
                assert_eq!(opened(&file), Err(expected), "byte {at}, bit {bit}");
                // With an expected place, that is looked at before the key.
                if let 7..31 = at {
                    let result = open_file(&file, &key(), Some((vault(), device())));
                    assert_eq!(result.err(), Some(Error::WrongPlace), "byte {at}");
                }
            }
        }
    }

    /// A crash or a full disk can leave any of these.
    #[test]
    fn every_cut_length_is_refused() {
        let good = example();
        for length in 0..good.len() {
            assert_eq!(opened(&good[..length]), Err(Error::Damaged), "{length}");
        }
        assert!(opened(&good).is_ok());

        // Files that are wrong as well, up to the length where that shows.
        for (change, shows_at, error) in [
            ((0, &b"X"[..]), 1, Error::UnknownFormat),
            ((3, b"X"), 4, Error::UnknownFormat),
            ((4, &[1]), 6, Error::UnknownFormat),
            ((6, &[2]), 7, Error::NeedsNewerVersion),
            ((97, &[1]), 101, Error::TooLarge),
        ] {
            let file = changed(&[change]);
            for length in 0..file.len() {
                let expected = if length < shows_at {
                    Error::Damaged
                } else {
                    error
                };
                let result = read_header(&file[..length]);
                assert_eq!(result, Err(expected), "{change:?}, {length}");
            }
        }
    }

    /// Whole blocks lost or added, so that only step 13 can see it.
    #[test]
    fn cut_or_longer_by_a_block_is_refused() {
        let file = sealed(example_slots(), &[1; BLOCK]).unwrap();
        assert_eq!(file.len(), HEADER_BYTES + 2 * BLOCK + 16);
        let cut = &file[..file.len() - BLOCK];
        let longer = [&file[..], &[0; BLOCK]].concat();
        for file in [cut, &longer] {
            assert!(read_header(file).is_ok());
            assert_eq!(opened(file), Err(Error::Damaged));
        }
        assert_eq!(opened(&[&file[..], &[0]].concat()), Err(Error::Damaged));
    }

    /// Steps 1 to 13 in order. Every input also fails a later step: the place
    /// and the key are wrong for all but the last.
    #[test]
    fn first_failure_wins() {
        let other = (VaultId([7; 16]), device());
        let refused = |step, error, files: &[Vec<u8>]| {
            for (at, file) in files.iter().enumerate() {
                let result = open_file(file, &other_key(), Some(other));
                assert_eq!(result.err(), Some(error), "step {step}, file {at}");
                assert_eq!(read_header(file), Err(error), "step {step}, file {at}");
            }
        };
        let magic: &[u8] = b"X3PV";
        let version: &[u8] = &[0, 3];
        let kind: &[u8] = &[2];
        let zero: &[u8] = &[0; 8];
        let long: &[u8] = &262_145_u32.to_be_bytes();

        refused(1, Error::TooLarge, &[vec![0; 16 * MIB + 1]]);
        let not_ours = [
            changed(&[(0, magic), (4, version), (6, kind)]),
            b"X".to_vec(),
            b"Y3PC".to_vec(),
            b"Y3PC\xff".to_vec(),
            vec![0; 16 * MIB],
        ];
        refused(2, Error::UnknownFormat, &not_ours);
        let under_6_bytes = [&b""[..], b"Y", b"Y3PV", b"Y3PV\0"].map(<[u8]>::to_vec);
        refused(3, Error::Damaged, &under_6_bytes);
        let versions = [
            b"Y3PV\xff\x02".to_vec(),
            b"Y3PV\xff\x01".to_vec(),
            b"Y3PV\0\x01".to_vec(),
            b"Y3PV\0\x03".to_vec(),
            changed(&[(4, version), (6, kind)]),
        ];
        refused(4, Error::UnknownFormat, &versions);
        refused(5, Error::Damaged, &[b"Y3PV\0\x02".to_vec()]);
        let kinds = [
            b"Y3PV\0\x02\x02".to_vec(),
            changed(&[(6, &[0])]),
            changed(&[(6, kind), (31, zero), (97, long)]),
            changed(&[(6, &[255])]),
        ];
        refused(6, Error::NeedsNewerVersion, &kinds);
        let numbers = [
            changed(&[(97, long)])[..100].to_vec(),
            changed(&[(31, zero), (97, long)]),
            changed(&[(39, &[0, 0]), (97, long)]),
        ];
        refused(7, Error::Damaged, &numbers);
        let slots_length = [
            changed(&[(97, long)]),
            changed(&[(97, long)])[..101].to_vec(),
            changed(&[(97, &[0xff; 4])]),
        ];
        refused(8, Error::TooLarge, &slots_length);
        let lengths = [
            changed(&[(97, &262_144_u32.to_be_bytes())]),
            example()[..HEADER_BYTES].to_vec(),
            // An empty body, with and without its tag.
            example()[..HEADER_BYTES + 16].to_vec(),
            example()[..33_247].to_vec(),
        ];
        refused(9, Error::Damaged, &lengths);
        refused(10, Error::Damaged, &[changed(&[(101, &[0])])]);

        let result = open_file(&example(), &other_key(), Some(other));
        assert_eq!(result.err(), Some(Error::WrongPlace));
        let result = open_file(&example(), &other_key(), Some((vault(), device())));
        assert_eq!(result.err(), Some(Error::Damaged));
    }

    #[test]
    fn a_file_belongs_to_one_place() {
        let file = example();
        let (other_vault, other_device) = (VaultId([7; 16]), DeviceId([7; 8]));
        for (place, error) in [
            ((vault(), device()), None),
            ((other_vault, device()), Some(Error::WrongPlace)),
            ((vault(), other_device), Some(Error::WrongPlace)),
            ((other_vault, other_device), Some(Error::WrongPlace)),
        ] {
            let result = open_file(&file, &key(), Some(place));
            assert_eq!(result.err(), error, "{place:?}");
        }
        // A backup that the user picks.
        assert_eq!(opened(&file), Ok(hex(BODY)));
    }

    #[test]
    fn slots_of_another_file_are_refused() {
        let password = hex(PASSWORD_SLOT);
        let recovery = hex(RECOVERY_SLOT);
        // An older recovery slot, no recovery code, and one slot more.
        let mut older = recovery.clone();
        older[24] = 1;
        let mut empty = recovery[..37].to_vec();
        empty[33..].fill(0);
        for slots in [
            [&password[..], &older].concat(),
            [&password[..], &empty].concat(),
            long_slots(1000),
        ] {
            let file = with_slots(&slots);
            let header = read_header(&file).unwrap();
            assert_eq!(header.slots, Slots::from_bytes(&slots).unwrap());
            assert_eq!(opened(&file), Err(Error::Damaged));
        }
    }

    #[test]
    fn slots_with_a_wrong_structure_are_refused() {
        let password = hex(PASSWORD_SLOT);
        let recovery = hex(RECOVERY_SLOT);
        for (why, slots) in [
            ("no slots", vec![]),
            ("no recovery slot", password.clone()),
            ("wrong order", [&recovery[..], &password].concat()),
            ("repeat", [&password[..], &recovery, &recovery].concat()),
            ("cut", [&password[..], &recovery[..100]].concat()),
        ] {
            assert_eq!(
                read_header(&with_slots(&slots)),
                Err(Error::Damaged),
                "{why}"
            );
        }
        let good = [password, recovery].concat();
        assert!(read_header(&with_slots(&good)).is_ok());
    }

    #[test]
    fn padding_fills_whole_blocks() {
        for (length, blocks) in [
            (0, 1),
            (1, 1),
            (32_764, 1),
            (32_765, 2),
            (65_532, 2),
            (65_533, 3),
        ] {
            let body = vec![7; length];
            let file = sealed(example_slots(), &body).unwrap();
            assert_eq!(file.len(), HEADER_BYTES + blocks * BLOCK + 16, "{length}");

            let mut plain = plain(u32::try_from(length).unwrap(), 4);
            plain.extend(&body);
            plain.resize(blocks * BLOCK, 0);
            assert!(file == with_plain(&plain), "{length}");
            assert!(opened(&file) == Ok(body), "{length}");
        }
    }

    /// Step 14: each of these opens, so its writer had the key.
    #[test]
    fn wrong_padding_is_refused() {
        for (contents, length) in [(0, BLOCK), (32_764, BLOCK), (32_765, 2 * BLOCK)] {
            let body = opened(&with_plain(&plain(contents, length)));
            assert_eq!(
                body.map(|body| body.len()),
                Ok(contents.try_into().unwrap())
            );
        }
        for (contents, length) in [
            // More than there is.
            (32_765, BLOCK),
            (65_533, 2 * BLOCK),
            // `4 + L` does not fit in 32 bits.
            (u32::MAX - 3, BLOCK),
            (u32::MAX, BLOCK),
            // A block too many.
            (0, 2 * BLOCK),
            (32_764, 2 * BLOCK),
            (32_765, 3 * BLOCK),
        ] {
            let body = opened(&with_plain(&plain(contents, length)));
            assert_eq!(body, Err(Error::Damaged), "{contents} in {length}");
        }
        for (contents, at) in [
            (0, 4),
            (100, 104),
            (100, 5000),
            (100, BLOCK - 1),
            (32_763, BLOCK - 1),
        ] {
            let mut plain = plain(contents, BLOCK);
            plain[at] = 1;
            let body = opened(&with_plain(&plain));
            assert_eq!(body, Err(Error::Damaged), "{contents}, byte {at}");
        }
        // The last byte before the padding.
        let mut plain = plain(100, BLOCK);
        plain[103] = 1;
        assert!(opened(&with_plain(&plain)).is_ok());
    }

    /// Without random bytes, so this comes before taking any.
    #[test]
    fn writing_refuses_what_reading_would() {
        let refused = |change: fn(&mut NewHeader)| {
            let mut header = new_header(example_slots());
            change(&mut header);
            let result = seal_file(&mut Bytes(vec![]), &header, &key(), b"");
            assert_eq!(result, Err(Error::InvalidValue), "{header:?}");
        };
        refused(|header| header.sequence = 0);
        refused(|header| header.min_reader = 0);
        refused(|header| header.slots = Slots::default());
        refused(|header| {
            let (env, stamp) = (&mut Bytes(vec![]), header.slots.recovery().unwrap().stamp);
            let mut slots = Slots::default();
            slots
                .set_recovery(env, vault(), stamp, None, with_lock(&key()))
                .unwrap();
            header.slots = slots;
        });
    }

    #[test]
    fn slots_have_a_largest_size() {
        let largest = Slots::from_bytes(&long_slots(256 * 1024)).unwrap();
        let file = sealed(largest.clone(), b"body").unwrap();
        assert_eq!(file.len(), 101 + 256 * 1024 + BLOCK + 16);
        let (header, body) = open_file(&file, &key(), None).unwrap();
        assert!(header.slots == largest);
        assert_eq!(**body, *b"body");

        // Only merging can give more.
        let mut other = long_slots(1000);
        other[427] = 8;
        let over = largest.merge(&Slots::from_bytes(&other).unwrap());
        let result = seal_file(&mut Bytes(vec![]), &new_header(over), &key(), b"");
        assert_eq!(result, Err(Error::TooLarge));
    }

    /// 511 blocks and the slots that fill the rest make exactly 16 MiB.
    #[test]
    fn files_have_a_largest_size() {
        let slots = |length| Slots::from_bytes(&long_slots(length)).unwrap();
        let fills = 16 * MIB - 101 - 511 * BLOCK - 16;
        let mut body = vec![7; 511 * BLOCK - 4];
        let file = sealed(slots(fills), &body).unwrap();
        assert_eq!(file.len(), 16 * MIB);
        assert!(opened(&file).as_ref() == Ok(&body));

        let refused = |slots, body: &[u8]| {
            let result = seal_file(&mut Bytes(vec![]), &new_header(slots), &key(), body);
            assert!(result == Err(Error::TooLarge));
        };
        refused(slots(fills + 1), &body);
        body.push(7);
        refused(example_slots(), &body);
    }
}
