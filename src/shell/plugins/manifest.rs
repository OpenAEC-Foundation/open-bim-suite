//! `plugin.json`: what a plug-in says of itself, and what of it is taken (see
//! `docs/architecture/plugins.md`). What does not hold is refused whole, with why.

use openaec_ui::Language;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

/// The file in the folder of a plug-in.
pub(super) const FILE: &str = "plugin.json";
/// The release of the agreement between the suite and a plug-in: raised when a plug-in made for
/// the one before could no longer run.
pub(super) const API: u32 = 1;
/// The largest manifest read, and what fits on a tab.
const LARGEST: u64 = 256 << 10;
const MOST_GROUPS: usize = 8;
const MOST_COMMANDS: usize = 40;
const LONGEST_LABEL: usize = 40;

/// A text, in one language for all or in each.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub(super) enum Text {
    One(String),
    Each { en: String, #[serde(default)] nl: Option<String> },
}

impl Text {
    pub fn of(&self, l: Language) -> &str {
        match self {
            Text::One(text) => text,
            Text::Each { en, nl } => if l == Language::Dutch { nl.as_deref().unwrap_or(en) } else { en },
        }
    }

    fn each(&self) -> impl Iterator<Item = &str> {
        let (first, second) = match self {
            Text::One(text) => (text.as_str(), None),
            Text::Each { en, nl } => (en.as_str(), nl.as_deref()),
        };
        std::iter::once(first).chain(second)
    }
}

