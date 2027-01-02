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

/// Without `l`, `I`, `O`, `0` and `1`, which look like others.
const KINDS: [&[u8]; 4] = [
    b"abcdefghijkmnopqrstuvwxyz",
    b"ABCDEFGHJKLMNPQRSTUVWXYZ",
    b"23456789",
    b"!#$%&*+-=?@_",
];
const LENGTH: usize = 20;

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

/// 5 random words for a master password: about 64 bits.
///
/// # Errors
///
/// `RandomFailed`.
pub fn suggest_words(env: &mut dyn Env) -> Result<Zeroizing<String>, Error> {
    let all: Vec<_> = WORDS.lines().collect();
    let mut text = Zeroizing::new(String::with_capacity(64));
    for number in 0..5 {
        if number > 0 {
            text.push('-');
        }
        text.push_str(pick(env, &all)?);
    }
    Ok(text)
}

/// A password for a website: 20 characters, with at least one of each kind.
///
/// # Errors
///
/// `RandomFailed`.
pub fn suggest_password(env: &mut dyn Env) -> Result<Zeroizing<String>, Error> {
    let all = KINDS.concat();
    // All of the same chance among those that have each kind.
    loop {
        let mut text = Zeroizing::new(String::with_capacity(LENGTH));
        for _ in 0..LENGTH {
            text.push(char::from(*pick(env, &all)?));
        }
        let has = |kind: &[u8]| text.bytes().any(|byte| kind.contains(&byte));
        if KINDS.into_iter().all(has) {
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

    use super::{KINDS, Strength, WORDS, strength, suggest_password, suggest_words};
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
        let words = suggest_words(&mut System).unwrap();
        assert_eq!(strength(&words), Strength::Fine);
        assert_ne!(words, suggest_words(&mut System).unwrap());
        assert_eq!(WORDS.lines().count(), 7776);

        let mut counts = BTreeMap::new();
        for _ in 0..3000 {
            let password = suggest_password(&mut System).unwrap();
            assert_eq!(password.len(), 20);
            for kind in KINDS {
                assert!(password.bytes().any(|byte| kind.contains(&byte)));
            }
            for byte in password.bytes() {
                *counts.entry(byte).or_insert(0_u32) += 1;
            }
        }
        assert_eq!(counts.len(), KINDS.concat().len());
        // About 870 each, and a little more of the rare kinds
        assert!(counts.values().all(|count| (650..1150).contains(count)));
    }
}
