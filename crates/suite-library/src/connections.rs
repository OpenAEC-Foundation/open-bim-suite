//! Connections in the Library product, and a join's type from the library.
//!
//! **Connection types** (`bim_library::connection`) are shown by family: steel, timber, timber
//! frame, concrete, masonry, planar elements, finishes, services. A tile says a type's name
//! and its key; the right pane shows the picked one: what it stands between, its sizes, its
//! level of development, its NL-SfB code and its stable key. A type of another library is taken
//! into the project with a button. One of the project is copied (to make a type from an
//! existing one), removed, and its plate's sizes typed in millimetres: what is typed is taken
//! as soon as the type holds together, and until then stays in the field.
//!
//! **A join takes its type from the library.** The recipe of a connection type is the kernel's
//! own (`bim_core::ConnectionKind`): [`kind`] and [`recipe`] turn one into the other, and
//! [`type_of`] finds the type a join is of by what it does. The properties of a selected join
//! list the types of the project's library that stand between two members; picking one gives
//! the join that type's recipe. A line join of two planar elements also has properties beside its
//! kind (its edge finish): [`line_join`] makes the whole connection of such a recipe, and
//! [`line_recipe`] reads it back.
//!
//! The picker lists the favourites first, then the types last given to a join, and leaves only
//! what typed words find; the first of them are also buttons to give with a click, and the key JT
//! gives the last used.
//! The tiles of a family stand in the same order. The last used are kept on this machine, for
//! every project.
//!
//! A join of service runs lists the fittings ([`for_join`]) and every other join of members the
//! rest; a join of two walls, floors or roofs lists the line joins ([`for_planars`]).
//!
//! A type is shown as the kernel makes it, on a small example (`bim_core::picture`), here and
//! among the tiles. Until words are typed the picker lists only the types that fit what the
//! members are of, where that is known: a steel profile takes the types of steel.
//!
//! Not yet: the families the kernel has no recipe for (timber joints, masonry, precast, finishes).

use crate::{Category, Shelf};
use crate::ext::library::*;
use crate::app::{App, Message, FONT_BOLD};
use crate::theme::Palette;
use bim_core::join::{BasePlate, Bend, Cap, EndPlate, FinPlate, Tee, Transition};
use bim_core::ConnectionKind;
use bim_library::connection::{Between, ConnectionType, EdgeFinish, Family, Recipe};
use bim_library::items::apart;
use bim_library::joint::Material;
use bim_library::link::LinkKind;
use bim_library::{Lang, Library, LibraryError, Names};
use iced::widget::image::Handle;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::menu::pick_list;
use iced::widget::{button, column, container, row, text, text_input, Column, Space};
use iced::{Center, Element, Fill, Length};
use openaec_ui::design::a11y::{self, Role as Aria};
use openaec_ui::Language;

/// How many pixels wide the picture of a type is made.
const PICTURE: u32 = 96;

/// The picture of type `t` as the kernel makes it, made once for each recipe; none where it
/// cannot be made.
pub fn picture(t: &ConnectionType) -> Option<Handle> {
    static MADE: LazyLock<Mutex<HashMap<String, Option<Handle>>>> = LazyLock::new(Mutex::default);
    let of = match t.family {
        Family::Timber | Family::TimberFrame | Family::Finish => Material::Timber,
        Family::Concrete | Family::Masonry => Material::Precast,
        Family::Steel | Family::Planar | Family::Services => Material::Steel,
    };
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    // (sizes that are typed make a picture each)
    if made.len() > 500 {
        made.clear();
    }
    made.entry(format!("{of:?} {:?}", t.recipe))
        .or_insert_with(|| {
            let pixels = bim_core::picture::connection(&kind(&t.recipe), line(&t.recipe), of, PICTURE as usize).ok()??;
            Some(Handle::from_rgba(PICTURE, PICTURE, pixels))
        })
        .clone()
}

/// The picture of type `t` on a light ground, `side` wide.
pub(crate) fn shown<'a, M: 'a>(t: &ConnectionType, side: f32) -> Element<'a, M> {
    let ground = |_: &iced::Theme| container::Style { background: Some(iced::Color::from_rgb8(0xf4, 0xf5, 0xf7).into()), border: iced::Border { radius: 4.0.into(), ..Default::default() }, ..Default::default() };
    match picture(t) {
        Some(handle) => container(iced::widget::image(handle).width(side).height(side)).style(ground).into(),
        None => Space::new().width(side).height(side).into(),
    }
}

/// What the kernel makes of a recipe.
pub fn kind(recipe: &Recipe) -> ConnectionKind {
    match *recipe {
        Recipe::Butt => ConnectionKind::Butt,
        Recipe::Mitre => ConnectionKind::Mitre,
        Recipe::Cut => ConnectionKind::Cut,
        Recipe::ButtToProfile => ConnectionKind::ButtToProfile,
        Recipe::EndPlate { thickness, margin, bolt, hole, rows, follows_profile } => ConnectionKind::EndPlate(EndPlate { thickness, margin, bolt, hole, rows, follows_profile, weld: EndPlate::default().weld }),
        Recipe::FinPlate { thickness, gap, edge, bolt, hole, rows } => ConnectionKind::FinPlate(FinPlate { thickness, gap, edge, bolt, hole, rows, weld: FinPlate::default().weld }),
        Recipe::Splice { thickness, margin, bolt, hole, rows } => ConnectionKind::Splice(EndPlate { thickness, margin, bolt, hole, rows, follows_profile: false, weld: EndPlate::default().weld }),
        Recipe::BasePlate { thickness, margin, grout, bolt, hole, length } => ConnectionKind::BasePlate(BasePlate { thickness, margin, grout, bolt, hole, length, weld: BasePlate::default().weld }),
        Recipe::Bend { radius, role } => ConnectionKind::Bend(Bend { radius, ..Bend::of(bim_core::LinearRole::of_library(role)) }),
        Recipe::Tee { length, role } => ConnectionKind::Tee(Tee { length, ..Tee::of(bim_core::LinearRole::of_library(role)) }),
        Recipe::Transition { length, role } => ConnectionKind::Transition(Transition { length, ..Transition::of(bim_core::LinearRole::of_library(role)) }),
        // (a type says nothing of which end it closes: a cap stays on the end it is on)
        Recipe::Cap { length, role } => ConnectionKind::Cap(Cap { length, ..Cap::of(bim_core::LinearRole::of_library(role)) }),
        // (a type of the library says nothing of welds: its plate is welded as the kernel's own)
        // a line join: square is the butt (its first runs through), the others the mitre with their
        // finish set (see [`line`])
        Recipe::LineJoin { finish: EdgeFinish::Square, .. } => ConnectionKind::Butt,
        Recipe::LineJoin { .. } => ConnectionKind::Mitre,
    }
}

