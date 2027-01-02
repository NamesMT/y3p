use y3p_core::{EntryId, EntryType, HistoryField, VaultId};
use zeroize::Zeroizing;

use super::{FormAnswer, FormField, IfGone, hue_of, saved_secret};
use crate::tests::{NEW, device};
use crate::{
    Client, Error, Form, LinkProblem, System, mark_recovery_code, read_setup_link, recovery_codes,
};

fn text(text: &str) -> Zeroizing<String> {
    text.to_owned().into()
}

fn login(name: &str, password: &str) -> Form {
    let mut form = Form::new(EntryType::Password);
    form.values.name = text(name);
    form.values.secret = Some(text(password));
    form
}

struct Device(Client<System>, VaultId);

impl Device {
    fn save(&mut self, form: &Form, gone: Option<IfGone>) -> FormAnswer {
        let draft = self.0.keep_form(self.1, None, form).unwrap();
        self.0.save_form(self.1, draft, gone).unwrap()
    }

    /// Nothing was changed elsewhere.
    fn saved(&mut self, form: &Form) -> EntryId {
        match self.save(form, None) {
            FormAnswer::Saved(id) => id,
            _ => panic!("not saved"),
        }
    }

    fn form(&mut self, entry: EntryId) -> Form {
        let form = self.0.read(self.1, |vault, _| Form::of(vault, entry));
        form.unwrap()
    }

    fn secret(&mut self, entry: EntryId, field: FormField) -> String {
        let secret = |vault: &_, _: &_| saved_secret(vault, entry, field);
        self.0.read(self.1, secret).unwrap().to_string()
    }

    /// The newest first
    fn passwords(&mut self, entry: EntryId) -> Vec<String> {
        let all = self.0.read(self.1, |vault, _| {
            vault.reveal(entry, HistoryField::Password)
        });
        let all = all.unwrap();
        all.iter().map(|one| one.value.to_string()).collect()
    }

    fn codes(&mut self, entry: EntryId) -> Vec<(String, [u8; 16], bool)> {
        let codes = self.0.read(self.1, |vault, _| recovery_codes(vault, entry));
        let codes = codes.unwrap().into_iter();
        codes
            .map(|code| (code.text.to_string(), code.id, code.used))
            .collect()
    }

    fn drafts(&self) -> usize {
        self.0.form_drafts(self.1).unwrap().len()
    }
}

#[test]
fn a_form_changes_only_what_the_user_has_changed() {
    let (_folder, client, id) = device();
    let mut device = Device(client, id);
    let mut form = Form::new(EntryType::Code);
    form.values.name = text(" Forum ");
    assert!(matches!(device.save(&form, None), FormAnswer::NoSecret));
    form.values.secret = Some(text("gezd1"));
    assert!(matches!(device.save(&form, None), FormAnswer::NoSetupKey));
    // Nothing was saved, so both are still there.
    assert_eq!(device.drafts(), 2);
    form.values.secret = Some(text("gezd gnbv-gy3t qojq"));
    let code = device.saved(&form);
    assert_eq!(device.secret(code, FormField::Secret), "GEZDGNBVGY3TQOJQ");
    assert_eq!(*device.form(code).values.name, "Forum");

    form = login("Forum", "one");
    form.values.account = text("alex");
    form.values.icon = Some(text("star"));
    form.values.hue = Some(hue_of("Forum"));
    form.values.notes = Some(text("Notes"));
    form.values.websites = ["https://forum.example", "https://a.example"]
        .map(|address| (text(address), false))
        .into();
    let entry = device.saved(&form);

    // Two forms at the same time, with different changes
    let (mut first, mut second) = (device.form(entry), device.form(entry));
    assert!(first.values.secret.is_none() && first.values.notes.is_none());
    first.values.websites = vec![
        (text("https://forum.example"), true),
        (text("https://b.example"), false),
    ];
    first.values.account = text("");
    first.values.hue = None;
    second.values.secret = Some(text("two"));
    device.saved(&first);
    device.saved(&second);

    let mut now = device.form(entry).values;
    now.websites.sort_by_key(|(address, _)| address.to_string());
    first
        .values
        .websites
        .sort_by_key(|(address, _)| address.to_string());
    assert!(now == first.values);
    assert_eq!(*now.icon.unwrap(), "star");
    assert_eq!(device.passwords(entry), ["two", "one"]);
    assert_eq!(device.secret(entry, FormField::Notes), "Notes");

    let mut token = Form::new(EntryType::Token);
    token.values.secret = Some(text("secret"));
    token.values.expires_on = Some(20_000);
    let token = device.saved(&token);
    assert_eq!(device.form(token).values.expires_on, Some(20_000));
}

