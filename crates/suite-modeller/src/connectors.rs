//! The connectors of the catalogue (`bim_library::joint`) in the Modeller: a list with pictures in
//! the right pane to pick one from, and the sizes of the one selected.
//!
//! **Picking**: the Connector button opens the list. It shows the connectors for as many members as are
//! selected, of steel where one of them is a steel profile; the numbers and the materials above it
//! and the words typed show others. A click makes the connector of the members selected, whichever
//! was selected first (the kernel finds which runs through), in sizes that fit them. With too
//! few or too many selected it is kept, and made with a button once the members are. A connector
//! that is not for the elements selected (a beam on a column, with two beams selected) is left out
//! of the list, which says how many those are; shown, each says what it asks for.
//!
//! **Types**: a connector is made as a connection type of the project's library, which takes it from
//! the catalogue the first time. While it has the sizes of its type it follows a change of it; one made
//! smaller to fit, or given sizes of its own, has none. The project's own types, copied or changed in
//! the Library, stand first in the list.
//!
//! **Changing**: a connector selected shows its sizes in millimetres; each is a parameter of the
//! connection, and so is another connector picked from the list in its place.

use crate::app::kinds::modeller::connectors::ConnectorMessage;
use crate::app::kinds::modeller::element_props::ElementField;
use crate::app::kinds::library::explorer_tab::lang;
use crate::app::{joined, prop_row, type_picture, App, Message};
use crate::ext::modeller::*;
use crate::theme::Palette;
use bim_core::{BaseKind, ConnectionDef, ConnectionKind, ElementId, ProfileDef, Shape};
use bim_library::joint::fit::{Misfit, Picked};
use bim_library::connection::{connectors as types, ConnectionType, Recipe};
use bim_library::joint::{self, Entry, Joint, Material, Param, Unit};
use iced::widget::text::Wrapping;
use iced::widget::{checkbox, column, container, row, text, text_input, Column};
use iced::{Center, Element as Widget, Length};
use openaec_ui::design::a11y::action::button;
use openaec_ui::design::a11y::menu::pick_list;
use openaec_ui::design::a11y::{self, Role};
use openaec_ui::design::widgets as w;
use openaec_ui::Language;

/// A connector's picture on a light ground, `side` wide.
fn picture<'a>(t: &ConnectionType, side: f32) -> Widget<'a, Message> {
    let ground = |_: &iced::Theme| container::Style { background: Some(iced::Color::from_rgb8(0xf4, 0xf5, 0xf7).into()), border: iced::Border { radius: 4.0.into(), ..Default::default() }, ..Default::default() };
    match type_picture::picture(t) {
        Some(handle) => container(iced::widget::image(handle).width(side).height(side)).style(ground).into(),
        None => iced::widget::Space::new().width(side).height(side).into(),
    }
}

/// A material of members, as the list names it.
fn material(m: Material, l: Language) -> &'static str {
    let (nl, en) = m.names();
    l.text(nl, en)
}

/// Whether `count` elements selected can take connector `j`: as many as it joins, or any number for one
/// that stands on a single element (a base plate, the recesses of a floor): each gets its own;
/// for one of precast slabs and walls, which is made wherever those selected meet, for one of
/// two members in a line, which is made at every joint of a row of them, and for one of beams on a
/// column head, which is made on every column that carries as many.
fn joins(j: &Joint, count: usize) -> bool {
    let members = usize::from(j.members);
    count == members || count > members && bim_core::Model::connects_many(j)
}

/// The connector a type is, where it is one.
fn joint_of(t: &ConnectionType) -> Option<Joint> {
    match t.recipe {
        Recipe::Joint(j) => Some(j),
        _ => None,
    }
}

/// A value to pick for a size, as it is typed, and what it is called.
#[derive(Debug, Clone, PartialEq)]
struct Choice(String, String);

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

/// What there is to pick from for a size (see [`Joint::choices`]), each as it is typed and named.
fn choices(j: &Joint, p: Param, l: Language) -> Vec<Choice> {
    j.choices(p).into_iter().map(|(value, nl, en)| Choice(value.to_string(), l.text2(&nl, &en).to_string())).collect()
}