/// The recipe of what a join does; none for two elements kept apart, which is no connection.
pub fn recipe(kind: &ConnectionKind) -> Option<Recipe> {
    Some(match *kind {
        ConnectionKind::Butt => Recipe::Butt,
        ConnectionKind::Mitre => Recipe::Mitre,
        ConnectionKind::Cut => Recipe::Cut,
        ConnectionKind::ButtToProfile => Recipe::ButtToProfile,
        ConnectionKind::EndPlate(EndPlate { thickness, margin, bolt, hole, rows, follows_profile, .. }) => Recipe::EndPlate { thickness, margin, bolt, hole, rows, follows_profile },
        ConnectionKind::FinPlate(FinPlate { thickness, gap, edge, bolt, hole, rows, .. }) => Recipe::FinPlate { thickness, gap, edge, bolt, hole, rows },
        ConnectionKind::Splice(EndPlate { thickness, margin, bolt, hole, rows, .. }) => Recipe::Splice { thickness, margin, bolt, hole, rows },
        ConnectionKind::BasePlate(BasePlate { thickness, margin, grout, bolt, hole, length, .. }) => Recipe::BasePlate { thickness, margin, grout, bolt, hole, length },
        ConnectionKind::Bend(Bend { radius, role, .. }) => Recipe::Bend { radius, role: role.library_role()? },
        ConnectionKind::Tee(Tee { length, role, .. }) => Recipe::Tee { length, role: role.library_role()? },
        ConnectionKind::Transition(Transition { length, role, .. }) => Recipe::Transition { length, role: role.library_role()? },
        ConnectionKind::Cap(Cap { length, role, .. }) => Recipe::Cap { length, role: role.library_role()? },
        // (the library has no gusset plates yet: one keeps the sizes it was made with; a connector
        // is of the catalogue, see `bim_library::joint`)
        ConnectionKind::Apart | ConnectionKind::Gusset(_) | ConnectionKind::Joint(_) => return None,
    })
}

/// The line join properties of a recipe: its edge finish, bevel distance and gap, for a line join
/// of planar elements; plain for every other.
pub fn line(recipe: &Recipe) -> bim_core::LineJoin {
    let Recipe::LineJoin { finish, bevel, gap } = *recipe else { return bim_core::LineJoin::default() };
    let finish = match finish {
        EdgeFinish::Square => bim_core::EdgeFinish::Square,
        EdgeFinish::Mitre => bim_core::EdgeFinish::Mitre,
        EdgeFinish::Bevel => bim_core::EdgeFinish::Bevel,
        EdgeFinish::Lap => bim_core::EdgeFinish::Lap,
    };
    bim_core::LineJoin { finish: Some(finish), bevel, gap, ..Default::default() }
}

/// The recipe of a join of two planar elements: a line join with the finish it is made with, and
/// the bevel distance and the gap it sets.
pub fn line_recipe(c: &bim_core::ConnectionDef) -> Recipe {
    let finish = match c.finish() {
        bim_core::EdgeFinish::Square => EdgeFinish::Square,
        bim_core::EdgeFinish::Mitre => EdgeFinish::Mitre,
        bim_core::EdgeFinish::Bevel => EdgeFinish::Bevel,
        bim_core::EdgeFinish::Lap => EdgeFinish::Lap,
    };
    Recipe::LineJoin { finish, bevel: c.line.bevel, gap: c.line.gap }
}

/// The connection a join of two planar elements gets from `recipe`: its kind and its line join
/// properties, between `primary` (which runs through where it is square) and `secondary`.
pub fn line_join(recipe: &Recipe, primary: bim_core::ElementId, secondary: bim_core::ElementId) -> bim_core::ConnectionDef {
    bim_core::ConnectionDef { line: line(recipe), ..bim_core::ConnectionDef::new(kind(recipe), primary, secondary) }
}

/// The types of `library` that stand between two planar elements: what a line join can be.
pub fn for_planars(library: &Library) -> impl Iterator<Item = &ConnectionType> {
    library.connection_types.iter().filter(|t| t.between == Between::Planars)
}

/// The types of `library` that stand between two members: what a join of two members can be.
pub fn for_members(library: &Library) -> impl Iterator<Item = &ConnectionType> {
    library.connection_types.iter().filter(|t| t.between == Between::Members)
}

/// The types of `library` a join that does `now` can be of: the caps for a cap, which has one
/// member; the other fittings for a join that is one (a bend, a tee or a transition between
/// service runs), the others for every other join of two members.
pub fn for_join<'a>(library: &'a Library, now: &ConnectionKind) -> impl Iterator<Item = &'a ConnectionType> {
    let cap = |meeting: Option<bim_library::meeting::Meeting>| meeting == Some(bim_library::meeting::Meeting::Cap);
    let (fitting, capped) = (now.is_fitting(), cap(now.meeting()));
    for_members(library).filter(move |t| t.recipe.is_fitting() == fitting && cap(t.recipe.meeting()) == capped)
}



/// The type of `library` a join that does `kind` is of: the first between two members with
/// that recipe, sizes and all.
pub fn type_of<'a>(library: &'a Library, kind: &ConnectionKind) -> Option<&'a ConnectionType> {
    let recipe = recipe(kind)?;
    for_members(library).find(|t| t.recipe == recipe)
}

