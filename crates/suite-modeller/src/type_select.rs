//! The type selector: at the top of the right pane, the type of what is selected (or, with a
//! tool on and nothing to type, the type the tool places next), and the types that fit it, to
//! pick another from, with a search.
//!
//! One component and one query serve everything that can be selected: a modelled element, a
//! mark of the drawing shown (a dimension, a text, a line, a section mark), a grid line. What
//! is selected is a [`Subject`], gathered in one place ([`TypeSelectExt::subjects`]). The query
//! asks the **providers** of types, one per kind of type the project keeps ([`PROVIDERS`]): each
//! says which subjects it types (its category), which types fit a category, which type a
//! subject holds, and what a subject becomes as another type. Nothing in the view or in the
//! messages matches on the kind of subject; a new kind of type is one more provider. A subject
//! no provider types shows the selector off, with the reason.
//!
//! - **Picking** a type makes every selected element again as that type, in one step of the
//!   history; each keeps its id, its place, its joins and what is hosted in it. One the kernel
//!   refuses leaves the whole selection as it was and the banner says why.
//! - **Several elements** of one category are re-typed together; of mixed categories the
//!   selector is off, with the reason.
//! - **No type.** An element drawn with loose values (an older file) holds no type: it shows as
//!   an own type, its values read-only like a type's, and *Make type* turns them into a named
//!   type of the project's library, which the element then holds.
//! - **What is stored.** Nothing new: an element holds its type as it always did (a build-up
//!   with its id, a system type with its id, a linear type by the name of its profile); a type
//!   made from loose values is an entry of the project's library.

use crate::ext::modeller::*;
use crate::app::{App, Message};
use crate::placement::Choice;
use crate::theme::Palette;
use bim_core::element::PlanarForm;
use bim_core::{BuildUpDef, Element, ElementId, LinearDef, PlanarDef, ProfileDef, Shape};
use crate::app::drawings::marks::MarkPick;
use crate::app::kinds::library::base::{Item, Shelf};
use bim_library::object::ObjectGroup;
use bim_library::service::{Carrier, Section};
use bim_library::{Lang, Library, LinearRole, LinearType, ProfileShape, Role};
use glam::DVec2;
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, scrollable, text, text_input, Column};
use iced::{Color, Element as Widget, Fill};
use openaec_ui::design::a11y;
use openaec_ui::Language;

pub use crate::app::kinds::modeller::type_select::TypeSelectMessage;

/// A mark of the drawing shown that is picked: the view it is on, and its place among that
/// view's marks of its kind.
#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    Dimension(String, usize),
    Note(String, usize),
    Line(String, usize),
    /// The mark of a section or an elevation (its place among the document's).
    Section(usize),
    /// The title of a view on a sheet: the sheet's path, the view's index on it.
    ViewTitle(String, usize),
}

/// What the selector types: whatever is selected.
#[derive(Debug, Clone)]
pub enum Subject<'a> {
    /// A modelled element.
    Element(&'a Element),
    /// A mark of the drawing shown.
    Mark(Mark),
    /// A grid line (its place among the project's).
    Grid(usize),
    /// A named floor still represented by the file's mesh.
    FileFloor { name: String, kind: Option<String>, role: Role },
    FileWall(String),
    FileMember { role: LinearRole, kind: String, fitted: bool },
    SourceType(crate::scene::members::SourceType),
    /// Something of an opened file or of a drawing read from one: no element of the project.
    Foreign,
}

impl<'a> Subject<'a> {
    /// The element, when the subject is one.
    pub fn element(&self) -> Option<&'a Element> {
        match self {
            Subject::Element(e) => Some(e),
            _ => None,
        }
    }
}

/// What a subject becomes when it is typed again.
pub enum Retyped {
    /// The element, made again (its shape and what it holds of its type changed).
    Element(Element),
    /// A change of the document, made on the app.
    Mark(Box<dyn FnOnce(&mut App)>),
}

/// The kinds of type the project keeps, each with what it needs to type a subject.
pub trait TypeProvider: Sync {
    /// The category of `s` when this provider types it (subjects of one category take the same
    /// types), `None` when it does not.
    fn category(&self, s: &Subject) -> Option<String>;
    /// The types that fit `category`, in library order.
    fn options(&self, app: &App, category: &str, l: Language) -> Vec<Choice>;
    /// The id of the type `s` holds; `None` when it holds none (loose values).
    fn current(&self, app: &App, s: &Subject) -> Option<String>;
    /// `s` made as type `id`.
    fn retype(&self, app: &App, s: &Subject, id: &str) -> Option<Retyped>;
    /// Whether the loose values of `s` can make a type.
    fn can_make(&self, _s: &Subject) -> bool {
        false
    }
    /// Adds to `library` the type that `s`'s loose values make, and returns its id.
    fn make(&self, _library: &mut Library, _s: &Subject) -> Option<String> {
        None
    }
    /// Whether editing `s` makes a type of what it is first: it holds none that can be edited.
    fn edit_makes(&self, _app: &App, _s: &Subject) -> bool {
        false
    }
    /// Whether type `id` can be copied under a name of its own.
    fn duplicable(&self, _app: &App, _id: &str) -> bool {
        false
    }
    /// Adds a copy of type `id`, named "<name> 2" (the next number a name is free for), and
    /// returns its id.
    fn duplicate(&self, _app: &mut App, _id: &str, _l: Language) -> Option<String> {
        None
    }
    /// The messages that open type `id` for editing; none when it has no editor of its own.
    fn edit(&self, _app: &App, _id: &str) -> Vec<Message> {
        Vec::new()
    }
    /// What type `id` holds, as fields to show in the selector's block (and to type over when
    /// the type is edited there); none when its editor is the Library's.
    fn fields(&self, _app: &App, _id: &str, _l: Language) -> Vec<TypeField> {
        Vec::new()
    }
    /// Types `value` into field `key` of type `id`; the id the type has after it (a name
    /// typed changes it), or `None` when the value is refused.
    fn set_field(&self, _app: &mut App, _id: &str, _key: &str, _value: &str) -> Option<String> {
        None
    }
    /// Whether type `id` can be removed.
    fn deletable(&self, _app: &App, _id: &str) -> bool {
        false
    }
    /// Removes type `id`; the marks that held it are as its removal leaves them.
    fn delete(&self, _app: &mut App, _id: &str) -> bool {
        false
    }
    /// What makes of the loose values of `s` a type of the document (not of the library), and
    /// gives its id; run on the app.
    fn make_document(&self, _app: &App, _s: &Subject) -> Option<Box<dyn FnOnce(&mut App) -> Option<String>>> {
        None
    }
}

/// A field of a type, as the selector shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeField {
    pub key: &'static str,
    pub label: String,
    pub value: String,
    /// Whether it is typed over here; else it is shown only.
    pub editable: bool,
}

/// "<name> 2", or with the next number when a name of `taken` is that.
pub(crate) fn copy_name(name: &str, taken: &[String]) -> String {
    bim_library::first_free(2, |n| format!("{name} {n}"), |copy| taken.iter().any(|t| t == copy))
}

/// An id of the form "own.<kind>.<n>" that `exists` does not know.
fn own_id(kind: &str, exists: impl Fn(&str) -> bool) -> String {
    bim_library::first_free(1, |n| format!("own.{kind}.{n}"), exists)
}

/// What a message of the Library says to open `item` of the project's library.
fn look_at(item: crate::app::kinds::library::base::Item) -> Message {
    Message::Libraries(crate::app::kinds::library::base::LibrariesMessage::Look(item))
}

/// The providers, in the order they are asked.
pub static PROVIDERS: [&dyn TypeProvider; 10] = [&BuildUps, &Linears, &Objects, &Systems, &Dimensions, &crate::type_marks::Texts, &crate::type_marks::Lines, &crate::type_marks::Sections, &crate::type_marks::Grids, &crate::type_marks::ViewTitles];

/// `e` as another element with `shape`.
fn reshaped(e: &Element, shape: Shape) -> Retyped {
    Retyped::Element(Element { shape, ..e.clone() })
}

fn lang(l: Language) -> Lang {
    crate::app::kinds::library::explorer_tab::lang(l)
}

pub(crate) fn choices(list: impl IntoIterator<Item = (String, String)>) -> Vec<Choice> {
    list.into_iter().map(|(id, name)| Choice { id: Some(id), name }).collect()
}

/// The walls, floors, roofs and ceilings: their build-ups.
struct BuildUps;

/// The role of the build-ups a wall or a slab takes.
fn buildup_role(shape: &Shape) -> Option<Role> {
    match shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }) => Some(Role::Wall),
        Shape::Planar(PlanarDef { form: PlanarForm::Slab { role, .. }, .. }) => Some(crate::placement::slab_role(*role)),
        _ => None,
    }
}

