//! Objects and levels of development in the Library product.
//!
//! **Objects** (`bim_library::object`): doors and windows, stairs, fittings, furniture and the
//! terminals and appliances of the services, a category per group. A tile says an object's size
//! and its level of development; the right pane shows the picked one: what it is, its size and
//! mounting height, its IFC class, its NL-SfB code and its properties. An object of another
//! library is taken into the project with a button.
//!
//! An object of the project is edited in the right pane: its name in the library's four
//! languages, its size and mounting height in millimetres, its level of development, its NL-SfB
//! code (its group's by rule, or one of the library's codes), its material, its IFC predefined
//! type and its properties. What is typed is taken as soon as it holds together
//! (`ObjectType::check`); until then the field keeps what was typed and the object what it had.
//! A tile adds a generic object to the group shown; the pane copies or removes the picked one.
//!
//! **Levels of development** (`bim_library::lod`): a category per level, LOD 200 to LOD 400,
//! with every type of the source at that level: its build-ups, linear types, system types,
//! objects, connections and service types.
//!
//! **Connectors**: where the runs of the building services connect to the objects of a type, each
//! on a side of the object, for a duct, a pipe or a cable tray, and of a service or of the
//! object's own. A type without them has the usual ones of what it is placed as. The elements
//! made of a type follow a change of it, and the runs on them go along.

use crate::ext::library::*;
use crate::{Category, Shelf};
use crate::app::{App, Message, FONT_BOLD};
use crate::theme::Palette;
use bim_library::lod::Lod;
use crate::app::type_follow::{use_note, TypeRef};
use bim_library::items::apart;
use bim_library::link::LinkKind;
use bim_library::object::{ObjectGroup, ObjectType, Side, Trade, TypeConnector};
use bim_library::{Lang, Library, LibraryError, LinearRole};
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::menu::pick_list;
use iced::widget::{button, column, container, row, text, text_input, Column, Space};
use iced::{Center, Element, Fill, Length};
use openaec_ui::design::a11y::{self, Role as Aria};
use openaec_ui::Language;

use crate::app::kinds::modeller::placement::service_label;

pub use crate::app::kinds::library::objects::Field;

pub use crate::app::kinds::library::objects::ObjectMessage;

pub use crate::app::kinds::library::objects::ObjectView;

/// What is typed as a size: millimetres, with a point or a comma; in metres.
fn metres(typed: &str) -> Option<f64> {
    crate::document::typed_number(typed).map(|mm| mm / 1000.0)
}

/// The first id of the project's own objects that is free: "project.object.1", and on.
fn fresh(library: &Library) -> String {
    bim_library::first_free(1, |n| format!("project.object.{n}"), |id| library.object_type(id).is_some())
}

/// A generic object more in `group`: the group's object of the starter library, at LOD 200,
/// under an id of its own and with names told apart from the others'; its id.
pub fn add(library: &mut Library, group: ObjectGroup) -> Result<String, LibraryError> {
    let mut object = bim_library::object::starter().into_iter().find(|o| o.group == group).ok_or(LibraryError::NoKey)?;
    object.id = fresh(library);
    object.names = apart(&object.names, library.object_types.iter().map(|o| &o.names));
    let id = object.id.clone();
    library.add_object_type(object)?;
    Ok(id)
}

/// A copy of object `id` under an id of its own, beside it, its names told apart; its id.
pub fn copy(library: &mut Library, id: &str) -> Result<String, LibraryError> {
    let at = library.object_types.iter().position(|o| o.id == id).ok_or(LibraryError::NoKey)?;
    let mut object = library.object_types[at].clone();
    object.id = fresh(library);
    object.names = apart(&object.names, library.object_types.iter().map(|o| &o.names));
    let fresh = object.id.clone();
    library.object_types.insert(at + 1, object);
    library.copy_aspects(&LinkKind::Object.path(id), &LinkKind::Object.path(&fresh));
    Ok(fresh)
}

/// Object `id` as `change` leaves it, when it still holds together and is of a material the
/// library has; else it stays as it was.
pub fn change(library: &mut Library, id: &str, change: impl FnOnce(&mut ObjectType)) -> Result<(), LibraryError> {
    let at = library.object_types.iter().position(|o| o.id == id).ok_or(LibraryError::NoKey)?;
    let mut object = library.object_types[at].clone();
    change(&mut object);
    object.check()?;
    if let Some(material) = object.material.as_ref().filter(|key| library.material(key).is_none()) {
        return Err(LibraryError::UnknownMaterial(material.clone()));
    }
    library.object_types[at] = object;
    Ok(())
}

