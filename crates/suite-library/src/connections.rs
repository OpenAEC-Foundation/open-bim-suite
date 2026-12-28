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
//! The joins of the model that are of a type follow it: a size that is changed here is changed in
//! each of them, in one step, as far as the kernel can make it (see `suite_app::app::joined`).
//!
//! The connectors of the catalogue (plates, brackets, tenons, corbels: `bim_library::joint`) are types
//! of the general library, each with every size it has. A project takes the ones it uses. They are picked
//! at the elements they join, from the list of connectors, not from a join's list of types.

use crate::{Category, Shelf};
use crate::ext::library::*;
use crate::app::{joined, App, Message, FONT_BOLD};
use crate::theme::Palette;
use crate::app::type_follow::{use_note, TypeRef};
use bim_library::connection::{ConnectionType, EdgeFinish, Family, Recipe};
use bim_library::items::apart;
use bim_library::joint::{Joint, Param, Unit};
use bim_library::link::LinkKind;
use bim_library::{Lang, Library, LibraryError, Names};
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::menu::pick_list;
use iced::widget::{button, column, container, row, text, text_input, Column, Space};
use iced::{Center, Element, Fill, Length};
use openaec_ui::design::a11y::{self, Role as Aria};
use openaec_ui::design::widgets::{self as w, Density as D};
use openaec_ui::Language;

pub use crate::app::type_picture::picture;

/// The picture of type `t` on a light ground, `side` wide.
pub(crate) fn shown<'a, M: 'a>(t: &ConnectionType, side: f32) -> Element<'a, M> {
    let ground = |_: &iced::Theme| container::Style { background: Some(iced::Color::from_rgb8(0xf4, 0xf5, 0xf7).into()), border: iced::Border { radius: 4.0.into(), ..Default::default() }, ..Default::default() };
    match picture(t) {
        Some(handle) => container(iced::widget::image(handle).width(side).height(side)).style(ground).into(),
        None => Space::new().width(side).height(side).into(),
    }
}

