use url::Url;

/// The only hosts that may use `http`: this device.
const LOCAL_HOSTS: [&str; 2] = ["localhost", "127.0.0.1"];

/// The written form of a website address, or nothing if this cannot be one: "Website addresses" in
/// section 8 of `spec/format.md`. The same as `websiteAddress` of `packages/core`.
pub fn website_address(text: &str) -> Option<String> {
    let url = parse(text)?;
    let host = host_of(&url)?;
    let scheme = url.scheme();
    let is_allowed = scheme == "https" || (scheme == "http" && LOCAL_HOSTS.contains(&host));
    if !is_allowed || host.is_empty() || host.ends_with('.') {
        return None;
    }
    let port = url
        .port()
        .map_or_else(String::new, |port| format!(":{port}"));
    Some(format!("{scheme}://{host}{port}"))
}

fn parse(text: &str) -> Option<Url> {
    if text.contains("://") {
        return Url::parse(text).ok();
    }
    let text = text.trim();
    let url = Url::parse(&format!("https://{text}")).ok()?;
    if host_of(&url).is_some_and(|host| LOCAL_HOSTS.contains(&host)) {
        // Read again, because the usual port is another one with `http`.
        return Url::parse(&format!("http://{text}")).ok();
    }
    Some(url)
}

/// Without one final dot.
fn host_of(url: &Url) -> Option<&str> {
    let host = url.host_str()?;
    Some(host.strip_suffix('.').unwrap_or(host))
}

#[cfg(test)]
mod tests {
    use super::website_address;

    /// Those of `packages/core/src/website.test.ts`
    #[test]
    fn gives_the_written_form() {
        for (text, address) in [
            ("GitHub.com", Some("https://github.com")),
            (" github.com ", Some("https://github.com")),
            ("https://github.com/login?x=1", Some("https://github.com")),
            ("https://github.com:443", Some("https://github.com")),
            ("https://a.example:8443/", Some("https://a.example:8443")),
            ("a.example:8443", Some("https://a.example:8443")),
            ("bücher.example", Some("https://xn--bcher-kva.example")),
            ("https://user@x.example", Some("https://x.example")),
            (
                "https://[2001:DB8:0::1]:8443",
                Some("https://[2001:db8::1]:8443"),
            ),
            ("router", Some("https://router")),
            ("https://github.com.", Some("https://github.com")),
            (
                "https://github.com.:8443/login",
                Some("https://github.com:8443"),
            ),
            ("https://github.com..", None),
            ("https://.", None),
            ("http://localhost:3000", Some("http://localhost:3000")),
            ("localhost:3000", Some("http://localhost:3000")),
            ("LocalHost.", Some("http://localhost")),
            ("localhost:80", Some("http://localhost")),
            ("localhost:443", Some("http://localhost:443")),
            ("127.0.0.1:3000/app", Some("http://127.0.0.1:3000")),
            ("https://localhost", Some("https://localhost")),
            ("http://github.com", None),
            ("http://localhost.example", None),
            ("http://app.localhost", None),
            ("http://127.0.0.2", None),
            ("http://[::1]", None),
            ("", None),
            ("https://", None),
            ("two words", None),
            ("ftp://x.example", None),
            ("javascript:alert(1)", None),
            ("javascript://x.example/%0Aalert(1)", None),
            ("blob:https://x.example/1", None),
            ("chrome-extension://abcdefghijklmnop", None),
            ("about:blank", None),
        ] {
            assert_eq!(website_address(text).as_deref(), address, "{text}");
            if let Some(address) = address {
                assert_eq!(website_address(address).as_deref(), Some(address));
            }
        }
    }
}
