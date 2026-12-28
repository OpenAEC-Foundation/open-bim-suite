//! Library, the product: the libraries a project draws on, by what they hold.
//!
//! The left pane has a search field, the source (the general library every project starts with,
//! the content of a country, the house style of a company, the library of the open project) and
//! a tree of what that source holds, by the kind of thing: materials; planar elements (walls,
//! floors, roofs, ceilings); linear elements by their role, with the steel table; systems by
//! their group; the drawing standard (kinds of drawing, scales, line styles, line weights, text
//! styles); the hatches (the signs of NEN 47, the suite's own coloured ones, and what each kind
//! of material is drawn with); a company's house style.
//!
//! The page shows the things of the category picked as tiles, each with a look at it: a
//! material's hatch and colour, a build-up's section, a profile's outline, a system's face, a
//! line as a pen and a line style draw it. A click on a tile of the project opens it in its
//! editor in the right pane. A click on a tile of another library shows it there, with a button
//! that makes a copy of it in the project to edit. The last tile makes a new one.
//!
//! A search looks in every library at once and shows what it finds as the same tiles; a click
//! on one shows it where it lives.
//!
//! The page has a tab 3D: the build-up, the linear type, the steel profile or the system picked,
//! as solids that a drag turns and that can be pulled apart layer by layer (`solid_view`).
//!
//! The page has a tab IFCX too: the things of the category as the file keeps them, each the
//! node the library, the drawing standard or the hatch catalogue writes for it, to read and to
//! copy. A click on a node's name picks the thing, as a click on its tile does; the one picked
//! stands first.

// the core of the application, under the paths the code of the product has always used
use suite_app::*;

/// The extension traits of this product, under the path the code has always used them by.
#[allow(unused_imports)]
pub(crate) mod ext {
    pub(crate) use super::*;
    pub(crate) mod library {
        pub(crate) use crate::{BuildupsExt, CodesExt, ConnectionsExt, DrawingSetsExt, ExplorerTabExt, HouseExt, MaterialsExt, LibraryExt, ObjectsExt, OnlineExt, ProfilesExt, LibraryServicesExt, SolidViewExt, StandardsExt, SystemsExt, ViewTemplatesExt};
    }
}

pub mod explorer_tab;
pub use explorer_tab::ExplorerTabExt;
pub mod buildups;
pub use buildups::BuildupsExt;
pub mod codes;
pub use codes::CodesExt;
pub mod compare;
pub use compare::CompareExt;
pub mod connections;
pub use connections::ConnectionsExt;
pub mod drawing_sets;
pub use drawing_sets::DrawingSetsExt;
pub mod house;
pub use house::HouseExt;
pub mod house_block;
pub mod house_sample;
pub mod materials;
pub use materials::MaterialsExt;
pub mod prices;
pub use prices::PricesExt;
pub mod objects;
pub use objects::ObjectsExt;
pub mod online;
pub use online::OnlineExt;
pub mod free_shape;

pub mod profiles;
pub use profiles::ProfilesExt;
pub mod services;
pub use services::LibraryServicesExt;
pub mod sets;
pub use sets::SetsExt;
pub mod standards;
mod steps;
pub use standards::StandardsExt;
pub mod systems;
pub use systems::SystemsExt;
pub mod view_templates;
pub use view_templates::ViewTemplatesExt;
pub(crate) mod solid_view;
pub use solid_view::SolidViewExt;


use crate::buildups::BuildUpMessage;
use crate::materials::MaterialMessage;
use crate::profiles::ProfileMessage;
use crate::standards::{Setting, StandardMessage};
use crate::systems::SystemMessage;
use crate::app::{App, Message, FONT, FONT_BOLD};
use crate::theme::Palette;
use bim_library::hatch::{self, Hatch};
use bim_library::link::LinkKind;
use bim_library::profile::steel_profiles;
use bim_library::{DrawingStandard, HatchKind, HatchPattern, HatchSet, Library, LinearRole, Role, SystemGroup};
use iced::mouse;
use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::widget::text::Wrapping;
use iced::widget::{button, canvas as canvas_widget, column, container, row, scrollable, text, text_input, Column};
use iced::{Center, Color, Element, Fill, Point, Rectangle, Size, Task};
use openaec_ui::design::a11y;
use openaec_ui::Language;
use std::sync::OnceLock;

pub use crate::app::kinds::library::base::Source;

pub use crate::app::kinds::library::base::Country;

pub use crate::app::kinds::library::base::Category;

/// What a category stands under in the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Heading {
    Materials,
    Planar,
    Linear,
    Systems,
    Standard,
    Hatches,
    Objects,
    Connections,
    Services,
    Components,
    Lod,
    Codes,
    Sets,
    Online,
    House,
}

impl Heading {
    pub fn label(self, l: Language) -> &'static str {
        match self {
            Heading::Materials => l.text("Materialen", "Materials"),
            Heading::Planar => l.text("Vlakvormige elementen", "Planar elements"),
            Heading::Linear => l.text("Staafvormige elementen", "Linear elements"),
            Heading::Systems => l.text("Systemen", "Systems"),
            Heading::Standard => l.text("Tekenstandaard", "Drawing standard"),
            Heading::Hatches => l.text("Arceringen", "Hatches"),
            Heading::Codes => l.text("Coderingen", "Classification"),
            Heading::Sets => l.text("Annotatie", "Annotation"),
            Heading::Objects => l.text("Objecten", "Objects"),
            Heading::Connections => l.text("Verbindingen", "Connections"),
            Heading::Services => l.text("Kanalen en leidingen", "Ducts and pipes"),
            Heading::Components => l.text("2D-componenten", "2D components"),
            Heading::Lod => l.text("Uitwerkingsniveau", "Level of development"),
            Heading::Online => l.text("Online", "Online"),
            Heading::House => l.text("Huisstijl", "House style"),
        }
    }
}

pub use crate::app::kinds::library::base::Page;

pub use crate::app::kinds::library::base::LibrariesView;

pub use crate::app::kinds::library::base::LibrariesMessage;

/// What the right pane of the Project page edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Editor {
    Material,
    BuildUp,
    Profile,
    System,
    Code,
}

pub use crate::app::kinds::library::base::Shelf;

pub use crate::app::kinds::library::base::Item;

/// Something found: its name, what kind of thing it is, where it is from, and the thing itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub name: String,
    pub kind: &'static str,
    pub place: &'static str,
    pub item: Item,
}

/// The general library: what every project starts with, and the connectors of the catalogue.
pub fn general() -> &'static Library {
    static GENERAL: OnceLock<Library> = OnceLock::new();
    GENERAL.get_or_init(Library::general)
}

/// The Dutch library: the types of the INB template, with them the materials and the types of
/// one material of Project Ocondat that the template lacks, and the usual Dutch layered
/// build-ups.
fn inb() -> &'static Library {
    static INB: OnceLock<Library> = OnceLock::new();
    INB.get_or_init(bim_library::dutch::library)
}

/// How large the tile of a catalogue hatch shows on a look.
pub(crate) const HATCH_LOOK_SCALE: f32 = HatchLook::SCALE;

/// How wide a tile of the page is, and how high the look at its thing.
pub const TILE: f32 = 184.0;
const LOOK: f32 = 72.0;
/// How high a tile is: its look, up to three lines of its name and a line about it.
const TILE_HEIGHT: f32 = LOOK + 84.0;

/// The frame of a tile: the picked one in the accent colour.
fn tile_frame(p: Palette, on: bool) -> container::Style {
    container::Style { background: Some(p.surface.into()), border: iced::Border { color: if on { p.accent } else { p.border }, width: if on { 2.0 } else { 1.0 }, radius: 6.0.into() }, ..Default::default() }
}

/// A tile of the page: a look at one thing, its name and a line about it; `on` when it is the
/// one picked. A click sends `press`; a tile without one only shows.
pub(crate) fn tile<'a>(p: Palette, look: Element<'a, Message>, name: String, about: String, on: bool, press: Option<Message>) -> Element<'a, Message> {
    let spoken = name.clone();
    let body = column![
        container(look).width(Fill).height(LOOK).align_y(Center).clip(true),
        text(name).size(12).font(FONT_BOLD).color(p.text).wrapping(Wrapping::WordOrGlyph),
        text(about).size(10).color(p.text_muted).wrapping(Wrapping::WordOrGlyph),
    ]
    .spacing(4);
    let framed = container(body).width(TILE).height(TILE_HEIGHT).padding(8).clip(true).style(move |_| tile_frame(p, on));
    match press {
        Some(message) => a11y::named(button(framed).padding(0).style(move |_, s| p.row_button(s)).on_press(message), a11y::Role::Button, spoken),
        None => framed.into(),
    }
}

/// The last tile of a category of the project: it makes one more.
pub(crate) fn tile_more<'a>(p: Palette, label: &'static str, message: Message) -> Element<'a, Message> {
    let body = container(text(label).size(13).color(p.accent)).width(TILE).height(TILE_HEIGHT).align_x(Center).align_y(Center).style(move |_| container::Style { border: iced::Border { color: p.border, width: 1.0, radius: 6.0.into() }, ..Default::default() });
    a11y::named(button(body).padding(0).style(move |_, s| p.row_button(s)).on_press(message), a11y::Role::Button, label)
}

#[easy_ext::ext(LibraryExt)]
pub impl App {
    /// Takes what nothing in the project uses out of its library: not an element, a file's member
    /// that got a type here, a design option or a drawing. One step to take back; the status bar
    /// says how many went.
    fn purge_library(&mut self) {
        use bim_library::purge::texts;
        let mut used: std::collections::HashSet<String> = self.modeller.member_types.values().cloned().collect();
        for e in self.modeller.model.iter() {
            used.extend(texts(e));
        }
        used.extend(texts(&self.modeller.options));
        used.extend(texts(&self.document.ifcx_drawing_nodes()));
        let gone = self.library.purge(used);
        if gone > 0 {
            self.edit_none();
        }
        let l = crate::app::generated_language();
        self.status = crate::app::Status::Loaded(match gone {
            0 => l.text("Er zijn geen ongebruikte typen of materialen", "There are no unused types or materials").to_string(),
            n => l.text("{n} ongebruikte typen en materialen verwijderd", "{n} unused types and materials removed").replace("{n}", &n.to_string()),
        });
    }

