//! What a website gets from a passkey (`spec/passkeys.md`): the bytes that WebAuthn wants, and the
//! signature. `vault/site_passkeys.rs` decides whether it gets them.

use std::fmt;

use base64ct::{Base64UrlUnpadded, Encoding};
use ecdsa::hazmat::sign_prehashed_rfc6979;
use p256::NistP256;
use p256::ecdsa::SigningKey;
use p256::ecdsa::signature::hazmat::PrehashVerifier;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::cbor::{Value, encode};
use crate::crypto::{Derived, clear_stack_after, extract};
use crate::limits::{MAX_CHALLENGE_BYTES, MAX_RP_ID_BYTES};
use crate::{Error, Lock};

/// Says "y3p" to a website. It never changes.
const AAGUID: [u8; 16] = [
    0xcf, 0x4e, 0x37, 0x69, 0x07, 0x5a, 0x4d, 0x16, 0xa3, 0xfb, 0x67, 0x67, 0x37, 0xed, 0x01, 0x0a,
];

// The flags in the authenticator data.
const USER_PRESENT: u8 = 0x01;
const USER_VERIFIED: u8 = 0x04;
const BACKUP_ELIGIBLE: u8 = 0x08;
const BACKED_UP: u8 = 0x10;
const HAS_PUBLIC_KEY: u8 = 0x40;

/// `SubjectPublicKeyInfo` up to the point, for a key on P-256.
const SPKI: &[u8] =
    b"\x30\x59\x30\x13\x06\x07\x2a\x86\x48\xce\x3d\x02\x01\x06\x08\x2a\x86\x48\xce\x3d\
    \x03\x01\x07\x03\x42\x00";
/// PKCS#8 up to the private key.
const PKCS8: &[u8] =
    b"\x30\x81\x87\x02\x01\x00\x30\x13\x06\x07\x2a\x86\x48\xce\x3d\x02\x01\x06\x08\
    \x2a\x86\x48\xce\x3d\x03\x01\x07\x04\x6d\x30\x6b\x02\x01\x01\x04\x20";
/// What is between the private key and the point there.
const PKCS8_POINT: &[u8] = b"\xa1\x44\x03\x42\x00";

/// What a web page asks for. The client has a click of the user for this very request.
#[derive(Clone, Copy)]
pub struct Ceremony<'a> {
    /// The client checks the public suffix rules and any related origin authorization.
    pub rp_id: &'a str,
    /// 1 to 1,024 bytes.
    pub challenge: &'a [u8],
    /// From the browser, never from the page.
    pub origin: &'a str,
    /// Of the outermost page, if the one that asks is inside of a page of another origin. Also from
    /// the browser.
    pub top_origin: Option<&'a str>,
    /// The website is told that the user was verified, although they only unlocked the vault at some
    /// time before. It opens nothing that has the extra lock.
    pub open_vault_verifies: bool,
    /// For a sign-in, the client has verified a recoverable copy with this passkey.
    pub backed_up: bool,
    pub prf: Option<PrfInputs<'a>>,
}

/// What a native app on Android asks for. It has no origin of the web: that is made from its
/// certificate.
#[derive(Clone, Copy)]
pub struct AppCeremony<'a> {
    pub rp_id: &'a str,
    /// 1 to 1,024 bytes.
    pub challenge: &'a [u8],
    /// SHA-256 of the signing certificate of the app. From Android, never from the app.
    pub certificate: &'a [u8; 32],
    /// As in [`Ceremony`], and so are the next two.
    pub open_vault_verifies: bool,
    pub backed_up: bool,
    pub prf: Option<PrfInputs<'a>>,
}

/// What a browser on Android asks for. It has made the client data itself, and the website never gets
/// any from here.
#[derive(Clone, Copy)]
pub struct BrowserCeremony<'a> {
    pub rp_id: &'a str,
    /// Of the page, as the browser says, but without the final `/` that Chrome adds.
    pub origin: &'a str,
    /// SHA-256 of its client data. Nothing here can tell what is in them.
    pub client_data_hash: &'a [u8; 32],
    /// As in [`Ceremony`], and so are the next two.
    pub open_vault_verifies: bool,
    pub backed_up: bool,
    pub prf: Option<PrfInputs<'a>>,
}

/// A request of one kind, with what the client has checked for it. Web pages pass a borrowed
/// [`Ceremony`].
pub struct SiteRequest<'a> {
    pub(crate) rp_id: &'a str,
    asker: Asker<'a>,
    open_vault_verifies: bool,
    backed_up: bool,
    pub(crate) prf: Option<PrfInputs<'a>>,
}

enum Asker<'a> {
    Page {
        challenge: &'a [u8],
        origin: &'a str,
        top_origin: Option<&'a str>,
        related: bool,
    },
    App {
        challenge: &'a [u8],
        certificate: &'a [u8; 32],
    },
    Browser {
        origin: &'a str,
        client_data_hash: &'a [u8; 32],
        related: bool,
    },
}