/// The type of `library` a join of two planar elements is of: the first between two planar
/// elements with its finish and its gap, and with its bevel distance where it is bevelled; else
/// the first of those that say nothing of a gap.
pub fn line_type_of<'a>(library: &'a Library, c: &bim_core::ConnectionDef) -> Option<&'a ConnectionType> {
    if c.kind == ConnectionKind::Apart {
        return None;
    }
    let now = line(&line_recipe(c));
    let with = |gap: Option<f64>| {
        for_planars(library).find(|t| {
            let of = line(&t.recipe);
            of.finish == now.finish && of.gap == gap && (of.finish != Some(bim_core::EdgeFinish::Bevel) || of.bevel == now.bevel)
        })
    };
    with(now.gap).or_else(|| with(None))
}

pub use crate::app::kinds::library::connections::Field;

pub use crate::app::kinds::library::connections::ConnectionMessage;

pub use crate::app::kinds::library::connections::ConnectionView;

/// A type of `from` taken into `library`, with the material its parts are of; its key. A type
/// the library has is not taken twice.
pub fn take(library: &mut Library, from: &Library, id: &str) -> Result<String, LibraryError> {
    let connection = from.connection_type(id).ok_or(LibraryError::NoKey)?.clone();
    library.bring_materials_of(from, LinkKind::Connection, id)?;
    library.add_connection_type(connection)?;
    library.take_aspects(from, &LinkKind::Connection.path(id), &LinkKind::Connection.path(id));
    Ok(id.to_string())
}

/// A copy of type `id` beside it, under the first free key of the project's own
/// ("project.connection.1", and on), a name of its own told apart; its key.
pub fn copy(library: &mut Library, id: &str) -> Result<String, LibraryError> {
    let at = library.connection_types.iter().position(|c| c.id == id).ok_or(LibraryError::NoKey)?;
    let mut connection = library.connection_types[at].clone();
    connection.id = (1..).map(|n| format!("project.connection.{n}")).find(|key| library.connection_type(key).is_none()).expect("a free key");
    // (one named by the rule is told apart by its sizes, once they are changed)
    connection.names = connection.names.map(|names| apart(&names, library.connection_types.iter().filter_map(|c| c.names.as_ref())));
    let key = connection.id.clone();
    library.connection_types.insert(at + 1, connection);
    library.copy_aspects(&LinkKind::Connection.path(id), &LinkKind::Connection.path(&key));
    Ok(key)
}

/// What is typed into `field` put on `recipe`: millimetres, or a count of bolts; false when it
/// is no number or the recipe has no such size.
fn put(recipe: &mut Recipe, field: Field, typed: &str) -> bool {
    // a bend's radius is a multiple of the profile's size, typed as a number
    if let (Recipe::Bend { radius, .. }, Field::Radius) = (&mut *recipe, field) {
        return crate::document::typed_number(typed).map(|v| *radius = v).is_some();
    }
    let metres = crate::document::typed_number(typed).map(|mm| mm / 1000.0);
    // a line join may leave its sizes unsaid
    if let (Recipe::LineJoin { bevel: size, .. }, Field::Bevel) | (Recipe::LineJoin { gap: size, .. }, Field::Gap) = (&mut *recipe, field) {
        let said = metres.is_some() || typed.trim().is_empty();
        if said {
            *size = metres;
        }
        return said;
    }
    let count = typed.trim().parse::<u32>().ok();
    let (size, rows): (Option<&mut f64>, Option<&mut u32>) = match (recipe, field) {
        (Recipe::EndPlate { thickness, .. } | Recipe::FinPlate { thickness, .. } | Recipe::Splice { thickness, .. } | Recipe::BasePlate { thickness, .. }, Field::Thickness) => (Some(thickness), None),
        (Recipe::EndPlate { margin, .. } | Recipe::Splice { margin, .. } | Recipe::BasePlate { margin, .. }, Field::Margin) => (Some(margin), None),
        (Recipe::FinPlate { edge, .. }, Field::Margin) => (Some(edge), None),
        (Recipe::FinPlate { gap, .. }, Field::Gap) => (Some(gap), None),
        (Recipe::BasePlate { grout, .. }, Field::Grout) => (Some(grout), None),
        (Recipe::BasePlate { length, .. }, Field::Length) => (Some(length), None),
        (Recipe::Tee { length, .. } | Recipe::Transition { length, .. } | Recipe::Cap { length, .. }, Field::Length) => (Some(length), None),
        (Recipe::EndPlate { bolt, .. } | Recipe::FinPlate { bolt, .. } | Recipe::Splice { bolt, .. } | Recipe::BasePlate { bolt, .. }, Field::Bolt) => (Some(bolt), None),
        (Recipe::EndPlate { hole, .. } | Recipe::FinPlate { hole, .. } | Recipe::Splice { hole, .. } | Recipe::BasePlate { hole, .. }, Field::Hole) => (Some(hole), None),
        (Recipe::EndPlate { rows, .. } | Recipe::FinPlate { rows, .. } | Recipe::Splice { rows, .. }, Field::Rows) => (None, Some(rows)),
        _ => return false,
    };
    match (size, metres, rows, count) {
        (Some(size), Some(value), ..) => *size = value,
        (_, _, Some(rows), Some(value)) => *rows = value,
        _ => return false,
    }
    true
}

/// What is typed as a joint's rotational stiffness (kNm/rad) put in `stiffness`; nothing typed
/// is not known. False when it is no number.
fn put_stiffness(stiffness: &mut Option<f64>, typed: &str) -> bool {
    let typed = typed.trim().replace(',', ".");
    if typed.is_empty() {
        *stiffness = None;
        return true;
    }
    typed.parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| *stiffness = Some(v)).is_some()
}