impl TypeProvider for BuildUps {
    fn category(&self, s: &Subject) -> Option<String> {
        if matches!(s, Subject::FileWall(_)) { return Some(Role::Wall.name().to_string()); }
        if let Subject::FileFloor {role,..} = s { return Some(role.name().to_string()); }
        buildup_role(&s.element()?.shape).map(|r| r.name().to_string())
    }
    fn options(&self, app: &App, category: &str, l: Language) -> Vec<Choice> {
        let Some(role) = Role::ALL.into_iter().find(|r| r.name() == category) else { return Vec::new() };
        // a floor of one piece can be laid with slabs, as it can take other layers
        let slabs = app.system_choices(Some(true), l).into_iter().filter(|c| c.id.as_deref().and_then(|id| app.library.system_type(id)).is_some_and(|t| t.group == bim_library::SystemGroup::Floor));
        app.buildup_choices(role, l).into_iter().chain(slabs.filter(|_| role == Role::Floor)).collect()
    }
    fn current(&self, _: &App, s: &Subject) -> Option<String> {
        if let Subject::FileWall(id) = s { return Some(id.clone()); }
        if let Subject::FileFloor { kind, .. } = s { return kind.clone(); }
        match &s.element()?.shape {
            Shape::Planar(p) => p.build_up.as_ref().map(|b| b.id.clone()),
            _ => None,
        }
    }
    fn retype(&self, app: &App, s: &Subject, id: &str) -> Option<Retyped> {
        let e = s.element()?;
        let Shape::Planar(p) = &e.shape else { return None };
        if let Some(t) = app.library.system_type(id) {
            return bim_core::system::in_place_of(p, t).map(|laid| reshaped(e, Shape::System(laid)));
        }
        Some(reshaped(e, Shape::Planar(p.clone().with_build_up(Some(BuildUpDef::from_library(&app.library, id)?)))))
    }
    fn can_make(&self, s: &Subject) -> bool {
        s.element().is_some_and(|e| matches!(e.shape, Shape::Planar(_)))
    }
    fn make(&self, library: &mut Library, s: &Subject) -> Option<String> {
        let e = s.element()?;
        let Shape::Planar(p) = &e.shape else { return None };
        // as the Library adds one: one layer of its first material, as thick as the element is
        let material = library.materials.first()?.key.clone();
        let own = crate::app::common::own_buildups::one_layer(library, buildup_role(&e.shape)?, &material, p.total_thickness());
        if library.buildup(&own.id).is_none() {
            library.add_buildup(own.clone()).ok()?;
        }
        Some(own.id)
    }
    fn duplicable(&self, app: &App, id: &str) -> bool {
        app.library.buildup(id).is_some()
    }
    fn duplicate(&self, app: &mut App, id: &str, l: Language) -> Option<String> {
        let mut copy = app.library.buildup(id)?.clone();
        let names: Vec<String> = app.library.names(copy.role, lang(l)).into_iter().map(|(_, name)| name).collect();
        copy.name = Some(copy_name(&app.library.name(id, lang(l))?, &names));
        copy.id = own_id(&copy.role.name().to_lowercase(), |id| app.library.buildup(id).is_some());
        let new = copy.id.clone();
        app.library.add_buildup(copy).ok()?;
        Some(new)
    }
    fn edit(&self, app: &App, id: &str) -> Vec<Message> {
        if app.library.buildup(id).is_none() {
            return Vec::new();
        }
        vec![look_at(Item::BuildUp(Shelf::Project, id.to_string())), Message::BuildUp(crate::app::kinds::library::buildups::BuildUpMessage::Pick(id.to_string()))]
    }
}

/// The linear elements, whatever their kind: a member by its linear types and the steel table,
/// a run of a service by its service types. The kind is data of the element
/// ([`Element::linear_kind`]); this is the one provider of them all.
struct Linears;

/// The family of types a linear element takes.
enum Family {
    /// A member: the role of its linear types.
    Member(LinearRole),
    /// A run of a service: the usual carrier of its service types and the section they have.
    Service(Carrier, Section),
}

impl Family {
    const ROLES: [LinearRole; 6] = [LinearRole::Column, LinearRole::Beam, LinearRole::Member, LinearRole::Mullion, LinearRole::Skirting, LinearRole::Pile];

    fn of(e: &Element) -> Option<Family> {
        let Shape::Linear(l) = &e.shape else { return None };
        let kind = e.linear_kind()?;
        if let Some(carrier) = kind.carriers().next() {
            // (a tray and a conduit are one family: the type picked says which it is)
            let round = !kind.has_section_of_type() && matches!(&l.profile, ProfileDef::Catalogue { shape: ProfileShape::Chs { .. }, .. });
            return Some(Family::Service(carrier, if round { Section::Round } else { Section::Rectangular }));
        }
        (kind.is_member() || matches!(kind, bim_core::LinearKind::Pile | bim_core::LinearKind::Skirting)).then(|| kind.library_role()).flatten().map(Family::Member)
    }

    /// Its name, which is the category the selector keeps.
    fn key(&self) -> String {
        match self {
            Family::Member(role) => format!("{role:?}"),
            Family::Service(carrier, section) => format!("{carrier:?}/{section:?}"),
        }
    }

    fn from_key(key: &str) -> Option<Family> {
        if let Some((carrier, section)) = key.split_once('/') {
            let carrier = Carrier::ALL.into_iter().find(|c| format!("{c:?}") == carrier)?;
            return Some(Family::Service(carrier, Section::ALL.into_iter().find(|x| format!("{x:?}") == section)?));
        }
        Self::ROLES.into_iter().find(|r| format!("{r:?}") == key).map(Family::Member)
    }
}

