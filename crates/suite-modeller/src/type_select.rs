//! The type selector: at the top of the right pane, the type of what is selected (or, with a
//! tool on and nothing to type, the type the tool places next), and the types that fit it, to
//! pick another from, with a search.
//!
//! One component and one query serve every element. The query asks the **providers** of types,
//! one per kind of type the project keeps ([`PROVIDERS`]): each says which elements it types (its
//! category), which types fit a category, which type an element holds, and what shape an element
//! has made as another type. Nothing in the view or in the messages matches on the kind of
//! element; a new kind of type is one more provider.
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
use bim_library::{Lang, Library, LinearRole, LinearType, ProfileShape, Role};
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, scrollable, text, text_input, Column};
use iced::{Element as Widget, Fill};
use openaec_ui::design::a11y;
use openaec_ui::Language;

pub use crate::app::kinds::modeller::type_select::TypeSelectMessage;

/// The kinds of type the project keeps, each with what it needs to type an element.
pub trait TypeProvider: Sync {
    /// The category of `e` when this provider types it (elements of one category take the same
    /// types), `None` when it does not.
    fn category(&self, e: &Element) -> Option<String>;
    /// The types that fit `category`, in library order.
    fn options(&self, app: &App, category: &str, l: Language) -> Vec<Choice>;
    /// The id of the type `e` holds; `None` when it holds none (loose values).
    fn current(&self, app: &App, e: &Element) -> Option<String>;
    /// `e`'s shape made as type `id`.
    fn retype(&self, app: &App, e: &Element, id: &str) -> Option<Shape>;
    /// Whether the loose values of `e` can make a type.
    fn can_make(&self, _e: &Element) -> bool {
        false
    }
    /// Adds to `library` the type that `e`'s loose values make, and returns its id.
    fn make(&self, _library: &mut Library, _e: &Element) -> Option<String> {
        None
    }
}

/// The providers, in the order they are asked.
pub static PROVIDERS: [&dyn TypeProvider; 3] = [&BuildUps, &Linears, &Systems];

fn lang(l: Language) -> Lang {
    crate::app::kinds::library::explorer_tab::lang(l)
}

fn choices(list: impl IntoIterator<Item = (String, String)>) -> Vec<Choice> {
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
    fn category(&self, e: &Element) -> Option<String> {
        buildup_role(&e.shape).map(|r| r.name().to_string())
    }
    fn options(&self, app: &App, category: &str, l: Language) -> Vec<Choice> {
        let Some(role) = Role::ALL.into_iter().find(|r| r.name() == category) else { return Vec::new() };
        app.buildup_choices(role, l)
    }
    fn current(&self, _: &App, e: &Element) -> Option<String> {
        match &e.shape {
            Shape::Planar(p) => p.build_up.as_ref().map(|b| b.id.clone()),
            _ => None,
        }
    }
    fn retype(&self, app: &App, e: &Element, id: &str) -> Option<Shape> {
        let Shape::Planar(p) = &e.shape else { return None };
        Some(Shape::Planar(p.clone().with_build_up(Some(BuildUpDef::from_library(&app.library, id)?))))
    }
    fn can_make(&self, e: &Element) -> bool {
        matches!(e.shape, Shape::Planar(_))
    }
    fn make(&self, library: &mut Library, e: &Element) -> Option<String> {
        let Shape::Planar(p) = &e.shape else { return None };
        // as the Library adds one: one layer of its first material, as thick as the element is
        let material = library.materials.first()?.key.clone();
        let own = crate::app::common::own_buildups::one_layer(library, buildup_role(&e.shape)?, &material, p.total_thickness());
        if library.buildup(&own.id).is_none() {
            library.add_buildup(own.clone()).ok()?;
        }
        Some(own.id)
    }
}

/// The members: columns, beams and the like, by their linear types and the steel table.
struct Linears;

fn linear_role(e: &Element) -> Option<LinearRole> {
    match &e.shape {
        Shape::Linear(_) => e.linear_kind().filter(|k| k.is_member())?.library_role(),
        _ => None,
    }
}

