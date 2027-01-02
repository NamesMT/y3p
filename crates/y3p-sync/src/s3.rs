//! S3-compatible storage: `spec/sync.md`, section 4.

use y3p_client::{Problem, S3Settings};
use y3p_core::{DeviceId, VaultId};
use zeroize::Zeroizing;

use crate::http::{Answer, Ask, MAX_FILE, Net, Result, hex, random, secret};
use crate::names::{self, decode, query, read_address};
use crate::sign::sign;
use crate::storage::{Expected, Info, List, Storage, Stored, whole};
use crate::time::{self, MINUTE};
use crate::xml::{self, Element};

const MOST_NAMES: usize = 1000;
/// Services may give fewer names in each page than were asked for.
const MOST_PAGES: usize = 100;
/// S3 allows 15 minutes.
const MOST_CLOCK: u64 = 14 * MINUTE;
const MOST_XML: usize = 1024 * 1024;
/// For somebody who has only the kit.
const MOST_VAULTS: usize = 20;

/// A setting of S3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum S3Setting {
    Address,
    Region,
    Bucket,
    Folder,
    KeyId,
    Secret,
    PathStyle,
}

/// What is wrong with the settings that a user typed.
pub fn wrong_setting(settings: &S3Settings) -> Option<S3Setting> {
    let S3Settings {
        address,
        region,
        bucket,
        folder,
        key_id,
        secret,
        path_style,
    } = settings;
    let is_end = |byte: Option<u8>| {
        byte.is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    };
    let is_bucket = (3..=63).contains(&bucket.len())
        && is_end(bucket.bytes().next())
        && is_end(bucket.bytes().next_back())
        && bucket
            .bytes()
            .all(|byte| is_end(Some(byte)) || b".-".contains(&byte))
        && !bucket.contains("..")
        && (*path_style || !bucket.contains('.'));
    let is_region = (1..=50).contains(&region.len())
        && region
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    // Both end up in a header.
    let is_visible = |text: &str| {
        (1..=1024).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_graphic())
    };
    if read_address(address).is_none() {
        Some(S3Setting::Address)
    } else if !is_region {
        Some(S3Setting::Region)
    } else if !is_bucket {
        Some(S3Setting::Bucket)
    } else if bucket_address(settings).is_none() {
        // Such as an IP address with the bucket before it.
        Some(S3Setting::PathStyle)
    } else if !names::is_folder(folder) {
        Some(S3Setting::Folder)
    } else if !is_visible(key_id) || key_id.contains(['/', ',']) {
        Some(S3Setting::KeyId)
    } else if !is_visible(secret) {
        Some(S3Setting::Secret)
    } else {
        None
    }
}

/// The address of the bucket, without `/` at the end.
pub(crate) fn bucket_address(settings: &S3Settings) -> Option<String> {
    let base = read_address(&settings.address)?;
    let bucket = &*settings.bucket;
    let address = if settings.path_style {
        format!("{base}/{bucket}")
    } else {
        let names::Address { scheme, host, path } = names::split(&base)?;
        format!("{scheme}://{bucket}.{host}{path}")
    };
    // It has to be one as it is.
    read_address(&address).filter(|read| *read == address)
}

/// Of one page. With `/` as the delimiter, the answer has only the next parts of the names.
fn list_address(bucket: &str, prefix: &str, delimiter: &str, token: &str) -> String {
    let all = [
        ("continuation-token", token),
        ("delimiter", delimiter),
        ("encoding-type", "url"),
        ("list-type", "2"),
        ("max-keys", "1000"),
        ("prefix", prefix),
    ];
    let all = all.into_iter();
    let values: Vec<_> = all
        .filter(|(name, value)| *name == "prefix" || !value.is_empty())
        .collect();
    let has_path = names::split(bucket).is_some_and(|address| !address.path.is_empty());
    let path = if has_path { "" } else { "/" };
    format!("{bucket}{path}?{}", query(&values))
}