#[test]
fn what_was_changed_twice_is_for_the_user_to_choose() {
    let (_folder, client, id) = device();
    let mut device = Device(client, id);
    let entry = device.saved(&login("Forum", "one"));
    let (mut mine, mut other) = (device.form(entry), device.form(entry));
    other.values.secret = Some(text("two"));
    other.values.name = text("The forum");
    other.values.account = text("alex");
    other.values.notes = Some(text("Theirs"));
    mine.values.secret = Some(text("three"));
    mine.values.account = text("alex");
    mine.values.notes = Some(text("Mine"));
    device.saved(&other);

    let answer = device.save(&mine, None);
    let FormAnswer::ChangedElsewhere {
        fields,
        theirs,
        mut form,
    } = answer
    else {
        panic!("no question");
    };
    // Both have the same account.
    assert_eq!(fields, [FormField::Secret, FormField::Notes]);
    assert_eq!(device.passwords(entry), ["two", "one"]);
    assert!(theirs.secret.is_none());
    assert!(form.values.secret == mine.values.secret);
    form.values.secret = None;
    device.saved(&form);
    assert_eq!(*device.form(entry).values.name, "The forum");
    assert_eq!(device.passwords(entry), ["two", "one"]);
    assert_eq!(device.secret(entry, FormField::Notes), "Mine");

    // Shown in the form, and not changed
    let mut shown = device.form(entry);
    shown.values.secret = Some(text("two"));
    let mut other = device.form(entry);
    other.values.secret = Some(text("four"));
    device.saved(&other);
    device.saved(&shown);
    assert_eq!(device.passwords(entry), ["four", "two", "one"]);
}

#[test]
fn an_entry_that_went_away_can_be_saved_again() {
    let (_folder, client, id) = device();
    let mut device = Device(client, id);
    let mut form = login("Forum", "one");
    form.values.notes = Some(text("Notes"));
    form.values.recovery_codes = Some(text("aaaa\nbbbb"));
    let entry = device.saved(&form);
    let codes = device.codes(entry);
    form = device.form(entry);
    form.values.account = text("alex");
    device
        .0
        .change(id, None, |vault, env| vault.trash(env, entry))
        .unwrap();
    let gone =
        |answer, in_trash| matches!(answer, FormAnswer::Gone { in_trash: is } if is == in_trash);
    assert!(gone(device.save(&form, None), true));
    let FormAnswer::Saved(new) = device.save(&form, Some(IfGone::SaveAsNew)) else {
        panic!("not saved");
    };
    assert_ne!(new, entry);
    assert_eq!(device.secret(new, FormField::Notes), "Notes");
    assert_eq!(device.codes(new), codes);
    let restored = device.save(&form, Some(IfGone::Restore));
    assert!(matches!(restored, FormAnswer::Saved(id) if id == entry));
    assert_eq!(*device.form(entry).values.account, "alex");

    let erase = |vault: &mut y3p_core::Vault, env: &mut System| {
        vault.trash(env, entry)?;
        vault.erase(env, entry)
    };
    device.0.change(id, None, erase).unwrap();
    assert!(gone(device.save(&form, Some(IfGone::Restore)), false));
    let none = device.save(&form, Some(IfGone::SaveAsNew));
    assert!(matches!(none, FormAnswer::NoSecret));
    form.values.secret = Some(text("two"));
    let FormAnswer::Saved(new) = device.save(&form, Some(IfGone::SaveAsNew)) else {
        panic!("not saved");
    };
    assert_eq!(device.passwords(new), ["two"]);
    assert_eq!(*device.form(new).values.name, "Forum");
    assert_eq!(device.secret(new, FormField::Notes), "");
}

