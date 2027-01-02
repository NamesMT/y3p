//! Writes a backup with many invented entries, to try out the app with:
//! `cargo run -p y3p-ffi --example trial-vault -- <file> [entries]`. It says the code of the kit.

use std::{env, fs};

use y3p_client::System;
use y3p_core::crypto::HashSetting;
use y3p_core::{
    Algorithm, ClockReport, Edit, EntryType, KitKind, NewEntry, NewVault, OtpSettings, Vault,
    write_kit,
};

const PASSWORD: &str = "trial trial trial";

#[allow(clippy::unwrap_used)]
fn main() {
    let mut args = env::args().skip(1);
    let file = args.next().unwrap();
    let count: u32 = args.next().map_or(500, |count| count.parse().unwrap());
    let new = NewVault {
        password: PASSWORD,
        setting: HashSetting::Standard,
        vault_name: "Trial",
        device_name: "Computer",
        kit: Some(KitKind::Normal),
    };
    let env = &mut System;
    let (mut vault, kit) = Vault::create(env, &new, ClockReport::default()).unwrap();
    let entry = |number: u32| {
        let text = |text: String| text.into();
        let mut edits = vec![
            Edit::Name(text(format!("Example {number:04}"))),
            Edit::Account(Some(text(format!("alex{number}@example.com")))),
        ];
        let address = if number == 1 {
            "https://y3p.app".to_owned()
        } else {
            format!("https://site{number}.example.com")
        };
        edits.push(Edit::AddWebsite {
            address: text(address),
            subdomains: false,
        });
        // Every third one is a password, and the others are codes.
        let kind = if number % 3 == 1 {
            edits.push(Edit::Password(text(format!("invented password {number}"))));
            EntryType::Password
        } else {
            edits.push(Edit::Otp(OtpSettings {
                secret: number.to_be_bytes().repeat(5).into(),
                algorithm: Algorithm::Sha1,
                digits: 6,
                period: 30,
            }));
            EntryType::Code
        };
        NewEntry { kind, edits }
    };
    vault
        .add_entries(env, (1..=count).map(entry).collect())
        .unwrap();
    let saved = vault.seal(env, None).unwrap();
    fs::write(&file, &saved.file).unwrap();
    println!("Password: {PASSWORD}");
    println!("Kit: {}", *write_kit(&kit.unwrap().kit));
}