/// The outside size of a profile: its width and its height.
fn outside(profile: &ProfileDef) -> Option<DVec2> {
    let profile = profile.profile().ok()?;
    let (lo, hi) = profile.outer().iter().fold((DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    Some(hi - lo)
}

fn rectangular(profile:&ProfileDef) -> bool {
    matches!(profile,ProfileDef::Rectangle{..} | ProfileDef::Catalogue {shape:ProfileShape::Rectangle{..},..})
}

/// The free shape of a profile by its corners.
fn free_shape(outer: &[DVec2], holes: &[Vec<DVec2>]) -> ProfileShape {
    let ring = |ring: &[DVec2]| ring.iter().map(|p| p.to_array()).collect();
    ProfileShape::Polygon { outer: ring(outer), holes: holes.iter().map(|h| ring(h)).collect() }
}

/// The type of `role` that `profile` makes: steel under its designation, any other shape as it is,
/// under the name it has. Its id.
fn make_profile_type(library: &mut Library, role: LinearRole, profile: &ProfileDef) -> Option<String> {
    let id = own_id(&format!("{role:?}").to_lowercase(), |id| library.linear_type(id).is_some());
    let named = |shape: ProfileShape, name: String, library: &Library| {
        let material = library.material("steel").or(library.materials.first())?.key.clone();
        let mut t = LinearType::new(&id, role, &material, shape);
        t.name = Some(name);
        Some(t)
    };
    let made = match profile {
        ProfileDef::Catalogue { designation, shape } => match LinearType::steel(&id, role, designation) {
            Some(steel) => {
                if library.material("steel").is_none() {
                    library.add_material(Library::starter().material("steel")?.clone()).ok()?;
                }
                steel
            }
            None => named(shape.clone(), designation.clone(), library)?,
        },
        ProfileDef::ISection { height, width, web, flange } => named(ProfileShape::I { h: *height, b: *width, tw: *web, tf: *flange, r: 0.0, slope: 0.0 }, profile.name(), library)?,
        ProfileDef::Polygon { outer, holes } => {
            named(free_shape(outer, holes), profile.name(), library)?
        }
        _ => return None,
    };
    library.add_linear_type(made).ok()?;
    Some(id)
}

impl TypeProvider for Linears {
    fn category(&self, s: &Subject) -> Option<String> {
        if let Subject::FileMember { role, .. } = s { return Some(Family::Member(*role).key()); }
        Family::of(s.element()?).map(|f| f.key())
    }
    fn options(&self, app: &App, category: &str, l: Language) -> Vec<Choice> {
        match Family::from_key(category) {
            Some(Family::Member(role)) => app.linear_choices(role, l),
            Some(Family::Service(carrier, section)) => app.service_choices(carrier, section, l),
            None => Vec::new(),
        }
    }
    fn current(&self, app: &App, s: &Subject) -> Option<String> {
        if let Subject::FileMember { kind, .. } = s { return Some(kind.clone()); }
        let e = s.element()?;
        if matches!(Family::of(e), Some(Family::Service(..))) {
            return e.service_type.clone();
        }
        let links = suite_app::app::type_follow::linear_links(&app.library);
        if let Some(link) = suite_app::app::type_follow::link_of(&links, e) {
            return Some(link.id.clone());
        }
        match &e.shape {
            Shape::Linear(LinearDef { profile: ProfileDef::Catalogue { designation, .. }, .. }) => ProfileDef::steel(designation).map(|_| designation.clone()),
            _ => None,
        }
    }
    fn retype(&self, app: &App, s: &Subject, id: &str) -> Option<Retyped> {
        let e = s.element()?;
        let Shape::Linear(l) = &e.shape else { return None };
        if matches!(Family::of(e), Some(Family::Service(..))) {
            return service_retyped(&app.library, e, id).map(Retyped::Element);
        }
        let profile = ProfileDef::steel(id).or_else(|| suite_app::app::type_follow::linear_profile(&app.library, id))?;
        if e.fitted.is_some() && !rectangular(&profile) {return None;}
        let mut changed = e.clone();
        if let Some(suffix) = e.name.strip_prefix(&format!("{} ",l.profile.name())).filter(|s| s.parse::<u64>().is_ok()) {
            changed.name = format!("{} {suffix}",profile.name());
        }
        Some(reshaped(&changed, Shape::Linear(LinearDef { profile, ..l.clone() })))
    }
    fn can_make(&self, s: &Subject) -> bool {
        s.element().is_some_and(|e| matches!(Family::of(e), Some(Family::Member(_))) && matches!(&e.shape, Shape::Linear(l) if matches!(l.profile, ProfileDef::Rectangle { .. } | ProfileDef::Circle { .. })))
    }
    fn make(&self, library: &mut Library, s: &Subject) -> Option<String> {
        let e = s.element()?;
        let Shape::Linear(l) = &e.shape else { return None };
        let Some(Family::Member(role)) = Family::of(e) else { return None };
        let shape = match &l.profile {
            ProfileDef::Rectangle { width, height } => ProfileShape::Rectangle { width: *width, depth: *height },
            ProfileDef::Circle { diameter } => ProfileShape::Circle { diameter: *diameter },
            // a profile of the steel table, or one of its own: a type under the name it has
            other => return make_profile_type(library, role, other),
        };
        let material = library.materials.first()?.key.clone();
        let mm = |v: f64| format!("{:.0}", v * 1000.0);
        let size = match &shape {
            ProfileShape::Rectangle { width, depth } => format!("{}x{}", mm(*width), mm(*depth)),
            ProfileShape::Circle { diameter } => mm(*diameter),
            _ => return None,
        };
        let wanted = LinearType::new(&format!("own.{}.{material}-{size}", format!("{role:?}").to_lowercase()), role, &material, shape);
        if let Some(found) = library.matching_linear(&wanted) {
            return Some(found.id.clone());
        }
        let id = wanted.id.clone();
        library.add_linear_type(wanted).ok()?;
        Some(id)
    }
    fn edit_makes(&self, app: &App, s: &Subject) -> bool {
        let Some(e) = s.element().filter(|e| matches!(Family::of(e), Some(Family::Member(_)))) else { return false };
        self.current(app, s).is_none_or(|id| app.library.linear_type(&id).is_none())
            && match &e.shape {
                // (a type stands with the middle of its bounding box on the axis: another would move)
                Shape::Linear(LinearDef { profile: ProfileDef::Polygon { outer, holes }, .. }) => {
                    let shape = free_shape(outer, holes);
                    shape.same(&shape.clone().centred())
                }
                _ => true,
            }
    }
    fn duplicable(&self, app: &App, id: &str) -> bool {
        app.library.linear_type(id).is_some() || app.library.service_type(id).is_some()
    }
    fn duplicate(&self, app: &mut App, id: &str, l: Language) -> Option<String> {
        if let Some(mut copy) = app.library.service_type(id).cloned() {
            let taken: Vec<String> = app.library.service_types_of(copy.carrier).map(|t| t.name(lang(l)).to_string()).collect();
            let name = copy_name(copy.name(lang(l)), &taken);
            let number = name.rsplit(' ').next().unwrap_or("2").to_string();
            let suffix = |shown: &str| format!("{shown} {number}");
            copy.names = bim_library::Names::new(&suffix(&copy.names.nl), &suffix(&copy.names.en), &suffix(&copy.names.de), &suffix(&copy.names.fr));
            copy.id = own_id(&format!("service.{}", format!("{:?}", copy.carrier).to_lowercase()), |id| app.library.service_type(id).is_some());
            let new = copy.id.clone();
            app.library.add_service_type(copy).ok()?;
            return Some(new);
        }
        let mut copy = app.library.linear_type(id)?.clone();
        let mut taken: Vec<String> = app.library.linear_names(copy.role, lang(l)).into_iter().map(|(_, name)| name).collect();
        // the library names an element's link by the English name: that one is free too
        taken.extend(app.library.linear_names(copy.role, Lang::En).into_iter().map(|(_, name)| name));
        copy.name = Some(copy_name(&app.library.linear_name(id, lang(l))?, &taken));
        copy.id = own_id(&format!("{:?}", copy.role).to_lowercase(), |id| app.library.linear_type(id).is_some());
        let new = copy.id.clone();
        app.library.add_linear_type(copy).ok()?;
        Some(new)
    }
    fn edit(&self, app: &App, id: &str) -> Vec<Message> {
        use crate::app::kinds::library::{profiles::ProfileMessage, services::ServiceMessage};
        if app.library.service_type(id).is_some() {
            return vec![Message::Service(ServiceMessage::Pick(id.to_string()))];
        }
        if app.library.linear_type(id).is_some() {
            return vec![look_at(Item::Linear(Shelf::Project, id.to_string())), Message::Profile(ProfileMessage::Pick(id.to_string()))];
        }
        // a profile of the steel table is looked at in the table
        if bim_library::profile::steel(id).is_some() {
            return vec![look_at(Item::Steel(id.to_string()))];
        }
        Vec::new()
    }
}

/// Service run `e` made as service type `id` has it: the size of the type nearest to the one the
/// run has, as the strip of the tool picks it. None for what is no run of a service.
pub(crate) fn service_retyped(library: &Library, e: &Element, id: &str) -> Option<Element> {
    let Shape::Linear(l) = &e.shape else { return None };
    let Some(Family::Service(carrier, _)) = Family::of(e) else { return None };
    let series = library.service_type(id).filter(|s| s.carrier.role() == carrier.role())?;
    let section=series.section;
    let now = outside(&l.profile)?;
    let size = series.sizes.iter().min_by(|a, b| {
        let far = |size: &bim_library::service::Size| (size.width - now.x).abs() + (size.height - now.y).abs();
        far(a).total_cmp(&far(b))
    })?;
    let profile = crate::run_profile(Some(series), e.linear_kind()?, section == Section::Round, size.width, size.height, Some(size.wall));
    Some(Element { shape: Shape::Linear(LinearDef { profile, ..l.clone() }), service_type: Some(id.to_string()), ..e.clone() })
}

/// Element `e` made as object type `id` has it: its box the type's size (a stair in a run as wide
/// as the type); with `sill`, a door or a window also moved to the sill height the type has
/// (from the one its type had). None for what is no object.
pub(crate) fn object_retyped(library: &Library, e: &Element, id: &str, sill: bool) -> Option<Element> {
    let ty = library.object_type(id)?;
    let shape = match &e.shape {
        Shape::Point(p) => {
            let was = e.object_type.as_deref().and_then(|old| library.object_type(old)).map_or(0.0, |old| old.base);
            let lift = if sill && p.opening.is_some() { ty.base - was } else { 0.0 };
            Shape::Point(bim_core::PointDef { size: glam::DVec3::from_array(ty.size), at: p.at + glam::DVec3::new(0.0, 0.0, lift), ..p.clone() })
        }
        Shape::Planar(p) => match &p.form {
            // a stair in a run is as wide as the type; one in an outline is as its outline is
            PlanarForm::Stair { base, height, risers, shape: bim_core::element::StairShape::Run { path, winders, .. }, railing } => Shape::Planar(PlanarDef {
                form: PlanarForm::Stair { base: *base, height: *height, risers: *risers, shape: bim_core::element::StairShape::Run { path: path.clone(), width: ty.size[0], winders: *winders }, railing: *railing },
                ..p.clone()
            }),
            _ => e.shape.clone(),
        },
        _ => return None,
    };
    Some(Element { shape, object_type: Some(id.to_string()), type_connectors: ty.connectors.clone(), ..e.clone() })
}

/// The connectors an element of object type `id` gets from its type.
pub(crate) fn connectors_of(library: &Library, id: Option<&str>) -> Vec<bim_library::object::TypeConnector> {
    id.and_then(|id| library.object_type(id)).map(|ty| ty.connectors.clone()).unwrap_or_default()
}

/// The objects: doors, windows, stairs and everything else that stands, by the object types of
/// the library. The type gives the size.
struct Objects;

impl Objects {
    /// The group of object types an element takes: a door's, a window's, a stair's; every other
    /// point is an object of the groups that remain (`None`).
    fn group(e: &Element) -> Option<Option<ObjectGroup>> {
        match &e.shape {
            Shape::Point(p) => Some(match p.opening {
                Some(bim_core::OpeningKind::Door) => Some(ObjectGroup::Door),
                Some(bim_core::OpeningKind::Window) => Some(ObjectGroup::Window),
                // an opening has its own sizes and no type
                Some(bim_core::OpeningKind::Void) => return None,
                None => None,
            }),
            Shape::Planar(PlanarDef { form: PlanarForm::Stair { .. }, .. }) => Some(Some(ObjectGroup::Stair)),
            _ => None,
        }
    }
}

impl TypeProvider for Objects {
    fn category(&self, s: &Subject) -> Option<String> {
        Some(match Self::group(s.element()?)? {
            Some(group) => format!("{group:?}"),
            None => "Object".to_string(),
        })
    }
    fn options(&self, app: &App, category: &str, l: Language) -> Vec<Choice> {
        let group = ObjectGroup::ALL.into_iter().find(|g| format!("{g:?}") == category);
        let fits = |g: ObjectGroup| match group {
            Some(wanted) => g == wanted,
            // an object: any group but the ones with a category of their own
            None => !matches!(g, ObjectGroup::Door | ObjectGroup::Window | ObjectGroup::Stair),
        };
        choices(app.library.object_types.iter().filter(|o| fits(o.group)).map(|o| (o.id.clone(), o.name(lang(l)).to_string())))
    }
    fn current(&self, _: &App, s: &Subject) -> Option<String> {
        s.element()?.object_type.clone()
    }
    fn retype(&self, app: &App, s: &Subject, id: &str) -> Option<Retyped> {
        object_retyped(&app.library, s.element()?, id, true).map(Retyped::Element)
    }
    fn duplicable(&self, app: &App, id: &str) -> bool {
        app.library.object_type(id).is_some()
    }
    fn duplicate(&self, app: &mut App, id: &str, l: Language) -> Option<String> {
        let mut copy = app.library.object_type(id)?.clone();
        let taken: Vec<String> = app.library.object_types_of(copy.group).map(|o| o.name(lang(l)).to_string()).collect();
        let name = copy_name(copy.name(lang(l)), &taken);
        let number = name.rsplit(' ').next().unwrap_or("2").to_string();
        let suffix = |shown: &str| format!("{shown} {number}");
        copy.names = bim_library::Names::new(&suffix(&copy.names.nl), &suffix(&copy.names.en), &suffix(&copy.names.de), &suffix(&copy.names.fr));
        copy.id = own_id(&format!("object.{:?}", copy.group).to_lowercase(), |id| app.library.object_type(id).is_some());
        let new = copy.id.clone();
        app.library.add_object_type(copy).ok()?;
        Some(new)
    }
    fn edit(&self, app: &App, id: &str) -> Vec<Message> {
        if app.library.object_type(id).is_none() {
            return Vec::new();
        }
        vec![Message::Object(crate::app::kinds::library::objects::ObjectMessage::Pick(id.to_string()))]
    }
}

/// The systems (curtain walls, frames, floors of slabs): their system types.
struct Systems;

impl TypeProvider for Systems {
    fn category(&self, s: &Subject) -> Option<String> {
        match &s.element()?.shape {
            Shape::System(s) => Some(if s.lies() { "lying" } else { "standing" }.to_string()),
            _ => None,
        }
    }
    fn options(&self, app: &App, category: &str, l: Language) -> Vec<Choice> {
        app.system_choices(Some(category == "lying"), l)
    }
    fn current(&self, _: &App, s: &Subject) -> Option<String> {
        match &s.element()?.shape {
            Shape::System(s) => s.system_type.as_ref().map(|t| t.id.clone()),
            _ => None,
        }
    }
    fn retype(&self, app: &App, s: &Subject, id: &str) -> Option<Retyped> {
        let e = s.element()?;
        let Shape::System(system) = &e.shape else { return None };
        Some(reshaped(e, Shape::System(system.clone().typed_from(&app.library, id)?)))
    }
}

/// The dimensions of a drawing: the dimension styles of the document, which a dimension holds
/// by their name.
struct Dimensions;

impl Dimensions {
    fn of<'s>(s: &'s Subject) -> Option<(&'s str, usize)> {
        match s {
            Subject::Mark(Mark::Dimension(view, k)) => Some((view, *k)),
            _ => None,
        }
    }
}

impl TypeProvider for Dimensions {
    fn category(&self, s: &Subject) -> Option<String> {
        Self::of(s).map(|_| "dimension".to_string())
    }
    fn options(&self, app: &App, _: &str, _: Language) -> Vec<Choice> {
        choices(app.document.dimension_styles().iter().map(|style| (style.name.clone(), style.name.clone())))
    }
    fn current(&self, app: &App, s: &Subject) -> Option<String> {
        let (view, k) = Self::of(s)?;
        let style = app.document.view_marks(view)?.0.get(k)?.style;
        Some(app.document.dimension_style(style).name.clone())
    }
    fn retype(&self, app: &App, s: &Subject, id: &str) -> Option<Retyped> {
        let (view, k) = Self::of(s)?;
        let style = app.document.dimension_styles().iter().position(|style| style.name == id)?;
        let view = view.to_string();
        Some(Retyped::Mark(Box::new(move |app| {
            app.document.set_dimension_style_of(&view, k, style);
        })))
    }
    fn duplicable(&self, app: &App, id: &str) -> bool {
        app.document.dimension_styles().iter().any(|s| s.name == id)
    }
    fn duplicate(&self, app: &mut App, id: &str, _: Language) -> Option<String> {
        let mut copy = app.document.dimension_styles().iter().find(|s| s.name == id)?.clone();
        let taken: Vec<String> = app.document.dimension_styles().iter().map(|s| s.name.clone()).collect();
        copy.name = copy_name(id, &taken);
        let name = copy.name.clone();
        app.document.set_dimension_style(copy);
        Some(name)
    }
    // (a dimension style is edited where it is picked: the look of the dimension, under the selector)
}

/// The provider and category of `s`.
pub(crate) fn served(s: &Subject) -> Option<(&'static dyn TypeProvider, String)> {
    PROVIDERS.iter().find_map(|p| Some((*p, p.category(s)?)))
}

/// What the selector's button shows as the current type.
#[derive(Debug, Clone, PartialEq)]
pub enum Current {
    /// The type of that id.
    Type(Choice),
    /// Loose values, no type.
    Own,
    /// A selection of elements of different types.
    Various,
}

/// What the selector shows and offers for a selection or a tool.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeChoices {
    pub current: Current,
    pub options: Vec<Choice>,
    /// Why the selector is off, when it is.
    pub off: Option<String>,
    /// What the selection is, in words (for the reason it is off).
    pub category: String,
    /// Whether the elements hold no type and can be given one made of their values.
    pub can_make: bool,
    /// Whether picking sets the type the tool on places (not a selection's).
    pub tool: bool,
    /// Whether the type held can be copied under a new name.
    pub can_duplicate: bool,
    /// Whether the type held has an editor to open.
    pub can_edit: bool,
    /// What the type held holds, to show in the block (typed over where a field is editable).
    pub fields: Vec<TypeField>,
    /// Whether the type held can be removed.
    pub can_delete: bool,
    /// The id of the type the whole selection holds, when it holds one.
    pub held: Option<String>,
    /// The category key its pictures are drawn for ("Wall", "Column", "text", ...).
    pub key: String,
}