#[test]
fn a_draft_goes_on_with_what_is_saved_now() {
    let (folder, client, id) = device();
    let mut device = Device(client, id);
    let entry = device.saved(&login("Forum", "one"));
    let mut form = device.form(entry);
    form.values.account = text("alex");
    form.values.secret = Some(text("one"));
    form.values.notes = Some(text("Mine"));
    let draft = device.0.keep_form(id, None, &form).unwrap();
    let mut other = device.form(entry);
    other.values.name = text("The forum");
    other.values.notes = Some(text("Theirs"));
    device.saved(&other);

    // In the next process
    drop(device);
    let mut device = Device(folder.open_with(id), id);
    let drafts = device.0.form_drafts(id).unwrap();
    assert_eq!(drafts[0].id, draft);
    assert_eq!(*drafts[0].form.as_ref().unwrap().values.name, "Forum");
    let (form, copied) = device.0.form_draft(id, draft).unwrap();
    assert!(copied.is_empty());
    assert_eq!(*form.values.name, "The forum");
    assert_eq!(*form.values.account, "alex");
    // Nobody changed it, so it is not in the draft.
    assert!(form.values.secret.is_none());
    device.0.keep_form(id, Some(draft), &form).unwrap();
    let answer = device.0.save_form(id, draft, None).unwrap();
    assert!(
        matches!(answer, FormAnswer::ChangedElsewhere { fields, .. } if fields == [FormField::Notes])
    );

    let (mut form, _) = device.0.form_draft(id, draft).unwrap();
    form.values.notes = None;
    device.0.keep_form(id, Some(draft), &form).unwrap();
    device.0.save_form(id, draft, None).unwrap();
    assert_eq!(device.secret(entry, FormField::Notes), "Theirs");
    assert_eq!(device.drafts(), 0);
    assert_eq!(
        device.0.save_form(id, draft, None).err(),
        Some(Error::NoDraft)
    );
    let late = device.0.keep_form(id, Some(draft), &form);
    assert_eq!(late, Err(Error::NoDraft));

    // One that nobody can read stays.
    device.0.add_draft(id, b"something else").unwrap();
    assert!(device.0.form_drafts(id).unwrap()[0].form.is_none());
}

#[test]
fn a_copied_password_is_never_lost() {
    let (_folder, client, id) = device();
    let mut device = Device(client, id);
    let mut form = login("Forum", "0");
    let draft = device.0.keep_form(id, None, &form).unwrap();
    let copy = |device: &mut Device, form: &mut Form, password: &str| {
        form.values.secret = Some(text(password));
        device.0.keep_form(id, Some(draft), form).unwrap();
        let copied = device.0.copy_from_draft(id, draft).unwrap();
        assert_eq!(*copied, password);
    };
    for password in ["1", "2", "1", "3"] {
        copy(&mut device, &mut form, password);
    }
    form.values.secret = Some(text("4"));
    device.0.keep_form(id, Some(draft), &form).unwrap();
    let Ok(FormAnswer::Saved(entry)) = device.0.save_form(id, draft, None) else {
        panic!("not saved");
    };
    assert_eq!(device.passwords(entry), ["4", "3", "1", "2"]);

    // The user goes back to the saved one.
    let mut form = device.form(entry);
    form.values.secret = Some(text("5"));
    let draft = device.0.keep_form(id, None, &form).unwrap();
    device.0.copy_from_draft(id, draft).unwrap();
    form.values.secret = None;
    device.0.keep_form(id, Some(draft), &form).unwrap();
    device.0.save_form(id, draft, None).unwrap();
    assert_eq!(device.passwords(entry)[..3], ["4", "5", "4"]);
}

