//! Design options and variants of a project.
//!
//! A project is its **base** and its **design options**: an option is a set of elements that may be
//! built or not (a dormer, an extension), and it may take away elements of the base (the rear wall
//! where an extension comes). Options of one **group** exclude each other: "extension 1.2 m" and
//! "extension 2.4 m" are never built together. An element belongs to the base or to exactly one
//! option.
//!
//! A **variant** is a named choice of options ("Comfort": the dormer and the 1.2 m extension). One
//! variant is active, or none (the base alone): the model shown holds the base, without what the
//! chosen options take away, and the elements of the chosen options. An option being edited is
//! shown with them, in the place of the others of its group.
//!
//! The elements the choice shown leaves out are kept aside ([`DesignOptions::parked`]), so the
//! project as a whole is always the model plus what is parked; [`DesignOptions::apply`] moves
//! elements between the two when the choice changes. A connection is shown when both elements it
//! joins are.

use crate::element::{Element, ElementId, Shape};
use crate::model::Model;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// A design option: a set of elements that is built or not, and the base elements it takes away.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DesignOption {
    /// Its key: stays when it is renamed, and names its file.
    pub id: String,
    pub name: String,
    /// The group of options it excludes (none: it goes with any other).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// The elements that belong to it.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub elements: BTreeSet<ElementId>,
    /// The elements of the base it takes away.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub removes: BTreeSet<ElementId>,
}

/// A named choice of options.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Variant {
    pub name: String,
    /// The ids of the options it builds, at most one of a group.
    #[serde(default)]
    pub options: Vec<String>,
}

/// The design options and variants of a project, and the elements its choice shown leaves out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DesignOptions {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<DesignOption>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<Variant>,
    /// The name of the variant shown; none: the base alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<String>,
    /// The option new elements go into; none: the base.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editing: Option<String>,
    /// The project is kept in Git: its options and variants are files of their own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub git: bool,
    /// The elements of the project the choice shown leaves out, in id order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parked: Vec<Element>,
}

/// Why a change of the options or variants was refused. Each reason is a fixed English text
/// ([`OptionsRefusal::reason`]), so an interface can translate it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionsRefusal {
    /// A name is empty.
    EmptyName,
    /// Another option or variant has that name (or one that makes the same file name).
    NameTaken,
    /// No option has that id.
    NoOption,
    /// No variant has that name.
    NoVariant,
    /// The project shown is a variant's own file, which is looked at and not changed.
    ViewOnly,
}

impl OptionsRefusal {
    pub fn reason(self) -> &'static str {
        match self {
            OptionsRefusal::EmptyName => "A name is needed.",
            OptionsRefusal::NameTaken => "That name is taken.",
            OptionsRefusal::NoOption => "There is no such design option.",
            OptionsRefusal::NoVariant => "There is no such variant.",
            OptionsRefusal::ViewOnly => "This file is a variant put together from the project's files: it is for viewing only. Edit the project from its base file.",
        }
    }
}

/// A name as a file name: lower case letters and digits, a dash for everything else between them
/// ("Extension 1.2 m" gives `extension-1-2-m`); `option` when nothing is left.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() {
        "option".into()
    } else {
        out
    }
}

impl DesignOptions {
    /// Whether the project has no options and no variants.
    pub fn is_empty(&self) -> bool {
        self.options.is_empty() && self.variants.is_empty()
    }

    pub fn option(&self, id: &str) -> Option<&DesignOption> {
        self.options.iter().find(|o| o.id == id)
    }

    fn option_mut(&mut self, id: &str) -> Result<&mut DesignOption, OptionsRefusal> {
        self.options.iter_mut().find(|o| o.id == id).ok_or(OptionsRefusal::NoOption)
    }

    pub fn variant(&self, name: &str) -> Option<&Variant> {
        self.variants.iter().find(|v| v.name == name)
    }