impl<'a> From<&Ceremony<'a>> for SiteRequest<'a> {
    fn from(ceremony: &Ceremony<'a>) -> Self {
        Self::page(*ceremony, false)
    }
}

impl<'a> SiteRequest<'a> {
    /// Only after the client verified this exact origin in the RP's WebAuthn document.
    /// The core has no network access and cannot check that authorization itself.
    pub fn related(ceremony: Ceremony<'a>) -> Self {
        Self::page(ceremony, true)
    }

    /// Only after the client verified that the website of the RP ID names this very app in its Digital
    /// Asset Links, with the relation `delegate_permission/common.get_login_creds`. The core cannot
    /// check that: without it, any app gets the passkeys of any website.
    pub fn linked_app(ceremony: AppCeremony<'a>) -> Self {
        Self {
            rp_id: ceremony.rp_id,
            asker: Asker::App {
                challenge: ceremony.challenge,
                certificate: ceremony.certificate,
            },
            open_vault_verifies: ceremony.open_vault_verifies,
            backed_up: ceremony.backed_up,
            prf: ceremony.prf,
        }
    }

    /// Only for an app that the client knows as a browser, by its package name and certificate.
    pub fn known_browser(ceremony: BrowserCeremony<'a>) -> Self {
        Self::browser(ceremony, false)
    }

    /// As [`SiteRequest::known_browser`] and [`SiteRequest::related`] together.
    pub fn related_in_known_browser(ceremony: BrowserCeremony<'a>) -> Self {
        Self::browser(ceremony, true)
    }

    fn page(ceremony: Ceremony<'a>, related: bool) -> Self {
        Self {
            rp_id: ceremony.rp_id,
            asker: Asker::Page {
                challenge: ceremony.challenge,
                origin: ceremony.origin,
                top_origin: ceremony.top_origin,
                related,
            },
            open_vault_verifies: ceremony.open_vault_verifies,
            backed_up: ceremony.backed_up,
            prf: ceremony.prf,
        }
    }

    fn browser(ceremony: BrowserCeremony<'a>, related: bool) -> Self {
        Self {
            rp_id: ceremony.rp_id,
            asker: Asker::Browser {
                origin: ceremony.origin,
                client_data_hash: ceremony.client_data_hash,
                related,
            },
            open_vault_verifies: ceremony.open_vault_verifies,
            backed_up: ceremony.backed_up,
            prf: ceremony.prf,
        }
    }
}

/// What a website wants to have secret bytes for, as the page gave it. Any length.
#[derive(Clone, Copy)]
pub struct PrfInputs<'a> {
    pub first: &'a [u8],
    pub second: Option<&'a [u8]>,
}

/// Whom a new passkey is for, as the website says.
#[derive(Clone, Copy)]
pub struct NewSitePasskey<'a> {
    /// 1 to 64 bytes.
    pub user_handle: &'a [u8],
    /// At most 1 KiB each.
    pub user_name: &'a str,
    pub display_name: &'a str,
}

/// Secret bytes for the website, the same each time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrfResults {
    pub first: Derived,
    pub second: Option<Derived>,
}

/// What the website gets for a new passkey.
#[derive(Clone, PartialEq, Eq)]
pub struct Attestation {
    pub credential_id: Vec<u8>,
    /// `clientDataJSON`. Empty for a [`BrowserCeremony`]: the browser puts its own there.
    pub client_data: Vec<u8>,
    pub authenticator_data: Vec<u8>,
    /// Has the authenticator data too.
    pub attestation_object: Vec<u8>,
    /// `SubjectPublicKeyInfo` in DER.
    pub public_key: Vec<u8>,
    pub prf: Option<PrfResults>,
}

/// What the website gets for a sign-in.
#[derive(Clone, PartialEq, Eq)]
pub struct Assertion {
    pub credential_id: Vec<u8>,
    /// `clientDataJSON`. Empty for a [`BrowserCeremony`]: the browser puts its own there.
    pub client_data: Vec<u8>,
    pub authenticator_data: Vec<u8>,
    /// In DER.
    pub signature: Vec<u8>,
    /// Empty if the passkey has none.
    pub user_handle: Vec<u8>,
    /// `None` also if the passkey has no secret for it: one from another app.
    pub prf: Option<PrfResults>,
}

/// Shows nothing of it.
impl fmt::Debug for Attestation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Attestation").finish_non_exhaustive()
    }
}

/// Shows nothing of it.
impl fmt::Debug for Assertion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Assertion").finish_non_exhaustive()
    }
}