/// What is typed into `field` put on `object`; false when it is nothing the field takes (a
/// size that is no number, a predefined type that is no IFC one, a property that is not there).
fn put(object: &mut ObjectType, field: Field, typed: &str) -> bool {
    match field {
        Field::Name(lang) => {
            let name = match lang {
                Lang::Nl => &mut object.names.nl,
                Lang::En => &mut object.names.en,
                Lang::De => &mut object.names.de,
                Lang::Fr => &mut object.names.fr,
            };
            *name = typed.to_string();
        }
        Field::Size(axis) => match (metres(typed), object.size.get_mut(axis)) {
            (Some(value), Some(side)) => *side = value,
            _ => return false,
        },
        Field::Base => match metres(typed) {
            Some(value) => object.base = value,
            None => return false,
        },
        Field::Flow | Field::Pressure => {
            let value = crate::document::typed_number(typed);
            if value.is_none() && !typed.trim().is_empty() {
                return false;
            }
            *(if field == Field::Flow { &mut object.most_flow } else { &mut object.most_pressure }) = value;
        }
        Field::Predefined => {
            let typed = typed.trim().to_uppercase();
            if !typed.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return false;
            }
            object.predefined = (!typed.is_empty()).then_some(typed);
        }
        Field::Property(at) => match object.properties.get_mut(at) {
            Some(property) => property.0 = typed.to_string(),
            None => return false,
        },
        Field::Value(at) => match object.properties.get_mut(at) {
            Some(property) => property.1 = typed.to_string(),
            None => return false,
        },
        Field::Connector(at, of) => match (metres(typed), object.connectors.get_mut(at)) {
            (Some(value), Some(connector)) => match connector.at.get_mut(of) {
                Some(place) => *place = value,
                None => connector.size = value,
            },
            _ => return false,
        },
    }
    true
}

/// What `field` of `object` shows: a size in millimetres, a name as it is.
fn shown(object: &ObjectType, field: Field) -> String {
    let mm = |v: f64| bim_library::millimetres(v, Lang::En);
    match field {
        Field::Name(lang) => object.name(lang).to_string(),
        Field::Size(axis) => object.size.get(axis).copied().map(mm).unwrap_or_default(),
        Field::Base => mm(object.base),
        Field::Flow => object.most_flow.map_or(String::new(), |v| v.to_string()),
        Field::Pressure => object.most_pressure.map_or(String::new(), |v| v.to_string()),
        Field::Predefined => object.predefined.clone().unwrap_or_default(),
        Field::Property(at) => object.properties.get(at).map(|p| p.0.clone()).unwrap_or_default(),
        Field::Value(at) => object.properties.get(at).map(|p| p.1.clone()).unwrap_or_default(),
        Field::Connector(at, of) => object.connectors.get(at).map(|c| mm(c.at.get(of).copied().unwrap_or(c.size))).unwrap_or_default(),
    }
}

/// Whether the building services connect to the objects of `group`: not to a door, a window or a
/// stair.
fn connects(group: ObjectGroup) -> bool {
    !group.opening() && !matches!(group, ObjectGroup::Stair | ObjectGroup::Railing)
}

/// A connector to begin with, in the middle of the back of `object`: for the kind of run its
/// trade works with.
fn new_connector(object: &ObjectType) -> TypeConnector {
    let role = match object.group.trade() {
        Trade::Ventilation => LinearRole::Duct,
        Trade::Electrical | Trade::Safety => LinearRole::CableTray,
        _ => LinearRole::Pipe,
    };
    TypeConnector { side: Side::Back, at: [0.0, object.size[2] / 2.0], role, service: None, size: 0.04 }
}

/// Something to pick from a list, by its name in the interface language.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Named<T>(T, &'static str);

impl<T> std::fmt::Display for Named<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}

/// A side in the interface language.
fn side_name(side: Side, l: Language) -> &'static str {
    let (nl, en) = side.name();
    l.text(nl, en)
}

/// The kind of run a connector takes, in the interface language.
fn run_name(role: LinearRole, l: Language) -> &'static str {
    match role {
        LinearRole::Duct => l.text("kanaal", "duct"),
        LinearRole::CableTray => l.text("kabelgoot", "cable tray"),
        _ => l.text("leiding", "pipe"),
    }
}

/// What a connector is, in a line: "back · pipe · Cold water · 15 mm".
fn connector_text(c: &TypeConnector, l: Language) -> String {
    let service = c.service.as_deref().and_then(bim_core::Service::of_key).map(|s| format!(" · {}", service_label(s, l))).unwrap_or_default();
    format!("{} · {}{service} · {} mm", side_name(c.side, l), run_name(c.role, l), bim_library::millimetres(c.size, Lang::En))
}

/// What is wrong with a connector, in the interface language.
fn fault_text(fault: bim_core::connector_check::Fault, l: Language) -> String {
    use bim_core::connector_check::Fault;
    match fault {
        Fault::NoService => l.text("Deze dienst bestaat niet.", "There is no such service.").to_string(),
        Fault::OtherRun => l.text("Deze dienst loopt niet door dit soort leiding.", "This service does not run in this kind of run.").to_string(),
        Fault::OverEdge => l.text("De aansluiting steekt over de rand van de zijde.", "The connector stands over the edge of its side.").to_string(),
        Fault::InAnother(other) => format!("{} {}.", l.text("De aansluiting zit op de plaats van aansluiting", "The connector stands in the place of connector"), other + 1),
    }
}