#[easy_ext::ext(ConnectorsExt)]
pub impl App {
    /// The connector selected: its connection and what it is.
    fn selected_connector(&self) -> Option<(&ConnectionDef, Joint)> {
        match &self.defined()?.shape {
            Shape::Connection(c) => match c.kind {
                ConnectionKind::Joint(j) => Some((c, j)),
                _ => None,
            },
            _ => None,
        }
    }

    /// The connectors selected, where nothing but two or more of one form are: their sizes are
    /// changed together.
    fn selected_connectors(&self) -> Vec<(ElementId, Joint)> {
        let ids = self.selected_modelled();
        let found: Vec<(ElementId, Joint)> = ids
            .iter()
            .filter_map(|id| match &self.modeller.model.get(*id)?.shape {
                Shape::Connection(ConnectionDef { kind: ConnectionKind::Joint(j), .. }) => Some((*id, *j)),
                _ => None,
            })
            .collect();
        let same = found.windows(2).all(|w| (w[0].1.form, w[0].1.members, w[0].1.of) == (w[1].1.form, w[1].1.members, w[1].1.of));
        if found.len() > 1 && found.len() == ids.len() && same { found } else { Vec::new() }
    }

    /// Gives every connector selected the size typed for `param`, as one step; refused where one
    /// of them cannot be made with it, and then none changes.
    fn type_on_connectors(&mut self, param: Param, typed: String) {
        let chosen = self.selected_connectors();
        let Some((first, _)) = chosen.first().copied() else { return };
        self.modeller.refusal = None;
        let changed: Vec<bim_core::Element> = crate::element_props::number(&typed)
            .map(|v| {
                chosen
                    .iter()
                    .filter_map(|(id, j)| {
                        let j = j.typed(param, v).filter(|new| new != j)?;
                        let mut e = self.modeller.model.get(*id)?.clone();
                        let Shape::Connection(c) = &mut e.shape else { return None };
                        let before = c.clone();
                        c.kind = ConnectionKind::Joint(j);
                        joined::let_go(&self.library, &self.modeller.model, &before, c);
                        Some(e)
                    })
                    .collect()
            })
            .unwrap_or_default();
        if !changed.is_empty() {
            match self.modeller.model.edit_connected(changed, &[]) {
                Ok(_) => {
                    self.show_modelled();
                    self.select_modelled_all(&chosen.iter().map(|(id, _)| *id).collect::<Vec<_>>());
                }
                Err(why) => self.modeller.refusal = Some(why),
            }
        }
        self.modeller.typing = Some((first, ElementField::Joint(param), typed));
    }

    /// The sizes of the connectors selected together: one they do not share stays open.
    fn connectors_together(&self, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        if !self.annotates {
            return None;
        }
        let chosen = self.selected_connectors();
        let (first, j) = *chosen.first()?;
        let form = j.form.names();
        let count = l.text("{n} verbindingen", "{n} connectors").replace("{n}", &chosen.len().to_string());
        let mut rows = Column::new().spacing(5).push(prop_row(p, l.text("Soort", "Kind").to_string(), l.text(form.0, form.1).to_string())).push(prop_row(p, l.text("Samen", "Together").to_string(), count));
        rows = self.size_rows(p, l, rows, &j, |param| {
            if let Some((id, ElementField::Joint(q), typed)) = &self.modeller.typing {
                if *id == first && *q == param {
                    return typed.clone();
                }
            }
            if chosen.iter().all(|(_, o)| (o.shown(param) - j.shown(param)).abs() < 1e-6) { shown(&j, param) } else { String::new() }
        });
        Some(rows.into())
    }

    /// What a connector picked now joins: the members of the connection selected, else the
    /// members selected, with the walls, the slabs and the floor systems among them.
    fn connector_members(&self) -> Vec<ElementId> {
        let model = &self.modeller.model;
        let picked = self.selected_modelled();
        if let [only] = picked[..] {
            if let Some(Shape::Connection(c)) = model.get(only).map(|e| &e.shape) {
                let mut members: Vec<ElementId> = Vec::new();
                for id in c.members() {
                    if !members.contains(&id) {
                        members.push(id);
                    }
                }
                members.retain(|id| model.get(*id).is_some_and(|e| matches!(e.base(), BaseKind::Linear | BaseKind::Planar | BaseKind::System)));
                return members;
            }
        }
        let flat = |e: &bim_core::Element| match &e.shape {
            Shape::Planar(p) => matches!(p.form, bim_core::element::PlanarForm::Slab { .. } | bim_core::element::PlanarForm::Wall { .. }),
            Shape::System(s) => s.lies(),
            _ => false,
        };
        picked.into_iter().filter(|id| model.get(*id).is_some_and(|e| e.linear_kind().is_some_and(bim_core::LinearKind::is_member) || flat(e))).collect()
    }

