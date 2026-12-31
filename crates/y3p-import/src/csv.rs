//! Lists of passwords as CSV, with the names of the columns in the first line. That is how
//! Chrome, Edge, Firefox, Safari, 1Password, Bitwarden and y3p itself write them.

use zeroize::Zeroizing;

use crate::after_scheme;
use crate::found::{
    Error, Extra, Found, Item, MAX_ADDRESS_BYTES, MAX_WEBSITES, Reason, Refusal, Secret,
};
use crate::{bitwarden, link};

const MAX_COLUMNS: usize = 100;

/// What browsers and password managers write for themselves. Nobody misses it.
const TECHNICAL: [&str; 12] = [
    "httpRealm",
    "formActionOrigin",
    "guid",
    "timeCreated",
    "timeLastUsed",
    "timePasswordChanged",
    "type",
    "favorite",
    "fav",
    "archived",
    "archivedDate",
    "reprompt",
];

/// Which column has what.
struct Columns {
    count: usize,
    password: usize,
    name: Option<usize>,
    url: Option<usize>,
    username: Option<usize>,
    /// Used where the one above is empty.
    email: Option<usize>,
    notes: Option<usize>,
    otp: Option<usize>,
    /// Only of Bitwarden: its secure notes are in the list too.
    kind: Option<usize>,
    /// Only of Bitwarden: when the user has put it aside.
    archived: Option<usize>,
    is_bitwarden: bool,
    unread: Vec<usize>,
}

/// `None` if the first line has no names of columns that belong to a list of passwords.
pub(crate) fn read(text: &str) -> Option<Result<Found, Error>> {
    // Excel begins a file with this mark.
    let mut rest = text.strip_prefix('\u{feff}').unwrap_or(text);
    let header = record(&mut rest, MAX_COLUMNS).ok()?;
    let columns = Columns::named(&header)?;
    Some(rows(rest, &header, &columns))
}

impl Columns {
    fn named(header: &Record) -> Option<Self> {
        if header.count > MAX_COLUMNS {
            return None;
        }
        let find = |names: &[&str]| {
            let mut fields = header.fields.iter();
            fields.position(|field| {
                let field = field.trim();
                names.iter().any(|name| field.eq_ignore_ascii_case(name))
            })
        };
        let is_bitwarden = find(&["login_password"]).is_some();
        let mut columns = Self {
            count: header.count,
            password: find(&["password", "login_password"])?,
            name: find(&["name", "title"]),
            url: find(&["url", "website", "login_uri"]),
            username: find(&["username", "login_username"]),
            email: find(&["email"]),
            notes: find(&["note", "notes", "extra"]),
            otp: find(&["otpauth", "totp", "otpsecret", "login_totp"]),
            kind: find(&["type"]).filter(|_| is_bitwarden),
            archived: find(&["archivedDate"]).filter(|_| is_bitwarden),
            is_bitwarden,
            unread: vec![],
        };
        let read = [
            Some(columns.password),
            columns.name,
            columns.url,
            columns.username,
            columns.notes,
            columns.otp,
        ];
        let others = header.fields.iter().enumerate().filter(|(at, field)| {
            let is_technical = TECHNICAL
                .iter()
                .any(|name| field.trim().eq_ignore_ascii_case(name));
            !read.contains(&Some(*at)) && !is_technical
        });
        columns.unread = others.map(|(at, _)| at).collect();
        (columns.name.is_some() || columns.url.is_some()).then_some(columns)
    }
}