/// The error in an answer. `None` if it is another answer, or none that can be read.
fn error_in(answer: &Answer) -> Option<Element> {
    let text = str::from_utf8(&answer.body).ok()?;
    xml::read(text).ok().filter(|xml| xml.name == "Error")
}

fn code_of(answer: &Answer) -> Option<String> {
    let code = error_in(answer)?.text_in("Code").ok()??.to_owned();
    Some(code)
}

/// What went wrong, by the status and the code in the answer.
fn problem_of(answer: &Answer, net: &Net<'_>) -> crate::Error {
    let status = answer.status;
    let code = code_of(answer);
    let code = code.as_deref().unwrap_or_default();
    let is_far = |time: u64| time.abs_diff(net.now_ms()) > MOST_CLOCK;
    let problem = match (status, code) {
        (_, "NoSuchBucket") => Problem::Gone,
        (_, "RequestTimeTooSkewed") => Problem::Clock,
        // Some services have other words for it.
        (400 | 401 | 403, _) if answer.time_ms().is_some_and(is_far) => Problem::Clock,
        (_, "AuthorizationHeaderMalformed") => Problem::Region,
        // Before the status, which can be 403.
        (507, _) | (_, "QuotaExceeded") => Problem::Full,
        (401 | 403, _) => Problem::Refused,
        (409 | 412, _) => Problem::Conflict,
        (413, _) | (_, "EntityTooLarge") => Problem::TooLarge,
        (429 | 500.., _) | (_, "RequestTimeout") => {
            return answer.problem(Problem::Busy, net);
        }
        _ => Problem::NotStorage,
    };
    problem.into()
}

/// Whether only the object is missing, and not the bucket or the whole service.
fn is_missing(answer: &Answer) -> bool {
    answer.status == 404
        && (answer.body.is_empty()
            || error_in(answer)
                .is_some_and(|error| matches!(error.text_in("Code"), Ok(None | Some("NoSuchKey")))))
}

/// What a list has. `is_whole`: not if there are more names than were asked for.
struct Found {
    /// With its name as it is
    objects: Vec<(String, Element)>,
    prefixes: Vec<String>,
    time_ms: Option<u64>,
    is_whole: bool,
}

struct Bucket<'a> {
    settings: &'a S3Settings,
    address: String,
    net: Net<'a>,
}