    /// The option element `id` belongs to; none: the base.
    pub fn option_of(&self, id: ElementId) -> Option<&str> {
        self.options.iter().find(|o| o.elements.contains(&id)).map(|o| o.id.as_str())
    }

    /// The options that take element `id` away.
    pub fn removed_by(&self, id: ElementId) -> Vec<&str> {
        self.options.iter().filter(|o| o.removes.contains(&id)).map(|o| o.id.as_str()).collect()
    }

    /// A name trimmed, refused when empty or when another option has it or its file name.
    fn free_option_name(&self, name: &str, except: Option<&str>) -> Result<String, OptionsRefusal> {
        let name = name.trim();
        if name.is_empty() {
            return Err(OptionsRefusal::EmptyName);
        }
        if self.options.iter().any(|o| Some(o.id.as_str()) != except && o.name.eq_ignore_ascii_case(name)) {
            return Err(OptionsRefusal::NameTaken);
        }
        Ok(name.to_string())
    }

    /// Adds an option named `name` in `group` (none or empty: no group); gives its id.
    pub fn add_option(&mut self, name: &str, group: Option<&str>) -> Result<String, OptionsRefusal> {
        let name = self.free_option_name(name, None)?;
        let stem = slug(&name);
        let mut id = stem.clone();
        let mut n = 1;
        while self.options.iter().any(|o| o.id == id) {
            n += 1;
            id = format!("{stem}-{n}");
        }
        let group = group.map(str::trim).filter(|g| !g.is_empty()).map(str::to_string);
        self.options.push(DesignOption { id: id.clone(), name, group, ..DesignOption::default() });
        Ok(id)
    }

    /// Renames an option; its id (and its file) stay.
    pub fn rename_option(&mut self, id: &str, name: &str) -> Result<(), OptionsRefusal> {
        let name = self.free_option_name(name, Some(id))?;
        self.option_mut(id)?.name = name;
        Ok(())
    }

    /// Puts an option in `group` (none or empty: none). A variant that builds it and another
    /// option of that group keeps this one.
    pub fn set_group(&mut self, id: &str, group: Option<&str>) -> Result<(), OptionsRefusal> {
        let group = group.map(str::trim).filter(|g| !g.is_empty()).map(str::to_string);
        self.option_mut(id)?.group = group;
        let names: Vec<String> = self.variants.iter().filter(|v| v.options.iter().any(|o| o == id)).map(|v| v.name.clone()).collect();
        for name in names {
            self.set_in_variant(&name, id, true)?;
        }
        Ok(())
    }

    /// Removes an option with its elements (from `model` and from what is parked, and the
    /// connections that join them); the variants no longer build it. Gives what was removed.
    pub fn delete_option(&mut self, id: &str, model: &mut Model) -> Result<Vec<Element>, OptionsRefusal> {
        let at = self.options.iter().position(|o| o.id == id).ok_or(OptionsRefusal::NoOption)?;
        let option = self.options.remove(at);
        let mut removed = Vec::new();
        for element in &option.elements {
            removed.extend(model.remove(*element));
        }
        let joins = |e: &Element| matches!(&e.shape, Shape::Connection(c) if option.elements.contains(&c.primary) || option.elements.contains(&c.secondary));
        let (gone, kept): (Vec<Element>, Vec<Element>) = std::mem::take(&mut self.parked).into_iter().partition(|e| option.elements.contains(&e.id) || joins(e));
        self.parked = kept;
        removed.extend(gone);
        for v in &mut self.variants {
            v.options.retain(|o| o != id);
        }
        if self.editing.as_deref() == Some(id) {
            self.editing = None;
        }
        Ok(removed)
    }

    /// Removes an option and keeps its elements: they go into the base, with the joins that join
    /// them. What the option took away comes back to the base as well (the base is as it was before
    /// the option). Gives the elements moved into the base, in id order.
    pub fn dissolve_option(&mut self, id: &str) -> Result<Vec<ElementId>, OptionsRefusal> {
        let at = self.options.iter().position(|o| o.id == id).ok_or(OptionsRefusal::NoOption)?;
        let option = self.options.remove(at);
        for v in &mut self.variants {
            v.options.retain(|o| o != id);
        }
        if self.editing.as_deref() == Some(id) {
            self.editing = None;
        }
        Ok(option.elements.into_iter().collect())
    }

