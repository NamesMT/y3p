//! What was read, on its way into a vault. Another process reads pictures, links and files, because they can
//! be hostile, and this takes its answers. The rules are those of `locals/app/src/useImport.ts`.

mod entry;
mod look;
#[cfg(test)]
mod tests;

use y3p_core::{Env, Error};
use y3p_import::{Answer, Found, Part, Reason, Refused};

use crate::Form;
use entry::{Entry, form_of, prepare};

pub use entry::HasPasskey;
pub use look::{Detail, Here, Row, Why};

/// An import into one vault, until the user gives up or the vault locks: then it is dropped, and with it all
/// that was read.
#[derive(Default)]
pub struct Import {
    /// Only a file of authenticator.cc can have several passwords.
    is_authenticator: bool,
    file: FileFacts,
    /// For a form, and not for the list
    single: Option<Form>,
    /// The parts of an export of Google Authenticator in their order, or only one without a number
    groups: Vec<Group>,
    /// Nobody knows whether the last [`Import::add`] was saved.
    is_unsure: bool,
    /// Columns or lists of the file that y3p does not read
    unread: Vec<String>,
}

#[derive(Clone, Copy, Default)]
struct FileFacts {
    had_password: bool,
    is_json: bool,
}

struct Group {
    part: Option<Part>,
    /// It is in the vault, and its places are gone.
    is_saved: bool,
    places: Vec<Place>,
}

/// An entry, in the order of the file.
enum Place {
    Entry(Box<Entry>),
    Refused(Refused),
}

/// What was read.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// The codes of a picture, or of a frame of the camera
    Codes,
    Links,
    File {
        /// The name ends with `.json`.
        is_json: bool,
        had_password: bool,
        /// Another password, for the entries that the first one did not open
        is_again: bool,
    },
}

/// What comes next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// [`Import::take_form`] has a single code.
    Form,
    /// [`Import::rows`] has the list.
    List,
    /// A part of an export. Others are still missing.
    Part,
    NeedsPassword,
    WrongPassword,
    /// The list is as it was: the file could not be read again, or is another one now.
    NotReadAgain,
    FileChanged,

    // The rest is why nothing came of it.
    /// No code in the picture
    Nothing,
    /// A code with something else in it
    NotSetup,
    NotPicture,
    NotLink,
    NotBackup,
    Kit,
    /// A part that was read before
    Repeated,
    OtherExport,
    Newer,
    OnlyForAccount,
    TooLarge,
    Damaged,
    Failed,
}

impl Import {
    pub fn new(is_authenticator: bool) -> Self {
        Self {
            is_authenticator,
            ..Self::default()
        }
    }

    /// Takes the answer of the process that reads.
    ///
    /// # Errors
    ///
    /// Only `RandomFailed`.
    pub fn take(
        &mut self,
        env: &mut impl Env,
        input: Input,
        answer: &[u8],
    ) -> Result<Outcome, Error> {
        match (Answer::read(answer), input) {
            (Some(Answer::Codes(codes)), Input::Codes) => self.take_codes(env, codes),
            (Some(Answer::Found(found)), Input::Links) => self.take_codes(env, vec![Ok(found)]),
            (
                Some(Answer::Found(found)),
                Input::File {
                    is_json,
                    had_password,
                    is_again,
                },
            ) => {
                self.file = FileFacts {
                    had_password,
                    is_json,
                };
                if is_again {
                    self.join_password(env, found)
                } else {
                    self.show(env, found)
                }
            }
            (Some(Answer::Failed(error)), input) => Ok(outcome_of(error, input)),
            _ => Ok(Outcome::Failed),
        }
    }

    fn take_codes(
        &mut self,
        env: &mut impl Env,
        codes: Vec<Result<Found, y3p_import::Error>>,
    ) -> Result<Outcome, Error> {
        let has_kit = codes.contains(&Err(y3p_import::Error::RecoveryKit));
        let problem = match codes.iter().any(Result::is_err) {
            _ if has_kit => Outcome::Kit,
            true => Outcome::NotSetup,
            false => Outcome::Nothing,
        };
        let found = codes.into_iter().flatten();
        let (parts, plain): (Vec<_>, Vec<_>) = found.partition(|found| found.part.is_some());
        if parts.is_empty() && self.scanned().is_none() {
            return if plain.is_empty() {
                Ok(problem)
            } else {
                self.offer(env, merged(plain))
            };
        }
        let mut answers = Vec::new();
        for part in parts {
            answers.push(self.add_part(env, part)?);
        }
        if answers.contains(&Outcome::Part) {
            let is_whole = self
                .scanned()
                .is_some_and(|(scanned, count)| u32::try_from(scanned.len()) == Ok(count));
            return Ok(if is_whole {
                Outcome::List
            } else {
                Outcome::Part
            });
        }
        let other = if plain.is_empty() {
            problem
        } else {
            Outcome::OtherExport
        };
        Ok(answers.first().copied().unwrap_or(other))
    }