impl SiteRequest<'_> {
    /// Whether the user counts as verified. A lock key is always the proof of that.
    pub(crate) fn is_verified(&self, lock: Option<&Lock>) -> bool {
        self.open_vault_verifies || lock.is_some()
    }

    /// `InvalidValue` for a request that is not valid (section 1).
    pub(crate) fn check(&self) -> Result<(), Error> {
        let has_length = |challenge: &[u8]| (1..=MAX_CHALLENGE_BYTES).contains(&challenge.len());
        let is_valid = match self.asker {
            Asker::Page {
                challenge,
                origin,
                top_origin,
                related,
            } => {
                let is_inside = top_origin.is_none_or(|top| host_of(top).is_some());
                has_length(challenge)
                    && is_inside
                    && !(related && top_origin.is_some())
                    && self.is_for(origin, related)
            }
            Asker::App { challenge, .. } => has_length(challenge) && self.has_domain(),
            Asker::Browser {
                origin, related, ..
            } => self.is_for(origin, related),
        };
        if is_valid {
            Ok(())
        } else {
            Err(Error::InvalidValue)
        }
    }

    /// Whether a page of this origin can use passkeys for the RP ID.
    fn is_for(&self, origin: &str, related: bool) -> bool {
        host_of(origin).is_some_and(|host| {
            if !related {
                return can_have_passkeys(self.rp_id, host);
            }
            // So it is no host of this device, and only these may use `http`.
            host.contains('.') && can_have_passkeys(host, host) && self.has_domain()
        })
    }

    /// Whether the RP ID is a domain by itself, without an origin to compare it with.
    fn has_domain(&self) -> bool {
        self.rp_id.contains('.')
            && host_of(&format!("https://{}", self.rp_id)) == Some(self.rp_id)
            && can_have_passkeys(self.rp_id, self.rp_id)
    }

    /// The client data and their hash, for a request that is valid: then nothing in it has to be
    /// escaped.
    fn client_data(&self, kind: &str) -> (Vec<u8>, [u8; 32]) {
        let (challenge, origin, top_origin) = match self.asker {
            Asker::Page {
                challenge,
                origin,
                top_origin,
                ..
            } => (challenge, origin.to_owned(), top_origin),
            Asker::App {
                challenge,
                certificate,
            } => {
                let certificate = Base64UrlUnpadded::encode_string(certificate);
                (
                    challenge,
                    format!("android:apk-key-hash:{certificate}"),
                    None,
                )
            }
            Asker::Browser {
                client_data_hash, ..
            } => return (vec![], *client_data_hash),
        };
        let challenge = Base64UrlUnpadded::encode_string(challenge);
        let inside = match top_origin {
            Some(top) => format!(r#"true,"topOrigin":"{top}""#),
            None => "false".to_owned(),
        };
        let data = format!(
            r#"{{"type":"{kind}","challenge":"{challenge}","origin":"{origin}","crossOrigin":{inside}}}"#
        )
        .into_bytes();
        let hash = Sha256::digest(&data).into();
        (data, hash)
    }

    fn authenticator_data(&self, flags: u8, is_verified: bool, counter: u32) -> Vec<u8> {
        let verified = if is_verified { USER_VERIFIED } else { 0 };
        let mut data = Sha256::digest(self.rp_id).to_vec();
        data.push(USER_PRESENT | BACKUP_ELIGIBLE | verified | flags);
        data.extend(counter.to_be_bytes());
        data
    }

    fn prf(&self, secret: Option<&[u8]>) -> Option<PrfResults> {
        let (inputs, secret) = (self.prf?, secret?);
        Some(PrfResults {
            first: evaluate(secret, inputs.first),
            second: inputs.second.map(|input| evaluate(secret, input)),
        })
    }

    /// For a new passkey. The caller has checked everything.
    pub(crate) fn attest(
        &self,
        credential_id: &[u8; 16],
        private_key: &[u8],
        prf_secret: &[u8],
        is_verified: bool,
    ) -> Result<Attestation, Error> {
        self.attest_as(&AAGUID, credential_id, private_key, prf_secret, is_verified)
    }

    fn attest_as(
        &self,
        aaguid: &[u8; 16],
        credential_id: &[u8],
        private_key: &[u8],
        prf_secret: &[u8],
        is_verified: bool,
    ) -> Result<Attestation, Error> {
        let point = public_point(private_key)?;
        let id_length = u16::try_from(credential_id.len()).map_err(|_| Error::InvalidValue)?;
        let mut data = self.authenticator_data(HAS_PUBLIC_KEY, is_verified, 0);
        for part in [
            aaguid,
            &id_length.to_be_bytes()[..],
            credential_id,
            &cose_key(&point),
        ] {
            data.extend(part);
        }
        let mut attestation = b"\xa3\x63fmt\x64none\x67attStmt\xa0\x68authData".to_vec();
        attestation.extend_from_slice(&encode(&Value::Bytes(data.clone()))?);
        Ok(Attestation {
            credential_id: credential_id.to_vec(),
            client_data: self.client_data("webauthn.create").0,
            authenticator_data: data,
            attestation_object: attestation,
            public_key: [SPKI, &point].concat(),
            prf: self.prf(Some(prf_secret)),
        })
    }

    /// For a sign-in. The caller has checked everything, and fills in whose passkey it is.
    /// `random`: 32 new random bytes.
    pub(crate) fn assert(
        &self,
        private_key: &[u8],
        prf_secret: Option<&[u8]>,
        random: &[u8; 32],
        counter: u32,
        is_verified: bool,
    ) -> Result<Assertion, Error> {
        let (client_data, hash) = self.client_data("webauthn.get");
        let backup = if self.backed_up { BACKED_UP } else { 0 };
        let authenticator_data = self.authenticator_data(backup, is_verified, counter);
        let message = Sha256::new()
            .chain_update(&authenticator_data)
            .chain_update(hash);
        Ok(Assertion {
            credential_id: vec![],
            signature: sign(private_key, &message.finalize().into(), random)?,
            client_data,
            authenticator_data,
            user_handle: vec![],
            prf: self.prf(prf_secret),
        })
    }
}

