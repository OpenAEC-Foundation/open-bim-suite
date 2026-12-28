//! The profile editor of the Library product: the types of columns, beams and other linear
//! elements of the project's library.
//!
//! A profile is one of IFC's parametric profile definitions, and the editor works on it that
//! way: the definition by its IFC name (`IfcIShapeProfileDef`) and its attributes by theirs
//! (`OverallDepth`, `WebThickness`), as `bim_library::ProfileShape::ifc` gives them, typed in
//! millimetres (a slope in degrees). The outline is drawn above them, the area and second moments
//! under them. A type also has a role (and so its IFC class) and a material.
//!
//! The Project page lists the types a role at a time, each with a look at its profile, and under
//! them the steel table: found by typing or by series, every profile drawn. A click on one gives
//! it to the picked type, or makes a type of it. A change is kept only when the type still checks.
//!
//! The columns and beams of the model that are of a type follow a change of it, by the type's
//! name (see `type_follow`): the pane says how many there are.

use crate::ext::library::*;
use crate::{Category, Editor, Item, LibrariesMessage, Shelf, Source};
use crate::app::type_follow::{linear_links, use_note, TypeRef};
use crate::app::{App, Message, FONT, FONT_BOLD};
use crate::theme::Palette;
use crate::free_shape;
use glam::DVec2;
use bim_library::link::LinkKind;
use bim_library::profile::{steel, steel_profiles};
use bim_library::{Lang, Library, LibraryError, LinearRole, LinearType, MemberKind, PileKind, PileSymbol, ProfileShape, Series, SteelProfile};
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::menu::pick_list;
use openaec_ui::design::a11y::action::button;
use iced::widget::{column, container, row, text, text_input, Column, Space};
use iced::{Center, Element, Fill, Length, Task};
use openaec_ui::design::a11y::{self, Role as Aria};
use openaec_ui::design::widgets as w;
use openaec_ui::Language;

/// Whether an attribute of a profile definition is an angle, typed in degrees; the others are
/// lengths, typed in millimetres.
fn angle(attribute: &str) -> bool {
    attribute.ends_with("Slope")
}

/// A number with at most two decimals, as the language writes it.
fn decimal(value: f64, lang: Lang) -> String {
    let text = crate::document::short_number(value, 2);
    if lang.decimal_comma() { text.replace('.', ",") } else { text }
}

/// An attribute's value as it is typed: millimetres, or degrees.
fn shown(attribute: &str, value: f64, lang: Lang) -> String {
    decimal(if angle(attribute) { value.to_degrees() } else { value * 1000.0 }, lang)
}

/// What was typed as an attribute's value: metres, or radians.
fn taken(attribute: &str, typed: &str) -> Option<f64> {
    let number = crate::standards::number(typed)?;
    Some(if angle(attribute) { number.to_radians() } else { number / 1000.0 })
}

/// A profile of IFC definition `definition` about as wide and deep as `shape`, its walls a
/// twelfth of its smaller side: where a change of definition starts from.
pub fn like(shape: &ProfileShape, definition: &str) -> Option<ProfileShape> {
    let tenths = |metres: f64| (metres * 10_000.0).round() / 10_000.0;
    let size = shape.size();
    let (b, h) = (size.x, size.y);
    let t = tenths(b.min(h) / 12.0).max(0.0005);
    let tf = tenths(1.5 * t);
    Some(match definition {
        "IfcRectangleProfileDef" => ProfileShape::Rectangle { width: b, depth: h },
        "IfcCircleProfileDef" => ProfileShape::Circle { diameter: b },
        "IfcIShapeProfileDef" => ProfileShape::I { h, b, tw: t, tf, r: t, slope: 0.0 },
        "IfcUShapeProfileDef" => ProfileShape::U { h, b, tw: t, tf, r: t, slope: 0.0 },
        "IfcLShapeProfileDef" => ProfileShape::L { h, b, t, r1: t, r2: t / 2.0 },
        "IfcTShapeProfileDef" => ProfileShape::T { h, b, tw: t, tf, r: t },
        "IfcRectangleHollowProfileDef" => ProfileShape::Rhs { h, b, t, r_out: tf, r_in: t },
        "IfcCircleHollowProfileDef" => ProfileShape::Chs { d: b, t },
        // an L beam: a second shoulder and a nib are typed
        "IfcArbitraryClosedProfileDef" => ProfileShape::Ledge { h, b, web: tenths(0.6 * b), left: 0.0, left_seat: tenths(h / 2.0), right_seat: tenths(h / 2.0), nib: 0.0, nib_h: tenths(h / 6.0) },
        _ => return None,
    })
}

pub use crate::app::kinds::library::profiles::ProfileMessage;

pub use crate::app::kinds::library::profiles::ProfileView;