pub use crate::app::joined::{for_join, for_members, for_planars, kind, line, line_join, line_recipe, line_type_of, recipe, type_of};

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
    connection.id = bim_library::first_free(1, |n| format!("project.connection.{n}"), |key| library.connection_type(key).is_some());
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
    if let (Recipe::Joint(j), Field::Size(p)) = (&mut *recipe, field) {
        let Some(value) = crate::document::typed_number(typed) else { return false };
        if matches!(p.unit(), Unit::Count | Unit::Choice) && value.fract() != 0.0 {
            return false;
        }
        // (one that cannot be is put on it as it is: the type says why it does not hold together)
        *j = j.typed(p, value).unwrap_or_else(|| j.with(p, if p.unit() == Unit::Length { value / 1000.0 } else { value }));
        return true;
    }
    // a bend's radius is a multiple of the profile's size, typed as a number
    if let (Recipe::Bend { radius, .. }, Field::Radius) = (&mut *recipe, field) {
        return crate::document::typed_number(typed).map(|v| *radius = v).is_some();
    }
    let metres = crate::document::typed_number(typed).map(|mm| mm / 1000.0);
    // a line join may leave its sizes unsaid
    if let (Recipe::LineJoin { bevel: size, .. }, Field::Bevel) | (Recipe::LineJoin { gap: size, .. }, Field::Gap) | (Recipe::LineJoin { rebate: size, .. }, Field::Rebate) = (&mut *recipe, field) {
        let said = metres.is_some() || typed.trim().is_empty();
        if said {
            *size = metres;
        }
        return said;
    }
    // a profile along the edge: as high as it is wide until its height is typed, and none without a size
    if let (Recipe::LineJoin { post, .. }, Field::Post(k @ (0 | 1))) = (&mut *recipe, field) {
        match (metres, post.as_mut()) {
            (Some(v), Some(sides)) => sides[k] = v,
            (Some(v), None) => *post = Some([v, v]),
            (None, _) if typed.trim().is_empty() => *post = None,
            (None, _) => return false,
        }
        return true;
    }
    let count = typed.trim().parse::<u32>().ok();
    let (size, rows): (Option<&mut f64>, Option<&mut u32>) = match (recipe, field) {
        (Recipe::EndPlate { thickness, .. } | Recipe::FinPlate { thickness, .. } | Recipe::Splice { thickness, .. } | Recipe::BasePlate { thickness, .. }, Field::Thickness) => (Some(thickness), None),
        (Recipe::EndPlate { margin, .. } | Recipe::Splice { margin, .. } | Recipe::BasePlate { margin, .. }, Field::Margin) => (Some(margin), None),
        (Recipe::FinPlate { edge, .. }, Field::Margin) => (Some(edge), None),
        (Recipe::FinPlate { gap, .. }, Field::Gap) => (Some(gap), None),
        (Recipe::BasePlate { grout, .. }, Field::Grout) => (Some(grout), None),
        (Recipe::BasePlate { length, .. }, Field::Length) => (Some(length), None),
        (Recipe::Tee { length, .. } | Recipe::Transition { length, .. } | Recipe::Cap { length, .. } | Recipe::Coupling { length, .. }, Field::Length) => (Some(length), None),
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

/// What is typed as a figure that may be known (a joint's rotational stiffness in kNm/rad, a
/// fitting's loss factor) put in `figure`; nothing typed is not known. False when it is no number.
fn put_known(figure: &mut Option<f64>, typed: &str) -> bool {
    if typed.trim().is_empty() {
        *figure = None;
        return true;
    }
    crate::document::typed_number(typed).map(|v| *figure = Some(v)).is_some()
}

/// What is known of the fitting of a service `connection` is of, beside its sizes: what it loses
/// and the number it is ordered by, each with its label and what it says now.
fn of_fitting(connection: &ConnectionType, l: Language) -> Vec<(Field, &'static str, String)> {
    let factor = connection.recipe.loses().then(|| (Field::LossFactor, l.text("Weerstandsgetal ζ", "Loss factor ζ"), connection.loss_factor.map_or(String::new(), |v| v.to_string())));
    let article = connection.recipe.is_fitting().then(|| (Field::Article, l.text("Artikelnummer", "Article number"), connection.article.clone().unwrap_or_default()));
    factor.into_iter().chain(article).collect()
}

/// The sizes of `recipe` to type into, each with its label and what it shows.
fn fields(recipe: &Recipe, l: Language) -> Vec<(Field, &'static str, String)> {
    let mm = |v: f64| bim_library::millimetres(v, Lang::En);
    match *recipe {
        Recipe::Butt | Recipe::Mitre | Recipe::Cut | Recipe::ButtToProfile | Recipe::Steps => Vec::new(),
        // (what is ticked or picked is no field: see [`size_row`])
        Recipe::Joint(_) => Vec::new(),
        Recipe::LineJoin { finish, bevel, gap, rebate, post, .. } => {
            let size = |v: Option<f64>| v.map_or(String::new(), mm);
            let bevel = (finish == EdgeFinish::Bevel).then(|| (Field::Bevel, l.text("Afschuining (mm)", "Bevel (mm)"), size(bevel)));
            let rebate = (finish == EdgeFinish::Square).then(|| (Field::Rebate, l.text("Ingelaten (mm)", "Let in (mm)"), size(rebate)));
            let post = [
                (Field::Post(0), l.text("Randprofiel, breedte (mm)", "Edge profile, width (mm)"), size(post.map(|p| p[0]))),
                (Field::Post(1), l.text("Randprofiel, hoogte (mm)", "Edge profile, height (mm)"), size(post.map(|p| p[1]))),
            ];
            bevel.into_iter().chain([(Field::Gap, l.text("Tussenruimte (mm)", "Gap (mm)"), size(gap))]).chain(rebate).chain(post).collect()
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
        Recipe::Transition { length, .. } | Recipe::Cap { length, .. } | Recipe::Coupling { length, .. } => vec![(Field::Length, l.text("Lengte (mm)", "Length (mm)"), mm(length))],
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

/// The row of a connector's size `param` in the pane of its type: a tick, a list, or a field to
/// type in, with what is typed and not taken yet (`draft`).
fn size_row(p: Palette, l: Language, j: &Joint, param: Param, draft: Option<&str>) -> Element<'static, ConnectionMessage> {
    let (nl, en) = param.names();
    let name = l.text(nl, en);
    let send = move |typed: String| ConnectionMessage::Typed(Field::Size(param), typed);
    if param.unit() == Unit::Switch {
        let on = j.on(param);
        return w::checkbox(p.look, name, on, Some(move |on| send(if on { "1" } else { "0" }.into())));
    }
    let label = match param.unit() {
        Unit::Length => format!("{name} (mm)"),
        Unit::Degrees => format!("{name} (°)"),
        _ => name.to_string(),
    };
    let choices: Vec<Choice> = j.choices(param).into_iter().map(|(value, nl, en)| Choice { id: value.to_string(), name: if l == Language::Dutch { nl } else { en } }).collect();
    let input: Element<'static, ConnectionMessage> = if choices.is_empty() {
        let value = draft.map_or_else(|| ((j.shown(param) * 10.0).round() / 10.0).to_string(), str::to_string);
        w::text_field_named(p.look, &label, "", &value, Some(send), None, D::Compact, None)
    } else {
        let now = j.shown(param).to_string();
        let picked = choices.iter().find(|c| c.id == now).cloned();
        w::select_of(p.look, label.clone(), None, choices, picked, move |c: Choice| send(c.id), D::Compact)
    };
    w::control_row(p.look, &label, input)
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
        self.follow_refused.clear();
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
            ConnectionMessage::Wrapped => self.connection_change(|c| {
                if let Recipe::LineJoin { finish: EdgeFinish::Square, wrapped, .. } = &mut c.recipe {
                    *wrapped = !*wrapped;
                }
            }),
            ConnectionMessage::CoreToCore => self.connection_change(|c| {
                if let Recipe::LineJoin { finish: EdgeFinish::Square, gap, rebate, core, .. } = &mut c.recipe {
                    *core = !*core;
                    if *core {
                        (*gap, *rebate) = (None, None);
                    }
                }
            }),
            ConnectionMessage::AddStep(step) => self.change_steps(|steps| steps.push(step)),
            ConnectionMessage::RemoveStep(k) => self.change_steps(|steps| {
                if k < steps.len() {
                    steps.remove(k);
                }
            }),
            ConnectionMessage::StepAct(k, act) => self.change_steps(|steps| {
                if let Some(bim_library::steps::Step::Block { act: now, .. } | bim_library::steps::Step::Rod { act: now, .. }) = steps.get_mut(k) {
                    *now = act;
                }
            }),
            ConnectionMessage::StepFor(k, member) => self.change_steps(|steps| {
                if let Some(bim_library::steps::Step::For { member: now }) = steps.get_mut(k) {
                    *now = member;
                }
            }),
            ConnectionMessage::StepAlong(k, along) => self.change_steps(|steps| {
                if let Some(bim_library::steps::Step::Bolt { along: now, .. } | bim_library::steps::Step::Rod { along: now, .. }) = steps.get_mut(k) {
                    *now = along;
                }
            }),
            ConnectionMessage::Coded(code) => self.connection_change(|c| c.code = code),
            ConnectionMessage::Made(material) => {
                self.connection_change(|c| c.material.clone_from(&material));
                // the blocks among its steps are of it too
                self.change_steps(|steps| {
                    for step in steps {
                        if let bim_library::steps::Step::Block { act: bim_library::steps::Act::Part, material: of, .. } = step {
                            of.clone_from(&material);
                        }
                    }
                });
            }
            ConnectionMessage::Find(typed) => self.connection_view.find = typed,
            ConnectionMessage::Follow => {
                if let Some(id) = self.connection_view.picked.clone() {
                    self.joins_follow_type(&id);
                }
            }
            ConnectionMessage::Typed(field, typed) => {
                let Some(at) = self.connection_view.picked.as_deref().and_then(|id| self.library.connection_types.iter().position(|c| c.id == id)) else { return };
                let mut changed = self.library.connection_types[at].clone();
                let took = match field {
                    Field::Name => {
                        changed.names = Some(typed.trim()).filter(|name| !name.is_empty()).map(Names::same);
                        true
                    }
                    Field::Stiffness => put_known(&mut changed.stiffness, &typed),
                    Field::LossFactor => put_known(&mut changed.loss_factor, &typed),
                    Field::Article => {
                        changed.article = Some(typed.trim()).filter(|article| !article.is_empty()).map(String::from);
                        true
                    }
                    Field::Step(k, of) => changed.steps.get_mut(k).is_some_and(|step| crate::steps::put(step, of, &typed)),
                    _ => put(&mut changed.recipe, field, &typed),
                };
                let checked = changed.check();
                // what does not hold together yet stays in the field, the type as it was; so
                // does a space at the end of a name, which the type does not keep
                self.connection_view.refused = checked.as_ref().err().filter(|_| took).map(|why| why.to_string());
                if took && checked.is_ok() {
                    let was = &self.library.connection_types[at];
                    let other = (was.recipe, was.stiffness) != (changed.recipe, changed.stiffness) || was.steps != changed.steps;
                    let said = (was.loss_factor, &was.article) != (changed.loss_factor, &changed.article);
                    if other {
                        // a join that does just what the type did is of it, and follows it too
                        let untold = joined::untold(&self.modeller.model, &self.library);
                        joined::tell(&mut self.modeller.model, &untold, &changed.id);
                    }
                    let id = changed.id.clone();
                    self.library.connection_types[at] = changed;
                    if other {
                        self.joins_follow_type(&id);
                    }
                    // a fitting keeps no copy of these: what is lost and listed is told again
                    if said && self.modeller.shown.is_some() && !self.type_use(TypeRef::Connection(&id)).elements.is_empty() {
                        self.show_modelled();
                    }
                    self.connection_view.draft = (matches!(field, Field::Name | Field::Article) && typed.trim() != typed).then_some((field, typed));
                } else {
                    self.connection_view.draft = Some((field, typed));
                }
            }
        }
    }

    /// The steps of the picked type of the project changed as `to` does, and the joins of that type
    /// with it; refused where the type no longer holds together.
    fn change_steps(&mut self, to: impl FnOnce(&mut Vec<bim_library::steps::Step>)) {
        let Some(at) = self.connection_view.picked.as_deref().and_then(|id| self.library.connection_types.iter().position(|c| c.id == id)) else { return };
        let mut changed = self.library.connection_types[at].clone();
        to(&mut changed.steps);
        self.connection_view.draft = None;
        self.connection_view.refused = changed.check().err().map(|why| why.to_string());
        if self.connection_view.refused.is_none() && changed != self.library.connection_types[at] {
            let untold = joined::untold(&self.modeller.model, &self.library);
            joined::tell(&mut self.modeller.model, &untold, &changed.id);
            let id = changed.id.clone();
            self.library.connection_types[at] = changed;
            self.joins_follow_type(&id);
        }
    }

    /// Makes `to` of the picked type of the project.
    fn connection_change(&mut self, to: impl FnOnce(&mut ConnectionType)) {
        if let Some(connection) = self.connection_view.picked.clone().and_then(|id| self.library.connection_types.iter_mut().find(|c| c.id == id)) {
            to(connection);
        }
    }

    /// The joins of the model that are of type `id` are made as the type is now, and shown.
    fn joins_follow_type(&mut self, id: &str) {
        if !self.follow_type(TypeRef::Connection(id)).changed.is_empty() && self.modeller.shown.is_some() {
            self.show_modelled();
        }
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
        if self.library.connection_type(id).is_none() {
            return;
        }
        self.set_join_recipe(id);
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
        // a connector says itself where it is for
        let about = match connection.recipe {
            Recipe::Joint(j) => l.text(j.place.names().0, j.place.names().1),
            _ => connection.between.name(lang),
        };
        let mut pane: Column<'_, ConnectionMessage> = column![
            text(connection.name(lang)).size(14).font(FONT_BOLD).color(p.text).wrapping(Wrapping::Word),
            w::note(p.look, &format!("{} · {}", connection.family.name(lang), about)),
            line(l.text("Sleutel", "Key").to_string(), connection.id.clone()),
        ]
        .spacing(4);
        if shelf == Shelf::Project {
            // a joint with parts may be known to be semi-rigid
            let stiffness = connection.has_parts().then(|| (Field::Stiffness, l.text("Rotatiestijfheid (kNm/rad)", "Rotational stiffness (kNm/rad)"), connection.stiffness.map_or(String::new(), |k| k.to_string())));
            // (without a name of its own the field shows the rule's, which follows the sizes)
            let named = (Field::Name, l.text("Naam", "Name"), connection.names.as_ref().map_or(String::new(), |names| names.get(lang).to_string()));
            let by_rule = connection.recipe.name(lang);
            for (of, label, value) in std::iter::once(named).chain(fields(&connection.recipe, l)).chain(of_fitting(connection, l)).chain(stiffness.filter(|_| connection.recipe != Recipe::Steps)) {
                let value = view.draft.as_ref().filter(|(field, _)| *field == of).map_or(value, |(_, typed)| typed.clone());
                let hint = if of == Field::Name { by_rule.as_str() } else { "" };
                let input = a11y::named(text_input(hint, &value).on_input(move |typed| ConnectionMessage::Typed(of, typed)).size(12).padding([2, 6]), Aria::TextField, label);
                pane = pane.push(row![text(label).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2)), container(input).width(Length::FillPortion(3))].spacing(8).align_y(Center));
            }
            if let Recipe::LineJoin { finish: EdgeFinish::Square, core, wrapped, .. } = connection.recipe {
                pane = pane.push(w::checkbox(p.look, l.text("Kern op kern", "Core to core"), core, Some(|_| ConnectionMessage::CoreToCore)));
                pane = pane.push(w::checkbox(p.look, l.text("Buitenste laag om het wandeind", "Outer layer round the end of the wall"), wrapped, Some(|_| ConnectionMessage::Wrapped)));
            }
            if let Recipe::Joint(j) = connection.recipe {
                for param in j.params().into_iter().filter(|q| !j.idle(*q)) {
                    let draft = view.draft.as_ref().filter(|(field, _)| *field == Field::Size(param)).map(|(_, typed)| typed.as_str());
                    pane = pane.push(size_row(p, l, &j, param, draft));
                }
            }
            if connection.recipe == Recipe::Steps {
                pane = pane.push(crate::steps::rows(p, l, connection, view.draft.as_ref()));
            }
        } else {
            for step in &connection.steps {
                pane = pane.push(line(l.text(step.names().0, step.names().1).to_string(), crate::steps::said(step, lang)));
            }
            for (label, value) in connection.recipe.sizes(lang) {
                pane = pane.push(line(label.to_string(), value));
            }
            for (_, label, value) in of_fitting(connection, l).into_iter().filter(|(.., value)| !value.is_empty()) {
                pane = pane.push(line(label.to_string(), value));
            }
            if let Some(k) = connection.stiffness {
                pane = pane.push(line(l.text("Rotatiestijfheid", "Rotational stiffness").to_string(), format!("{k} kNm/rad")));
            }
        }
        pane = pane.push(line("LOD".to_string(), format!("{} · {}", connection.lod().number(), l.text(says_nl, says_en))));
        if shelf == Shelf::Project {
            pane = pane.push(crate::codes::picker(p, l, library, connection.family.code().unwrap_or_default(), connection.code.as_deref(), ConnectionMessage::Coded));
            if connection.has_parts() {
                pane = pane.push(crate::objects::material_picker(p, l, library, connection.material.as_deref(), ConnectionMessage::Made));
            }
            pane = pane.push(use_note(p, l, &self.type_use(TypeRef::Connection(&connection.id)), &self.follow_refused, ConnectionMessage::Follow));
        } else {
            if let Some(code) = connection.nlsfb() {
                pane = pane.push(line("NL-SfB".to_string(), crate::codes::named(library, &code, lang)));
            }
            if let Some(material) = connection.material.as_deref() {
                pane = pane.push(line(l.text("Materiaal", "Material").to_string(), library.material(material).map_or(material, |m| m.name(lang)).to_string()));
            }
        }
        if connection.has_parts() {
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
        let (types, of): (Vec<&ConnectionType>, _) = if joined::of_planars(&self.modeller.model, now) {
            (for_planars(&self.library).collect(), joined::type_of_join(&self.library, &self.modeller.model, now))
        } else {
            let of = joined::type_of_join(&self.library, &self.modeller.model, now);
            // (what is typed is looked for among all of them)
            let fits = self.family_of_members(now.members()).filter(|_| view.find.trim().is_empty() && !now.kind.is_fitting());
            // (studs and boards are joined as timber is, as a frame is and as a finish is)
            let made_of = |t: &ConnectionType| if matches!(t.family, Family::TimberFrame | Family::Finish) { Family::Timber } else { t.family };
            let kept = |t: &&ConnectionType| fits.is_none_or(|family| made_of(t) == family) || of.is_some_and(|of| of.id == t.id);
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
    use bim_core::join::{Cap, EndPlate, FinPlate};
    use bim_core::ConnectionKind;
    use bim_library::connection::Between;

    #[test]
    fn a_recipe_is_what_the_kernel_makes_and_back() {
        let library = Library::starter();
        // every type of the catalogue is something the kernel makes, and reads back as it was
        for t in &library.connection_types {
            if t.between == Between::Planars {
                // a line join has its finish beside its kind
                let mut c = line_join(&t.recipe, bim_core::ElementId(1), bim_core::ElementId(2));
                // (a line join of walls, floors and roofs is found by what it does; one that says
                // what it stands in by its key only)
                assert_eq!((line_recipe(&c), line_type_of(&library, &c).is_some_and(|of| of.id == t.id)), (t.recipe, t.family == Family::Planar), "{}", t.id);
                c.type_id = Some(t.id.clone());
                assert_eq!(line_type_of(&library, &c).map(|t| &t.id), Some(&t.id));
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
                ConnectionKind::Coupling(c) => Some(bim_core::join::JoinKind::Coupling(c)),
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
        assert_eq!(id(&ConnectionKind::Coupling(bim_core::join::Coupling::of(Run::Pipe))).as_deref(), Some("services.coupling.pipe"));
        // a cap is of its type whichever end it closes, and is offered caps only
        let start = ConnectionKind::Cap(Cap { at_end: false, ..Cap::of(Run::Duct) });
        assert_eq!(id(&start).as_deref(), Some("services.cap.duct"));
        assert!(for_join(&library, &start).count() == 3 && for_join(&library, &start).all(|t| matches!(t.recipe, Recipe::Cap { .. })));

        // a splice that follows no profile, whatever its plate's flag: the kernel's splice has no use for it
        assert_eq!(recipe(&ConnectionKind::Splice(EndPlate::default())).map(|r| kind(&r)), Some(ConnectionKind::Splice(EndPlate::default())));
        // a join of service runs lists the fittings; a join of members lists none
        let of = |now: &ConnectionKind| for_join(&library, now).map(|t| t.id.clone()).collect::<Vec<_>>();
        let fittings = of(&ConnectionKind::Tee(Tee::of(Run::Duct)));
        // (and those made of steps, which are for whatever meets)
        assert_eq!(fittings.iter().filter(|k| k.starts_with("services.")).count(), 12);
        assert!(fittings.iter().filter_map(|k| library.connection_type(k)).all(|t| t.recipe.is_fitting() || t.recipe == Recipe::Steps));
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
    fn a_fitting_has_fields_for_what_it_loses_and_its_number_and_other_types_have_none() {
        let library = Library::starter();
        let of = |id: &str| of_fitting(library.connection_type(id).unwrap(), Language::English).into_iter().map(|(field, _, value)| (field, value)).collect::<Vec<_>>();
        assert_eq!(of("services.bend.pipe"), [(Field::LossFactor, String::new()), (Field::Article, String::new())]);
        assert_eq!(of("services.cap.pipe"), [(Field::Article, String::new())], "nothing flows through a cap");
        assert!(of("steel.fin-plate.m20-3").is_empty() && of("services.penetration").is_empty());
        let mut factor = None;
        assert!(put_known(&mut factor, "0,35") && factor == Some(0.35));
        assert!(!put_known(&mut factor, "much") && factor == Some(0.35));
        assert!(put_known(&mut factor, " ") && factor.is_none());
    }

    #[test]
    fn a_line_join_recipe_makes_the_connection_with_its_finish_and_back() {
        let (a, b) = (bim_core::ElementId(1), bim_core::ElementId(2));
        for finish in [EdgeFinish::Square, EdgeFinish::Mitre, EdgeFinish::Bevel] {
            let recipe = Recipe::LineJoin { finish, bevel: None, gap: None, rebate: None, core: false, wrapped: false, post: None };
            let c = line_join(&recipe, a, b);
            assert_eq!((c.primary, c.secondary), (a, b));
            assert_eq!(line_recipe(&c), recipe, "{finish:?}");
        }
        // square is the butt, its first running through; the others are mitres with the finish set
        assert_eq!(line_join(&Recipe::LineJoin { finish: EdgeFinish::Square, bevel: None, gap: None, rebate: None, core: false, wrapped: false, post: None }, a, b).kind, ConnectionKind::Butt);
        let bevel = line_join(&Recipe::LineJoin { finish: EdgeFinish::Bevel, bevel: None, gap: None, rebate: None, core: false, wrapped: false, post: None }, a, b);
        assert_eq!((bevel.kind, bevel.finish()), (ConnectionKind::Mitre, bim_core::EdgeFinish::Bevel));
        // a plain butt or mitre between two walls reads as the line join it makes
        assert_eq!(line_recipe(&bim_core::ConnectionDef::new(ConnectionKind::Butt, a, b)), Recipe::LineJoin { finish: EdgeFinish::Square, bevel: None, gap: None, rebate: None, core: false, wrapped: false, post: None });
        assert_eq!(line_recipe(&bim_core::ConnectionDef::new(ConnectionKind::Mitre, a, b)), Recipe::LineJoin { finish: EdgeFinish::Mitre, bevel: None, gap: None, rebate: None, core: false, wrapped: false, post: None });
        // a bevel distance of its own goes with it, both ways
        let at = Recipe::LineJoin { finish: EdgeFinish::Bevel, bevel: Some(0.05), gap: None, rebate: None, core: false, wrapped: false, post: None };
        let c = line_join(&at, a, b);
        assert_eq!((c.finish(), c.line.bevel), (bim_core::EdgeFinish::Bevel, Some(0.05)));
        assert_eq!(line_recipe(&c), at);
        // and so does a gap; left empty the type says nothing of it
        let mut apart = Recipe::LineJoin { finish: EdgeFinish::Square, bevel: None, gap: None, rebate: None, core: false, wrapped: false, post: None };
        assert_eq!(fields(&apart, Language::English).iter().map(|(field, ..)| *field).collect::<Vec<_>>(), [Field::Gap, Field::Rebate, Field::Post(0), Field::Post(1)]);
        assert!(put(&mut apart, Field::Gap, "10") && line_join(&apart, a, b).line.gap == Some(0.01));
        assert_eq!(line_recipe(&line_join(&apart, a, b)), apart);
        assert!(!put(&mut apart, Field::Gap, "wide") && put(&mut apart, Field::Gap, "") && line(&apart).gap.is_none());
        assert!(line(&Recipe::Butt).is_plain());
        // a depth let in and a profile along the edge go with it as well; one size gives both sides
        assert!(put(&mut apart, Field::Rebate, "50") && put(&mut apart, Field::Post(0), "100") && put(&mut apart, Field::Post(1), "120"));
        let c = line_join(&apart, a, b);
        assert_eq!((c.line.rebate, c.edge.as_ref().map(|e| &e.profile)), (Some(0.05), Some(&bim_core::ProfileDef::Rectangle { width: 0.1, height: 0.12 })));
        assert_eq!(line_recipe(&c), apart);
        assert!(!put(&mut apart, Field::Post(1), "high") && put(&mut apart, Field::Post(1), " ") && line_join(&apart, a, b).edge.is_none());
    }
}