/// The host of an origin in the form that a browser gives. `None` for any other, also with an IPv6
/// address.
fn host_of(origin: &str) -> Option<&str> {
    let (scheme, rest) = origin.split_once("://")?;
    let (host, port) = match rest.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (rest, None),
    };
    let usual_port = match scheme {
        "https" => "443",
        "http" if matches!(host, "localhost" | "127.0.0.1") => "80",
        _ => return None,
    };
    let is_port = |port: &str| {
        let has_digits = port.bytes().all(|byte| byte.is_ascii_digit());
        has_digits && !port.starts_with('0') && port != usual_port && port.parse::<u16>().is_ok()
    };
    let is_part = |part: &str| {
        let mut bytes = part.bytes();
        !part.is_empty()
            && bytes.all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'))
    };
    (port.is_none_or(is_port) && host.split('.').all(is_part)).then_some(host)
}

/// Whether passkeys for this RP ID can be used on a host.
fn can_have_passkeys(rp_id: &str, host: &str) -> bool {
    let is_parent = || {
        let below = host.strip_suffix(rp_id);
        rp_id.contains('.') && below.is_some_and(|below| below.ends_with('.'))
    };
    let mut parts = rp_id.rsplit('.');
    // Browsers read `127.0.0.0x1` as an address too.
    let is_address = parts.next().is_some_and(|last| {
        last.bytes().all(|byte| byte.is_ascii_digit())
            || last
                .strip_prefix("0x")
                .is_some_and(|hex| hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
    });
    rp_id.len() <= MAX_RP_ID_BYTES && (rp_id == host || is_parent()) && !is_address
}

/// The secret of the `prf` extension for one input.
fn evaluate(secret: &[u8], input: &[u8]) -> Derived {
    let salt = Sha256::new_with_prefix(b"WebAuthn PRF\0").chain_update(input);
    // The first half of HKDF is HMAC, with the salt as the key.
    extract(secret, &[&salt.finalize()])
}

/// The seconds since 1970, for a passkey that does not stay at 0.
pub(crate) fn time_counter(now_ms: u64) -> u32 {
    let seconds = now_ms.checked_div(1000).unwrap_or_default();
    u32::try_from(seconds).unwrap_or(u32::MAX)
}

// The crates that calculate wipe a `SigningKey` when it is dropped, and nothing else: not the random
// number of a signature, and no copy on the way. All of that is on the stack, so each calculation is
// one of `clear_stack_after`.

/// Whether this is the private key of a public one: 32 bytes, not 0, and less than the order.
pub(crate) fn is_private_key(key: &[u8]) -> bool {
    clear_stack_after(|| signing_key(key).is_ok())
}

/// Only for use inside of `clear_stack_after`. The crate would take fewer than 32 bytes too.
fn signing_key(private_key: &[u8]) -> Result<SigningKey, Error> {
    let bytes: &[u8; 32] = private_key.try_into().map_err(|_| Error::InvalidContents)?;
    SigningKey::from_bytes(bytes.into()).map_err(|_| Error::InvalidContents)
}

/// `04`, x and y.
fn public_point(private_key: &[u8]) -> Result<Vec<u8>, Error> {
    clear_stack_after(|| {
        let key = signing_key(private_key)?;
        Ok(key.verifying_key().to_sec1_point(false).as_bytes().to_vec())
    })
}

/// The public key as authenticator data has it.
fn cose_key(point: &[u8]) -> Vec<u8> {
    let coordinates = point.get(1..).unwrap_or_default();
    let (x, y) = coordinates.split_at_checked(32).unwrap_or_default();
    [
        b"\xa5\x01\x02\x03\x26\x20\x01\x21\x58\x20",
        x,
        b"\x22\x58\x20",
        y,
    ]
    .concat()
}

/// The private key as other programs read it: PKCS#8 with the public one.
pub(crate) fn pkcs8(private_key: &[u8]) -> Result<Zeroizing<Vec<u8>>, Error> {
    let point = public_point(private_key)?;
    // `concat` reserves all of it first, so nothing is moved.
    Ok([PKCS8, private_key, PKCS8_POINT, &point].concat().into())
}

/// Signs with the random number of RFC 6979, to which `random` is added. So a bad random source does
/// not give the key away, and neither does somebody who can disturb a calculation and repeat it.
fn sign(private_key: &[u8], digest: &[u8; 32], random: &[u8]) -> Result<Vec<u8>, Error> {
    clear_stack_after(|| {
        let key = signing_key(private_key)?;
        let scalar = key.as_nonzero_scalar();
        let (signature, _) = sign_prehashed_rfc6979::<NistP256, Sha256>(scalar, digest, random);
        // A wrong one could give the key away.
        let public = key.verifying_key();
        public
            .verify_prehash(digest, &signature)
            .map_err(|_| Error::Damaged)?;
        Ok(signature.to_der().as_bytes().to_vec())
    })
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use std::collections::BTreeMap;

    use p256::ecdsa::signature::hazmat::PrehashVerifier;
    use p256::ecdsa::{Signature, SigningKey};
    use sha2::{Digest, Sha256};

    use super::{
        AppCeremony, BrowserCeremony, Ceremony, PrfInputs, SiteRequest, evaluate, host_of,
        is_private_key, pkcs8, public_point, sign, time_counter,
    };
    use crate::Error;
    use crate::testing::hex;
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const ORDER: &str = "ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551";

    /// `name = hex` in the files of `tests/published`.
    fn read(text: &str) -> BTreeMap<&str, Vec<u8>> {
        let lines = text.lines().filter(|line| !line.starts_with('#'));
        let pairs = lines.filter_map(|line| line.split_once(" = "));
        pairs.map(|(name, digits)| (name, hex(digits))).collect()
    }

    fn request<'a>(challenge: &'a [u8], top_origin: Option<&'a str>) -> Ceremony<'a> {
        Ceremony {
            rp_id: "example.org",
            challenge,
            origin: "https://example.org",
            top_origin,
            open_vault_verifies: false,
            backed_up: false,
            prf: None,
        }
    }

    fn check(rp_id: &str, origin: &str, top_origin: Option<&str>) -> Result<(), Error> {
        let request = Ceremony {
            rp_id,
            origin,
            ..request(b"x", top_origin)
        };
        SiteRequest::from(&request).check()
    }

    #[test]
    fn related_origins_require_a_top_level_https_domain() {
        let related = |origin, top_origin| {
            SiteRequest::related(Ceremony {
                origin,
                ..request(b"x", top_origin)
            })
            .check()
        };
        assert_eq!(related("https://shop.example.com:8443", None), Ok(()));
        for origin in [
            "https://localhost",
            "https://intranet",
            "https://127.0.0.1",
            "http://localhost",
            "http://127.0.0.1",
        ] {
            assert_eq!(related(origin, None), Err(Error::InvalidValue));
        }
        assert_eq!(
            related("https://shop.example.com", Some("https://example.org")),
            Err(Error::InvalidValue)
        );
    }

    /// Nothing else looks at the RP ID there.
    #[test]
    fn related_origins_require_a_domain_as_rp_id() {
        let origin = "https://shop.example.com";
        let check = |rp_id| {
            let page = Ceremony {
                rp_id,
                origin,
                ..request(b"x", None)
            };
            let browser = BrowserCeremony {
                rp_id,
                origin,
                client_data_hash: &[7; 32],
                open_vault_verifies: false,
                backed_up: false,
                prf: None,
            };
            [
                SiteRequest::related(page).check(),
                SiteRequest::related_in_known_browser(browser).check(),
            ]
        };
        assert_eq!(check("example.org"), [Ok(()); 2]);
        for rp_id in ["", "com", "localhost", "127.0.0.1", "Example.org"] {
            assert_eq!(check(rp_id), [Err(Error::InvalidValue); 2], "{rp_id}");
        }
    }

    /// Without random bytes it is the signature of the RFC.
    #[test]
    fn rfc_6979_signatures() {
        let case = read(include_str!("../tests/published/ecdsa-p256.txt"));
        let key = &case["private_key"];
        assert_eq!(
            public_point(key).unwrap(),
            [&[4], &case["x"][..], &case["y"]].concat()
        );
        let mut signatures = vec![];
        for name in ["sample", "test"] {
            let digest = Sha256::digest(name).into();
            let found = sign(key, &digest, &[]).unwrap();
            let [r, s] = ["r", "s"].map(|part| &case[&*format!("{name}_{part}")]);
            // Of these four numbers, all but the last begin with a bit that is 1.
            let zero = |number: &[u8]| vec![0; usize::from(number[0] >= 0x80)];
            let number = |n: &[u8]| {
                let bytes = [&zero(n), n].concat();
                [&[2, u8::try_from(bytes.len()).unwrap()], &bytes[..]].concat()
            };
            let numbers = [number(r), number(s)].concat();
            let length = u8::try_from(numbers.len()).unwrap();
            assert_eq!(found, [&[0x30, length], &numbers[..]].concat(), "{name}");
            signatures.push(found);
            // With random bytes it is another one, and the same for the same bytes.
            let random = [7; 32];
            signatures.push(sign(key, &digest, &random).unwrap());
            assert_eq!(
                sign(key, &digest, &random),
                Ok(signatures[signatures.len() - 1].clone())
            );
        }
        signatures.sort();
        signatures.dedup();
        assert_eq!(signatures.len(), 4);
    }

    /// Section 16 of the standard. Its examples can have more names at the end of the client data,
    /// and their flags are drawn at random: only these are not the same here.
    #[test]
    fn webauthn_examples() {
        let text = include_str!("../tests/published/webauthn.txt");
        let cases: Vec<_> = text.split("\n\n").skip(1).map(read).collect();
        assert_eq!(cases.len(), 4);
        for (case, top) in cases
            .iter()
            .zip([None, Some(""), Some("https://example.com")])
        {
            let starts = |found: &[u8], expected: &[u8]| {
                // A frame without a top origin, which only the example has.
                let found = String::from_utf8(found.to_vec()).unwrap();
                let found = found.replace(r#","topOrigin":"""#, "");
                let expected = str::from_utf8(expected).unwrap();
                let same = found.strip_suffix('}').unwrap();
                assert!(
                    found == expected || expected.starts_with(&format!("{same},\"extraData\":")),
                    "{found}\n{expected}"
                );
            };
            let request_of = |challenge| SiteRequest::from(&request(challenge, top));
            let (key, id) = (&case["private_key"], &case["credential_id"]);
            let aaguid = case["aaguid"][..].try_into().unwrap();
            let create = request_of(&case["create_challenge"]);
            let made = create.attest_as(&aaguid, id, key, &[], true).unwrap();
            starts(&made.client_data, &case["create_client_data"]);

            let expected = &case["attestation_object"];
            // After the map up to the data, and the SHA-256 of the RP ID.
            let flags = expected.len() - made.authenticator_data.len() + 32;
            let mut found = made.attestation_object.clone();
            assert_eq!(found[flags], 0x4d);
            found[flags] = expected[flags];
            assert_eq!(found, *expected);
            assert!(expected.ends_with(&made.authenticator_data[33..]));

            // Their signature is about their data. Ours is about the same with our flags.
            let public = SigningKey::from_slice(key).unwrap();
            let public = public.verifying_key();
            let verify = |data: &[u8], client: &[u8], signature: &[u8]| {
                let message = [data, &Sha256::digest(client)].concat();
                let signature = Signature::from_der(signature).unwrap();
                public.verify_prehash(&Sha256::digest(message), &signature)
            };
            let (data, client) = (&case["authenticator_data"], &case["get_client_data"]);
            verify(data, client, &case["signature"]).unwrap();
            let get = request_of(&case["get_challenge"]);
            let found = get.assert(key, None, &[9; 32], 0, false).unwrap();
            starts(&found.client_data, client);
            assert_eq!(found.authenticator_data[..32], data[..32]);
            assert_eq!(found.authenticator_data[32..], [0x09, 0, 0, 0, 0]);
            let ours = (&found.authenticator_data, &found.client_data);
            verify(ours.0, ours.1, &found.signature).unwrap();
            assert!(verify(&data[1..], ours.1, &found.signature).is_err());
        }

        let prf = &cases[3];
        let inputs = PrfInputs {
            first: &prf["first"],
            second: Some(&prf["second"]),
        };
        let mut request = request(b"x", None);
        request.prf = Some(inputs);
        let request = SiteRequest::from(&request);
        let results = request.prf(Some(&prf["secret"])).unwrap();
        assert_eq!(results.first[..], prf["first_result"]);
        assert_eq!(results.second.unwrap()[..], prf["second_result"]);
        assert_eq!(request.prf(None), None);
        assert_ne!(evaluate(&prf["secret"], b""), results.first);
    }

    #[test]
    fn client_data_has_the_form_of_the_standard() {
        let data = |top| {
            let request = request(&[0xfb, 0xff, 0], top);
            let (data, hash) = SiteRequest::from(&request).client_data("webauthn.get");
            assert_eq!(hash[..], Sha256::digest(&data)[..]);
            String::from_utf8(data).unwrap()
        };
        assert_eq!(
            data(None),
            r#"{"type":"webauthn.get","challenge":"-_8A","origin":"https://example.org","crossOrigin":false}"#
        );
        assert_eq!(
            data(Some("https://top.example:8443")),
            r#"{"type":"webauthn.get","challenge":"-_8A","origin":"https://example.org","crossOrigin":true,"topOrigin":"https://top.example:8443"}"#
        );
    }

    fn app<'a>(rp_id: &'a str, challenge: &'a [u8]) -> SiteRequest<'a> {
        SiteRequest::linked_app(AppCeremony {
            rp_id,
            challenge,
            certificate: &[0xfb; 32],
            open_vault_verifies: false,
            backed_up: false,
            prf: None,
        })
    }

    #[test]
    fn an_app_has_its_certificate_as_origin() {
        let (data, hash) = app("example.org", &[0xfb, 0xff, 0]).client_data("webauthn.create");
        assert_eq!(
            str::from_utf8(&data).unwrap(),
            r#"{"type":"webauthn.create","challenge":"-_8A","origin":"android:apk-key-hash:-_v7-_v7-_v7-_v7-_v7-_v7-_v7-_v7-_v7-_v7-_s","crossOrigin":false}"#
        );
        assert_eq!(hash[..], Sha256::digest(&data)[..]);
    }

    #[test]
    fn an_app_needs_a_domain() {
        let long = format!("{}.example", "a".repeat(245));
        for rp_id in ["example.org", "login.example.org", "example.0xhost", &long] {
            assert_eq!(app(rp_id, b"x").check(), Ok(()), "{rp_id}");
        }
        for rp_id in [
            "",
            ".org",
            "localhost",
            "intranet",
            "127.0.0.1",
            "127.0.0.0x1",
            "1.0x7f",
            "1.0x",
            "Example.org",
            "example.org.",
            "example.org:8443",
            "https://example.org",
            "exa\"mple.org",
            &format!("a{long}"),
        ] {
            assert_eq!(
                app(rp_id, b"x").check(),
                Err(Error::InvalidValue),
                "{rp_id}"
            );
        }
    }

    #[test]
    fn a_browser_gives_an_origin_and_the_hash() {
        let browser = |rp_id, origin| BrowserCeremony {
            rp_id,
            origin,
            client_data_hash: &[7; 32],
            open_vault_verifies: false,
            backed_up: false,
            prf: None,
        };
        let request = SiteRequest::known_browser(browser("example.org", "https://a.example.org"));
        assert_eq!(request.check(), Ok(()));
        assert_eq!(request.client_data("webauthn.get"), (vec![], [7; 32]));
        // The signature is about the hash as it came.
        let made = request.assert(&[1; 32], None, &[9; 32], 0, false).unwrap();
        let message = [&made.authenticator_data[..], &[7; 32]].concat();
        let key = SigningKey::from_slice(&[1; 32]).unwrap();
        let signature = Signature::from_der(&made.signature).unwrap();
        key.verifying_key()
            .verify_prehash(&Sha256::digest(message), &signature)
            .unwrap();

        let refused = Err(Error::InvalidValue);
        for (rp_id, origin) in [
            ("example.org", "https://example.com"),
            ("example.org", "http://example.org"),
            ("example.org", "https://example.org/"),
            ("example.org", "android:apk-key-hash:-_s"),
            ("example.org", ""),
            ("192.168.1.2", "https://192.168.1.2"),
        ] {
            let request = browser(rp_id, origin);
            assert_eq!(SiteRequest::known_browser(request).check(), refused);
        }
        let related =
            |origin| SiteRequest::related_in_known_browser(browser("example.org", origin)).check();
        assert_eq!(related("https://example.com:8443"), Ok(()));
        assert_eq!(related("https://localhost"), refused);
        assert_eq!(related("https://127.0.0.1"), refused);
    }

    #[test]
    fn flags_and_counter() {
        let request = SiteRequest::from(&request(b"x", None));
        for (is_new, is_verified, flags) in [
            (false, false, 0x09),
            (false, true, 0x0d),
            (true, false, 0x49),
            (true, true, 0x4d),
        ] {
            let new = if is_new { super::HAS_PUBLIC_KEY } else { 0 };
            let data = request.authenticator_data(new, is_verified, 0x0102_0304);
            assert_eq!(data.len(), 37);
            assert_eq!(data[32..], [flags, 1, 2, 3, 4]);
        }
        for (now_ms, counter) in [
            (0, 0),
            (999, 0),
            (1_798_761_600_999, 1_798_761_600),
            (4_294_967_295_999, u32::MAX),
            (4_294_967_296_000, u32::MAX),
            (u64::MAX, u32::MAX),
        ] {
            assert_eq!(time_counter(now_ms), counter);
        }
    }

    #[test]
    fn origins_have_one_form() {
        for (origin, host) in [
            ("https://example.com", "example.com"),
            ("https://example.com:8443", "example.com"),
            ("https://example.com:80", "example.com"),
            ("https://xn--bcher-kva.example", "xn--bcher-kva.example"),
            ("https://a_b.example", "a_b.example"),
            ("https://localhost", "localhost"),
            ("http://localhost", "localhost"),
            ("http://localhost:5173", "localhost"),
            ("http://localhost:443", "localhost"),
            ("http://127.0.0.1:1", "127.0.0.1"),
            ("https://192.168.1.2:65535", "192.168.1.2"),
        ] {
            assert_eq!(host_of(origin), Some(host), "{origin}");
        }
        for origin in [
            "",
            "null",
            "https://",
            "https:example.com",
            "example.com",
            "http://example.com",
            "http://a.localhost",
            "ftp://example.com",
            "HTTPS://example.com",
            "https://Example.com",
            "https://bücher.example",
            "https://example.com.",
            "https://.example.com",
            "https://a..example.com",
            "https://example.com/",
            "https://example.com?",
            "https://user@example.com",
            "https://example.com:",
            "https://example.com:0",
            "https://example.com:0443",
            "https://example.com:443",
            "https://example.com:65536",
            "https://example.com:+80",
            "https://example.com:80:80",
            "http://localhost:80",
            "https://[::1]",
            "https://exa\"mple.com",
            "https://exa\\mple.com",
            "https://example.com\n",
            "chrome-extension://abcdefghijklmnop",
        ] {
            assert_eq!(host_of(origin), None, "{origin}");
            let refused = Err(Error::InvalidValue);
            assert_eq!(check("example.com", origin, None), refused);
            assert_eq!(
                check("example.com", "https://example.com", Some(origin)),
                refused
            );
        }
    }

    #[test]
    fn rp_id_is_the_host_or_a_parent() {
        for (rp_id, origin) in [
            ("example.com", "https://example.com"),
            ("example.com", "https://login.example.com"),
            ("example.com", "https://a.b.example.com:8443"),
            ("login.example.com", "https://login.example.com"),
            ("localhost", "http://localhost:5173"),
            ("intranet", "https://intranet"),
            // This core does not know public suffixes: the client asks before.
            ("co.uk", "https://example.co.uk"),
        ] {
            assert_eq!(check(rp_id, origin, None), Ok(()), "{rp_id}");
        }
        for (rp_id, origin) in [
            ("", "https://example.com"),
            (".", "https://example.com"),
            (".com", "https://example.com"),
            ("com", "https://example.com"),
            ("example.com.", "https://example.com"),
            ("Example.com", "https://example.com"),
            ("xample.com", "https://example.com"),
            ("example.com", "https://notexample.com"),
            ("example.com", "https://example.com.evil.example"),
            ("login.example.com", "https://example.com"),
            ("other.example.com", "https://login.example.com"),
            ("https://example.com", "https://example.com"),
            ("example.com:8443", "https://example.com:8443"),
            ("localhost", "https://a.localhost"),
            ("127.0.0.1", "http://127.0.0.1"),
            ("192.168.1.2", "https://192.168.1.2"),
            ("1.2", "https://192.168.1.2"),
        ] {
            let refused = Err(Error::InvalidValue);
            assert_eq!(check(rp_id, origin, None), refused, "{rp_id} {origin}");
        }
        let host = |length: usize| format!("{}.example", "a".repeat(length - 8));
        for (length, expected) in [(253, Ok(())), (254, Err(Error::InvalidValue))] {
            let host = host(length);
            assert_eq!(check(&host, &format!("https://{host}"), None), expected);
            // A host below it can be longer.
            assert_eq!(check(&host, &format!("https://b.{host}"), None), expected);
        }
    }

    #[test]
    fn challenge_has_a_length() {
        for (length, expected) in [
            (0, Err(Error::InvalidValue)),
            (1, Ok(())),
            (1024, Ok(())),
            (1025, Err(Error::InvalidValue)),
        ] {
            let challenge = &vec![7; length];
            assert_eq!(
                SiteRequest::from(&request(challenge, None)).check(),
                expected
            );
            assert_eq!(app("example.org", challenge).check(), expected);
        }
    }

    #[test]
    fn private_keys_are_below_the_order() {
        let order = hex(ORDER);
        let with_last = |last: u8| {
            let mut key = order.clone();
            key[31] = last;
            key
        };
        let one = [vec![0; 31], vec![1]].concat();
        for key in [one, with_last(0x50)] {
            assert!(is_private_key(&key));
            assert_eq!(pkcs8(&key).unwrap().len(), 138);
            assert_eq!(pkcs8(&key).unwrap()[36..68], key);
        }
        for key in [vec![0; 32], order.clone(), with_last(0x52), vec![0xff; 32]] {
            assert!(!is_private_key(&key));
            let refused = Some(Error::InvalidContents);
            assert_eq!(pkcs8(&key).err(), refused);
            assert_eq!(sign(&key, &[1; 32], &[2; 32]).err(), refused);
        }
        for length in [0, 31, 33] {
            assert!(!is_private_key(&vec![1; length]));
        }
    }

    /// A digest of 0 is as good as any other here: no input may stop the core.
    #[test]
    fn odd_digests_are_signed() {
        for digest in [[0; 32], [0xff; 32], hex(ORDER).try_into().unwrap()] {
            assert!(sign(&[1; 32], &digest, &[0; 32]).is_ok());
        }
    }
}