type Headers = Vec<(&'static str, Zeroizing<String>)>;

impl<'a> Bucket<'a> {
    fn new(settings: &'a S3Settings, net: Net<'a>) -> Result<Self> {
        let address = bucket_address(settings).filter(|_| wrong_setting(settings).is_none());
        Ok(Self {
            settings,
            address: address.ok_or(Problem::NotStorage)?,
            net,
        })
    }

    fn send(
        &self,
        method: &'static str,
        url: &str,
        headers: Headers,
        body: &[u8],
        most: usize,
    ) -> Result<Answer> {
        let ask = Ask {
            headers: sign(self.settings, method, url, headers, body, self.net.now_ms())?,
            body,
            most,
            wait: None,
        };
        self.net.send(method, url, ask)
    }

    fn url(&self, name: &str) -> String {
        format!("{}/{name}", self.address)
    }

    fn get(&self, name: &str) -> Result<Option<Stored>> {
        let most = MAX_FILE.saturating_add(1);
        let answer = self.send("GET", &self.url(name), vec![], &[], most)?;
        if is_missing(&answer) {
            return Ok(None);
        }
        if answer.status != 200 {
            return Err(problem_of(&answer, &self.net));
        }
        Ok(Some(Stored {
            tag: answer.header("etag").unwrap_or_default().to_owned(),
            bytes: answer.body,
        }))
    }

    fn put(&self, name: &str, bytes: &[u8], headers: Headers) -> Result<()> {
        if bytes.len() > MAX_FILE {
            return Err(Problem::TooLarge.into());
        }
        let answer = self.send("PUT", &self.url(name), headers, bytes, MOST_XML)?;
        // The one that had to be there is gone.
        if answer.status == 404 && code_of(&answer).as_deref() == Some("NoSuchKey") {
            return Err(Problem::Conflict.into());
        }
        if matches!(answer.status, 200 | 201 | 204) {
            Ok(())
        } else {
            Err(problem_of(&answer, &self.net))
        }
    }

    fn delete(&self, name: &str) -> Result<()> {
        let answer = self.send("DELETE", &self.url(name), vec![], &[], MOST_XML)?;
        if matches!(answer.status, 200 | 204) || is_missing(&answer) {
            Ok(())
        } else {
            Err(problem_of(&answer, &self.net))
        }
    }

    /// All names under this prefix, or with `/` only the next parts.
    fn list(&self, prefix: &str, delimiter: &str) -> Result<Found> {
        let wrong = Problem::NotStorage;
        let mut found = Found {
            objects: vec![],
            prefixes: vec![],
            time_ms: None,
            is_whole: false,
        };
        let mut tokens: Vec<String> = vec![];
        for _ in 0..MOST_PAGES {
            let token = tokens.last().map_or("", |token| token);
            let url = list_address(&self.address, prefix, delimiter, token);
            let most = MOST_XML.saturating_add(1);
            let answer = self.send("GET", &url, vec![], &[], most)?;
            if answer.status != 200 {
                return Err(problem_of(&answer, &self.net));
            }
            if answer.body.len() > MOST_XML {
                return Err(wrong.into());
            }
            let page = xml::read(str::from_utf8(&answer.body).map_err(|_| wrong)?)?;
            if page.name != "ListBucketResult" {
                return Err(wrong.into());
            }
            let is_encoded = page.text_in("EncodingType")? == Some("url");
            let name = |element: &Element, name: &str| -> Result<String> {
                let text = element.text_in(name)?.ok_or(wrong)?;
                let read = if is_encoded {
                    decode(text)
                } else {
                    Some(text.to_owned())
                };
                Ok(read.ok_or(wrong)?)
            };
            for prefix in page.all("CommonPrefixes") {
                found.prefixes.push(name(prefix, "Prefix")?);
            }
            let next = page
                .text_in("NextContinuationToken")?
                .unwrap_or_default()
                .to_owned();
            let is_cut = page.text_in("IsTruncated")?;
            let is_last = next.is_empty() && matches!(is_cut, None | Some("false"));
            let has_next = !next.is_empty() && is_cut == Some("true") && !tokens.contains(&next);
            for object in page.children {
                if object.name == "Contents" {
                    found.objects.push((name(&object, "Key")?, object));
                }
            }
            found.time_ms = answer.time_ms();
            let count = found.objects.len().saturating_add(found.prefixes.len());
            if is_last || count > MOST_NAMES {
                found.is_whole = is_last && count <= MOST_NAMES;
                return Ok(found);
            }
            if !has_next {
                return Err(wrong.into());
            }
            tokens.push(next);
        }
        Err(wrong.into())
    }
}

fn info_of(prefix: &str, (name, object): &(String, Element)) -> Result<Option<Info>> {
    let Some(device) = names::device_of(prefix, name) else {
        return Ok(None);
    };
    let size = object.text_in("Size")?.unwrap_or_default();
    let is_number =
        (1..=15).contains(&size.len()) && size.bytes().all(|byte| byte.is_ascii_digit());
    let size = size.parse().ok().filter(|_| is_number);
    Ok(Some(Info {
        device,
        size: size.ok_or(Problem::NotStorage)?,
        tag: object.text_in("ETag")?.unwrap_or_default().to_owned(),
        saved_ms: object.text_in("LastModified")?.and_then(time::read_iso),
    }))
}

pub(crate) struct S3<'a> {
    bucket: Bucket<'a>,
    prefix: String,
    /// Whether the service obeyed conditions when it was tested.
    conditions: bool,
}

impl<'a> S3<'a> {
    pub fn new(
        settings: &'a S3Settings,
        vault: VaultId,
        conditions: bool,
        net: Net<'a>,
    ) -> Result<Self> {
        Ok(Self {
            bucket: Bucket::new(settings, net)?,
            prefix: names::vault_prefix(&settings.folder, vault),
            conditions,
        })
    }

