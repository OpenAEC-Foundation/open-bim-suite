//! The keys of every function of the app, and what the user makes of them.
//!
//! Every command of the ribbon and every command of the Modeller that has only a key is an
//! [`Entry`] with the keys it comes with. A key is one letter or two typed one after the other
//! (W, WA), or a key with Ctrl, Alt or Shift, or a function key; a function can have several. The
//! [`Keymap`] holds only the functions the user changed, by id, and is kept in `shortcuts.json`.
//! It is written to a file and read from one with every function in it, so a set of keys goes
//! from one person to the next.
//!
//! A letter can be another function in the Modeller than elsewhere, and in a sketch again ([`Place`]).
//! What is needed at every key press is made once ([`KeyCache`]) and again when the keys change.
use super::*;
use crate::app::modeller::key_actions::command_id;
use crate::app::modeller::keys::{Letters, ModelKey, Step, COMMANDS, PAIRS, SINGLE};
use crate::app::ext::*;
use iced::keyboard::{key::Named as NamedKey, Key, Modifiers};
use iced::widget::{column, text};
use std::collections::BTreeMap;
use std::sync::Arc;

/// What the file of a set of keys says it is.
const FORMAT: &str = "openaec-shortcuts";

/// The commands of a sketch that have two letters, in the order of the sketch's own list.
const SKETCH: [&str; 11] = [
    "sketch.line", "sketch.rectangle", "sketch.circle", "sketch.arc", "sketch.ellipse", "sketch.spline", "sketch.trace", "sketch.trim", "sketch.copy", "sketch.path", "sketch.close",
];

/// A set of keys to start from: as they come, with both the two letters and the letters alone; two
/// letters for everything; or one key for what is done most, without a wait for a second one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeySet {
    Mixed,
    Pairs,
    Single,
}

impl KeySet {
    pub(super) const ALL: [KeySet; 3] = [KeySet::Mixed, KeySet::Pairs, KeySet::Single];

    fn label(self, l: Language) -> &'static str {
        match self {
            KeySet::Mixed => l.text("Gemengd", "Mixed"),
            KeySet::Pairs => l.text("Twee letters", "Two letters"),
            KeySet::Single => l.text("Losse toetsen", "Single keys"),
        }
    }

    fn told(self, l: Language) -> &'static str {
        match self {
            KeySet::Mixed => l.text("Twee letters en losse letters door elkaar, zoals de app ze meebrengt.", "Two letters and single letters mixed, as the app brings them."),
            KeySet::Pairs => l.text("Elke functie met twee letters: SL splitst, HH verbergt, HI isoleert, HR toont alles, HL toont verborgen lijnen.", "Two letters for every function: SL splits, HH hides, HI isolates, HR shows all, HL shows hidden lines."),
            KeySet::Single => l.text("G verplaatst, R draait, S schaalt, X verwijdert en Shift + D kopieert, meteen. 1, 3 en 7 zijn de aanzichten voor, rechts en boven.", "G moves, R rotates, S scales, X deletes and Shift + D copies, at once. 1, 3 and 7 are the front, right and top views."),
        }
    }

    /// The keys of the set.
    pub(super) fn keymap(self, entries: &[Entry]) -> Keymap {
        let mut map = Keymap::default();
        let letters = |l: &str| Keys::Letters(l.to_string());
        let own = |map: &mut Keymap, stays: &dyn Fn(&str) -> bool| {
            for e in entries.iter().filter(|e| e.place == Place::Modeller) {
                map.set(e, e.keys.iter().filter(|k| !matches!(k, Keys::Letters(l) if !stays(l))).cloned().collect());
            }
        };
        // a function gets these keys alone, and who had them loses them
        let give = |map: &mut Keymap, id: &str, keys: Vec<Keys>| {
            let Some(entry) = entries.iter().find(|e| e.id == id) else { return };
            for k in &keys {
                while let Some(other) = map.taken(entries, entry, k) {
                    let left = map.of(other).iter().filter(|o| *o != k).cloned().collect();
                    map.set(other, left);
                }
            }
            map.set(entry, keys);
        };
        match self {
            KeySet::Mixed => {}
            KeySet::Pairs => {
                own(&mut map, &|l| l.len() == 2);
                for (id, keys) in [("model.split", ["sl", "sp"].as_slice()), ("object.hide", &["hh"]), ("object.isolate", &["hi"]), ("object.show-all", &["hr"]), ("view.hidden", &["hl"])] {
                    give(&mut map, id, keys.iter().map(|k| letters(k)).collect());
                }
            }
            KeySet::Single => {
                // no pair starts with a letter that has to work at once
                let waits = |l: &str| l.len() == 2 && l.starts_with(['g', 'r', 's', 'x']);
                own(&mut map, &|l| l != "s" && !waits(l));
                for e in entries.iter().filter(|e| e.place == Place::App) {
                    map.set(e, e.keys.iter().filter(|k| !matches!(k, Keys::Letters(l) if waits(l))).cloned().collect());
                }
                give(&mut map, "model.rotate", vec![letters("r")]);
                give(&mut map, "model.scale", vec![letters("s")]);
                give(&mut map, "model.delete", vec![letters("x"), letters("de")]);
                give(&mut map, "model.copy", vec![Keys::Chord(Shortcut { key: ShortcutKey::Char('d'), ctrl: false, shift: true, alt: false }), letters("co")]);
                for (id, digit) in [("camera.front", '1'), ("camera.right", '3'), ("camera.top", '7')] {
                    give(&mut map, id, vec![Keys::Chord(Shortcut { key: ShortcutKey::Char(digit), ctrl: false, shift: false, alt: false })]);
                }
            }
        }
        map
    }
}

/// Key presses the interface or a tool under way needs, which no function can have.
const RESERVED: [NamedKey; 10] =
    [NamedKey::Tab, NamedKey::Enter, NamedKey::Escape, NamedKey::Space, NamedKey::ArrowUp, NamedKey::ArrowDown, NamedKey::ArrowLeft, NamedKey::ArrowRight, NamedKey::Home, NamedKey::End];