/// The sizes of `recipe` to type into, each with its label and what it shows.
fn fields(recipe: &Recipe, l: Language) -> Vec<(Field, &'static str, String)> {
    let mm = |v: f64| bim_library::millimetres(v, Lang::En);
    match *recipe {
        Recipe::Butt | Recipe::Mitre | Recipe::Cut | Recipe::ButtToProfile => Vec::new(),
        Recipe::LineJoin { finish, bevel, gap } => {
            let size = |v: Option<f64>| v.map_or(String::new(), mm);
            let bevel = (finish == EdgeFinish::Bevel).then(|| (Field::Bevel, l.text("Afschuining (mm)", "Bevel (mm)"), size(bevel)));
            bevel.into_iter().chain([(Field::Gap, l.text("Tussenruimte (mm)", "Gap (mm)"), size(gap))]).collect()
        }
        Recipe::Splice { thickness, margin, bolt, hole, rows } => vec![
            (Field::Thickness, l.text("Plaatdikte (mm)", "Plate thickness (mm)"), mm(thickness)),
            (Field::Margin, l.text("Plaat buiten het profiel (mm)", "Plate past the profile (mm)"), mm(margin)),
            (Field::Bolt, l.text("Bout (mm)", "Bolt (mm)"), mm(bolt)),
            (Field::Hole, l.text("Gat (mm)", "Hole (mm)"), mm(hole)),
            (Field::Rows, l.text("Bouten per rij", "Bolts per row"), rows.to_string()),
        ],
        Recipe::BasePlate { thickness, margin, grout, bolt, hole, length } => vec![
            (Field::Thickness, l.text("Plaatdikte (mm)", "Plate thickness (mm)"), mm(thickness)),
            (Field::Margin, l.text("Plaat buiten het profiel (mm)", "Plate past the profile (mm)"), mm(margin)),
            (Field::Grout, l.text("Mortellaag (mm)", "Grout (mm)"), mm(grout)),
            (Field::Bolt, l.text("Anker (mm)", "Anchor (mm)"), mm(bolt)),
            (Field::Hole, l.text("Gat (mm)", "Hole (mm)"), mm(hole)),
            (Field::Length, l.text("Ankerlengte (mm)", "Anchor length (mm)"), mm(length)),
        ],
        Recipe::Tee { length, .. } => vec![(Field::Length, l.text("Aftak (mm)", "Branch (mm)"), mm(length))],
        Recipe::Transition { length, .. } | Recipe::Cap { length, .. } => vec![(Field::Length, l.text("Lengte (mm)", "Length (mm)"), mm(length))],
        Recipe::Bend { radius, .. } => vec![(Field::Radius, l.text("Straal (× profiel)", "Radius (× profile)"), radius.to_string())],
        Recipe::EndPlate { thickness, margin, bolt, hole, rows, .. } => vec![
            (Field::Thickness, l.text("Plaatdikte (mm)", "Plate thickness (mm)"), mm(thickness)),
            (Field::Margin, l.text("Plaat buiten het profiel (mm)", "Plate past the profile (mm)"), mm(margin)),
            (Field::Bolt, l.text("Bout (mm)", "Bolt (mm)"), mm(bolt)),
            (Field::Hole, l.text("Gat (mm)", "Hole (mm)"), mm(hole)),
            (Field::Rows, l.text("Bouten per rij", "Bolts per row"), rows.to_string()),
        ],
        Recipe::FinPlate { thickness, gap, edge, bolt, hole, rows } => vec![
            (Field::Thickness, l.text("Plaatdikte (mm)", "Plate thickness (mm)"), mm(thickness)),
            (Field::Gap, l.text("Ruimte tot het vlak (mm)", "Gap to the face (mm)"), mm(gap)),
            (Field::Margin, l.text("Randafstand (mm)", "Edge distance (mm)"), mm(edge)),
            (Field::Bolt, l.text("Bout (mm)", "Bolt (mm)"), mm(bolt)),
            (Field::Hole, l.text("Gat (mm)", "Hole (mm)"), mm(hole)),
            (Field::Rows, l.text("Aantal bouten", "Number of bolts"), rows.to_string()),
        ],
    }
}

/// A type to pick for a join: its key and its name.
#[derive(Debug, Clone, PartialEq)]
struct Choice {
    id: String,
    name: String,
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

/// What stands before a type's name in a list: a star for a favourite, a turned arrow for one of
/// those last given to a join (`recent`).
fn mark(connection: &ConnectionType, recent: &[String]) -> &'static str {
    if connection.favourite {
        "★ "
    } else if recent.contains(&connection.id) {
        "↺ "
    } else {
        ""
    }
}

#[easy_ext::ext(ConnectionsExt)]
pub impl App {
    fn connection_update(&mut self, message: ConnectionMessage) {
        match message {
            ConnectionMessage::Pick(id) => self.show_connection(Some(id)),
            ConnectionMessage::Take(shelf, id) => {
                let from = self.shelf(shelf).clone();
                match take(&mut self.library, &from, &id) {
                    Ok(new) => {
                        self.note_taken(shelf, &id, &new);
                        let id = new;
                        let family = self.library.connection_type(&id).map(|c| c.family);
                        self.show_connection(Some(id));
                        if let Some(family) = family {
                            self.show_in_project(Category::Connections(family));
                        }
                    }
                    Err(why) => self.connection_view.refused = Some(why.to_string()),
                }
            }
            ConnectionMessage::Copy => {
                if let Some(id) = self.connection_view.picked.clone() {
                    match copy(&mut self.library, &id) {
                        Ok(key) => self.show_connection(Some(key)),
                        Err(why) => self.connection_view.refused = Some(why.to_string()),
                    }
                }
            }
            ConnectionMessage::Remove => {
                if let Some(id) = self.connection_view.picked.take() {
                    self.library.remove_type(LinkKind::Connection, &id);
                }
                self.show_connection(None);
            }
            ConnectionMessage::Favourite => {
                self.connection_change(|c| c.favourite = !c.favourite);
            }
            ConnectionMessage::Coded(code) => self.connection_change(|c| c.code = code),
            ConnectionMessage::Made(material) => self.connection_change(|c| c.material = material),
            ConnectionMessage::Find(typed) => self.connection_view.find = typed,
            ConnectionMessage::Typed(field, typed) => {
                let Some(at) = self.connection_view.picked.as_deref().and_then(|id| self.library.connection_types.iter().position(|c| c.id == id)) else { return };
                let mut changed = self.library.connection_types[at].clone();
                let took = match field {
                    Field::Name => {
                        changed.names = Some(typed.trim()).filter(|name| !name.is_empty()).map(Names::same);
                        true
                    }
                    Field::Stiffness => put_stiffness(&mut changed.stiffness, &typed),
                    _ => put(&mut changed.recipe, field, &typed),
                };
                let checked = changed.check();
                // what does not hold together yet stays in the field, the type as it was; so
                // does a space at the end of a name, which the type does not keep
                self.connection_view.refused = checked.as_ref().err().filter(|_| took).map(|why| why.to_string());
                if took && checked.is_ok() {
                    self.library.connection_types[at] = changed;
                    self.connection_view.draft = (field == Field::Name && typed.trim() != typed).then_some((field, typed));
                } else {
                    self.connection_view.draft = Some((field, typed));
                }
            }
        }
    }