    /// A single code gets a form, and everything else the list.
    fn offer(&mut self, env: &mut impl Env, found: Found) -> Result<Outcome, Error> {
        if let ([item], []) = (&*found.entries, &*found.refused)
            && let Some(form) = form_of(item)
        {
            self.single = Some(form);
            return Ok(Outcome::Form);
        }
        self.show(env, found)
    }

    fn show(&mut self, env: &mut impl Env, mut found: Found) -> Result<Outcome, Error> {
        let unread = std::mem::take(&mut found.unread);
        self.unread = unread.iter().map(|name| name.to_string()).collect();
        self.groups = vec![Group {
            part: None,
            is_saved: false,
            places: places(env, found)?,
        }];
        Ok(Outcome::List)
    }

    /// The same one again changes nothing. The id of an export is a random number, so two can have the same:
    /// then nothing may be called repeated.
    fn add_part(&mut self, env: &mut impl Env, found: Found) -> Result<Outcome, Error> {
        let Some(part) = found.part else {
            return Ok(Outcome::Failed);
        };
        // Those without a number are another import.
        self.groups.retain(|group| group.part.is_some());
        let is_other = |group: &Group| {
            group
                .part
                .is_some_and(|first| (first.export, first.count) != (part.export, part.count))
        };
        if self.groups.iter().any(is_other) {
            return Ok(Outcome::OtherExport);
        }
        let places = places(env, found)?;
        let index = |group: &Group| group.part.map(|part| part.index);
        match self.groups.binary_search_by_key(&Some(part.index), index) {
            Ok(at) => {
                let same = self.groups.get(at);
                let is_same = same.is_some_and(|same| {
                    let (held, new) = (entries_in(&same.places), entries_in(&places));
                    same.is_saved || held.map(|one| &one.new).eq(new.map(|one| &one.new))
                });
                Ok(if is_same {
                    Outcome::Repeated
                } else {
                    Outcome::OtherExport
                })
            }
            Err(at) => {
                let group = Group {
                    part: Some(part),
                    is_saved: false,
                    places,
                };
                self.groups.insert(at, group);
                Ok(Outcome::Part)
            }
        }
    }

    /// One file, read with two passwords. What the first one opened stays. An entry that cannot be imported gets
    /// its real reason from the password that opens it.
    fn join_password(&mut self, env: &mut impl Env, found: Found) -> Result<Outcome, Error> {
        let others = places(env, found)?;
        let count = self.locked();
        let Some(Group { places, .. }) = self.groups.first_mut() else {
            return Ok(Outcome::FileChanged);
        };
        if places.len() != others.len() {
            return Ok(Outcome::FileChanged);
        }
        for (place, other) in places.iter_mut().zip(others) {
            if let Place::Refused(refused) = place
                && (refused.reason == Reason::Unreadable || matches!(other, Place::Entry(_)))
            {
                *place = other;
            }
        }
        Ok(if self.locked() == count {
            Outcome::WrongPassword
        } else {
            Outcome::List
        })
    }

    /// The single code, once. It goes in a draft before anybody sees it.
    pub fn take_form(&mut self) -> Option<Form> {
        self.single.take()
    }

    /// The numbers of the parts of an export that were read, counted from 1, and how many there are. The count
    /// comes from the code: never loop over it.
    pub fn scanned(&self) -> Option<(Vec<u32>, u32)> {
        let parts = self.groups.iter().filter_map(|group| group.part);
        let scanned: Vec<_> = parts.map(|part| part.index.saturating_add(1)).collect();
        let count = self.groups.first()?.part?.count;
        Some((scanned, count))
    }

    /// Of a file
    pub fn unread(&self) -> &[String] {
        &self.unread
    }

    /// How many entries may need another password
    pub fn locked(&self) -> usize {
        self.refused().filter(|one| self.may_be_locked(one)).count()
    }