    fn libraries_update(&mut self, message: LibrariesMessage) -> Task<Message> {
        match message {
            LibrariesMessage::Source(source) => {
                self.edit_none();
                self.libraries = LibrariesView { source, country: self.libraries.country, page: self.libraries.page, apart: self.libraries.apart, ..LibrariesView::default() };
            }
            LibrariesMessage::Country(country) => {
                self.edit_none();
                self.libraries = LibrariesView { source: Source::Country, country, page: self.libraries.page, apart: self.libraries.apart, ..LibrariesView::default() };
            }
            LibrariesMessage::Search(query) => self.libraries.query = query,
            LibrariesMessage::Open(setting) => {
                self.edit_none();
                self.libraries = LibrariesView { source: Source::Country, country: Country::Netherlands, category: Some(Category::of_setting(&setting)), page: self.libraries.page, apart: self.libraries.apart, ..LibrariesView::default() };
                return self.standard_update(StandardMessage::Pick(setting));
            }
            LibrariesMessage::Category(category) => {
                self.edit_none();
                self.libraries.query.clear();
                self.set_category(category);
            }
            LibrariesMessage::Page(page) => self.libraries.page = page,
            LibrariesMessage::Apart(apart) => self.libraries.apart = apart,
            LibrariesMessage::Beside(other) => self.libraries.beside = other,
            LibrariesMessage::Purge => self.purge_library(),
            LibrariesMessage::Copy(text) => return iced::clipboard::write(text),
            LibrariesMessage::Look(item) => {
                let place = |shelf: Shelf| match shelf {
                    Shelf::General => (Source::General, self.libraries.country),
                    Shelf::Netherlands => (Source::Country, Country::Netherlands),
                    Shelf::Project => (Source::Project, self.libraries.country),
                };
                let found = match &item {
                    Item::Material(shelf, _) => Some((place(*shelf), Category::Materials)),
                    Item::BuildUp(shelf, id) => self.shelf(*shelf).buildup(id).map(|b| (place(*shelf), Category::Planar(b.role))),
                    Item::Linear(shelf, id) => self.shelf(*shelf).linear_type(id).map(|t| (place(*shelf), Category::Linear(t.role))),
                    Item::System(shelf, id) => self.shelf(*shelf).system_type(id).map(|t| (place(*shelf), Category::Systems(t.group))),
                    Item::Steel(_) => Some(((Source::General, self.libraries.country), Category::Steel)),
                    Item::Setting(_) => None,
                    // (in the source shown when it has the hatch's set, else in the Netherlands')
                    Item::Hatch(key) => hatch::hatch(key).map(|h| {
                        let category = Category::HatchSet(h.set);
                        let here = self.library_tree().iter().any(|(_, categories)| categories.iter().any(|(c, _)| *c == category));
                        (if here { (self.libraries.source, self.libraries.country) } else { (Source::Country, Country::Netherlands) }, category)
                    }),
                    Item::Component(id) => component_series(id).map(|series| ((Source::Country, Country::Netherlands), Category::Components(series))),
                    Item::Kept(shelf, category, _) => Some((place(*shelf), *category)),
                };
                if let Some(((source, country), category)) = found {
                    self.edit_none();
                    self.libraries = LibrariesView { source, country, query: String::new(), category: None, looked: None, page: self.libraries.page, apart: self.libraries.apart, beside: None };
                    self.set_category(category);
                    // (what has a pane of its own is picked there)
                    match item {
                        Item::Kept(shelf, category, key) => return self.pick_kept(shelf, category, key),
                        item => self.libraries.looked = Some(item),
                    }
                }
            }
        }
        Task::none()
    }

    /// Picks thing `key` of `category`, of the kinds with a pane of their own for every library.
    fn pick_kept(&mut self, shelf: Shelf, category: Category, key: String) -> Task<Message> {
        match category {
            Category::Objects(_) => self.object_update(crate::objects::ObjectMessage::Pick(key)),
            Category::Connections(_) => self.connection_update(crate::connections::ConnectionMessage::Pick(key)),
            Category::Services(_) => self.service_update(crate::services::ServiceMessage::Pick(key)),
            Category::Covers => self.service_update(crate::services::ServiceMessage::PickCover(key)),
            Category::DrawingSets => self.drawing_set_update(crate::drawing_sets::DrawingSetMessage::Pick(key)),
            Category::ViewTemplates => self.view_template_update(crate::view_templates::ViewTemplateMessage::Pick(key)),
            // (only the project's codes are edited: another library's page shows the code)
            Category::Codes if shelf == Shelf::Project => return self.code_update(crate::codes::CodeMessage::Pick(key)),
            _ => {}
        }
        Task::none()
    }

    /// The panes of the kinds that show a picked thing of every library let go of it, with what
    /// was being typed there: the next thing picked starts afresh.
    fn let_go_of_kept(&mut self) {
        self.object_view = Default::default();
        (self.connection_view.picked, self.connection_view.draft, self.connection_view.refused) = (None, None, None);
        self.service_view = Default::default();
        self.drawing_set_view = Default::default();
        self.view_template_view = Default::default();
    }

    /// One editor at a time in the right pane: the others let go of what they had picked.
    fn edit_only(&mut self, editor: Editor) {
        self.let_go_of_kept();
        if editor != Editor::Material {
            self.material_view.picked = None;
        }
        if editor != Editor::BuildUp {
            self.buildup_view.picked = None;
        }
        if editor != Editor::Profile {
            self.profile_view.picked = None;
        }
        if editor != Editor::System {
            self.system_view.picked = None;
        }
        if editor != Editor::Code {
            self.code_view.picked = None;
        }
    }

    /// Nothing is picked to edit or to set: another source or another category shows.
    fn edit_none(&mut self) {
        self.material_view.picked = None;
        self.buildup_view.picked = None;
        self.profile_view.picked = None;
        self.system_view.picked = None;
        self.code_view.picked = None;
        self.standard_view.picked = None;
        self.let_go_of_kept();
        self.follow_refused.clear();
    }

    /// The tiles of `category` show; the editor of its kind of type makes its next one of that
    /// role or group.
    fn set_category(&mut self, category: Category) {
        self.libraries.category = Some(category);
        self.libraries.looked = None;
        match category {
            Category::Planar(role) => self.buildup_view.role = Some(role),
            Category::Linear(role) => self.profile_view.role = Some(role),
            Category::Systems(group) => self.system_view.group = Some(group),
            _ => {}
        }
    }

    /// The project's library shows, at `category`, with nothing searched for: where what is
    /// picked to edit lives.
    fn show_in_project(&mut self, category: Category) {
        self.libraries = LibrariesView { source: Source::Project, country: self.libraries.country, page: self.libraries.page, apart: self.libraries.apart, ..LibrariesView::default() };
        self.set_category(category);
    }

    /// After a step of the history put the library or the drawing standard back as it was: what
    /// was being typed in an editor is forgotten (its fields show what is there now), and an
    /// editor lets go of what is no longer there.
    fn settle_library_editors_impl(&mut self) {
        let library = &self.library;
        let material = &mut self.material_view;
        (material.name, material.hex, material.in_use, material.from, material.standard) = (None, None, None, None, None);
        (material.props, material.props_refused) = (None, None);
        (material.price, material.price_refused) = (None, None);
        (material.maker, material.maker_refused) = (None, None);
        self.price_view = Default::default();
        self.sets_view = Default::default();
        material.picked = material.picked.take().filter(|key| library.material(key).is_some());
        let buildup = &mut self.buildup_view;
        (buildup.draft, buildup.refused) = (None, None);
        buildup.picked = buildup.picked.take().filter(|id| library.buildup(id).is_some());
        let profile = &mut self.profile_view;
        (profile.draft, profile.refused) = (None, None);
        profile.picked = profile.picked.take().filter(|id| library.linear_type(id).is_some());
        self.view_template_view.typing = None;
        self.view_template_view.classes = None;
        self.view_template_view.picked = self.view_template_view.picked.take().filter(|key| self.libraries.source != Source::Project || library.view_template(key).is_some());
        // (a drawing set's typed fields are its values again; one taken back is not picked)
        self.drawing_set_view.typing = None;
        self.drawing_set_view.picked = self.drawing_set_view.picked.take().filter(|key| self.libraries.source != Source::Project || library.drawing_set(key).is_some());
        let system = &mut self.system_view;
        (system.draft, system.refused) = (None, None);
        system.picked = system.picked.take().filter(|id| library.system_type(id).is_some());
        let code = &mut self.code_view;
        (code.draft, code.refused, code.in_use) = (None, None, None);
        code.picked = code.picked.take().filter(|of| library.code(of).is_some());
        // (an object picked of another library stays picked; one that is gone shows the hint)
        (self.object_view.draft, self.object_view.refused) = (None, None);
        (self.connection_view.draft, self.connection_view.refused) = (None, None);
        (self.service_view.draft, self.service_view.refused) = (None, None);
        // (a layer that is gone shows no fields: the face does)
        let layers = system.picked.as_deref().and_then(|id| library.system_type(id)).map_or(0, |t| t.layers.len());
        if matches!(system.part, crate::systems::Part::Layer(k) if k >= layers) {
            system.part = crate::systems::Part::Face;
        }
        let standard = &mut self.standard_view;
        (standard.draft, standard.refused) = (None, None);
        self.follow_refused.clear();
    }

    /// Notes that type `id` of the project's library was taken from the type `source_id` of a
    /// shelf: it follows that library from now on (see `bim_library::link`). A type taken from
    /// the project's own shelf has no link.
    fn note_taken(&mut self, shelf: Shelf, source_id: &str, id: &str) {
        let key = match shelf {
            Shelf::General => bim_library::link::GENERAL,
            Shelf::Netherlands => bim_library::link::NETHERLANDS,
            Shelf::Project => return,
        };
        if let Some(from) = bim_library::link::source(key) {
            self.library.link_taken(key, from, source_id, id);
        }
    }

    /// The library of a shelf.
    fn shelf(&self, shelf: Shelf) -> &Library {
        match shelf {
            Shelf::General => general(),
            Shelf::Netherlands => inb(),
            Shelf::Project => &self.library,
        }
    }

    /// The shelf of types the source shown has, if it has one: the general library, the Dutch
    /// template's, or the project's.
    fn shown_shelf(&self) -> Option<Shelf> {
        match (self.libraries.source, self.libraries.country) {
            (Source::General, _) => Some(Shelf::General),
            (Source::Country, Country::Netherlands) => Some(Shelf::Netherlands),
            (Source::Project, _) => Some(Shelf::Project),
            _ => None,
        }
    }

    /// The drawing standard the hatches of the source shown follow, and its name: of the project
    /// the hatch standard chosen for it, which its drawings hatch by.
    fn shown_hatches(&self, lang: bim_library::Lang) -> (DrawingStandard, &str) {
        match self.libraries.source {
            Source::Country => (self.libraries.country.standard(), self.libraries.country.standard_name()),
            // (what the chosen one has no hatch for is drawn by its kind)
            Source::Project => (crate::hatching::by_kind(&self.library), self.library.hatch_standard().map_or(Country::Netherlands.standard_name(), |s| s.name(lang))),
            _ => (DrawingStandard::Iso128, "ISO 128"),
        }
    }