pub use crate::app::kinds::library::objects::Level;

pub use crate::app::kinds::library::objects::Made;

/// The line of a type's editor that picks the material it is of, or none.
pub(crate) fn material_picker<'a, M: Clone + 'a>(p: Palette, l: Language, library: &Library, own: Option<&str>, on: impl Fn(Option<String>) -> M + 'a) -> Element<'a, M> {
    let lang = crate::explorer_tab::lang(l);
    let material = l.text("Materiaal", "Material");
    let none = Made { key: None, label: l.text("geen", "none").to_string() };
    let made: Vec<Made> = std::iter::once(none).chain(library.materials.iter().map(|m| Made { key: Some(m.key.clone()), label: m.name(lang).to_string() })).collect();
    let now = made.iter().find(|m| m.key.as_deref() == own).cloned();
    field(p, material.to_string(), a11y::named(pick_list(made, now, move |made: Made| on(made.key)).text_size(12).padding([2, 6]).width(Fill), Aria::ComboBox, material))
}

/// A field of the pane: its label, and beside it what sets it.
fn field<'a, M: 'a>(p: Palette, label: String, control: Element<'a, M>) -> Element<'a, M> {
    row![text(label).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2)), container(control).width(Length::FillPortion(3))].spacing(8).align_y(Center).into()
}

/// A size as it is written: "880 × 40 × 2315" (width, depth, height in millimetres).
pub fn size_text(size: [f64; 3]) -> String {
    let mm = |v: f64| bim_library::millimetres(v, Lang::En);
    format!("{} × {} × {}", mm(size[0]), mm(size[1]), mm(size[2]))
}

/// An object of `from` taken into `library`, with the material it is made of; its id. An object
/// the library has is not taken twice.
pub fn take(library: &mut Library, from: &Library, id: &str) -> Result<String, bim_library::LibraryError> {
    let object = from.object_type(id).ok_or(bim_library::LibraryError::NoKey)?.clone();
    library.bring_materials_of(from, LinkKind::Object, id)?;
    library.add_object_type(object)?;
    library.take_aspects(from, &LinkKind::Object.path(id), &LinkKind::Object.path(id));
    Ok(id.to_string())
}

/// The types of `library` at `lod`, each with the kind of thing it is: its name, its kind and
/// the category it is shown in.
pub fn at_level(library: &Library, lod: Lod, lang: Lang, l: Language) -> Vec<(String, &'static str, Category)> {
    let mut out = Vec::new();
    for b in library.buildups.iter().filter(|b| b.lod() == lod) {
        out.push((library.name(&b.id, lang).unwrap_or_default(), crate::buildups::role_title(b.role, l), Category::Planar(b.role)));
    }
    for t in library.linear_types.iter().filter(|t| t.lod() == lod) {
        out.push((library.linear_name(&t.id, lang).unwrap_or_default(), Category::Linear(t.role).label(l), Category::Linear(t.role)));
    }
    for t in library.system_types.iter().filter(|t| t.lod() == lod) {
        out.push((library.system_name(&t.id, lang).unwrap_or_default(), Category::Systems(t.group).label(l), Category::Systems(t.group)));
    }
    for o in library.object_types.iter().filter(|o| o.lod == lod) {
        out.push((o.name(lang).to_string(), o.group.name(lang), Category::Objects(o.group)));
    }
    for c in library.connection_types.iter().filter(|c| c.lod() == lod) {
        out.push((c.name(lang), c.family.name(lang), Category::Connections(c.family)));
    }
    for s in library.service_types.iter().filter(|s| s.lod() == lod) {
        out.push((s.name(lang).to_string(), s.carrier.name(lang), Category::Services(s.carrier)));
    }
    out
}

#[easy_ext::ext(ObjectsExt)]
pub impl App {
    fn object_update(&mut self, message: ObjectMessage) {
        self.follow_refused.clear();
        let of_the_library = matches!(message, ObjectMessage::Pick(_) | ObjectMessage::Take(..) | ObjectMessage::Add(_) | ObjectMessage::Copy | ObjectMessage::Remove | ObjectMessage::PlanLevel(_) | ObjectMessage::PlanFace(_));
        let pictured = matches!(message, ObjectMessage::Pictured(_));
        self.object_apply(message);
        if of_the_library || self.object_view.refused.is_some() {
            return;
        }
        // the elements made of the picked type follow it
        if let Some(id) = self.object_view.picked.clone() {
            // (how a plan draws them changes none of them, but what is shown of them)
            if (!self.follow_type(TypeRef::Object(&id)).changed.is_empty() || pictured) && self.modeller.shown.is_some() {
                self.show_modelled();
            }
        }
    }

