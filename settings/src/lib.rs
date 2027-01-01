//! garden project, Copyright (c) 2026, 2027 Leonid Moiseichuk under MIT License
//!
//! **Every setting of a device in one table**: its name, what it may be, its default and what it is
//! for. The console's `get` and `set`, a web page's form, a tool on the computer and the storage all
//! work from the device's [`Table`], so a setting added there is known everywhere, and a value refused
//! in one place is refused in all.
//!
//! **Kept as text**, the one the user typed, tidied: `set volume 007` keeps "7". The firmware works
//! with numbers it makes from them once, whenever one changes ([`Settings::number`]). Only what
//! differs from its default is kept, and so stored: a default improved in a later firmware reaches
//! every device that never touched it.
//!
//! Grown in lab_thermometer, moved here for plane_radar. The table itself is each device's own.
//!
//! ```
//! use settings::{setting, Kind, Settings, Table};
//!
//! static TABLE: Table = Table {
//!     settings: &[
//!         setting("volume", Kind::Whole { least: 0, most: 10 }, "3", "", "how loud it is"),
//!         setting("language", Kind::Choice(&["en", "fi"]), "en", "", "of everything it says"),
//!     ],
//!     groups: &[("Sound", "volume"), ("Texts", "language")],
//! };
//!
//! let mut settings = Settings::new(&TABLE);
//! assert_eq!(settings.set("volume", " 007 "), Ok(true));
//! assert_eq!(settings.number::<u8>("volume"), 7);
//! assert!(settings.set("volume", "11").is_err());
//! ```

use std::collections::BTreeMap;

/// What a setting may be.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    /// A whole number between two limits.
    Whole { least: u32, most: u32 },
    /// A number with so many decimals, between two limits.
    Decimal { places: usize, least: f64, most: f64 },
    /// One of these words.
    Choice(&'static [&'static str]),
    /// Printable text of this length, in bytes. Empty is always allowed.
    Text { shortest: usize, longest: usize },
    /// Anything else: the device's own function checks what was typed and gives it back tidied, or
    /// says why not. What it gives back has to be taken unchanged when it comes again.
    Other(fn(&str) -> Result<String, String>),
}

/// One setting.
#[derive(Clone, Copy, Debug)]
pub struct Setting {
    /// At most 15 characters, the limit of ESP-IDF's storage for a name.
    pub name: &'static str,
    pub kind: Kind,
    pub default: &'static str,
    pub unit: &'static str,
    /// What it is for, one line.
    pub help: &'static str,
    /// Never shown again once it is set: a password.
    pub secret: bool,
    /// For one that is not in use at once: what makes it so, in words for the user.
    pub later: Option<&'static str>,
}

/// A setting that is neither secret nor waits for anything: most of a table.
pub const fn setting(
    name: &'static str,
    kind: Kind,
    default: &'static str,
    unit: &'static str,
    help: &'static str,
) -> Setting {
    Setting { name, kind, default, unit, help, secret: false, later: None }
}

/// A device's settings.
#[derive(Debug)]
pub struct Table {
    pub settings: &'static [Setting],
    /// The table's parts: a heading, and the first setting under it.
    pub groups: &'static [(&'static str, &'static str)],
}

impl Table {
    pub fn find(&self, name: &str) -> Option<&'static Setting> {
        self.settings.iter().find(|setting| setting.name == name)
    }

    /// The heading that stands above a setting, if it is the first under one.
    pub fn heading(&self, name: &str) -> Option<&'static str> {
        self.groups.iter().find(|(_, first)| *first == name).map(|(heading, _)| *heading)
    }

    /// What is wrong with the table, if anything: for a test of the device's own, in one line.
    pub fn faults(&self) -> Vec<String> {
        let mut faults = Vec::new();
        for (place, setting) in self.settings.iter().enumerate() {
            let name = setting.name;
            if name.is_empty() || name.len() > 15 {
                faults.push(format!("{name}: a name has 1 to 15 characters"));
            }
            if self.settings[..place].iter().any(|before| before.name == name) {
                faults.push(format!("{name} is there twice"));
            }
            match setting.tidy(setting.default) {
                Ok(tidied) if tidied == setting.default => {}
                Ok(tidied) => faults.push(format!("{name}: its default would be written {tidied}")),
                Err(why) => faults.push(format!("{name}: its default is refused: {why}")),
            }
        }
        let mut last = None;
        for (heading, first) in self.groups {
            let place = self.settings.iter().position(|setting| setting.name == *first);
            if place.is_none() || place <= last {
                faults.push(format!("{heading}: its first setting, {first}, is missing or not in the table's order"));
            }
            last = place;
        }
        if let (Some(first), true) = (self.settings.first(), !self.groups.is_empty()) {
            if self.heading(first.name).is_none() {
                faults.push("nothing stands above the first heading".to_string());
            }
        }
        faults
    }
}