/// One way to give a function by the keyboard.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Keys {
    /// One letter, or two typed one after the other (lower case).
    Letters(String),
    Chord(Shortcut),
}

impl From<Shortcut> for Keys {
    fn from(s: Shortcut) -> Keys {
        match s {
            Shortcut { key: ShortcutKey::Char(c), ctrl: false, shift: false, alt: false } if c.is_ascii_alphabetic() => Keys::Letters(c.to_ascii_lowercase().to_string()),
            s => Keys::Chord(s),
        }
    }
}

impl Keys {
    /// Reads the stored form: `wa`, `w`, `ctrl+shift+s`, `f5`.
    pub(super) fn parse(stored: &str) -> Option<Keys> {
        let stored = stored.trim().to_lowercase();
        if (1..=2).contains(&stored.len()) && stored.chars().all(|c| c.is_ascii_alphabetic()) {
            return Some(Keys::Letters(stored));
        }
        Shortcut::parse(&stored).map(Keys::from)
    }

    fn stored(&self) -> String {
        match self {
            Keys::Letters(l) => l.clone(),
            Keys::Chord(s) => s.to_storage(),
        }
    }

    /// As it is shown: `WA`, `Ctrl+S`.
    pub(super) fn label(&self) -> String {
        match self {
            Keys::Letters(l) => l.to_uppercase(),
            Keys::Chord(s) => s.label().to_string(),
        }
    }

    /// The shortcut a menu and the ribbon show and the list of commands is searched by: all but a
    /// pair of letters.
    fn shortcut(&self) -> Option<Shortcut> {
        match self {
            Keys::Chord(s) => Some(*s),
            Keys::Letters(l) if l.len() == 1 => l.chars().next().map(|c| Shortcut { key: ShortcutKey::Char(c), ctrl: false, shift: false, alt: false }),
            Keys::Letters(_) => None,
        }
    }
}

/// Where the keys of a function count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    /// Everywhere; in the Modeller its own plain letters come first.
    App,
    Modeller,
    /// While a sketch is open.
    Sketch,
}

impl Place {
    fn of(id: &str) -> Place {
        if SKETCH.contains(&id) {
            return Place::Sketch;
        }
        match id.split('.').next().unwrap_or(id) {
            "edit" if matches!(id, "edit.undo" | "edit.redo") => Place::App,
            "key" | "model" | "draw" | "annotate" | "project" | "free" | "grid" | "mep" | "studio" | "sketch" | "edit" => Place::Modeller,
            _ => Place::App,
        }
    }

    /// Whether functions at these two places cannot both have `keys`.
    fn clashes(self, other: Place, keys: &Keys) -> bool {
        if self == other {
            return true;
        }
        // a plain letter is the Modeller's own there and the app's elsewhere
        self != Place::Sketch && other != Place::Sketch && matches!(keys, Keys::Chord(s) if s.ctrl || s.alt || matches!(s.key, ShortcutKey::Named(_)))
    }

    /// Why a function here cannot have `keys`; `None` when it can.
    fn refuses(self, keys: &Keys, l: Language) -> Option<&'static str> {
        match keys {
            Keys::Letters(two) if self == Place::Sketch && (two.len() != 2 || two.starts_with(['g', 'h'])) => {
                Some(l.text("In een schets zijn het twee letters, niet beginnend met G of H.", "In a sketch it is two letters, not starting with G or H."))
            }
            Keys::Chord(_) if self == Place::Sketch => Some(l.text("In een schets zijn het twee letters, niet beginnend met G of H.", "In a sketch it is two letters, not starting with G or H.")),
            Keys::Chord(Shortcut { key: ShortcutKey::Named(n), .. }) if RESERVED.contains(n) => Some(l.text("Deze toets is voor de bediening zelf.", "This key works the interface itself.")),
            Keys::Chord(Shortcut { key: ShortcutKey::Named(NamedKey::Backspace), ctrl: false, alt: false, .. }) => Some(l.text("Deze toets is voor de bediening zelf.", "This key works the interface itself.")),
            _ => None,
        }
    }
}

/// A function and the keys it comes with.
pub(super) struct Entry {
    pub(super) id: &'static str,
    pub(super) label: &'static str,
    icon: Option<&'static str>,
    pub(super) place: Place,
    /// The command of the Modeller its letters give.
    key: Option<ModelKey>,
    /// What it does, for a function that is no command of the ribbon.
    message: Option<Msg>,
    pub(super) keys: Vec<Keys>,
}

/// The keys the user changed, by the function's id. None at all is a function without keys.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Keymap {
    changed: BTreeMap<String, Vec<Keys>>,
}

impl Keymap {
    #[cfg(test)]
    pub(super) fn is_changed(&self, id: &str) -> bool {
        self.changed.contains_key(id)
    }

    fn is_empty(&self) -> bool {
        self.changed.is_empty()
    }

    /// The keys of `entry` now.
    pub(super) fn of<'a>(&'a self, entry: &'a Entry) -> &'a [Keys] {
        self.changed.get(entry.id).unwrap_or(&entry.keys)
    }

    /// Gives `entry` these keys; those it comes with are no change.
    fn set(&mut self, entry: &Entry, keys: Vec<Keys>) {
        if keys == entry.keys {
            self.changed.remove(entry.id);
        } else {
            self.changed.insert(entry.id.to_string(), keys);
        }
    }