    /// What `message` changes in the library and in the pane.
    fn object_apply(&mut self, message: ObjectMessage) {
        match message {
            ObjectMessage::Pick(id) => self.object_view = ObjectView { picked: Some(id), ..ObjectView::default() },
            ObjectMessage::Take(shelf, id) => {
                let from = self.shelf(shelf).clone();
                match take(&mut self.library, &from, &id) {
                    Ok(new) => {
                        self.note_taken(shelf, &id, &new);
                        let id = new;
                        let group = self.library.object_type(&id).map(|o| o.group);
                        self.object_view = ObjectView { picked: Some(id), ..ObjectView::default() };
                        if let Some(group) = group {
                            self.show_in_project(Category::Objects(group));
                        }
                    }
                    Err(why) => self.object_view.refused = Some(why.to_string()),
                }
            }
            ObjectMessage::Remove => {
                if let Some(id) = self.object_view.picked.take() {
                    self.library.remove_type(LinkKind::Object, &id);
                }
                self.object_view = ObjectView::default();
            }
            ObjectMessage::Add(group) => match add(&mut self.library, group) {
                Ok(id) => {
                    self.object_view = ObjectView { picked: Some(id), ..ObjectView::default() };
                    self.show_in_project(Category::Objects(group));
                }
                Err(why) => self.object_view.refused = Some(why.to_string()),
            },
            ObjectMessage::Copy => {
                if let Some(id) = self.object_view.picked.clone() {
                    match copy(&mut self.library, &id) {
                        Ok(id) => self.object_view = ObjectView { picked: Some(id), ..ObjectView::default() },
                        Err(why) => self.object_view.refused = Some(why.to_string()),
                    }
                }
            }
            ObjectMessage::Typed(field, typed) => {
                let Some(id) = self.object_view.picked.clone() else { return };
                let mut took = true;
                let done = change(&mut self.library, &id, |object| took = put(object, field, &typed));
                // what does not hold together yet stays in the field, the object as it was
                let kept = !took || done.is_err();
                self.object_view.refused = match done {
                    Err(why) if took => Some(why.to_string()),
                    _ => None,
                };
                self.object_view.draft = kept.then_some((field, typed));
            }
            ObjectMessage::Level(lod) => self.object_change(|object| object.lod = lod),
            ObjectMessage::Coded(code) => self.object_change(|object| object.code = code),
            ObjectMessage::External(external) => self.object_change(|object| object.delivery.is_external = external),
            ObjectMessage::FireRating(typed) => {
                self.object_change(|object| object.delivery.fire_rating = Some(typed.trim().to_string()).filter(|rating| !rating.is_empty()));
            }
            ObjectMessage::Bearing(_) => {}
            ObjectMessage::Made(material) => self.object_change(|object| object.material = material),
            ObjectMessage::PlanLevel(level) => self.object_view.plan_level = level,
            ObjectMessage::PlanFace(face) => (self.object_view.plan_face, self.object_view.plan_level) = (face, None),
            ObjectMessage::Pictured(component) => {
                let (face, level) = (self.object_view.plan_face, self.object_view.plan_level);
                self.object_change(|object| object.set_component(face, level, component));
            }
            ObjectMessage::AddProperty => self.object_change(|object| object.properties.push((String::new(), String::new()))),
            ObjectMessage::RemoveProperty(at) => self.object_change(|object| {
                if at < object.properties.len() {
                    object.properties.remove(at);
                }
            }),
            ObjectMessage::AddConnector => self.object_change(|object| object.connectors.push(new_connector(object))),
            ObjectMessage::RemoveConnector(at) => self.object_change(|object| {
                if at < object.connectors.len() {
                    object.connectors.remove(at);
                }
            }),
            ObjectMessage::ConnectorSide(at, side) => self.object_change(|object| {
                let size = object.size;
                if let Some(connector) = object.connectors.get_mut(at) {
                    *connector = connector.on(side, size);
                }
            }),
            ObjectMessage::ConnectorRole(at, role) => self.object_change(|object| {
                if let Some(connector) = object.connectors.get_mut(at) {
                    connector.role = role;
                    // a service such a run does not carry goes
                    let carried = |key: &String| bim_core::Service::of_key(key).is_some_and(|s| s.role() == bim_core::LinearRole::of_library(role));
                    connector.service = connector.service.take().filter(carried);
                }
            }),
            ObjectMessage::ConnectorService(at, service) => self.object_change(|object| {
                if let Some(connector) = object.connectors.get_mut(at) {
                    connector.service = service.map(|s| s.key().to_string());
                }
            }),
            // (the elements follow, see above)
            ObjectMessage::Follow => {}
        }
    }

    /// A change of the picked object of the project that is not typed: taken, or refused with
    /// why.
    fn object_change(&mut self, to: impl FnOnce(&mut ObjectType)) {
        let Some(id) = self.object_view.picked.clone() else { return };
        self.object_view.draft = None;
        self.object_view.refused = change(&mut self.library, &id, to).err().map(|why| why.to_string());
    }

