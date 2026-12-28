//! Phasing (Revit): every element is made in a phase and maybe demolished in a later one; a view
//! stands in a phase and has a phase filter, which says for each status an element can have in
//! that phase (existing, demolished, new, temporary) whether it is left out, drawn as it is, or
//! drawn with the project's override for that status (existing work in halftone). Headless.

use std::collections::HashMap;

/// What an element is in the phase of a view. The numbers are those of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Demolished in an earlier phase.
    Past = 1,
    Existing = 2,
    Demolished = 3,
    New = 4,
    /// Made and demolished in the view's phase.
    Temporary = 5,
    /// Made in a later phase.
    Future = 6,
}

/// How a view draws an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Hidden,
    Normal,
    Halftone,
}

/// A filter draws a status not at all, as it is, or with the project's override.
const NOT_DRAWN: u8 = 0;
const OVERRIDDEN: u8 = 2;

/// The phase of a view (its place in the project's order of phases) and its filter: per status
/// (by its number) how it is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ViewPhase {
    pub phase: u16,
    pub show: [u8; 7],
}

/// The phasing of a project.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Phasing {
    /// Per element: the phase it is made in and the one it is demolished in, as places in the
    /// project's order of phases.
    pub elements: HashMap<u64, (u16, Option<u16>)>,
    /// Per status (by its number): whether the project's override for it is halftone.
    pub halftone: [bool; 7],
    /// Per view (its path in the document): its phase and filter.
    pub views: HashMap<String, ViewPhase>,
}

impl Phasing {
    /// What an element made in `created` and demolished in `demolished` is in phase `phase`.
    pub fn status(phase: u16, created: u16, demolished: Option<u16>) -> Status {
        match demolished {
            _ if created > phase => Status::Future,
            Some(d) if d < phase => Status::Past,
            Some(d) if d == phase && created == phase => Status::Temporary,
            Some(d) if d == phase => Status::Demolished,
            _ if created == phase => Status::New,
            _ => Status::Existing,
        }
    }

    /// How the view at `path` draws `element`; as it is where the view or the element has no
    /// phase.
    pub fn look(&self, path: &str, element: u64) -> Look {
        let (Some(view), Some(&(created, demolished))) = (self.views.get(path), self.elements.get(&element)) else { return Look::Normal };
        let status = Self::status(view.phase, created, demolished);
        match status {
            // never drawn, whatever the filter
            Status::Past | Status::Future => Look::Hidden,
            _ => match view.show[status as usize] {
                NOT_DRAWN => Look::Hidden,
                OVERRIDDEN if self.halftone[status as usize] => Look::Halftone,
                _ => Look::Normal,
            },
        }
    }

    /// Whether the view at `path` draws anything otherwise than as it is.
    pub fn applies(&self, path: &str) -> bool {
        self.views.contains_key(path) && !self.elements.is_empty()
    }

    /// Adds the phasing of another model, of which `places` says where each of its phases is among
    /// all of them ([`merged`]) and `ids` the numbers its elements have here.
    pub fn join(&mut self, other: &Phasing, places: &[u16], ids: impl Fn(u64) -> Option<u64>) {
        let at = |phase: u16| places.get(usize::from(phase)).copied();
        if self.views.is_empty() {
            self.halftone = other.halftone;
        }
        self.elements.extend(other.elements.iter().filter_map(|(id, (made, gone))| {
            let gone = match gone {
                Some(gone) => Some(at(*gone)?),
                None => None,
            };
            Some((ids(*id)?, (at(*made)?, gone)))
        }));
        self.views.extend(other.views.iter().filter_map(|(path, view)| Some((path.clone(), ViewPhase { phase: at(view.phase)?, show: view.show }))));
    }
}