    /// One that did not open looks like a damaged one.
    fn may_be_locked(&self, refused: &Refused) -> bool {
        self.is_authenticator && self.file.had_password && refused.reason == Reason::Unreadable
    }

    fn why(&self, refused: &Refused) -> Why {
        if self.may_be_locked(refused) {
            Why::OtherPassword
        } else if self.is_authenticator && !self.file.is_json && refused.reason == Reason::Secret {
            Why::SecretInText
        } else {
            Why::Reason(refused.reason)
        }
    }

    /// Replace the selection in one pass, even for a large file.
    pub fn select(&mut self, chosen: &[u32]) {
        let chosen: std::collections::BTreeSet<_> = chosen.iter().copied().collect();
        for (index, place) in self.places_mut().enumerate() {
            if let Place::Entry(entry) = place {
                entry.choice = Some(u32::try_from(index).is_ok_and(|i| chosen.contains(&i)));
            }
        }
    }

    /// The user wants this one, or not. That stays when the list changes.
    pub fn choose(&mut self, index: usize, is_chosen: bool) {
        if let Some(Place::Entry(entry)) = self.places_mut().nth(index) {
            entry.choice = Some(is_chosen);
        }
    }

    /// What was added is saved. Only which parts of an export were read stays, for those that are missing.
    pub fn finish(&mut self) {
        self.groups.retain(|group| group.part.is_some());
        for group in &mut self.groups {
            group.is_saved = true;
            group.places.clear();
        }
    }

    /// Nobody knows whether what was added is saved: the next list does not propose what is there.
    pub fn doubt(&mut self) {
        self.is_unsure = true;
    }

    fn places(&self) -> impl Iterator<Item = &Place> {
        self.groups.iter().flat_map(|group| &group.places)
    }

    fn places_mut(&mut self) -> impl Iterator<Item = &mut Place> {
        self.groups.iter_mut().flat_map(|group| &mut group.places)
    }

    fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.groups
            .iter()
            .flat_map(|group| entries_in(&group.places))
    }

    fn refused(&self) -> impl Iterator<Item = &Refused> {
        self.places().filter_map(|place| match place {
            Place::Refused(refused) => Some(refused),
            Place::Entry(_) => None,
        })
    }
}

fn entries_in(places: &[Place]) -> impl Iterator<Item = &Entry> {
    places.iter().filter_map(|place| match place {
        Place::Entry(entry) => Some(&**entry),
        Place::Refused(_) => None,
    })
}

/// In the order of the file
fn places(env: &mut impl Env, found: Found) -> Result<Vec<Place>, Error> {
    let mut entries = found.entries.into_iter();
    let mut places = Vec::new();
    let mut refused = found.refused;
    refused.sort_by_key(|one| one.position);
    for one in refused {
        while places.len().saturating_add(1) < one.position
            && let Some(entry) = entries.next()
        {
            places.push(Place::Entry(prepare(env, entry)?.into()));
        }
        places.push(Place::Refused(one));
    }
    for entry in entries {
        places.push(Place::Entry(prepare(env, entry)?.into()));
    }
    Ok(places)
}

/// Everything in them as one.
fn merged(all: Vec<Found>) -> Found {
    let mut merged = Found::default();
    for found in all {
        let before = merged.entries.len().saturating_add(merged.refused.len());
        merged.entries.extend(found.entries);
        merged
            .refused
            .extend(found.refused.into_iter().map(|one| Refused {
                position: one.position.saturating_add(before),
                ..one
            }));
    }
    merged
}

fn outcome_of(error: y3p_import::Error, input: Input) -> Outcome {
    use y3p_import::Error;
    if let Input::File { is_again: true, .. } = input {
        return match error {
            Error::WrongPassword => Outcome::WrongPassword,
            _ => Outcome::NotReadAgain,
        };
    }
    match error {
        Error::NotRecognised => match input {
            Input::Codes => Outcome::NotPicture,
            Input::Links => Outcome::NotLink,
            Input::File { .. } => Outcome::NotBackup,
        },
        Error::RecoveryKit => Outcome::Kit,
        Error::NeedsPassword => Outcome::NeedsPassword,
        Error::OnlyForAccount => Outcome::OnlyForAccount,
        Error::WrongPassword => Outcome::WrongPassword,
        Error::NeedsNewerVersion => Outcome::Newer,
        Error::TooLarge => Outcome::TooLarge,
        Error::Damaged => Outcome::Damaged,
        Error::OutOfMemory => Outcome::Failed,
    }
}
