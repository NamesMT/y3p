use y3p_core::crypto::HashSetting;
use y3p_core::test_tools::skip_argon2id;
use y3p_core::{ClockReport, Error, HistoryField, NewVault, Vault};
use y3p_import::{Answer, Found, Part, Reason};

use super::{Detail, Here, Import, Input, Outcome, Row, Why};
use crate::System;

fn vault() -> Vault {
    skip_argon2id(true);
    let new = NewVault {
        password: "invented words",
        setting: HashSetting::LowMemory,
        vault_name: "Home",
        device_name: "Phone",
        kit: None,
    };
    Vault::create(&mut System, &new, ClockReport::default())
        .unwrap()
        .0
}

fn give(import: &mut Import, input: Input, answer: &Answer) -> Outcome {
    import.take(&mut System, input, &answer.write()).unwrap()
}

const FILE: Input = Input::File {
    is_json: true,
    had_password: false,
    is_again: false,
};

fn file(import: &mut Import, text: &str) -> Outcome {
    give(import, FILE, &Answer::of_file(text.as_bytes(), None))
}

fn links(import: &mut Import, text: &str) -> Outcome {
    give(import, Input::Links, &Answer::of_text(text.as_bytes()))
}

fn add(import: &mut Import, vault: &mut Vault) -> usize {
    let count = import.add(vault, &mut System).unwrap();
    import.finish();
    count
}

fn link(name: &str, secret: &str) -> String {
    format!("otpauth://totp/{name}:alex?secret={secret}")
}

