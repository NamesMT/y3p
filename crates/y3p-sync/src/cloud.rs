//! What Google Drive and OneDrive have in common: requests with the login of the user.

use std::cell::RefCell;

use serde_json::{Map, Value};
use y3p_client::Problem;
use zeroize::Zeroizing;

use crate::http::{Account, Answer, Ask, Net, Result, bearer};

pub(crate) const MOST_NAMES: usize = 1000;
pub(crate) const MOST_PAGES: usize = 100;
pub(crate) const MOST_JSON: usize = 1024 * 1024;
/// For somebody who has only the kit.
pub(crate) const MOST_VAULTS: usize = 20;

pub(crate) type Json = Map<String, Value>;

pub(crate) struct Session<'a> {
    pub net: Net<'a>,
    account: Account,
    token: RefCell<Option<Zeroizing<String>>>,
}

impl<'a> Session<'a> {
    pub fn new(account: Account, net: Net<'a>) -> Self {
        Self {
            net,
            account,
            token: RefCell::new(None),
        }
    }

    fn token(&self, ended: Option<&str>) -> Result<Zeroizing<String>> {
        if ended.is_none()
            && let Some(token) = &*self.token.borrow()
        {
            return Ok(token.clone());
        }
        self.net.stop.check()?;
        let token = self.net.logins.token(&self.account, ended)?;
        // It goes into a header.
        if token.is_empty() || !token.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(Problem::SignIn.into());
        }
        self.token.replace(Some(token.clone()));
        Ok(token)
    }

    /// Asks once more if the login has ended.
    pub fn send(&self, method: &'static str, url: &str, ask: &Ask<'_>) -> Result<Answer> {
        let token = self.token(None)?;
        let with = |token: &str| {
            let mut headers = ask.headers.clone();
            headers.push(bearer(token));
            let ask = Ask { headers, ..*ask };
            self.net.send(method, url, ask)
        };
        let answer = with(&token)?;
        if answer.status != 401 {
            return Ok(answer);
        }
        with(&self.token(Some(&token))?)
    }
}

/// The text with this key, or an empty one.
pub(crate) fn text<'a>(from: &'a Json, key: &str) -> &'a str {
    from.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// Ids go into addresses and questions.
pub(crate) fn id<'a>(from: &'a Json, key: &str, others: &str) -> Result<&'a str> {
    let id = text(from, key);
    let is_id = (1..=200).contains(&id.len())
        && id
            .chars()
            .all(|char| char.is_ascii_alphanumeric() || others.contains(char));
    if is_id {
        Ok(id)
    } else {
        Err(Problem::NotStorage.into())
    }
}
