//! What the web app and the environment around it (`window.openaecHost`, see `docs/host.md`) have
//! agreed on, apart from the browser: which file a save goes to, what the environment allows, who
//! may steer an embedded viewer. [`super::host_io`] does the talking.
//!
//! What an environment does not allow is not offered and not asked for. That is a courtesy to the
//! user: the environment itself has to refuse it, as it alone knows who is asking.

use openaec_ui::Language;
use serde_json::{json, Value};

/// A file of the environment, as it was opened or last stored.
#[derive(Debug, Clone, PartialEq)]
pub struct HostFile {
    pub id: String,
    pub name: String,
    /// Its version as the environment writes it (a number or a text); none when it says none.
    pub version: Value,
    /// It may be looked at only: an older version, or one someone else is working on.
    pub read_only: bool,
}

impl HostFile {
    /// From `{id, name, version, readOnly}`; none without an id, which is a file the environment
    /// does not hold.
    pub fn from_json(said: &Value) -> Option<Self> {
        let id = match &said["id"] {
            Value::String(id) => id.clone(),
            Value::Number(id) => id.to_string(),
            _ => String::new(),
        };
        (!id.is_empty()).then(|| Self {
            id,
            name: said["name"].as_str().unwrap_or("model").to_string(),
            version: said["version"].clone(),
            read_only: said["readOnly"] == true,
        })
    }
}

/// What the environment allows (`openaecHost.permissions`); what it does not name is allowed, as
/// an environment of before this said nothing of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rights {
    /// A new version of the file that is open.
    pub save: bool,
    /// A new file.
    pub save_as: bool,
    /// A copy in another format, handed to the user.
    pub export: bool,
}

impl Rights {
    pub const ALL: Rights = Rights { save: true, save_as: true, export: true };

    pub fn from_json(said: &Value) -> Self {
        let may = |name: &str| said[name] != false;
        Self { save: may("save"), save_as: may("saveAs"), export: may("export") }
    }
}

/// Why the app asks nothing of the environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    ReadOnly,
    Save,
    Export,
}

impl Refused {
    pub fn text(self, l: Language) -> String {
        match self {
            Refused::ReadOnly => l.text("Dit bestand is alleen-lezen en deze omgeving staat geen kopie toe", "This file is read only and this environment allows no copy"),
            Refused::Save => l.text("Deze omgeving staat opslaan niet toe", "This environment does not allow saving"),
            Refused::Export => l.text("Deze omgeving staat exporteren niet toe", "This environment does not allow exporting"),
        }
        .to_string()
    }
}

/// The options of `openaecHost.save` for the model saved as `name`: a new version of the file
/// that is open when it still has that name, else a new file. A file that may only be read, or
/// may not get a new version, gets a copy beside it.
pub fn save_options(open: Option<&HostFile>, rights: Rights, name: &str) -> Result<Value, Refused> {
    if let Some(file) = open.filter(|file| file.name == name) {
        if rights.save && !file.read_only {
            let mut options = json!({ "id": file.id, "name": name });
            if !file.version.is_null() {
                options["expectedVersion"] = file.version.clone();
            }
            return Ok(options);
        }
        if !rights.save_as {
            return Err(if file.read_only { Refused::ReadOnly } else { Refused::Save });
        }
        return Ok(json!({ "name": copy_of(name) }));
    }
    if rights.save_as { Ok(json!({ "name": name })) } else { Err(Refused::Save) }
}

/// "house.ifcx" as "house - copy.ifcx".
fn copy_of(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => format!("{stem} - copy.{extension}"),
        _ => format!("{name} - copy"),
    }
}

/// The file that is open once the environment answered `said` to a save as `asked`, and the name
/// it was stored under: another than was asked when someone else changed the file meanwhile (then
/// it is a copy). None is open when the environment had no place for it and gave it as a download.
pub fn stored(said: &Value, asked: &str) -> (Option<HostFile>, String) {
    let name = said["name"].as_str().filter(|name| !name.is_empty()).unwrap_or(asked).to_string();
    let file = HostFile::from_json(said).map(|file| HostFile { name: name.clone(), read_only: false, ..file });
    (file, name)
}