    /// Makes `to` of the picked type of the project.
    fn connection_change(&mut self, to: impl FnOnce(&mut ConnectionType)) {
        if let Some(connection) = self.connection_view.picked.clone().and_then(|id| self.library.connection_types.iter_mut().find(|c| c.id == id)) {
            to(connection);
        }
    }

    /// The joins of the model with the recipe of type `t`: a join keeps the sizes it was given,
    /// not the type they are from.
    fn joins_like(&self, t: &ConnectionType) -> usize {
        let model = &self.modeller.model;
        let planar = |c: &bim_core::ConnectionDef| c.members().all(|id| model.get(id).is_some_and(|e| e.base() == bim_core::BaseKind::Planar));
        let like = |c: &bim_core::ConnectionDef| match (matches!(t.recipe, Recipe::LineJoin { .. }), planar(c)) {
            (true, true) => line_type_of(&self.library, c).is_some_and(|of| of.id == t.id),
            (false, false) => recipe(&c.kind) == Some(t.recipe) && c.stiffness == t.stiffness,
            _ => false,
        };
        model.iter().filter(|e| matches!(&e.shape, bim_core::Shape::Connection(c) if like(c))).count()
    }

    /// The pane shows type `id`, with nothing typed or refused yet. What was last given to a join
    /// and the words typed to find a type stay: they are of the picker of a join.
    fn show_connection(&mut self, id: Option<String>) {
        let (recent, find) = (std::mem::take(&mut self.connection_view.recent), std::mem::take(&mut self.connection_view.find));
        self.connection_view = ConnectionView { picked: id, recent, find, ..ConnectionView::default() };
    }

    /// The selected join takes the recipe of type `id` of the project's library (a cut stays a
    /// cut, and takes only a cut's type).
    fn set_join_type(&mut self, id: &str) {
        let Some(connection) = self.library.connection_type(id) else { return };
        self.set_join_recipe(kind(&connection.recipe), line(&connection.recipe), connection.stiffness);
        // the last used are listed first the next time
        let recent = &mut self.connection_view.recent;
        recent.retain(|used| used != id);
        recent.insert(0, id.to_string());
        recent.truncate(5);
        crate::app::kinds::library::connections::keep_recent(recent);
    }

    /// The connection types of `family` of the source shown as tiles: a picture of the type, its
    /// name and its key. The favourites come first, then those last given to a
    /// join, each with its mark.
    fn connection_tiles<'a>(&'a self, p: Palette, l: Language, library: &'a Library, family: Family) -> Vec<Element<'a, Message>> {
        let lang = crate::explorer_tab::lang(l);
        let recent = &self.connection_view.recent;
        bim_library::connection::pick_order(library.connection_types_of(family), recent)
            .into_iter()
            .map(|connection| {
                let look = container(shown(connection, crate::LOOK)).width(Fill).align_x(Center);
                let on = self.connection_view.picked.as_deref() == Some(connection.id.as_str());
                crate::tile(p, look.into(), format!("{}{}", mark(connection, recent), connection.name(lang)), connection.id.clone(), on, Some(Message::Connection(ConnectionMessage::Pick(connection.id.clone()))))
            })
            .collect()
    }

