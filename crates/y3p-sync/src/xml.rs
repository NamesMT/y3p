//! Reads the answers of S3. They come from outside. Everything that these answers do not need is
//! refused: document types, other entities, comments, CDATA.

use y3p_client::Problem;

use crate::http::Result;

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Element {
    pub name: String,
    pub children: Vec<Element>,
    /// Only of an element without children.
    pub text: String,
}

const MOST_DEEP: usize = 8;

const WRONG: Problem = Problem::NotStorage;

/// The outermost element. Whatever is not whole or not understood gives `NotStorage`.
pub(crate) fn read(text: &str) -> Result<Element> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rest = text;
    if let Some(after) = text.strip_prefix("<?xml ") {
        let (words, after) = after.split_once("?>").ok_or(WRONG)?;
        if words.contains(['<', '>', '?']) {
            return Err(WRONG.into());
        }
        rest = after;
    }
    // The first one is around everything.
    let mut open = vec![Element::default()];
    loop {
        let (words, after) = match rest.split_once('<') {
            Some((words, after)) => (words, Some(after)),
            None => (rest, None),
        };
        let depth = open.len();
        let inside = open.last_mut().ok_or(WRONG)?;
        if depth == 1 {
            if !words.trim().is_empty() {
                return Err(WRONG.into());
            }
        } else {
            inside.text.push_str(&plain(words)?);
        }
        let Some(after) = after else {
            break;
        };
        // No value of an attribute has one that is not written as `&gt;` in these answers.
        let (tag, after) = after.split_once('>').ok_or(WRONG)?;
        rest = after;
        if let Some(name) = tag.strip_prefix('/') {
            let closed = open.pop().ok_or(WRONG)?;
            let parent = open.last_mut().ok_or(WRONG)?;
            if closed.name != name.trim_end() {
                return Err(WRONG.into());
            }
            parent.children.push(closed);
            continue;
        }
        if depth > MOST_DEEP || (depth == 1 && !inside.children.is_empty()) {
            return Err(WRONG.into());
        }
        let (tag, is_empty) = tag
            .strip_suffix('/')
            .map_or((tag, false), |tag| (tag, true));
        let element = Element {
            name: opening(tag).ok_or(WRONG)?.to_owned(),
            ..Element::default()
        };
        if is_empty {
            inside.children.push(element);
        } else {
            open.push(element);
        }
    }
    let [top] = &mut open[..] else {
        return Err(WRONG.into());
    };
    Ok(top.children.pop().ok_or(WRONG)?)
}

fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_.:-".contains(&byte))
}

/// The name in a tag that opens, if the attributes after it are well written.
fn opening(tag: &str) -> Option<&str> {
    let (name, mut rest) = tag
        .split_once(|char: char| char.is_ascii_whitespace())
        .unwrap_or((tag, ""));
    while !rest.trim_start().is_empty() {
        let (attribute, after) = rest.split_once('=')?;
        let after = after.trim_start();
        let quote = after
            .chars()
            .next()
            .filter(|char| matches!(char, '"' | '\''))?;
        let (_, after) = after.strip_prefix(quote)?.split_once(quote)?;
        if !is_name(attribute.trim()) {
            return None;
        }
        rest = after;
    }
    is_name(name).then_some(name)
}

fn plain(text: &str) -> Result<String> {
    let mut parts = text.split('&');
    let mut plain = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (name, after) = part.split_once(';').ok_or(WRONG)?;
        plain.push(reference(name).ok_or(WRONG)?);
        plain.push_str(after);
    }
    Ok(plain)
}

fn reference(name: &str) -> Option<char> {
    let Some(number) = name.strip_prefix('#') else {
        return Some(match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => return None,
        });
    };
    let (digits, radix) = match number.strip_prefix(['x', 'X']) {
        Some(digits) => (digits, 16),
        None => (number, 10),
    };
    if digits.starts_with('+') {
        return None;
    }
    let char = char::from_u32(u32::from_str_radix(digits, radix).ok()?)?;
    let is_allowed =
        matches!(char, '\t' | '\n' | '\r' | ' '..) && !matches!(char, '\u{fffe}' | '\u{ffff}');
    is_allowed.then_some(char)
}

impl Element {
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Self> {
        self.children.iter().filter(move |child| child.name == name)
    }

    /// The text of the only child with this name. `None` if there is none.
    pub fn text_in<'a>(&'a self, name: &'a str) -> Result<Option<&'a str>> {
        let mut found = self.all(name);
        let first = found.next();
        if found.next().is_some() || first.is_some_and(|first| !first.children.is_empty()) {
            return Err(WRONG.into());
        }
        Ok(first.map(|first| &*first.text))
    }
}

#[cfg(test)]
mod tests {
    use super::read;
    use crate::Error;

    #[test]
    fn reads_a_list_as_s3_gives_it() {
        let list = read(
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<List xmlns=\"http://a/b/\" b='c'>
            <Key>a&amp;b&#x21;&#33;</Key><Empty/><Tag>&quot;1&quot;</Tag ></List>\n",
        )
        .unwrap();
        assert_eq!(list.name, "List");
        assert_eq!(list.text_in("Key"), Ok(Some("a&b!!")));
        assert_eq!(list.text_in("Tag"), Ok(Some("\"1\"")));
        assert_eq!(list.text_in("Empty"), Ok(Some("")));
        assert_eq!(list.text_in("Other"), Ok(None));
    }

    #[test]
    fn refuses_everything_else() {
        let deep = format!("{}{}", "<a>".repeat(9), "</a>".repeat(9));
        for text in [
            "",
            "text",
            "<a>",
            "</a>",
            "<a></b>",
            "<a/><a/>",
            "<a/>text",
            "text<a/>",
            "<a>&other;</a>",
            "<a>&amp</a>",
            "<a>&#0;</a>",
            "<a>&#xD800;</a>",
            "<a>&#+33;</a>",
            "<a b></a>",
            "<a b=c></a>",
            "<a b=\"c></a>",
            "<!DOCTYPE a><a/>",
            "<a><!-- b --></a>",
            "<a><![CDATA[b]]></a>",
            "<a/><?xml version=\"1.0\"?>",
            "<a",
            &deep,
        ] {
            assert!(matches!(read(text), Err(Error::Storage { .. })), "{text}");
        }
        let twice = read("<a><b/><b/></a>").unwrap();
        assert!(twice.text_in("b").is_err());
        let inside = read("<a><b><c/></b></a>").unwrap();
        assert!(inside.text_in("b").is_err());
    }

    #[test]
    fn takes_no_long_time_for_a_hostile_answer() {
        for text in [
            "<a ".repeat(300_000),
            "<a>".repeat(300_000),
            format!("<a>{}", "&".repeat(1_000_000)),
            format!("<a {}", "b='c' ".repeat(200_000)),
        ] {
            assert!(read(&text).is_err());
        }
    }
}