    /// Of what each of the elements `ids` is, as its profile, its type or its grade says; none
    /// for one of which they do not.
    fn connector_materials(&self, ids: &[ElementId]) -> Vec<Option<Material>> {
        use bim_library::ProfileShape as P;
        let links = suite_app::app::type_follow::linear_links(&self.library);
        let of = |e: &bim_core::Element| {
            // walls and floors are joined by the connectors of precast concrete
            let Shape::Linear(l) = &e.shape else { return Some(Material::Precast) };
            let rolled = match &l.profile {
                ProfileDef::Catalogue { shape, designation } => !matches!(shape, P::Rectangle { .. } | P::Circle { .. } | P::Ledge { .. }) || bim_library::profile::steel(designation).is_some(),
                ProfileDef::ISection { .. } => true,
                _ => false,
            };
            if rolled {
                return Some(Material::Steel);
            }
            // a beam with ledges or of a concrete grade is of concrete, and one of a type of the
            // library what that type is of
            let of_type = suite_app::app::type_follow::link_of(&links, e).and_then(|link| self.library.linear_type(&link.id)).map(|t| t.material.as_str()).unwrap_or_default();
            let concrete = of_type.contains("concrete") || matches!(l.profile, ProfileDef::Catalogue { shape: P::Ledge { .. }, .. }) || e.grade.as_deref().is_some_and(|g| g.trim_start().starts_with('C') && g.contains('/'));
            let timber = of_type.contains("timber") || of_type == "spruce";
            if concrete { Some(Material::Precast) } else { timber.then_some(Material::Timber) }
        };
        ids.iter().filter_map(|id| self.modeller.model.get(*id)).map(of).collect()
    }

    /// The elements a connector picked now joins, as [`Joint::suits`] asks for them; none with
    /// nothing selected.
    fn picked_for_connector(&self) -> Option<Picked> {
        let ids = self.connector_members();
        let mut picked = self.modeller.model.picked(&ids);
        // each of what it is, or not said at all
        picked.of = self.connector_materials(&ids).into_iter().collect::<Option<Vec<Material>>>().unwrap_or_default();
        picked.of.dedup();
        (picked.count > 0).then_some(picked)
    }