/// Changes linear type `id` of `library`; it stays as it was when it would no longer check.
pub fn change(library: &mut Library, id: &str, change: impl FnOnce(&mut LinearType)) -> Result<(), LibraryError> {
    let at = library.linear_types.iter().position(|t| t.id == id).ok_or(LibraryError::NoKey)?;
    let mut next = library.linear_types[at].clone();
    change(&mut next);
    next.check(&library.materials)?;
    library.linear_types[at] = next;
    Ok(())
}

/// Sets attribute `at` of the profile definition of type `id` to what was typed. A profile that
/// changes is no profile of the steel table any more.
pub fn retype(library: &mut Library, id: &str, at: usize, typed: &str) -> Result<(), LibraryError> {
    let no = || LibraryError::BadProfile(typed.trim().to_string());
    let (definition, attributes) = library.linear_type(id).ok_or(LibraryError::NoKey)?.profile.ifc();
    let (name, _) = *attributes.get(at).ok_or_else(no)?;
    let mut values: Vec<f64> = attributes.iter().map(|(_, value)| *value).collect();
    values[at] = taken(name, typed).ok_or_else(no)?;
    let profile = ProfileShape::from_ifc(definition, &values).ok_or_else(no)?;
    change(library, id, |t| {
        if !t.profile.same(&profile) {
            t.profile = profile;
            t.designation = None;
        }
    })
}

/// Changes the corners of the free shape of type `id`.
fn reshape(library: &mut Library, id: &str, reshape: impl FnOnce(&mut Vec<Vec<DVec2>>) -> Option<()>) -> Result<(), LibraryError> {
    let no = || LibraryError::BadProfile("corner".into());
    let mut rings = free_shape::rings(&library.linear_type(id).ok_or(LibraryError::NoKey)?.profile);
    reshape(&mut rings).ok_or_else(no)?;
    let profile = free_shape::of_rings(rings).ok_or_else(no)?;
    change(library, id, |t| {
        t.profile = profile;
        t.designation = None;
    })
}

/// A square opening more in `shape`, a fifth of its smaller side, where it fits: the middle first.
fn with_opening(shape: &ProfileShape) -> Option<ProfileShape> {
    let size = shape.size();
    [0.2, 0.1, 0.05].into_iter().find_map(|part| {
        let half = ((size.min_element() * part * 500.0).round() / 1000.0).max(0.001);
        let mut places: Vec<DVec2> = (1..12).flat_map(|i| (1..12).map(move |j| DVec2::new(f64::from(i) / 12.0 - 0.5, f64::from(j) / 12.0 - 0.5) * size)).collect();
        places.sort_by(|a, b| a.length().total_cmp(&b.length()));
        places.into_iter().find_map(|at| {
            let mut rings = free_shape::rings(shape);
            rings.push([(-half, -half), (half, -half), (half, half), (-half, half)].map(|(x, y)| at + DVec2::new(x, y)).to_vec());
            free_shape::of_rings(rings).filter(|next| next.check().is_ok())
        })
    })
}

/// An id no linear type of the library has: "own.column.1".
fn fresh_id(library: &Library, role: LinearRole) -> String {
    let role = role.name().to_lowercase().replace(' ', "-");
    bim_library::first_free(1, |n| format!("own.{role}.{n}"), |id| library.linear_type(id).is_some())
}

/// A type more of `role`: a rectangle of 200 by 200 mm of the library's first material; its id.
pub fn add(library: &mut Library, role: LinearRole) -> Result<String, LibraryError> {
    let material = library.materials.first().map(|m| m.key.clone()).ok_or(LibraryError::NoKey)?;
    let id = fresh_id(library, role);
    library.add_linear_type(LinearType::new(&id, role, &material, ProfileShape::Rectangle { width: 0.2, depth: 0.2 }))?;
    Ok(id)
}

/// A copy of type `id`, right after it; the copy's id.
pub fn duplicate(library: &mut Library, id: &str) -> Result<String, LibraryError> {
    let at = library.linear_types.iter().position(|t| t.id == id).ok_or(LibraryError::NoKey)?;
    let mut copy = library.linear_types[at].clone();
    copy.id = fresh_id(library, copy.role);
    let new = copy.id.clone();
    library.linear_types.insert(at + 1, copy);
    library.copy_aspects(&LinkKind::Linear.path(id), &LinkKind::Linear.path(&new));
    Ok(new)
}

/// A copy of type `id` of `from` in `library`, with the material it needs; its id.
pub fn copy(library: &mut Library, from: &Library, id: &str) -> Result<String, LibraryError> {
    let source = from.linear_type(id).ok_or(LibraryError::NoKey)?;
    library.bring_material(from, &source.material)?;
    let mut fresh = source.clone();
    fresh.id = fresh_id(library, source.role);
    let new = fresh.id.clone();
    library.add_linear_type(fresh)?;
    library.take_aspects(from, &LinkKind::Linear.path(id), &LinkKind::Linear.path(&new));
    Ok(new)
}

