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
use bim_library::{Lang, Library, LinearRole, LinearType, ProfileShape, Role};
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, scrollable, text, text_input, Column};
use iced::{Element as Widget, Fill};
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
}

/// The providers, in the order they are asked.
pub static PROVIDERS: [&dyn TypeProvider; 4] = [&BuildUps, &Linears, &Systems, &Dimensions];

/// `e` as another element with `shape`.
fn reshaped(e: &Element, shape: Shape) -> Retyped {
    Retyped::Element(Element { shape, ..e.clone() })
}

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
    fn category(&self, s: &Subject) -> Option<String> {
        buildup_role(&s.element()?.shape).map(|r| r.name().to_string())
    }
    fn options(&self, app: &App, category: &str, l: Language) -> Vec<Choice> {
        let Some(role) = Role::ALL.into_iter().find(|r| r.name() == category) else { return Vec::new() };
        app.buildup_choices(role, l)
    }
    fn current(&self, _: &App, s: &Subject) -> Option<String> {
        match &s.element()?.shape {
            Shape::Planar(p) => p.build_up.as_ref().map(|b| b.id.clone()),
            _ => None,
        }
    }
    fn retype(&self, app: &App, s: &Subject, id: &str) -> Option<Retyped> {
        let e = s.element()?;
        let Shape::Planar(p) = &e.shape else { return None };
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
    fn category(&self, s: &Subject) -> Option<String> {
        linear_role(s.element()?).map(|r| format!("{r:?}"))
    }
    fn options(&self, app: &App, category: &str, l: Language) -> Vec<Choice> {
        let all = [LinearRole::Column, LinearRole::Beam, LinearRole::Member, LinearRole::Mullion, LinearRole::Skirting, LinearRole::Pile];
        all.into_iter().find(|r| format!("{r:?}") == category).map_or_else(Vec::new, |role| app.linear_choices(role, l))
    }
    fn current(&self, app: &App, s: &Subject) -> Option<String> {
        let e = s.element()?;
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
        let profile = ProfileDef::steel(id).or_else(|| suite_app::app::type_follow::linear_profile(&app.library, id))?;
        Some(reshaped(e, Shape::Linear(LinearDef { profile, ..l.clone() })))
    }
    fn can_make(&self, s: &Subject) -> bool {
        s.element().is_some_and(|e| matches!(&e.shape, Shape::Linear(l) if matches!(l.profile, ProfileDef::Rectangle { .. } | ProfileDef::Circle { .. })))
    }
    fn make(&self, library: &mut Library, s: &Subject) -> Option<String> {
        let e = s.element()?;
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
}

/// The provider and category of `s`.
fn served(s: &Subject) -> Option<(&'static dyn TypeProvider, String)> {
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
        Subject::Grid(_) => return l.text("Stramien", "Grid line").to_string(),
        Subject::Foreign => return l.text("Onderdeel van een geopend bestand", "Part of an opened file").to_string(),
    };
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
        let subjects = self.subjects();
        let first = subjects.first()?;
        let category = name_of(self, first, l);
        let off = |why: String, current: Current| Some(TypeChoices { current, options: Vec::new(), off: Some(why), category: category.clone(), can_make: false, tool: false });
        let Some((provider, key)) = served(first) else {
            let why = format!("{} {}", l.text("Nog geen types voor:", "No types yet for:"), category.to_lowercase());
            return off(why, Current::Own);
        };
        let same = subjects.iter().all(|s| served(s).is_some_and(|(p, k)| std::ptr::addr_eq(p, provider) && k == key));
        if !same {
            return off(l.text("Er zijn verschillende soorten elementen geselecteerd", "Different kinds of element are selected").to_string(), Current::Various);
        }
        let options = provider.options(self, &key, l);
        let held: Vec<Option<String>> = subjects.iter().map(|s| provider.current(self, s)).collect();
        let current = match held.first().cloned().flatten() {
            _ if held.iter().any(|h| *h != held[0]) => Current::Various,
            Some(id) => Current::Type(options.iter().find(|c| c.id.as_deref() == Some(id.as_str())).cloned().unwrap_or(Choice { name: id.clone(), id: Some(id) })),
            None => Current::Own,
        };
        let can_make = held.iter().all(Option::is_none) && subjects.iter().all(|s| provider.can_make(s));
        Some(TypeChoices { current, options, off: None, category, can_make, tool: false })
    }

    /// What is selected: the modelled elements, else the mark picked on the drawing shown, else
    /// the grid line picked, else a part of an opened file. The one place the selector asks.
    fn subjects(&self) -> Vec<Subject<'_>> {
        let elements: Vec<Subject> = self.selected_modelled().iter().filter_map(|id| self.modeller.model.get(*id)).map(Subject::Element).collect();
        if !elements.is_empty() {
            return elements;
        }
        if let Some((view, k)) = self.picked_dimension() {
            return vec![Subject::Mark(Mark::Dimension(view, k))];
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
        if self.selected.is_some() || self.draft_pick.is_some() {
            return vec![Subject::Foreign];
        }
        Vec::new()
    }

    /// Every selected element made again as type `id`, as one step; the selection stays.
    fn retype_selection(&mut self, id: &str) {
        let ids = self.selected_modelled();
        let kept = self.modeller.model.clone();
        let mut done: Vec<ElementId> = Vec::new();
        let planned: Vec<Retyped> = {
            let subjects = self.subjects();
            subjects.iter().filter_map(|s| served(s)?.0.retype(self, s, id)).collect()
        };
        let mut marks: Vec<Box<dyn FnOnce(&mut App)>> = Vec::new();
        for retyped in planned {
            match retyped {
                Retyped::Mark(change) => marks.push(change),
                Retyped::Element(retyped) => {
                    if self.modeller.model.get(retyped.id) == Some(&retyped) {
                        continue;
                    }
                    let at = retyped.id;
                    if let Err(refusal) = self.modeller.model.replace(retyped) {
                        self.modeller.model = kept;
                        self.modeller.refusal = Some(refusal);
                        return;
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
    }

    /// The loose values of the selected elements made a type of the project's library, which
    /// they then hold.
    fn make_type(&mut self) {
        let Some(id) = ({
            let subjects = self.subjects();
            let Some((first, (provider, _))) = subjects.first().and_then(|s| Some((s, served(s)?))) else { return };
            let mut library = self.library.clone();
            let made = provider.make(&mut library, first);
            made.map(|id| (id, library))
        }) else { return };
        let (id, library) = id;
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
