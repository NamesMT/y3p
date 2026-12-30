//! The values in requests: ids, secrets and hashes, each with only one way to write it.

use base64ct::{Base64UrlUnpadded, Encoding};
use ctutils::CtEq;
use rusqlite::ToSql;
use rusqlite::types::{Assign, FromSql, FromSqlResult, ValueRef};
use sha2::{Digest, Sha256};

/// An id as lower-case hex. It has no `Debug`, because logs never have an id.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Id<const N: usize>([u8; N]);

pub type VaultId = Id<16>;
pub type DeviceId = Id<8>;

impl<const N: usize> Id<N> {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut digits = text.bytes().map(|digit| match digit {
            b'0'..=b'9' => digit.checked_sub(b'0'),
            b'a'..=b'f' => digit.checked_sub(b'a')?.checked_add(10),
            _ => None,
        });
        let mut id = [0; N];
        for byte in &mut id {
            let high = digits.next()??;
            let low = digits.next()??;
            *byte = high.checked_mul(16)?.checked_add(low)?;
        }
        digits.next().is_none().then_some(Self(id))
    }

    #[must_use]
    pub fn text(&self) -> String {
        self.0.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[must_use]
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.0
    }
}

/// A SHA-256: of a stored file, or of a code or token, of which nothing else is kept.
#[derive(Clone, Copy)]
pub struct Hash([u8; 32]);

impl Hash {
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }

    /// That of a code or token: 32 bytes in base64url.
    #[must_use]
    pub fn of_secret(text: &str) -> Option<Self> {
        Some(Self::of(&bytes(text)?))
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        bytes(text).map(Self)
    }

    #[must_use]
    pub fn text(&self) -> String {
        encode(&self.0)
    }

    /// Compares in constant time.
    #[must_use]
    pub fn same(&self, other: &Self) -> bool {
        self.0.ct_eq(&other.0).to_bool()
    }

    /// For the counters in memory.
    pub(crate) fn key(&self) -> [u8; 32] {
        self.0
    }
}

/// Bytes in base64url without `=`.
pub(crate) fn encode(bytes: &[u8]) -> String {
    Base64UrlUnpadded::encode_string(bytes)
}

fn bytes(text: &str) -> Option<[u8; 32]> {
    let mut bytes = [0; 32];
    let length = Base64UrlUnpadded::decode(text, &mut bytes).ok()?.len();
    (length == bytes.len()).then_some(bytes)
}

impl<const N: usize> ToSql for Id<N> {
    fn to_sql(&self, to: Assign<'_>) -> rusqlite::Result<()> {
        self.0.to_sql(to)
    }
}

impl<const N: usize> FromSql for Id<N> {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        FromSql::column_result(value).map(Self)
    }
}

impl ToSql for Hash {
    fn to_sql(&self, to: Assign<'_>) -> rusqlite::Result<()> {
        self.0.to_sql(to)
    }
}

impl FromSql for Hash {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        FromSql::column_result(value).map(Self)
    }
}

#[cfg(test)]
mod tests {
    use super::{Hash, Id};

    #[test]
    fn an_id_has_one_form() {
        assert!(Id::<2>::parse("a10f").is_some_and(|id| id.text() == "a10f"));
        for text in ["", "a1", "a10", "a10f0", "a10f00", "A10F", "a1 f", "a1é"] {
            assert!(Id::<2>::parse(text).is_none(), "{text}");
        }
    }

    #[test]
    fn a_secret_has_one_form() {
        let zeros = "A".repeat(43);
        assert!(Hash::of_secret(&zeros).is_some_and(|hash| hash.same(&Hash::of(&[0; 32]))));
        for text in [
            "",
            &"A".repeat(42),
            &"A".repeat(44),
            // The unused bits at the end are not zero.
            &format!("{}B", "A".repeat(42)),
            &format!("{}=", "A".repeat(43)),
            &format!("{}+", "A".repeat(42)),
            &format!("{} ", "A".repeat(42)),
        ] {
            assert!(Hash::of_secret(text).is_none(), "{text}");
        }
    }
}