/// What the environment answers when it refuses, in the user's language: by its code where that
/// is one of the contract, else by what it says itself.
pub fn refusal(code: &str, message: &str, l: Language) -> String {
    let known = match code {
        "conflict" => l.text("Iemand anders heeft dit bestand intussen gewijzigd: open het opnieuw of sla het op onder een andere naam", "Someone else changed this file meanwhile: open it again or save it under another name"),
        "read_only" => l.text("Dit bestand is alleen-lezen", "This file is read only"),
        "forbidden" => l.text("U hebt hier geen recht om op te slaan", "You are not allowed to save here"),
        "soort_niet_toegestaan" | "kind_not_allowed" => l.text("Deze omgeving bewaart geen bestanden van deze soort", "This environment does not store files of this kind"),
        "too_large" => l.text("Dit bestand is te groot voor deze omgeving", "This file is too large for this environment"),
        "not_found" => l.text("Dit bestand is er niet meer", "This file is no longer there"),
        _ => "",
    };
    match (known, message) {
        ("", "") => l.text("De omgeving weigerde dit", "The environment refused this").to_string(),
        ("", message) => message.to_string(),
        (known, _) => known.to_string(),
    }
}

/// What a file that leaves the app is, for an environment that keeps the kinds apart.
pub fn kind_of(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).as_deref() {
        Some("ifc" | "ifcx" | "step" | "stp") => "model",
        Some("pdf" | "dwg" | "dxf" | "svg" | "ifccad") => "sheet",
        Some("xlsx" | "csv" | "abs") => "schedule",
        Some("bcf" | "bcfzip") => "issues",
        Some("html" | "docx") => "report",
        Some("png" | "jpg" | "jpeg") => "image",
        Some("json") => "settings",
        _ => "other",
    }
}

/// Whether the page at `sender` may steer a viewer whose own origin is `own`: a page of the same
/// site, or one the site that serves the viewer names (`allowed`, separated by spaces or commas).
/// A viewer in a sandboxed frame has no origin ("null"), no storage and no session: whoever holds
/// that frame made it, and may.
pub fn may_steer(own: &str, sender: &str, allowed: &str) -> bool {
    if own == "null" {
        return true;
    }
    if sender.is_empty() || sender == "null" {
        return false;
    }
    sender == own || allowed.split([' ', ',']).any(|one| !one.is_empty() && one == sender)
}

/// The name the preferences of the user have among the settings of the environment
/// (`openaecHost.settings`): one text, JSON.
pub const PREFERENCES: &str = "open-bim-suite.preferences";

/// What is handed to the environment one after the other: while a text is on its way only the
/// newest waits, so an older one is never stored over a newer.
#[derive(Debug, Default)]
pub struct Newest {
    under_way: bool,
    waiting: Option<String>,
}

impl Newest {
    /// A new text: the one to hand over now, or none while another is on its way.
    pub fn give(&mut self, text: String) -> Option<String> {
        if self.under_way {
            self.waiting = Some(text);
            return None;
        }
        self.under_way = true;
        Some(text)
    }