    /// The hatch of a kind of material as the project's drawings show it: that of the material
    /// which stands for the kind, under the hatch standard chosen. None where that standard gives
    /// it none, and for another source.
    fn chosen_hatch(&self, kind: HatchKind) -> Option<&'static Hatch> {
        let key = crate::materials::hatch_material(kind);
        let material = self.library.material(key).or_else(|| general().material(key))?;
        self.library.hatch_standard().filter(|_| self.libraries.source == Source::Project)?.of(material).cut_hatch()
    }

    /// How many things the source shown has of `category`.
    fn category_count(&self, category: Category) -> usize {
        let library = self.shown_shelf().map(|shelf| self.shelf(shelf));
        let of = |count: &dyn Fn(&Library) -> usize| library.map_or(0, count);
        match category {
            Category::Materials => of(&|lib| lib.materials.len()),
            Category::Planar(role) => of(&|lib| lib.buildups_of(role).count()),
            Category::Linear(role) => of(&|lib| lib.linear_types_of(role).count()),
            Category::Steel => steel_profiles().len(),
            Category::Systems(group) => of(&|lib| lib.system_types_of(group).count()),
            Category::Kinds => self.standard.kinds.len(),
            Category::Scales => self.standard.scales.len(),
            Category::LinePatterns => self.standard.line_patterns.len(),
            Category::Pens => self.standard.pens.len(),
            Category::LineStyles => self.standard.line_styles.len(),
            Category::TextStyles => self.standard.text_styles.len(),
            Category::HatchSet(set) => hatch::of(set).count(),
            Category::Hatches => HatchKind::ALL.len(),
            Category::Codes => of(&|lib| lib.codes.len()),
            Category::DrawingSets => of(&|lib| lib.drawing_sets.len()),
            Category::ViewTemplates => of(&|lib| lib.view_templates.len()),
            Category::Objects(group) => of(&|lib| lib.object_types_of(group).count()),
            Category::Connections(family) => of(&|lib| lib.connection_types_of(family).count()),
            Category::Services(carrier) => of(&|lib| lib.service_types_of(carrier).count()),
            Category::Covers => of(&|lib| lib.cover_types.len()),
            Category::Components(series) => bim_library::component::series().get(usize::from(series)).map_or(0, |s| s.components.len()),
            Category::Lod(lod) => of(&|lib| bim_library::remote::levels(lib)[bim_library::lod::Lod::ALL.iter().position(|l| *l == lod).unwrap_or(0)]),
            Category::Online => self.online.index.as_ref().map_or(0, |index| index.libraries.len()),
            Category::Colours => self.house.colours.len(),
            Category::Fonts => 2,
            Category::Sheets => self.house.sheets.len(),
        }
    }

    /// What the source shown holds, as the tree lists it: its headings, each with its categories
    /// and how many things each has. A source's own library gives the planar roles and the
    /// system groups in full (a new one can be made in each); of the linear roles the columns,
    /// the beams and the piles, and the others that have a type.
    fn library_tree(&self) -> Vec<(Heading, Vec<(Category, usize)>)> {
        let view = &self.libraries;
        let counted = |categories: Vec<Category>| -> Vec<(Category, usize)> { categories.into_iter().map(|category| (category, self.category_count(category))).collect() };
        let standard = || vec![Category::Kinds, Category::Scales, Category::LinePatterns, Category::Pens, Category::LineStyles, Category::TextStyles];
        // the hatches: NEN 47's signs where the Netherlands' content shows, the suite's own in
        // its general library too, and everywhere what each kind of material is drawn with
        let hatches = |sets: &[HatchSet]| -> (Heading, Vec<(Category, usize)>) { (Heading::Hatches, counted(sets.iter().map(|set| Category::HatchSet(*set)).chain([Category::Hatches]).collect())) };
        // the types of a library: all of the project's and the general library's kinds, of
        // another's only those it has
        let types = |whole: bool| -> Vec<(Heading, Vec<(Category, usize)>)> {
            let has = |list: Vec<(Category, usize)>| -> Vec<(Category, usize)> { list.into_iter().filter(|(category, count)| whole && !matches!(category, Category::Linear(role) if !matches!(role, LinearRole::Column | LinearRole::Beam | LinearRole::Pile)) || *count > 0).collect() };
            vec![
                (Heading::Materials, has(counted(vec![Category::Materials]))),
                (Heading::Planar, has(counted(Role::ALL.map(Category::Planar).to_vec()))),
                (Heading::Linear, has(counted(LinearRole::ALL.map(Category::Linear).to_vec()))),
                (Heading::Systems, has(counted(SystemGroup::ALL.map(Category::Systems).to_vec()))),
                (Heading::Objects, has(counted(bim_library::object::ObjectGroup::ALL.map(Category::Objects).to_vec()))),
                (Heading::Connections, has(counted(bim_library::connection::Family::ALL.map(Category::Connections).to_vec()))),
                (Heading::Services, has(counted(bim_library::service::Carrier::ALL.map(Category::Services).into_iter().chain([Category::Covers]).collect()))),
                (Heading::Lod, has(counted(bim_library::lod::Lod::ALL.map(Category::Lod).to_vec()))),
                (Heading::Codes, has(counted(vec![Category::Codes]))),
                (Heading::Sets, has(counted(vec![Category::ViewTemplates, Category::DrawingSets]))),
            ]
        };
        let steel = |tree: &mut Vec<(Heading, Vec<(Category, usize)>)>| {
            if let Some((_, linear)) = tree.iter_mut().find(|(heading, _)| *heading == Heading::Linear) {
                linear.extend(counted(vec![Category::Steel]));
            }
        };
        let mut tree = match view.source {
            Source::General => {
                let mut tree = types(true);
                steel(&mut tree);
                tree.push(hatches(&[HatchSet::OpenAec]));
                tree
            }
            Source::Country if view.country == Country::Netherlands => {
                let mut tree = vec![(Heading::Standard, counted(standard())), hatches(&HatchSet::ALL)];
                tree.extend(types(false));
                steel(&mut tree);
                // the generic 2D components of Project Ocondat, a category per series
                tree.push((Heading::Components, counted((0..bim_library::component::series().len()).filter_map(|at| u8::try_from(at).ok()).map(Category::Components).collect())));
                tree
            }
            Source::Country => {
                let mut tree = vec![hatches(&[])];
                if view.country.european_steel() {
                    tree.push((Heading::Linear, counted(vec![Category::Steel])));
                }
                tree
            }
            Source::Company => vec![(Heading::House, counted(vec![Category::Colours, Category::Fonts, Category::Sheets]))],
            Source::Project => {
                let mut tree = types(true);
                steel(&mut tree);
                tree.push((Heading::Standard, counted(standard())));
                tree.push(hatches(&HatchSet::ALL));
                tree.push((Heading::Online, counted(vec![Category::Online])));
                tree
            }
        };
        tree.retain(|(_, categories)| !categories.is_empty());
        tree
    }

    /// The category whose tiles show: the one picked in the tree while the source has it, else
    /// the first the source has.
    fn category(&self) -> Category {
        let tree = self.library_tree();
        let has = |category: &Category| tree.iter().any(|(_, categories)| categories.iter().any(|(c, _)| c == category));
        self.libraries.category.filter(has).or_else(|| tree.first().and_then(|(_, categories)| categories.first()).map(|(category, _)| *category)).unwrap_or(Category::Materials)
    }

    /// What `query` finds in every library and in the drawing standard, by name, code or key, by
    /// its name in another language or by another word for the same (see `bim_library::search`):
    /// what holds it as it is typed first, of those the project's own first, and nothing twice.
    /// From two letters on, at most 60.
    fn library_search(&self, query: &str, l: Language) -> Vec<Found> {
        use bim_library::search::{Hit, Query};
        if query.trim().chars().count() < 2 {
            return Vec::new();
        }
        let query = Query::new(query);
        let lang = crate::explorer_tab::lang(l);
        let mut found: Vec<(Hit, Found)> = Vec::new();
        let mut listed: std::collections::HashSet<(&'static str, String)> = std::collections::HashSet::new();
        // `own` are the words it is listed by, `more` its names in other languages
        let mut look = |own: &[&str], more: &[&str], (kind, place): (&'static str, &'static str), once: bool, item: &dyn Fn() -> Item| {
            let Some(hit) = query.hit(own, more) else { return };
            let name = own.first().copied().unwrap_or_default().to_string();
            if !once || listed.insert((kind, name.clone())) {
                found.push((hit, Found { name, kind, place, item: item() }));
            }
        };
        let all = |names: &bim_library::Names| bim_library::Lang::ALL.map(|lang| names.get(lang).to_string()).join("\n");
        for (shelf, place) in [(Shelf::Project, Source::Project.label(l)), (Shelf::General, Source::General.label(l)), (Shelf::Netherlands, Country::Netherlands.label(l))] {
            let library = self.shelf(shelf);
            for material in &library.materials {
                look(&[material.name(lang), &material.key], &[&all(&material.names)], (l.text("Materialen", "Materials"), place), true, &|| Item::Material(shelf, material.key.clone()));
            }
            for role in Role::ALL {
                for (id, name) in library.names(role, lang) {
                    look(&[&name, id, library.buildup(id).and_then(|b| b.code.as_deref()).unwrap_or_default()], &[], (Category::Planar(role).label(l), place), true, &|| Item::BuildUp(shelf, id.to_string()));
                }
            }
            for role in LinearRole::ALL {
                for (id, name) in library.linear_names(role, lang) {
                    look(&[&name, id, library.linear_type(id).and_then(|t| t.code.as_deref()).unwrap_or_default()], &[], (l.text("Staaftypen", "Linear types"), place), true, &|| Item::Linear(shelf, id.to_string()));
                }
            }
            for group in SystemGroup::ALL {
                for (id, name) in library.system_names(group, lang) {
                    look(&[&name, id, library.system_type(id).and_then(|t| t.code.as_deref()).unwrap_or_default()], &[], (l.text("Systemen", "Systems"), place), true, &|| Item::System(shelf, id.to_string()));
                }
            }
            for o in &library.object_types {
                look(&[o.name(lang), &o.id, o.group.name(lang), o.code.as_deref().unwrap_or_default()], &[&all(&o.names)], (l.text("Objecten", "Objects"), place), true, &|| Item::Kept(shelf, Category::Objects(o.group), o.id.clone()));
            }
            for c in &library.connection_types {
                look(&[&c.name(lang), &c.id, c.family.name(lang)], &[], (l.text("Verbindingen", "Connections"), place), true, &|| Item::Kept(shelf, Category::Connections(c.family), c.id.clone()));
            }
            for s in &library.service_types {
                look(&[s.name(lang), &s.id, s.code.as_deref().unwrap_or_default()], &[&all(&s.names)], (l.text("Kanalen en leidingen", "Ducts and pipes"), place), true, &|| Item::Kept(shelf, Category::Services(s.carrier), s.id.clone()));
            }
            for c in &library.cover_types {
                look(&[&c.name(&library.materials, lang), &c.id], &[], (Category::Covers.label(l), place), true, &|| Item::Kept(shelf, Category::Covers, c.id.clone()));
            }
            for set in &library.drawing_sets {
                look(&[set.name(lang), &set.key], &[&all(&set.names)], (Category::DrawingSets.label(l), place), true, &|| Item::Kept(shelf, Category::DrawingSets, set.key.clone()));
            }
            for t in &library.view_templates {
                look(&[t.name(lang), &t.key], &[&all(&t.names)], (Category::ViewTemplates.label(l), place), true, &|| Item::Kept(shelf, Category::ViewTemplates, t.key.clone()));
            }
            for code in &library.codes {
                look(&[code.names.get(lang), &code.code], &[&all(&code.names)], (l.text("Coderingen", "Classification"), place), true, &|| Item::Kept(shelf, Category::Codes, code.code.clone()));
            }
        }
        let standard = &self.standard;
        let place = Country::Netherlands.label(l);
        for kind in &standard.kinds {
            look(&[kind.names.get(lang), &kind.code, &kind.key], &[&all(&kind.names)], (l.text("Tekeningsoorten", "Kinds of drawing"), place), true, &|| Item::Setting(Setting::Kind(kind.key.clone())));
        }
        for style in &standard.line_patterns {
            look(&[style.names.get(lang), &style.key], &[&all(&style.names)], (l.text("Lijnpatronen", "Line patterns"), place), true, &|| Item::Setting(Setting::LinePattern(style.key.clone())));
        }
        for style in &standard.line_styles {
            look(&[style.names.get(lang), &style.key], &[&all(&style.names)], (l.text("Lijnstijlen", "Line styles"), place), true, &|| Item::Setting(Setting::LineStyle(style.key.clone())));
        }
        for pen in &standard.pens {
            look(&[pen.names.get(lang)], &[&all(&pen.names)], (l.text("Lijndiktes", "Line weights"), place), true, &|| Item::Setting(Setting::Pen(pen.key.clone())));
        }
        // the hatches: by their name, their key, their set and the name of their sign (each set
        // has its own of a sign, so none is left out for its name)
        for h in hatch::catalogue() {
            let of_sign = hatch::sign(h.set, h.sign).map_or("", |s| s.name(lang));
            look(&[h.name(lang), &h.key, h.set.name(), of_sign], &[], (l.text("Arceringen", "Hatches"), h.set.name()), false, &|| Item::Hatch(h.key.clone()));
        }
        for c in bim_library::component::items() {
            look(&[&c.component.name, &c.component.id, c.series.title(lang)], &[], (l.text("2D-componenten", "2D components"), "Project Ocondat"), false, &|| Item::Component(c.component.id.clone()));
        }
        for steel in steel_profiles() {
            look(&[&steel.designation], &[], (l.text("Staalprofielen", "Steel profiles"), Source::General.label(l)), true, &|| Item::Steel(steel.designation.clone()));
        }
        found.sort_by_key(|(hit, _)| *hit);
        found.truncate(60);
        found.into_iter().map(|(_, found)| found).collect()
    }

    /// The left pane of the Library product: the search field, the sources (and under Country
    /// its countries), and the tree of what the source shown holds.
    fn libraries_pane(&self, p: Palette, l: Language) -> Element<'_, Message> {
        let view = &self.libraries;
        let chip = |label: &'static str, on: bool, message: LibrariesMessage| -> Element<'_, LibrariesMessage> {
            a11y::node(button(text(label).size(12).font(if on { FONT_BOLD } else { FONT }).color(if on { p.text } else { p.text_secondary })).padding([3, 8]).style(move |_, s| p.ribbon_button(on, s)).on_press(message), a11y::Node::new(a11y::Role::Tab, label).selected(on))
        };
        // the search field is the pane's own: it looks in every library at once
        let name = l.text("Zoeken in de bibliotheken…", "Search the libraries…");
        let search = openaec_ui::design::a11y::named(text_input(name, &view.query).on_input(LibrariesMessage::Search).size(12).padding([4, 8]), openaec_ui::design::a11y::Role::TextField, name);
        let sources = row(Source::ALL.map(|source| chip(source.label(l), view.source == source, LibrariesMessage::Source(source)))).spacing(2).wrap();
        let mut head = Column::new().spacing(6).push(search).push(sources);
        if view.source == Source::Country {
            head = head.push(row(Country::ALL.map(|country| chip(country.label(l), view.country == country, LibrariesMessage::Country(country)))).spacing(2).wrap());
        }
        // the tree: a heading and under it its categories, each with how many things it has
        let shown = self.category();
        let searching = view.query.trim().chars().count() >= 2;
        let mut tree = Column::new().spacing(1);
        for (heading, categories) in self.library_tree() {
            // (a heading over one category of the same name says nothing more)
            let alone = categories.len() == 1 && categories[0].0.label(l) == heading.label(l);
            if !alone {
                tree = tree.push(container(text(heading.label(l)).size(10).font(FONT_BOLD).color(p.text_muted)).padding(iced::Padding { top: 8.0, right: 6.0, bottom: 2.0, left: 6.0 }));
            }
            for (category, count) in categories {
                let on = category == shown && !searching;
                let line = row![
                    text(if on { "●" } else { "" }).size(8).color(p.accent).width(10),
                    text(category.label(l)).size(12).font(if on || alone { FONT_BOLD } else { FONT }).color(if on { p.text } else { p.text_secondary }).width(Fill).wrapping(Wrapping::None),
                    text(count.to_string()).size(11).color(p.text_muted),
                ]
                .spacing(4)
                .align_y(Center);
                let top = if alone { 8.0 } else { 0.0 };
                // (floors are a category of elements and one of systems: the heading tells them apart)
                let spoken = if alone { category.label(l).to_string() } else { format!("{} · {}", heading.label(l), category.label(l)) };
                let leaf = button(line).width(Fill).padding([4, 6]).style(move |_, s| if on { p.ribbon_button(true, s) } else { p.row_button(s) }).on_press(LibrariesMessage::Category(category));
                let leaf = a11y::node(leaf, a11y::Node::new(a11y::Role::Button, spoken).selected(on));
                tree = tree.push(container(leaf).padding(iced::Padding { top, right: 0.0, bottom: 0.0, left: if alone { 0.0 } else { 8.0 } }));
            }
        }

        let tree = container(tree).padding(iced::Padding { top: 0.0, right: 14.0, bottom: 0.0, left: 0.0 });
        Element::from(column![container(head).padding([2, 4]), scrollable(tree).height(Fill)].spacing(6)).map(Message::Libraries)
    }

    /// The right pane of the Library product: the editor of the tile picked of the project, the
    /// fields of the picked setting of the drawing standard, or a look at the tile picked of
    /// another library, with the way to edit a copy of it.
    fn library_side(&self, p: Palette, l: Language) -> Element<'_, Message> {
        let view = &self.libraries;
        let hint = |hint: &'static str| -> Element<'_, Message> { container(text(hint).size(12).color(p.text_muted).wrapping(Wrapping::Word)).padding(8).into() };
        // a pane taller than the window scrolls: a column that is given less room than it needs
        // squeezes what comes last together at the bottom
        fn scrolled(pane: Element<'_, Message>) -> Element<'_, Message> {
            // (room on the right for the bar, which lies over what it scrolls)
            scrollable(container(pane).padding(iced::Padding { right: 12.0, ..iced::Padding::ZERO }).width(Fill)).height(Fill).into()
        }
        if self.category().of_standard() && view.query.trim().chars().count() < 2 {
            return scrolled(self.standard_pane(p, l));
        }
        if self.category() == Category::Online && view.query.trim().chars().count() < 2 {
            return scrolled(self.online_pane(p, l));
        }
        if matches!(self.category(), Category::Objects(_)) && view.query.trim().chars().count() < 2 {
            if let Some(shelf) = self.shown_shelf() {
                return scrolled(self.with_sets(p, l, LinkKind::Object, self.object_view.picked.as_deref(), self.object_pane(p, l, self.shelf(shelf), shelf)));
            }
        }
        if let (Category::Connections(_), true, Some(shelf)) = (self.category(), view.query.trim().chars().count() < 2, self.shown_shelf()) {
            return scrolled(self.with_sets(p, l, LinkKind::Connection, self.connection_view.picked.as_deref(), self.connection_pane(p, l, self.shelf(shelf), shelf)));
        }
        if let (Category::Services(_), true, Some(shelf)) = (self.category(), view.query.trim().chars().count() < 2, self.shown_shelf()) {
            return scrolled(self.with_sets(p, l, LinkKind::Service, self.service_view.picked.as_deref(), self.service_pane(p, l, self.shelf(shelf), shelf)));
        }
        if let (Category::Covers, true, Some(shelf)) = (self.category(), view.query.trim().chars().count() < 2, self.shown_shelf()) {
            return scrolled(self.with_sets(p, l, LinkKind::Cover, self.service_view.cover.as_deref(), self.cover_pane(p, l, self.shelf(shelf), shelf)));
        }
        if self.category() == Category::ViewTemplates && view.query.trim().chars().count() < 2 {
            if let Some(library) = self.shown_shelf().map(|shelf| self.shelf(shelf)) {
                return scrolled(self.view_template_pane(p, l, library));
            }
        }
        if self.category() == Category::DrawingSets && view.query.trim().chars().count() < 2 {
            if let Some(library) = self.shown_shelf().map(|shelf| self.shelf(shelf)) {
                return scrolled(self.drawing_set_pane(p, l, library));
            }
        }
        if view.source == Source::Company && view.query.trim().chars().count() < 2 {
            return scrolled(self.house_pane(p, l));
        }
        if view.source == Source::Project {
            return match () {
                _ if self.material_view.picked.is_some() => scrolled(self.with_more(p, l, self.material_pane(p, l))),
                _ if self.profile_view.picked.is_some() => scrolled(self.with_more(p, l, self.profile_pane(p, l))),
                _ if self.buildup_view.picked.is_some() => scrolled(self.with_more(p, l, self.buildup_pane(p, l))),
                _ if self.system_view.picked.is_some() => scrolled(self.with_more(p, l, self.system_editor(p, l))),
                _ if self.code_view.picked.is_some() => scrolled(self.code_pane(p, l)),
                _ => hint(l.text("Klik een tegel om hem te bewerken. De laatste tegel maakt een nieuwe.", "Click a tile to edit it. The last tile makes a new one.")),
            };
        }
        match &view.looked {
            Some(item) => self.look_pane(p, l, item),
            None => hint(l.text("Klik een tegel om hem te bekijken. Bewerken doe je met een kopie in het project.", "Click a tile to look at it. To edit it, make a copy in the project.")),
        }
    }

    /// The right pane for a tile of a library that is not the project's: what it is, drawn and
    /// listed, and a button that makes a copy of it in the project to edit.
    fn look_pane(&self, p: Palette, l: Language, item: &Item) -> Element<'_, Message> {
        use crate::explorer_tab::{buildup_detail, material_detail, profile_detail, system_detail};
        let lang = crate::explorer_tab::lang(l);
        let copy_label = l.text("Bewerk een kopie in het project", "Edit a copy in the project");
        let found: Option<(String, Element<'_, Message>, Option<(&'static str, Message)>)> = match item {
            Item::Material(shelf, key) => self.shelf(*shelf).material(key).map(|m| (m.name(lang).to_string(), material_detail(p, l, m), Some((copy_label, Message::Material(MaterialMessage::Copy(*shelf, key.clone())))))),
            Item::BuildUp(shelf, id) => {
                let library = self.shelf(*shelf);
                library.buildup(id).map(|b| (library.name(id, lang).unwrap_or_default(), buildup_detail(p, l, library, b), Some((copy_label, Message::BuildUp(BuildUpMessage::Copy(*shelf, id.clone()))))))
            }
            Item::Linear(shelf, id) => {
                let library = self.shelf(*shelf);
                library.linear_type(id).map(|t| (library.linear_name(id, lang).unwrap_or_default(), column![profile_detail(p, &t.profile, library.material(&t.material), Some(t.profile.ifc().0)), crate::explorer_tab::linear_levels(p, l, library, t)].spacing(6).into(), Some((copy_label, Message::Profile(ProfileMessage::Copy(*shelf, id.clone()))))))
            }
            Item::System(shelf, id) => {
                let library = self.shelf(*shelf);
                library.system_type(id).map(|t| (library.system_name(id, lang).unwrap_or_default(), system_detail(p, l, library, t), Some((copy_label, Message::SystemType(SystemMessage::Copy(*shelf, id.clone()))))))
            }
            Item::Steel(designation) => bim_library::profile::steel(designation).map(|s| {
                let make = l.text("Maak er een balktype van in het project", "Make a beam type of it in the project");
                (s.designation.clone(), profile_detail(p, &s.shape, general().material("steel"), Some(&s.source())), Some((make, Message::Profile(ProfileMessage::FromSteel(designation.clone())))))
            }),
            // (these show in panes of their own)
            Item::Setting(_) | Item::Kept(..) => None,
            // (a hatch is the catalogue's: there is no copy of it to edit yet)
            Item::Hatch(key) => hatch::hatch(key).map(|h| (h.name(lang).to_string(), hatch_detail(p, l, h), None)),
            // (a component is Ocondat's: its drawing is not in the library yet)
            Item::Component(id) => bim_library::component::item(id).map(|c| (c.component.name.clone(), component_detail(p, l, c), None)),
        };
        let Some((name, detail, copy)) = found else {
            return container(text(l.text("Dit staat niet meer in de bibliotheek.", "This is no longer in the library.")).size(12).color(p.text_muted)).padding(8).into();
        };
        let mut pane = column![text(name).size(14).font(FONT_BOLD).color(p.text).wrapping(Wrapping::Word), detail].spacing(10);
        // what else is known of it: its costs and its other aspects, each with its source
        let node = match item {
            Item::Material(shelf, key) => Some((self.shelf(*shelf), bim_library::ifcx::material_path(key))),
            Item::BuildUp(shelf, id) => Some((self.shelf(*shelf), bim_library::ifcx::buildup_path(id))),
            Item::Linear(shelf, id) => Some((self.shelf(*shelf), bim_library::ifcx::linear_type_path(id))),
            Item::System(shelf, id) => Some((self.shelf(*shelf), bim_library::ifcx::system_type_path(id))),
            _ => None,
        };
        if let Some((library, path)) = node {
            pane = pane.extend(aspects_detail(p, l, library, &path));
        }
        if let Some((label, message)) = copy {
            pane = pane.push(button(text(label).size(12)).padding([5, 10]).style(move |_, s| p.primary_button(s)).on_press(message));
        }
        scrollable(container(pane).padding(iced::Padding { top: 8.0, right: 14.0, bottom: 8.0, left: 8.0 }).width(Fill)).height(Fill).into()
    }

    /// The tiles of `category` of the source shown. A tile of the project opens in its editor;
    /// one of another library is looked at; the last tile of the project makes one more.
    fn category_tiles(&self, p: Palette, l: Language, category: Category) -> Vec<Element<'_, Message>> {
        use crate::explorer_tab::{buildup_look, material_look, profile_outline, system_look};
        let lang = crate::explorer_tab::lang(l);
        let view = &self.libraries;
        let project = view.source == Source::Project;
        let looked = |item: &Item| view.looked.as_ref() == Some(item);
        let look = |item: Item| Some(Message::Libraries(LibrariesMessage::Look(item)));
        let shelf = self.shown_shelf();
        let library = shelf.map(|shelf| self.shelf(shelf));
        match (category, shelf, library) {
            (Category::Materials, Some(shelf), Some(library)) => {
                let mut tiles: Vec<Element<'_, Message>> = library
                    .materials
                    .iter()
                    .map(|m| {
                        let item = Item::Material(shelf, m.key.clone());
                        let (on, press) = if project { (self.material_view.picked.as_deref() == Some(m.key.as_str()), Some(Message::Material(MaterialMessage::Pick(m.key.clone())))) } else { (looked(&item), look(item)) };
                        // under its name, the kind of material it is drawn as (the general library's
                        // material of its hatch kind); nothing when that is the material itself
                        let kind = self.shelf(Shelf::General).material(materials::hatch_material(m.hatch)).map(|kind| kind.name(lang)).filter(|kind| *kind != m.name(lang)).unwrap_or_default();
                        tile(p, material_look(p, m), m.name(lang).to_string(), kind.to_string(), on, press)
                    })
                    .collect();
                if project {
                    tiles.push(tile_more(p, l.text("+ Materiaal", "+ Material"), Message::Material(MaterialMessage::Add)));
                }
                tiles
            }
            (Category::Planar(role), Some(shelf), Some(library)) => {
                let mut tiles: Vec<Element<'_, Message>> = library
                    .names(role, lang)
                    .into_iter()
                    .filter_map(|(id, name)| {
                        let b = library.buildup(id)?;
                        let item = Item::BuildUp(shelf, id.to_string());
                        let (on, press) = if project { (self.buildup_view.picked.as_deref() == Some(id), Some(Message::BuildUp(BuildUpMessage::Pick(id.to_string())))) } else { (looked(&item), look(item)) };
                        let about = format!("{} mm · {}: {}", bim_library::millimetres(b.thickness(), lang), l.text("lagen", "layers"), b.layers.len());
                        Some(tile(p, buildup_look(p, library, b, LOOK), name, about, on, press))
                    })
                    .collect();
                if project {
                    tiles.push(tile_more(p, l.text("+ Opbouw", "+ Build-up"), Message::BuildUp(BuildUpMessage::Add)));
                }
                tiles
            }
            (Category::Linear(role), Some(shelf), Some(library)) => {
                let mut tiles: Vec<Element<'_, Message>> = library
                    .linear_names(role, lang)
                    .into_iter()
                    .filter_map(|(id, name)| {
                        let t = library.linear_type(id)?;
                        let item = Item::Linear(shelf, id.to_string());
                        let (on, press) = if project { (self.profile_view.picked.as_deref() == Some(id), Some(Message::Profile(ProfileMessage::Pick(id.to_string())))) } else { (looked(&item), look(item)) };
                        Some(tile(p, profile_outline(p, &t.profile, library.material(&t.material), LOOK - 8.0), name, t.profile.ifc().0.to_string(), on, press))
                    })
                    .collect();
                if project {
                    tiles.push(tile_more(p, l.text("+ Staaftype", "+ Linear type"), Message::Profile(ProfileMessage::Add)));
                }
                tiles
            }
            (Category::Systems(group), Some(shelf), Some(library)) => {
                let mut tiles: Vec<Element<'_, Message>> = library
                    .system_names(group, lang)
                    .into_iter()
                    .filter_map(|(id, name)| {
                        let t = library.system_type(id)?;
                        let item = Item::System(shelf, id.to_string());
                        let (on, press) = if project { (self.system_view.picked.as_deref() == Some(id), Some(Message::SystemType(SystemMessage::Pick(id.to_string())))) } else { (looked(&item), look(item)) };
                        let (interior, exterior) = t.extent();
                        let about = format!("{} mm · {}", bim_library::millimetres(exterior - interior, lang), t.group.ifc_type().0);
                        Some(tile(p, system_look(p, library, t, LOOK), name, about, on, press))
                    })
                    .collect();
                if project {
                    tiles.push(tile_more(p, l.text("+ Systeem", "+ System"), Message::SystemType(SystemMessage::Add)));
                }
                tiles
            }
            (Category::DrawingSets, Some(_), Some(library)) => self.drawing_set_tiles(p, l, library),
            (Category::Objects(group), Some(_), Some(library)) => {
                let mut tiles = self.object_tiles(p, l, library, group);
                if project {
                    tiles.push(tile_more(p, l.text("+ Object", "+ Object"), Message::Object(crate::objects::ObjectMessage::Add(group))));
                }
                tiles
            }
            (Category::Connections(family), Some(_), Some(library)) => self.connection_tiles(p, l, library, family),
            (Category::Services(carrier), Some(_), Some(library)) => self.service_tiles(p, l, library, carrier),
            (Category::Covers, Some(_), Some(library)) => self.cover_tiles(p, l, library),
            (Category::Lod(lod), Some(_), Some(library)) => self.lod_tiles(p, l, library, lod),
            (Category::Online, _, _) => self.online_tiles(p, l),
            (Category::ViewTemplates, Some(_), Some(library)) => self.view_template_tiles(p, l, library),
            (Category::Codes, Some(_), Some(library)) => {
                let mut tiles: Vec<Element<'_, Message>> = library
                    .codes
                    .iter()
                    .map(|code| {
                        let (on, press) = if project { (self.code_view.picked.as_deref() == Some(code.code.as_str()), Some(Message::Code(crate::codes::CodeMessage::Pick(code.code.clone())))) } else { (false, None) };
                        let look = container(text(code.code.clone()).size(26).color(p.text)).width(Fill).align_x(Center);
                        let about = format!("{}: {}", l.text("typen", "types"), library.coded(&code.code, false).len());
                        tile(p, look.into(), code.name(lang).to_string(), about, on, press)
                    })
                    .collect();
                if project {
                    tiles.push(tile_more(p, l.text("+ Code", "+ Code"), Message::Code(crate::codes::CodeMessage::Add)));
                }
                tiles
            }
            (Category::HatchSet(set), _, _) => hatch::of(set)
                .map(|h| {
                    let item = Item::Hatch(h.key.clone());
                    let on = looked(&item);
                    tile(p, tile_hatch_look(h, p, LOOK, HatchLook::SCALE), h.name(lang).to_string(), hatch_about(h, lang), on, look(item))
                })
                .collect(),
            (Category::Components(series), _, _) => bim_library::component::series()
                .get(usize::from(series))
                .into_iter()
                .flat_map(|s| s.components.iter().map(move |component| bim_library::component::Item { series: s, component }))
                .map(|c| {
                    let item = Item::Component(c.component.id.clone());
                    let on = looked(&item);
                    tile(p, component_look(p, c), c.component.name.clone(), component_about(c), on, look(item))
                })
                .collect(),
            (Category::Hatches, _, _) => {
                let (standard, standard_name) = self.shown_hatches(lang);
                HatchKind::ALL
                    .into_iter()
                    .map(|kind| {
                        let name = general().material(crate::materials::hatch_material(kind)).map_or(String::new(), |m| m.name(lang).to_string());
                        let look = match self.chosen_hatch(kind) {
                            Some(hatch) => tile_hatch_look(hatch, p, LOOK, HatchLook::SCALE),
                            None => container(hatch_look(kind.pattern(standard), p, 64.0)).width(Fill).align_x(Center).into(),
                        };
                        tile(p, look, name, standard_name.to_string(), false, None)
                    })
                    .collect()
            }
            (Category::Colours, _, _) => self.house_colour_tiles(p, l),
            (Category::Fonts, _, _) => self.house_font_tiles(p, l),
            (Category::Sheets, _, _) => self.house_sheet_tiles(p),
            (category, _, _) if category.of_standard() => self.standard_tiles(p, l, category),
            _ => Vec::new(),
        }
    }

    /// The things of `category` of the source shown as the file keeps them: each its name, the
    /// message a click on it sends (as its tile's), whether it is the one picked, and its IFCX
    /// node. The steel table, what a kind of material is drawn with and a house style are no
    /// nodes of a file.
    fn category_code(&self, l: Language, category: Category) -> Vec<(String, Option<Message>, bool, serde_json::Value)> {
        use bim_library::{drawing, ifcx};
        let lang = crate::explorer_tab::lang(l);
        let view = &self.libraries;
        let project = view.source == Source::Project;
        let looked = |item: &Item| view.looked.as_ref() == Some(item);
        let look = |item: Item| Some(Message::Libraries(LibrariesMessage::Look(item)));
        let mut code = Vec::new();
        if category.of_standard() {
            let standard = &self.standard;
            let nodes = drawing::nodes(standard);
            // a setting's node: the one whose attribute of that kind has its key
            let node = |attribute: &str, key: &str| nodes.iter().find(|n| n["attributes"][attribute]["key"] == key).cloned();
            let picked = &self.standard_view.picked;
            let mut push = |name: String, setting: Setting, node: Option<serde_json::Value>| {
                if let Some(node) = node {
                    code.push((name, Some(Message::Standard(StandardMessage::Pick(setting.clone()))), *picked == Some(setting), node));
                }
            };
            match category {
                Category::Kinds => standard.kinds.iter().for_each(|k| push(k.names.get(lang).to_string(), Setting::Kind(k.key.clone()), node(drawing::KIND, &k.key))),
                Category::LinePatterns => standard.line_patterns.iter().for_each(|s| push(s.names.get(lang).to_string(), Setting::LinePattern(s.key.clone()), node(drawing::LINE_PATTERN, &s.key))),
                Category::Pens => standard.pens.iter().for_each(|pen| push(pen.names.get(lang).to_string(), Setting::Pen(pen.key.clone()), node(drawing::PEN, &pen.key))),
                Category::LineStyles => standard.line_styles.iter().for_each(|s| push(s.names.get(lang).to_string(), Setting::LineStyle(s.key.clone()), node(drawing::LINE_STYLE, &s.key))),
                Category::TextStyles => standard.text_styles.iter().for_each(|t| push(t.names.get(lang).to_string(), Setting::TextStyle(t.key.clone()), node(drawing::TEXT_STYLE, &t.key))),
                // the scales are a list of the standard's own node
                _ => {
                    if let Some(node) = nodes.iter().find(|n| n["attributes"].get(drawing::STANDARD).is_some()) {
                        code.push((standard.name(lang).to_string(), None, false, node.clone()));
                    }
                }
            }
            return code;
        }
        if let Category::HatchSet(set) = category {
            for h in hatch::of(set) {
                let item = Item::Hatch(h.key.clone());
                code.push((h.name(lang).to_string(), look(item.clone()), looked(&item), hatch::hatch_node(h)));
            }
            return code;
        }
        if let Category::Components(series) = category {
            if let Some(s) = bim_library::component::series().get(usize::from(series)) {
                for component in &s.components {
                    let c = bim_library::component::Item { series: s, component };
                    let item = Item::Component(component.id.clone());
                    code.push((component.name.clone(), look(item.clone()), looked(&item), c.node()));
                }
            }
            return code;
        }
        let Some(shelf) = self.shown_shelf() else { return code };
        let library = self.shelf(shelf);
        let nodes = ifcx::nodes(library);
        let node = |path: String| nodes.iter().find(|n| n["path"] == path.as_str()).cloned();
        match category {
            Category::Codes => {
                for c in &library.codes {
                    let (on, press) = if project { (self.code_view.picked.as_deref() == Some(c.code.as_str()), Some(Message::Code(crate::codes::CodeMessage::Pick(c.code.clone())))) } else { (false, None) };
                    code.extend(node(bim_library::nlsfb::code_path(&c.code)).map(|node| (crate::codes::named(library, &c.code, lang), press, on, node)));
                }
            }
            Category::Materials => {
                for m in &library.materials {
                    let item = Item::Material(shelf, m.key.clone());
                    let (on, press) = if project { (self.material_view.picked.as_deref() == Some(m.key.as_str()), Some(Message::Material(MaterialMessage::Pick(m.key.clone())))) } else { (looked(&item), look(item)) };
                    code.extend(node(ifcx::material_path(&m.key)).map(|node| (m.name(lang).to_string(), press, on, node)));
                }
            }
            Category::Planar(role) => {
                for (id, name) in library.names(role, lang) {
                    let item = Item::BuildUp(shelf, id.to_string());
                    let (on, press) = if project { (self.buildup_view.picked.as_deref() == Some(id), Some(Message::BuildUp(BuildUpMessage::Pick(id.to_string())))) } else { (looked(&item), look(item)) };
                    code.extend(node(ifcx::buildup_path(id)).map(|node| (name, press, on, node)));
                }
            }
            Category::Linear(role) => {
                for (id, name) in library.linear_names(role, lang) {
                    let item = Item::Linear(shelf, id.to_string());
                    let (on, press) = if project { (self.profile_view.picked.as_deref() == Some(id), Some(Message::Profile(ProfileMessage::Pick(id.to_string())))) } else { (looked(&item), look(item)) };
                    code.extend(node(ifcx::linear_type_path(id)).map(|node| (name, press, on, node)));
                }
            }
            Category::Systems(group) => {
                for (id, name) in library.system_names(group, lang) {
                    let item = Item::System(shelf, id.to_string());
                    let (on, press) = if project { (self.system_view.picked.as_deref() == Some(id), Some(Message::SystemType(SystemMessage::Pick(id.to_string())))) } else { (looked(&item), look(item)) };
                    code.extend(node(ifcx::system_type_path(id)).map(|node| (name, press, on, node)));
                }
            }
            _ => {}
        }
        code
    }

    /// The IFCX tab of the page: the node of every thing of the category, the picked one first
    /// and in the accent's frame, each with a button that copies it.
    fn code_blocks(&self, p: Palette, l: Language, category: Category) -> Element<'_, Message> {
        let mut code = self.category_code(l, category);
        code.sort_by_key(|(_, _, on, _)| !*on);
        if code.is_empty() {
            return text(l.text("Deze categorie staat niet als IFCX in een bestand.", "This category is not kept as IFCX in a file.")).size(12).color(p.text_secondary).into();
        }
        let blocks = code.into_iter().map(|(name, press, on, node)| {
            let json = code_text(&node);
            let title = text(name).size(12).font(FONT_BOLD).color(p.text).wrapping(Wrapping::WordOrGlyph);
            let title: Element<'_, Message> = match press {
                Some(message) => button(title).padding([2, 4]).style(move |_, s| p.row_button(s)).on_press(message).into(),
                None => container(title).padding([2, 4]).into(),
            };
            let copy = button(text(l.text("Kopieer", "Copy")).size(11).color(p.text_secondary)).padding([2, 8]).style(move |_, s| p.row_button(s)).on_press(Message::Libraries(LibrariesMessage::Copy(json.clone())));
            let head = row![container(title).width(Fill), copy].spacing(8).align_y(Center);
            let body = text(json).size(11).font(openaec_ui::fonts::MONO).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph);
            container(column![head, body].spacing(6)).width(Fill).padding(10).style(move |_| tile_frame(p, on)).into()
        });
        Column::with_children(blocks).spacing(10).into()
    }

    /// What was found, as tiles with a look at each: a material's hatch, a build-up's section,
    /// a profile's outline, a system's face. A click shows the thing where it lives: one of the
    /// project in its editor, one of another library on its page, a kind of drawing or a setting
    /// in its standard.
    fn found_tiles(&self, p: Palette, l: Language) -> Element<'_, Message> {
        use crate::explorer_tab::{buildup_look, material_look, profile_outline, system_look};
        let found = self.library_search(&self.libraries.query, l);
        let title = text(format!("{} · {}", l.text("Zoekresultaten", "Search results"), found.len())).size(20).font(FONT_BOLD).color(p.text);
        if found.is_empty() {
            return column![title, text(l.text("Niets gevonden.", "Nothing found.")).size(12).color(p.text_secondary)].spacing(8).into();
        }
        let lang = crate::explorer_tab::lang(l);
        let words = |words: String| -> Element<'_, Message> { container(text(words).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph)).width(Fill).into() };
        let tiles = found.into_iter().filter_map(|f| {
            let about = format!("{} · {}", f.kind, f.place);
            let look: Element<'_, Message> = match &f.item {
                Item::Material(shelf, key) => material_look(p, self.shelf(*shelf).material(key)?),
                Item::BuildUp(shelf, id) => {
                    let library = self.shelf(*shelf);
                    buildup_look(p, library, library.buildup(id)?, LOOK)
                }
                Item::Linear(shelf, id) => {
                    let library = self.shelf(*shelf);
                    let t = library.linear_type(id)?;
                    profile_outline(p, &t.profile, library.material(&t.material), LOOK - 8.0)
                }
                Item::System(shelf, id) => {
                    let library = self.shelf(*shelf);
                    system_look(p, library, library.system_type(id)?, LOOK)
                }
                Item::Steel(designation) => profile_outline(p, &bim_library::profile::steel(designation)?.shape, general().material("steel"), LOOK - 8.0),
                Item::Hatch(key) => tile_hatch_look(hatch::hatch(key)?, p, LOOK, HatchLook::SCALE),
                Item::Component(id) => component_look(p, bim_library::component::item(id)?),
                Item::Kept(shelf, category, key) => {
                    let library = self.shelf(*shelf);
                    match category {
                        Category::Objects(_) => words(crate::objects::size_text(library.object_type(key)?.size)),
                        Category::Connections(_) => container(crate::connections::shown(library.connection_type(key)?, LOOK)).width(Fill).align_x(Center).into(),
                        Category::Services(_) => words(crate::services::range(library.service_type(key)?)),
                        Category::Covers => words(format!("{} mm", bim_library::millimetres(library.cover_type(key)?.thickness, lang))),
                        Category::DrawingSets => words(library.drawing_set(key)?.scale.map_or(String::new(), bim_library::drawing::scale_text)),
                        // (a layer that others build on is of no scale)
                        Category::ViewTemplates => words(Some(library.view_template(key)?.scale).filter(|scale| *scale > 0).map_or(String::new(), bim_library::drawing::scale_text)),
                        _ => words(key.clone()),
                    }
                }
                Item::Setting(setting) => words(match setting {
                    Setting::Kind(key) => self.standard.kind(key).map(|k| format!("{} · {} · {}", k.code, k.discipline.code(), k.scales.iter().map(|s| bim_library::drawing::scale_text(*s)).collect::<Vec<_>>().join(", "))),
                    Setting::LinePattern(key) => self.standard.line_pattern(key).map(|s| s.names.get(lang).to_string()),
                    Setting::Pen(key) => self.standard.pen(key).map(|pen| format!("{} mm", pen.width)),
                    Setting::LineStyle(key) => self.standard.line_style(key).map(|s| format!("{} mm · {}", self.standard.pen(&s.pen).map_or(0.0, |pen| pen.width), self.standard.line_pattern(&s.pattern).map_or("", |pattern| pattern.names.get(lang)))),
                    Setting::TextStyle(key) => self.standard.text_style(key).map(|t| format!("{} mm", t.height)),
                    Setting::Scale(scale) => Some(bim_library::drawing::scale_text(*scale)),
                }?),
            };
            let press = match f.item {
                Item::Material(Shelf::Project, key) => Message::Material(MaterialMessage::Pick(key)),
                Item::BuildUp(Shelf::Project, id) => Message::BuildUp(BuildUpMessage::Pick(id)),
                Item::Linear(Shelf::Project, id) => Message::Profile(ProfileMessage::Pick(id)),
                Item::System(Shelf::Project, id) => Message::SystemType(SystemMessage::Pick(id)),
                Item::Setting(setting) => Message::Libraries(LibrariesMessage::Open(setting)),
                item => Message::Libraries(LibrariesMessage::Look(item)),
            };
            Some(tile(p, look, f.name, about, false, Some(press)))
        });
        column![title, row(tiles).spacing(10).wrap()].spacing(14).into()
    }

    /// The Library page: the tiles of the category shown of the source shown, or what a search
    /// found. Nothing stands over it but its own heading.
    fn libraries_page(&self, p: Palette, l: Language) -> Element<'_, Message> {
        let view = &self.libraries;
        fn framed<'a>(p: Palette, page: Element<'a, Message>) -> Element<'a, Message> {
            container(scrollable(container(page).padding(20).width(Fill)).height(Fill)).width(Fill).height(Fill).style(move |_| p.panel()).into()
        }
        // searching: the page shows what was found, in place of the category
        if view.query.trim().chars().count() >= 2 {
            return framed(p, self.found_tiles(p, l));
        }
        let category = self.category();
        let place = match view.source {
            Source::Country => format!("{} · {}", view.source.label(l), view.country.label(l)),
            Source::Project => match self.model.as_ref().and_then(|m| m.path.file_name()).and_then(|n| n.to_str()) {
                Some(file) => format!("{} · {file}", view.source.label(l)),
                None => view.source.label(l).to_string(),
            },
            source => source.label(l).to_string(),
        };
        let mut about = format!("{place} · {}", self.category_count(category));
        if category == Category::Hatches {
            about = format!("{about} · {}", self.shown_hatches(crate::explorer_tab::lang(l)).1);
        }
        let tab = |label: &'static str, page: Page| -> Element<'_, Message> {
            let on = view.page == page;
            button(text(label).size(12).font(if on { FONT_BOLD } else { FONT }).color(if on { p.text } else { p.text_secondary })).padding([3, 10]).style(move |_, s| p.ribbon_button(on, s)).on_press(Message::Libraries(LibrariesMessage::Page(page))).into()
        };
        let tabs = row![tab(l.text("Tegels", "Tiles"), Page::Tiles), tab("3D", Page::Solid), tab("IFCX", Page::Code)].spacing(2);
        let heading = row![column![text(category.label(l)).size(20).font(FONT_BOLD).color(p.text), text(about).size(12).color(p.text_secondary)].spacing(4).width(Fill), tabs].spacing(12).align_y(Center);
        let body: Element<'_, Message> = if view.page == Page::Code {
            self.code_blocks(p, l, category)
        } else if view.page == Page::Solid {
            self.solid_page(p, l)
        } else if category == Category::Steel {
            self.steel_table(p, l)
        } else {
            let tiles = self.category_tiles(p, l, category);
            if tiles.is_empty() {
                text(l.text("Niets in deze categorie.", "Nothing in this category.")).size(12).color(p.text_secondary).into()
            } else {
                row(tiles).spacing(10).wrap().into()
            }
        };
        let mut page = Column::new().spacing(14).push(heading).push(body);
        if category == Category::Kinds {
            page = page.push(text(format!("{}: {}", l.text("Eerste blad", "First sheet"), self.standard.first_sheet)).size(12).color(p.text_secondary));
        }
        framed(p, page.into())
    }
}