fn member_label(role: LinearRole, l: Language) -> &'static str {
    match role {
        LinearRole::Pile => l.text("Paal", "Pile"),
        LinearRole::Column => l.text("Kolom", "Column"),
        LinearRole::Beam => l.text("Ligger", "Beam"),
        _ => l.text("Staaf", "Member"),
    }
}

/// The name of what `s` is, for the words of the selector.
fn name_of(app: &App, s: &Subject, l: Language) -> String {
    let e = match s {
        Subject::Element(e) => e,
        Subject::Mark(Mark::Dimension(..)) => return l.text("Maat", "Dimension").to_string(),
        Subject::Mark(Mark::Note(view, k)) => {
            let level = app.document.view_notes(view).and_then(|n| n.get(*k)).is_some_and(|n| n.level);
            return if level { l.text("Peilmaat", "Level mark") } else { l.text("Tekst", "Text") }.to_string();
        }
        Subject::Mark(Mark::Line(..)) => return l.text("Lijn", "Line").to_string(),
        Subject::Mark(Mark::Section(_)) => return l.text("Doorsnede", "Section").to_string(),
        Subject::Mark(Mark::ViewTitle(..)) => return l.text("Beeldtitel", "View title").to_string(),
        Subject::Grid(_) => return l.text("Stramien", "Grid line").to_string(),
        Subject::FileFloor { role, .. } => return match role {
            Role::Ceiling => l.text("Plafond","Ceiling"),
            Role::Roof => l.text("Dak","Roof"),
            _ => l.text("Vloer", "Floor"),
        }.to_string(),
        Subject::FileWall(_) => return l.text("Wand", "Wall").into(),
        Subject::FileMember { role, .. } => return member_label(*role, l).into(),
        Subject::SourceType(source) => return match source.role {
            Some(role) => member_label(role, l).into(),
            None => match source.category.as_str() {
                "Walls" | "IfcWall" => l.text("Wand", "Wall").into(),
                "Doors" | "IfcDoor" => l.text("Deur", "Door").into(),
                "Windows" | "IfcWindow" => l.text("Raam", "Window").into(),
                "Generic models" | "IfcBuildingElementProxy" | "" => l.text("Object", "Object").into(),
                category => category.into(),
            }
        },
        Subject::Foreign => return l.text("Onderdeel van een geopend bestand", "Part of an opened file").to_string(),
    };
    let name = match &e.shape {
        Shape::Point(p) if p.opening == Some(bim_core::OpeningKind::Door) => l.text("Deur", "Door"),
        Shape::Point(p) if p.opening == Some(bim_core::OpeningKind::Window) => l.text("Raam", "Window"),
        Shape::Point(p) if p.opening == Some(bim_core::OpeningKind::Void) => l.text("Sparing", "Opening"),
        Shape::Point(_) => l.text("Object", "Object"),
        Shape::Linear(_) => match e.linear_kind() {
            Some(bim_core::LinearKind::Beam) => l.text("Ligger", "Beam"),
            Some(bim_core::LinearKind::Column) => l.text("Kolom", "Column"),
            Some(bim_core::LinearKind::Member) => l.text("Staaf", "Member"),
            Some(bim_core::LinearKind::Duct) => l.text("Kanaal", "Duct"),
            Some(bim_core::LinearKind::Pipe) => l.text("Leiding", "Pipe"),
            Some(bim_core::LinearKind::CableTray) => l.text("Kabelgoot", "Cable tray"),
            Some(bim_core::LinearKind::Pile) => l.text("Paal", "Pile"),
            Some(bim_core::LinearKind::ReinforcingBar) => l.text("Wapeningsstaaf", "Reinforcing bar"),
            Some(bim_core::LinearKind::Skirting) => l.text("Plint", "Skirting"),
            None => l.text("Lijnvormig element", "Linear element"),
        },
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }) => l.text("Wand", "Wall"),
        Shape::Planar(PlanarDef { form: PlanarForm::Slab { role, .. }, .. }) => match role {
            bim_core::SlabRole::Floor => l.text("Vloer", "Floor"),
            bim_core::SlabRole::Roof => l.text("Dak", "Roof"),
            bim_core::SlabRole::Ceiling => l.text("Plafond", "Ceiling"),
            bim_core::SlabRole::Ramp => l.text("Hellingbaan", "Ramp"),
        },
        Shape::Planar(PlanarDef { form: PlanarForm::Stair { .. }, .. }) => l.text("Trap", "Stair"),
        Shape::System(_) => l.text("Systeem", "System"),
        Shape::Connection(_) => l.text("Verbinding", "Join"),
    };
    name.to_string()
}