    /// Puts elements `ids` in option `to`, or back in the base (none). An element of an option is
    /// taken away by none.
    pub fn assign(&mut self, ids: &[ElementId], to: Option<&str>) -> Result<(), OptionsRefusal> {
        if let Some(to) = to {
            self.option_mut(to)?;
        }
        for o in &mut self.options {
            for id in ids {
                o.elements.remove(id);
                if to.is_some() {
                    o.removes.remove(id);
                }
            }
        }
        if let Some(to) = to {
            self.option_mut(to)?.elements.extend(ids.iter().copied());
        }
        Ok(())
    }

    /// Marks base elements `ids` as taken away by option `option` (or no longer, `removed`
    /// false). An element of an option is passed over. Gives how many changed.
    pub fn set_removed(&mut self, option: &str, ids: &[ElementId], removed: bool) -> Result<usize, OptionsRefusal> {
        self.option_mut(option)?;
        let base: Vec<ElementId> = ids.iter().copied().filter(|id| self.option_of(*id).is_none()).collect();
        let o = self.option_mut(option)?;
        Ok(base.into_iter().filter(|id| if removed { o.removes.insert(*id) } else { o.removes.remove(id) }).count())
    }

    /// A variant's name trimmed, refused when empty or when another variant has it or its file
    /// name.
    fn free_variant_name(&self, name: &str, except: Option<&str>) -> Result<String, OptionsRefusal> {
        let name = name.trim();
        if name.is_empty() {
            return Err(OptionsRefusal::EmptyName);
        }
        if self.variants.iter().any(|v| Some(v.name.as_str()) != except && slug(&v.name) == slug(name)) {
            return Err(OptionsRefusal::NameTaken);
        }
        Ok(name.to_string())
    }

    /// Adds a variant named `name` that builds `options` (of a group, the last one given).
    pub fn add_variant(&mut self, name: &str, options: &[&str]) -> Result<(), OptionsRefusal> {
        let name = self.free_variant_name(name, None)?;
        if options.iter().any(|o| self.option(o).is_none()) {
            return Err(OptionsRefusal::NoOption);
        }
        self.variants.push(Variant { name: name.clone(), options: Vec::new() });
        for o in options {
            self.set_in_variant(&name, o, true)?;
        }
        Ok(())
    }

    /// Renames a variant.
    pub fn rename_variant(&mut self, name: &str, to: &str) -> Result<(), OptionsRefusal> {
        let to = self.free_variant_name(to, Some(name))?;
        let v = self.variants.iter_mut().find(|v| v.name == name).ok_or(OptionsRefusal::NoVariant)?;
        v.name = to.clone();
        if self.active.as_deref() == Some(name) {
            self.active = Some(to);
        }
        Ok(())
    }

    /// Removes a variant; when it was shown, the base is.
    pub fn delete_variant(&mut self, name: &str) -> Result<(), OptionsRefusal> {
        let at = self.variants.iter().position(|v| v.name == name).ok_or(OptionsRefusal::NoVariant)?;
        self.variants.remove(at);
        if self.active.as_deref() == Some(name) {
            self.active = None;
        }
        Ok(())
    }

    /// Builds option `option` in variant `variant`, or no longer (`on` false). Building it leaves
    /// out the other options of its group: they exclude each other.
    pub fn set_in_variant(&mut self, variant: &str, option: &str, on: bool) -> Result<(), OptionsRefusal> {
        let group = self.option(option).ok_or(OptionsRefusal::NoOption)?.group.clone();
        let mates: Vec<String> = match &group {
            Some(g) => self.options.iter().filter(|o| o.id != option && o.group.as_ref() == Some(g)).map(|o| o.id.clone()).collect(),
            None => Vec::new(),
        };
        let v = self.variants.iter_mut().find(|v| v.name == variant).ok_or(OptionsRefusal::NoVariant)?;
        v.options.retain(|o| o != option && !(on && mates.contains(o)));
        if on {
            v.options.push(option.to_string());
        }
        Ok(())
    }