    /// The connectors `found` that are for what is selected, and the others with what they ask
    /// for. With nothing selected, or too few for one, it is not said that it does not fit.
    fn connectors_fitting(&self, found: Vec<&'static Entry>) -> (Vec<&'static Entry>, Vec<(&'static Entry, Misfit)>) {
        let picked = self.picked_for_connector();
        let (mut fit, mut not) = (Vec::new(), Vec::new());
        for entry in found {
            match picked.as_ref().and_then(|p| entry.joint.suits(p).err()) {
                None | Some(Misfit::Count) => fit.push(entry),
                Some(why) => not.push((entry, why)),
            }
        }
        (fit, not)
    }

    /// The connectors the list shows: for how many members, of what they are, and those found.
    /// With a few elements selected those of as many members come first, then those that are made
    /// on each of them or wherever they meet: a row of four beams takes the joint of two.
    fn connectors_listed(&self) -> (Option<u8>, Option<Material>, Vec<&'static Entry>) {
        let pick = &self.modeller.connectors;
        let ids = self.connector_members();
        let members = pick.members.unwrap_or_else(|| (1..=4).contains(&ids.len()).then_some(ids.len() as u8));
        let of = pick.of.unwrap_or_else(|| {
            // another in the place of one: of the same material
            if let Some((_, j)) = self.selected_connector() {
                return Some(j.of);
            }
            // steel where one of them is, else concrete, else timber
            let of = self.connector_materials(&ids);
            [Material::Steel, Material::Precast, Material::Timber].into_iter().find(|m| of.contains(&Some(*m)))
        });
        let mut found = joint::find(members, of, &pick.typed);
        if pick.members.is_none() && members.is_some() {
            found.extend(joint::find(None, of, &pick.typed).into_iter().filter(|e| Some(e.joint.members) != members && joins(&e.joint, ids.len())));
        }
        // none for as many as are selected: those there are, each says how many it needs
        if found.is_empty() && pick.members.is_none() && members.is_some() {
            found = joint::find(None, of, &pick.typed);
            if !found.is_empty() {
                return (None, of, found);
            }
        }
        // what is typed is of another material than the elements suggest: a search finds it
        if found.is_empty() && pick.of.is_none() && of.is_some() && !pick.typed.trim().is_empty() {
            let members = pick.members.flatten();
            return (members, None, joint::find(members, None, &pick.typed));
        }
        (members, of, found)
    }

    fn connector_message(&mut self, message: ConnectorMessage) {
        match message {
            ConnectorMessage::Open(open) => {
                let pick = &mut self.modeller.connectors;
                *pick = Default::default();
                pick.open = open;
                self.modeller.refusal = None;
            }
            ConnectorMessage::Typed(typed) => self.modeller.connectors.typed = typed,
            ConnectorMessage::Members(n) => self.modeller.connectors.members = Some(n),
            ConnectorMessage::Of(m) => self.modeller.connectors.of = Some(m),
            ConnectorMessage::Misfits(on) => self.modeller.connectors.misfits = on,
            ConnectorMessage::Pick(key, l) => {
                let Some(t) = self.connector_type(&key) else { return };
                if joint_of(&t).is_some_and(|j| joins(&j, self.connector_members().len())) {
                    self.place_connector(&t, l);
                } else {
                    self.modeller.refusal = None;
                    self.modeller.connectors.wanted = Some(key);
                }
            }
            ConnectorMessage::Turn => self.swap_join(),
        }
    }

    /// The connector with `key`: the project's own type of it, else that of the catalogue.
    fn connector_type(&self, key: &str) -> Option<ConnectionType> {
        self.library.connection_type(key).filter(|t| joined::is_connector(t)).cloned().or_else(|| joint::entry(key).map(types::type_of))
    }

    /// The connectors of the project that are not just those of the catalogue, for what the list
    /// shows: for `members` members of `of`, found by what is typed.
    fn own_connectors(&self, members: Option<u8>, of: Option<Material>, l: Language) -> Vec<&ConnectionType> {
        let pick = &self.modeller.connectors;
        let count = self.connector_members().len();
        let shows = |t: &&ConnectionType| {
            joint_of(t).is_some_and(|j| {
                joint::entry(&t.id).is_none_or(|e| types::type_of(e) != **t)
                    && (members.is_none_or(|n| j.members == n) || pick.members.is_none() && joins(&j, count))
                    && of.is_none_or(|m| j.of == m)
                    && bim_library::connection::found(t, &pick.typed, lang(l))
            })
        };
        self.library.connection_types.iter().filter(shows).collect()
    }

    /// The connectors `made` with type `t` are of it, those made just as it says: the project has
    /// the type then, from the general library if it had not.
    fn connectors_of_type(&mut self, made: &[ElementId], t: &ConnectionType) {
        let of: usize = made.iter().filter(|id| joined::give(&mut self.modeller.model, &self.library, **id, t)).count();
        if of > 0 {
            joined::take_general(&mut self.library, &t.id);
        }
    }

    /// Makes a connector of type `t` of the members selected, and selects it: its sizes show.
    /// Refused, the list stays with the reason.
    fn place_connector(&mut self, t: &ConnectionType, l: Language) {
        let Some(j) = joint_of(t) else { return };
        let ids = self.connector_members();
        let name = t.name(lang(l));
        let name = name.as_str();
        if ids.len() > usize::from(j.members) {
            return self.place_connector_on_each(t, &j, &ids, name, l);
        }
        match self.modeller.model.connect_with(&ids, &j, name) {
            Ok((id, made)) => {
                self.connectors_of_type(&[id], t);
                self.modeller.refusal = None;
                self.modeller.connectors = Default::default();
                self.show_modelled();
                self.select_modelled(id);
                // smaller than the catalogue's where the members ask for it: say which sizes
                let changed: Vec<String> = made
                    .params()
                    .into_iter()
                    .filter(|p| (made.shown(*p) - j.shown(*p)).abs() > 0.05)
                    .map(|p| format!("{} {}", l.text(p.names().0, p.names().1).to_lowercase(), shown(&made, p)))
                    .collect();
                self.status = crate::app::Status::Loaded(if changed.is_empty() { name.to_string() } else { format!("{name}: {} ({})", l.text("aangepast aan de elementen", "made to fit the elements"), changed.join(", ")) });
            }
            Err(why) => self.modeller.refusal = Some(why),
        }
    }

    /// Makes connector `j` of type `t` on each of `ids`, or, for one of more precast slabs and walls,
    /// wherever those meet, and selects them all. Where it does not fit is said; does it fit
    /// nowhere, the list stays with the reason.
    fn place_connector_on_each(&mut self, t: &ConnectionType, j: &Joint, ids: &[ElementId], name: &str, l: Language) {
        let (mut made, mut refused) = (Vec::new(), Some(bim_core::Refusal::NotTouching));
        for group in self.modeller.model.connector_groups(ids, j) {
            match self.modeller.model.connect_with(&group, j, name) {
                Ok((id, _)) => made.push(id),
                Err(why) => refused = Some(why),
            }
        }
        if made.is_empty() {
            self.modeller.refusal = refused;
            return;
        }
        self.connectors_of_type(&made, t);
        self.modeller.refusal = None;
        self.modeller.connectors = Default::default();
        self.show_modelled();
        self.select_modelled_all(&made);
        let on = if j.members == 1 { l.text("{n} van {m} elementen", "{n} of {m} elements") } else { l.text("{n} gemaakt tussen {m} elementen", "{n} made between {m} elements") };
        let on = on.replace("{n}", &made.len().to_string()).replace("{m}", &ids.len().to_string());
        self.status = crate::app::Status::Loaded(format!("{name}: {on}"));
    }

    /// The list of connectors in the right pane, while it is open.
    fn connector_list(&self, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        let pick = &self.modeller.connectors;
        if !self.annotates || !pick.open || self.modeller.shown.is_none() {
            return None;
        }
        let send = |m: ConnectorMessage| Message::Connector(m);
        let chip = |label: String, on: bool, m: ConnectorMessage| {
            a11y::named(button(text(label.clone()).size(12)).padding([3, 8]).style(move |_, s| if on { p.primary_button(s) } else { p.row_button(s) }).on_press(send(m)), Role::Button, label)
        };
        let small = |s: String| text(s).size(11).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph);
        let (members, of, found) = self.connectors_listed();
        let count = self.connector_members().len();
        let mut rows = Column::new().spacing(6);
        // what to do now
        let wanted = pick.wanted.as_deref().and_then(|key| self.connector_type(key)).and_then(|t| Some((joint_of(&t)?, t)));
        let needs = |n: u8| if n == 1 { l.text("Selecteer 1 element.", "Select 1 element.").to_string() } else { l.text("Selecteer {n} elementen.", "Select {n} elements.").replace("{n}", &n.to_string()) };
        if let Some((j, t)) = wanted {
            let ready = joins(&j, count);
            let label = l.text("Verbinding maken", "Make the connection");
            let make = w::button(p.look, label, w::ButtonKind::Primary, w::Density::Compact, None, ready.then(|| send(ConnectorMessage::Pick(t.id.clone(), l))));
            let say = if ready && count > usize::from(j.members) {
                let on = if j.members == 1 { l.text("Op elk van de {n} geselecteerde elementen.", "On each of the {n} selected elements.") } else { l.text("Overal waar de {n} geselecteerde elementen elkaar raken.", "Wherever the {n} selected elements meet.") };
                on.replace("{n}", &count.to_string())
            } else if ready { l.text("De elementen zijn geselecteerd.", "The elements are selected.").to_string() } else { needs(j.members) };
            rows = rows.push(row![picture(&t, 72.0), column![w::body(p.look, t.name(lang(l))).wrapping(Wrapping::WordOrGlyph), small(say), make].spacing(4)].spacing(8));
        } else if count == 0 {
            rows = rows.push(small(l.text("Selecteer 1 tot 4 staven, wanden of vloeren en kies een verbinding.", "Select 1 to 4 members, walls or floors and pick a connector.").to_string()));
        }
        let label = l.text("Zoek een verbinding", "Find a connector");
        rows = rows.push(a11y::node(text_input(label, &pick.typed).on_input(move |t| send(ConnectorMessage::Typed(t))).size(12).padding([4, 6]), a11y::Node::new(Role::TextField, label).value(pick.typed.clone())));
        // for how many members, and of what
        let mut numbers = row![small(l.text("Elementen", "Elements").to_string()), chip(l.text("Alle", "All").to_string(), members.is_none(), ConnectorMessage::Members(None))].spacing(4).align_y(Center);
        for n in 1..=4 {
            numbers = numbers.push(chip(n.to_string(), members == Some(n), ConnectorMessage::Members(Some(n))));
        }
        let mut materials = row![chip(l.text("Alle", "All").to_string(), of.is_none(), ConnectorMessage::Of(None))].spacing(4);
        for m in [Material::Steel, Material::Timber, Material::Precast] {
            materials = materials.push(chip(material(m, l).to_string(), of == Some(m), ConnectorMessage::Of(Some(m))));
        }
        rows = rows.push(numbers.wrap()).push(materials.wrap());
        // those for what is selected; the others too where asked for, or where there are no more
        let own = self.own_connectors(members, of, l);
        // (one of the project under a key of the catalogue stands in its place)
        let found: Vec<&'static Entry> = found.into_iter().filter(|e| own.iter().all(|t| t.id != e.key)).collect();
        let tile = |t: &ConnectionType, j: &Joint, why: Option<Misfit>| -> Widget<'static, Message> {
            let name = t.name(lang(l));
            let on = pick.wanted.as_deref() == Some(t.id.as_str());
            let n = j.members;
            let about = format!("{n} {} · {}", if n == 1 { l.text("element", "element") } else { l.text("elementen", "elements") }, material(j.of, l).to_lowercase());
            let about = why.map_or(about.clone(), |why| format!("{about} · {}", l.text(why.names().0, why.names().1)));
            let content = row![picture(t, 56.0), column![w::body(p.look, name.clone()).wrapping(Wrapping::WordOrGlyph), small(about)].spacing(2).width(Length::Fill)].spacing(8).align_y(Center);
            a11y::named(button(content).width(Length::Fill).padding(4).style(move |_, s| if on { p.primary_button(s) } else { p.row_button(s) }).on_press(send(ConnectorMessage::Pick(t.id.clone(), l))), Role::Button, name).into()
        };
        if !own.is_empty() {
            rows = rows.push(w::secondary(p.look, l.text("Van het project", "Of the project")));
            for (t, j) in own.iter().filter_map(|t| Some((*t, joint_of(t)?))) {
                rows = rows.push(tile(t, &j, None));
            }
        }
        let (found, not) = self.connectors_fitting(found);
        rows = rows.push(small(match (found.len(), not.len()) {
            (0, 0) => l.text("Niets gevonden.", "Nothing found.").to_string(),
            (0, _) => l.text("Niets hiervan past bij de selectie.", "None of these fit the selection.").to_string(),
            (n, _) => format!("{n} {}", l.text("verbindingen", "connectors")),
        }));
        if !found.is_empty() && !not.is_empty() {
            let label = l.text("Ook wat niet past ({n})", "Also what does not fit ({n})").replace("{n}", &not.len().to_string());
            rows = rows.push(a11y::node(checkbox(pick.misfits).label(label.clone()).on_toggle(move |on| send(ConnectorMessage::Misfits(on))).size(14).text_size(12), a11y::Node::new(Role::CheckBox, label).checked(pick.misfits)));
        }
        let all = pick.misfits || found.is_empty();
        let not = not.into_iter().filter(|_| all).map(|(entry, why)| (entry, Some(why)));
        // the connectors by where they are for
        let mut place = None;
        for (entry, why) in found.into_iter().map(|entry| (entry, None)).chain(not) {
            if place != Some(entry.joint.place) {
                place = Some(entry.joint.place);
                let (nl, en) = entry.joint.place.names();
                rows = rows.push(text(l.text(nl, en)).size(12).color(p.text_secondary));
            }
            rows = rows.push(tile(&types::type_of(entry), &entry.joint, why));
        }
        Some(rows.into())
    }

    /// What the properties of a connector show: what it is, its members, its sizes, and the
    /// list to pick another from.
    fn connector_rows(&self, p: Palette, l: Language, c: &ConnectionDef, j: Joint) -> Column<'static, Message> {
        let named = |label: &'static str, m: Message| a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(m), Role::Button, label);
        let mut rows = Column::new().spacing(5);
        let (form, place) = (j.form.names(), j.place.names());
        rows = rows.push(prop_row(p, l.text("Soort", "Kind").to_string(), l.text(form.0, form.1).to_string())).push(prop_row(p, l.text("Plaats", "Place").to_string(), l.text(place.0, place.1).to_string()));
        let of = joined::type_of_join(&self.library, &self.modeller.model, c);
        rows = rows.push(prop_row(p, l.text("Type", "Type").to_string(), of.map_or_else(|| l.text("eigen maten", "sizes of its own").to_string(), |t| t.name(lang(l)))));
        if j.members == 1 {
            rows = rows.push(prop_row(p, l.text("Element", "Element").to_string(), self.modeller.model.get(c.primary).map_or_else(String::new, |e| e.name.clone())));
        }
        rows = self.role_rows(p, l, rows, c);
        let mut buttons = row![named(l.text("Andere verbinding…", "Another connector…"), Message::Connector(ConnectorMessage::Open(true)))].spacing(4);
        if j.members == 2 {
            buttons = buttons.push(named(l.text("Andere loopt door", "Other runs through"), Message::Connector(ConnectorMessage::Turn)));
        }
        rows = rows.push(buttons.wrap());
        let Some(e) = self.defined() else { return rows };
        // the bolts these sizes ask for
        rows = self.bolt_rows(p, l, rows, e.id);
        if self.nuts_shut_in(c, &j) {
            rows = rows.push(openaec_ui::design::widgets::note(p.look, l.text(
                "De moeren zitten in de koker en zijn daar niet aan te draaien. Kies blindbouten, of zorg voor een opening.",
                "The nuts are inside the hollow section, where they cannot be tightened. Pick blind bolts, or see to an opening.",
            )));
        }
        self.size_rows(p, l, rows, &j, |param| self.element_field_text(e, ElementField::Joint(param)))
    }

    /// The members of connection `c`, each after what it does in it: runs through, stops, carries
    /// or rests on another. Of three or more the one that runs through is another with a button.
    fn role_rows(&self, p: Palette, l: Language, mut rows: Column<'static, Message>, c: &ConnectionDef) -> Column<'static, Message> {
        use bim_library::joint::fit::Role as Does;
        let roles = self.modeller.model.roles(c);
        let turns = roles.len() > 2 && roles[0].1 == Does::RunsThrough;
        for (id, role) in roles {
            let name = self.modeller.model.get(id).map_or_else(String::new, |e| e.name.clone());
            let does = l.text(role.names().0, role.names().1).to_string();
            if turns && role == Does::Stops {
                let label = l.text("Laten doorlopen", "Let it run through");
                let go = a11y::named(button(text(label).size(11)).padding([2, 8]).style(move |_, s| p.row_button(s)).on_press(Message::JoinThrough(id)), Role::Button, label);
                rows = rows.push(row![container(prop_row(p, does, name)).width(Length::Fill), go].spacing(4).align_y(Center));
            } else {
                rows = rows.push(prop_row(p, does, name));
            }
        }
        rows
    }

    /// Whether the plate of connector `j` is bolted to the wall of a tube with nuts, which are
    /// then inside it.
    fn nuts_shut_in(&self, c: &ConnectionDef, j: &Joint) -> bool {
        let hollow = |id| match &self.modeller.model.get(id)?.shape {
            bim_core::Shape::Linear(l) => Some(!l.profile.profile().ok()?.holes().is_empty()),
            _ => None,
        };
        j.form == bim_library::joint::Form::EndPlate && !j.blind() && hollow(c.primary) == Some(true)
    }

    /// The bolts connection `id` is made with: how many of which size, length and class, and what
    /// one of them carries.
    fn bolt_rows(&self, p: Palette, l: Language, mut rows: Column<'static, Message>, id: ElementId) -> Column<'static, Message> {
        let Some(bolts) = self.modeller.kept.shown.get(&id).and_then(|s| s.as_ref()?.first()).map(|s| &s.bolts) else { return rows };
        let mut kinds: Vec<(bim_library::bolt::Bolt, usize)> = Vec::new();
        for b in bolts {
            match kinds.iter_mut().find(|(k, _)| k == b) {
                Some((_, n)) => *n += 1,
                None => kinds.push((*b, 1)),
            }
        }
        for (b, n) in &kinds {
            let label = match b.kind {
                bim_library::bolt::Kind::Anchor => l.text("Ankers", "Anchors"),
                bim_library::bolt::Kind::Blind => l.text("Blindbouten", "Blind bolts"),
                _ => l.text("Bouten", "Bolts"),
            };
            rows = rows.push(prop_row(p, label.to_string(), format!("{n} × {} – {}", b.name(), b.grade.name())));
        }
        // (what a blind bolt carries is its maker's to say)
        if let Some((b, _)) = kinds.first().filter(|(b, _)| b.sleeve().is_none()) {
            rows = rows.push(prop_row(p, l.text("Per bout", "Per bolt").to_string(), format!("Fv,Rd {:.0} kN · Ft,Rd {:.0} kN", b.shear(), b.tension())));
        }
        rows
    }

    /// The sizes of connector `j` to type in, each showing what `value` says of it.
    fn size_rows(&self, p: Palette, l: Language, mut rows: Column<'static, Message>, j: &Joint, value: impl Fn(Param) -> String) -> Column<'static, Message> {
        for param in j.params().into_iter().filter(|q| !j.idle(*q)) {
            let (nl, en) = param.names();
            let (name, field) = (l.text(nl, en), ElementField::Joint(param));
            rows = match param.unit() {
                Unit::Switch => rows.push(a11y::node(
                    checkbox(j.on(param)).label(name).on_toggle(move |on| Message::ElementField(field, if on { "1" } else { "0" }.into())).size(14).text_size(12),
                    a11y::Node::new(a11y::Role::CheckBox, name).checked(j.on(param)),
                )),
                _ if !choices(j, param, l).is_empty() => {
                    let (now, all) = (value(param), choices(j, param, l));
                    let picked = all.iter().find(|c| c.0 == now).cloned();
                    let pick = pick_list(all, picked, move |c: Choice| Message::ElementField(field, c.0)).placeholder(name).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
                    rows.push(row![text(name).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2)), pick].spacing(8).align_y(Center))
                }
                unit => {
                    let label = match unit {
                        Unit::Length => format!("{name} (mm)"),
                        Unit::Degrees => format!("{name} (°)"),
                        _ => name.to_string(),
                    };
                    rows.push(crate::element_props::field_row(p, &label, value(param), field))
                }
            };
        }
        rows
    }
}