/// Our own export with these entries. Each is a name, a type and the rest of its fields.
fn export(entries: &[(&str, &str, &str)]) -> String {
    let entry = |(name, kind, more): &(&str, &str, &str)| {
        format!(r#"{{"name":"{name}","type":"{kind}","complete":true,{more}}}"#)
    };
    let entries: Vec<_> = entries.iter().map(entry).collect();
    let entries = entries.join(",");
    format!(r#"{{"format":"y3p-export","version":1,"entries":[{entries}]}}"#)
}

fn said(rows: &[Row]) -> Vec<(&str, &Here, bool)> {
    rows.iter()
        .map(|row| (row.name.as_str(), &row.already, row.is_chosen))
        .collect()
}

#[test]
fn a_single_code_gets_a_form_and_several_the_list() {
    let mut import = Import::new(false);
    let one = link("Forum", "gezd gnbv") + "&algorithm=SHA256&digits=8&period=60";
    assert_eq!(links(&mut import, &one), Outcome::Form);
    let form = import.take_form().unwrap().values;
    assert_eq!(
        (form.name.as_str(), form.account.as_str()),
        ("Forum", "alex")
    );
    assert_eq!(
        (
            form.secret.as_ref().unwrap().as_str(),
            form.digits,
            form.period
        ),
        ("GEZDGNBV", 8, 60)
    );
    assert!(import.take_form().is_none());

    let two = format!("{}\n{}", link("A", "GEZDGNBV"), link("B", "MFRGGZDF"));
    assert_eq!(links(&mut import, &two), Outcome::List);
    let counter = "otpauth://hotp/A?secret=GEZDGNBV";
    assert_eq!(links(&mut import, counter), Outcome::List);
    let rows = import.rows(&vault()).unwrap();
    assert_eq!(rows[0].already, Here::Refused(Why::Reason(Reason::Counter)));
}

#[test]
fn says_what_is_there_already_and_adds_what_is_chosen() {
    let mut vault = vault();
    let mut import = Import::new(false);
    let text = [link("Forum", "GEZDGNBV"), link("Shop", "MFRGGZDF")].join("\n");
    links(&mut import, &text);
    import.rows(&vault).unwrap();
    assert_eq!(add(&mut import, &mut vault), 2);
    let forum = vault
        .list()
        .into_iter()
        .find(|entry| *entry.name == *"Forum");
    let forum = forum.unwrap();
    assert!(forum.icon_hue.is_some());
    vault.trash(&System, forum.id).unwrap();

    let long = "x".repeat(2000);
    let text = [
        link("New", "ORSXG5A"),
        link("Old forum", "GEZDGNBV"),
        link("shop", "NBSWY3DP"),
        link("Again", "ORSXG5A"),
        link(&long, "GEZA"),
    ]
    .join("\n");
    assert_eq!(links(&mut import, &text), Outcome::List);
    let rows = import.rows(&vault).unwrap();
    let same = |in_trash| Here::Same {
        name: "Forum".to_owned().into(),
        in_trash,
        differs: vec![],
    };
    let repeated = Here::Repeated {
        name: "New".to_owned().into(),
        differs: vec![],
    };
    assert_eq!(
        said(&rows),
        [
            ("New", &Here::No, true),
            ("Old forum", &same(true), false),
            ("shop", &Here::SameName, true),
            ("Again", &repeated, false),
            ("", &Here::Refused(Why::Reason(Reason::TooLong)), false),
        ]
    );

    import.restore(1, &mut vault, &System).unwrap();
    assert_eq!(import.restore(0, &mut vault, &System), Err(Error::NotFound));
    import.choose(0, false);
    import.choose(4, true);
    let rows = import.rows(&vault).unwrap();
    assert_eq!(rows[1].already, same(false));
    let chosen: Vec<_> = rows.iter().map(|row| row.is_chosen).collect();
    assert_eq!(chosen, [false, false, true, false, false]);

    // Nobody knows whether this was saved: what is there is not proposed again.
    import.choose(1, true);
    assert_eq!(import.add(&mut vault, &mut System), Ok(2));
    import.doubt();
    let rows = import.rows(&vault).unwrap();
    assert!(rows.iter().all(|row| !row.is_chosen));
    import.finish();
    assert!(import.rows(&vault).unwrap().is_empty());
}

#[test]
fn names_what_would_stay_behind() {
    let mut vault = vault();
    let mut import = Import::new(false);
    let token = |token: &str, more: &str| {
        let more = format!(r#""token":"{token}",{more}"#);
        export(&[("Registry", "token", &more)])
    };
    let earlier = |texts: &[&str]| {
        let one = |text: &&str| format!(r#"{{"field":"token","value":"{text}"}}"#);
        let all: Vec<_> = texts.iter().map(one).collect();
        format!(r#""earlier":[{}]"#, all.join(","))
    };
    let first = format!(
        r#""expiresOn":"2027-01-02","account":"alex",{}"#,
        earlier(&["two", "one"])
    );
    assert_eq!(file(&mut import, &token("three", &first)), Outcome::List);
    import.rows(&vault).unwrap();
    assert_eq!(add(&mut import, &mut vault), 1);
    let id = vault.list()[0].id;
    let versions = vault.reveal(id, HistoryField::Token).unwrap();
    let versions: Vec<_> = versions.iter().map(|one| one.value.as_str()).collect();
    assert_eq!(versions, ["three", "two", "one"]);

    let mut differs = |more: &str| {
        file(&mut import, &token("three", more));
        match &import.rows(&vault).unwrap()[0].already {
            Here::Same { differs, .. } => differs.clone(),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(differs(&earlier(&["two", ""])), []);
    let more = format!(
        r#""expiresOn":"2027-01-03","account":"minh","notes":"mine",{}"#,
        earlier(&["one", "zero"])
    );
    use Detail::{Account, Earlier, Expiry, Notes, RecoveryCodes, Websites};
    assert_eq!(differs(&more), [Account, Notes, Expiry, Earlier]);

    // Twice in one file
    let with_codes = |more: &str| {
        let more = format!(r#""password":"one",{more}"#);
        export(&[
            ("Forum", "password", r#""password":"one""#),
            ("Forum", "password", &more),
        ])
    };
    let codes = with_codes(r#""recoveryCodes":[{"code":"a1","used":false}]"#);
    file(&mut import, &codes);
    let repeated = |differs| Here::Repeated {
        name: "Forum".to_owned().into(),
        differs,
    };
    let rows = import.rows(&vault).unwrap();
    assert_eq!(rows[1].already, repeated(vec![RecoveryCodes]));
    let key = r#""code":{"secret":"GEZDGNBV","algorithm":"SHA1","digits":6,"period":30}"#;
    let website = r#""websites":[{"address":"https://a.example","subdomains":false}]"#;
    let codes = [
        ("Forum", "code", key),
        ("Forum", "code", &format!("{key},{website}")),
    ];
    file(&mut import, &export(&codes));
    let rows = import.rows(&vault).unwrap();
    assert_eq!(rows[1].already, repeated(vec![Websites]));
}

#[test]
fn what_was_in_the_trash_is_not_proposed_and_wrong_websites_are_named() {
    let mut vault = vault();
    let mut import = Import::new(false);
    let text = export(&[
        ("Old", "password", r#""password":"one","inTrash":true"#),
        (
            "Forum",
            "password",
            r#""password":"two","websites":[
                {"address":"http://forum.example","subdomains":false},
                {"address":"Forum.example","subdomains":false},
                {"address":"https://forum.example/login","subdomains":true}]"#,
        ),
    ]);
    assert_eq!(file(&mut import, &text), Outcome::List);
    let rows = import.rows(&vault).unwrap();
    assert!(rows[0].was_in_trash && !rows[0].is_chosen);
    assert_eq!(rows[1].left_out[0].as_str(), "http://forum.example");
    assert_eq!(rows[1].websites.len(), 1);
    assert_eq!(add(&mut import, &mut vault), 1);
    let [(address, subdomains)] = &*vault.list()[0].websites else {
        panic!("not one website");
    };
    assert_eq!(
        (address.as_str(), *subdomains),
        ("https://forum.example", true)
    );
}

/// A part of an export with one code
fn part(export: i32, index: u32, count: u32, name: &str, secret: &str) -> Answer {
    let Answer::Found(mut found) = Answer::of_text(link(name, secret).as_bytes()) else {
        panic!("no link");
    };
    found.part = Some(Part {
        export,
        index,
        count,
    });
    Answer::Codes(vec![Ok(found)])
}

#[test]
fn the_parts_of_an_export_come_in_any_order() {
    let mut vault = vault();
    let mut import = Import::new(false);
    let scan = |import: &mut Import, answer: &Answer| give(import, Input::Codes, answer);
    let third = part(7, 2, 3, "C", "ORSXG5A");
    assert_eq!(scan(&mut import, &third), Outcome::Part);
    assert_eq!(scan(&mut import, &third), Outcome::Repeated);
    // The same number, with other contents
    let other = part(7, 2, 3, "D", "GEZA");
    assert_eq!(scan(&mut import, &other), Outcome::OtherExport);
    let other = part(8, 0, 3, "D", "GEZA");
    assert_eq!(scan(&mut import, &other), Outcome::OtherExport);
    let plain = Answer::Codes(vec![
        Answer::of_text(link("E", "GEZA").as_bytes()).into_found(),
    ]);
    assert_eq!(scan(&mut import, &plain), Outcome::OtherExport);
    let nothing = Answer::Codes(vec![]);
    assert_eq!(scan(&mut import, &nothing), Outcome::Nothing);
    let first = part(7, 0, 3, "A", "GEZDGNBV");
    assert_eq!(scan(&mut import, &first), Outcome::Part);
    assert_eq!(import.scanned(), Some((vec![1, 3], 3)));

    // Without the second one. A choice stays when it comes.
    assert_eq!(
        said(&import.rows(&vault).unwrap())[1],
        ("C", &Here::No, true)
    );
    import.choose(1, false);
    let second = part(7, 1, 3, "B", "MFRGGZDF");
    assert_eq!(scan(&mut import, &second), Outcome::List);
    let rows = import.rows(&vault).unwrap();
    let chosen: Vec<_> = rows
        .iter()
        .map(|row| (&**row.name, row.is_chosen))
        .collect();
    assert_eq!(chosen, [("A", true), ("B", true), ("C", false)]);
    assert_eq!(add(&mut import, &mut vault), 2);
    assert_eq!(scan(&mut import, &first), Outcome::Repeated);
}

#[test]
fn a_file_with_two_passwords_opens_step_by_step() {
    let text = include_bytes!("../../../y3p-import/tests/files/authenticator-two-passwords.json");
    let mut import = Import::new(true);
    let mut give = |password: Option<&str>, is_again| {
        let input = Input::File {
            is_json: true,
            had_password: password.is_some(),
            is_again,
        };
        let answer = Answer::of_file(text, password.map(str::as_bytes));
        let outcome = import.take(&mut System, input, &answer.write()).unwrap();
        (outcome, import.locked())
    };
    let [a, b] = ["a", "b"].map(|end| format!("synthetic-password-{end}"));
    assert_eq!(give(None, false), (Outcome::NeedsPassword, 0));
    assert_eq!(give(Some("wrong"), false), (Outcome::WrongPassword, 0));
    let (outcome, locked) = give(Some(&a), false);
    assert_eq!(outcome, Outcome::List);
    assert!(locked > 0);
    assert_eq!(give(Some("wrong"), true), (Outcome::WrongPassword, locked));
    assert_eq!(give(Some(&a), true), (Outcome::WrongPassword, locked));
    assert_eq!(give(Some(&b), true), (Outcome::List, 0));
    // What the right password shows
    let reasons: Vec<_> = import.refused().map(|one| one.reason).collect();
    assert_eq!(reasons, [Reason::Counter]);
}

#[test]
fn says_why_nothing_came_of_it() {
    let mut import = Import::new(false);
    let failed = |error| Answer::Failed(error);
    use y3p_import::Error::{NotRecognised, RecoveryKit, TooLarge};
    for (input, answer, outcome) in [
        (Input::Codes, failed(NotRecognised), Outcome::NotPicture),
        (Input::Links, failed(NotRecognised), Outcome::NotLink),
        (FILE, failed(NotRecognised), Outcome::NotBackup),
        (FILE, failed(TooLarge), Outcome::TooLarge),
        (Input::Links, failed(RecoveryKit), Outcome::Kit),
        (
            Input::Codes,
            Answer::Codes(vec![Err(NotRecognised)]),
            Outcome::NotSetup,
        ),
        (
            Input::Codes,
            Answer::Codes(vec![Err(NotRecognised), Err(RecoveryKit)]),
            Outcome::Kit,
        ),
        // Of another job
        (
            Input::Codes,
            Answer::Found(Found::default()),
            Outcome::Failed,
        ),
        (
            Input::Links,
            Answer::Kit("x".to_owned().into()),
            Outcome::Failed,
        ),
    ] {
        assert_eq!(give(&mut import, input, &answer), outcome);
    }
    let nothing = import.take(&mut System, Input::Codes, b"").unwrap();
    assert_eq!(nothing, Outcome::Failed);
}

/// All of them, as the other app wrote them
#[test]
fn files_of_other_apps_get_into_a_vault() {
    macro_rules! files {
        ($($name:literal),*) => {
            [$(($name, &include_bytes!(concat!("../../../y3p-import/tests/files/", $name))[..])),*]
        };
    }
    for (name, text) in files![
        "authenticator-8.0.2-password.json",
        "authenticator-8.0.2.txt",
        "bitwarden-passkey.json",
        "bitwarden-password.json",
        "bitwarden.csv",
        "bitwarden.json",
        "twofas-android-password.2fas",
        "twofas-schema-4.2fas",
        "y3p-passkey.json"
    ] {
        let mut vault = vault();
        let mut import = Import::new(false);
        let password = name
            .contains("password")
            .then_some("Café au lait ".as_bytes());
        let answer = Answer::of_file(text, password);
        assert_eq!(give(&mut import, FILE, &answer), Outcome::List, "{name}");
        import.rows(&vault).unwrap();
        let added = add(&mut import, &mut vault);
        assert!(added > 0, "{name}");
        // A second time, nothing is new.
        give(&mut import, FILE, &answer);
        for row in import.rows(&vault).unwrap() {
            let is_old = matches!(row.already, Here::Same { .. } | Here::Refused(_));
            assert!(is_old || row.was_archived || row.was_in_trash, "{name}");
            assert!(!row.is_chosen, "{name}");
        }
    }
}

trait IntoFound {
    fn into_found(self) -> Result<Found, y3p_import::Error>;
}

impl IntoFound for Answer {
    fn into_found(self) -> Result<Found, y3p_import::Error> {
        match self {
            Self::Found(found) => Ok(found),
            _ => Err(y3p_import::Error::NotRecognised),
        }
    }
}
