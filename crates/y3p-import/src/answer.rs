//! What was read, on its way from the process that reads hostile input to the one with the vaults.

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::{Error, Found, Kind, pixels, read_file, read_picture, read_text};

/// In it, every file that [`read_file`] takes has room.
const MAX_BYTES: usize = 128 * 1024 * 1024;
/// More than [`read_picture`] can find.
const MAX_CODES: usize = 200;
/// The code of a kit as people can write it.
const MAX_KIT_BYTES: usize = 200;

/// The result of one job.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Answer {
    /// Of a text or file.
    Found(Found),
    /// What is in each code of a picture.
    Codes(Vec<Result<Found, Error>>),
    /// What a code of a picture says that looks like that of a recovery kit. Only the core can check it.
    Kit(Zeroizing<String>),
    /// Nothing in the picture looks like a recovery kit.
    NoKit {
        /// But there is another code.
        has_code: bool,
    },
    Failed(Error),
}

impl Answer {
    pub fn of_text(text: &[u8]) -> Self {
        let text = str::from_utf8(text).map_err(|_| Error::NotRecognised);
        text.and_then(read_text)
            .map_or_else(Self::Failed, Self::Found)
    }

    /// No file has a password that is not UTF-8.
    pub fn of_file(file: &[u8], password: Option<&[u8]>) -> Self {
        let password = password.map(str::from_utf8).transpose();
        let found = password.map_err(|_| Error::WrongPassword);
        found
            .and_then(|password| read_file(file, password))
            .map_or_else(Self::Failed, Self::Found)
    }

    /// A picture that the user opened. It can be a page or a photo.
    pub fn of_picture(grey: &[u8], width: u32, height: u32, wants_kit: bool) -> Self {
        let codes = read_picture(grey, width, height, Kind::Page).and_then(|codes| {
            if codes.is_empty() {
                read_picture(grey, width, height, Kind::Camera)
            } else {
                Ok(codes)
            }
        });
        codes.map_or_else(Self::Failed, |codes| Self::of_codes(&codes, wants_kit))
    }

    /// What is in these codes. A kit leaves only if it is wanted, and then nothing else does. If there are more
    /// kits, such as an old one beside it, only the first.
    pub fn of_codes(codes: &[Zeroizing<Vec<u8>>], wants_kit: bool) -> Self {
        let text = |code: &Zeroizing<Vec<u8>>| {
            let text = str::from_utf8(code).map_err(|_| Error::NotRecognised);
            text.map(|text| Zeroizing::new(text.to_owned()))
        };
        let mut read = codes
            .iter()
            .map(|code| text(code).map(|text| (read_text(&text), text)));
        if wants_kit {
            let kit = read.find_map(|code| match code {
                Ok((Err(Error::RecoveryKit), text)) => Some(text),
                _ => None,
            });
            let has_code = !codes.is_empty();
            kit.map_or(Self::NoKit { has_code }, Self::Kit)
        } else {
            Self::Codes(read.map(|code| code.and_then(|(found, _)| found)).collect())
        }
    }

    pub fn write(&self) -> Zeroizing<Vec<u8>> {
        // Nothing in it can fail.
        serde_json::to_vec(self).unwrap_or_default().into()
    }

    /// `None` for anything that no reader gives: who wrote it can be in the hands of a hostile file.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > MAX_BYTES {
            return None;
        }
        let answer: Self = serde_json::from_slice(bytes).ok()?;
        let is_right = match &answer {
            Self::Found(found) => found.checked_count().is_some(),
            Self::Codes(codes) => {
                let mut counts = codes.iter().flatten().map(Found::checked_count);
                codes.len() <= MAX_CODES && counts.all(|count| count.is_some())
            }
            Self::Kit(text) => text.len() <= MAX_KIT_BYTES,
            Self::NoKit { .. } | Self::Failed(_) => true,
        };
        is_right.then_some(answer)
    }
}

/// Takes the rows out of a frame, without what is between them. [`Error::TooLarge`] if they are not all there.
pub fn rows(
    frame: &[u8],
    width: u32,
    height: u32,
    stride: u32,
) -> Result<Zeroizing<Vec<u8>>, Error> {
    let count = pixels(width, height)?;
    let size = |size: u32| usize::try_from(size).map_err(|_| Error::TooLarge);
    let (width, height, stride) = (size(width)?, size(height)?, size(stride)?);
    let mut grey = Zeroizing::new(Vec::with_capacity(count));
    if width > 0 && stride >= width {
        for row in frame.chunks(stride).take(height) {
            grey.extend_from_slice(row.get(..width).ok_or(Error::TooLarge)?);
        }
    }
    if grey.len() == count {
        Ok(grey)
    } else {
        Err(Error::TooLarge)
    }
}