/// A size as a field shows it: millimetres to a tenth, degrees, a count.
pub(crate) fn shown(j: &Joint, p: Param) -> String {
    format!("{}", (j.shown(p) * 10.0).round() / 10.0)
}

/// The text of the catalogue in the language of the interface: Dutch, else English.
trait Text2 {
    fn text2<'a>(self, nl: &'a str, en: &'a str) -> &'a str;
}

impl Text2 for Language {
    fn text2<'a>(self, nl: &'a str, en: &'a str) -> &'a str {
        if self == Language::Dutch { nl } else { en }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preloaded_set_is_offered_only_in_the_sizes_it_is_made_in() {
        let j = joint::entry("steel.end-plate.flush").unwrap().joint;
        let told = |j: &Joint, p: Param| choices(j, p, Language::English).into_iter().map(|c| c.1).collect::<Vec<_>>();
        assert_eq!((told(&j, Param::Bolt).len(), told(&j, Param::BoltGrade).len()), (20, 7));
        let hv = j.with(Param::BoltGrade, bim_library::bolt::Grade::Hv.code());
        assert_eq!(told(&hv, Param::Bolt), ["M12", "M16", "M20", "M22", "M24", "M27", "M30", "M36"]);
        assert!(told(&j.with(Param::Bolt, 0.010), Param::BoltGrade).iter().all(|c| !c.contains("HV")));
        // each is typed as the number it stands for
        for c in choices(&j, Param::BoltGrade, Language::English) {
            assert!(c.1.contains(j.typed(Param::BoltGrade, c.0.parse().unwrap()).map(|j| bim_library::bolt::Grade::of_code(j.get(Param::BoltGrade)).unwrap().name()).unwrap()));
        }
    }
}
