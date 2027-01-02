//! Which website an entry belongs to ("Website addresses" in `spec/format.md`, section 8), by the rules
//! of `packages/core/src/website.ts` and `locals/app/src/fill/match.ts`. Both sides run the cases in
//! `locals/app/src/fill/match.cases.json`.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use url::Url;
use zeroize::Zeroizing;

/// The only hosts that may use `http`: this device.
const LOCAL_HOSTS: [&str; 2] = ["localhost", "127.0.0.1"];

/// From `build.rs`.
const SUFFIXES: &str = include_str!(concat!(env!("OUT_DIR"), "/public-suffixes.txt"));

/// The written form of an address that a user typed, as a browser writes an origin. `None` if this
/// cannot be a website.
///
/// Text without `://` gets `https://` in front, and the two hosts of this device get `http://`. The
/// core stores any text, so every address of a form goes through this.
pub fn website_address(text: &str) -> Option<String> {
    let url = parse(text)?;
    let host = host_of(&url);
    if host.is_empty() || host.ends_with('.') {
        return None;
    }
    let scheme = url.scheme();
    if scheme != "https" && !(scheme == "http" && LOCAL_HOSTS.contains(&host)) {
        return None;
    }
    let port = url.port().map(|port| format!(":{port}"));
    Some(format!("{scheme}://{host}{}", port.unwrap_or_default()))
}

/// The origin that a browser on Android gives with a request, in the form that everything here and the
/// core want. Chrome adds a final `/`. `None` for any other form: then the client leaves the request to the browser.
pub fn browser_origin(given: &str) -> Option<&str> {
    let origin = given.strip_suffix('/').unwrap_or(given);
    written(origin).map(|_| origin)
}

/// Whether one of these websites of an entry covers an origin. The origin has to come from the browser,
/// never from the page: see [`browser_origin`].
pub fn fits_website(websites: &[(Zeroizing<String>, bool)], origin: &str) -> bool {
    let mut websites = websites.iter();
    websites.any(|(address, subdomains)| covers(address, *subdomains, origin))
}

/// Whether a form may offer "and subdomains" for an address in its written form.
pub fn can_cover_subdomains(address: &str) -> bool {
    covers(address, true, &address.replacen("://", "://subdomain.", 1))
}

/// Whether a website may use passkeys for this RP ID. The core checks the same before it signs, but
/// knows no public suffixes. So the client asks this for every request with an origin.
pub fn covers_rp_id(rp_id: &str, origin: &str) -> bool {
    let Some(page) = written(origin) else {
        return false;
    };
    let host = host_of(&page);
    let is_address =
        host.contains(':') || host.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'.'));
    if is_address {
        return false;
    }
    rp_id == host
        || written(&format!("https://{rp_id}")).is_some_and(|url| host_of(&url) == rp_id)
            && is_below(host, rp_id)
}

fn covers(address: &str, subdomains: bool, origin: &str) -> bool {
    let (Some(stored), Some(page)) = (written(address), written(origin)) else {
        return false;
    };
    address == origin
        || subdomains
            && page.scheme() == stored.scheme()
            && page.port() == stored.port()
            && is_below(host_of(&page), host_of(&stored))
}

/// Whether a host is below another one, and both have the same owner.
fn is_below(host: &str, parent: &str) -> bool {
    if !host.ends_with(&format!(".{parent}")) {
        return false;
    }
    // Also between the two: `render.com` is no public suffix, but `app.render.com` is one.
    let mut name = host;
    while !is_public_suffix(name) {
        if name == parent {
            return true;
        }
        let Some((_, above)) = name.split_once('.') else {
            return false;
        };
        name = above;
    }
    false
}

/// Whether different people can have names below a host, by the Public Suffix List with its private part.
/// `true` if the list cannot tell, also for `localhost` and other names without a dot: then only exact
/// addresses match.
fn is_public_suffix(host: &str) -> bool {
    static RULES: OnceLock<BTreeSet<&str>> = OnceLock::new();
    let rules = RULES.get_or_init(|| SUFFIXES.lines().collect());
    let has = |mark: &str, name: &str| rules.contains(format!("{mark}{name}").as_str());
    let (Some((_, above)), Some((_, last))) = (host.split_once('.'), host.rsplit_once('.')) else {
        return true;
    };
    if !has("", last) && !has("*.", last) {
        return true;
    }
    !has("!", host)
        && (has("", host)
            || has("*.", above)
            // Not a public suffix itself, but all names directly below it are.
            || has("*.", host))
}

/// An address that is in its written form.
fn written(address: &str) -> Option<Url> {
    website_address(address).filter(|written| written == address)?;
    Url::parse(address).ok()
}

fn parse(text: &str) -> Option<Url> {
    if text.contains("://") {
        return Url::parse(text).ok();
    }
    // What JavaScript takes away.
    let is_space = |char: char| char == '\u{feff}' || char.is_whitespace() && char != '\u{85}';
    let rest = text.trim_matches(is_space);
    let url = Url::parse(&format!("https://{rest}")).ok()?;
    // Read again, because the usual port is another one with `http`.
    if LOCAL_HOSTS.contains(&host_of(&url)) {
        return Url::parse(&format!("http://{rest}")).ok();
    }
    Some(url)
}