#[easy_ext::ext(TypeSelectExt)]
pub impl App {
    /// The build-ups of `role`.
    fn buildup_choices(&self, role: Role, l: Language) -> Vec<Choice> {
        choices(self.library.names(role, lang(l)).into_iter().map(|(id, name)| (id.to_string(), name)))
    }

    /// The linear types of `role`: the library's own (a catalogue's among them), then the steel
    /// table.
    fn linear_choices(&self, role: LinearRole, l: Language) -> Vec<Choice> {
        let steel = |id: &str| self.library.linear_type(id).is_some_and(|t| t.designation.is_some());
        let own = self.library.linear_names(role, lang(l)).into_iter().filter(|(id, _)| !steel(id)).map(|(id, name)| (id.to_string(), name));
        let table = bim_library::profile::steel_profiles().iter().map(|p| (p.designation.clone(), p.designation.clone()));
        let mut options = choices(own.chain(table));
        options.sort_by_key(|c| !c.id.as_deref().is_some_and(|id| id.starts_with("source.")));
        options
    }

    /// The service types a run of `carrier` can become: for a pipe those that have `section`,
    /// for a duct those of any, and for what carries cables every tray, ladder and conduit.
    fn service_choices(&self, carrier: Carrier, section: Section, l: Language) -> Vec<Choice> {
        let alike = Carrier::ALL.into_iter().filter(|c| c.role() == carrier.role());
        choices(alike.flat_map(|c| self.library.service_types_of(c)).filter(|t| carrier != Carrier::Pipe || t.section == section).map(|t| (t.id.clone(), t.name(lang(l)).to_string())))
    }

    /// The system types: of the ones that lie (`Some(true)`), of the ones that stand, or all.
    fn system_choices(&self, lying: Option<bool>, l: Language) -> Vec<Choice> {
        let mut out = Vec::new();
        for group in bim_library::SystemGroup::ALL {
            for t in self.library.system_types_of(group).filter(|t| lying.is_none_or(|lies| t.lying.is_some() == lies)) {
                out.push(Choice { id: Some(t.id.clone()), name: self.library.system_name(&t.id, lang(l)).unwrap_or_else(|| t.id.clone()) });
            }
        }
        out
    }

    /// The types that fit what is selected; with a tool on, the types it can place. `None` when
    /// there is nothing to type.
    fn type_choices(&self, l: Language) -> Option<TypeChoices> {
        if let Some((tool, s)) = self.tool_settings() {
            let options = self.kinds(tool, l)?;
            let current = options.iter().find(|c| c.id == s.kind).cloned().map_or(Current::Own, Current::Type);
            return Some(TypeChoices { current, options, off: None, category: self.placed_name(tool, tool.label(l)).to_string(), can_make: false, tool: true, can_duplicate: false, can_edit: false, fields: Vec::new(), can_delete: false, held: None, key: format!("{tool:?}") });
        }
        // a whole group picked: the group itself, not what its elements are
        if let Some(group) = crate::groups::GroupsExt::selected_group(self).and_then(|id| self.modeller.model.group(id)) {
            let count = format!("{} {}", group.members.len(), l.text("elementen", "elements"));
            let why = match &group.mark {
                Some(mark) if group.assembly => format!("{} {mark} · {count}", l.text("Merk", "Mark")),
                _ => count,
            };
            let category = if group.assembly { "Assembly" } else { l.text("Groep", "Group") };
            return Some(TypeChoices { current: Current::Type(Choice { id: None, name: group.name.clone() }), options: Vec::new(), off: Some(why), category: category.to_string(), can_make: false, tool: false, can_duplicate: false, can_edit: false, fields: Vec::new(), can_delete: false, held: None, key: "Object".into() });
        }
        let subjects = self.subjects();
        let first = subjects.first()?;
        let category = name_of(self, first, l);
        let off = |why: String, current: Current| Some(TypeChoices { current, options: Vec::new(), off: Some(why), category: category.clone(), can_make: false, tool: false, can_duplicate: false, can_edit: false, fields: Vec::new(), can_delete: false, held: None, key: String::new() });
        if let Subject::SourceType(source) = first {
            if let Some((id, options)) = crate::file_objects::choices(self, source) {
                let current = Current::Type(Choice { id: Some(id), name: source.name.clone() });
                let mut shown = off(String::new(), current)?;
                shown.key = "Object".into();
                shown.options = options;
                shown.off = None;
                return Some(shown);
            }
            let why = if self.sel.items().len() > 1 {
                l.text("Selecteer één exemplaar om het type te wijzigen.", "Select one instance to change its type.")
            } else if source.role.is_some() {
                l.text("Afwijkende doorsnede of uitsparing. Brongeometrie behouden.", "Variable section or cut. Source geometry retained.")
            } else {
                l.text("Brontype", "Source type")
            };
            let mut shown = off(why.into(), Current::Type(Choice { id: None, name: source.name.clone() }))?;
            shown.key = source.role.map_or_else(|| if matches!(source.category.as_str(), "Walls" | "IfcWall") { "Wall".into() } else { "Object".into() }, |r| format!("{r:?}"));
            return Some(shown);
        }
        // a connection: its type is picked with its sizes, in the rows below
        let joins: Vec<_> = subjects.iter().filter_map(|s| if let Shape::Connection(c) = &s.element()?.shape { Some(c) } else { None }).collect();
        if joins.len() == subjects.len() {
            let mut names = joins.iter().map(|c| crate::app::joined::type_of_join(&self.library, &self.modeller.model, c).map(|t| t.name(lang(l))));
            let name = names.next().flatten();
            let current = if names.any(|n| n != name) { Current::Various } else { name.map_or(Current::Own, |name| Current::Type(Choice { id: None, name })) };
            let why = if joins.len() == 1 { l.text("Een andere kies je hieronder.", "Pick another below.") } else { l.text("Selecteer één verbinding om een andere te kiezen.", "Select one connection to pick another.") };
            return off(why.into(), current);
        }
        let Some((provider, key)) = served(first) else {
            let why = format!("{} {}", l.text("Nog geen types voor:", "No types yet for:"), category.to_lowercase());
            return off(why, Current::Own);
        };
        let same = subjects.iter().all(|s| served(s).is_some_and(|(p, k)| std::ptr::addr_eq(p, provider) && k == key));
        if !same {
            return off(l.text("Er zijn verschillende soorten elementen geselecteerd", "Different kinds of element are selected").to_string(), Current::Various);
        }
        if let Subject::FileFloor { name, kind: None, .. } = first {
            let mut shown = off(l.text("Geen passend type voor dit profiel", "No matching type for this profile").into(),
                Current::Type(Choice { id: None, name: name.clone() }))?;
            shown.key = key;
            return Some(shown);
        }
        let mut options = provider.options(self, &key, l);
        if subjects.iter().any(|subject| matches!(subject,Subject::FileMember { fitted:true, .. })
            || subject.element().is_some_and(|e|e.fitted.is_some() && matches!(e.shape, Shape::Linear(_)))) {
            // Fitted recesses follow a rectangular host. Another section would
            // still display a rectangle with an unrelated profile name.
            options.retain(|c| c.id.as_ref().and_then(|id|self.library.linear_type(id))
                .is_some_and(|t| matches!(t.profile,ProfileShape::Rectangle { .. })));
        }
        let held: Vec<Option<String>> = subjects.iter().map(|s| provider.current(self, s)).collect();
        let current = match held.first().cloned().flatten() {
            _ if held.iter().any(|h| *h != held[0]) => Current::Various,
            Some(id) => Current::Type(options.iter().find(|c| c.id.as_deref() == Some(id.as_str())).cloned().unwrap_or(Choice { name: id.clone(), id: Some(id) })),
            None => Current::Own,
        };
        let can_make = held.iter().all(Option::is_none) && subjects.iter().all(|s| provider.can_make(s));
        // the type all of them hold, to copy or to edit
        let held_id = match (&current, held.first()) {
            (Current::Type(_), Some(Some(id))) => Some(id.as_str()),
            _ => None,
        };
        let can_duplicate = held_id.is_some_and(|id| provider.duplicable(self, id));
        let can_edit = !matches!(first, Subject::FileFloor { .. } | Subject::FileWall(_) | Subject::FileMember { .. }) && (held_id.is_some_and(|id| !provider.edit(self, id).is_empty()) || self.edit_makes_type());
        let fields = held_id.map(|id| provider.fields(self, id, l)).unwrap_or_default();
        let can_delete = held_id.is_some_and(|id| provider.deletable(self, id));
        Some(TypeChoices { current, options, off: None, category, can_make, tool: false, can_duplicate, can_edit, fields, can_delete, held: held_id.map(String::from), key: key.clone() })
    }