    /// Shows variant `name`, or the base alone (none).
    pub fn activate(&mut self, name: Option<&str>) -> Result<(), OptionsRefusal> {
        if let Some(name) = name {
            self.variant(name).ok_or(OptionsRefusal::NoVariant)?;
        }
        self.active = name.map(str::to_string);
        Ok(())
    }

    /// New elements go into option `id` from now on, or into the base (none).
    pub fn edit(&mut self, id: Option<&str>) -> Result<(), OptionsRefusal> {
        if let Some(id) = id {
            self.option(id).ok_or(OptionsRefusal::NoOption)?;
        }
        self.editing = id.map(str::to_string);
        Ok(())
    }

    /// The options of variant `name` (none: the base alone), those that exist.
    pub fn choice_of(&self, name: Option<&str>) -> Vec<String> {
        let Some(v) = name.and_then(|n| self.variant(n)) else { return Vec::new() };
        v.options.iter().filter(|o| self.option(o).is_some()).cloned().collect()
    }

    /// The options shown: the active variant's, with the option being edited in the place of the
    /// others of its group.
    pub fn choice(&self) -> Vec<String> {
        let mut choice = self.choice_of(self.active.as_deref());
        if let Some(editing) = self.editing.as_deref().and_then(|id| self.option(id)) {
            if !choice.contains(&editing.id) {
                if let Some(g) = &editing.group {
                    choice.retain(|o| self.option(o).and_then(|o| o.group.as_ref()) != Some(g));
                }
                choice.push(editing.id.clone());
            }
        }
        choice
    }