    fn name(&self, device: DeviceId) -> String {
        names::object_name(&self.prefix, device)
    }
}

impl Storage for S3<'_> {
    fn list(&self) -> Result<List> {
        let found = self.bucket.list(&format!("{}devices/", self.prefix), "")?;
        if !found.is_whole {
            return Err(Problem::NotStorage.into());
        }
        let files = found.objects.iter();
        let files = files.filter_map(|object| info_of(&self.prefix, object).transpose());
        whole(files.collect::<Result<_>>()?, found.time_ms)
    }

    fn unknown(&self) -> Result<usize> {
        let objects = self.bucket.list(&self.prefix, "")?.objects;
        let unknown = objects
            .iter()
            .filter(|(name, _)| names::device_of(&self.prefix, name).is_none());
        Ok(unknown.count())
    }

    fn get(&self, device: DeviceId) -> Result<Option<Stored>> {
        self.bucket.get(&self.name(device))
    }

    fn put(&self, device: DeviceId, bytes: &[u8], expected: Expected<'_>) -> Result<()> {
        let headers = match expected {
            Expected::Nothing if self.conditions => vec![("if-none-match", secret("*"))],
            // Without a tag there is nothing to compare.
            Expected::Tag(tag) if self.conditions && !tag.is_empty() => {
                vec![("if-match", secret(tag))]
            }
            _ => vec![],
        };
        self.bucket.put(&self.name(device), bytes, headers)
    }

    fn delete(&self, device: DeviceId, _: &str) -> Result<()> {
        self.bucket.delete(&self.name(device))
    }

    fn tidy(&self) -> Result<()> {
        for (name, _) in self
            .bucket
            .list(&format!("{}test-", self.prefix), "")?
            .objects
        {
            let number = name.strip_prefix(&*self.prefix);
            let number = number.and_then(|name| name.strip_prefix("test-"));
            // As in `test_name`
            if number.is_some_and(|number| names::read_vault(number).is_some()) {
                self.bucket.delete(&name)?;
            }
        }
        Ok(())
    }
}

/// The vaults in the folder, for somebody who has only the kit.
pub(crate) fn vaults(settings: &S3Settings, net: Net<'_>) -> Result<Vec<VaultId>> {
    let start = match &**settings.folder {
        "" => String::new(),
        folder => format!("{folder}/"),
    };
    let found = Bucket::new(settings, net)?.list(&start, "/")?;
    let names = found.prefixes.iter();
    let vaults = names
        .filter_map(|prefix| names::read_vault(prefix.strip_prefix(&*start)?.strip_suffix('/')?));
    Ok(vaults.take(MOST_VAULTS).collect())
}

fn test_name(settings: &S3Settings, vault: VaultId, number: &str) -> String {
    format!(
        "{}test-{number}",
        names::vault_prefix(&settings.folder, vault)
    )
}

/// Whether what is written to one of them is in the other: the same bucket can have two addresses.
pub(crate) fn is_same_bucket(
    here: &S3Settings,
    there: &S3Settings,
    vault: VaultId,
    net: Net<'_>,
) -> Result<bool> {
    let number = hex(&random::<16>()?);
    let first = Bucket::new(here, net)?;
    let name = test_name(here, vault, &number);
    let look = || {
        first.put(&name, &random::<32>()?, vec![])?;
        Bucket::new(there, net)?.get(&test_name(there, vault, &number))
    };
    let found = look();
    let _ = first.delete(&name);
    Ok(found?.is_some())
}

/// Writes, reads, lists and deletes an object of our own beside the files of the vault. An error if
/// the vault could not be kept there. Gives whether the service obeys conditions: then two copies of a
/// device cannot replace each other's file.
pub(crate) fn test(settings: &S3Settings, vault: VaultId, net: Net<'_>) -> Result<bool> {
    let bucket = Bucket::new(settings, net)?;
    let name = test_name(settings, vault, &hex(&random::<16>()?));
    // Writing into a bucket that is not there gives an error without a meaning from some.
    bucket.list(&name, "")?;
    let tested = test_with(&bucket, &name);
    if tested.is_err() {
        let _ = bucket.delete(&name);
    }
    tested
}

