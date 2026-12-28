//! The link of a project's type to the general library it was taken from.
//!
//! A type a project takes from a general library (the one compiled in, the Dutch template) keeps
//! a [`Link`]: where it came from (the library's key and the type's id there) and the state it
//! was taken at, as a fingerprint of everything the type holds but its id. While linked, a
//! type is **in sync**: when the general library's type has another fingerprint than the one
//! the link remembers, the project's type becomes what the general library's is
//! ([`Library::sync`]); the program does that when a project is opened and when asked to. A link
//! can be **broken**: the type is then the project's own, which no change of the general library
//! reaches, until the link is restored ([`Library::restore_link`]), which takes the general
//! library's version again.
//!
//! A project from before the links has none, and its types stay as they are: they are the
//! project's own ([`Library::link_of`] says nothing of them).

use crate::Library;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The kinds of type that can be linked: the ones the project keeps in its library and that its
/// elements hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    BuildUp,
    Linear,
    System,
    Object,
    Connection,
    Service,
    Cover,
}

impl LinkKind {
    pub const ALL: [LinkKind; 7] = [Self::BuildUp, Self::Linear, Self::System, Self::Object, Self::Connection, Self::Service, Self::Cover];
}

/// The tie of one type of a project's library to a type of a general library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub kind: LinkKind,
    /// The type's id in the project's library.
    pub id: String,
    /// The key of the general library it was taken from.
    pub source: String,
    /// Its id there.
    pub source_id: String,
    /// What the general library's type was like when it was taken, or last synced (see
    /// [`Library::fingerprint`]).
    pub state: String,
    /// Whether the link is broken: the type is the project's own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub broken: bool,
}

/// The key of the library compiled in.
pub const GENERAL: &str = "general";

/// The key of the Dutch template.
pub const NETHERLANDS: &str = "netherlands";

/// The general library of a key: the one compiled in, or the Dutch template. The program has no
/// other general library it can read without being asked.
pub fn source(key: &str) -> Option<&'static Library> {
    use std::sync::OnceLock;
    static GENERAL_LIBRARY: OnceLock<Library> = OnceLock::new();
    static DUTCH_LIBRARY: OnceLock<Library> = OnceLock::new();
    match key {
        GENERAL => Some(GENERAL_LIBRARY.get_or_init(Library::general)),
        NETHERLANDS => Some(DUTCH_LIBRARY.get_or_init(crate::dutch::library)),
        _ => None,
    }
}

/// FNV-1a, 64 bits, as hexadecimal.
fn fnv(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    format!("{hash:016x}")
}

/// What a type holds, without its id, in a fixed order. That a project reaches for it first (a
/// favourite) says nothing of the type.
fn content(value: Option<Value>) -> Option<String> {
    let mut value = value?;
    if let Some(map) = value.as_object_mut() {
        map.remove("id");
        map.remove("favourite");
    }
    serde_json::to_string(&value).ok()
}

impl Library {
    /// What kind of type `id` is here, when the library has it. An id is of one kind.
    pub fn link_kind(&self, id: &str) -> Option<LinkKind> {
        LinkKind::ALL.into_iter().find(|kind| self.has(*kind, id))
    }

    /// Whether the library has a type `id` of `kind`.
    pub fn has(&self, kind: LinkKind, id: &str) -> bool {
        match kind {
            LinkKind::BuildUp => self.buildup(id).is_some(),
            LinkKind::Linear => self.linear_type(id).is_some(),
            LinkKind::System => self.system_type(id).is_some(),
            LinkKind::Object => self.object_type(id).is_some(),
            LinkKind::Connection => self.connection_type(id).is_some(),
            LinkKind::Service => self.service_type(id).is_some(),
            LinkKind::Cover => self.cover_type(id).is_some(),
        }
    }

    /// What type `id` of `kind` holds, as a fingerprint that is the same for the same content
    /// under another id; `None` when the library has no such type.
    pub fn fingerprint(&self, kind: LinkKind, id: &str) -> Option<String> {
        let value = match kind {
            LinkKind::BuildUp => serde_json::to_value(self.buildup(id)?),
            LinkKind::Linear => serde_json::to_value(self.linear_type(id)?),
            LinkKind::System => serde_json::to_value(self.system_type(id)?),
            LinkKind::Object => serde_json::to_value(self.object_type(id)?),
            LinkKind::Connection => serde_json::to_value(self.connection_type(id)?),
            LinkKind::Service => serde_json::to_value(self.service_type(id)?),
            LinkKind::Cover => serde_json::to_value(self.cover_type(id)?),
        };
        content(value.ok()).map(|text| fnv(&text))
    }