fn rows(mut rest: &str, header: &Record, columns: &Columns) -> Result<Found, Error> {
    let mut found = Found::default();
    // Held back, because the next row can be the same entry with another website.
    let mut last: Option<Item> = None;
    let mut has_two_names = false;
    let mut has_values = vec![false; columns.unread.len()];
    while !rest.is_empty() {
        let row = record(&mut rest, columns.count)?;
        if row.is_empty() {
            continue;
        }
        if row.count != columns.count {
            // A comma without quotation marks, perhaps in the password: nobody knows which
            // value belongs to which column.
            add(&mut found, last.take())?;
            found.add(Err((None, Reason::Unreadable)))?;
            continue;
        }
        let value = |column: Option<usize>| {
            let field = column.and_then(|column| row.fields.get(column));
            field.map_or("", |field| field.as_str())
        };
        for (has_value, column) in has_values.iter_mut().zip(&columns.unread) {
            *has_value |= !value(Some(*column)).trim().is_empty();
        }
        if columns.is_bitwarden {
            for item in bitwarden_row(columns, value) {
                found.add(item)?;
            }
            continue;
        }
        let item = login(columns, value(columns.url).trim(), value);
        // Proton Pass writes the address there, and has a user name beside it only sometimes.
        let has_two = columns.username.is_some() && !value(columns.username).trim().is_empty();
        has_two_names |= has_two && !value(columns.email).trim().is_empty();
        let otp = value(columns.otp).trim();
        match &mut last {
            Some(last) if otp.is_empty() && is_same(last, &item) => {
                last.websites.extend(item.websites);
            }
            _ => {
                let name = item.name.clone();
                add(&mut found, last.replace(item))?;
                if !otp.is_empty() {
                    add(&mut found, last.take())?;
                    // An entry of its own, as in y3p.
                    found.add(match after_scheme(otp, "otpauth://") {
                        Some(link) => link::read(link),
                        None => Err((Some(name), Reason::Secret)),
                    })?;
                }
            }
        }
    }
    add(&mut found, last)?;
    let with_values = columns.unread.iter().zip(has_values);
    let with_values = with_values.filter_map(|(column, has_value)| {
        let is_lost = if Some(*column) == columns.email {
            has_two_names
        } else {
            has_value
        };
        is_lost.then(|| header.fields.get(*column).cloned())?
    });
    found.unread = with_values.collect();
    Ok(found)
}

fn add(found: &mut Found, item: Option<Item>) -> Result<(), Error> {
    item.map_or(Ok(()), |item| found.add(Ok(item)))
}

fn bitwarden_row<'a>(
    columns: &Columns,
    value: impl Fn(Option<usize>) -> &'a str,
) -> Vec<Result<Item, Refusal>> {
    let is_note = value(columns.kind).trim().eq_ignore_ascii_case("note");
    let websites = split_websites(value(columns.url))
        .into_iter()
        .map(str::trim);
    let mut websites = websites.filter(|website| !website.is_empty()).peekable();
    let first = websites.peek().copied().unwrap_or("");
    let mut item = login(columns, first, &value);
    if is_note {
        return vec![Err((Some(item.name), Reason::Note))];
    }
    // As it stands there, like the password.
    let account = value(columns.username);
    item.account = (!account.is_empty()).then(|| account.to_owned().into());
    item.websites = websites.map(|website| website.to_owned().into()).collect();
    if !value(columns.archived).trim().is_empty() {
        item.extra = Some(Extra {
            subdomains: vec![false; item.websites.len()],
            archived: true,
            ..Extra::default()
        });
    }
    bitwarden::with_code(item, value(columns.otp))
}

/// Bitwarden writes all of them into one value, with commas between them. A comma can also belong
/// to a path: so after an address with a path, a part without a scheme is not one of its own.
fn split_websites(all: &str) -> Vec<&str> {
    let mut places: Vec<(usize, usize)> = vec![];
    let mut has_path = false;
    let mut start = 0_usize;
    for part in all.split(',') {
        let end = start.saturating_add(part.len());
        match places.last_mut() {
            Some((_, last)) if has_path && !part.contains("://") => *last = end,
            _ => {
                let rest = part.split_once("://").map_or(part, |(_, rest)| rest);
                let path = rest.split_once(['/', '?', '#']);
                has_path = path.is_some_and(|(_, path)| !path.trim().is_empty());
                places.push((start, end));
            }
        }
        start = end.saturating_add(1);
    }
    let websites = places.into_iter();
    websites
        .filter_map(|(start, end)| all.get(start..end))
        .collect()
}

fn login<'a>(columns: &Columns, url: &str, value: impl Fn(Option<usize>) -> &'a str) -> Item {
    let owned = |text: &str| Zeroizing::new(text.to_owned());
    let name = match value(columns.name).trim() {
        "" => host(url),
        name => name,
    };
    let account = match value(columns.username).trim() {
        "" => value(columns.email).trim(),
        username => username,
    };
    let some = |text: &str| (!text.is_empty()).then(|| owned(text));
    Item {
        name: owned(if name.is_empty() { account } else { name }),
        // Also if it is the name: this is what someone signs in with.
        account: some(account),
        notes: some(value(columns.notes)),
        websites: some(url).into_iter().collect(),
        // As it stands there: a space can belong to it.
        secret: Secret::Password(owned(value(Some(columns.password)))),
        extra: None,
    }
}