/// **A setting's name and its new value, as somebody types them**: `volume 3`, `volume=3` or
/// `volume = 3`. The value may have spaces in it. One that itself begins with `=` stands behind
/// another one, which is why programs write `name=value`.
pub fn assignment(typed: &str) -> (&str, &str) {
    let typed = typed.trim();
    // `find` gives a place where a sign begins, and only there may a text be cut: a space copied
    // from a web page can be a sign of several bytes.
    let end = typed.find(|sign: char| sign == '=' || sign.is_whitespace()).unwrap_or(typed.len());
    let (name, rest) = typed.split_at(end);
    let rest = rest.trim_start();
    (name, rest.strip_prefix('=').unwrap_or(rest).trim())
}

impl Setting {
    /// Check a typed value and give it back tidied: `7` for ` 007`, `430.000` for `430`.
    pub fn tidy(&self, typed: &str) -> Result<String, String> {
        let typed = typed.trim();
        match self.kind {
            Kind::Whole { least, most } => match typed.parse::<u32>() {
                Ok(number) if (least..=most).contains(&number) => Ok(number.to_string()),
                _ => Err(format!("{} is a whole number, {least} to {most}", self.name)),
            },
            Kind::Decimal { places, least, most } => match typed.parse::<f64>() {
                // A comparison with "not a number" is never true, so `NaN` is refused here too.
                Ok(number) if number >= least && number <= most => {
                    let text = format!("{number:.places$}");
                    // -0.0001 with three decimals would read "-0.000".
                    let zero = text.bytes().all(|byte| matches!(byte, b'-' | b'0' | b'.'));
                    match zero {
                        true => Ok(text.trim_start_matches('-').to_string()),
                        false => Ok(text),
                    }
                }
                _ => Err(format!("{} is a number, {least} to {most}", self.name)),
            },
            Kind::Choice(words) => match words.iter().find(|word| **word == typed) {
                Some(word) => Ok((*word).to_string()),
                None => Err(format!("{} is one of: {}", self.name, words.join(", "))),
            },
            Kind::Text { shortest, longest } => {
                if typed.is_empty() {
                    return Ok(String::new());
                }
                // In bytes, not letters: the longest texts here are a Wi-Fi's, which counts so.
                if typed.len() < shortest || typed.len() > longest {
                    return Err(format!("{} is {shortest} to {longest} characters, or empty", self.name));
                }
                match typed.chars().any(char::is_control) {
                    true => Err(format!("{} is printable text", self.name)),
                    false => Ok(typed.to_string()),
                }
            }
            Kind::Other(check) => check(typed),
        }
    }
}

/// The settings: the table's defaults, and what was changed.
#[derive(Clone, Debug)]
pub struct Settings {
    table: &'static Table,
    changed: BTreeMap<&'static str, String>,
}

impl Settings {
    /// All at their defaults.
    pub fn new(table: &'static Table) -> Settings {
        Settings { table, changed: BTreeMap::new() }
    }