/// How many colours a house style shows.

/// A node as text: indented as JSON is, but a list of numbers, of texts or of points stays on one
/// line, so a colour or a line reads as one.
pub(crate) fn code_text(value: &serde_json::Value) -> String {
    use serde_json::Value;
    /// A list of plain values, or of lists of plain values.
    fn flat(items: &[Value]) -> bool {
        items.iter().all(|item| match item {
            Value::Array(inner) => inner.iter().all(|v| !v.is_array() && !v.is_object()),
            other => !other.is_object(),
        })
    }
    fn inline(value: &Value, out: &mut String) {
        match value {
            Value::Array(items) => {
                out.push('[');
                for (k, item) in items.iter().enumerate() {
                    if k > 0 {
                        out.push_str(", ");
                    }
                    inline(item, out);
                }
                out.push(']');
            }
            other => out.push_str(&other.to_string()),
        }
    }
    fn write(value: &Value, indent: usize, out: &mut String) {
        match value {
            Value::Object(map) if !map.is_empty() => {
                out.push_str("{\n");
                for (k, (key, item)) in map.iter().enumerate() {
                    out.push_str(&"  ".repeat(indent + 1));
                    out.push_str(&Value::String(key.clone()).to_string());
                    out.push_str(": ");
                    write(item, indent + 1, out);
                    out.push_str(if k + 1 == map.len() { "\n" } else { ",\n" });
                }
                out.push_str(&"  ".repeat(indent));
                out.push('}');
            }
            Value::Array(items) if !items.is_empty() && !flat(items) => {
                out.push_str("[\n");
                for (k, item) in items.iter().enumerate() {
                    out.push_str(&"  ".repeat(indent + 1));
                    write(item, indent + 1, out);
                    out.push_str(if k + 1 == items.len() { "\n" } else { ",\n" });
                }
                out.push_str(&"  ".repeat(indent));
                out.push(']');
            }
            other => inline(other, out),
        }
    }
    let mut out = String::new();
    write(value, 0, &mut out);
    out
}