#[test]
fn a_draft_can_go_to_another_vault() {
    let (_folder, mut client, id) = device();
    let (other, _) =
        y3p_core::Vault::create(&mut System, &NEW, y3p_core::ClockReport::default()).unwrap();
    let other = client.keep(other).unwrap();
    let draft = client.keep_form(id, None, &login("Forum", "1")).unwrap();
    client.copy_from_draft(id, draft).unwrap();
    let moved = client.move_draft(id, draft, other).unwrap();
    assert!(client.form_drafts(id).unwrap().is_empty());
    let (form, copied) = client.form_draft(other, moved).unwrap();
    assert!(form == login("Forum", "1"));
    assert_eq!(copied, [text("1")]);
}

#[test]
fn a_recovery_code_keeps_its_id_and_mark_with_its_text() {
    let (_folder, client, id) = device();
    let mut device = Device(client, id);
    let mut form = login("Forum", "one");
    form.values.recovery_codes = Some(text(" aaaa \r\n\nbbbb\nbbbb\ncccc"));
    let entry = device.saved(&form);
    let before = device.codes(entry);
    let texts: Vec<_> = before.iter().map(|(text, ..)| text.as_str()).collect();
    assert_eq!(texts, ["aaaa", "bbbb", "bbbb", "cccc"]);
    let mark = |device: &mut Device, code, used| {
        let mark = |vault: &mut _, env: &mut _| mark_recovery_code(vault, env, entry, code, used);
        device.0.change(id, None, mark)
    };
    mark(&mut device, before[1].1, true).unwrap();
    mark(&mut device, before[1].1, true).unwrap();

    form = device.form(entry);
    form.values.recovery_codes = Some(text("dddd\nbbbb\naaaa"));
    device.saved(&form);
    let now = device.codes(entry);
    assert_eq!(now[1], ("bbbb".to_owned(), before[1].1, true));
    assert_eq!(now[2], before[0]);
    // Taken back: with another id
    mark(&mut device, now[1].1, false).unwrap();
    let after = device.codes(entry);
    assert!(!after[1].2 && after[1].1 != now[1].1);
    assert_eq!(
        mark(&mut device, now[1].1, true),
        Err(Error::Core(y3p_core::Error::NotFound))
    );
    form = device.form(entry);
    form.values.recovery_codes = Some(text(""));
    device.saved(&form);
    assert!(device.codes(entry).is_empty());
}

#[test]
fn a_setup_link_fills_in_a_form() {
    let link =
        "otpauth://totp/Forum:alex?secret=gezdgnbvgy3tqojq&digits=8&period=60&algorithm=SHA256";
    let form = read_setup_link(link).unwrap();
    assert_eq!(*form.values.name, "Forum");
    assert_eq!(*form.values.account, "alex");
    assert_eq!(**form.values.secret.as_ref().unwrap(), "GEZDGNBVGY3TQOJQ");
    assert_eq!((form.values.digits, form.values.period), (8, 60));
    assert_eq!(form.values.hue, Some(hue_of("Forum")));
    for (link, problem) in [
        (
            "otpauth://hotp/Forum?secret=gezdgnbv",
            LinkProblem::Unsupported,
        ),
        ("otpauth://totp/Forum", LinkProblem::NoLink),
        ("https://forum.example", LinkProblem::NoLink),
        (
            "otpauth-migration://offline?data=CgAYASgF",
            LinkProblem::Export,
        ),
    ] {
        assert_eq!(read_setup_link(link).err(), Some(problem), "{link}");
    }
}

/// As `hueOf` of the extension gives them
#[test]
fn a_name_has_the_same_colour_everywhere() {
    for (name, hue) in [("GitHub", 42), ("Ünï", 145), (" mail ", 306), ("", 261)] {
        assert_eq!(hue_of(name), hue, "{name}");
    }
}