    /// The one on its way came there, or did not: the next to hand over.
    pub fn done(&mut self) -> Option<String> {
        self.under_way = self.waiting.is_some();
        self.waiting.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setting_on_its_way_is_followed_by_the_newest_only() {
        let mut kept = Newest::default();
        assert_eq!(kept.give("1".into()).as_deref(), Some("1"));
        assert_eq!((kept.give("2".into()), kept.give("3".into())), (None, None));
        assert_eq!(kept.done().as_deref(), Some("3"));
        // that one is on its way now
        assert_eq!(kept.give("4".into()), None);
        assert_eq!((kept.done().as_deref(), kept.done()), (Some("4"), None));
        assert_eq!(kept.give("5".into()).as_deref(), Some("5"));
    }

    fn file(read_only: bool) -> HostFile {
        HostFile::from_json(&json!({ "id": "a1", "name": "house.ifcx", "version": 7, "readOnly": read_only })).unwrap()
    }

    #[test]
    fn saving_makes_a_version_and_saving_under_another_name_a_file() {
        let open = file(false);
        assert_eq!(save_options(Some(&open), Rights::ALL, "house.ifcx").unwrap(), json!({ "id": "a1", "name": "house.ifcx", "expectedVersion": 7 }));
        assert_eq!(save_options(Some(&open), Rights::ALL, "shed.ifcx").unwrap(), json!({ "name": "shed.ifcx" }));
        assert_eq!(save_options(None, Rights::ALL, "house.ifcx").unwrap(), json!({ "name": "house.ifcx" }));
        // an environment without versions
        let plain = HostFile { version: Value::Null, ..open };
        assert_eq!(save_options(Some(&plain), Rights::ALL, "house.ifcx").unwrap(), json!({ "id": "a1", "name": "house.ifcx" }));
    }

    #[test]
    fn what_may_only_be_read_is_never_overwritten() {
        let only = Rights { save_as: false, ..Rights::ALL };
        assert_eq!(save_options(Some(&file(true)), Rights::ALL, "house.ifcx").unwrap(), json!({ "name": "house - copy.ifcx" }));
        assert_eq!(save_options(Some(&file(true)), only, "house.ifcx"), Err(Refused::ReadOnly));
        let none = Rights::from_json(&json!({ "save": false, "saveAs": false, "export": false }));
        assert_eq!(save_options(Some(&file(false)), none, "house.ifcx"), Err(Refused::Save));
        assert_eq!(save_options(None, none, "new.ifcx"), Err(Refused::Save));
        assert_eq!(save_options(Some(&file(false)), Rights { save: false, ..Rights::ALL }, "house.ifcx").unwrap(), json!({ "name": "house - copy.ifcx" }));
        assert_eq!(copy_of("house"), "house - copy");
    }

    #[test]
    fn an_environment_that_says_nothing_of_rights_allows_all() {
        assert_eq!(Rights::from_json(&Value::Null), Rights::ALL);
        assert_eq!(Rights::from_json(&json!({ "export": false })), Rights { export: false, ..Rights::ALL });
    }

    #[test]
    fn the_answer_to_a_save_says_which_file_is_open_now() {
        let (open, name) = stored(&json!({ "id": "a1", "name": "house (copy).ifcx", "version": "9" }), "house.ifcx");
        assert_eq!(name, "house (copy).ifcx", "changed by someone else meanwhile");
        let open = open.unwrap();
        assert_eq!((open.name.as_str(), &open.version, open.read_only), ("house (copy).ifcx", &json!("9"), false));
        // the next save is a new version of that one
        assert_eq!(save_options(Some(&open), Rights::ALL, &name).unwrap()["expectedVersion"], "9");
        // no place for it: a download, and nothing is open
        assert_eq!(stored(&json!({ "id": "", "name": "" }), "new.ifcx"), (None, "new.ifcx".to_string()));
    }

    #[test]
    fn only_a_page_of_the_site_or_one_it_names_steers_the_viewer() {
        let own = "https://viewer.example.org";
        assert!(may_steer(own, own, ""));
        assert!(!may_steer(own, "https://elsewhere.example.com", ""));
        assert!(may_steer(own, "https://cde.example.com", "https://a.example.com, https://cde.example.com"));
        // not by a part of the name, nor from a page without an origin
        assert!(!may_steer(own, "https://cde.example.com.evil.example", "https://cde.example.com"));
        assert!(!may_steer(own, "null", "null") && !may_steer(own, "", ""));
        // the frame of the workplace
        assert!(may_steer("null", "https://office.example.org", ""));
    }

    #[test]
    fn refusals_and_kinds() {
        let l = Language::English;
        assert_eq!(refusal("read_only", "x", l), "This file is read only");
        assert_eq!(refusal("", "The disk is full", l), "The disk is full");
        assert_eq!(refusal("odd", "", l), "The environment refused this");
        assert_eq!(["a.IFCX", "a.pdf", "a.xlsx", "a.bcf", "a", "a.b"].map(kind_of), ["model", "sheet", "schedule", "issues", "other", "other"]);
    }
}