/// The place in the catalogue of the series of component `id`.
fn component_series(id: &str) -> Option<u8> {
    let of = bim_library::component::item(id)?.series;
    bim_library::component::series().iter().position(|s| std::ptr::eq(s, of)).and_then(|at| u8::try_from(at).ok())
}

/// The size of a component's drawing: "145 × 10 mm".
fn component_size(c: bim_library::component::Item<'_>) -> String {
    let [w, h] = c.component.size;
    format!("{w} × {h} mm")
}

/// The line about a component on its tile: its layer and its size.
fn component_about(c: bim_library::component::Item<'_>) -> String {
    format!("{} · {}", c.layer(), component_size(c))
}

/// A component on a tile: the shape of its drawing (its width to its height) and its IFC class.
/// The aspects of the item at `path`: the costs with the price, its parts and its index, any
/// other with its properties, and each with its source, its day and its region.
fn aspects_detail<'a>(p: Palette, l: Language, library: &Library, path: &str) -> Vec<Element<'a, Message>> {
    use bim_library::aspect::Kind;
    let small = |s: String| -> Element<'a, Message> { text(s).size(11).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).into() };
    let mut out: Vec<Element<'a, Message>> = Vec::new();
    for aspect in library.aspects_of(path) {
        let (nl, en) = aspect.kind.names();
        let mut lines = Column::new().spacing(2).push(text(l.text(nl, en)).size(12).color(p.text));
        match (aspect.kind, bim_library::cost::Cost::of(aspect)) {
            (Kind::Cost, Ok(cost)) => {
                lines = lines.push(text(cost.label()).size(12).color(p.text));
                let parts: Vec<String> = cost.parts().map(|(resource, price)| format!("{} {price:.2}", l.text(resource.names().0, resource.names().1))).collect();
                lines = lines.push(small(parts.join(" · ")));
                if let Some(index) = &cost.index {
                    lines = lines.push(small(format!("{} {}", index.name, index.value)));
                }
                if !cost.verified {
                    lines = lines.push(small(l.text("Niet gecontroleerd: een richtprijs.", "Not verified: a reference price.").to_string()));
                }
            }
            (Kind::Mark, _) => lines = lines.push(small(bim_library::mark::of(aspect).unwrap_or_default().trim().to_string())),
            (Kind::Sets, _) => {
                for set in bim_library::sets::of(aspect) {
                    let Some((name, rows)) = set.told() else { continue };
                    lines = lines.push(small(name.to_string()));
                    for (name, value) in rows {
                        lines = lines.push(small(format!("{name}: {value}")));
                    }
                }
            }
            _ => {
                for (name, value) in &aspect.properties {
                    let value = crate::model::value_text(value);
                    lines = lines.push(small(format!("{name}: {value}")));
                }
            }
        }
        let origin = &aspect.origin;
        let from = [origin.source.as_str(), origin.date.as_str(), origin.region.as_deref().unwrap_or_default()].into_iter().filter(|said| !said.is_empty()).collect::<Vec<_>>().join(" · ");
        if !from.is_empty() {
            lines = lines.push(small(from));
        }
        out.push(lines.into());
    }
    out
}