impl TypeProvider for Linears {
    fn category(&self, e: &Element) -> Option<String> {
        linear_role(e).map(|r| format!("{r:?}"))
    }
    fn options(&self, app: &App, category: &str, l: Language) -> Vec<Choice> {
        let all = [LinearRole::Column, LinearRole::Beam, LinearRole::Member, LinearRole::Mullion, LinearRole::Skirting, LinearRole::Pile];
        all.into_iter().find(|r| format!("{r:?}") == category).map_or_else(Vec::new, |role| app.linear_choices(role, l))
    }
    fn current(&self, app: &App, e: &Element) -> Option<String> {
        let links = suite_app::app::type_follow::linear_links(&app.library);
        if let Some(link) = suite_app::app::type_follow::link_of(&links, e) {
            return Some(link.id.clone());
        }
        match &e.shape {
            Shape::Linear(LinearDef { profile: ProfileDef::Catalogue { designation, .. }, .. }) => ProfileDef::steel(designation).map(|_| designation.clone()),
            _ => None,
        }
    }
    fn retype(&self, app: &App, e: &Element, id: &str) -> Option<Shape> {
        let Shape::Linear(l) = &e.shape else { return None };
        let profile = ProfileDef::steel(id).or_else(|| suite_app::app::type_follow::linear_profile(&app.library, id))?;
        Some(Shape::Linear(LinearDef { profile, ..l.clone() }))
    }
    fn can_make(&self, e: &Element) -> bool {
        matches!(&e.shape, Shape::Linear(l) if matches!(l.profile, ProfileDef::Rectangle { .. } | ProfileDef::Circle { .. }))
    }
    fn make(&self, library: &mut Library, e: &Element) -> Option<String> {
        let Shape::Linear(l) = &e.shape else { return None };
        let shape = match &l.profile {
            ProfileDef::Rectangle { width, height } => ProfileShape::Rectangle { width: *width, depth: *height },
            ProfileDef::Circle { diameter } => ProfileShape::Circle { diameter: *diameter },
            _ => return None,
        };
        let role = linear_role(e)?;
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
}

/// The systems (curtain walls, frames, floors of slabs): their system types.
struct Systems;

impl TypeProvider for Systems {
    fn category(&self, e: &Element) -> Option<String> {
        match &e.shape {
            Shape::System(s) => Some(if s.lies() { "lying" } else { "standing" }.to_string()),
            _ => None,
        }
    }
    fn options(&self, app: &App, category: &str, l: Language) -> Vec<Choice> {
        app.system_choices(Some(category == "lying"), l)
    }
    fn current(&self, _: &App, e: &Element) -> Option<String> {
        match &e.shape {
            Shape::System(s) => s.system_type.as_ref().map(|t| t.id.clone()),
            _ => None,
        }
    }
    fn retype(&self, app: &App, e: &Element, id: &str) -> Option<Shape> {
        let Shape::System(s) = &e.shape else { return None };
        Some(Shape::System(s.clone().typed_from(&app.library, id)?))
    }
}

/// The provider and category of `e`.
fn served(e: &Element) -> Option<(&'static dyn TypeProvider, String)> {
    PROVIDERS.iter().find_map(|p| Some((*p, p.category(e)?)))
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
}

/// The name of what `e` is, for the words of the selector.
fn name_of(e: &Element, l: Language) -> String {
    let name = match &e.shape {
        Shape::Point(p) if p.opening == Some(bim_core::OpeningKind::Door) => l.text("Deur", "Door"),
        Shape::Point(p) if p.opening == Some(bim_core::OpeningKind::Window) => l.text("Raam", "Window"),
        Shape::Point(_) => l.text("Object", "Object"),
        Shape::Linear(_) => l.text("Lijnvormig element", "Linear element"),
        Shape::Planar(_) => l.text("Vlakvormig element", "Planar element"),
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
        choices(own.chain(table))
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
            return Some(TypeChoices { current, options, off: None, category: tool.label(l).to_string(), can_make: false, tool: true });
        }
        let ids = self.selected_modelled();
        let elements: Vec<&Element> = ids.iter().filter_map(|id| self.modeller.model.get(*id)).collect();
        let first = *elements.first()?;
        let category = name_of(first, l);
        let off = |why: String, current: Current| Some(TypeChoices { current, options: Vec::new(), off: Some(why), category: category.clone(), can_make: false, tool: false });
        let Some((provider, key)) = served(first) else {
            let why = format!("{} {}", l.text("Nog geen types voor:", "No types yet for:"), category.to_lowercase());
            return off(why, Current::Own);
        };
        let same = elements.iter().all(|e| served(e).is_some_and(|(p, k)| std::ptr::addr_eq(p, provider) && k == key));
        if !same {
            return off(l.text("Er zijn verschillende soorten elementen geselecteerd", "Different kinds of element are selected").to_string(), Current::Various);
        }
        let options = provider.options(self, &key, l);
        let held: Vec<Option<String>> = elements.iter().map(|e| provider.current(self, e)).collect();
        let current = match held.first().cloned().flatten() {
            _ if held.iter().any(|h| *h != held[0]) => Current::Various,
            Some(id) => Current::Type(options.iter().find(|c| c.id.as_deref() == Some(id.as_str())).cloned().unwrap_or(Choice { name: id.clone(), id: Some(id) })),
            None => Current::Own,
        };
        let can_make = held.iter().all(Option::is_none) && elements.iter().all(|e| provider.can_make(e));
        Some(TypeChoices { current, options, off: None, category, can_make, tool: false })
    }