#[cfg(test)]
mod tests {
    use zeroize::Zeroizing;

    use super::{Answer, rows};
    use crate::{Error, Found, Part, Reason, Refused};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const LINK: &str = "otpauth://totp/Forum:alex?secret=GEZDGNBV";
    const KIT: &str = "2G008-20C20-A1G71-04GM2-RC1M7-0ZRRW";

    fn codes(all: &[&str]) -> Vec<Zeroizing<Vec<u8>>> {
        all.iter()
            .map(|code| code.as_bytes().to_vec().into())
            .collect()
    }

    fn found(count: usize, positions: &[usize]) -> Answer {
        let Answer::Found(mut found) =
            Answer::of_text(format!("{LINK}\n").repeat(count).as_bytes())
        else {
            panic!("no link");
        };
        found.refused = positions
            .iter()
            .map(|position| Refused {
                position: *position,
                name: None,
                reason: Reason::Counter,
            })
            .collect();
        Answer::Found(found)
    }

    #[test]
    fn every_answer_is_read_again() {
        let files: [&[u8]; 4] = [
            include_bytes!("../tests/files/bitwarden.json"),
            include_bytes!("../tests/files/y3p-passkey.json"),
            include_bytes!("../tests/files/authenticator-8.0.2.json"),
            b"{}",
        ];
        let files = files.map(|file| Answer::of_file(file, None));
        let all = files.into_iter().chain([
            Answer::of_text(LINK.as_bytes()),
            Answer::of_text(b"\xff"),
            Answer::of_codes(&codes(&[LINK, "hello", KIT]), false),
            Answer::of_codes(&codes(&[LINK, KIT, KIT]), true),
            Answer::of_codes(&codes(&[LINK]), true),
            found(1, &[2, 1]),
        ]);
        for answer in all {
            assert_eq!(Answer::read(&answer.write()).as_ref(), Some(&answer));
        }
    }

    #[test]
    fn a_kit_leaves_only_if_it_is_wanted() {
        let all = codes(&["https://y3p.app", LINK, KIT]);
        let Answer::Codes(read) = Answer::of_codes(&all, false) else {
            panic!("no codes");
        };
        assert_eq!(read[0], Err(Error::NotRecognised));
        assert_eq!(read[1].as_ref().unwrap().entries.len(), 1);
        assert_eq!(read[2], Err(Error::RecoveryKit));
        assert_eq!(
            Answer::of_codes(&all, true),
            Answer::Kit(KIT.to_owned().into())
        );
        let none = |all: &[&str]| Answer::of_codes(&codes(all), true);
        assert_eq!(none(&[LINK]), Answer::NoKit { has_code: true });
        assert_eq!(none(&[]), Answer::NoKit { has_code: false });
    }

    #[test]
    fn what_no_reader_gives_is_refused() {
        for wrong in [
            found(1, &[0]),
            found(1, &[3]),
            found(1, &[1, 1]),
            found(2000, &[1]),
            Answer::Codes((0..201).map(|_| Err(Error::Damaged)).collect()),
            Answer::Codes(vec![Ok(Found {
                part: Some(Part {
                    export: 1,
                    index: 2,
                    count: 2,
                }),
                ..Found::default()
            })]),
            Answer::Kit("x".repeat(201).into()),
        ] {
            assert_eq!(Answer::read(&wrong.write()), None, "{wrong:?}");
        }
        let Answer::Found(mut long) = found(1, &[]) else {
            return;
        };
        long.entries[0].name = "x".repeat(1025).into();
        assert_eq!(Answer::read(&Answer::Found(long).write()), None);
        for text in ["", "{}", "null", r#"{"Found":{}}"#, r#""Kit""#] {
            assert_eq!(Answer::read(text.as_bytes()), None, "{text}");
        }
    }

    #[test]
    fn a_frame_has_bytes_between_its_rows() {
        let frame = [1, 2, 0, 3, 4];
        assert_eq!(*rows(&frame, 2, 2, 3).unwrap(), [1, 2, 3, 4]);
        assert_eq!(rows(&frame, 2, 3, 3), Err(Error::TooLarge));
        assert_eq!(rows(&frame, 2, 2, 1), Err(Error::TooLarge));
        assert_eq!(rows(&frame, 2, 2, 4), Err(Error::TooLarge));
        assert_eq!(rows(&frame, 9000, 1, 9000), Err(Error::TooLarge));
        assert!(rows(&[], 0, 0, 0).unwrap().is_empty());
    }
}
