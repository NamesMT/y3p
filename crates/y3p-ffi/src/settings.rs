//! The settings of this device, with what counts as long as the user has chosen nothing.

use std::collections::BTreeMap;

/// Of this device. None of it is in a vault or a backup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Minutes without any use, until the vaults lock
    pub lock_after: i32,
    /// Also once the screen is off
    pub lock_with_screen: bool,
    pub allow_screenshots: bool,
    /// Seconds until a copied secret leaves the clipboard. `None`: never
    pub clear_after: Option<i32>,
    /// Seconds until a shown secret is hidden again
    pub hide_after: i32,
    /// Days until a fingerprint alone is not enough, so that nobody forgets the password. `None`: never
    pub password_reminder: Option<i32>,
    /// Or each code shows only once it was touched.
    pub shows_codes: bool,
    /// Such as `pt-BR`. `None`: that of the system
    pub language: Option<String>,
    /// `calm`, `compact` or `large`
    pub look: String,
    /// `light`, `dark` or `system`
    pub mode: String,
}

const NEVER: &str = "never";

impl Settings {
    /// What cannot be read counts as not chosen.
    pub fn read(saved: &BTreeMap<String, String>) -> Self {
        let text = |name: &str| saved.get(name).map(String::as_str);
        let number = |name, otherwise| {
            let number = text(name).and_then(|text| text.parse::<i32>().ok());
            number.filter(|number| *number > 0).unwrap_or(otherwise)
        };
        let limit = |name, otherwise| match text(name) {
            Some(NEVER) => None,
            _ => Some(number(name, otherwise)),
        };
        let one_of = |name, all: &[&str], otherwise: &str| {
            let chosen = text(name).filter(|chosen| all.contains(chosen));
            chosen.unwrap_or(otherwise).to_owned()
        };
        Self {
            allow_screenshots: text("allowScreenshots") == Some("yes"),
            lock_after: number("lockAfter", 5),
            lock_with_screen: text("lockWithScreen") != Some("no"),
            clear_after: limit("clearAfter", 30),
            hide_after: number("hideAfter", 30),
            password_reminder: limit("passwordReminder", 7),
            shows_codes: text("showsCodes") != Some("no"),
            language: text("language").map(str::to_owned),
            look: one_of("look", &["calm", "compact", "large"], "calm"),
            mode: one_of("mode", &["light", "dark", "system"], "system"),
        }
    }

    /// Each with its name.
    pub fn write(&self) -> [(&'static str, Option<String>); 10] {
        let limit =
            |limit: Option<i32>| limit.map_or_else(|| NEVER.to_owned(), |limit| limit.to_string());
        let switch = |is_on| Some(if is_on { "yes" } else { "no" }.to_owned());
        [
            ("allowScreenshots", switch(self.allow_screenshots)),
            ("lockAfter", Some(self.lock_after.to_string())),
            ("lockWithScreen", switch(self.lock_with_screen)),
            ("clearAfter", Some(limit(self.clear_after))),
            ("hideAfter", Some(self.hide_after.to_string())),
            ("passwordReminder", Some(limit(self.password_reminder))),
            ("showsCodes", switch(self.shows_codes)),
            ("language", self.language.clone()),
            ("look", Some(self.look.clone())),
            ("mode", Some(self.mode.clone())),
        ]
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::Settings;

    #[test]
    fn what_was_written_is_read_again_and_damage_is_not() {
        let first = Settings::read(&BTreeMap::new());
        let chosen = Settings {
            allow_screenshots: true,
            lock_after: 60,
            lock_with_screen: false,
            clear_after: None,
            hide_after: 10,
            password_reminder: None,
            shows_codes: false,
            language: Some("fr".to_owned()),
            look: "large".to_owned(),
            mode: "dark".to_owned(),
        };
        for settings in [&first, &chosen] {
            let written = settings.write().into_iter();
            let written = written.filter_map(|(name, value)| Some((name.to_owned(), value?)));
            assert_eq!(Settings::read(&written.collect()), *settings);
        }
        let damaged =
            ["lockAfter", "clearAfter", "look"].map(|name| (name.to_owned(), "-1".to_owned()));
        assert_eq!(Settings::read(&damaged.into()), first);
    }
}