/// Whether this is the same entry with another website: y3p writes a row for each.
fn is_same(last: &Item, item: &Item) -> bool {
    last.name == item.name
        && last.account == item.account
        && last.notes == item.notes
        && last.secret == item.secret
        && last.websites.len() < MAX_WEBSITES
        && !last.websites.is_empty()
        && !item.websites.is_empty()
        // One that is too long is refused alone.
        && last.websites.iter().chain(&item.websites).all(|website| website.len() <= MAX_ADDRESS_BYTES)
        && item
            .websites
            .iter()
            .all(|website| !last.websites.contains(website))
}

/// The name for an entry that has none, as in Firefox.
pub(crate) fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    host.rsplit('@').next().unwrap_or(host)
}

struct Record {
    /// Not more than were asked for.
    fields: Vec<Zeroizing<String>>,
    /// How many there are.
    count: usize,
}

impl Record {
    fn is_empty(&self) -> bool {
        self.count == 1 && self.fields.iter().all(|field| field.trim().is_empty())
    }
}

/// Takes the next record from the text, and keeps up to `limit` of its fields.
fn record(rest: &mut &str, limit: usize) -> Result<Record, Error> {
    let mut record = Record {
        fields: Vec::new(),
        count: 0,
    };
    loop {
        let (field, after) = if let Some(quoted) = rest.strip_prefix('"') {
            let length = quoted_length(quoted).ok_or(Error::Damaged)?;
            let (field, after) = quoted.split_at_checked(length).ok_or(Error::Damaged)?;
            (field, after.strip_prefix('"').ok_or(Error::Damaged)?)
        } else {
            let length = rest.find([',', '\r', '\n']).unwrap_or(rest.len());
            rest.split_at_checked(length).ok_or(Error::Damaged)?
        };
        if record.count < limit {
            record.fields.push(if rest.starts_with('"') {
                unquoted(field)
            } else {
                field.to_owned().into()
            });
        }
        record.count = record.count.saturating_add(1);
        if let Some(next) = after.strip_prefix(',') {
            *rest = next;
            continue;
        }
        let end = ["\r\n", "\n", "\r"].iter();
        let next = end.filter_map(|end| after.strip_prefix(end)).next();
        *rest = match next {
            Some(next) => next,
            None if after.is_empty() => after,
            // Something stands after the closing quotation mark.
            None => return Err(Error::Damaged),
        };
        return Ok(record);
    }
}

/// Where the closing quotation mark stands. Two in a row are one that belongs to the text.
fn quoted_length(text: &str) -> Option<usize> {
    let mut marks = text.match_indices('"').map(|(at, _)| at).peekable();
    while let Some(at) = marks.next() {
        if marks.next_if_eq(&at.saturating_add(1)).is_none() {
            return Some(at);
        }
    }
    None
}

fn unquoted(field: &str) -> Zeroizing<String> {
    // With its full length at once: a buffer that grows would leave copies behind.
    let mut text = Zeroizing::new(String::with_capacity(field.len()));
    let mut parts = field.split("\"\"");
    text.push_str(parts.next().unwrap_or(""));
    for part in parts {
        text.push('"');
        text.push_str(part);
    }
    text
}

#[cfg(test)]
mod tests {
    use crate::testing::refused;
    use crate::{Error, Found, Item, Reason, Secret, read_file};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    fn read(text: &str) -> Found {
        read_file(text.as_bytes(), None).unwrap()
    }