/// Type `id` takes profile `designation` of the steel table: its shape, its designation, steel.
pub fn take_steel(library: &mut Library, id: &str, designation: &str) -> Result<(), LibraryError> {
    let table = steel(designation).ok_or_else(|| LibraryError::BadProfile(designation.to_string()))?;
    change(library, id, |t| {
        t.profile = table.shape.clone();
        t.designation = Some(table.designation.clone());
        t.material = "steel".into();
    })
}

/// The type of `role` of steel profile `designation`: the one the library has, or one made of it.
pub fn from_steel(library: &mut Library, role: LinearRole, designation: &str) -> Result<String, LibraryError> {
    if let Some(have) = library.linear_types.iter().find(|t| t.role == role && t.designation.as_deref() == Some(designation)) {
        return Ok(have.id.clone());
    }
    let id = fresh_id(library, role);
    let made = LinearType::steel(&id, role, designation).ok_or_else(|| LibraryError::BadProfile(designation.to_string()))?;
    library.add_linear_type(made)?;
    Ok(id)
}

/// The profiles of the steel table of `series` (all without one) whose designation holds what
/// was typed, a space or a capital more or less.
pub fn found_steel(typed: &str, series: Option<&str>) -> Vec<&'static SteelProfile> {
    let plain = |text: &str| text.to_lowercase().replace(' ', "");
    let needle = plain(typed);
    steel_profiles().iter().filter(|s| series.is_none_or(|name| s.series.name() == name)).filter(|s| needle.is_empty() || plain(&s.designation).contains(&needle)).collect()
}

/// One of a list to pick from.
#[derive(Debug, Clone, PartialEq)]
struct Choice {
    pub key: String,
    pub label: String,
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// A button that is on or off: a role, a series.
fn chip<'a>(p: Palette, label: String, on: bool, message: ProfileMessage) -> Element<'a, ProfileMessage> {
    button(text(label).size(12).font(if on { FONT_BOLD } else { FONT }).color(if on { p.text } else { p.text_secondary }))
        .padding([3, 8])
        .style(move |_, s| p.ribbon_button(on, s))
        .on_press(message)
        .into()
}

/// A field of the right pane that needs the pane's width (an IFC name is long): its label, and
/// under it what sets it.
fn stacked<'a>(p: Palette, label: &'static str, control: Element<'a, ProfileMessage>) -> Element<'a, ProfileMessage> {
    column![text(label).size(11).color(p.text_muted), control].spacing(2).into()
}

/// A field of the right pane: its label, and beside it what sets it.
fn labelled<'a>(p: Palette, label: &'static str, control: Element<'a, ProfileMessage>) -> Element<'a, ProfileMessage> {
    row![text(label).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(1)), container(control).width(Length::FillPortion(1))].spacing(8).align_y(Center).into()
}

#[easy_ext::ext(ProfilesExt)]
pub impl App {
    fn profile_update(&mut self, message: ProfileMessage) -> Task<Message> {
        self.follow_refused.clear();
        // what ties the columns and beams to their types, before a type changes
        let before = linear_links(&self.library);
        match self.profile_apply(message) {
            Some(Ok(())) => {
                self.profile_view.draft = None;
                self.profile_view.refused = None;
                // the columns and beams of a type that changed take its name and its profile
                self.follow_linear(&before);
                // what the model shows of its types (their names) is made again
                if self.modeller.shown.is_some() && self.modeller.model.iter().next().is_some() {
                    self.show_modelled();
                }
            }
            Some(Err(why)) => self.profile_view.refused = Some(why.to_string()),
            None => {}
        }
        if self.profile_view.picked.is_some() {
            self.edit_only(Editor::Profile);
        }
        Task::none()
    }

