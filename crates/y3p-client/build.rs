//! Makes the Public Suffix List as `locals/app/scripts/public-suffixes.mjs` does for the extension: the
//! rules alone, one in a line and in punycode. `src/website.rs` reads them.

use std::error::Error;
use std::path::PathBuf;
use std::{env, fs};

use url::Url;

const LIST: &str = "../../locals/app/src/fill/public-suffixes.txt";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed={LIST}");
    println!("cargo::rerun-if-changed=build.rs");
    let rules = rules(&fs::read_to_string(LIST)?)?;
    let folder = PathBuf::from(env::var("OUT_DIR")?);
    fs::write(folder.join("public-suffixes.txt"), rules)?;
    Ok(())
}

pub fn rules(list: &str) -> Result<String, String> {
    // A part of the list would be worse than none: names of others would look like ordinary ones.
    for mark in ["BEGIN ICANN", "END ICANN", "BEGIN PRIVATE", "END PRIVATE"] {
        if !list.contains(&format!("// ==={mark} DOMAINS===")) {
            return Err(format!("The Public Suffix List has no \"{mark}\""));
        }
    }
    let mut lines = list.lines();
    let version = lines.find_map(|line| line.strip_prefix("// VERSION: "));
    let version = version.ok_or("The Public Suffix List has no version")?;
    let mut rules = format!(
        "// Made from the Public Suffix List {version}, \
        https://publicsuffix.org/list/public_suffix_list.dat, under https://mozilla.org/MPL/2.0/"
    );
    for line in list.lines().map(str::trim) {
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        let rule = in_punycode(line).ok_or_else(|| {
            format!("The Public Suffix List has a rule that y3p does not know: {line}")
        })?;
        rules.push('\n');
        rules.push_str(&rule);
    }
    Ok(rules)
}

/// A rule with `*.` or `!` in front as in the list.
fn in_punycode(rule: &str) -> Option<String> {
    let name = rule.strip_prefix("*.").or_else(|| rule.strip_prefix('!'));
    let name = name.unwrap_or(rule);
    let mark = rule.strip_suffix(name)?;
    // The parser leaves out some of what is no name.
    let is_name =
        |char: char| !char.is_ascii() || char.is_ascii_alphanumeric() || ".-".contains(char);
    let url = Url::parse(&format!("https://{name}")).ok()?;
    let host = url.host_str()?;
    let is_written = host.split('.').all(|part| {
        let mut bytes = part.bytes();
        !part.is_empty() && bytes.all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-'))
    });
    (name.chars().all(is_name) && is_written).then(|| format!("{mark}{host}"))
}