    /// The link of type `id`, when it has one (broken or not).
    pub fn link_of(&self, id: &str) -> Option<&Link> {
        let kind = self.link_kind(id)?;
        self.links.iter().find(|l| l.kind == kind && l.id == id)
    }

    /// Whether type `id` follows the general library: it has a link and the link is not broken.
    pub fn in_sync(&self, id: &str) -> bool {
        self.link_of(id).is_some_and(|l| !l.broken)
    }

    /// Notes that type `id` of this library was taken from `source`'s type `source_id`, which
    /// `from` has as it is now. Replaces a link the type had.
    pub fn link_taken(&mut self, source: &str, from: &Library, source_id: &str, id: &str) -> bool {
        let Some(kind) = self.link_kind(id) else { return false };
        let Some(state) = from.fingerprint(kind, source_id) else { return false };
        self.links.retain(|l| !(l.kind == kind && l.id == id));
        self.links.push(Link { kind, id: id.to_string(), source: source.to_string(), source_id: source_id.to_string(), state, broken: false });
        true
    }

    /// Links every type of this library that `from` has just as it is, by the same id, to
    /// `source`; what a project that starts as a copy of a general library does. Returns how
    /// many.
    pub fn link_all(&mut self, source: &str, from: &Library) -> usize {
        let mut linked = 0;
        for kind in LinkKind::ALL {
            for id in self.ids(kind) {
                if self.links.iter().any(|l| l.kind == kind && l.id == id) {
                    continue;
                }
                if self.fingerprint(kind, &id).is_some_and(|mine| from.fingerprint(kind, &id) == Some(mine)) && self.link_taken(source, from, &id, &id) {
                    linked += 1;
                }
            }
        }
        linked
    }

    /// The ids of the types of `kind`.
    pub fn ids(&self, kind: LinkKind) -> Vec<String> {
        match kind {
            LinkKind::BuildUp => self.buildups.iter().map(|t| t.id.clone()).collect(),
            LinkKind::Linear => self.linear_types.iter().map(|t| t.id.clone()).collect(),
            LinkKind::System => self.system_types.iter().map(|t| t.id.clone()).collect(),
            LinkKind::Object => self.object_types.iter().map(|t| t.id.clone()).collect(),
            LinkKind::Connection => self.connection_types.iter().map(|t| t.id.clone()).collect(),
            LinkKind::Service => self.service_types.iter().map(|t| t.id.clone()).collect(),
            LinkKind::Cover => self.cover_types.iter().map(|t| t.id.clone()).collect(),
        }
    }

    /// Type `id` of `kind` made what `from`'s `source_id` is, under its own id, with the
    /// materials it needs that this library lacks. False when `from` has no such type or this
    /// library has no type `id`.
    fn replace_from(&mut self, kind: LinkKind, id: &str, from: &Library, source_id: &str) -> bool {
        let _ = self.bring_materials_of(from, kind, source_id);
        macro_rules! put {
            ($list:ident, $get:ident) => {{
                let Some(mut fresh) = from.$get(source_id).cloned() else { return false };
                let Some(at) = self.$list.iter().position(|t| t.id == id) else { return false };
                fresh.id = id.to_string();
                self.$list[at] = fresh;
                true
            }};
        }
        match kind {
            LinkKind::BuildUp => put!(buildups, buildup),
            LinkKind::Linear => put!(linear_types, linear_type),
            LinkKind::System => put!(system_types, system_type),
            LinkKind::Object => put!(object_types, object_type),
            LinkKind::Connection => put!(connection_types, connection_type),
            LinkKind::Service => put!(service_types, service_type),
            LinkKind::Cover => put!(cover_types, cover_type),
        }
    }