    pub fn table(&self) -> &'static Table {
        self.table
    }

    /// Set one, checked. `true` when that changed it.
    pub fn set(&mut self, name: &str, typed: &str) -> Result<bool, String> {
        let setting = self.known(name)?;
        let tidied = setting.tidy(typed)?;
        let before = self.text(setting.name).to_string();
        let differs = before != tidied;
        match tidied == setting.default {
            true => self.changed.remove(setting.name),
            false => self.changed.insert(setting.name, tidied),
        };
        Ok(differs)
    }

    /// One back to its default. `true` when it was not there.
    pub fn restore(&mut self, name: &str) -> Result<bool, String> {
        let setting = self.known(name)?;
        Ok(self.changed.remove(setting.name).is_some())
    }

    /// The value as text: the changed one, or the default. A name the table does not have, which
    /// only a mistake in the firmware can ask for, has an empty one.
    pub fn text(&self, name: &str) -> &str {
        if let Some(text) = self.changed.get(name) {
            return text;
        }
        match self.table.find(name) {
            Some(setting) => setting.default,
            None => "",
        }
    }

    pub fn is_changed(&self, name: &str) -> bool {
        self.changed.contains_key(name)
    }

    /// The value as a number. Every kept text was checked by [`Setting::tidy`], so a text that is no
    /// number cannot be here; should it be, the type's own zero stands in.
    pub fn number<T: std::str::FromStr + Default>(&self, name: &str) -> T {
        self.text(name).parse().unwrap_or_default()
    }

    /// Whether a setting of the words `no` and `yes` says yes.
    pub fn is_on(&self, name: &str) -> bool {
        self.text(name) == "yes"
    }

    /// What the console's `get` prints: the settings named, or all of them under their headings.
    pub fn listed(&self, names: &str) -> Result<Vec<String>, String> {
        let mut lines = Vec::new();
        if names.trim().is_empty() {
            for setting in self.table.settings {
                if let Some(heading) = self.table.heading(setting.name) {
                    lines.push(format!("{heading}:"));
                }
                lines.push(self.line(setting));
            }
            return Ok(lines);
        }
        for name in names.split_whitespace() {
            lines.push(self.line(self.known(name)?));
        }
        Ok(lines)
    }

    /// `volume = 7 (default 3)  # how loud it is`. A password is never shown.
    pub fn line(&self, setting: &Setting) -> String {
        let text = self.text(setting.name);
        let value = match (setting.secret, text.is_empty()) {
            (true, false) => "(set)".to_string(),
            (_, true) => "(empty)".to_string(),
            (false, false) if setting.unit.is_empty() => text.to_string(),
            (false, false) => format!("{text} {}", setting.unit),
        };
        let changed = match (self.is_changed(setting.name) && !setting.secret, setting.default) {
            (false, _) => String::new(),
            (true, "") => " (default empty)".to_string(),
            (true, default) => format!(" (default {default})"),
        };
        format!("{:<14}= {value}{changed}  # {}", setting.name, setting.help)
    }

    fn known(&self, name: &str) -> Result<&'static Setting, String> {
        match self.table.find(name) {
            Some(setting) => Ok(setting),
            None => Err(format!("no setting {name}; `get` lists them")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two words, in any order, kept in the alphabet's.
    fn pair(typed: &str) -> Result<String, String> {
        let mut words: Vec<&str> = typed.split_whitespace().collect();
        words.sort_unstable();
        match words.len() {
            2 => Ok(words.join(" ")),
            _ => Err("two words".to_string()),
        }
    }

    static TABLE: Table = Table {
        settings: &[
            setting("volume", Kind::Whole { least: 0, most: 10 }, "3", "", "how loud it is"),
            setting("zero", Kind::Decimal { places: 3, least: -50.0, most: 50.0 }, "0.000", "°C", "what it reads at 0 °C"),
            setting("language", Kind::Choice(&["en", "fi"]), "en", "", "of everything it says"),
            setting("name", Kind::Text { shortest: 1, longest: 8 }, "", "", "its name"),
            Setting { secret: true, ..setting("password", Kind::Text { shortest: 8, longest: 63 }, "", "", "its password") },
            setting("words", Kind::Other(pair), "a b", "", "two words"),
        ],
        groups: &[("Sound", "volume"), ("Texts", "language")],
    };

    #[test]
    fn a_sound_table_has_no_faults() {
        assert_eq!(TABLE.faults(), Vec::<String>::new());
    }

    #[test]
    fn faults_are_found() {
        static WRONG: Table = Table {
            settings: &[
                setting("a_name_that_is_far_too_long", Kind::Whole { least: 1, most: 5 }, "1", "", ""),
                setting("twice", Kind::Whole { least: 1, most: 5 }, "1", "", ""),
                setting("twice", Kind::Whole { least: 1, most: 5 }, "1", "", ""),
                setting("refused", Kind::Whole { least: 1, most: 5 }, "6", "", ""),
                setting("untidy", Kind::Whole { least: 1, most: 5 }, "05", "", ""),
            ],
            groups: &[("Last", "untidy"), ("First", "twice"), ("Nowhere", "nothing")],
        };
        let faults = WRONG.faults().join("\n");
        for expected in ["1 to 15", "twice is there twice", "refused: its default is refused", "untidy: its default would be written 5",
            "First: its first", "Nowhere: its first", "nothing stands above"] {
            assert!(faults.contains(expected), "{expected} is not in:\n{faults}");
        }
        assert_eq!(faults.lines().count(), 7, "{faults}");
    }

    #[test]
    fn values_are_tidied_or_refused() {
        let mut settings = Settings::new(&TABLE);
        assert_eq!(settings.set("volume", " 007 "), Ok(true));
        assert_eq!(settings.text("volume"), "7");
        assert_eq!(settings.set("volume", "7"), Ok(false), "no change");
        assert_eq!(settings.set("zero", "-0.0001"), Ok(false));
        assert_eq!(settings.text("zero"), "0.000");
        assert_eq!(settings.set("zero", "1.5"), Ok(true));
        assert_eq!(settings.text("zero"), "1.500");
        assert_eq!(settings.set("words", "d  c"), Ok(true));
        assert_eq!(settings.text("words"), "c d");
        for (name, wrong) in [("volume", "11"), ("volume", "-1"), ("volume", "loud"), ("zero", "NaN"), ("zero", "51"), ("language", "on"),
            ("name", "far too long"), ("name", "a\u{7}b"), ("password", "short"), ("words", "one"), ("no_such_thing", "1")] {
            assert!(settings.set(name, wrong).is_err(), "{name} took {wrong}");
        }
        assert_eq!(settings.text("volume"), "7", "a refused value changes nothing");
        assert_eq!(settings.number::<f64>("zero"), 1.5);
        assert_eq!(settings.number::<u32>("language"), 0, "no number is the type's zero");
    }

    #[test]
    fn only_what_was_changed_is_kept() {
        let mut settings = Settings::new(&TABLE);
        settings.set("language", "fi").unwrap();
        assert!(settings.is_changed("language"));
        settings.set("language", "en").unwrap();
        assert!(!settings.is_changed("language"), "back at the default");
        settings.set("volume", "4").unwrap();
        assert_eq!(settings.restore("volume"), Ok(true));
        assert_eq!(settings.restore("volume"), Ok(false));
        assert!(settings.restore("no_such_thing").is_err());
    }

    #[test]
    fn a_setting_can_be_typed_in_several_ways() {
        // The last two have spaces of two and of three bytes.
        for typed in ["name My Lab", "name=My Lab", " name =  My Lab ", "name\u{a0}My Lab", "name\u{2003}=\u{2003}My Lab"] {
            assert_eq!(assignment(typed), ("name", "My Lab"), "{typed:?}");
        }
        assert_eq!(assignment("name"), ("name", ""));
        assert_eq!(assignment("name="), ("name", ""));
        assert_eq!(assignment("name==x"), ("name", "=x"));
        assert_eq!(assignment("na-me x"), ("na-me", "x"));
        assert_eq!(assignment(""), ("", ""));
    }

    #[test]
    fn what_get_prints() {
        let mut settings = Settings::new(&TABLE);
        settings.set("volume", "4").unwrap();
        settings.set("zero", "1").unwrap();
        settings.set("password", "a very secret one").unwrap();
        let lines = settings.listed("").unwrap();
        assert_eq!(lines[0], "Sound:");
        assert_eq!(lines[1], "volume        = 4 (default 3)  # how loud it is");
        assert_eq!(lines[2], "zero          = 1.000 °C (default 0.000)  # what it reads at 0 °C");
        assert_eq!(lines[3], "Texts:");
        assert_eq!(lines[5], "name          = (empty)  # its name");
        assert_eq!(lines[6], "password      = (set)  # its password");
        assert!(!lines.concat().contains("secret one"), "a password is never shown");
        assert_eq!(settings.listed(" name  volume ").unwrap().len(), 2);
        assert!(settings.listed("name nothing").is_err());
    }
}