    /// The editor of the picked object of the project.
    fn object_editor<'a>(&'a self, p: Palette, l: Language, object: &'a ObjectType) -> Element<'a, Message> {
        let lang = crate::explorer_tab::lang(l);
        let library = &self.library;
        let view = &self.object_view;
        let input = |of: Field, label: String| -> Element<'a, ObjectMessage> {
            let value = view.draft.as_ref().filter(|(field, _)| *field == of).map_or_else(|| shown(object, of), |(_, typed)| typed.clone());
            field(p, label.clone(), a11y::named(text_input("", &value).on_input(move |typed| ObjectMessage::Typed(of, typed)).size(12).padding([2, 6]), Aria::TextField, label))
        };
        let mut fields: Column<'_, ObjectMessage> = Column::new().spacing(4);
        for of in Lang::ALL {
            fields = fields.push(input(Field::Name(of), crate::materials::lang_name(of).to_string()));
        }
        fields = fields.push(input(Field::Size(0), l.text("Breedte (mm)", "Width (mm)").to_string()));
        fields = fields.push(input(Field::Size(1), l.text("Diepte (mm)", "Depth (mm)").to_string()));
        fields = fields.push(input(Field::Size(2), l.text("Hoogte (mm)", "Height (mm)").to_string()));
        fields = fields.push(input(Field::Base, l.text("Onderkant boven vloer (mm)", "Underside above floor (mm)").to_string()));
        // what its maker says it can carry, where a flow goes through it
        let (flows, gives) = object.group.flow();
        if flows {
            fields = fields.push(input(Field::Flow, l.text("Hoogste debiet (m³/h)", "Highest flow (m³/h)").to_string()));
        }
        if gives {
            fields = fields.push(input(Field::Pressure, l.text("Hoogste druk (Pa)", "Highest pressure (Pa)").to_string()));
        }
        let level = pick_list(Lod::ALL.map(Level), Some(Level(object.lod)), |level: Level| ObjectMessage::Level(level.0)).text_size(12).padding([2, 6]).width(Fill);
        fields = fields.push(field(p, "LOD".to_string(), a11y::named(level, Aria::ComboBox, "LOD")));
        fields = fields.push(crate::codes::picker(p, l, library, object.group.code(), object.code.as_deref(), ObjectMessage::Coded));
        // what a delivery asks of what stands in or closes an opening (BIM basis ILS)
        if !object.delivery_properties().is_empty() {
            let coded = ObjectType { delivery: Default::default(), ..object.clone() };
            fields = fields.push(crate::buildups::delivery_controls(p, l, None, coded.is_external(), &object.delivery, object.missing(), false, ObjectMessage::Bearing, ObjectMessage::External, ObjectMessage::FireRating));
        }
        fields = fields.push(material_picker(p, l, library, object.material.as_deref(), ObjectMessage::Made));
        let (class, _, predefined) = object.ifc();
        fields = fields.push(input(Field::Predefined, l.text("IFC-type", "IFC predefined type").to_string()));
        let act = |label: &'static str, message: ObjectMessage| button(text(label).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(message);
        let mut properties: Column<'_, ObjectMessage> = column![text(l.text("Eigenschappen", "Properties")).size(11).color(p.text_secondary)].spacing(4);
        for at in 0..object.properties.len() {
            let cell = |of: Field, hint: &'static str| -> Element<'a, ObjectMessage> {
                let value = view.draft.as_ref().filter(|(field, _)| *field == of).map_or_else(|| shown(object, of), |(_, typed)| typed.clone());
                a11y::named(text_input(hint, &value).on_input(move |typed| ObjectMessage::Typed(of, typed)).size(12).padding([2, 6]), Aria::TextField, hint).into()
            };
            let remove = a11y::named(button(text("×").size(12).color(p.text_secondary)).padding([2, 6]).style(move |_, s| p.row_button(s)).on_press(ObjectMessage::RemoveProperty(at)), Aria::Button, l.text("Eigenschap verwijderen", "Remove property"));
            properties = properties.push(row![cell(Field::Property(at), l.text("naam", "name")), cell(Field::Value(at), l.text("waarde", "value")), remove].spacing(4).align_y(Center));
        }
        properties = properties.push(row![act(l.text("+ Eigenschap", "+ Property"), ObjectMessage::AddProperty), Space::new().width(Fill)]);
        let mut connectors: Column<'_, ObjectMessage> = Column::new().spacing(4);
        if connects(object.group) {
            connectors = connectors.push(text(l.text("Aansluitingen", "Connectors")).size(11).color(p.text_secondary));
            if object.connectors.is_empty() {
                let usual = l.text("Geen eigen aansluitingen: die van het soort waarvoor het object geplaatst wordt.", "No connectors of its own: those of the kind of thing it is placed as.");
                connectors = connectors.push(text(usual).size(11).color(p.text_muted).wrapping(Wrapping::Word));
            }
            let faults = bim_core::connector_check::faults(object.size, &object.connectors);
            for (at, c) in object.connectors.iter().enumerate() {
                let side = l.text("Zijde", "Side");
                let sides = pick_list(Side::ALL.map(|side| Named(side, side_name(side, l))), Some(Named(c.side, side_name(c.side, l))), move |side: Named<Side>| ObjectMessage::ConnectorSide(at, side.0)).text_size(12).padding([2, 6]).width(Fill);
                let remove = a11y::named(button(text("×").size(12).color(p.text_secondary)).padding([2, 6]).style(move |_, s| p.row_button(s)).on_press(ObjectMessage::RemoveConnector(at)), Aria::Button, l.text("Aansluiting verwijderen", "Remove connector"));
                connectors = connectors.push(row![container(field(p, format!("{} · {side}", at + 1), a11y::named(sides, Aria::ComboBox, side))).width(Fill), remove].spacing(4).align_y(Center));
                let kind = l.text("Voor", "Takes");
                let kinds = pick_list(TypeConnector::ROLES.map(|role| Named(role, run_name(role, l))), Some(Named(c.role, run_name(c.role, l))), move |role: Named<LinearRole>| ObjectMessage::ConnectorRole(at, role.0)).text_size(12).padding([2, 6]).width(Fill);
                connectors = connectors.push(field(p, kind.to_string(), a11y::named(kinds, Aria::ComboBox, kind)));
                let of = l.text("Dienst", "Service");
                let none = Named(None, l.text("van het object", "of the object"));
                let services: Vec<Named<Option<bim_core::Service>>> =
                    std::iter::once(none).chain(bim_core::Service::ALL.into_iter().filter(|s| s.role() == bim_core::LinearRole::of_library(c.role)).map(|s| Named(Some(s), service_label(s, l)))).collect();
                let service = c.service.as_deref().and_then(bim_core::Service::of_key);
                let now = services.iter().find(|s| s.0 == service).copied();
                let services = pick_list(services, now, move |service: Named<Option<bim_core::Service>>| ObjectMessage::ConnectorService(at, service.0)).text_size(12).padding([2, 6]).width(Fill);
                connectors = connectors.push(field(p, of.to_string(), a11y::named(services, Aria::ComboBox, of)));
                let across = match c.side {
                    Side::Left | Side::Right => l.text("Naar achter uit midden (mm)", "To the back from the middle (mm)"),
                    _ => l.text("Naar rechts uit midden (mm)", "To the right from the middle (mm)"),
                };
                let up = match c.side {
                    Side::Top | Side::Bottom => l.text("Naar achter uit midden (mm)", "To the back from the middle (mm)"),
                    _ => l.text("Boven onderkant (mm)", "Above the underside (mm)"),
                };
                for (k, label) in [across, up, l.text("Diameter (mm)", "Diameter (mm)")].into_iter().enumerate() {
                    connectors = connectors.push(input(Field::Connector(at, k), label.to_string()));
                }
                for (_, fault) in faults.iter().filter(|f| f.0 == at) {
                    connectors = connectors.push(openaec_ui::design::widgets::note(p.look, &fault_text(*fault, l)).color(p.accent));
                }
            }
            connectors = connectors.push(row![act(l.text("+ Aansluiting", "+ Connector"), ObjectMessage::AddConnector), Space::new().width(Fill)]);
        }
        let refused = view.refused.as_ref().map(|why| text(format!("{} ({why})", l.text("Niet overgenomen.", "Not taken."))).size(11).color(p.accent).wrapping(Wrapping::Word));
        let pane: Column<'_, ObjectMessage> = column![
            text(object.name(lang).to_string()).size(14).font(FONT_BOLD).color(p.text).wrapping(Wrapping::Word),
            text(format!("{} · {}", object.group.trade().name(lang), object.group.name(lang))).size(11).color(p.text_muted),
            text(format!("{class} · {predefined}")).size(11).color(p.text_muted),
            fields,
            properties,
            connectors,
            row![act(l.text("Kopiëren", "Copy"), ObjectMessage::Copy), act(l.text("Verwijderen", "Remove"), ObjectMessage::Remove), Space::new().width(Fill)].spacing(4),
        ]
        .push(refused)
        .push(use_note(p, l, &self.type_use(TypeRef::Object(&object.id)), &self.follow_refused, ObjectMessage::Follow))
        .spacing(8);
        let levels = crate::explorer_tab::object_levels(p, l, library, object);
        container(column![Element::from(pane).map(Message::Object), self.plan_component_rows(p, l, object), levels].spacing(8)).padding(8).into()
    }

    /// By what a floor plan, or an elevation from one side, draws the picked object: its geometry,
    /// or a 2D component found by its name, which a level of detail can have another in place of. Nothing for what has a symbol of
    /// its own.
    fn plan_component_rows(&self, p: Palette, l: Language, object: &ObjectType) -> Column<'static, Message> {
        use crate::app::drawings::components::{found, ComponentLook};
        use bim_library::component;
        use openaec_ui::design::widgets as w;
        // (the list is short: with more, a word more is typed)
        const LISTED: usize = 6;
        let mut rows: Column<'static, Message> = Column::new().spacing(4);
        if !connects(object.group) {
            return rows;
        }
        let lang = crate::explorer_tab::lang(l);
        let pictured = |id: Option<&str>| Message::Object(ObjectMessage::Pictured(id.map(str::to_string)));
        use bim_library::object::Face;
        rows = rows.push(w::note(p.look, l.text("Getekend als", "Drawn as")));
        let face = self.object_view.plan_face;
        let sides = [(None, l.text("Plattegrond", "Plan")), (Some(Face::Front), l.text("Voor", "Front")), (Some(Face::Side), l.text("Zijkant", "Side")), (Some(Face::Back), l.text("Achter", "Back"))].map(|(face, name)| (face, name.to_string()));
        rows = rows.push(w::choice_bar(p.look, w::ChoiceWeight::Setting, &sides, &[], 4, face, |face| Message::Object(ObjectMessage::PlanFace(face))));
        // (a level is chosen once there is one for every level)
        let every = object.component_set(face, None);
        let level = self.object_view.plan_level.filter(|_| every.is_some());
        if every.is_some() {
            use bim_library::detail::Detail;
            let choices: Vec<(Option<Detail>, String)> = std::iter::once((None, l.text("Elk niveau", "Every level").to_string())).chain(Detail::ALL.map(|d| (Some(d), d.name().to_string()))).collect();
            rows = rows.push(w::choice_bar(p.look, w::ChoiceWeight::Setting, &choices, &[], 4, level, |level| Message::Object(ObjectMessage::PlanLevel(level))));
        }
        let now = object.component_set(face, level);
        let drawn = now.or(every);
        if let Some((item, drawing)) = drawn.and_then(|id| Some((component::item(id)?, component::drawing(id)?))) {
            rows = rows.push(iced::widget::canvas::Canvas::new(ComponentLook::of(drawing, p.text)).width(Fill).height(90));
            rows = rows.push(w::body(p.look, item.component.name.as_str()));
        }
        let own = if level.is_some() { l.text("Zoals op elk niveau", "As at every level") } else { l.text("Eigen vorm", "Its own shape") };
        rows = rows.push(w::content_row(p.look, own, w::body(p.look, own), now.is_none(), now.is_some().then(|| pictured(None))));
        rows = rows.push(w::text_field(p.look, l.text("Zoek een component", "Find a component"), &self.component_find, Some(Message::ComponentFind), w::Density::Compact, None));
        if self.component_find.trim().is_empty() {
            return rows;
        }
        let all = found(&self.component_find, l);
        rows = rows.push(w::note(p.look, &match all.len() {
            0 => l.text("Geen component met deze woorden", "No component with these words").to_string(),
            n if n > LISTED => format!("{LISTED} / {n}"),
            n => n.to_string(),
        }));
        for item in all.into_iter().take(LISTED) {
            let id = item.component.id.as_str();
            let on = now == Some(id);
            let said = column![w::body(p.look, item.component.name.as_str()), w::note(p.look, item.series.title(lang))];
            rows = rows.push(w::content_row(p.look, &item.component.name, said, on, (!on).then(|| pictured(Some(id)))));
        }
        rows
    }

    /// The objects of `group` of the source shown as tiles: an object's size as its look, its
    /// name, and its level with its IFC class.
    fn object_tiles<'a>(&'a self, p: Palette, l: Language, library: &'a Library, group: ObjectGroup) -> Vec<Element<'a, Message>> {
        let lang = crate::explorer_tab::lang(l);
        library
            .object_types_of(group)
            .map(|object| {
                let look = container(text(size_text(object.size)).size(13).color(p.text)).width(Fill).align_x(Center);
                let mut about = format!("{} · {}", object.lod.name(), object.ifc().0);
                // (so that one with a wrong connector is seen among the others)
                if !bim_core::connector_check::faults(object.size, &object.connectors).is_empty() {
                    about = format!("{about} · {}", l.text("aansluiting klopt niet", "a connector is wrong"));
                }
                let on = self.object_view.picked.as_deref() == Some(object.id.as_str());
                crate::tile(p, look.into(), object.name(lang).to_string(), about, on, Some(Message::Object(ObjectMessage::Pick(object.id.clone()))))
            })
            .collect()
    }

    /// Every type of the source shown at `lod` as tiles: its name, and the kind of thing it is.
    fn lod_tiles<'a>(&'a self, p: Palette, l: Language, library: &'a Library, lod: Lod) -> Vec<Element<'a, Message>> {
        let lang = crate::explorer_tab::lang(l);
        at_level(library, lod, lang, l)
            .into_iter()
            .map(|(name, kind, category)| {
                let look = container(text(lod.number().to_string()).size(22).color(p.text_secondary)).width(Fill).align_x(Center);
                crate::tile(p, look.into(), name, kind.to_string(), false, Some(Message::Libraries(crate::LibrariesMessage::Category(category))))
            })
            .collect()
    }

    /// The right pane for the objects: the picked one of `library`, on `shelf`.
    fn object_pane<'a>(&'a self, p: Palette, l: Language, library: &'a Library, shelf: Shelf) -> Element<'a, Message> {
        let lang = crate::explorer_tab::lang(l);
        let Some(object) = self.object_view.picked.as_deref().and_then(|id| library.object_type(id)) else {
            let hint = l.text("Klik een object om te zien wat het is.", "Click an object to see what it is.");
            return container(text(hint).size(12).color(p.text_muted).wrapping(Wrapping::Word)).padding(8).into();
        };
        if shelf == Shelf::Project {
            return self.object_editor(p, l, object);
        }
        let line = |label: &'static str, value: String| row![text(label).size(12).color(p.text_secondary).width(iced::Length::FillPortion(2)), text(value).size(12).color(p.text).wrapping(Wrapping::WordOrGlyph).width(iced::Length::FillPortion(3))].spacing(8);
        let (class, _, predefined) = object.ifc();
        let (says_nl, says_en) = object.lod.says();
        let code = object.nlsfb();
        let mut pane: Column<'_, Message> = column![
            text(object.name(lang).to_string()).size(14).font(FONT_BOLD).color(p.text).wrapping(Wrapping::Word),
            text(format!("{} · {}", object.group.trade().name(lang), object.group.name(lang))).size(11).color(p.text_muted),
            line(l.text("Maat (b × d × h)", "Size (w × d × h)"), format!("{} mm", size_text(object.size))),
            line(l.text("Onderkant boven vloer", "Underside above floor"), format!("{} mm", bim_library::millimetres(object.base, Lang::En))),
            line("LOD", format!("{} · {}", object.lod.number(), l.text(says_nl, says_en))),
            line("IFC", format!("{class} · {predefined}")),
            line("NL-SfB", crate::codes::named(library, &code, lang)),
        ]
        .spacing(4);
        if let Some(material) = object.material.as_deref() {
            pane = pane.push(line(l.text("Materiaal", "Material"), library.material(material).map_or(material, |m| m.name(lang)).to_string()));
        }
        if let Some(flow) = object.most_flow {
            pane = pane.push(line(l.text("Hoogste debiet (m³/h)", "Highest flow (m³/h)"), flow.to_string()));
        }
        if let Some(pressure) = object.most_pressure {
            pane = pane.push(line(l.text("Hoogste druk (Pa)", "Highest pressure (Pa)"), pressure.to_string()));
        }
        for (key, value) in &object.properties {
            pane = pane.push(row![text(key.clone()).size(12).color(p.text_secondary).width(iced::Length::FillPortion(2)), text(value.clone()).size(12).color(p.text).width(iced::Length::FillPortion(3))].spacing(8));
        }
        for c in &object.connectors {
            pane = pane.push(line(l.text("Aansluiting", "Connector"), connector_text(c, l)));
        }
        let act = |label: &'static str, message: ObjectMessage| button(text(label).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(Message::Object(message));
        pane = pane.push(row![act(l.text("Naar het project", "Take into the project"), ObjectMessage::Take(shelf, object.id.clone())), Space::new().width(Fill)]);
        let refused = self.object_view.refused.as_ref().map(|why| text(format!("{} ({why})", l.text("Niet overgenomen.", "Not taken."))).size(11).color(p.accent).wrapping(Wrapping::Word));
        container(pane.push(refused).push(crate::explorer_tab::object_levels(p, l, library, object))).padding(8).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_type_of_a_library_is_at_one_level() {
        let app = App::default();
        let l = Language::English;
        let library = &app.library;
        let counts: Vec<usize> = Lod::ALL.iter().map(|lod| at_level(library, *lod, Lang::En, l).len()).collect();
        assert_eq!(counts.iter().sum::<usize>(), library.buildups.len() + library.linear_types.len() + library.system_types.len() + library.object_types.len() + library.connection_types.len() + library.service_types.len());
        assert_eq!(counts, bim_library::remote::levels(library));
        // the generic objects are LOD 200; a cavity wall is LOD 300; a system with its members LOD 350
        let at = |lod: Lod| at_level(library, lod, Lang::En, l);
        assert!(at(Lod::L200).iter().any(|(name, kind, _)| name == "luminaire" && *kind == "luminaires"));
        assert!(at(Lod::L300).iter().any(|(name, _, category)| name.starts_with("Brickwork-air cavity") && *category == Category::Planar(bim_library::Role::Wall)));
        assert!(!at(Lod::L350).is_empty());
        assert_eq!(app.lod_tiles(app.theme.palette(), l, library, Lod::L200).len(), counts[0]);
    }
}