    /// Name, account, password, notes and websites.
    type Shown<'a> = (&'a str, &'a str, &'a str, &'a str, Vec<&'a str>);

    fn shown(item: &Item) -> Shown<'_> {
        let password = match &item.secret {
            Secret::Password(password) => password.as_str(),
            _ => "(code)",
        };
        (
            &item.name,
            item.account.as_ref().map_or("", |text| text),
            password,
            item.notes.as_ref().map_or("", |text| text),
            item.websites.iter().map(|text| text.as_str()).collect(),
        )
    }

    fn all(found: &Found) -> Vec<Shown<'_>> {
        found.entries.iter().map(shown).collect()
    }

    #[test]
    fn the_columns_of_chrome() {
        let found = read(
            "name,url,username,password,note\n\
             forum.example,https://forum.example/login,alex,\"a \"\"quoted\"\", one\",\n\
             shop.example,https://shop.example/,alex@example.com, x ,\"two\nlines\"\n",
        );
        assert_eq!(
            all(&found),
            [
                (
                    "forum.example",
                    "alex",
                    "a \"quoted\", one",
                    "",
                    vec!["https://forum.example/login"]
                ),
                (
                    "shop.example",
                    "alex@example.com",
                    " x ",
                    "two\nlines",
                    vec!["https://shop.example/"]
                ),
            ]
        );
        assert_eq!(found.refused, []);
    }

    /// It has no names, so the host is the name.
    #[test]
    fn the_columns_of_firefox() {
        let found = read(
            "\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\",\"guid\"\r\n\
             \"https://forum.example\",\"alex\",\"one\",,\"\",\"{1}\"\r\n\
             \"\",\"alex\",\"two\",,\"\",\"{2}\"\r\n",
        );
        assert_eq!(
            all(&found),
            [
                (
                    "forum.example",
                    "alex",
                    "one",
                    "",
                    vec!["https://forum.example"]
                ),
                ("alex", "alex", "two", "", vec![]),
            ]
        );
    }

    /// Also of 1Password. A code in it becomes an entry of its own.
    #[test]
    fn the_columns_of_safari() {
        let found = read(
            "Title,URL,Username,Password,Notes,OTPAuth\n\
             Forum,https://forum.example/,alex,one,,otpauth://totp/Forum:alex?secret=GEZDGNBV\n\
             Shop,https://shop.example/,alex,two,,GEZDGNBV\n\
             Bank,https://bank.example/,alex,three,,\n",
        );
        let names: Vec<_> = all(&found).iter().map(|item| (item.0, item.2)).collect();
        assert_eq!(
            names,
            [
                ("Forum", "one"),
                ("Forum", "(code)"),
                ("Shop", "two"),
                ("Bank", "three")
            ]
        );
        assert_eq!(refused(&found), [(4, Some("Shop"), Reason::Secret)]);
    }

    #[test]
    fn the_columns_of_other_password_managers() {
        let lastpass = "url,username,password,totp,extra,name,grouping,fav\n\
            https://a.example,alex,one,GEZDGNBV,\"codes: 1\",Forum,Work,0\n";
        let found = read(lastpass);
        assert_eq!(
            all(&found),
            [(
                "Forum",
                "alex",
                "one",
                "codes: 1",
                vec!["https://a.example"]
            )]
        );
        assert_eq!(refused(&found), [(2, Some("Forum"), Reason::Secret)]);
        assert_eq!(unread(&found), ["grouping"]);

        let onepassword = "Title,Website,Username,Password,Notes,Type\n\
            Forum,https://a.example,alex,one,,Login\n";
        let found = read(onepassword);
        assert_eq!(all(&found)[0].4, ["https://a.example"]);
        assert_eq!(unread(&found), [""; 0]);

        let dashlane = "username,username2,username3,title,password,note,url,category,otpSecret\n\
            alex,other,,Forum,one,,https://a.example,,GEZDGNBV\n";
        let found = read(dashlane);
        assert_eq!(unread(&found), ["username2"]);
        assert_eq!(refused(&found), [(2, Some("Forum"), Reason::Secret)]);

        let proton = |row: &str| read(&format!("name,url,email,username,password,vault\n{row}\n"));
        let found = proton("Forum,,alex@example.com,,one,");
        assert_eq!(all(&found)[0].1, "alex@example.com");
        assert_eq!(unread(&found), [""; 0]);
        let found = proton("Forum,,alex@example.com,alex,one,Home");
        assert_eq!(all(&found)[0].1, "alex");
        assert_eq!(unread(&found), ["email", "vault"]);
    }

    fn unread(found: &Found) -> Vec<&str> {
        found.unread.iter().map(|name| name.as_str()).collect()
    }

    #[test]
    fn a_row_with_a_long_website_is_refused_alone() {
        let long = "x".repeat(2049);
        let found = read(&format!(
            "name,url,password\nA,https://a.example,one\nA,{long},one\n"
        ));
        assert_eq!(found.entries.len(), 1);
        assert_eq!(refused(&found), [(2, Some("A"), Reason::TooLong)]);
    }

    #[test]
    fn the_websites_of_bitwarden_are_split_at_commas() {
        for (all, wanted) in [
            (
                "https://a.example/reports,archive.example",
                &["https://a.example/reports,archive.example"][..],
            ),
            (
                "a.example/x?y=1,2,https://b.example/,c.example",
                &["a.example/x?y=1,2", "https://b.example/", "c.example"],
            ),
            (
                "a.example, b.example,,androidapp://c.example",
                &["a.example", "b.example", "androidapp://c.example"],
            ),
            (",", &[]),
        ] {
            let found = read(&format!(
                "name,login_uri,login_username,login_password\n,\"{all}\",alex,one\n"
            ));
            let (name, _, _, _, websites) = shown(&found.entries[0]);
            assert_eq!(websites, wanted, "{all}");
            assert_eq!(name, if all == "," { "alex" } else { "a.example" });
        }
    }

    /// `spec/export.md`: a row for each website of an entry.
    #[test]
    fn rows_of_one_entry_are_joined() {
        let row = |name: &str, site: &str, password: &str| {
            format!("{name},https://{site}.example,alex,{password},\r\n")
        };
        let rows = [
            row("Forum", "a", "one"),
            row("Forum", "b", "one"),
            // Twice, and with another password.
            row("Forum", "b", "one"),
            row("Forum", "c", "two"),
            row("Shop", "c", "two"),
        ];
        let found = read(&format!(
            "name,url,username,password,note\r\n{}",
            rows.concat()
        ));
        let websites: Vec<_> = found
            .entries
            .iter()
            .map(|item| item.websites.len())
            .collect();
        assert_eq!(websites, [2, 1, 1, 1]);
        // Not more than a vault takes.
        let rows: String = (0..101)
            .map(|at| row("Forum", &at.to_string(), "one"))
            .collect();
        let found = read(&format!("name,url,username,password,note\n{rows}"));
        assert_eq!(found.entries.len(), 2);
        assert_eq!(found.refused, []);
    }

    #[test]
    fn what_a_vault_cannot_take_is_refused() {
        let long = "x".repeat(4097);
        let found = read(&format!(
            "name,url,username,password\n\
             Empty,https://a.example,alex,\n\
             \n\
             Comma,https://a.example,alex,one,two\n\
             Short,https://a.example\n\
             Long,https://a.example,alex,{long}\n\
             Good,https://a.example,alex,{}\n",
            "x".repeat(4096)
        ));
        assert_eq!(
            refused(&found),
            [
                (1, Some("Empty"), Reason::NoPassword),
                (2, None, Reason::Unreadable),
                (3, None, Reason::Unreadable),
                (4, Some("Long"), Reason::TooLong),
            ]
        );
        assert_eq!(found.entries.len(), 1);
    }

    #[test]
    fn the_first_line_says_whether_it_is_one() {
        for text in [
            "name,url,username\nA,b,c\n",
            "password\none\n",
            "username,password\nalex,one\n",
            "name;url;username;password\nA;b;c;d\n",
            "folder,favorite,type,name,login_uri,login_username\n",
            "\"name,url,username,password\n",
            &format!("name,password{}", ",".repeat(99)),
        ] {
            let result = read_file(text.as_bytes(), None);
            assert_eq!(result, Err(Error::NotRecognised), "{text}");
        }
        for text in [
            "name,password",
            "\u{feff}URL,Password\r\n",
            "\" Title \",PASSWORD\r",
        ] {
            assert_eq!(read(text), Found::default(), "{text}");
        }
    }

    #[test]
    fn a_broken_quotation_is_damage() {
        for row in ["\"A,b", "\"A\"b,c", "A,\"b\" "] {
            let text = format!("name,password\nGood,one\n{row}");
            assert_eq!(
                read_file(text.as_bytes(), None),
                Err(Error::Damaged),
                "{row}"
            );
        }
        // Inside a value without quotation marks they are only signs.
        assert_eq!(all(&read("name,password\nA,b\"\"c"))[0].2, "b\"\"c");
    }

    #[test]
    fn every_line_break_ends_a_row() {
        for end in ["\n", "\r\n", "\r"] {
            let found = read(&["name,password", "A,one", "", "B,two"].join(end));
            assert_eq!(found.entries.len(), 2, "{end:?}");
        }
    }

    #[test]
    fn at_most_2000_entries() {
        let rows = |count: usize| {
            let rows: String = (0..count).map(|at| format!("{at},one\n")).collect();
            read_file(format!("name,password\n{rows}").as_bytes(), None)
        };
        assert_eq!(rows(2000).unwrap().entries.len(), 2000);
        assert_eq!(rows(2001), Err(Error::TooLarge));
    }
}