    /// Use the same identity as the type selector for native and reference elements.
    fn instance_type_key(&self, id: u64) -> Option<(String, String)> {
        let scene = self.model.as_ref()?;
        let key = scene.element_key(id);
        let entry = self.models.get(key.model as usize);
        if self.modeller.shown.is_some_and(|shown| entry.is_some_and(|m| m.model.id==shown)) {
            let element = self.modeller.model.get(ElementId(key.source))?;
            let subject = Subject::Element(element);
            let (provider, category) = served(&subject)?;
            return Some((category, provider.current(self, &subject)?));
        }
        let props = scene.element_props(id);
        let source = crate::scene::members::SourceType::read(&props)?;
        let file = entry.map_or(scene.id, |e|e.model.id);
        let file = self.modeller.files.iter().find(|(_,(_,now))| *now == file).map_or(file,|(id,_)|*id);
        if let Some(kind) = self.modeller.member_types.get(&(file,key.source)) {
            if let Some(role) = source.role {
                return Some((Family::Member(role).key(),kind.clone()));
            }
            if scene.project.walls.contains_key(&id) { return Some((Role::Wall.name().into(),kind.clone())); }
        }
        if let Some(floor) = crate::file_floor::Floor::read(scene,id) {
            if let Some(kind) = crate::file_floor::slab(scene,&scene.element_ranges(id),floor.role).and_then(|(s,_)|floor.lookup(&self.library,s.thickness)) {
                return Some((crate::placement::slab_role(floor.role).name().into(),kind));
            }
        }
        let owner = props.iter().find(|(k,_)| k=="SourceDocument").map_or_else(||key.model.to_string(),|(_,v)|v.clone());
        Some(("File".into(),serde_json::json!([owner,source.category,source.family,source.symbol,source.name]).to_string()))
    }

    fn instance_key(&self) -> Option<(String, String)> {
        let crate::selection::Pickable::Element(first) = *self.sel.items().first()? else {return None};
        self.instance_type_key(first)
    }

    fn select_instances(&mut self) {
        self.select_instances_where(false);
    }

    /// Select all instances: every element of the type of each element selected (all the doors
    /// of this door's type, all the walls of that wall's), in the whole project or, with
    /// `in_view`, only those the view shows now. As the reference modeller's SA.
    fn select_instances_where(&mut self, in_view: bool) {
        use crate::selection::Pickable;
        // the types of all that is selected, not of the first alone
        let keys: std::collections::HashSet<(String, String)> = self.sel.items().iter().filter_map(|item| match item {
            Pickable::Element(id) => self.instance_type_key(*id),
            _ => None,
        }).collect();
        if keys.is_empty() { return; }
        let Some(scene) = self.model.as_ref() else { return };
        let shown = |id: u64| {
            let unit = self.explode_index.as_ref().and_then(|index| index.element_unit(id));
            unit.and_then(|u| self.units.get(u)).is_none_or(|state| state[3] as u8 & crate::units::UNIT_HIDDEN == 0)
        };
        let mut ids: Vec<_> = scene.props.keys().copied().filter(|&id| (!in_view || shown(id)) && self.instance_type_key(id).is_some_and(|key| keys.contains(&key))).collect();
        ids.sort_unstable();
        if ids.is_empty() { return; }
        self.pick_grid(None);
        self.sel.clear();
        self.sel.extend(ids.into_iter().map(Pickable::Element));
        self.selection_changed();
    }