/// The drawing itself is not in the library yet.
fn component_look<'a>(p: Palette, c: bim_library::component::Item<'_>) -> Element<'a, Message> {
    // its drawing where the library has it, else a frame of its size
    let look: Element<'a, Message> = match bim_library::component::drawing(&c.component.id) {
        Some(drawing) => canvas_widget(ComponentLook { runs: drawing.runs(12.0), size: drawing.size(), line: p.text }).width(Fill).height(52).into(),
        None => {
            let [w, h] = c.component.size.map(|v| v.max(1.0) as f32);
            let most = w.max(h);
            let (w, h) = ((w / most * 64.0).max(3.0), (h / most * 48.0).max(3.0));
            container(iced::widget::Space::new().width(w).height(h)).style(move |_| container::Style { border: iced::Border { color: p.text_secondary, width: 1.0, radius: 0.0.into() }, ..container::Style::default() }).into()
        }
    };
    column![look, text(c.series.class.clone()).size(10).color(p.text_muted)].spacing(4).align_x(Center).into()
}

/// The drawing of a component, fitted in its canvas with its proportions kept, y up.
struct ComponentLook {
    runs: Vec<Vec<[f64; 2]>>,
    size: [f64; 2],
    line: Color,
}

impl ComponentLook {
    /// The points of its runs on a canvas of `bounds`: fitted with a margin of 3, centred, y down.
    fn fitted(&self, bounds: Size) -> Vec<Vec<Point>> {
        let (w, h) = (self.size[0].max(1e-6) as f32, self.size[1].max(1e-6) as f32);
        let scale = ((bounds.width - 6.0) / w).min((bounds.height - 6.0) / h).max(0.0);
        let (left, bottom) = ((bounds.width - w * scale) / 2.0, (bounds.height + h * scale) / 2.0);
        self.runs.iter().map(|run| run.iter().map(|p| Point::new(left + p[0] as f32 * scale, bottom - p[1] as f32 * scale)).collect()).collect()
    }
}