/// Without a final dot.
fn host_of(url: &Url) -> &str {
    let host = url.host_str().unwrap_or_default();
    host.strip_suffix('.').unwrap_or(host)
}

#[cfg(test)]
#[path = "../build.rs"]
#[allow(dead_code)]
mod build;

#[cfg(test)]
mod tests {
    use serde_json::Value as Json;

    use super::{
        browser_origin, build, can_cover_subdomains, covers_rp_id, fits_website, is_public_suffix,
        website_address,
    };

    /// The same file as `match.test.ts` reads.
    fn check(part: &str, found: impl Fn(&[Json]) -> Json) {
        let text = include_str!("../../../locals/app/src/fill/match.cases.json");
        let all: Json = serde_json::from_str(text).unwrap();
        let cases = all[part].as_array().unwrap();
        assert!(!cases.is_empty());
        for case in cases {
            let (expected, input) = case.as_array().unwrap().split_last().unwrap();
            assert_eq!(found(input), *expected, "{part}: {input:?}");
        }
    }

    fn text(json: &Json) -> &str {
        json.as_str().unwrap()
    }

    #[test]
    fn the_cases_of_both_sides() {
        check("addresses", |input| website_address(text(&input[0])).into());
        check("publicSuffixes", |input| {
            is_public_suffix(text(&input[0])).into()
        });
        check("subdomains", |input| {
            can_cover_subdomains(text(&input[0])).into()
        });
        check("websites", |input| {
            let website = (
                text(&input[0]).to_owned().into(),
                input[1].as_bool().unwrap(),
            );
            fits_website(&[website], text(&input[2])).into()
        });
        check("rpIds", |input| {
            covers_rp_id(text(&input[0]), text(&input[1])).into()
        });
    }

    #[test]
    fn an_address_in_its_written_form_stays() {
        check("addresses", |input| {
            let written = website_address(text(&input[0]));
            if let Some(written) = &written {
                assert_eq!(website_address(written).as_ref(), Some(written));
            }
            written.into()
        });
    }

    /// Firefox refuses these too, as the URL standard wants. Chrome and Node take them, so they are no
    /// cases of both sides: what the extension saved for one in Chrome fits nothing here. The last is a
    /// name that could exist, with a digit in front under a domain that is written from right to left.
    #[test]
    fn punycode_has_to_be_valid() {
        for host in [
            "xn--a.example",
            "xn--.example",
            "xn--example-.example",
            "24.xn--mgberp4a5d4ar",
        ] {
            assert_eq!(website_address(host), None, "{host}");
        }
    }

    #[test]
    fn a_browser_may_add_one_slash_to_its_origin() {
        for origin in [
            "https://github.com",
            "https://a.example:8443",
            "http://localhost:3000",
        ] {
            assert_eq!(browser_origin(origin), Some(origin));
            assert_eq!(browser_origin(&format!("{origin}/")), Some(origin));
        }
        for given in [
            "",
            "/",
            "null",
            "github.com/",
            "https://github.com//",
            "https://github.com/login",
            "https://github.com/login/",
            "https://github.com./",
            "https://GitHub.com/",
            "https://github.com:443/",
            "http://github.com/",
            "android:apk-key-hash:abc",
        ] {
            assert_eq!(browser_origin(given), None, "{given}");
        }
    }

    #[test]
    fn one_website_of_an_entry_is_enough() {
        let website = |address: &str| (address.to_owned().into(), false);
        let websites = ["https://other.example", "https://github.com"].map(website);
        assert!(fits_website(&websites, "https://github.com"));
        assert!(!fits_website(&websites, "https://gist.github.com"));
        assert!(!fits_website(&[], "https://github.com"));
    }

    #[test]
    fn a_list_that_is_cut_off_or_strange_stops_the_build() {
        let list = include_str!("../../../locals/app/src/fill/public-suffixes.txt");
        let is_rule = |line: &&str| !line.is_empty() && !line.starts_with("//");
        let count = list.lines().filter(is_rule).count();
        // After the line that says where they are from.
        assert_eq!(build::rules(list).unwrap().lines().count(), count + 1);
        for (from, to) in [
            ("// ===BEGIN ICANN DOMAINS===", ""),
            ("// ===END ICANN DOMAINS===", ""),
            ("// ===BEGIN PRIVATE DOMAINS===", ""),
            ("// ===END PRIVATE DOMAINS===", ""),
            ("// VERSION: ", "// "),
            ("\ngithub.io\n", "\n*github.io\n"),
            ("\ngithub.io\n", "\na.*.github.io\n"),
            ("\ngithub.io\n", "\ngithub.io // comment\n"),
            ("\ngithub.io\n", "\ngithub.io\tx\n"),
            ("\ngithub.io\n", "\ngit<hub.io\n"),
            ("\ngithub.io\n", "\nme@github.io\n"),
            ("\ngithub.io\n", "\ngithub..io\n"),
        ] {
            assert!(list.contains(from), "{from}");
            assert!(
                build::rules(&list.replacen(from, to, 1)).is_err(),
                "{from} {to}"
            );
        }
    }
}