    fn subjects(&self) -> Vec<Subject<'_>> {
        let elements: Vec<Subject> = self.selected_modelled().iter().filter_map(|id| self.modeller.model.get(*id)).map(Subject::Element).collect();
        if !elements.is_empty() {
            return elements;
        }
        if let Some((view, k)) = self.picked_dimension() {
            return vec![Subject::Mark(Mark::Dimension(view, k))];
        }
        if let (Some(sheet), Some(suite_app::app::drawings::paper::SheetPick::Title(i))) = (&self.active_doc_sheet, self.sheet_pick) {
            if self.document.sheet(sheet).is_some_and(|s| i < s.views.len()) {
                return vec![Subject::Mark(Mark::ViewTitle(sheet.clone(), i))];
            }
        }
        if let (Some(view), true) = (self.shown_view(), self.annotates) {
            let mark = match self.mark_pick {
                Some(MarkPick::Note(k)) if self.document.view_notes(view).is_some_and(|n| k < n.len()) => Some(Mark::Note(view.to_string(), k)),
                Some(MarkPick::Line(k)) if k < self.document.view_lines(view).len() => Some(Mark::Line(view.to_string(), k)),
                Some(MarkPick::Section(k)) if k < self.document.sections().len() => Some(Mark::Section(k)),
                _ => None,
            };
            if let Some(mark) = mark {
                return vec![Subject::Mark(mark)];
            }
        }
        if let Some(grid) = self.picked_grid {
            return vec![Subject::Grid(grid)];
        }
        if let ([crate::selection::Pickable::Element(first), others @ ..], Some(scene)) = (self.sel.items(), &self.model) {
            if !others.is_empty() {
                if let Some(t) = crate::scene::members::SourceType::read(&scene.element_props(*first)) {
                    let owner = scene.element_key(*first).model;
                    if others.iter().all(|item| match item {
                        crate::selection::Pickable::Element(id) if scene.element_key(*id).model == owner =>
                            crate::scene::members::SourceType::read(&scene.element_props(*id)).is_some_and(|s|
                                s.name == t.name && s.symbol == t.symbol && s.family == t.family && s.category == t.category),
                        _ => false,
                    }) {
                        return vec![Subject::SourceType(t)];
                    }
                }
            }
        }
        if let ([crate::selection::Pickable::Element(id)], Some(scene)) = (self.sel.items(), &self.model) {
            if let Some(floor) = crate::file_floor::Floor::read(scene, *id) {
                let kind = self.selected_file_floor().and_then(|(kind, _)| kind);
                return vec![Subject::FileFloor { name: floor.name, kind, role:crate::placement::slab_role(floor.role) }];
            }
            if let Some(source) = crate::scene::members::SourceType::read(&scene.element_props(*id)) {
                if scene.project.walls.contains_key(id) {
                    if let Some(kind) = self.source_gripped().and_then(|s| s.kind) {
                        return vec![Subject::FileWall(kind)];
                    }
                }
                if let Some(role) = source.role {
                    if let Some(member) = self.source_gripped() {
                        if let Some(kind) = member.kind {
                            return vec![Subject::FileMember { role, kind, fitted: member.fitted.is_some() }];
                        }
                    }
                }
                return vec![Subject::SourceType(source)];
            }
        }
        if self.selected.is_some() || self.draft_pick.is_some() {
            return vec![Subject::Foreign];
        }
        Vec::new()
    }

    /// Every selected element made again as type `id`, as one step; the selection stays.
    fn retype_selection(&mut self, id: &str) {
        let subjects = self.subjects();
        if let [Subject::SourceType(source)] = subjects.as_slice() {
            return crate::file_objects::replace(self, &source.clone(), id);
        }
        if let [Subject::FileWall(current)] = subjects.as_slice() {
            if current == id || !self.library.buildup(id).is_some_and(|b| b.role == Role::Wall) {return;}
            let Some(mut source) = self.source_gripped() else { return };
            source.kind = Some(id.to_string());
            source.name = self.library.name(id, Lang::En).unwrap_or(source.name);
            self.take_over(source);
            return;
        }
        if let [Subject::FileMember { role, kind, fitted }] = subjects.as_slice() {
            if id == kind || self.library.linear_type(id).is_some_and(|t| t.role != *role) { return; }
            let Some(profile) = suite_app::app::type_follow::linear_profile(&self.library, id).or_else(|| ProfileDef::steel(id)) else { return };
            if *fitted && !rectangular(&profile) { return; }
            let Some(mut source) = self.source_gripped() else { return };
            let Shape::Linear(axis) = &mut source.shape else { return };
            axis.profile = profile;
            source.name = axis.profile.name();
            self.take_over(source);
            return;
        }
        if let [Subject::FileFloor { role,.. }] = subjects.as_slice() {
            let Some((Some(current), mut source)) = self.selected_file_floor() else { return };
            if current == id || !self.library.buildup(id).is_some_and(|b| b.role == *role) { return; }
            let Some(build) = BuildUpDef::from_library(&self.library, id) else { return };
            let Shape::Planar(slab) = source.shape else { return };
            source.shape = Shape::Planar(slab.with_build_up(Some(build)));
            source.name = self.library.name(id, Lang::En).unwrap_or(source.name);
            self.take_over(source);
            return;
        }
        self.retype_each(|_, _| Some(id.to_string()));
    }

    /// Every selected element made again as the type `type_of` says for it, as one step; those it
    /// says none for stay as they are, and so does the selection. Whether any changed.
    fn retype_each(&mut self, type_of: impl Fn(&App, &Subject) -> Option<String>) -> bool {
        let ids = self.selected_modelled();
        let kept = self.modeller.model.clone();
        let mut done: Vec<ElementId> = Vec::new();
        let planned: Vec<Retyped> = self.subjects().iter().filter_map(|s| served(s)?.0.retype(self, s, &type_of(self, s)?)).collect();
        let mut marks: Vec<Box<dyn FnOnce(&mut App)>> = Vec::new();
        for retyped in planned {
            match retyped {
                Retyped::Mark(change) => marks.push(change),
                Retyped::Element(mut retyped) => {
                    // A previously retyped main member may already have moved this branch's end.
                    if let Some(current) = self.modeller.model.get(retyped.id).filter(|e| e.source.is_some()) {
                        if let (Shape::Linear(axis), Shape::Linear(target)) = (&current.shape, &mut retyped.shape) {
                            retyped.tile = current.tile;
                            target.start = axis.start;
                            target.end = axis.end;
                        }
                    }
                    if self.modeller.model.get(retyped.id) == Some(&retyped) {
                        continue;
                    }
                    let at = retyped.id;
                    if let Err(refusal) = self.modeller.model.replace(retyped) {
                        self.modeller.model = kept;
                        self.modeller.refusal = Some(refusal);
                        return false;
                    }
                    done.push(at);
                }
            }
        }
        for change in marks {
            change(self);
        }
        self.modeller.refusal = None;
        if !done.is_empty() {
            self.joins_follow(&done);
            self.show_modelled();
        }
        if !ids.is_empty() {
            self.select_modelled_all(&ids);
        }
        !done.is_empty()
    }

    /// The loose values of the selected elements made a type of the project's library, which
    /// they then hold.
    fn make_type(&mut self) {
        enum Made {
            Library(String, Library),
            Document(Box<dyn FnOnce(&mut App) -> Option<String>>),
        }
        let Some(made) = ({
            let subjects = self.subjects();
            let Some((first, (provider, _))) = subjects.first().and_then(|s| Some((s, served(s)?))) else { return };
            let mut library = self.library.clone();
            match provider.make(&mut library, first) {
                Some(id) => Some(Made::Library(id, library)),
                None => provider.make_document(self, first).map(Made::Document),
            }
        }) else { return };
        let id = match made {
            Made::Library(id, library) => {
                self.library = library;
                id
            }
            Made::Document(make) => match make(self) {
                Some(id) => id,
                None => return,
            },
        };
        self.retype_selection(&id);
    }

    /// The one type the selection holds, with the provider that serves it.
    fn held_type(&self) -> Option<(&'static dyn TypeProvider, String)> {
        let subjects = self.subjects();
        let (provider, key) = served(subjects.first()?)?;
        let mut held = subjects.iter().map(|s| provider.current(self, s));
        let id = held.next()??;
        let same = subjects.iter().all(|s| served(s).is_some_and(|(p, k)| std::ptr::addr_eq(p, provider) && k == key)) && held.all(|h| h.as_deref() == Some(id.as_str()));
        same.then_some((provider, id))
    }

    /// The type the selection holds copied under a new name, which the selection then holds.
    fn duplicate_type(&mut self) {
        let Some((provider, id)) = self.held_type() else { return };
        let Some(new) = provider.duplicate(self, &id, crate::app::generated_language()) else { return };
        self.retype_selection(&new);
    }

    /// The type the selection holds opened for editing: in the Library product when the
    /// type has an editor there (the shell shows it, see `type_edit_opens`).
    fn open_type_editor(&mut self) {
        // a member of the steel table or with a profile of its own becomes of a type first
        if self.edit_makes_type() {
            self.make_type();
        }
        let Some((provider, id)) = self.held_type() else { return };
        for message in provider.edit(self, &id) {
            let _ = self.update(message);
        }
    }

    /// Whether editing the type of the selection opens an editor: what the shell asks to bring
    /// the product with the editors forward.
    fn type_edit_opens(&self) -> bool {
        self.edit_makes_type() || self.held_type().is_some_and(|(provider, id)| !provider.edit(self, &id).is_empty())
    }

    /// Whether editing the type of the selection makes one of it first: all of it is one profile,
    /// which no type of the library has.
    fn edit_makes_type(&self) -> bool {
        let subjects = self.subjects();
        let Some((provider, _)) = subjects.first().and_then(|s| served(s)) else { return false };
        let profile = |s: &Subject| match s.element().map(|e| &e.shape) {
            Some(Shape::Linear(l)) => Some(l.profile.clone()),
            _ => None,
        };
        let first = subjects.first().and_then(profile);
        subjects.iter().all(|s| provider.edit_makes(self, s) && profile(s) == first)
    }

    /// A field of the type the selection holds typed over; the marks that hold the type follow it.
    fn type_field_typed(&mut self, key: &str, value: &str) {
        let Some((provider, id)) = self.held_type() else { return };
        let _ = provider.set_field(self, &id, key, value);
    }

    /// The type the selection holds removed: what held it is as its removal leaves it.
    fn delete_type(&mut self) {
        let Some((provider, id)) = self.held_type() else { return };
        if provider.deletable(self, &id) {
            provider.delete(self, &id);
        }
    }

    /// Something the selector sends.
    fn type_select_message(&mut self, message: TypeSelectMessage) {
        match message {
            TypeSelectMessage::Toggle => self.modeller.type_select = if self.modeller.type_select.is_some() { None } else { Some(String::new()) },
            TypeSelectMessage::Search(typed) => self.modeller.type_select = Some(typed),
            TypeSelectMessage::Pick(id) => {
                self.modeller.type_select = None;
                if self.modeller.tool.is_some() {
                    self.pick_tool_type(id);
                } else if let Some(id) = id {
                    self.retype_selection(&id);
                }
            }
            TypeSelectMessage::Make => self.make_type(),
            TypeSelectMessage::Duplicate => self.duplicate_type(),
            TypeSelectMessage::Edit => self.open_type_editor(),
            TypeSelectMessage::Field(key, value) => self.type_field_typed(&key, &value),
            TypeSelectMessage::Delete => self.delete_type(),
            TypeSelectMessage::BreakLink(id) => {
                self.library.break_link(&id);
            }
            TypeSelectMessage::RestoreLink(id) => self.restore_type_link(&id),
            TypeSelectMessage::LinkIdentical(id) => self.link_type_to_library(&id),
            TypeSelectMessage::RefreshLinks => {
                self.sync_library_links();
            }
        }
    }

    /// The selector for the right pane: at its top, whatever is selected or placed.
    fn type_selector(&self, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        // (a room is not made of a type)
        if !self.annotates || crate::spaces::SpacesExt::selected_space(self).is_some() {
            return None;
        }
        let choices = self.type_choices(l)?;
        let link = choices.held.as_deref().and_then(|id| suite_app::app::type_follow::link_note(p, l, &self.library, id));
        let open = self.modeller.type_select.as_deref();
        let glyph = |id: Option<&str>| crate::type_glyph::glyph(self, p, &choices.key, id);
        let pictures = Pictures {
            sign: crate::type_glyph::category_sign(p, &choices.key),
            current: match &choices.current {
                Current::Type(c) => Some(glyph(c.id.as_deref())),
                // own values: the sign of what it is
                Current::Own => Some(glyph(None)),
                Current::Various => None,
            },
            // the list's tiles only while it is open
            options: if open.is_some() { choices.options.iter().map(|c| glyph(c.id.as_deref())).collect() } else { Vec::new() },
        };
        Some(selector(p, l, &choices, open, link, pictures))
    }
}