    /// Every selected element made again as type `id`, as one step; the selection stays.
    fn retype_selection(&mut self, id: &str) {
        let ids = self.selected_modelled();
        let kept = self.modeller.model.clone();
        let mut done: Vec<ElementId> = Vec::new();
        let elements: Vec<Element> = ids.iter().filter_map(|id| self.modeller.model.get(*id).cloned()).collect();
        for element in elements {
            let Some((provider, _)) = served(&element) else { continue };
            let Some(shape) = provider.retype(self, &element, id) else { continue };
            if shape == element.shape {
                continue;
            }
            let mut retyped = element.clone();
            retyped.shape = shape;
            if let Err(refusal) = self.modeller.model.replace(retyped) {
                self.modeller.model = kept;
                self.modeller.refusal = Some(refusal);
                return;
            }
            done.push(element.id);
        }
        self.modeller.refusal = None;
        if !done.is_empty() {
            self.joins_follow(&done);
            self.show_modelled();
        }
        self.select_modelled_all(&ids);
    }

    /// The loose values of the selected elements made a type of the project's library, which
    /// they then hold.
    fn make_type(&mut self) {
        let Some(first) = self.selected_modelled().first().and_then(|id| self.modeller.model.get(*id)).cloned() else { return };
        let Some((provider, _)) = served(&first) else { return };
        let mut library = self.library.clone();
        let Some(id) = provider.make(&mut library, &first) else { return };
        self.library = library;
        self.retype_selection(&id);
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
        }
    }

    /// The selector for the right pane: at its top, whatever is selected or placed.
    fn type_selector(&self, p: Palette, l: Language) -> Option<Widget<'_, Message>> {
        if !self.annotates {
            return None;
        }
        let choices = self.type_choices(l)?;
        Some(selector(p, l, &choices, self.modeller.type_select.as_deref()))
    }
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
        _ => false,
    }
}

/// The selector: the current type on a button that opens the list of the fitting types under it,
/// with a search above them.
pub fn selector<'a>(p: Palette, l: Language, c: &TypeChoices, open: Option<&str>) -> Widget<'a, Message> {
    let name = match &c.current {
        Current::Type(choice) => choice.name.clone(),
        Current::Own => l.text("Eigen (geen type)", "Own (no type)").to_string(),
        Current::Various => l.text("Verschillend", "Various").to_string(),
    };
    let on = c.off.is_none();
    let shown = if on { format!("{name}  ▾") } else { name.clone() };
    let head = button(text(shown).size(12).wrapping(Wrapping::None)).padding([3, 8]).width(Fill).style(move |_, s| p.row_button(s)).on_press_maybe(on.then_some(Message::TypeSelect(TypeSelectMessage::Toggle)));
    let head = a11y::named(head, a11y::Role::Button, l.text("Type", "Type"));
    let mut rows: Column<'a, Message> = column![head].spacing(4);
    if let Some(why) = &c.off {
        rows = rows.push(text(why.clone()).size(11).color(p.text_muted).wrapping(Wrapping::Word));
    }
    if let (true, Some(typed)) = (on, open) {
        let search = text_input(l.text("Zoek types…", "Search types…"), typed).size(12).padding([2, 6]).on_input(|t| Message::TypeSelect(TypeSelectMessage::Search(t)));
        let wanted = typed.trim().to_lowercase();
        let mut list = Column::new().spacing(1);
        for choice in c.options.iter().filter(|o| wanted.is_empty() || o.name.to_lowercase().contains(&wanted)) {
            let picked = matches!(&c.current, Current::Type(t) if t.id == choice.id);
            let item = button(text(choice.name.clone()).size(12).wrapping(Wrapping::Word)).padding([2, 8]).width(Fill).style(move |_, s| p.ribbon_button(picked, s)).on_press(Message::TypeSelect(TypeSelectMessage::Pick(choice.id.clone())));
            list = list.push(item);
        }
        rows = rows.push(search).push(container(scrollable(list)).max_height(220));
    }
    if c.can_make {
        let make = button(text(l.text("Maak type", "Make type")).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::TypeSelect(TypeSelectMessage::Make));
        rows = rows.push(make);
    }
    container(rows).padding([2, 8]).into()
}