    /// The types that follow the general libraries (`source` gives the library of a key) made
    /// what the general library's types are now, where those have changed since the link was
    /// made or last synced. The ids of the types that changed.
    pub fn sync<'a>(&mut self, source: &dyn Fn(&str) -> Option<&'a Library>) -> Vec<String> {
        let mut changed = Vec::new();
        for k in 0..self.links.len() {
            let link = self.links[k].clone();
            if link.broken {
                continue;
            }
            let Some((from, now)) = source(&link.source).and_then(|from| Some((from, from.fingerprint(link.kind, &link.source_id)?))) else {
                // (the general library no longer has it: a type that is not as it was taken
                // follows nothing any more, and is the project's own)
                self.links[k].broken = self.fingerprint(link.kind, &link.id).as_ref() != Some(&link.state);
                continue;
            };
            if now == link.state {
                continue;
            }
            if self.replace_from(link.kind, &link.id, from, &link.source_id) {
                self.links[k].state = now;
                changed.push(link.id);
            }
        }
        changed
    }

    /// Breaks the link of type `id`: the type is the project's own. False when it has none
    /// (or it is broken already).
    pub fn break_link(&mut self, id: &str) -> bool {
        let Some(kind) = self.link_kind(id) else { return false };
        match self.links.iter_mut().find(|l| l.kind == kind && l.id == id && !l.broken) {
            Some(link) => {
                link.broken = true;
                true
            }
            None => false,
        }
    }

    /// Restores the link of type `id`: the type becomes the general library's again and follows
    /// it. False when the type has no link or the general library no longer has its type.
    pub fn restore_link<'a>(&mut self, id: &str, source: &dyn Fn(&str) -> Option<&'a Library>) -> bool {
        let Some(kind) = self.link_kind(id) else { return false };
        let Some(k) = self.links.iter().position(|l| l.kind == kind && l.id == id) else { return false };
        let link = self.links[k].clone();
        let Some(from) = source(&link.source) else { return false };
        let Some(now) = from.fingerprint(kind, &link.source_id) else { return false };
        if !self.replace_from(kind, id, from, &link.source_id) {
            return false;
        }
        self.links[k].state = now;
        self.links[k].broken = false;
        true
    }

    /// Links type `id`, which has no link, to the type of a general library that is just as it:
    /// the first of `sources` (a key and its library) that has one. Gives the key.
    pub fn link_to_identical(&mut self, id: &str, sources: &[(&str, &Library)]) -> Option<String> {
        let kind = self.link_kind(id)?;
        if self.links.iter().any(|l| l.kind == kind && l.id == id) {
            return None;
        }
        let mine = self.fingerprint(kind, id)?;
        for (key, from) in sources {
            // the same id first, else any type of the library that is just as it
            let found = from.ids(kind).into_iter().find(|other| other == id && from.fingerprint(kind, other).as_ref() == Some(&mine)).or_else(|| from.ids(kind).into_iter().find(|other| from.fingerprint(kind, other).as_ref() == Some(&mine)));
            if let Some(source_id) = found {
                self.link_taken(key, from, &source_id, id);
                return Some((*key).to_string());
            }
        }
        None
    }

    pub(crate) fn links_to_ifcx(&self) -> Value {
        serde_json::to_value(&self.links).unwrap_or(Value::Null)
    }

    pub(crate) fn adopt_links(&mut self, value: &Value) {
        if let Ok(links) = serde_json::from_value::<Vec<Link>>(value.clone()) {
            self.links = links.into_iter().filter(|l| self.fingerprint(l.kind, &l.id).is_some()).collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> (Library, Library) {
        let general = Library::starter();
        let mut project = Library::starter();
        assert!(project.link_all(GENERAL, &general) > 10, "the starter's types are linked");
        (general, project)
    }

    #[test]
    fn a_change_of_the_general_library_reaches_a_linked_type_and_not_a_broken_one() {
        let (mut general, mut project) = pair();
        let id = general.object_types[0].id.clone();
        let other = general.object_types[1].id.clone();
        for o in general.object_types.iter_mut().filter(|o| o.id == id || o.id == other) {
            o.size[0] += 0.1;
        }
        assert!(project.break_link(&other));
        let was = (project.object_type(&id).unwrap().size, project.object_type(&other).unwrap().size);
        let changed = project.sync(&|key| (key == GENERAL).then_some(&general));
        assert_eq!(changed, vec![id.clone()]);
        assert_eq!(project.object_type(&id).unwrap().size, general.object_type(&id).unwrap().size);
        assert_eq!(project.object_type(&other).unwrap().size, was.1, "a broken link does not follow");
        assert!(project.sync(&|key| (key == GENERAL).then_some(&general)).is_empty(), "synced, nothing more to do");
        // restored, it takes the general library's version again
        assert!(project.restore_link(&other, &|key| (key == GENERAL).then_some(&general)));
        assert_eq!(project.object_type(&other).unwrap().size, general.object_type(&other).unwrap().size);
        assert!(project.in_sync(&other));
    }

    #[test]
    fn a_favourite_stays_linked_and_a_type_the_general_library_lost_becomes_the_projects_own() {
        let (mut general, mut project) = pair();
        let id = project.connection_types[0].id.clone();
        let state = project.link_of(&id).unwrap().state.clone();
        project.connection_types[0].favourite = true;
        assert_eq!(project.fingerprint(LinkKind::Connection, &id), Some(state));
        // the general library no longer has two of its types; one was changed here meanwhile
        let (kept, changed) = (general.object_types[0].id.clone(), general.object_types[1].id.clone());
        general.object_types.drain(..2);
        project.object_types[1].size[0] += 0.1;
        assert!(project.sync(&|key| (key == GENERAL).then_some(&general)).is_empty());
        assert!(project.in_sync(&kept) && !project.in_sync(&changed) && project.link_of(&changed).is_some_and(|l| l.broken));
    }

    #[test]
    fn a_restored_system_or_service_brings_the_materials_it_is_made_of() {
        let general = Library::starter();
        let mut project = Library { system_types: vec![general.system_types[0].clone()], service_types: vec![general.service_types[0].clone()], materials: general.materials.clone(), ..Library::default() };
        project.link_all(GENERAL, &general);
        let (system, service) = (general.system_types[0].id.clone(), general.service_types[0].id.clone());
        assert!(project.break_link(&system) && project.break_link(&service));
        // the project has no other material left than concrete
        project.materials.retain(|m| m.key == "concrete");
        for id in [&system, &service] {
            assert!(project.restore_link(id, &|key| (key == GENERAL).then_some(&general)));
        }
        assert!(project.system_types[0].check(&project.materials).is_ok() && project.service_types[0].check(&project.materials).is_ok());
    }

    #[test]
    fn a_project_from_before_the_links_has_none_and_stays_as_it_is() {
        let general = Library::starter();
        let mut project = Library::starter();
        project.object_types[0].size[0] += 1.0;
        assert!(project.links.is_empty() && project.link_of(&project.object_types[0].id.clone()).is_none());
        assert!(project.sync(&|_| Some(&general)).is_empty());
        // a type just as the general library's can be linked to it; one that is not, cannot
        let same = project.object_types[1].id.clone();
        assert_eq!(project.link_to_identical(&same, &[(GENERAL, &general)]).as_deref(), Some(GENERAL));
        assert!(project.in_sync(&same));
        let changed = project.object_types[0].id.clone();
        assert_eq!(project.link_to_identical(&changed, &[(GENERAL, &general)]), None);
    }

    #[test]
    fn links_are_written_with_the_library_and_read_again() {
        let (_, project) = pair();
        let file = crate::ifcx::file(&project, "test", "test", "2026-12-03T00:00:00Z");
        let read = crate::ifcx::read(&file).unwrap();
        assert_eq!(read.links, project.links);
        // so are those of a file from before the shared schema had its name for them
        let text = file.to_string();
        assert!(!text.contains("openaec::links"));
        let old: serde_json::Value = serde_json::from_str(&text.replace("o3v::libraryLinks", "openaec::links")).unwrap();
        assert_eq!(crate::ifcx::read(&old).unwrap().links, project.links);
        // a file without them reads with none
        let bare = crate::ifcx::file(&Library::starter(), "test", "test", "2026-12-03T00:00:00Z");
        assert!(crate::ifcx::read(&bare).unwrap().links.is_empty());
        assert!(!bare.to_string().contains("o3v::libraryLinks"));
    }
}