/// The pictures of the selector: the sign of the category, the tile of the type held, and a tile
/// per type of the list (in the order of the options; empty while the list is closed).
pub struct Pictures {
    pub sign: String,
    pub current: Option<String>,
    pub options: Vec<String>,
}

/// The type a dimension is a property of, for the properties that are not typed in: whether
/// `field` of `e` is what its type gives (a wall's or a floor's thickness, a member's section,
/// a system's members and panels). Such a value is shown, not edited, and no grip changes it.
pub fn type_defined(e: &Element, field: crate::element_props::ElementField) -> bool {
    use crate::element_props::ElementField as F;
    match (&e.shape, field) {
        (Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. } | PlanarForm::Slab { .. }, .. }), F::Thickness) => true,
        (Shape::System(_), F::Thickness | F::Width | F::Depth) => true,
        (Shape::Linear(_), F::Width | F::Depth | F::Diameter) => e.linear_kind().is_some_and(bim_core::LinearKind::is_member),
        // what an object type gives: the size of the box
        (Shape::Point(_), F::Width | F::Depth | F::Height) => e.object_type.is_some(),
        _ => false,
    }
}

/// The selector, as the properties pane of a drawing program has it: the category with its
/// sign; the type held on a framed button with its tile and a chevron, which opens the list of
/// the fitting types under it (a tile, the name and a check at the one held; a search above when
/// there are more than a few); then what the type holds, label beside value, and the actions on
/// the type as small buttons with a sign.
pub fn selector<'a>(p: Palette, l: Language, c: &TypeChoices, open: Option<&str>, link: Option<Widget<'a, Message>>, pictures: Pictures) -> Widget<'a, Message> {
    use crate::type_glyph::{control, mark, tile};
    use iced::widget::{row, Space};
    use iced::{Background, Center, Shrink};
    let name = match &c.current {
        Current::Type(choice) => choice.name.clone(),
        Current::Own => l.text("Eigen (geen type)", "Own (no type)").to_string(),
        Current::Various => l.text("Verschillend", "Various").to_string(),
    };
    let on = c.off.is_none();
    let framed = move |hover: bool, open: bool| container::Style {
        background: Some(Background::Color(if hover { p.hover } else { p.bg })),
        border: iced::border::rounded(4).color(if open { p.accent } else { p.border }).width(1),
        text_color: Some(p.text),
        ..container::Style::default()
    };

    // the category, with its sign
    let caption = row![mark(pictures.sign, 18.0), text(c.category.clone()).size(12).color(p.text_secondary).wrapping(Wrapping::None)].spacing(6).align_y(Center);

    // the type held: its tile, its name and a chevron, on a framed button
    let empty: Widget<'a, Message> = container(Space::new().width(36).height(36))
        .padding(2)
        .style(move |_| container::Style { border: iced::border::rounded(3).color(p.border).width(1), ..container::Style::default() })
        .into();
    let current_tile = pictures.current.map_or(empty, |source| tile(p, source, 36.0));
    let mut face = row![current_tile, text(name.clone()).size(12).color(p.text).wrapping(Wrapping::WordOrGlyph).width(Fill)].spacing(8).align_y(Center);
    if on {
        face = face.push(mark(control("chevron", p.text_muted), 12.0));
    }
    let is_open = on && open.is_some();
    let head = button(face)
        .padding([4, 6])
        .width(Fill)
        .style(move |_, s| {
            let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
            let f = framed(hover, is_open);
            button::Style { background: f.background, text_color: p.text, border: f.border, ..button::Style::default() }
        })
        .on_press_maybe(on.then_some(Message::TypeSelect(TypeSelectMessage::Toggle)));
    let head = a11y::named(head, a11y::Role::Button, l.text("Type", "Type"));
    let mut rows: Column<'a, Message> = column![caption, head].spacing(6);
    if let Some(why) = &c.off {
        rows = rows.push(text(why.clone()).size(11).color(p.text_muted).wrapping(Wrapping::Word));
    }

    // the list, framed under the button
    if let (true, Some(typed)) = (on, open) {
        let wanted = typed.trim().to_lowercase();
        let mut list = Column::new().spacing(1);
        let mut shown = 0;
        for (k, choice) in c.options.iter().enumerate() {
            if !(wanted.is_empty() || choice.name.to_lowercase().contains(&wanted)) {
                continue;
            }
            shown += 1;
            let picked = matches!(&c.current, Current::Type(t) if t.id == choice.id);
            let mut line = row![].spacing(8).align_y(Center);
            if let Some(source) = pictures.options.get(k) {
                line = line.push(tile(p, source.clone(), 26.0));
            }
            line = line.push(text(choice.name.clone()).size(12).wrapping(Wrapping::WordOrGlyph).width(Fill));
            if picked {
                line = line.push(mark(control("check", p.accent), 12.0));
            }
            let item = button(line).padding([3, 6]).width(Fill).style(move |_, s| p.ribbon_button(picked, s)).on_press(Message::TypeSelect(TypeSelectMessage::Pick(choice.id.clone())));
            list = list.push(a11y::named(item, a11y::Role::Button, choice.name.clone()));
        }
        if shown == 0 {
            let none = if wanted.is_empty() { l.text("Geen types beschikbaar", "No types available").to_string() } else { format!("{} \"{}\"", l.text("Geen resultaten voor", "No results for"), typed.trim()) };
            list = list.push(container(text(none).size(11).color(p.text_muted)).padding([6, 8]).width(Fill));
        }
        let mut panel = Column::new().spacing(4);
        if c.options.len() > 5 {
            let search = text_input(l.text("Zoeken…", "Search…"), typed).size(12).padding([3, 6]).on_input(|t| Message::TypeSelect(TypeSelectMessage::Search(t)));
            let search = a11y::named(search, a11y::Role::TextField, l.text("Zoek types", "Search types"));
            panel = panel.push(row![mark(control("search", p.text_muted), 12.0), search].spacing(6).align_y(Center));
        }
        panel = panel.push(scrollable(list).height(Shrink));
        let panel = container(panel).padding(4).max_height(320).style(move |_| container::Style {
            background: Some(Background::Color(p.surface)),
            border: iced::border::rounded(4).color(p.border).width(1),
            shadow: iced::Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.18), offset: iced::Vector::new(0.0, 2.0), blur_radius: 6.0 },
            ..container::Style::default()
        });
        rows = rows.push(panel);
    }

    // a small button with a sign
    let action = move |sign: &'static str, label: &'static str, message: TypeSelectMessage| {
        let face = row![mark(control(sign, p.text_secondary), 12.0), text(label).size(11).color(p.text_secondary)].spacing(5).align_y(Center);
        let b = button(face).padding([3, 8]).style(move |_, s| {
            let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
            button::Style { background: Some(Background::Color(if hover { p.hover } else { Color::TRANSPARENT })), text_color: p.text, border: iced::border::rounded(3).color(p.border).width(1), ..button::Style::default() }
        });
        a11y::named(b.on_press(Message::TypeSelect(message)), a11y::Role::Button, label)
    };
    if c.can_make {
        rows = rows.push(action("make", l.text("Maak type", "Make type"), TypeSelectMessage::Make));
    }
    // what the type is to the general library: linked, or the project's own
    if let Some(link) = link {
        rows = rows.push(link);
    }
    // what the type holds, label beside value: typed over where its fields are the document's
    if !c.fields.is_empty() {
        let mut table = Column::new().spacing(3);
        for field in &c.fields {
            let label = text(field.label.clone()).size(11).color(p.text_muted).wrapping(Wrapping::Word).width(iced::Length::FillPortion(2));
            let key = field.key;
            let value: Widget<'a, Message> = if field.editable {
                a11y::named(text_input("", &field.value).size(12).padding([2, 6]).on_input(move |t| Message::TypeSelect(TypeSelectMessage::Field(key.to_string(), t))), a11y::Role::TextField, field.label.clone())
            } else {
                text(field.value.clone()).size(12).color(p.text).wrapping(Wrapping::Word).into()
            };
            table = table.push(row![label, container(value).width(iced::Length::FillPortion(3))].spacing(6).align_y(Center));
        }
        rows = rows.push(container(table).padding([6, 8]).width(Fill).style(move |_| container::Style {
            border: iced::border::rounded(4).color(p.border).width(1),
            ..container::Style::default()
        }));
    }
    let mut actions = iced::widget::Row::new().spacing(4);
    if c.can_edit {
        actions = actions.push(action("edit", l.text("Bewerken", "Edit"), TypeSelectMessage::Edit));
    }
    if c.can_duplicate {
        actions = actions.push(action("copy", l.text("Dupliceren", "Duplicate"), TypeSelectMessage::Duplicate));
    }
    if c.can_delete {
        actions = actions.push(action("delete", l.text("Verwijderen", "Delete"), TypeSelectMessage::Delete));
    }
    if c.can_edit || c.can_duplicate || c.can_delete {
        rows = rows.push(actions.wrap());
    }
    container(rows).padding([6, 8]).width(Fill).into()
}