impl<M> canvas::Program<M> for ComponentLook {
    type State = ();

    fn draw(&self, _state: &(), renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("ComponentLook");
        let mut frame = Frame::new(renderer, bounds.size());
        for run in self.fitted(bounds.size()) {
            let path = Path::new(|b| {
                for (k, point) in run.iter().enumerate() {
                    if k == 0 {
                        b.move_to(*point);
                    } else {
                        b.line_to(*point);
                    }
                }
            });
            frame.stroke(&path, Stroke::default().with_color(self.line).with_width(1.0));
        }
        vec![frame.into_geometry()]
    }
}

/// A component in the right pane: how it is categorised, its layer, and where it is from.
fn component_detail<'a>(p: Palette, l: Language, c: bim_library::component::Item<'static>) -> Element<'a, Message> {
    use bim_library::component::{Kind, LICENCE, MAKER};
    let lang = crate::explorer_tab::lang(l);
    let fact = |label: &'static str, value: String| row![text(label).size(11).color(p.text_muted).width(84), text(value).size(12).color(p.text).width(Fill).wrapping(Wrapping::WordOrGlyph)].spacing(6);
    let kind = match c.kind() {
        Kind::Detail => l.text("detail", "detail"),
        _ => l.text("component", "component"),
    };
    let standard = Some(c.series.standard.clone()).filter(|s| !s.is_empty()).map(|s| fact(l.text("Norm", "Standard"), s));
    column![
        component_look(p, c),
        fact(l.text("Reeks", "Set"), c.series.title(lang).to_string()),
        fact(l.text("Soort", "Kind"), kind.to_string()),
        fact("IFC", format!("{} · {}", c.series.class, c.series.predefined)),
        fact("NL-SfB", c.series.nlsfb.clone()),
        fact(l.text("Laag", "Layer"), c.layer()),
        fact(l.text("Maat", "Size"), component_size(c)),
        fact(l.text("Maker", "Maker"), MAKER.to_string()),
        fact(l.text("Licentie", "Licence"), LICENCE.to_string()),
        fact(l.text("Bron", "Source"), format!("Project Ocondat · {}", c.source())),
        fact(l.text("Sleutel", "Key"), c.component.id.clone()),
    ]
    .push(standard)
    .push(text(l.text("De tekening zelf staat nog niet in de bibliotheek: een aanzicht kan haar nog niet plaatsen.", "The drawing itself is not in the library yet: a view cannot place it yet.")).size(11).color(p.text_muted).wrapping(Wrapping::Word))
    .spacing(6)
    .into()
}