/// What has to be there before a command can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Needs {
    Model,
    Selection,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(super) struct Entry {
    pub id: String,
    pub label: Text,
    #[serde(default)]
    pub detail: Option<Text>,
    /// One of the suite's own icons, by its name.
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub large: bool,
    #[serde(default)]
    pub needs: Option<Needs>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(super) struct Group {
    pub label: Text,
    pub commands: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(super) struct Tab {
    pub label: Text,
    pub groups: Vec<Group>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(super) struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub api: u32,
    #[serde(default)]
    pub publisher: Option<String>,
    #[serde(default)]
    pub description: Option<Text>,
    /// The program and its first arguments; the id of the command comes after them.
    #[serde(default)]
    pub run: Vec<String>,
    /// The same for one system (`windows`, `linux`, `macos`), in place of `run`.
    #[serde(default)]
    pub run_on: BTreeMap<String, Vec<String>>,
    /// The products whose ribbon has the tab; none named: every one.
    #[serde(default)]
    pub products: Vec<String>,
    pub tab: Tab,
}

impl Manifest {
    /// The manifest in `folder`, and its bytes.
    pub fn read(folder: &Path, l: Language) -> Result<(Self, Vec<u8>), String> {
        let file = folder.join(FILE);
        let size = std::fs::metadata(&file).map_err(|_| l.text("In deze map staat geen plugin.json.", "There is no plugin.json in this folder.").to_string())?.len();
        if size > LARGEST {
            return Err(l.text("plugin.json is te groot.", "plugin.json is too large.").into());
        }
        let bytes = std::fs::read(&file).map_err(|e| format!("{FILE}: {e}"))?;
        Self::parse(&bytes, l).map(|m| (m, bytes))
    }

    pub fn parse(bytes: &[u8], l: Language) -> Result<Self, String> {
        // the release first: a later one may have a shape this one does not know
        let whole: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| format!("{FILE}: {e}"))?;
        if whole["api"].as_u64().is_some_and(|api| api != u64::from(API)) {
            return Err(l.text("Deze plug-in is voor een andere versie van de suite (api {api}, deze heeft {own}).", "This plug-in is for another version of the suite (api {api}, this one has {own}).").replace("{api}", &whole["api"].to_string()).replace("{own}", &API.to_string()));
        }
        let made: Self = serde_json::from_value(whole).map_err(|e| format!("{FILE}: {e}"))?;
        made.check().map_err(|why| format!("{FILE}: {why}"))?;
        Ok(made)
    }

    /// What of the manifest does not hold. (For who makes the plug-in: in English alone, as the
    /// names in the file.)
    fn check(&self) -> Result<(), String> {
        if !fits_id(&self.id, true) {
            return Err(format!("id '{}': 3 to 64 lower case letters, digits, dashes and dots", self.id));
        }
        let shown = |what: &str, text: &str, most: usize| match text.trim().is_empty() || text.chars().count() > most || text.chars().any(char::is_control) {
            true => Err(format!("{what}: a text of 1 to {most} characters on one line")),
            false => Ok(()),
        };
        shown("name", &self.name, LONGEST_LABEL)?;
        shown("version", &self.version, LONGEST_LABEL)?;
        self.publisher.iter().try_for_each(|p| shown("publisher", p, 80))?;
        self.description.iter().flat_map(Text::each).try_for_each(|d| shown("description", d, 400))?;
        self.tab.label.each().try_for_each(|t| shown("tab.label", t, 24))?;
        if self.tab.groups.is_empty() || self.tab.groups.len() > MOST_GROUPS || self.tab.groups.iter().any(|g| g.commands.is_empty()) {
            return Err(format!("tab.groups: 1 to {MOST_GROUPS} groups, each with a command"));
        }
        let commands: Vec<&Entry> = self.entries().collect();
        if commands.len() > MOST_COMMANDS {
            return Err(format!("at most {MOST_COMMANDS} commands"));
        }
        self.tab.groups.iter().flat_map(|g| g.label.each()).try_for_each(|t| shown("group label", t, LONGEST_LABEL))?;
        for (k, c) in commands.iter().enumerate() {
            if !fits_id(&c.id, false) {
                return Err(format!("command id '{}': lower case letters, digits and dashes", c.id));
            }
            if commands[..k].iter().any(|before| before.id == c.id) {
                return Err(format!("command id '{}' is there twice", c.id));
            }
            c.label.each().try_for_each(|t| shown("command label", t, LONGEST_LABEL))?;
            c.detail.iter().flat_map(Text::each).try_for_each(|t| shown("command detail", t, 400))?;
        }
        for (system, run) in std::iter::once(("run", &self.run)).chain(self.run_on.iter().map(|(on, run)| (on.as_str(), run))) {
            if run.first().is_some_and(|program| program.trim().is_empty()) || run.iter().any(|part| part.contains('\0')) {
                return Err(format!("{system}: a program and its arguments"));
            }
        }
        if self.run.is_empty() && self.run_on.values().all(Vec::is_empty) {
            return Err("run: a program and its arguments".into());
        }
        Ok(())
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.tab.groups.iter().flat_map(|g| &g.commands)
    }

    /// The program and its arguments on this system.
    pub fn runs(&self) -> &[String] {
        self.run_on.get(std::env::consts::OS).unwrap_or(&self.run)
    }

    /// The program to start for the plug-in in `folder`: a file of the plug-in (named with a
    /// slash, as `./count`), which lies in its folder, or else one the system finds by its name.
    pub fn program(&self, folder: &Path, l: Language) -> Result<PathBuf, String> {
        let Some(named) = self.runs().first() else {
            return Err(l.text("Deze plug-in werkt niet op dit systeem.", "This plug-in does not run on this system.").into());
        };
        if !named.contains(['/', '\\']) {
            return Ok(PathBuf::from(named));
        }
        let inside = Path::new(named).components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
        let file = folder.join(named);
        let real = file.canonicalize().ok().zip(folder.canonicalize().ok());
        match real {
            Some((real, home)) if inside && real.starts_with(&home) && real.is_file() => Ok(file),
            _ => Err(l.text("Het programma van deze plug-in staat niet in zijn map: ", "The program of this plug-in is not in its folder: ").to_string() + named),
        }
    }
}

/// Whether `id` can be the id of a plug-in (then a folder is named after it) or of a command.
fn fits_id(id: &str, plugin: bool) -> bool {
    let letter = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    let length = if plugin { 3..=64 } else { 1..=64 };
    // (names Windows keeps for itself, whatever comes after a dot)
    let stem = id.split('.').next().unwrap_or_default();
    let kept = matches!(stem, "con" | "prn" | "aux" | "nul") || (stem.len() == 4 && (stem.starts_with("com") || stem.starts_with("lpt")) && stem.ends_with(|c: char| c.is_ascii_digit()));
    length.contains(&id.len()) && id.chars().all(|c| letter(c) || c == '-' || (plugin && c == '.')) && id.starts_with(letter) && id.ends_with(letter) && !id.contains("..") && !(plugin && kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn plain() -> Value {
        json!({
            "id": "example.count", "name": "Count", "version": "1.0", "api": 1, "run": ["node", "main.mjs"],
            "tab": { "label": { "en": "Count", "nl": "Tellen" }, "groups": [{ "label": "Model", "commands": [{ "id": "count", "label": "Count", "needs": "model" }] }] }
        })
    }

    fn parse(value: &Value) -> Result<Manifest, String> {
        Manifest::parse(value.to_string().as_bytes(), Language::English)
    }

    #[test]
    fn plugins_say_what_they_are_and_a_wrong_manifest_is_refused() {
        let good = parse(&plain()).unwrap();
        assert_eq!((good.tab.label.of(Language::Dutch), good.tab.label.of(Language::English), good.runs()[0].as_str()), ("Tellen", "Count", "node"));
        let wrong = |at: &str, value: Value| {
            let mut m = plain();
            *m.pointer_mut(at).unwrap() = value;
            parse(&m).unwrap_err()
        };
        for id in ["", "ab", "Upper", "a/b", "../up", "a..b", "con.tools", "com1", "a.", "met spatie"] {
            assert!(wrong("/id", json!(id)).contains("id '"), "{id}");
        }
        assert!(wrong("/api", json!(2)).contains("another version"), "said before the rest is looked at");
        assert!(wrong("/run", json!([])).contains("run"));
        assert!(wrong("/name", json!("two\nlines")).contains("name"));
        assert!(wrong("/tab/groups", json!([])).contains("tab.groups"));
        let twice = json!([{ "id": "a", "label": "A" }, { "id": "a", "label": "B" }]);
        assert!(wrong("/tab/groups/0/commands", twice).contains("twice"));
        assert!(wrong("/tab/groups/0/commands/0/id", json!("a.b")).contains("command id"));
        assert!(Manifest::parse(b"{", Language::English).is_err());
    }

    #[test]
    fn plugins_run_a_program_of_their_own_folder_or_one_by_its_name() {
        let dir = std::env::temp_dir().join(format!("o3v-plugin-program-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::write(dir.join("bin/tool"), b"x").unwrap();
        let program = |run: &str| {
            let mut m = plain();
            m["run"] = json!([run]);
            parse(&m).unwrap().program(&dir, Language::English)
        };
        assert_eq!(program("node"), Ok(PathBuf::from("node")));
        assert_eq!(program("./bin/tool"), Ok(dir.join("./bin/tool")));
        for outside in ["../tool", "./bin/../../tool", "./none", "./bin"] {
            assert!(program(outside).is_err(), "{outside}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_example_plugins_are_right() {
        let made = Manifest::parse(include_bytes!("../../../examples/plugins/count/plugin.json"), Language::English).unwrap();
        assert!(made.entries().filter_map(|c| c.icon.as_deref()).all(crate::b2::has));
    }
}