    /// What a message does: nothing to tell about (`None`), or a change that was taken or refused.
    fn profile_apply(&mut self, message: ProfileMessage) -> Option<Result<(), LibraryError>> {
        let picked = self.profile_view.picked.clone();
        // a corner is picked of a free shape only
        if !picked.as_deref().and_then(|id| self.library.linear_type(id)).is_some_and(|t| matches!(t.profile, ProfileShape::Polygon { .. })) {
            self.profile_view.corner = None;
        }
        match message {
            ProfileMessage::Open(role) => {
                let view = &mut self.profile_view;
                *view = ProfileView { role: Some(role), find: std::mem::take(&mut view.find), series: view.series, ..ProfileView::default() };
                self.set_category(Category::Linear(role));
                None
            }
            ProfileMessage::Pick(id) => {
                self.profile_show(id);
                None
            }
            ProfileMessage::Find(typed) => {
                self.profile_view.find = typed;
                None
            }
            ProfileMessage::Series(series) => {
                self.profile_view.series = series;
                None
            }
            ProfileMessage::Typed(attribute, typed) => {
                self.profile_view.draft = Some((attribute, typed));
                None
            }
            ProfileMessage::Add => Some(add(&mut self.library, self.profile_view.shown()).map(|id| self.profile_view.picked = Some(id))),
            ProfileMessage::Duplicate => picked.as_deref().map(|id| duplicate(&mut self.library, id).map(|new| self.profile_view.picked = Some(new))),
            ProfileMessage::Remove => {
                if let Some(id) = &picked {
                    self.library.remove_type(LinkKind::Linear, id);
                    self.profile_view.picked = None;
                }
                Some(Ok(()))
            }
            ProfileMessage::Coded(code) => picked.as_deref().map(|id| change(&mut self.library, id, |t| t.code = code)),
            ProfileMessage::Bearing(bears) => picked.as_deref().map(|id| change(&mut self.library, id, |t| t.delivery.load_bearing = bears)),
            ProfileMessage::External(external) => picked.as_deref().map(|id| change(&mut self.library, id, |t| t.delivery.is_external = external)),
            ProfileMessage::FireRating(typed) => picked.as_deref().map(|id| change(&mut self.library, id, |t| t.delivery.fire_rating = Some(typed.trim().to_string()).filter(|rating| !rating.is_empty()))),
            ProfileMessage::PileKind(kind) => picked.as_deref().map(|id| change(&mut self.library, id, |t| t.pile = kind)),
            ProfileMessage::MemberKind(kind) => picked.as_deref().map(|id| change(&mut self.library, id, |t| t.member = kind)),
            ProfileMessage::Symbol(symbol) => picked.as_deref().map(|id| change(&mut self.library, id, |t| t.symbol = symbol)),
            ProfileMessage::Named(name) => picked.as_deref().map(|id| change(&mut self.library, id, |t| t.name = (!name.trim().is_empty()).then_some(name))),
            ProfileMessage::Role(role) => picked.as_deref().map(|id| change(&mut self.library, id, |t| t.role = role).map(|()| {
                // the page follows the type to its role, unless it shows the steel table
                if matches!(self.libraries.category, Some(Category::Linear(_))) {
                    self.set_category(Category::Linear(role));
                }
                self.profile_view.role = Some(role);
            })),
            ProfileMessage::Material(key) => picked.as_deref().map(|id| change(&mut self.library, id, |t| t.material = key)),
            ProfileMessage::Definition(definition) => picked.as_deref().map(|id| {
                self.profile_view.corner = None;
                let free = |t: &LinearType| matches!(t.profile, ProfileShape::Polygon { .. });
                let next = self.library.linear_type(id).filter(|t| free(t) || t.profile.ifc().0 != definition).and_then(|t| like(&t.profile, definition));
                match next {
                    // (it is no profile of the steel table any more)
                    Some(profile) => change(&mut self.library, id, |t| {
                        t.profile = profile;
                        t.designation = None;
                    }),
                    None => Ok(()),
                }
            }),
            ProfileMessage::Free => picked.as_deref().map(|id| {
                let free = self.library.linear_type(id).ok_or(LibraryError::NoKey)?.profile.free()?;
                self.profile_view.corner = None;
                change(&mut self.library, id, |t| {
                    t.profile = free;
                    t.designation = None;
                })
            }),
            ProfileMessage::PickCorner(ring, at) => {
                self.profile_view.corner = Some((ring, at));
                self.profile_view.draft = None;
                None
            }
            ProfileMessage::Corner { ring, at, new, to } => picked.as_deref().map(|id| {
                reshape(&mut self.library, id, |rings| {
                    let corners = rings.get_mut(ring)?;
                    if new && at <= corners.len() {
                        corners.insert(at, DVec2::from_array(to));
                    } else {
                        *corners.get_mut(at)? = DVec2::from_array(to);
                    }
                    Some(())
                })?;
                self.profile_view.corner = Some((ring, at));
                Ok(())
            }),
            ProfileMessage::RemoveCorner => picked.as_deref().zip(self.profile_view.corner).map(|(id, (ring, at))| {
                reshape(&mut self.library, id, |rings| {
                    let corners = rings.get_mut(ring).filter(|corners| at < corners.len())?;
                    corners.remove(at);
                    if ring > 0 && corners.len() < 3 {
                        rings.remove(ring);
                    }
                    Some(())
                })?;
                self.profile_view.corner = None;
                Ok(())
            }),
            ProfileMessage::AddOpening => picked.as_deref().map(|id| {
                let shape = &self.library.linear_type(id).ok_or(LibraryError::NoKey)?.profile;
                let next = with_opening(shape).ok_or_else(|| LibraryError::BadProfile("no room for an opening".into()))?;
                change(&mut self.library, id, |t| t.profile = next)
            }),
            ProfileMessage::Done if self.profile_view.corner.is_some() => match (picked.as_deref(), self.profile_view.corner, self.profile_view.draft.clone()) {
                // the place of the picked corner, typed from the lower left of the shape
                (Some(id), Some((ring, at)), Some((axis, typed))) => Some((|| {
                    let value = taken("", &typed).ok_or_else(|| LibraryError::BadProfile(typed.trim().to_string()))?;
                    let from = free_shape::corner(&self.library.linear_type(id).ok_or(LibraryError::NoKey)?.profile);
                    reshape(&mut self.library, id, |rings| {
                        rings.get_mut(ring)?.get_mut(at)?[axis.min(1)] = from[axis.min(1)] + value;
                        Some(())
                    })
                })()),
                _ => None,
            },
            ProfileMessage::Done => match (picked.as_deref(), self.profile_view.draft.clone()) {
                (Some(id), Some((attribute, typed))) => Some(retype(&mut self.library, id, attribute, &typed)),
                _ => None,
            },
            ProfileMessage::Steel(designation) => Some(self.steel_material().and_then(|()| match picked.as_deref() {
                Some(id) => take_steel(&mut self.library, id, &designation),
                None => from_steel(&mut self.library, self.profile_view.shown(), &designation).map(|id| self.profile_view.picked = Some(id)),
            })),
            ProfileMessage::FromSteel(designation) => Some(self.steel_material().and_then(|()| from_steel(&mut self.library, LinearRole::Beam, &designation)).map(|id| self.profile_show(id))),
            ProfileMessage::Copy(shelf, id) => {
                let from = self.shelf(shelf).clone();
                Some(copy(&mut self.library, &from, &id).map(|new| self.profile_show(new)))
            }
            ProfileMessage::Follow => picked.as_deref().map(|id| {
                self.follow_type(TypeRef::Linear(id));
                Ok(())
            }),
        }
    }