fn test_with(bucket: &Bucket<'_>, name: &str) -> Result<bool> {
    let (first, second) = (random::<32>()?, random::<48>()?);
    let condition = |name: &'static str, tag: &str| vec![(name, secret(tag))];
    // The tag, if these bytes are there.
    let look = |bytes: &[u8]| -> Result<Option<String>> {
        let found = bucket.get(name)?;
        Ok(found
            .filter(|found| found.bytes == bytes)
            .map(|found| found.tag))
    };
    // `None`: the service does not know the condition.
    let try_put = |bytes: &[u8], headers: Headers| match bucket.put(name, bytes, headers) {
        Ok(()) => Ok(Some(true)),
        Err(error) if error.is(Problem::Conflict) => Ok(Some(false)),
        Err(error) if error.is(Problem::NotStorage) || error.is(Problem::Busy) => Ok(None),
        Err(error) => Err(error),
    };
    // Whether this is refused and changes nothing.
    let is_refused = |headers: Headers| -> Result<bool> {
        Ok(try_put(&second, headers)? == Some(false) && look(&first)?.is_some())
    };
    let is_new_taken = try_put(&first, condition("if-none-match", "*"))? == Some(true);
    if !is_new_taken {
        bucket.put(name, &first, vec![])?;
    }
    let tag = look(&first)?.ok_or(Problem::NotStorage)?;
    let objects = bucket.list(name, "")?.objects;
    if !matches!(&objects[..], [(found, _)] if found == name) {
        return Err(Problem::NotStorage.into());
    }
    let wrong = "\"00000000000000000000000000000000\"";
    let mut conditions = is_new_taken
        && !tag.is_empty()
        && is_refused(condition("if-match", wrong))?
        && is_refused(condition("if-none-match", "*"))?;
    if conditions {
        // The right one must work too.
        conditions = match bucket.put(name, &second, condition("if-match", &tag)) {
            Ok(()) => look(&second)?.is_some(),
            Err(error) if error.is(Problem::Conflict) => false,
            Err(error) => return Err(error),
        };
    }
    bucket.delete(name)?;
    if bucket.get(name)?.is_some() {
        return Err(Problem::NotStorage.into());
    }
    Ok(conditions)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::Value;
    use y3p_client::S3Settings;

    use super::{S3Setting, bucket_address, list_address, wrong_setting};
    use crate::http::{hex, secret};
    use crate::names::{self, read_address};
    use crate::sign::sign;

    fn bytes(hex: &str) -> Vec<u8> {
        let digits: Vec<_> = hex.chars().map(|char| char.to_digit(16).unwrap()).collect();
        let pairs = digits.chunks(2);
        pairs
            .map(|pair| u8::try_from((pair[0] << 4) | pair[1]).unwrap())
            .collect()
    }

    /// `vectors/sync.json`: its README explains it.
    #[test]
    fn vectors() {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../vectors/sync.json");
        let all: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
        let cases = all["cases"].as_array().unwrap();
        assert!(cases.len() >= 65);
        for case in cases {
            let (input, expect) = (&case["input"], &case["expect"]);
            let text = |name: &str| input[name].as_str().unwrap_or_default();
            let settings = S3Settings {
                address: secret(text("address")),
                region: secret(text("region")),
                bucket: secret(text("bucket")),
                folder: secret(text("folder")),
                key_id: secret(text("key_id")),
                secret: secret(text("secret")),
                path_style: input["path_style"] == true,
            };
            let prefix = || {
                let vault = names::read_vault(text("vault_id")).unwrap();
                names::vault_prefix(text("folder"), vault)
            };
            let device = || names::read_device(text("device_id")).unwrap();
            let name = &case["name"];
            if input.get("method").is_some() {
                let headers = input["headers"].as_array().unwrap().iter();
                let headers = headers.map(|line| {
                    let (name, value) = line.as_str().unwrap().split_once(": ").unwrap();
                    let known = ["range", "if-match", "if-none-match"];
                    let name = known.into_iter().find(|known| *known == name).unwrap();
                    (name, secret(value))
                });
                let time = text("time_ms").parse().unwrap();
                let (method, url, body) = (text("method"), text("url"), bytes(text("body")));
                let signed = sign(&settings, method, url, headers.collect(), &body, time).unwrap();
                let (_, value) = signed.last().unwrap();
                assert_eq!(**value, expect["authorization"], "{name}");
            } else if input.get("bucket").is_some() {
                let bucket = bucket_address(&settings).unwrap();
                let url = if input.get("device_id").is_some() {
                    format!("{bucket}/{}", names::object_name(&prefix(), device()))
                } else {
                    let prefix = format!("{}devices/", prefix());
                    list_address(&bucket, &prefix, "", text("continuation"))
                };
                assert_eq!(url, expect["url"], "{name}");
            } else if input.get("address").is_some() {
                let address = read_address(text("address"));
                assert_eq!(Value::from(address), expect["address"], "{name}");
            } else if input.get("listed").is_some() {
                let device = names::device_of(&prefix(), text("listed"));
                let device = device.map(|device| hex(&device.0));
                assert_eq!(Value::from(device), expect["device_id"], "{name}");
            } else {
                let key = names::is_folder(text("folder"))
                    .then(|| names::object_name(&prefix(), device()));
                assert_eq!(Value::from(key), expect["object_key"], "{name}");
            }
        }
    }

    #[test]
    fn addresses_are_sent_as_every_system_reads_them() {
        for (typed, read) in [
            (" https://a.example:443/ ", Some("https://a.example")),
            ("http://localhost:80/a", Some("http://localhost/a")),
            (
                "https://[2001:DB8::1]:8443",
                Some("https://[2001:db8::1]:8443"),
            ),
            ("https://192.168.1.2", Some("https://192.168.1.2")),
            ("https://127.1", None),
            ("https://0x7f.0.0.1", None),
            ("https://a.example:99999", None),
            ("https://a.example:+1", None),
            ("https://a.example:", None),
            ("https://m\u{fc}ller.example", None),
            ("https://", None),
            ("https://a..example", None),
            ("https://a b.example", None),
        ] {
            assert_eq!(read_address(typed).as_deref(), read, "{typed}");
        }
    }

    #[test]
    fn says_which_setting_is_wrong() {
        let right = || S3Settings {
            address: secret("https://s3.example"),
            region: secret("eu-1"),
            bucket: secret("vaults"),
            folder: secret("y3p"),
            key_id: secret("key"),
            secret: secret("a/b+c"),
            path_style: false,
        };
        type Change = fn(&mut S3Settings);
        let changes: [(Option<S3Setting>, Change); 12] = [
            (None, |_| {}),
            (None, |all| all.folder = secret("")),
            (Some(S3Setting::Address), |all| all.address = secret("s3")),
            (Some(S3Setting::Region), |all| all.region = secret("eu 1")),
            (Some(S3Setting::Bucket), |all| all.bucket = secret("Ab1")),
            (Some(S3Setting::Bucket), |all| all.bucket = secret("a.b")),
            (Some(S3Setting::Bucket), |all| all.bucket = secret("ab-")),
            (Some(S3Setting::PathStyle), |all| {
                all.address = secret("https://10.0.0.1");
            }),
            (Some(S3Setting::Folder), |all| all.folder = secret("a//b")),
            (Some(S3Setting::KeyId), |all| all.key_id = secret("a/b")),
            (Some(S3Setting::Secret), |all| all.secret = secret("a\nb")),
            (Some(S3Setting::Secret), |all| all.secret = secret("")),
        ];
        for (wrong, change) in changes {
            let mut settings = right();
            change(&mut settings);
            assert_eq!(wrong_setting(&settings), wrong);
        }
    }
}