/// The line about a hatch on its tile: its set and the number of its sign, or for one kind of
/// material the sign it stands under.
fn hatch_about(h: &Hatch, lang: bim_library::Lang) -> String {
    match hatch::sign(h.set, h.sign) {
        Some(of_sign) if !h.general() => format!("{} · {} · {}", h.set.name(), h.sign, of_sign.name(lang)),
        _ => format!("{} · {}", h.set.name(), h.sign),
    }
}

/// A hatch of the catalogue in the right pane: drawn larger, and what it is made of.
fn hatch_detail<'a>(p: Palette, l: Language, h: &'static Hatch) -> Element<'a, Message> {
    let lang = crate::explorer_tab::lang(l);
    let fact = |label: &'static str, value: String| row![text(label).size(11).color(p.text_muted).width(84), text(value).size(12).color(p.text).width(Fill).wrapping(Wrapping::WordOrGlyph)].spacing(6);
    let mm = |v: f64| bim_library::millimetres(v / 1000.0, lang);
    let of_sign = hatch::sign(h.set, h.sign).map_or(String::new(), |s| s.name(lang).to_string());
    let scale = if h.scale[0] == h.scale[1] { format!("{}", h.scale[0]) } else { format!("{} × {}", h.scale[0], h.scale[1]) };
    let colour = h.fill.map_or(l.text("geen: het papier", "none: the paper").to_string(), crate::materials::hex);
    column![
        tile_hatch_look(h, p, 150.0, HatchLook::SCALE * 1.5),
        fact(l.text("Reeks", "Set"), h.set.name().to_string()),
        fact(l.text("Teken", "Sign"), format!("{} · {of_sign}", h.sign)),
        fact(l.text("Tegel", "Tile"), format!("{} × {} mm", mm(h.tile[0]), mm(h.tile[1]))),
        fact(l.text("Schaal", "Scale"), scale),
        fact(l.text("Gedraaid", "Turned"), format!("{}°", h.angle)),
        fact(l.text("Kleur", "Colour"), colour),
        fact(l.text("Sleutel", "Key"), h.key.clone()),
        text(l.text("Voor tekeningen op 1:50. Een materiaal van het project kiest haar in zijn eigen velden, per arceerstandaard.", "For drawings at 1:50. A material of the project picks it in its own fields, per hatch standard.")).size(11).color(p.text_muted).wrapping(Wrapping::Word),
    ]
    .spacing(6)
    .into()
}

/// A look at a hatch of the catalogue: its tiles over the whole look, `height` high, at `scale`
/// px per millimetre of paper.
pub(crate) fn tile_hatch_look<'a, M: 'a>(hatch: &'static Hatch, p: Palette, height: f32, scale: f32) -> Element<'a, M> {
    canvas_widget(HatchLook { hatch, edge: p.border, scale }).width(Fill).height(height).into()
}

/// A hatch of the catalogue on a look, as a drawing shows it.
struct HatchLook {
    hatch: &'static Hatch,
    edge: Color,
    scale: f32,
}

impl HatchLook {
    /// Pixels per millimetre of paper on a tile: a line every 1.1 mm shows every 4.5 px.
    const SCALE: f32 = 4.0;
}

/// What a look at a hatch keeps between two frames: its drawing, and what it is a drawing of.
#[derive(Default)]
struct HatchLookState {
    cache: canvas::Cache,
    of: std::cell::Cell<Option<(&'static str, Color, f32)>>,
}

impl<M> canvas::Program<M> for HatchLook {
    type State = HatchLookState;

    fn draw(&self, state: &HatchLookState, renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("HatchLook");
        // (another hatch in the same place of the page, or another theme: drawn anew)
        let of = Some((self.hatch.key.as_str(), self.edge, self.scale));
        if state.of.get() != of {
            state.cache.clear();
            state.of.set(of);
        }
        let geometry = state.cache.draw(renderer, bounds.size(), |frame| {
            let area = Rectangle::new(Point::ORIGIN, bounds.size());
            crate::explorer_tab::draw_tile_hatch(frame, area, self.hatch, self.scale);
            frame.stroke(&Path::rectangle(area.position(), area.size()), Stroke::default().with_color(self.edge).with_width(1.0));
        });
        vec![geometry]
    }
}

/// One hatch on a small tile, drawn as a section shows it: a look at a material.
pub(crate) fn hatch_tile<'a, M: 'a>(pattern: HatchPattern, p: Palette) -> Element<'a, M> {
    hatch_look(pattern, p, HatchTiles::SIDE)
}

/// One hatch on a square `side` wide, drawn as a section shows it.
pub(crate) fn hatch_look<'a, M: 'a>(pattern: HatchPattern, p: Palette, side: f32) -> Element<'a, M> {
    canvas_widget(HatchTiles { pattern, edge: p.border }).width(side).height(side).into()
}

/// A hatch on a square, drawn as a section shows it.
struct HatchTiles {
    pattern: HatchPattern,
    edge: Color,
}

impl HatchTiles {
    /// The side of a small tile.
    const SIDE: f32 = 22.0;
    /// Pixels per metre of the model: a hatch spaced 40 mm shows a line every 8 px.
    const SCALE: f32 = 200.0;
}

impl<M> canvas::Program<M> for HatchTiles {
    type State = ();

    fn draw(&self, _state: &(), renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("HatchTiles");
        let mut frame = Frame::new(renderer, bounds.size());
        let tile = Rectangle::new(Point::ORIGIN, Size::new(bounds.width, bounds.height));
        // (a hatch keeps its lines inside the band it is given)
        crate::explorer_tab::draw_hatch(&mut frame, tile, self.pattern, Self::SCALE);
        frame.stroke(&Path::rectangle(tile.position(), tile.size()), Stroke::default().with_color(self.edge).with_width(1.0));
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_component_is_drawn_fitted_in_its_tile() {
        let drawing = bim_library::component::drawing("gen-betonanker-m10").expect("the anchor's drawing");
        let look = ComponentLook { runs: drawing.runs(12.0), size: drawing.size(), line: Color::BLACK };
        let fitted = look.fitted(Size::new(151.0, 52.0));
        // 145 by 10 mm in 145 by 46: one pixel a millimetre, centred, y down
        assert_eq!(fitted.len(), 3);
        assert_eq!((fitted[0][0], fitted[0][1]), (Point::new(3.0, 26.0), Point::new(148.0, 26.0)));
        assert_eq!(fitted[1][2], Point::new(138.0, 31.0), "the flank ends at the bottom of the drawing, below on the canvas");
        // every point of every compiled drawing stays inside its canvas
        for c in bim_library::component::items().filter(|c| bim_library::component::drawing(&c.component.id).is_some()).take(300) {
            let d = bim_library::component::drawing(&c.component.id).unwrap();
            let look = ComponentLook { runs: d.runs(12.0), size: d.size(), line: Color::BLACK };
            assert!(look.fitted(Size::new(120.0, 52.0)).iter().flatten().all(|p| p.x >= 2.0 && p.x <= 118.0 && p.y >= 2.0 && p.y <= 50.0), "{}", c.component.id);
        }
    }

    #[test]
    fn a_node_reads_as_code_with_its_lists_on_one_line() {
        let node = hatch::hatch_node(hatch::hatch("nen47-1").expect("brickwork"));
        let code = code_text(&node);
        assert_eq!(serde_json::from_str::<serde_json::Value>(&code).expect("it is JSON"), node);
        assert!(code.contains("\"points\": [[1.0, 0.0], [1.0, 3.0]]") && code.contains("\"colour\": [0, 0, 0]") && code.contains("\"tile\": [3.0, 3.0]"), "{code}");
        assert!(code.lines().count() < 40, "{code}");
        // a list of things with fields of their own stands a thing to a line and on
        assert!(code.contains("\"marks\": [\n"), "{code}");
        assert_eq!(code_text(&serde_json::json!({"a": [], "b": {}, "c": [1, "x", null]})), "{\n  \"a\": [],\n  \"b\": {},\n  \"c\": [1, \"x\", null]\n}");
    }

}
