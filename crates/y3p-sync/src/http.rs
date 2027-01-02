//! What goes over the network. The app sends it with what its system has.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use base64ct::{Base64UrlUnpadded, Encoding};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use y3p_client::Problem;
use y3p_core::Env;
use zeroize::Zeroizing;

use crate::{Error, time};

pub(crate) type Result<T, E = Error> = std::result::Result<T, E>;

/// The most bytes of a file. One more of a download is enough for the core to refuse it.
pub(crate) const MAX_FILE: usize = 4 * 1024 * 1024;

/// How long an answer can take to begin, and then to go on.
const IDLE: Duration = Duration::from_secs(30);
/// For a whole request. Nobody says how far a file that is sent is.
const LONGEST: Duration = Duration::from_secs(300);

/// Sends one request and waits for the answer.
///
/// - It uses TLS with the certificates that the system trusts.
/// - **It never follows a redirect:** that could lead the login or the file to somebody else. The
///   answer with the redirect is given as it is.
/// - It sends the address exactly as it is, no header that could tell who the user is, and no cookies. It
///   stores nothing.
/// - It ends when `stop` says so. This crate looks at that only between requests.
pub trait Http: Send + Sync {
    /// # Errors
    ///
    /// Why there is no answer, or only a part of it.
    fn send(&self, request: &Request<'_>, stop: &Stop) -> Result<Answer, NoAnswer>;
}

/// One request. Its headers and its address can have a login.
pub struct Request<'a> {
    /// `GET`, `POST`, `PUT`, `PATCH` or `DELETE`
    pub method: &'static str,
    pub url: &'a str,
    pub headers: Vec<(&'static str, Zeroizing<String>)>,
    pub body: &'a [u8],
    /// Reading ends after so many bytes of the answer, and what is there by then is the answer.
    pub most: usize,
    /// For the answer to begin. Then it must go on all the time: 30 seconds without a byte are `Slow`.
    pub wait: Duration,
    /// For all of it
    pub longest: Duration,
}

/// Leaves out everything that can have a login.
impl fmt::Debug for Request<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Request")
            .field("method", &self.method)
            .finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub struct Answer {
    pub status: u16,
    /// The names in any case.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// Why there is no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoAnswer {
    /// Nobody could be reached, or the connection broke.
    Offline,
    /// The answer did not come in time, or stopped.
    Slow,
    /// [`Stop`] said so.
    Stopped,
}

/// Ends what is going on, from any thread. What is being saved is still saved.
#[derive(Clone, Debug, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    pub(crate) fn check(&self) -> Result<()> {
        if self.is_stopped() {
            Err(Error::Stopped)
        } else {
            Ok(())
        }
    }
}

/// A service where each device signs in by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cloud {
    GoogleDrive,
    OneDrive,
}

/// Whoever is signed in at one.
#[derive(Clone, PartialEq, Eq)]
pub struct Account {
    pub cloud: Cloud,
    pub id: Zeroizing<String>,
    /// For people.
    pub name: Zeroizing<String>,
}

/// The logins at Google and Microsoft. Signing in is up to the app.
pub trait Logins: Send + Sync {
    /// An access token for this account. `ended`: one that the storage refused, so another one is
    /// wanted.
    ///
    /// # Errors
    ///
    /// `SignIn` if only the user can help, or why there is none now.
    fn token(&self, account: &Account, ended: Option<&str>) -> Result<Zeroizing<String>, Problem>;
}

/// For an app without them.
pub struct NoLogins;

impl Logins for NoLogins {
    fn token(&self, _: &Account, _: Option<&str>) -> Result<Zeroizing<String>, Problem> {
        Err(Problem::SignIn)
    }
}

/// The only way to the network.
#[derive(Clone, Copy)]
pub(crate) struct Net<'a> {
    pub http: &'a dyn Http,
    pub logins: &'a dyn Logins,
    pub stop: &'a Stop,
    pub env: &'a dyn Env,
}

/// What differs between requests.
#[derive(Default)]
pub(crate) struct Ask<'a> {
    pub headers: Vec<(&'static str, Zeroizing<String>)>,
    pub body: &'a [u8],
    pub most: usize,
    pub wait: Option<Duration>,
}

impl Net<'_> {
    pub fn send(&self, method: &'static str, url: &str, ask: Ask<'_>) -> Result<Answer> {
        self.stop.check()?;
        let Ask {
            headers,
            body,
            most,
            wait,
        } = ask;
        if body.len() > MAX_FILE.saturating_add(1024) {
            return Err(Problem::TooLarge.into());
        }
        // Nobody answers before a file is sent.
        let usual = if body.len() > 4096 { LONGEST } else { IDLE };
        let request = Request {
            method,
            url,
            headers,
            body,
            most,
            wait: wait.unwrap_or(usual),
            longest: LONGEST,
        };
        let sent = self.http.send(&request, self.stop);
        self.stop.check()?;
        let mut answer = sent.map_err(|why| match why {
            NoAnswer::Offline => Problem::Offline.into(),
            NoAnswer::Slow => Problem::Slow.into(),
            NoAnswer::Stopped => Error::Stopped,
        })?;
        if (300..400).contains(&answer.status) {
            return Err(Problem::NotStorage.into());
        }
        answer.body.truncate(most);
        Ok(answer)
    }

    pub fn now_ms(&self) -> u64 {
        self.env.now_ms()
    }
}