    /// The elements of `all` (the project as a whole) that `choice` shows: those of the base and of
    /// the options chosen, without what those take away; a connection when both its elements are.
    pub fn visible<'a>(&self, choice: &[String], all: impl IntoIterator<Item = &'a Element>) -> BTreeSet<ElementId> {
        let all: Vec<&Element> = all.into_iter().collect();
        let taken: BTreeSet<ElementId> = self.options.iter().filter(|o| choice.contains(&o.id)).flat_map(|o| o.removes.iter().copied()).collect();
        let own = |id: ElementId| match self.option_of(id) {
            Some(o) => choice.iter().any(|c| c == o),
            None => !taken.contains(&id),
        };
        let bodies: BTreeSet<ElementId> = all.iter().filter(|e| !matches!(e.shape, Shape::Connection(_)) && own(e.id)).map(|e| e.id).collect();
        let joins = all.iter().filter_map(|e| match &e.shape {
            Shape::Connection(c) if own(e.id) && bodies.contains(&c.primary) && bodies.contains(&c.secondary) => Some(e.id),
            _ => None,
        });
        bodies.iter().copied().chain(joins).collect()
    }

    /// The project as a whole: the elements of `model` and those parked.
    pub fn all<'a>(&'a self, model: &'a Model) -> impl Iterator<Item = &'a Element> {
        model.iter().chain(self.parked.iter().filter(|e| model.get(e.id).is_none()))
    }

    /// `model` (the elements shown now) with the elements `choice` shows instead.
    pub fn model_of(&self, model: &Model, choice: &[String]) -> Model {
        let visible = self.visible(choice, self.all(model));
        let mut out = model.clone();
        let ids: Vec<ElementId> = out.iter().map(|e| e.id).collect();
        for id in ids.into_iter().filter(|id| !visible.contains(id)) {
            out.remove(id);
        }
        for e in self.parked.iter().filter(|e| visible.contains(&e.id)) {
            if out.get(e.id).is_none() {
                out.insert(e.clone());
            }
        }
        out
    }

    /// Shows the choice of now in `model`: what it leaves out is parked, what it shows comes back.
    /// Whether anything moved.
    pub fn apply(&mut self, model: &mut Model) -> bool {
        let visible = self.visible(&self.choice(), self.all(model));
        let mut moved = false;
        let leave: Vec<ElementId> = model.iter().map(|e| e.id).filter(|id| !visible.contains(id)).collect();
        for id in leave {
            for gone in model.remove(id) {
                moved = true;
                if !self.parked.iter().any(|p| p.id == gone.id) {
                    self.parked.push(gone);
                }
            }
        }
        let (back, kept): (Vec<Element>, Vec<Element>) = std::mem::take(&mut self.parked).into_iter().partition(|e| visible.contains(&e.id));
        self.parked = kept;
        for e in back {
            if model.get(e.id).is_none() {
                model.insert(e);
                moved = true;
            }
        }
        self.parked.sort_by_key(|e| e.id);
        moved
    }

    /// Forgets the elements that are no longer in the project (removed from it): no option holds
    /// or takes them away.
    pub fn forget_missing(&mut self, model: &Model) {
        let present: BTreeSet<ElementId> = self.all(model).map(|e| e.id).collect();
        for o in &mut self.options {
            o.elements.retain(|id| present.contains(id));
            o.removes.retain(|id| present.contains(id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::{PlanarDef, PlanarForm};
    use crate::tile::TileGrid;
    use glam::DVec2;

    const T: f64 = 0.2;
    const H: f64 = 3.0;

    fn wall(model: &mut Model, a: (f64, f64), b: (f64, f64)) -> ElementId {
        let shape = Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(a.0, a.1), end: DVec2::new(b.0, b.1), base: 0.0, height: H }, thickness: T, openings: Vec::new(), build_up: None });
        model.add(Element::in_project(&model.grid, "Wall", None, shape)).unwrap()
    }

    fn volume(model: &Model) -> f64 {
        model.iter().map(|e| model.evaluate(e.id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>()).sum()
    }

    /// A box of four walls on a 5 x 4 m centre line rectangle, the rear one (y = 4) the last.
    fn house() -> (Model, [ElementId; 4]) {
        let mut m = Model::new(TileGrid::default());
        let walls = [wall(&mut m, (0.0, 0.0), (5.0, 0.0)), wall(&mut m, (5.0, 0.0), (5.0, 4.0)), wall(&mut m, (0.0, 4.0), (0.0, 0.0)), wall(&mut m, (5.0, 4.0), (0.0, 4.0))];
        (m, walls)
    }

    #[test]
    fn names_become_file_names() {
        assert_eq!(slug("Extension 1.2 m"), "extension-1-2-m");
        assert_eq!(slug("  Uitbouw (2,4 m)  "), "uitbouw-2-4-m");
        assert_eq!(slug("Dakkapel"), "dakkapel");
        assert_eq!(slug("---"), "option");
    }

    #[test]
    fn options_of_a_group_exclude_each_other_in_a_variant() {
        let mut o = DesignOptions::default();
        let dormer = o.add_option("Dormer", None).unwrap();
        let short = o.add_option("Extension 1.2 m", Some("extension")).unwrap();
        let long = o.add_option("Extension 2.4 m", Some("extension")).unwrap();
        assert_eq!((dormer.as_str(), short.as_str(), long.as_str()), ("dormer", "extension-1-2-m", "extension-2-4-m"));
        assert_eq!(o.add_option("dormer", None), Err(OptionsRefusal::NameTaken));
        o.add_variant("Comfort", &[&dormer, &short]).unwrap();
        assert_eq!(o.variant("Comfort").unwrap().options, [dormer.clone(), short.clone()]);
        // the long extension in its place: the short one goes
        o.set_in_variant("Comfort", &long, true).unwrap();
        assert_eq!(o.variant("Comfort").unwrap().options, [dormer.clone(), long.clone()]);
        // given both, the last given is built
        o.add_variant("Both", &[&short, &long]).unwrap();
        assert_eq!(o.variant("Both").unwrap().options, [long.clone()]);
        assert_eq!(o.add_variant("comfort", &[]), Err(OptionsRefusal::NameTaken));
        // the option being edited is shown in the place of its group's
        o.activate(Some("Comfort")).unwrap();
        o.edit(Some(&short)).unwrap();
        assert_eq!(o.choice(), [dormer, short]);
    }

    #[test]
    fn a_variant_shows_the_base_without_what_its_options_take_away_and_with_their_elements() {
        let (mut m, [front, right, left, rear]) = house();
        // the base: four walls of 2 x (5 + 4) m centre line, 0.2 thick and 3 high, mitred
        assert!((volume(&m) - 2.0 * (5.0 + 4.0) * T * H).abs() < 1e-9, "{}", volume(&m));
        let mut o = DesignOptions::default();
        let ext = o.add_option("Extension", Some("rear")).unwrap();
        // the extension: 1.5 m deeper, its three walls in the place of the rear one
        let added = [wall(&mut m, (5.0, 4.0), (5.0, 5.5)), wall(&mut m, (5.0, 5.5), (0.0, 5.5)), wall(&mut m, (0.0, 5.5), (0.0, 4.0))];
        o.assign(&added, Some(&ext)).unwrap();
        assert_eq!(o.set_removed(&ext, &[rear, added[0]], true).unwrap(), 1, "an element of an option is no base element to take away");
        o.add_variant("Extended", &[&ext]).unwrap();

        // the base alone: the extension parked
        assert!(o.apply(&mut m));
        assert_eq!(m.len(), 4);
        assert_eq!(o.parked.iter().map(|e| e.id).collect::<Vec<_>>(), added);
        assert!((volume(&m) - 10.8).abs() < 1e-9);
        // the variant: 2 x (5 + 5.5) m of walls, the rear wall parked
        o.activate(Some("Extended")).unwrap();
        assert!(o.apply(&mut m));
        let mut shown: Vec<ElementId> = m.iter().map(|e| e.id).collect();
        shown.sort();
        assert_eq!(shown, [front, right, left, added[0], added[1], added[2]]);
        assert_eq!(o.parked.iter().map(|e| e.id).collect::<Vec<_>>(), [rear]);
        assert!((volume(&m) - 2.0 * (5.0 + 5.5) * T * H).abs() < 1e-9, "{}", volume(&m));
        // nothing to move a second time
        assert!(!o.apply(&mut m));
        // the base as a model of its own, whatever is shown
        let base = o.model_of(&m, &[]);
        assert_eq!(base.len(), 4);
        assert!((volume(&base) - 10.8).abs() < 1e-9);
        // a new element keeps a new id: none of a parked one
        let next = wall(&mut m, (10.0, 0.0), (12.0, 0.0));
        assert!(next.0 > rear.0.max(added[2].0));
        // back to the base: everything where it was
        o.activate(None).unwrap();
        o.apply(&mut m);
        assert_eq!(m.len(), 5);
        assert!(m.get(rear).is_some() && m.get(added[0]).is_none());
    }

    #[test]
    fn a_connection_is_shown_when_both_its_elements_are_and_an_option_goes_with_its_elements() {
        use crate::element::{ConnectionDef, ConnectionKind};
        let (mut m, [front, right, _, rear]) = house();
        let mut o = DesignOptions::default();
        let ext = o.add_option("Extension", None).unwrap();
        let side = wall(&mut m, (5.0, 4.0), (5.0, 6.0));
        o.assign(&[side], Some(&ext)).unwrap();
        o.set_removed(&ext, &[rear], true).unwrap();
        // joins as a file gives them back (only which elements they join counts here)
        let mut join = |id: u64, primary: ElementId, secondary: ElementId| {
            let mut e = Element::in_project(&m.grid, "Join", None, Shape::Connection(ConnectionDef { kind: ConnectionKind::Apart, primary, secondary }));
            e.id = ElementId(id);
            m.insert(e);
            ElementId(id)
        };
        let butt = join(100, right, side);
        let apart = join(101, front, rear);
        o.apply(&mut m);
        assert!(m.get(butt).is_none() && m.get(apart).is_some(), "the base: the join to the extension parked");
        o.add_variant("Ext", &[&ext]).unwrap();
        o.activate(Some("Ext")).unwrap();
        o.apply(&mut m);
        assert!(m.get(butt).is_some() && m.get(apart).is_none(), "the extension: the rear wall's join parked");
        // removed, the option takes its elements and their joins along
        let gone = o.delete_option(&ext, &mut m).unwrap();
        let mut gone: Vec<ElementId> = gone.iter().map(|e| e.id).collect();
        gone.sort();
        assert_eq!(gone, [side, butt]);
        assert!(o.variant("Ext").unwrap().options.is_empty());
        o.apply(&mut m);
        assert!(m.get(rear).is_some() && m.get(apart).is_some() && o.parked.is_empty());
    }

    #[test]
    fn an_option_dissolved_gives_its_elements_to_the_base_and_gives_back_what_it_took_away() {
        let (mut m, [front, right, _, rear]) = house();
        let mut o = DesignOptions::default();
        let ext = o.add_option("Extension", Some("rear")).unwrap();
        let other = o.add_option("Garage", None).unwrap();
        let (side, back) = (wall(&mut m, (5.0, 4.0), (5.0, 6.0)), wall(&mut m, (5.0, 6.0), (0.0, 6.0)));
        o.assign(&[side, back], Some(&ext)).unwrap();
        o.set_removed(&ext, &[rear], true).unwrap();
        o.add_variant("Ext", &[&ext, &other]).unwrap();
        o.edit(Some(&ext)).unwrap();
        // the extension is shown: the rear wall is parked, the 4 + 2 walls are built
        o.activate(Some("Ext")).unwrap();
        o.apply(&mut m);
        assert_eq!((m.len(), o.parked.len()), (5, 1));
        // the base alone shows neither; the option's walls are parked while it is dissolved
        o.activate(None).unwrap();
        o.edit(None).unwrap();
        o.apply(&mut m);
        assert_eq!((m.len(), o.parked.len()), (4, 2));
        let moved = o.dissolve_option(&ext).unwrap();
        assert_eq!(moved, [side, back], "the walls of the option, in id order");
        assert!(o.option(&ext).is_none() && o.option_of(side).is_none() && o.removed_by(rear).is_empty());
        assert_eq!(o.variant("Ext").unwrap().options, [other.clone()], "the variants no longer build it");
        assert_eq!(o.dissolve_option(&ext), Err(OptionsRefusal::NoOption));
        // the elements are base elements now: shown with the rest, 4 + 2 walls
        o.apply(&mut m);
        let mut shown: Vec<ElementId> = m.iter().map(|e| e.id).collect();
        shown.sort();
        assert_eq!(shown.len(), 6);
        assert!(shown.contains(&front) && shown.contains(&right) && shown.contains(&rear) && shown.contains(&side) && shown.contains(&back));
        assert!(o.parked.is_empty());
    }

    #[test]
    fn the_definitions_keep_through_json() {
        let (mut m, [_, _, _, rear]) = house();
        let mut o = DesignOptions::default();
        let ext = o.add_option("Extension", Some("rear")).unwrap();
        let side = wall(&mut m, (5.0, 4.0), (5.0, 6.0));
        o.assign(&[side], Some(&ext)).unwrap();
        o.set_removed(&ext, &[rear], true).unwrap();
        o.add_variant("Ext", &[&ext]).unwrap();
        o.git = true;
        o.apply(&mut m);
        let json = serde_json::to_value(&o).unwrap();
        assert_eq!(json["options"][0]["elements"], serde_json::json!([side.0]));
        assert_eq!(json["options"][0]["removes"], serde_json::json!([rear.0]));
        let back: DesignOptions = serde_json::from_value(json).unwrap();
        assert_eq!(back, o);
    }
}