    /// The other function that has `keys` where `entry` would have them.
    fn taken<'a>(&self, entries: &'a [Entry], entry: &Entry, keys: &Keys) -> Option<&'a Entry> {
        entries.iter().find(|e| e.id != entry.id && e.place.clashes(entry.place, keys) && self.of(e).contains(keys))
    }

    /// The keys kept, as they are stored: `{"file.save": "ctrl+s", "model.wall": ["wa", "w"], "view.grid": null}`.
    fn to_json(&self) -> String {
        let one = |keys: &Vec<Keys>| match keys.as_slice() {
            [] => serde_json::Value::Null,
            [one] => one.stored().into(),
            several => several.iter().map(Keys::stored).collect(),
        };
        let map: serde_json::Map<String, serde_json::Value> = self.changed.iter().map(|(id, keys)| (id.clone(), one(keys))).collect();
        serde_json::to_string_pretty(&map).unwrap_or_else(|_| "{}".into())
    }

    /// Reads the keys kept in `path`; none when there is no file or it cannot be read. One kept
    /// under the id a command had before it moved to another tab goes to its id now.
    pub(super) fn load(path: &std::path::Path) -> Keymap {
        let kept = std::fs::read_to_string(path).ok().and_then(|json| said(&json).ok()).unwrap_or_default();
        Keymap { changed: kept.into_iter().map(|(id, keys)| (id, keys.into_iter().flatten().collect())).collect() }
    }

    fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, self.to_json())
    }

    /// Every function with its keys now, for a file that goes to another computer. The names are
    /// there to read the file by; the ids count.
    pub(super) fn export(&self, entries: &[Entry]) -> String {
        let all: serde_json::Map<String, serde_json::Value> = entries
            .iter()
            .map(|e| (e.id.to_string(), serde_json::json!({ "name": e.label, "keys": self.of(e).iter().map(Keys::stored).collect::<Vec<_>>() })))
            .collect();
        serde_json::to_string_pretty(&serde_json::json!({ "format": FORMAT, "version": 1, "shortcuts": all })).unwrap_or_default()
    }

    /// Reads a set of keys written by [`Keymap::export`], or a file as it is kept. A function the
    /// file does not name gets the keys it comes with.
    pub(super) fn import(json: &str, entries: &[Entry], l: Language) -> Result<(Keymap, Imported), String> {
        let said = said(json)?;
        let mut told = Imported::default();
        let (mut map, mut used) = (Keymap::default(), Vec::<(Place, Keys)>::new());
        told.unknown = said.keys().filter(|id| !entries.iter().any(|e| e.id == *id)).count();
        // what the file says comes before what the other functions come with
        let (named, others): (Vec<&Entry>, Vec<&Entry>) = entries.iter().partition(|e| said.contains_key(e.id));
        told.read = named.len();
        for entry in named.into_iter().chain(others) {
            let wanted: Vec<Option<Keys>> = said.get(entry.id).cloned().unwrap_or_else(|| entry.keys.iter().cloned().map(Some).collect());
            let mut keys = Vec::new();
            for one in wanted {
                let Some(one) = one.filter(|k| entry.place.refuses(k, l).is_none()) else {
                    told.unread += 1;
                    continue;
                };
                if keys.contains(&one) {
                    continue;
                }
                if used.iter().any(|(place, k)| *k == one && place.clashes(entry.place, k)) {
                    told.double += 1;
                    continue;
                }
                used.push((entry.place, one.clone()));
                keys.push(one);
            }
            map.set(entry, keys);
        }
        if told.read == 0 {
            return Err(l.text("In dit bestand staan geen sneltoetsen van deze app.", "This file holds no shortcuts of this app.").to_string());
        }
        Ok((map, told))
    }
}

/// What a file of keys gave.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Imported {
    /// The functions read, the ids no function has, the keys that say nothing, and those two
    /// functions wanted (the first keeps it).
    pub(super) read: usize,
    pub(super) unknown: usize,
    pub(super) unread: usize,
    pub(super) double: usize,
}

impl Imported {
    fn text(self, l: Language) -> String {
        let mut out = format!("{} {}", self.read, l.text("functies ingelezen.", "functions read."));
        for (n, what) in [
            (self.double, l.text("toetsen stonden dubbel en zijn weggelaten.", "keys were there twice and were left out.")),
            (self.unread, l.text("toetsen zijn niet te gebruiken en zijn weggelaten.", "keys cannot be used and were left out.")),
            (self.unknown, l.text("functies kent deze versie niet.", "functions are not known to this version.")),
        ] {
            if n > 0 {
                out.push_str(&format!(" {n} {what}"));
            }
        }
        out
    }
}

/// The keys a file names, by function; a key that says nothing is `None`.
fn said(json: &str) -> Result<BTreeMap<String, Vec<Option<Keys>>>, String> {
    let file: serde_json::Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    let list = file.get("shortcuts").unwrap_or(&file).as_object().ok_or("not a list of shortcuts")?;
    let one = |v: &serde_json::Value| v.as_str().and_then(Keys::parse);
    Ok(list
        .iter()
        .filter_map(|(id, v)| {
            let v = v.get("keys").unwrap_or(v);
            let keys = match v {
                serde_json::Value::Null => Vec::new(),
                serde_json::Value::Array(all) => all.iter().map(one).collect(),
                serde_json::Value::String(_) => vec![one(v)],
                _ => return None,
            };
            Some((crate::product::current_command_id(id).to_string(), keys))
        })
        .collect())
}

