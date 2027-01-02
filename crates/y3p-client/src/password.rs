//! New passwords: whether one is good enough, and suggestions.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use y3p_core::{Env, Error};
use zeroize::Zeroizing;

/// The lists of the extension. Their licences are beside them.
const COMMON: &str = include_str!("../../../locals/ui/src/first-run/common-passwords.txt");
const WORDS: &str = include_str!("../../../locals/ui/src/generator/eff-large-wordlist.txt");

/// What a password can be made of: small letters, capital letters, digits and symbols. Without `l`, `I`, `O`, `0`
/// and `1`, which look like others.
pub const PASSWORD_KINDS: [&str; 4] = [
    "abcdefghijkmnopqrstuvwxyz",
    "ABCDEFGHJKLMNPQRSTUVWXYZ",
    "23456789",
    "!#$%&*+-=?@_",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strength {
    /// Too short to be used.
    Refused,
    /// The user has to insist on it.
    Weak,
    Fine,
}

/// Of a new master password, by the rules of `locals/ui/src/first-run/password.ts`.
pub fn strength(password: &str) -> Strength {
    static ALL: OnceLock<BTreeSet<&str>> = OnceLock::new();
    let text: Zeroizing<String> = Zeroizing::new(password.nfkc().collect());
    let length = text.chars().count();
    if length < 8 {
        return Strength::Refused;
    }
    let is_word = |part: &&str| {
        let is_letter = |char: char| char.is_alphabetic() || is_combining_mark(char);
        part.chars().count() >= 3 && part.chars().all(is_letter)
    };
    let words = text
        .split([' ', '-', '.', ',', '_'])
        .filter(is_word)
        .count();
    let is_common = || {
        let lower = Zeroizing::new(text.to_lowercase());
        ALL.get_or_init(|| COMMON.lines().collect())
            .contains(lower.as_str())
    };
    if words < 4 && (length < 10 || is_common()) {
        Strength::Weak
    } else {
        Strength::Fine
    }
}

/// Random words. Each has about 13 bits, so 5 are good for a master password.
///
/// # Errors
///
/// `RandomFailed`.
pub fn suggest_words(env: &mut dyn Env, count: usize) -> Result<Zeroizing<String>, Error> {
    let all: Vec<_> = WORDS.lines().collect();
    // None is longer than 9. A text that grows would leave copies.
    let mut text = Zeroizing::new(String::with_capacity(count.saturating_mul(10)));
    for number in 0..count {
        if number > 0 {
            text.push('-');
        }
        text.push_str(pick(env, &all)?);
    }
    Ok(text)
}

/// A password for a website, with at least one of each kind that is chosen from [`PASSWORD_KINDS`].
///
/// # Errors
///
/// `RandomFailed`, and `InvalidValue` if no kind is chosen or there are more of them than characters.
pub fn suggest_password(
    env: &mut dyn Env,
    length: usize,
    kinds: [bool; 4],
) -> Result<Zeroizing<String>, Error> {
    let kinds = PASSWORD_KINDS.into_iter().zip(kinds);
    let kinds: Vec<_> = kinds
        .filter_map(|(kind, is_on)| is_on.then_some(kind))
        .collect();
    if kinds.is_empty() || length < kinds.len() {
        return Err(Error::InvalidValue);
    }
    let all: Vec<_> = kinds.concat().chars().collect();
    // All of the same chance among those that have each kind.
    loop {
        let mut text = Zeroizing::new(String::with_capacity(length));
        for _ in 0..length {
            text.push(*pick(env, &all)?);
        }
        if kinds
            .iter()
            .all(|kind| text.contains(|char| kind.contains(char)))
        {
            return Ok(text);
        }
    }
}

/// One of them, each with the same chance.
fn pick<'a, T>(env: &mut dyn Env, from: &'a [T]) -> Result<&'a T, Error> {
    let count = u32::try_from(from.len()).map_err(|_| Error::InvalidValue)?;
    // Those above the last whole multiple would make the first ones more likely.
    let rest = u32::MAX.checked_rem(count).ok_or(Error::InvalidValue)?;
    let limit = u32::MAX.saturating_sub(rest);
    loop {
        let mut bytes = [0; 4];
        env.fill_random(&mut bytes)?;
        let number = u32::from_le_bytes(bytes);
        if number < limit {
            let index = number
                .checked_rem(count)
                .and_then(|index| usize::try_from(index).ok());
            return index
                .and_then(|index| from.get(index))
                .ok_or(Error::InvalidValue);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{PASSWORD_KINDS, Strength, WORDS, strength, suggest_password, suggest_words};
    use crate::System;

    #[test]
    fn a_new_password_is_judged_as_in_the_extension() {
        for (password, expected) in [
            ("", Strength::Refused),
            ("1234567", Strength::Refused),
            ("12345678", Strength::Weak),
            ("Qwertyuiop", Strength::Weak),
            ("xk4-2v9qb", Strength::Weak),
            ("xk4-2v9qbz", Strength::Fine),
            ("one two six ten", Strength::Fine),
            // 2 characters, written as 8
            ("ａ\u{301}", Strength::Refused),
        ] {
            assert_eq!(strength(password), expected, "{password}");
        }
    }

    #[test]
    fn suggestions_are_random_and_good() {
        let words = |count| suggest_words(&mut System, count).unwrap();
        assert_eq!(strength(&words(5)), Strength::Fine);
        assert_ne!(words(5), words(5));
        assert_eq!(WORDS.lines().count(), 7776);
        assert!(WORDS.lines().all(|word| word.len() <= 9));
        // Some of the words have a hyphen too.
        assert!(words(10).split('-').count() >= 10);

        let has = |password: &str, kind: &str| password.contains(|char| kind.contains(char));
        let mut counts = BTreeMap::new();
        for _ in 0..3000 {
            let password = suggest_password(&mut System, 20, [true; 4]).unwrap();
            assert_eq!(password.len(), 20);
            assert!(PASSWORD_KINDS.iter().all(|kind| has(&password, kind)));
            for char in password.chars() {
                *counts.entry(char).or_insert(0_u32) += 1;
            }
        }
        assert_eq!(counts.len(), PASSWORD_KINDS.concat().len());
        // About 870 each, and a little more of the rare kinds
        assert!(counts.values().all(|count| (650..1150).contains(count)));
    }

    #[test]
    fn a_password_has_only_the_kinds_that_were_chosen() {
        for (at, kind) in PASSWORD_KINDS.iter().enumerate() {
            let mut kinds = [false; 4];
            kinds[at] = true;
            let password = suggest_password(&mut System, 64, kinds).unwrap();
            assert_eq!(password.len(), 64);
            assert!(password.chars().all(|char| kind.contains(char)));
        }
        assert_eq!(
            suggest_password(&mut System, 8, [true; 4]).unwrap().len(),
            8
        );
        for (length, kinds) in [(20, [false; 4]), (3, [true; 4])] {
            let refused = suggest_password(&mut System, length, kinds);
            assert_eq!(refused, Err(y3p_core::Error::InvalidValue));
        }
    }
}