    /// A type of the project in its editor, on the project's page (from the page or a search).
    fn profile_show(&mut self, id: String) {
        let role = self.library.linear_type(&id).map(|t| t.role).or(self.profile_view.role);
        let view = &mut self.profile_view;
        *view = ProfileView { role, picked: Some(id), find: std::mem::take(&mut view.find), series: view.series, ..ProfileView::default() };
        self.show_in_project(Category::Linear(self.profile_view.shown()));
    }

    /// The project has the steel a profile of the steel table is made of: the general library's,
    /// when it had none.
    fn steel_material(&mut self) -> Result<(), LibraryError> {
        if self.library.material("steel").is_none() {
            if let Some(steel) = self.shelf(Shelf::General).material("steel").cloned() {
                self.library.add_material(steel)?;
            }
        }
        Ok(())
    }

    /// The steel table on the page: a field to find by, its series, and every profile found as
    /// a tile with its outline. In the project a click on a tile gives that profile to the
    /// picked type, or makes a type of it of the role shown; in another library it looks at it.
    fn steel_table(&self, p: Palette, l: Language) -> Element<'_, Message> {
        use crate::explorer_tab::profile_outline;
        /// How many profiles show at once.
        const SHOWN: usize = 48;
        let lang = crate::explorer_tab::lang(l);
        let view = &self.profile_view;
        let library = &self.library;
        let project = self.libraries.source == Source::Project;
        let picked = view.picked.as_deref().and_then(|id| library.linear_type(id)).filter(|_| project);
        let find_name = l.text("Zoek een staalprofiel: HEA 200", "Find a steel profile: HEA 200");
        let find = a11y::named(text_input(find_name, &view.find).on_input(ProfileMessage::Find).size(12).padding([4, 8]).width(280), Aria::TextField, find_name);
        let mut names: Vec<&'static str> = Vec::new();
        for series in Series::ALL {
            if !names.contains(&series.name()) {
                names.push(series.name());
            }
        }
        let all = chip(p, l.text("Alle", "All").to_string(), view.series.is_none(), ProfileMessage::Series(None));
        let series = row(std::iter::once(all).chain(names.into_iter().map(|name| chip(p, name.to_string(), view.series == Some(name), ProfileMessage::Series(Some(name)))))).spacing(4).wrap();
        let found = found_steel(&view.find, view.series);
        let steel_material = library.material("steel").or_else(|| self.shelf(Shelf::General).material("steel"));
        let looked = self.libraries.looked.as_ref();
        let tiles = row(found.iter().take(SHOWN).map(|table| {
            let item = Item::Steel(table.designation.clone());
            let on = if project { picked.is_some_and(|t| t.designation.as_deref() == Some(table.designation.as_str())) } else { looked == Some(&item) };
            let size = table.shape.size();
            let tile = column![
                profile_outline(p, &table.shape, steel_material, 56.0),
                text(table.designation.as_str()).size(11).font(if on { FONT_BOLD } else { FONT }).color(p.text).wrapping(Wrapping::None),
                text(format!("{} × {}", bim_library::millimetres(size.y, lang), bim_library::millimetres(size.x, lang))).size(10).color(p.text_muted),
            ]
            .spacing(2)
            .align_x(Center)
            .width(108);
            let press = if project { Message::Profile(ProfileMessage::Steel(table.designation.clone())) } else { Message::Libraries(LibrariesMessage::Look(item)) };
            button(tile).padding(6).style(move |_, s| if on { p.ribbon_button(true, s) } else { p.row_button(s) }).on_press(press).into()
        }))
        .spacing(6)
        .wrap();
        let what = match (project, picked.is_some()) {
            (true, true) => l.text("Klik een profiel: het gekozen staaftype neemt het over.", "Click a profile: the picked linear type takes it."),
            (true, false) => l.text("Klik een profiel om er een staaftype van te maken.", "Click a profile to make a linear type of it."),
            (false, _) => l.text("Klik een profiel om het te bekijken.", "Click a profile to look at it."),
        };
        let rest = match found.len() {
            0 => Some(text(l.text("Niets gevonden.", "Nothing found.")).size(12).color(p.text_secondary)),
            n if n > SHOWN => Some(text(format!("+{}", n - SHOWN)).size(11).color(p.text_muted)),
            _ => None,
        };
        let head = Element::from(column![find, series].spacing(8)).map(Message::Profile);
        column![head, text(what).size(11).color(p.text_muted), tiles].push(rest).spacing(8).into()
    }

    /// The right pane of the Project page while a linear type is picked: its profile editor.
    fn profile_pane(&self, p: Palette, l: Language) -> Element<'_, Message> {
        use crate::explorer_tab::{linear_role_label, profile_outline};
        let lang = crate::explorer_tab::lang(l);
        let view = &self.profile_view;
        let library = &self.library;
        let Some(t) = view.picked.as_deref().and_then(|id| library.linear_type(id)) else {
            let hint = l.text("Kies een staaftype op de pagina om het profiel te bewerken.", "Pick a linear type on the page to edit its profile.");
            return container(text(hint).size(12).color(p.text_muted).wrapping(Wrapping::Word)).padding(8).into();
        };
        let title = library.linear_name(&t.id, lang).unwrap_or_default();
        let (definition, attributes) = t.profile.ifc();
        let (_, class, predefined) = t.role.ifc();
        let roles: Vec<Choice> = LinearRole::ALL.iter().map(|role| Choice { key: role.name().into(), label: format!("{} · {}", linear_role_label(*role, l), role.ifc().0) }).collect();
        let role_now = roles.iter().find(|c| c.key == t.role.name()).cloned();
        let materials: Vec<Choice> = library.materials.iter().map(|m| Choice { key: m.key.clone(), label: m.name(lang).to_string() }).collect();
        let material_now = materials.iter().find(|c| c.key == t.material).cloned();
        let (role_name, material_name, profile_name) = (l.text("Rol", "Role"), l.text("Materiaal", "Material"), l.text("Profiel", "Profile"));
        let role = pick_list(roles, role_now, |c: Choice| ProfileMessage::Role(LinearRole::ALL.into_iter().find(|r| r.name() == c.key).unwrap_or(LinearRole::Column))).text_size(12).padding([2, 6]).width(Fill);
        let material = pick_list(materials, material_now, |c: Choice| ProfileMessage::Material(c.key)).text_size(12).padding([2, 6]).width(Fill);
        // the definitions with sizes of their own by IFC's name, and the free shape
        let free_key = "free";
        let free_now = matches!(t.profile, ProfileShape::Polygon { .. });
        let mut definitions: Vec<Choice> = ProfileShape::IFC.iter().map(|name| Choice { key: name.to_string(), label: name.to_string() }).collect();
        definitions.push(Choice { key: free_key.into(), label: l.text("Vrije vorm", "Free shape").into() });
        let definition_now = definitions.iter().find(|c| c.key == if free_now { free_key } else { definition }).cloned();
        let profile = pick_list(definitions, definition_now, |c: Choice| ProfileShape::IFC.into_iter().find(|name| *name == c.key).map_or(ProfileMessage::Free, ProfileMessage::Definition)).text_size(12).padding([2, 6]).width(Fill);
        let mut fields = Column::new()
            .spacing(6)
            .push(stacked(p, role_name, a11y::named(role, Aria::ComboBox, role_name)))
            .push(stacked(p, material_name, a11y::named(material, Aria::ComboBox, material_name)))
            .push(stacked(p, profile_name, a11y::named(profile, Aria::ComboBox, profile_name)));
        if t.role == LinearRole::Member {
            let name = l.text("Soort staaf", "Kind of member");
            let plain = Choice { key: String::new(), label: l.text("Niet genoemd", "Not said").into() };
            let kinds: Vec<Choice> = std::iter::once(plain).chain(MemberKind::ALL.map(|k| Choice { key: k.label(Lang::En).into(), label: k.label(lang).into() })).collect();
            let now = kinds.iter().find(|c| c.key == t.member.map_or("", |k| k.label(Lang::En))).cloned();
            let pick = |c: Choice| ProfileMessage::MemberKind(MemberKind::ALL.into_iter().find(|k| k.label(Lang::En) == c.key));
            fields = fields.push(stacked(p, name, w::select_of(p.look, name, None, kinds, now, pick, w::Density::Compact)));
        }
        // what a pile plan draws a pile of it with
        if t.role == LinearRole::Pile {
            let name = l.text("Soort paal", "Kind of pile");
            let as_made = Choice { key: String::new(), label: l.text("Volgens materiaal en schacht", "By its material and shaft").into() };
            let kinds: Vec<Choice> = std::iter::once(as_made).chain(PileKind::ALL.map(|k| Choice { key: k.label(Lang::En).into(), label: k.label(lang).into() })).collect();
            let now = kinds.iter().find(|c| c.key == t.pile.map_or("", |k| k.label(Lang::En))).cloned();
            let list = pick_list(kinds, now, |c: Choice| ProfileMessage::PileKind(PileKind::ALL.into_iter().find(|k| k.label(Lang::En) == c.key))).text_size(12).padding([2, 6]).width(Fill);
            fields = fields.push(stacked(p, name, a11y::named(list, Aria::ComboBox, name)));
            let name = l.text("Symbool op palenplan", "Symbol on a pile plan");
            let by_size = Choice { key: String::new(), label: l.text("Volgens de maat", "By its size").into() };
            let symbols: Vec<Choice> = std::iter::once(by_size).chain(PileSymbol::ALL.map(|s| Choice { key: s.label(Lang::En).into(), label: s.label(lang).into() })).collect();
            let now = symbols.iter().find(|c| c.key == t.symbol.map_or("", |s| s.label(Lang::En))).cloned();
            let list = pick_list(symbols, now, |c: Choice| ProfileMessage::Symbol(PileSymbol::ALL.into_iter().find(|s| s.label(Lang::En) == c.key))).text_size(12).padding([2, 6]).width(Fill);
            fields = fields.push(stacked(p, name, a11y::named(list, Aria::ComboBox, name)));
        }
        // the attributes of its definition, named as IFC names them
        for (k, (name, value)) in attributes.iter().copied().enumerate() {
            let now = match &view.draft {
                Some((at, typed)) if *at == k => typed.clone(),
                _ => shown(name, value, lang),
            };
            let input = a11y::named(text_input("", &now).on_input(move |typed| ProfileMessage::Typed(k, typed)).on_submit(ProfileMessage::Done).size(12).padding([2, 6]), Aria::TextField, name);
            let unit = text(if angle(name) { "°" } else { "mm" }).size(11).color(p.text_muted).width(22);
            fields = fields.push(labelled(p, name, row![input, unit].spacing(4).align_y(Center).into()));
        }
        if free_now {
            let hint = l.text("Sleep een hoek, of het rondje halverwege een zijde voor een nieuwe hoek.", "Drag a corner, or the dot halfway a side for a new corner.");
            fields = fields.push(text(hint).size(11).color(p.text_muted).wrapping(Wrapping::Word));
            let place = view.corner.and_then(|(ring, at)| free_shape::rings(&t.profile).get(ring)?.get(at).copied()).map(|q| q - free_shape::corner(&t.profile));
            if let Some(place) = place {
                for (k, name) in [l.text("X vanaf links", "X from the left"), l.text("Y vanaf onder", "Y from the bottom")].into_iter().enumerate() {
                    let now = match &view.draft {
                        Some((at, typed)) if *at == k => typed.clone(),
                        _ => shown("", place[k], lang),
                    };
                    let input = a11y::named(text_input("", &now).on_input(move |typed| ProfileMessage::Typed(k, typed)).on_submit(ProfileMessage::Done).size(12).padding([2, 6]), Aria::TextField, name);
                    fields = fields.push(labelled(p, name, row![input, text("mm").size(11).color(p.text_muted).width(22)].spacing(4).align_y(Center).into()));
                }
            }
            let act = |label: &'static str, message: Option<ProfileMessage>| button(text(label).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press_maybe(message);
            fields = fields.push(row![act(l.text("Hoek verwijderen", "Remove corner"), place.map(|_| ProfileMessage::RemoveCorner)), act(l.text("Gat toevoegen", "Add opening"), Some(ProfileMessage::AddOpening))].spacing(4).wrap());
        } else {
            let label = l.text("Bewerken als vrije vorm", "Edit as a free shape");
            fields = fields.push(a11y::named(button(text(label).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(ProfileMessage::Free), Aria::Button, label));
        }
        if let Ok(props) = t.profile.props() {
            fields = fields.push(text(format!("A {:.1} cm² · Iy {:.0} cm⁴ · Iz {:.0} cm⁴", props.area * 1e4, props.iu * 1e8, props.iv * 1e8)).size(11).color(p.text_secondary));
        }
        if let Some(table) = t.designation.as_deref().and_then(steel) {
            fields = fields.push(text(format!("{}: {} · {}", l.text("Uit de staaltabel", "From the steel table"), table.designation, table.source())).size(11).color(p.text_secondary));
        }
        let own_name = l.text("Eigen naam", "Own name");
        let own = text_input(l.text("volgens materiaal en maat", "by material and size"), t.name.as_deref().unwrap_or_default()).on_input(ProfileMessage::Named).size(12).padding([2, 6]);
        fields = fields.push(stacked(p, own_name, a11y::named(own, Aria::TextField, own_name)));
        fields = fields.push(crate::codes::picker(p, l, library, t.rule_code(), t.code.as_deref(), ProfileMessage::Coded));
        // what a delivery asks of it (BIM basis ILS): said here, or left to its role and its code
        let coded = LinearType { delivery: Default::default(), ..t.clone() };
        fields = fields.push(crate::buildups::delivery_controls(p, l, coded.load_bearing(), coded.is_external(), &t.delivery, t.missing(), true, ProfileMessage::Bearing, ProfileMessage::External, ProfileMessage::FireRating));
        let act = |label: &'static str, message: ProfileMessage| button(text(label).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(message);
        let refused = view.refused.as_ref().map(|why| {
            let refused = l.text("Niet overgenomen: het profiel zou dan niet meer kloppen.", "Not taken: the profile would no longer hold together.");
            text(format!("{refused} ({why})")).size(11).color(p.accent).wrapping(Wrapping::Word)
        });
        // a free shape is worked on in its drawing
        let drawing: Element<'_, ProfileMessage> = if free_now {
            let [r, g, b] = library.material(&t.material).map_or([95, 100, 110], |m| m.colour);
            let editor = free_shape::ShapeEditor { rings: free_shape::rings(&t.profile), size: t.profile.size(), picked: view.corner, fill: iced::Color::from_rgb8(r, g, b), palette: p };
            iced::widget::canvas(editor).width(Fill).height(260).into()
        } else {
            profile_outline(p, &t.profile, library.material(&t.material), 130.0)
        };
        let pane: Column<'_, ProfileMessage> = column![
            text(title).size(14).font(FONT_BOLD).color(p.text).wrapping(Wrapping::Word),
            text(format!("{class} · {predefined}")).size(11).color(p.text_muted),
            drawing,
            fields,
            row![act(l.text("Dupliceren", "Duplicate"), ProfileMessage::Duplicate), act(l.text("Verwijderen", "Remove"), ProfileMessage::Remove), Space::new().width(Fill)].spacing(4),
        ]
        .push(refused)
        .push(use_note(p, l, &self.type_use(TypeRef::Linear(&t.id)), &self.follow_refused, ProfileMessage::Follow))
        .spacing(8);
        container(Element::from(pane).map(Message::Profile)).padding(8).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_definition_starts_from_any_size() {
        for t in bim_library::profile::starter() {
            for definition in ProfileShape::IFC {
                let made = like(&t.profile, definition).expect(definition);
                assert_eq!(made.ifc().0, definition);
                assert_eq!(made.check(), Ok(()), "{definition} of {}", t.id);
            }
        }
        assert_eq!(like(&ProfileShape::Circle { diameter: 0.1 }, "IfcZShapeProfileDef"), None);
        // typed values show as they were typed: millimetres and degrees, at most two decimals
        assert_eq!((shown("Radius", 0.05715, Lang::En), shown("Radius", 0.05715, Lang::De)), ("57.15".to_string(), "57,15".to_string()));
        assert_eq!((shown("XDim", 0.2, Lang::Nl), shown("FlangeSlope", 0.14f64.atan(), Lang::En)), ("200".to_string(), "7.97".to_string()));
        assert_eq!((taken("XDim", "102,5"), taken("XDim", "breed")), (Some(0.1025), None));
    }

}