    /// The right pane for the connections: the picked one of `library`, on `shelf`.
    fn connection_pane<'a>(&'a self, p: Palette, l: Language, library: &'a Library, shelf: Shelf) -> Element<'a, Message> {
        let lang = crate::explorer_tab::lang(l);
        let view = &self.connection_view;
        let Some(connection) = view.picked.as_deref().and_then(|id| library.connection_type(id)) else {
            let hint = l.text("Klik een verbinding om te zien wat ze is.", "Click a connection to see what it is.");
            return container(text(hint).size(12).color(p.text_muted).wrapping(Wrapping::Word)).padding(8).into();
        };
        let line = |label: String, value: String| -> Element<'a, ConnectionMessage> { row![text(label).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2)), text(value).size(12).color(p.text).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(3))].spacing(8).into() };
        let (says_nl, says_en) = connection.lod().says();
        let mut pane: Column<'_, ConnectionMessage> = column![
            text(connection.name(lang)).size(14).font(FONT_BOLD).color(p.text).wrapping(Wrapping::Word),
            text(format!("{} · {}", connection.family.name(lang), connection.between.name(lang))).size(11).color(p.text_muted).wrapping(Wrapping::Word),
            line(l.text("Sleutel", "Key").to_string(), connection.id.clone()),
        ]
        .spacing(4);
        if shelf == Shelf::Project {
            // a joint with parts may be known to be semi-rigid
            let stiffness = connection.recipe.has_parts().then(|| (Field::Stiffness, l.text("Rotatiestijfheid (kNm/rad)", "Rotational stiffness (kNm/rad)"), connection.stiffness.map_or(String::new(), |k| k.to_string())));
            // (without a name of its own the field shows the rule's, which follows the sizes)
            let named = (Field::Name, l.text("Naam", "Name"), connection.names.as_ref().map_or(String::new(), |names| names.get(lang).to_string()));
            let by_rule = connection.recipe.name(lang);
            for (of, label, value) in std::iter::once(named).chain(fields(&connection.recipe, l)).chain(stiffness) {
                let value = view.draft.as_ref().filter(|(field, _)| *field == of).map_or(value, |(_, typed)| typed.clone());
                let hint = if of == Field::Name { by_rule.as_str() } else { "" };
                let input = a11y::named(text_input(hint, &value).on_input(move |typed| ConnectionMessage::Typed(of, typed)).size(12).padding([2, 6]), Aria::TextField, label);
                pane = pane.push(row![text(label).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2)), container(input).width(Length::FillPortion(3))].spacing(8).align_y(Center));
            }
        } else {
            for (label, value) in connection.recipe.sizes(lang) {
                pane = pane.push(line(label.to_string(), value));
            }
            if let Some(k) = connection.stiffness {
                pane = pane.push(line(l.text("Rotatiestijfheid", "Rotational stiffness").to_string(), format!("{k} kNm/rad")));
            }
        }
        pane = pane.push(line("LOD".to_string(), format!("{} · {}", connection.lod().number(), l.text(says_nl, says_en))));
        if shelf == Shelf::Project {
            pane = pane.push(crate::codes::picker(p, l, library, connection.family.code().unwrap_or_default(), connection.code.as_deref(), ConnectionMessage::Coded));
            if connection.recipe.has_parts() {
                pane = pane.push(crate::objects::material_picker(p, l, library, connection.material.as_deref(), ConnectionMessage::Made));
            }
            pane = pane.push(line(l.text("Verbindingen met deze maten in het model", "Joins of these sizes in the model").to_string(), self.joins_like(connection).to_string()));
        } else {
            if let Some(code) = connection.nlsfb() {
                pane = pane.push(line("NL-SfB".to_string(), crate::codes::named(library, &code, lang)));
            }
            if let Some(material) = connection.material.as_deref() {
                pane = pane.push(line(l.text("Materiaal", "Material").to_string(), library.material(material).map_or(material, |m| m.name(lang)).to_string()));
            }
        }
        if connection.recipe.has_parts() {
            pane = pane.push(text(l.text("De maten zijn een begin om te wijzigen, geen gecontroleerd constructief ontwerp.", "The sizes are a start to change, not a checked structural design.")).size(11).color(p.text_muted).wrapping(Wrapping::Word));
        }
        let act = |label: &'static str, message: ConnectionMessage| button(text(label).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(message);
        let actions = if shelf == Shelf::Project {
            row![act(if connection.favourite { l.text("★ Favoriet", "★ Favourite") } else { l.text("☆ Favoriet", "☆ Favourite") }, ConnectionMessage::Favourite), act(l.text("Kopiëren", "Copy"), ConnectionMessage::Copy), act(l.text("Verwijderen", "Remove"), ConnectionMessage::Remove), Space::new().width(Fill)]
        } else {
            row![act(l.text("Naar het project", "Take into the project"), ConnectionMessage::Take(shelf, connection.id.clone())), Space::new().width(Fill)]
        };
        pane = pane.push(actions.spacing(4));
        let refused = view.refused.as_ref().map(|why| text(format!("{} ({why})", l.text("Niet overgenomen.", "Not taken."))).size(11).color(p.accent).wrapping(Wrapping::Word));
        container(Element::from(pane.push(refused)).map(Message::Connection)).padding(8).into()
    }

    /// The family of the types that fit members `ids`, where that is known of what they are of:
    /// steel where one is a steel profile, else what all of them are.
    fn family_of_members(&self, ids: impl Iterator<Item = bim_core::ElementId>) -> Option<Family> {
        use bim_library::ProfileShape as P;
        let links = suite_app::app::type_follow::linear_links(&self.library);
        let of = |id: bim_core::ElementId| -> Option<Family> {
            let e = self.modeller.model.get(id)?;
            let bim_core::Shape::Linear(l) = &e.shape else { return None };
            let rolled = match &l.profile {
                bim_core::ProfileDef::Catalogue { shape, designation } => !matches!(shape, P::Rectangle { .. } | P::Circle { .. } | P::Ledge { .. }) || bim_library::profile::steel(designation).is_some(),
                bim_core::ProfileDef::ISection { .. } => true,
                _ => false,
            };
            if rolled {
                return Some(Family::Steel);
            }
            let link = suite_app::app::type_follow::link_of(&links, e);
            let material = link.and_then(|link| self.library.linear_type(&link.id)).map_or("", |t| t.material.as_str());
            let grade = e.grade.as_deref().unwrap_or("").trim();
            if material.contains("concrete") || grade.starts_with('C') && grade.contains('/') {
                Some(Family::Concrete)
            } else if ["timber", "wood", "spruce", "glulam"].iter().any(|word| material.contains(word)) || grade.starts_with("GL") {
                Some(Family::Timber)
            } else {
                None
            }
        };
        let all: Vec<Option<Family>> = ids.map(of).collect();
        if all.contains(&Some(Family::Steel)) {
            return Some(Family::Steel);
        }
        all.first().copied().flatten().filter(|family| all.iter().all(|of| *of == Some(*family)))
    }

    /// The line of a join's properties that picks its type: the types of the project's library
    /// between two members (or two planar elements, for a join of those), with the one the join
    /// is of now picked (none when its sizes are its own).
    fn join_type_picker_impl(&self, p: Palette, l: Language, now: &bim_core::ConnectionDef) -> Element<'static, Message> {
        let lang = crate::explorer_tab::lang(l);
        let view = &self.connection_view;
        let all = |is: fn(&bim_core::Element) -> bool| now.members().all(|id| self.modeller.model.get(id).is_some_and(is));
        let (types, of): (Vec<&ConnectionType>, _) = if all(|e| e.base() == bim_core::BaseKind::Planar) {
            // only walls are halved into each other
            let walls = all(|e| e.shape.is_wall());
            let lap = |t: &ConnectionType| matches!(t.recipe, Recipe::LineJoin { finish: EdgeFinish::Lap, .. });
            (for_planars(&self.library).filter(|t| walls || !lap(t)).collect(), line_type_of(&self.library, now))
        } else {
            let does = recipe(&now.kind);
            let of = for_members(&self.library).find(|t| Some(t.recipe) == does && t.stiffness == now.stiffness);
            // (what is typed is looked for among all of them)
            let fits = self.family_of_members(now.members()).filter(|_| view.find.trim().is_empty() && !now.kind.is_fitting());
            let kept = |t: &&ConnectionType| fits.is_none_or(|family| t.family == family) || of.is_some_and(|of| of.id == t.id);
            (for_join(&self.library, &now.kind).filter(kept).collect(), of)
        };
        // the favourites first, then the last used, then the others; only those the typed words find
        let listed: Vec<&ConnectionType> = bim_library::connection::pick_order(types.into_iter(), &view.recent).into_iter().filter(|t| bim_library::connection::found(t, &view.find, lang)).collect();
        let mark = |t: &ConnectionType| mark(t, &view.recent);
        let choices: Vec<Choice> = listed.iter().map(|t| Choice { id: t.id.clone(), name: format!("{}{} · {}", mark(t), t.family.name(lang), t.name(lang)) }).collect();
        let picked = choices.iter().find(|c| of.is_some_and(|t| t.id == c.id)).cloned();
        let label = l.text("Type uit de bibliotheek", "Type of the library");
        let find_label = l.text("Zoek een type", "Find a type");
        let find = a11y::named(text_input(find_label, &view.find).on_input(|typed| Message::Connection(ConnectionMessage::Find(typed))).size(12).padding([2, 6]), Aria::TextField, find_label);
        let pick = pick_list(choices, picked, |c: Choice| Message::JoinType(c.id)).placeholder(l.text("eigen maten", "sizes of its own")).text_size(12).padding([2, 6]).width(Fill);
        // the first of them in pictures, each given with one click
        let mut quick = iced::widget::Row::new().spacing(4);
        for t in listed.iter().take(9) {
            let on = of.is_some_and(|of| of.id == t.id);
            let name = text(format!("{}{}", mark(t), t.name(lang))).size(10).color(if on { p.text } else { p.text_secondary }).wrapping(Wrapping::WordOrGlyph);
            let one = column![container(shown::<Message>(t, 56.0)).width(Fill).align_x(Center), name].spacing(2).width(80);
            quick = quick.push(button(one).padding(4).style(move |_, s| if on { p.primary_button(s) } else { p.row_button(s) }).on_press(Message::JoinType(t.id.clone())));
        }
        column![text(label).size(11).color(p.text_secondary), find, a11y::named(pick, Aria::ComboBox, label), quick.wrap()].spacing(2).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recipe_is_what_the_kernel_makes_and_back() {
        let library = Library::starter();
        // every type of the catalogue is something the kernel makes, and reads back as it was
        for t in &library.connection_types {
            if t.between == Between::Planars {
                // a line join has its finish beside its kind
                let c = line_join(&t.recipe, bim_core::ElementId(1), bim_core::ElementId(2));
                assert_eq!((line_recipe(&c), line_type_of(&library, &c).map(|t| &t.id)), (t.recipe, Some(&t.id)));
                continue;
            }
            assert_eq!(recipe(&kind(&t.recipe)), Some(t.recipe), "{}", t.id);
        }
        // the kernel's own defaults are types of the catalogue, found by what they do
        assert_eq!(type_of(&library, &ConnectionKind::FinPlate(FinPlate::default())).map(|t| t.id.as_str()), Some("steel.fin-plate.m20-3"));
        assert_eq!(type_of(&library, &ConnectionKind::EndPlate(EndPlate::default())).map(|t| t.id.as_str()), Some("steel.end-plate.m20-2x2"));
        assert_eq!(type_of(&library, &ConnectionKind::Butt).map(|t| t.id.as_str()), Some("steel.butt"));
        // a butt that follows the profile is a type of its own, found by what it does
        assert_eq!(type_of(&library, &ConnectionKind::ButtToProfile).map(|t| t.id.as_str()), Some("steel.butt-to-profile"));
        assert_eq!(recipe(&ConnectionKind::ButtToProfile), Some(Recipe::ButtToProfile));
        assert_eq!(kind(&Recipe::ButtToProfile), ConnectionKind::ButtToProfile);
        // a plate of sizes no type has is of none; two elements kept apart are no connection
        assert!(type_of(&library, &ConnectionKind::FinPlate(FinPlate { thickness: 0.011, ..FinPlate::default() })).is_none());
        // an end plate on the web keeps that both ways; the catalogue has none, so it is of none
        let web = ConnectionKind::EndPlate(EndPlate { follows_profile: true, ..EndPlate::default() });
        assert_eq!(recipe(&web).map(|r| kind(&r)), Some(web));
        assert!(type_of(&library, &web).is_none());
        assert!(recipe(&ConnectionKind::Apart).is_none() && type_of(&library, &ConnectionKind::Apart).is_none());
        // a cut is no join of two members
        assert!(type_of(&library, &ConnectionKind::Cut).is_none() && for_members(&library).all(|t| t.recipe != Recipe::Cut));
        // the recipe, the connection and the join of one type say the same meeting
        for t in library.connection_types.iter().filter(|t| t.between != Between::Planars) {
            assert_eq!(t.recipe.meeting(), kind(&t.recipe).meeting(), "{}", t.id);
            let join = match kind(&t.recipe) {
                ConnectionKind::Butt => Some(bim_core::join::JoinKind::Butt),
                ConnectionKind::Mitre => Some(bim_core::join::JoinKind::Mitre),
                ConnectionKind::ButtToProfile => Some(bim_core::join::JoinKind::ButtToProfile),
                ConnectionKind::Bend(b) => Some(bim_core::join::JoinKind::Bend(b)),
                ConnectionKind::Tee(t) => Some(bim_core::join::JoinKind::Tee(t)),
                ConnectionKind::Transition(t) => Some(bim_core::join::JoinKind::Transition(t)),
                _ => None,
            };
            assert_eq!(join.and_then(|j| j.meeting()), t.recipe.meeting().filter(|_| join.is_some()), "{}", t.id);
        }
    }

    #[test]
    fn a_splice_a_base_plate_and_the_fittings_of_services_are_the_kernels_too() {
        use bim_core::join::{BasePlate, Bend, Tee, Transition};
        use bim_core::LinearRole as Run;
        let library = Library::starter();
        let id = |k: &ConnectionKind| type_of(&library, k).map(|t| t.id.clone());
        assert_eq!(id(&ConnectionKind::Splice(EndPlate::default())).as_deref(), Some("steel.splice.m20-2x2"));
        assert_eq!(id(&ConnectionKind::BasePlate(BasePlate::default())).as_deref(), Some("steel.base-plate.m24"));
        assert_eq!(id(&ConnectionKind::Bend(Bend::of(Run::Duct))).as_deref(), Some("services.bend.duct"));
        assert_eq!(id(&ConnectionKind::Tee(Tee::of(Run::Pipe))).as_deref(), Some("services.tee.pipe"));
        assert_eq!(id(&ConnectionKind::Transition(Transition::of(Run::CableTray))).as_deref(), Some("services.transition.cable-tray"));
        // a cap is of its type whichever end it closes, and is offered caps only
        let start = ConnectionKind::Cap(Cap { at_end: false, ..Cap::of(Run::Duct) });
        assert_eq!(id(&start).as_deref(), Some("services.cap.duct"));
        assert!(for_join(&library, &start).count() == 3 && for_join(&library, &start).all(|t| matches!(t.recipe, Recipe::Cap { .. })));

        // a splice that follows no profile, whatever its plate's flag: the kernel's splice has no use for it
        assert_eq!(recipe(&ConnectionKind::Splice(EndPlate::default())).map(|r| kind(&r)), Some(ConnectionKind::Splice(EndPlate::default())));
        // a join of service runs lists the fittings; a join of members lists none
        let of = |now: &ConnectionKind| for_join(&library, now).map(|t| t.id.clone()).collect::<Vec<_>>();
        let fittings = of(&ConnectionKind::Tee(Tee::of(Run::Duct)));
        assert_eq!(fittings.len(), 9);
        assert!(fittings.iter().all(|k| k.starts_with("services.")));
        let members = of(&ConnectionKind::Butt);
        assert!(members.iter().any(|k| k == "steel.splice.m20-2x2") && members.iter().all(|k| !k.starts_with("services.")));
    }

    #[test]
    fn the_sizes_of_the_new_recipes_are_typed() {
        use bim_library::profile::LinearRole as Run;
        // a bend's radius is a multiple of the profile, not millimetres
        let mut bend = Recipe::Bend { radius: 1.0, role: Run::Duct };
        assert!(put(&mut bend, Field::Radius, "1,5"));
        assert_eq!(bend, Recipe::Bend { radius: 1.5, role: Run::Duct });
        assert!(!put(&mut bend, Field::Radius, "wide") && !put(&mut bend, Field::Thickness, "12"));
        assert!(ConnectionType::new("x.bend", Family::Services, Between::Members, Recipe::Bend { radius: 0.4, role: Run::Duct }).check().is_err());
        // a base plate's grout and anchors, a tee's branch, a transition's length: in millimetres
        let mut base = Recipe::BasePlate { thickness: 0.02, margin: 0.08, grout: 0.03, bolt: 0.024, hole: 0.03, length: 0.4 };
        assert!(put(&mut base, Field::Grout, "40") && put(&mut base, Field::Length, "500"));
        assert!(matches!(base, Recipe::BasePlate { grout, length, .. } if (grout - 0.04).abs() < 1e-12 && (length - 0.5).abs() < 1e-12));
        let mut tee = Recipe::Tee { length: 0.1, role: Run::Pipe };
        assert!(put(&mut tee, Field::Length, "150") && !put(&mut tee, Field::Grout, "5"));
        assert!(matches!(tee, Recipe::Tee { length, .. } if (length - 0.15).abs() < 1e-12));
        // every type with a size has a field for it
        let l = Language::English;
        assert_eq!((fields(&bend, l).len(), fields(&base, l).len(), fields(&tee, l).len()), (1, 6, 1));
    }

    #[test]
    fn a_line_join_recipe_makes_the_connection_with_its_finish_and_back() {
        let (a, b) = (bim_core::ElementId(1), bim_core::ElementId(2));
        for finish in [EdgeFinish::Square, EdgeFinish::Mitre, EdgeFinish::Bevel] {
            let recipe = Recipe::LineJoin { finish, bevel: None, gap: None };
            let c = line_join(&recipe, a, b);
            assert_eq!((c.primary, c.secondary), (a, b));
            assert_eq!(line_recipe(&c), recipe, "{finish:?}");
        }
        // square is the butt, its first running through; the others are mitres with the finish set
        assert_eq!(line_join(&Recipe::LineJoin { finish: EdgeFinish::Square, bevel: None, gap: None }, a, b).kind, ConnectionKind::Butt);
        let bevel = line_join(&Recipe::LineJoin { finish: EdgeFinish::Bevel, bevel: None, gap: None }, a, b);
        assert_eq!((bevel.kind, bevel.finish()), (ConnectionKind::Mitre, bim_core::EdgeFinish::Bevel));
        // a plain butt or mitre between two walls reads as the line join it makes
        assert_eq!(line_recipe(&bim_core::ConnectionDef::new(ConnectionKind::Butt, a, b)), Recipe::LineJoin { finish: EdgeFinish::Square, bevel: None, gap: None });
        assert_eq!(line_recipe(&bim_core::ConnectionDef::new(ConnectionKind::Mitre, a, b)), Recipe::LineJoin { finish: EdgeFinish::Mitre, bevel: None, gap: None });
        // a bevel distance of its own goes with it, both ways
        let at = Recipe::LineJoin { finish: EdgeFinish::Bevel, bevel: Some(0.05), gap: None };
        let c = line_join(&at, a, b);
        assert_eq!((c.finish(), c.line.bevel), (bim_core::EdgeFinish::Bevel, Some(0.05)));
        assert_eq!(line_recipe(&c), at);
        // and so does a gap; left empty the type says nothing of it
        let mut apart = Recipe::LineJoin { finish: EdgeFinish::Square, bevel: None, gap: None };
        assert_eq!(fields(&apart, Language::English).iter().map(|(field, ..)| *field).collect::<Vec<_>>(), [Field::Gap]);
        assert!(put(&mut apart, Field::Gap, "10") && line_join(&apart, a, b).line.gap == Some(0.01));
        assert_eq!(line_recipe(&line_join(&apart, a, b)), apart);
        assert!(!put(&mut apart, Field::Gap, "wide") && put(&mut apart, Field::Gap, "") && line(&apart).gap.is_none());
        assert!(line(&Recipe::Butt).is_plain());
    }
}