impl Answer {
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut headers = self.headers.iter();
        let found = headers.find(|(other, _)| other.eq_ignore_ascii_case(name))?;
        Some(&found.1)
    }

    /// The clock of the storage.
    pub(crate) fn time_ms(&self) -> Option<u64> {
        time::read_http(self.header("date")?)
    }

    /// From `Retry-After`, which can also be a date. At most an hour.
    fn wait_ms(&self, now_ms: u64) -> u64 {
        let text = self.header("retry-after").unwrap_or_default();
        let wait = match text.parse::<u64>() {
            Ok(seconds) => seconds.saturating_mul(1000),
            Err(_) => time::read_http(text).map_or(0, |time| time.saturating_sub(now_ms)),
        };
        wait.min(time::HOUR)
    }

    pub(crate) fn problem(&self, problem: Problem, net: &Net<'_>) -> Error {
        Error::Storage {
            problem,
            wait_ms: self.wait_ms(net.now_ms()),
        }
    }

    /// `None` if it is no JSON object.
    pub(crate) fn json(&self) -> Option<Map<String, Value>> {
        match serde_json::from_slice(&self.body).ok()? {
            Value::Object(object) => Some(object),
            _ => None,
        }
    }
}

pub(crate) fn secret(text: impl Into<String>) -> Zeroizing<String> {
    Zeroizing::new(text.into())
}

pub(crate) fn bearer(token: &str) -> (&'static str, Zeroizing<String>) {
    ("authorization", secret(format!("Bearer {token}")))
}

pub(crate) fn sum(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn base64url(bytes: &[u8]) -> String {
    Base64UrlUnpadded::encode_string(bytes)
}

pub(crate) fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    y3p_client::System.fill_random(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use y3p_client::{Problem, System};

    use super::{Answer, Ask, Http, MAX_FILE, Net, NoAnswer, NoLogins, Request, Result, Stop};
    use crate::Error;
    use crate::time::HOUR;

    /// Gives this to everybody.
    struct Fixed(Result<Answer, NoAnswer>);

    impl Http for Fixed {
        fn send(&self, _: &Request<'_>, _: &Stop) -> Result<Answer, NoAnswer> {
            self.0.clone()
        }
    }

    fn answer(status: u16, headers: &[(&str, &str)]) -> Answer {
        let headers = headers.iter();
        Answer {
            status,
            headers: headers
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
            body: vec![0; 20],
        }
    }

    fn send(given: Result<Answer, NoAnswer>, body: &[u8], stop: &Stop) -> Result<Answer> {
        let net = Net {
            http: &Fixed(given),
            logins: &NoLogins,
            stop,
            env: &System,
        };
        let ask = Ask {
            body,
            most: 10,
            ..Ask::default()
        };
        net.send("GET", "https://a.example", ask)
    }

    #[test]
    fn a_redirect_is_no_answer_and_a_long_one_is_cut() {
        let stop = Stop::default();
        for status in [301, 302, 303, 307, 308] {
            let to = [("Location", "https://b.example")];
            let sent = send(Ok(answer(status, &to)), b"", &stop);
            assert!(sent.is_err_and(|error| error.is(Problem::NotStorage)));
        }
        let sent = send(Ok(answer(200, &[])), b"", &stop).unwrap();
        assert_eq!(sent.body.len(), 10);
        let large = vec![0; MAX_FILE + 2000];
        let sent = send(Ok(answer(200, &[])), &large, &stop);
        assert!(sent.is_err_and(|error| error.is(Problem::TooLarge)));
        for (why, problem) in [
            (NoAnswer::Offline, Problem::Offline),
            (NoAnswer::Slow, Problem::Slow),
        ] {
            assert!(send(Err(why), b"", &stop).is_err_and(|error| error.is(problem)));
        }
        stop.stop();
        let sent = send(Ok(answer(200, &[])), b"", &stop);
        assert!(sent.is_err_and(|error| error == Error::Stopped));
    }

    #[test]
    fn waits_as_long_as_the_storage_asks_but_at_most_an_hour() {
        // Sat, 02 Jan 2027 00:00:00 GMT
        let now = 1_798_848_000_000;
        for (said, wait) in [
            ("5", 5000),
            ("Sat, 02 Jan 2027 00:01:00 GMT", 60_000),
            ("Fri, 01 Jan 2027 00:00:00 GMT", 0),
            ("99999999999999999999", 0),
            ("1e3", 0),
            ("7200", HOUR),
        ] {
            let given = answer(503, &[("Retry-After", said)]);
            assert_eq!(given.wait_ms(now), wait, "{said}");
        }
    }

    #[test]
    fn says_nothing_of_a_request_in_an_error() {
        let request = Request {
            method: "GET",
            url: "https://a.example/hidden",
            headers: vec![super::bearer("hidden")],
            body: b"hidden",
            most: 0,
            wait: super::IDLE,
            longest: super::IDLE,
        };
        assert!(!format!("{request:?}").contains("hidden"));
    }
}