/// What a key press needs of the keys.
#[derive(Debug, Default)]
pub(super) struct KeyCache {
    /// The letters as the user set them, of the Modeller and of the other products; `None` as
    /// they come (outside the Modeller: no pairs).
    letters: [Option<Arc<Letters>>; 2],
    sketch: Option<Arc<Vec<(String, usize)>>>,
    /// The first keys of every function, for the menus over the drawing.
    labels: Option<Arc<BTreeMap<&'static str, String>>>,
    /// The letters of the functions changed, for the tooltips.
    aliases: BTreeMap<&'static str, String>,
    /// The other shortcuts of commands, beside the one a menu shows.
    more: Vec<(&'static str, Shortcut)>,
    /// The shortcuts of the functions that are no command.
    own: Vec<(&'static str, Shortcut)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Filter {
    #[default]
    All,
    Changed,
    Without,
}

/// A message of the shortcuts page.
#[derive(Debug, Clone)]
pub enum ShortcutsMsg {
    Search(String),
    Show(u8),
    /// The next key press is the key of this function, beside those it has (`true`) or in their
    /// place.
    Record(&'static str, bool),
    Key(KeyPress),
    /// One letter was typed, and that is all.
    Accept,
    /// The key goes to this function, the other loses it.
    Take,
    Cancel,
    Remove(&'static str, usize),
    Reset(&'static str),
    ResetAll,
    /// Another set of keys, in place of all there are.
    Set(KeySet),
    Export,
    Import,
    Exported(Option<Result<String, String>>),
    Imported(Option<Result<String, String>>),
}

#[derive(Debug, Clone, PartialEq)]
struct Recording {
    id: &'static str,
    add: bool,
    /// The first letter, when one was typed.
    first: Option<char>,
}

/// The state of the shortcuts page.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Editor {
    search: String,
    filter: Filter,
    recording: Option<Recording>,
    /// A key another function has: which function wants it, beside its own or not, the key, and
    /// the id and name of the other.
    conflict: Option<(&'static str, bool, Keys, &'static str, &'static str)>,
    pub(super) notice: Option<String>,
}

impl Editor {
    /// Whether the next key press is for the page.
    pub(super) fn recording(&self) -> bool {
        self.recording.is_some()
    }
}

/// A function's keys while one is recorded: the new ones, which the caller puts in the keymap.
fn pressed(press: &KeyPress) -> Option<Keys> {
    let m: Modifiers = press.modifiers;
    let key = match &press.key {
        Key::Named(NamedKey::Control | NamedKey::Shift | NamedKey::Alt | NamedKey::Super | NamedKey::Meta) | Key::Unidentified => return None,
        Key::Named(n) => ShortcutKey::Named(*n),
        Key::Character(c) => ShortcutKey::Char(c.chars().next()?.to_lowercase().next()?),
    };
    // Shift is part of a character such as + or ?
    let shift = m.shift() && !matches!(key, ShortcutKey::Char(c) if !c.is_alphabetic());
    // (a key that cannot be stored, such as a media key, is none)
    Some(Keys::from(Shortcut { key, ctrl: m.command(), shift, alt: m.alt() })).filter(|k| Keys::parse(&k.stored()).as_ref() == Some(k))
}

fn leaked(text: String) -> &'static str {
    static KEPT: std::sync::Mutex<std::collections::BTreeSet<&'static str>> = std::sync::Mutex::new(std::collections::BTreeSet::new());
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(have) = kept.get(text.as_str()) {
        return have;
    }
    let text: &'static str = Box::leak(text.into_boxed_str());
    kept.insert(text);
    text
}

impl Studio {
    /// Every function with the keys it comes with, in the order of the commands.
    pub(super) fn key_entries(&self) -> Vec<Entry> {
        let l = self.l();
        let mut list: Vec<Entry> = Vec::new();
        for c in self.default_commands() {
            if list.iter().any(|e| e.id == c.id) {
                continue;
            }
            let place = Place::of(c.id);
            // (a sketch command's label ends in the letters it comes with)
            let label = if place == Place::Sketch { c.label.rsplit_once(" (").map_or(c.label, |(name, _)| name) } else { c.label.trim_end_matches('…') };
            list.push(Entry { id: c.id, label, icon: c.icon, place, key: None, message: None, keys: c.shortcut.map(Keys::from).into_iter().collect() });
        }
        let model_key = |list: &mut Vec<Entry>, key: ModelKey, keys: Keys| {
            let id = command_id(key).unwrap_or(match key {
                ModelKey::CreateSimilar => "key.similar",
                ModelKey::Grab => "key.grab",
                ModelKey::JoinMitre => "key.mitre",
                ModelKey::JoinLast => "key.join-type",
                ModelKey::LevelUp => "key.level-up",
                _ => "key.level-down",
            });
            let at = list.iter().position(|e| e.id == id).unwrap_or_else(|| {
                list.push(Entry { id, label: key.label(l), icon: None, place: Place::of(id), key: None, message: Some(Msg::App(Message::ModelKey(key, l))), keys: Vec::new() });
                list.len() - 1
            });
            list[at].key = Some(key);
            list[at].keys.push(keys);
        };
        for (pair, key) in PAIRS {
            model_key(&mut list, *key, Keys::Letters(pair.to_string()));
        }
        for (letter, key) in SINGLE {
            model_key(&mut list, *key, Keys::Letters(letter.to_string()));
        }
        model_key(&mut list, ModelKey::LevelUp, Keys::Chord(Shortcut::named(NamedKey::PageUp)));
        model_key(&mut list, ModelKey::LevelDown, Keys::Chord(Shortcut::named(NamedKey::PageDown)));
        let shift = |c: char| Keys::Chord(Shortcut { key: ShortcutKey::Char(c), ctrl: false, shift: true, alt: false });
        for (keys, id) in COMMANDS.iter().map(|(pair, id)| (Keys::Letters(pair.to_string()), *id)).chain([(shift('h'), "object.show-all"), (shift('i'), "object.isolate")]) {
            if let Some(e) = list.iter_mut().find(|e| e.id == id) {
                e.keys.push(keys);
            }
        }
        use crate::app::modeller::snaps::Snap;
        let named = |n: NamedKey| Keys::Chord(Shortcut::named(n));
        for (id, label, message, keys) in [
            ("key.snaps", l.text("Objectsnaps aan of uit", "Object snaps on or off"), Message::SnapsMaster, named(NamedKey::F3)),
            ("key.next-click-free", l.text("Volgende klik zonder snaps", "Next click without snaps"), Message::SnapsOffOnce, named(NamedKey::F4)),
            ("key.ortho", l.text("Ortho aan of uit", "Ortho on or off"), Message::SnapToggle(Snap::Ortho), named(NamedKey::F8)),
            ("key.polar", l.text("Polar aan of uit", "Polar on or off"), Message::SnapToggle(Snap::Polar), named(NamedKey::F10)),
            ("key.cursor-home", l.text("3D-cursor naar de oorsprong", "3D cursor home"), Message::Cursor3dHome, shift('c')),
        ] {
            list.push(Entry { id, label, icon: None, place: Place::Modeller, key: None, message: Some(Msg::App(message)), keys: vec![keys] });
        }
        for (k, id) in SKETCH.iter().enumerate() {
            let keys = Keys::Letters(suite_modeller::sketch::KEY_PAIRS[k].0.to_string());
            match list.iter_mut().find(|e| e.id == *id) {
                Some(e) => e.keys = vec![keys],
                None => list.push(Entry { id, label: l.text("Lijnen sluiten", "Close the lines"), icon: None, place: Place::Sketch, key: None, message: None, keys: vec![keys] }),
            }
        }
        list
    }

    /// The keys as a key press needs them.
    fn key_cache(&self) -> &KeyCache {
        self.key_cache.get_or_init(|| {
            let entries = self.key_entries();
            let mut cache = KeyCache::default();
            for e in &entries {
                let mut shortcuts = self.keymap.of(e).iter().filter(|k| e.place == Place::App || matches!(k, Keys::Chord(_))).filter_map(Keys::shortcut);
                if e.message.is_some() {
                    cache.own.extend(shortcuts.map(|s| (e.id, s)));
                } else {
                    // the first is the command's own (see `with_own_keys`)
                    shortcuts.next();
                    cache.more.extend(shortcuts.map(|s| (e.id, s)));
                }
            }
            if self.keymap.is_empty() {
                return cache;
            }
            let step = |e: &Entry| e.key.map_or(Step::Command(e.id), Step::Key);
            let letters = |place: Place, only_changed: bool| -> Vec<(String, Step)> {
                entries
                    .iter()
                    .filter(|e| e.place == place && (!only_changed || self.keymap.changed.contains_key(e.id)))
                    .flat_map(|e| self.keymap.of(e).iter().filter_map(move |k| match k {
                        // (a letter alone of the app is given back to it)
                        Keys::Letters(l) if place == Place::Modeller || l.len() == 2 => Some((l.clone(), step(e))),
                        _ => None,
                    }))
                    .collect()
            };
            cache.letters[0] = Some(Arc::new(Letters::new([letters(Place::Modeller, false), letters(Place::App, false)].concat())));
            // outside the Modeller a letter waits for a second one only for a pair the user made
            cache.letters[1] = Some(letters(Place::App, true)).filter(|l| !l.is_empty()).map(|l| Arc::new(Letters::new(l)));
            let sketch = SKETCH.iter().enumerate().filter_map(|(k, id)| Some((k, entries.iter().find(|e| e.id == *id)?)));
            cache.sketch = Some(Arc::new(sketch.flat_map(|(k, e)| self.keymap.of(e).iter().map(move |keys| (keys.stored(), k))).collect()));
            cache.labels = Some(Arc::new(entries.iter().filter_map(|e| Some((e.id, self.keymap.of(e).first()?.label()))).collect()));
            for e in entries.iter().filter(|e| self.keymap.changed.contains_key(e.id)) {
                let all: Vec<String> = self.keymap.of(e).iter().filter(|k| matches!(k, Keys::Letters(l) if e.place != Place::App || l.len() == 2)).map(Keys::label).collect();
                cache.aliases.insert(e.id, all.join(", "));
            }
            cache
        })
    }

    /// The keys, the product or the language changed: what a key press needs is made again.
    pub(super) fn keys_changed(&mut self) {
        self.key_cache = std::sync::OnceLock::new();
        let letters = self.key_cache().letters[usize::from(self.product() != Product::Modeller)].clone();
        self.keys.set_letters(letters);
    }

    /// Gives the project shown the keys its sketch and its menus go by.
    pub(super) fn tell_keys(&mut self) {
        if self.keymap.is_empty() && self.app.modeller.key_labels.is_none() {
            return;
        }
        let (sketch, labels) = (self.key_cache().sketch.clone(), self.key_cache().labels.clone());
        self.app.modeller.sketch_pairs = sketch;
        self.app.modeller.key_labels = labels;
    }

    /// Puts the user's keys in the commands: the shortcut the ribbon and the menus show, and in
    /// the Modeller the letters in the tooltip.
    pub(super) fn with_own_keys(&self, commands: &mut [Command<Msg>]) {
        let modeller = self.product() == Product::Modeller;
        let cache = if self.keymap.is_empty() { None } else { Some(self.key_cache()) };
        for c in commands {
            if let Some(keys) = self.keymap.changed.get(c.id) {
                let place = Place::of(c.id);
                c.shortcut = keys.iter().filter(|k| place == Place::App || matches!(k, Keys::Chord(_))).find_map(Keys::shortcut);
            }
            if !modeller {
                continue;
            }
            let letters = match cache.and_then(|cache| cache.aliases.get(c.id)) {
                Some(own) => Some(own.clone()).filter(|l| !l.is_empty()),
                None => crate::app::modeller::key_actions::aliases_of(c.id),
            };
            if Place::of(c.id) == Place::Sketch {
                if cache.is_some_and(|cache| cache.aliases.contains_key(c.id)) {
                    let name = c.label.rsplit_once(" (").map_or(c.label, |(name, _)| name);
                    c.label = letters.map_or(name, |l| leaked(format!("{name} ({l})")));
                }
            } else if let Some(letters) = letters {
                let text = format!("{} ({letters})", c.description());
                *c = c.clone().detail(&text);
            }
        }
    }

    /// The message of the command this key press gives.
    pub(super) fn find_key(&self, key: &Key, modifiers: Modifiers) -> Option<Msg> {
        let commands = self.commands();
        cm::find(&commands, key, modifiers).or_else(|| {
            let more = self.key_cache().more.iter().filter(|(_, s)| s.matches(key, modifiers));
            more.filter_map(|(id, _)| commands.iter().find(|c| c.id == *id && c.enabled)).map(|c| c.message.clone()).next()
        })
    }

    /// The function without a command that this key press gives in the Modeller, by its id.
    pub(super) fn own_key(&self, press: &KeyPress) -> Option<&'static str> {
        self.key_cache().own.iter().find(|(_, s)| s.matches(&press.key, press.modifiers)).map(|(id, _)| *id)
    }

    /// The function `id` run as its key does; nothing for a command that is off.
    pub(super) fn run_key(&mut self, id: &str) -> Task<Msg> {
        let command = self.commands().into_iter().find(|c| c.id == id);
        let message = match command {
            Some(c) => Some(c.message).filter(|_| c.enabled),
            None => self.key_entries().into_iter().find(|e| e.id == id).and_then(|e| e.message),
        };
        message.map_or_else(Task::none, |m| self.update(m))
    }

    /// Whether function `id` has these two letters.
    pub(super) fn has_pair(&self, id: &str, letters: &str) -> bool {
        self.key_entries().iter().any(|e| e.id == id && self.keymap.of(e).iter().any(|k| matches!(k, Keys::Letters(l) if l == letters)))
    }

    /// Whether letters outside the Modeller can be a pair the user made.
    pub(super) fn has_app_pairs(&self) -> bool {
        self.key_cache().letters[1].is_some()
    }

    pub(super) fn shortcuts_message(&mut self, message: ShortcutsMsg) -> Task<Msg> {
        let l = self.l();
        let before = self.keymap.clone();
        match message {
            ShortcutsMsg::Search(s) => self.shortcuts.search = s,
            ShortcutsMsg::Show(k) => self.shortcuts.filter = [Filter::All, Filter::Changed, Filter::Without][usize::from(k).min(2)],
            ShortcutsMsg::Record(id, add) => {
                self.shortcuts.recording = Some(Recording { id, add, first: None });
                self.shortcuts.conflict = None;
                self.shortcuts.notice = None;
            }
            ShortcutsMsg::Cancel => {
                self.shortcuts.recording = None;
                self.shortcuts.conflict = None;
                self.shortcuts.notice = None;
            }
            ShortcutsMsg::Key(press) => self.record_key(&press),
            ShortcutsMsg::Accept => {
                if let Some(Recording { id, add, first: Some(c) }) = self.shortcuts.recording.clone() {
                    self.give_keys(id, add, Keys::Letters(c.to_string()));
                }
            }
            ShortcutsMsg::Take => {
                if let Some((id, add, keys, other, _)) = self.shortcuts.conflict.take() {
                    let entries = self.key_entries();
                    if let Some(other) = entries.iter().find(|e| e.id == other) {
                        let left = self.keymap.of(other).iter().filter(|k| **k != keys).cloned().collect();
                        self.keymap.set(other, left);
                    }
                    self.give_keys(id, add, keys);
                }
            }
            ShortcutsMsg::Remove(id, k) => {
                if let Some(entry) = self.key_entries().iter().find(|e| e.id == id) {
                    let mut keys = self.keymap.of(entry).to_vec();
                    if k < keys.len() {
                        keys.remove(k);
                    }
                    self.keymap.set(entry, keys);
                }
            }
            ShortcutsMsg::Reset(id) => {
                self.shortcuts.notice = None;
                self.reset_keys(id, l);
            }
            ShortcutsMsg::ResetAll => {
                self.keymap = Keymap::default();
                self.shortcuts = Editor { notice: Some(l.text("Alle sneltoetsen staan weer op de standaard.", "All shortcuts are as they came.").into()), ..Editor::default() };
            }
            ShortcutsMsg::Set(set) => {
                self.keymap = set.keymap(&self.key_entries());
                self.shortcuts = Editor { notice: Some(set.told(l).into()), ..Editor::default() };
            }
            ShortcutsMsg::Export => return self.export_keys(),
            ShortcutsMsg::Import => return import_task(),
            ShortcutsMsg::Exported(None) | ShortcutsMsg::Imported(None) => {}
            ShortcutsMsg::Exported(Some(Ok(file))) => self.shortcuts.notice = Some(format!("{} {file}", l.text("Opgeslagen:", "Saved:"))),
            ShortcutsMsg::Exported(Some(Err(e))) => self.shortcuts.notice = Some(format!("{} {e}", l.text("Opslaan is niet gelukt:", "Could not save:"))),
            ShortcutsMsg::Imported(Some(read)) => {
                let done = read.and_then(|json| Keymap::import(&json, &self.key_entries(), l));
                self.shortcuts.recording = None;
                self.shortcuts.conflict = None;
                self.shortcuts.notice = Some(match done {
                    Ok((map, told)) => {
                        self.keymap = map;
                        told.text(l)
                    }
                    Err(e) => format!("{} {e}", l.text("Importeren is niet gelukt:", "Could not import:")),
                });
            }
        }
        if self.keymap != before {
            self.keys_changed();
            if let Some(Err(e)) = self.keymap_path.as_ref().map(|path| self.keymap.save(path)) {
                self.shortcuts.notice = Some(format!("{} {e}", l.text("Bewaren is niet gelukt:", "Could not keep it:")));
            }
        }
        Task::none()
    }

    /// Back to the keys function `id` comes with; one that another function has by now stays there.
    fn reset_keys(&mut self, id: &str, l: Language) {
        let entries = self.key_entries();
        let Some(entry) = entries.iter().find(|e| e.id == id) else { return };
        let (free, taken): (Vec<Keys>, Vec<Keys>) = entry.keys.iter().cloned().partition(|k| self.keymap.taken(&entries, entry, k).is_none());
        self.keymap.set(entry, free);
        if let Some(other) = taken.first().and_then(|k| Some((k.label(), self.keymap.taken(&entries, entry, k)?.label))) {
            self.shortcuts.notice = Some(format!("{} {} {}.", other.0, l.text("hoort nu bij", "now belongs to"), other.1));
        }
    }

    /// A key pressed while the keys of a function are recorded.
    fn record_key(&mut self, press: &KeyPress) {
        let Some(Recording { id, add, first }) = self.shortcuts.recording.clone() else { return };
        if press.key == Key::Named(NamedKey::Escape) {
            self.shortcuts.recording = None;
            self.shortcuts.notice = None;
            return;
        }
        match (pressed(press), first) {
            (Some(Keys::Letters(c)), Some(first)) => self.give_keys(id, add, Keys::Letters(format!("{first}{c}"))),
            (Some(Keys::Letters(c)), None) => {
                self.shortcuts.notice = None;
                self.shortcuts.recording = Some(Recording { id, add, first: c.chars().next() });
            }
            (Some(keys), _) => self.give_keys(id, add, keys),
            (None, _) => {}
        }
    }

    /// Function `id` gets `keys`, beside its own or in their place; one another function has is
    /// asked about first.
    fn give_keys(&mut self, id: &'static str, add: bool, keys: Keys) {
        let l = self.l();
        let entries = self.key_entries();
        let Some(entry) = entries.iter().find(|e| e.id == id) else { return };
        if let Some(why) = entry.place.refuses(&keys, l) {
            self.shortcuts.notice = Some(why.to_string());
            self.shortcuts.recording = Some(Recording { id, add, first: None });
            return;
        }
        self.shortcuts.recording = None;
        self.shortcuts.notice = None;
        if let Some(other) = self.keymap.taken(&entries, entry, &keys) {
            self.shortcuts.conflict = Some((id, add, keys, other.id, other.label));
            return;
        }
        let mut now = if add { self.keymap.of(entry).to_vec() } else { Vec::new() };
        if !now.contains(&keys) {
            now.push(keys);
        }
        self.keymap.set(entry, now);
    }

    /// Asks where, and writes every function with its keys there (in the browser: to the downloads).
    fn export_keys(&self) -> Task<Msg> {
        let json = self.keymap.export(&self.key_entries());
        let name = self.l().text("sneltoetsen.json", "shortcuts.json");
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dialog = crate::app::dialog_titled(self.l().text("Sneltoetsen exporteren", "Export shortcuts")).set_file_name(name).add_filter("JSON", &["json"]);
            crate::app::ask(
                dialog,
                move |dialog| async move {
                    let path = dialog.save_file().await?.path().to_path_buf();
                    Some(std::fs::write(&path, json).map(|()| path.display().to_string()).map_err(|e| e.to_string()))
                },
                |done| Msg::Shortcuts(ShortcutsMsg::Exported(done)),
            )
        }
        #[cfg(target_arch = "wasm32")]
        {
            let done = crate::ui::host_io::deliver(name.to_string(), json.into_bytes(), "application/json", self.l());
            Task::perform(done, |done| Msg::Shortcuts(ShortcutsMsg::Exported(Some(done))))
        }
    }

    /// The Shortcuts page of the settings: every function with its keys, found by its name or by a
    /// key, and a file to and from.
    pub(super) fn shortcuts_page(&self, look: Look) -> Element<'_, Msg> {
        let l = self.l();
        let send = Msg::Shortcuts;
        let editor = &self.shortcuts;
        let entries = self.key_entries();
        let needle = editor.search.trim().to_lowercase();
        let found = |e: &Entry| {
            let keys = self.keymap.of(e);
            let shown = match editor.filter {
                Filter::All => true,
                Filter::Changed => self.keymap.changed.contains_key(e.id),
                Filter::Without => keys.is_empty(),
            };
            shown && (needle.is_empty() || e.label.to_lowercase().contains(&needle) || keys.iter().any(|k| k.label().to_lowercase().starts_with(&needle)))
        };
        let filter = |k: u8, this: Filter, label: &'static str| w::button(look, label, if editor.filter == this { K::Secondary } else { K::Quiet }, D::Compact, None, Some(send(ShortcutsMsg::Show(k))));
        let changed = self.keymap.changed.len();
        let chosen = KeySet::ALL.into_iter().find(|set| self.keymap == set.keymap(&entries));
        let sets = KeySet::ALL.into_iter().fold(row![w::body(look, l.text("Toetsenset", "Key set"))].spacing(6).align_y(iced::Alignment::Center), |row, set| {
            let on = chosen == Some(set);
            row.push(w::button(look, set.label(l), if on { K::Secondary } else { K::Quiet }, D::Compact, None, Some(send(ShortcutsMsg::Set(set)))))
        });
        let mut page = column![
            sets,
            row![
                filter(0, Filter::All, l.text("Alle functies", "All functions")),
                filter(1, Filter::Changed, l.text("Aangepast", "Changed")),
                filter(2, Filter::Without, l.text("Zonder sneltoets", "Without a shortcut")),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center),
            row![
                w::text_field(look, l.text("Zoek een functie of een toets", "Find a function or a key"), &editor.search, Some(move |s| send(ShortcutsMsg::Search(s))), D::Regular, None),
                w::button(look, l.text("Importeren…", "Import…"), K::Secondary, D::Compact, None, Some(send(ShortcutsMsg::Import))),
                w::button(look, l.text("Exporteren…", "Export…"), K::Secondary, D::Compact, None, Some(send(ShortcutsMsg::Export))),
                w::button(look, l.text("Alles standaard", "Reset all"), K::Quiet, D::Compact, None, (changed > 0).then_some(send(ShortcutsMsg::ResetAll))),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center),
        ]
        .spacing(10);
        if let Some((_, _, keys, _, other)) = &editor.conflict {
            page = page.push(
                row![
                    w::body(look, format!("{} {} {}.", keys.label(), l.text("hoort al bij", "already belongs to"), other)).width(Length::Fill),
                    w::button(look, l.text("Annuleren", "Cancel"), K::Quiet, D::Compact, None, Some(send(ShortcutsMsg::Cancel))),
                    w::button(look, l.text("Overnemen", "Take it over"), K::Primary, D::Compact, None, Some(send(ShortcutsMsg::Take))),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
            );
        }
        // what was just done, else what the set chosen is
        if let Some(notice) = &editor.notice {
            page = page.push(w::body(look, notice.as_str()));
        } else if let Some(set) = chosen {
            page = page.push(w::body(look, set.told(l)));
        }
        let mut list = column![].spacing(2);
        let mut shown = 0;
        for (name, wanted) in groups(l) {
            let of_group: Vec<&Entry> = entries.iter().filter(|e| group_of(e.id) == wanted && found(e)).collect();
            if of_group.is_empty() {
                continue;
            }
            list = list.push(container(w::mono_label(look, name)).padding(iced::Padding { top: 10.0, right: 8.0, bottom: 4.0, left: 8.0 }));
            shown += of_group.len();
            for e in of_group {
                list = list.push(self.shortcut_row(look, e));
            }
        }
        if shown == 0 {
            list = list.push(w::secondary(look, l.text("Geen functie gevonden.", "No function found.")));
        }
        let fixed = [
            (l.text("Stoppen", "Stop"), "Esc"),
            (l.text("Bewerken en klaar", "Edit and finish"), "Tab"),
            (l.text("Laatste functie herhalen", "Repeat the last function"), l.text("Spatie", "Space")),
            (l.text("Langs een as houden, tijdens verplaatsen", "Hold to an axis, while moving"), "X, Y, Z"),
            (l.text("Door de 3D-weergave bewegen", "Move through the 3D view"), "W, A, S, D, Q, E"),
            (l.text("3D-cursor plaatsen", "Place the 3D cursor"), l.text("Shift + rechtermuisknop", "Shift + right button")),
        ];
        if needle.is_empty() && editor.filter == Filter::All {
            list = list.push(container(w::mono_label(look, l.text("Vast", "Fixed"))).padding(iced::Padding { top: 10.0, right: 8.0, bottom: 4.0, left: 8.0 }));
            for (what, keys) in fixed {
                list = list.push(container(row![w::body(look, what).width(Length::Fill), text(keys).size(look.text.label).font(fonts::MONO)].spacing(10)).padding([4, 8]));
            }
        }
        let list = iced::widget::scrollable(container(list).padding(iced::Padding::ZERO.right(18))).height(Length::Fill);
        page.push(list).height(Length::Fill).into()
    }

    /// One function: its name, its keys (each taken away by its cross) and what can be done.
    fn shortcut_row(&self, look: Look, e: &Entry) -> Element<'_, Msg> {
        let l = self.l();
        let send = Msg::Shortcuts;
        let named = |element: Element<'static, Msg>, what: &str| -> Element<'static, Msg> { openaec_ui::design::a11y::named(element, openaec_ui::design::a11y::Role::Button, format!("{what}: {}", e.label)) };
        let icon: Element<'_, Msg> = e.icon.map_or_else(|| Space::new().width(16).into(), |icon| w::glyph(icon, 16.0, look.color.text, look.color.accent_text));
        let mut line = row![icon, w::body(look, e.label).width(Length::Fill)].spacing(8).align_y(iced::Alignment::Center);
        if let Some(recording) = self.shortcuts.recording.as_ref().filter(|r| r.id == e.id) {
            match recording.first {
                Some(c) => {
                    let c = c.to_ascii_uppercase();
                    line = line.push(text(format!("{c}  {}", l.text("en nog een letter, of", "and one more letter, or"))).size(look.text.label).color(look.color.accent_text));
                    line = line.push(w::button(look, leaked(format!("{} {c}", l.text("Alleen", "Only"))), K::Primary, D::Compact, None, Some(send(ShortcutsMsg::Accept))));
                }
                None => line = line.push(text(l.text("Druk een toets, of twee letters…", "Press a key, or two letters…")).size(look.text.label).color(look.color.accent_text)),
            }
            line = line.push(w::button(look, l.text("Stoppen", "Stop"), K::Secondary, D::Compact, None, Some(send(ShortcutsMsg::Cancel))));
        } else {
            let keys = self.keymap.of(e);
            for (k, one) in keys.iter().enumerate() {
                let label = leaked(format!("{}  ×", one.label()));
                line = line.push(named(w::button(look, label, K::Secondary, D::Compact, None, Some(send(ShortcutsMsg::Remove(e.id, k)))), &format!("{} {}", l.text("Weghalen", "Take away"), one.label())));
            }
            line = line.push(named(w::button(look, l.text("Wijzigen", "Change"), K::Quiet, D::Compact, None, Some(send(ShortcutsMsg::Record(e.id, false)))), l.text("Wijzigen", "Change")));
            if !keys.is_empty() {
                line = line.push(named(w::button(look, "+", K::Quiet, D::Compact, None, Some(send(ShortcutsMsg::Record(e.id, true)))), l.text("Toevoegen", "Add")));
            }
            if self.keymap.changed.contains_key(e.id) {
                line = line.push(named(w::button(look, l.text("Standaard", "Default"), K::Quiet, D::Compact, None, Some(send(ShortcutsMsg::Reset(e.id)))), l.text("Standaard", "Default")));
            }
        }
        container(line).padding([2, 8]).into()
    }
}

/// The groups of the page, in order: the name, and what [`group_of`] says of its functions.
fn groups(l: Language) -> [(&'static str, &'static str); 13] {
    [
        (l.text("Bestand", "File"), "file"),
        (l.text("Bewerken en selecteren", "Edit and select"), "edit"),
        (l.text("Modelleren", "Model"), "model"),
        (l.text("Schets", "Sketch"), "sketch"),
        (l.text("Tekenen", "Draw"), "draw"),
        (l.text("Annoteren en bladen", "Annotate and sheets"), "annotate"),
        (l.text("Weergave en camera", "Display and camera"), "view"),
        (l.text("Doorsnede", "Section"), "section"),
        (l.text("Meten", "Measure"), "measure"),
        (l.text("Puntenwolk", "Point cloud"), "cloud"),
        (l.text("Controle en overleg", "Checks and issues"), "check"),
        (l.text("Programma", "Application"), "app"),
        (l.text("Overig", "Other"), "other"),
    ]
}

fn group_of(id: &str) -> &'static str {
    match id.split('.').next().unwrap_or(id) {
        "file" => "file",
        "edit" | "selection" | "object" => "edit",
        "model" | "free" | "mep" | "studio" | "key" | "grid" => "model",
        "sketch" => "sketch",
        "draw" => "draw",
        "annotate" | "project" | "sheets" => "annotate",
        "view" | "camera" => "view",
        "section" => "section",
        "measure" => "measure",
        "cloud" => "cloud",
        "bcf" | "clash" | "collaborate" | "ids" => "check",
        "app" | "product" => "app",
        _ => "other",
    }
}

/// Asks for a file of keys and reads it.
fn import_task() -> Task<Msg> {
    crate::app::ask(
        rfd::AsyncFileDialog::new().add_filter("JSON", &["json"]),
        |dialog| async move {
            let file = dialog.pick_file().await?;
            Some(String::from_utf8(file.read().await).map_err(|e| e.to_string()))
        },
        |read| Msg::Shortcuts(ShortcutsMsg::Imported(read)),
    )
}