/// The phases of models shown together, each given by its name, its phases and whether its views
/// stand in them; and per model where its own are among them. Phases with one name are one
/// phase, and every model keeps its order: a name that comes earlier in the others than its order
/// allows is a phase of its own, under the name of its model. One whose views have no phase, or
/// that has no phase in common with those before it, has its phases after the others and no
/// place: its elements are drawn as they are in every view, rather than left out of the views of
/// the others.
pub fn merged(models: &[(String, &[String], bool)]) -> (Vec<String>, Vec<Option<Vec<u16>>>) {
    // each phase with where it stands in each model
    let mut all: Vec<(String, Vec<(usize, usize)>)> = Vec::new();
    let mut alone: Vec<usize> = Vec::new();
    for (m, (source, own, stand)) in models.iter().enumerate() {
        if !stand || own.is_empty() || !(all.is_empty() || own.iter().any(|name| all.iter().any(|(known, _)| known == name))) {
            alone.push(m);
            continue;
        }
        let mut from = 0;
        for (k, name) in own.iter().enumerate() {
            match all[from..].iter().position(|(known, _)| known == name) {
                Some(at) => {
                    all[from + at].1.push((m, k));
                    from += at + 1;
                }
                None => {
                    let name = if all.iter().any(|(known, _)| known == name) { format!("{source} / {name}") } else { name.clone() };
                    all.insert(from, (name, vec![(m, k)]));
                    from += 1;
                }
            }
        }
    }
    let mut places: Vec<Option<Vec<u16>>> = models.iter().map(|(_, own, _)| Some(vec![0; own.len()])).collect();
    for (at, (_, of)) in all.iter().enumerate() {
        for &(m, k) in of {
            if let Some(places) = &mut places[m] {
                places[k] = at as u16;
            }
        }
    }
    let mut names: Vec<String> = all.into_iter().map(|(name, _)| name).collect();
    // those whose views have none last: the phases of the project itself, as its document has them
    alone.sort_by_key(|&m| !models[m].2);
    for m in alone {
        places[m] = None;
        names.extend(models[m].1.iter().cloned());
    }
    (names, places)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_element_has_its_status_in_a_phase() {
        assert_eq!(Phasing::status(3, 3, None), Status::New);
        assert_eq!(Phasing::status(3, 2, None), Status::Existing);
        assert_eq!(Phasing::status(3, 2, Some(3)), Status::Demolished);
        assert_eq!(Phasing::status(3, 3, Some(3)), Status::Temporary);
        assert_eq!(Phasing::status(3, 4, None), Status::Future);
        assert_eq!(Phasing::status(3, 1, Some(2)), Status::Past);
        assert_eq!(Phasing::status(3, 2, Some(4)), Status::Existing, "demolished later: still there");
    }

    #[test]
    fn the_phases_of_models_shown_together_are_one_order() {
        let names = |all: &[&str]| all.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let (one, two, turned, other, document) = (names(&["Existing", "New"]), names(&["Existing", "Demolition", "New", "Later"]), names(&["New", "Existing"]), names(&["Phase A"]), names(&["Existing", "Finish"]));
        let of = |name: &str, own| (name.to_string(), own, true);
        let (all, places) = merged(&[of("a", &one[..]), of("b", &two)]);
        assert_eq!(all, ["Existing", "Demolition", "New", "Later"]);
        assert_eq!(places, [Some(vec![0, 2]), Some(vec![0, 1, 2, 3])]);
        // one that has them the other way round keeps its own order
        let (all, places) = merged(&[of("a", &one[..]), of("c", &turned)]);
        assert_eq!((all, places[1].clone()), (names(&["Existing", "New", "c / Existing"]), Some(vec![1, 2])));
        // nothing in common: not left out of the other's views
        let (all, places) = merged(&[of("a", &one[..]), ("doc".into(), &document, false), of("d", &other)]);
        assert_eq!((all, places), (names(&["Existing", "New", "Phase A", "Existing", "Finish"]), vec![Some(vec![0, 1]), None, None]));
        assert_eq!(merged(&[]), (Vec::new(), Vec::new()));
    }

    #[test]
    fn the_phasing_of_a_second_model_goes_by_the_shared_phases() {
        let mut one = Phasing::default();
        one.elements.insert(1, (1, None));
        one.views.insert("one".into(), ViewPhase { phase: 1, show: [0, 0, 1, 1, 1, 1, 0] });
        let mut two = Phasing::default();
        two.elements.extend([(1, (0, Some(1))), (2, (3, None)), (9, (0, None)), (3, (7, None))]);
        two.views.insert("two".into(), ViewPhase { phase: 1, show: [0, 0, 1, 1, 1, 1, 0] });
        let mut both = Phasing::default();
        both.join(&one, &[0, 2], Some);
        both.join(&two, &[0, 1, 2, 3], |id| (id != 9).then_some(id + 100));
        assert_eq!(both.elements, [(1, (2, None)), (101, (0, Some(1))), (102, (3, None))].into());
        // new in the first model's view; not there yet in the second's
        assert_eq!((both.look("one", 1), both.look("two", 1)), (Look::Normal, Look::Hidden));
        assert_eq!((both.look("one", 101), both.look("two", 101)), (Look::Hidden, Look::Normal));
    }

    #[test]
    fn a_view_draws_by_its_filter() {
        let mut p = Phasing { halftone: [false, false, true, false, false, false, false], ..Phasing::default() };
        p.elements.extend([(1, (2, None)), (2, (3, None)), (3, (2, Some(3))), (4, (4, None))]);
        // new as it is, existing overridden, demolished left out
        p.views.insert("new".into(), ViewPhase { phase: 3, show: [0, 0, 2, 0, 1, 2, 0] });
        // the phase before, showing all
        p.views.insert("before".into(), ViewPhase { phase: 2, show: [0, 0, 2, 2, 1, 2, 0] });
        assert_eq!([1, 2, 3, 4].map(|e| p.look("new", e)), [Look::Halftone, Look::Normal, Look::Hidden, Look::Hidden]);
        assert_eq!([1, 2, 3, 4].map(|e| p.look("before", e)), [Look::Normal, Look::Hidden, Look::Normal, Look::Hidden]);
        assert_eq!(p.look("new", 99), Look::Normal, "an element without a phase");
        assert_eq!(p.look("other", 1), Look::Normal, "a view without a phase");
        assert!(p.applies("new") && !p.applies("other"));
    }
}
