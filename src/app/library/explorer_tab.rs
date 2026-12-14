//! The explorer's Library tab: the project's library (`bim-library`) of materials, layered
//! build-ups, system types and linear types, and the steel table to take profiles from. A material
//! shows its hatch, a build-up its layers as a section, a system type its face as the kernel
//! generates it, a profile its outline. **Assign to selection** gives the selected modelled walls
//! (or slabs, for a floor, roof or ceiling type) the picked build-up, and the selected systems the
//! picked system type.
//! **Import…** adds the types a library file has and the project lacks; **Export…** saves the
//! project's library as a file of types only.

use crate::app::{App, Message, Status, FONT_BOLD};
use crate::theme::Palette;
use bim_library::profile::{self, LinearRole, Series};
use bim_core::element::PlanarForm;
use bim_core::{BuildUpDef, ElementId, Shape, SystemDef};
use bim_library::{BuildUp, Corner, DrawingStandard, HatchKind, Lang, Library, Material, ProfileShape, Role, SystemGroup, SystemType};
use iced::mouse;
use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::action::button;
use iced::widget::{canvas as canvas_widget, column, container, row, scrollable, text, Column};
use iced::{Center, Color, Element, Fill, Padding, Point, Rectangle, Size, Task};
use openaec_ui::Language;
use std::collections::HashSet;

/// A group of the Library tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    Materials,
    BuildUps(Role),
    Systems,
    SystemGroup(SystemGroup),
    Linear,
    Steel,
    Series(Series),
}

/// What is picked in the Library tab, shown with its drawing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    Material(String),
    BuildUp(String),
    /// A system type, by id.
    System(String),
    Linear(String),
    /// A profile of the steel table, by designation.
    Steel(String),
}

/// The Library tab's state: the groups opened and what is picked.
#[derive(Debug, Clone, Default)]
pub struct LibraryView {
    pub open: HashSet<Group>,
    pub picked: Option<Pick>,
}

#[derive(Debug, Clone)]
pub enum LibraryMessage {
    Toggle(Group),
    Pick(Pick),
    /// Give the selected modelled elements this build-up (its id).
    Assign(String),
    /// Give the selected modelled systems this system type (its id).
    AssignSystem(String),
    Import,
    /// Add the types of the INB template to the project's library.
    AddInb,
    /// The name and bytes of the library file picked.
    Imported(Option<(String, Vec<u8>)>),
    Export,
    /// The file written, or why not; `None` when the dialog was cancelled.
    Exported(Option<Result<String, String>>),
}

/// The library's language for an interface language.
pub fn lang(l: Language) -> Lang {
    match l {
        Language::Dutch => Lang::Nl,
        Language::English => Lang::En,
        Language::German => Lang::De,
        Language::French => Lang::Fr,
        // the library has no texts in the other languages: English
        _ => Lang::En,
    }
}

pub(in crate::app) fn system_group_label(group: SystemGroup, l: Language) -> &'static str {
    match group {
        SystemGroup::CurtainWall => l.text("Vliesgevels", "Curtain walls"),
        SystemGroup::Frame => l.text("Kozijnen", "Frames"),
        SystemGroup::TimberFrame => l.text("Houtskeletbouw", "Timber frames"),
        SystemGroup::MetalStud => l.text("Metal stud", "Metal stud walls"),
        SystemGroup::SteelFrame => l.text("Staalframebouw", "Steel frames"),
        SystemGroup::Masonry => l.text("Metselwerk", "Masonry"),
        SystemGroup::Cladding => l.text("Gevelbekleding", "Cladding"),
        SystemGroup::Floor => l.text("Vloeren", "Floors"),
        SystemGroup::Ceiling => l.text("Plafonds", "Ceilings"),
    }
}

pub(in crate::app) fn linear_role_label(role: LinearRole, l: Language) -> &'static str {
    match role {
        LinearRole::Column => l.text("Kolom", "Column"),
        LinearRole::Beam => l.text("Balk", "Beam"),
        LinearRole::Member => l.text("Staaf", "Member"),
        LinearRole::Mullion => l.text("Stijl", "Mullion"),
        LinearRole::Skirting => l.text("Plint", "Skirting"),
        LinearRole::Pipe => l.text("Leiding", "Pipe"),
        LinearRole::Duct => l.text("Kanaal", "Duct"),
        LinearRole::CableTray => l.text("Kabelgoot", "Cable tray"),
        LinearRole::Pile => l.text("Paal", "Pile"),
    }
}

fn rgb(c: [u8; 3]) -> Color {
    Color::from_rgb8(c[0], c[1], c[2])
}

/// Millimetres with up to one decimal.
fn mm(metres: f64, l: Language) -> String {
    bim_library::millimetres(metres, lang(l))
}

impl App {
    pub(in crate::app) fn library_update(&mut self, message: LibraryMessage) -> Task<Message> {
        match message {
            LibraryMessage::Toggle(group) => {
                if !self.library_view.open.remove(&group) {
                    self.library_view.open.insert(group);
                }
            }
            LibraryMessage::Pick(pick) => {
                self.library_view.picked = if self.library_view.picked.as_ref() == Some(&pick) { None } else { Some(pick) };
            }
            LibraryMessage::Assign(id) => {
                self.assign_build_up(&id);
            }
            LibraryMessage::AssignSystem(id) => {
                self.assign_system_type(&id);
            }
            LibraryMessage::Import => return import_task(),
            LibraryMessage::AddInb => {
                let added = self.library.merge(&bim_library::inb::library());
                self.status = Status::Loaded(format!("INB: {added} added to the library"));
                // what the model shows of its types (their names) is made again
                if added > 0 && self.modeller.shown.is_some() && self.modeller.model.iter().next().is_some() {
                    self.show_modelled();
                }
            }
            LibraryMessage::Imported(None) => {}
            LibraryMessage::Imported(Some((name, bytes))) => self.status = self.import_library(&name, &bytes),
            LibraryMessage::Export => return export_task(&self.library),
            LibraryMessage::Exported(None) => {}
            LibraryMessage::Exported(Some(Ok(name))) => self.status = Status::Loaded(format!("Library saved as {name}")),
            LibraryMessage::Exported(Some(Err(e))) => self.status = Status::Error(e),
        }
        Task::none()
    }

    /// The selected modelled elements a build-up of `role` fits: walls for a wall type, slabs for a
    /// floor, roof or ceiling type.
    pub(in crate::app) fn assignable(&self, role: Role) -> Vec<ElementId> {
        let fits = |id: &ElementId| match self.modeller.model.get(*id).map(|e| &e.shape) {
            Some(Shape::Planar(p)) => matches!(p.form, PlanarForm::Wall { .. }) == (role == Role::Wall),
            _ => false,
        };
        self.selected_modelled().into_iter().filter(fits).collect()
    }

    /// Gives the selected elements build-up `id` of the library, each as far as the kernel can make
    /// it (a refusal shows); the first stays selected. Returns how many took it.
    pub(in crate::app) fn assign_build_up(&mut self, id: &str) -> usize {
        let (Some(b), Some(def)) = (self.library.buildup(id), BuildUpDef::from_library(&self.library, id)) else { return 0 };
        let targets = self.assignable(b.role);
        let mut assigned = 0;
        for target in &targets {
            let Some(mut element) = self.modeller.model.get(*target).cloned() else { continue };
            if let Shape::Planar(p) = &mut element.shape {
                *p = p.clone().with_build_up(Some(def.clone()));
            }
            match self.modeller.model.replace(element) {
                Ok(()) => assigned += 1,
                Err(refusal) => self.modeller.refusal = Some(refusal),
            }
        }
        if assigned > 0 {
            self.show_modelled();
            if let Some(first) = targets.first() {
                self.select_modelled(*first);
            }
        }
        assigned
    }

    /// The selected modelled systems system type `id` fits: the standing ones for an upright
    /// type, the lying ones (floors, ceilings) for a lying type. A system keeps the way it was
    /// laid out.
    pub(in crate::app) fn assignable_systems(&self, id: &str) -> Vec<ElementId> {
        let Some(lying) = self.library.system_type(id).map(|t| t.lying.is_some()) else { return Vec::new() };
        let fits = |e: &ElementId| matches!(self.modeller.model.get(*e).map(|e| &e.shape), Some(Shape::System(s)) if s.lies() == lying);
        self.selected_modelled().into_iter().filter(fits).collect()
    }

    /// Gives the selected systems system type `id` of the library: its grid, members, panels and
    /// layers, each as far as the kernel can make it (a refusal shows); the first stays selected.
    /// Returns how many took it.
    pub(in crate::app) fn assign_system_type(&mut self, id: &str) -> usize {
        let targets = self.assignable_systems(id);
        let mut assigned = 0;
        for target in &targets {
            let Some(mut element) = self.modeller.model.get(*target).cloned() else { continue };
            let Shape::System(s) = &element.shape else { continue };
            let Some(typed) = s.clone().typed_from(&self.library, id) else { continue };
            element.shape = Shape::System(typed);
            match self.modeller.model.replace(element) {
                Ok(()) => assigned += 1,
                Err(refusal) => self.modeller.refusal = Some(refusal),
            }
        }
        if assigned > 0 {
            self.show_modelled();
            if let Some(first) = targets.first() {
                self.select_modelled(*first);
            }
        }
        assigned
    }

    /// Adds the types of the library file `name` that the project lacks.
    pub(in crate::app) fn import_library(&mut self, name: &str, bytes: &[u8]) -> Status {
        let read = serde_json::from_slice(bytes).map_err(|e| e.to_string()).and_then(|v| bim_library::ifcx::read(&v).map_err(|e| e.to_string()));
        match read {
            Ok(other) => {
                let added = self.library.merge(&other);
                Status::Loaded(format!("{name}: {added} added to the library"))
            }
            Err(e) => Status::Error(format!("{name}: {e}")),
        }
    }

    /// The Library tab.
    pub(in crate::app) fn library_body(&self, p: Palette, l: Language) -> Element<'_, Message> {
        let lib = &self.library;
        let lg = lang(l);
        let view = &self.library_view;
        let open = |g: Group| view.open.contains(&g);
        let send = |m: LibraryMessage| Message::Library(m);
        let header = |label: String, count: usize, group: Group| -> Element<'_, Message> {
            let mark = if open(group) { "▾" } else { "▸" };
            button(
                row![
                    text(mark).size(11).color(p.text_secondary),
                    text(label).size(12).font(FONT_BOLD).width(Fill),
                    text(count.to_string()).size(11).color(p.text_secondary),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([4, 6])
            .width(Fill)
            .style(move |_, s| p.ribbon_button(false, s))
            .on_press(send(LibraryMessage::Toggle(group)))
            .into()
        };
        let item = |label: Element<'static, Message>, pick: Pick| -> Element<'_, Message> {
            let picked = view.picked.as_ref() == Some(&pick);
            button(label)
                .padding(Padding { top: 3.0, right: 6.0, bottom: 3.0, left: 18.0 })
                .width(Fill)
                .style(move |_, s| if picked { p.ribbon_button(true, s) } else { p.row_button(s) })
                .on_press(send(LibraryMessage::Pick(pick)))
                .into()
        };
        let name = |s: String| text(s).size(12).color(p.text).wrapping(Wrapping::WordOrGlyph);

        let actions = row![
            button(text(l.text("Importeren…", "Import…")).size(12)).padding([4, 10]).style(move |_, s| p.ribbon_button(false, s)).on_press(send(LibraryMessage::Import)),
            button(text(l.text("Exporteren…", "Export…")).size(12)).padding([4, 10]).style(move |_, s| p.ribbon_button(false, s)).on_press(send(LibraryMessage::Export)),
            button(text(l.text("+ INB-types", "+ INB types")).size(12)).padding([4, 10]).style(move |_, s| p.ribbon_button(false, s)).on_press(send(LibraryMessage::AddInb)),
        ]
        .spacing(6);
        let mut body = Column::new().spacing(1).push(container(actions).padding([2, 4]));

        // materials
        body = body.push(header(l.text("Materialen", "Materials").into(), lib.materials.len(), Group::Materials));
        if open(Group::Materials) {
            for m in &lib.materials {
                let colour = rgb(m.colour);
                let swatch = container(text("")).width(12).height(12).style(move |_| Palette::swatch(colour));
                let pick = Pick::Material(m.key.clone());
                body = body.push(item(row![swatch, name(m.name(lg).to_string())].spacing(6).align_y(Center).into(), pick.clone()));
                if view.picked.as_ref() == Some(&pick) {
                    body = body.push(detail(material_detail(p, l, m)));
                }
            }
        }

        // build-ups, per role
        for role in Role::ALL {
            let group = Group::BuildUps(role);
            let names = lib.names(role, lg);
            body = body.push(header(crate::app::buildups::role_title(role, l).into(), names.len(), group));
            if !open(group) {
                continue;
            }
            for (id, label) in names {
                let pick = Pick::BuildUp(id.to_string());
                body = body.push(item(name(label).into(), pick.clone()));
                if view.picked.as_ref() == Some(&pick) {
                    if let Some(b) = lib.buildup(id) {
                        body = body.push(detail(buildup_detail(p, l, lib, b)));
                        let fits = self.assignable(role).len();
                        if fits > 0 {
                            let label = format!("{} ({fits})", l.text("Toewijzen aan selectie", "Assign to selection"));
                            let assign = button(text(label).size(12)).padding([4, 10]).style(move |_, s| p.primary_button(s)).on_press(send(LibraryMessage::Assign(id.to_string())));
                            body = body.push(detail(assign.into()));
                        }
                    }
                }
            }
        }

        // system types, per group
        body = body.push(header(l.text("Systemen", "Systems").into(), lib.system_types.len(), Group::Systems));
        if open(Group::Systems) {
            for g in SystemGroup::ALL {
                let names = lib.system_names(g, lg);
                if names.is_empty() {
                    continue;
                }
                let group = Group::SystemGroup(g);
                body = body.push(indented(header(system_group_label(g, l).into(), names.len(), group)));
                if !open(group) {
                    continue;
                }
                for (id, label) in names {
                    let pick = Pick::System(id.to_string());
                    body = body.push(indented(item(name(label).into(), pick.clone())));
                    if view.picked.as_ref() != Some(&pick) {
                        continue;
                    }
                    if let Some(t) = lib.system_type(id) {
                        body = body.push(indented(detail(system_detail(p, l, lib, t))));
                        let fits = self.assignable_systems(id).len();
                        if fits > 0 {
                            let label = format!("{} ({fits})", l.text("Toewijzen aan selectie", "Assign to selection"));
                            let assign = button(text(label).size(12)).padding([4, 10]).style(move |_, s| p.primary_button(s)).on_press(send(LibraryMessage::AssignSystem(id.to_string())));
                            body = body.push(indented(detail(assign.into())));
                        }
                    }
                }
            }
        }

        // linear types, by role
        body = body.push(header(l.text("Staaftypen", "Linear types").into(), lib.linear_types.len(), Group::Linear));
        if open(Group::Linear) {
            for role in LinearRole::ALL {
                for (id, label) in lib.linear_names(role, lg) {
                    let pick = Pick::Linear(id.to_string());
                    let line = column![name(label), text(linear_role_label(role, l)).size(10).color(p.text_secondary)];
                    body = body.push(item(line.into(), pick.clone()));
                    if view.picked.as_ref() == Some(&pick) {
                        if let Some(t) = lib.linear_type(id) {
                            body = body.push(detail(column![profile_detail(p, &t.profile, lib.material(&t.material), None), linear_levels(p, l, lib, t)].spacing(6).into()));
                        }
                    }
                }
            }
        }

        // the steel table, per series
        let steel = profile::steel_profiles();
        body = body.push(header(l.text("Staalprofielen", "Steel profiles").into(), steel.len(), Group::Steel));
        if open(Group::Steel) {
            for series in Series::ALL {
                let group = Group::Series(series);
                let of: Vec<_> = steel.iter().filter(|s| s.series == series).collect();
                let title = match series {
                    Series::LEqual => format!("L {}", l.text("gelijkzijdig", "equal")),
                    Series::LUnequal => format!("L {}", l.text("ongelijkzijdig", "unequal")),
                    Series::CfShs => format!("SHS {}", l.text("koudgevormd", "cold-formed")),
                    Series::CfRhs => format!("RHS {}", l.text("koudgevormd", "cold-formed")),
                    Series::Flat => l.text("Strippen", "Flat bars").to_string(),
                    Series::Round => l.text("Rondstaal", "Round bars").to_string(),
                    Series::Differdinger => l.text("Differdinger (oud)", "Differdinger (old)").to_string(),
                    s => s.name().to_string(),
                };
                body = body.push(container(header(title, of.len(), group)).padding(Padding { left: 12.0, ..Padding::ZERO }));
                if !open(group) {
                    continue;
                }
                let deeper = |e: Element<'static, Message>| container(e).padding(Padding { left: 12.0, ..Padding::ZERO });
                for s in of {
                    let pick = Pick::Steel(s.designation.clone());
                    body = body.push(container(item(name(s.designation.clone()).into(), pick.clone())).padding(Padding { left: 12.0, ..Padding::ZERO }));
                    if view.picked.as_ref() == Some(&pick) {
                        body = body.push(deeper(detail(profile_detail(p, &s.shape, lib.material("steel"), Some(&s.source())))));
                    }
                }
            }
        }
        scrollable(body.padding(Padding { top: 0.0, right: 4.0, bottom: 8.0, left: 0.0 })).height(Fill).spacing(4).into()
    }
}

/// An item of a group within a group, indented.
fn indented<'a>(e: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(e).padding(Padding { left: 12.0, ..Padding::ZERO }).into()
}

/// The detail of a picked item, indented under it.
fn detail(content: Element<'_, Message>) -> Element<'_, Message> {
    container(content).padding(Padding { top: 4.0, right: 8.0, bottom: 8.0, left: 18.0 }).width(Fill).into()
}

fn small<'a>(s: String, p: Palette) -> Element<'a, Message> {
    text(s).size(11).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).into()
}

/// A material's hatch (NEN 47) on a square, and its key.
pub(in crate::app) fn material_detail<'a>(p: Palette, l: Language, m: &Material) -> Element<'a, Message> {
    let look: Element<'a, Message> = match m.catalogue_hatch() {
        Some(hatch) => column![crate::app::libraries::tile_hatch_look(hatch, p, 60.0, crate::app::libraries::HATCH_LOOK_SCALE), small(format!("{} · {}", m.key, hatch.key), p)].spacing(4).into(),
        None => column![material_hatch(p, m), small(m.key.clone(), p)].spacing(4).into(),
    };
    column![look, data_per_level(p, l, m.data(lang(l)))].spacing(6).into()
}

/// What is known of an item, each with the level of detail it is filled in from.
fn data_per_level<'a>(p: Palette, l: Language, known: Vec<bim_library::detail::Datum>) -> Element<'a, Message> {
    let mut data = Column::new().spacing(2).push(small(l.text("Gegevens per detailniveau", "Data per level of detail").to_string(), p));
    for datum in known {
        data = data.push(row![text(datum.from.number().to_string()).size(11).color(p.text_secondary).width(28), text(l.text(datum.nl, datum.en)).size(11).color(p.text_secondary).width(84), text(datum.value).size(11).color(p.text).width(Fill).wrapping(Wrapping::WordOrGlyph)].spacing(4));
    }
    data.into()
}

/// A linear type at each level of detail, side by side: at 200 the box its profile fits in,
/// without a fill; above that its profile in its material's colour. Under them what is known
/// of it, with the level each is filled in from.
pub(in crate::app) fn linear_levels<'a>(p: Palette, l: Language, lib: &Library, t: &bim_library::LinearType) -> Element<'a, Message> {
    use bim_library::detail::Detail;
    let colour = lib.material(&t.material).map_or([95, 100, 110], |m| m.colour);
    let size = t.profile.size();
    let mut levels = iced::widget::Row::new().spacing(6);
    for detail in Detail::ALL {
        let rings = t.at(detail).rings(5e-4).unwrap_or_default();
        let fill = if detail == Detail::D200 { Color::TRANSPARENT } else { rgb(colour) };
        let look = canvas_widget(Outline { outer: rings.0, holes: rings.1, size: [size.x, size.y], fill, line: p.text, centred: true }).width(Fill).height(64);
        let about = format!("{} {}", t.data_at(detail, &lib.materials, lang(l)).len(), l.text("gegevens", "data"));
        levels = levels.push(column![text(detail.name()).size(11).color(p.text), look, small(about, p)].spacing(2).width(Fill));
    }
    column![small(l.text("Detailniveaus", "Levels of detail").to_string(), p), levels, data_per_level(p, l, t.data(&lib.materials, lang(l)))].spacing(3).into()
}

/// A system type at each level of detail, side by side, as a cut across its face with the
/// exterior at the top: at 200 one band as deep as it reaches, above that its face and its
/// layers in their hatches. Under them what is known of it, with the level each is filled in
/// from.
pub(in crate::app) fn system_levels<'a>(p: Palette, l: Language, lib: &Library, t: &SystemType) -> Element<'a, Message> {
    use bim_library::detail::Detail;
    let (interior, exterior) = t.extent();
    let depth = exterior - interior;
    let height = (depth * 300.0).clamp(24.0, 110.0) as f32;
    let mut levels = iced::widget::Row::new().spacing(6);
    for detail in Detail::ALL {
        let look = canvas_widget(Section { bands: system_bands(t, lib, detail), depth, line: p.text, plain: detail == Detail::D200 }).width(Fill).height(height);
        let about = format!("{} {}", t.data_at(detail, &lib.materials, lang(l)).len(), l.text("gegevens", "data"));
        levels = levels.push(column![text(detail.name()).size(11).color(p.text), look, small(about, p)].spacing(2).width(Fill));
    }
    column![small(l.text("Detailniveaus", "Levels of detail").to_string(), p), levels, data_per_level(p, l, t.data(&lib.materials, lang(l)))].spacing(3).into()
}

/// The bands of a cut across system type `t` at `detail`, each with its hatch and its colour: a
/// gap between two layers is air.
fn system_bands(t: &SystemType, lib: &Library, detail: bim_library::detail::Detail) -> Vec<(f64, HatchKind, [u8; 3])> {
    t.at(detail)
        .iter()
        .map(|band| match band.material.map(|key| lib.material(key)) {
            Some(material) => (band.thickness, material.map_or(HatchKind::Generic, |m| m.hatch), material.map_or([175, 182, 195], |m| m.colour)),
            None => (band.thickness, HatchKind::Air, [175, 182, 195]),
        })
        .collect()
}

/// A material's hatch (NEN 47) on a band, as a section through it shows it.
pub(in crate::app) fn material_hatch<'a>(p: Palette, m: &Material) -> Element<'a, Message> {
    canvas_widget(Section { bands: vec![(1.0, m.hatch, m.colour)], depth: 1.0, line: p.text, plain: false }).width(Fill).height(60).into()
}

/// A build-up drawn as a section through its layers, the exterior (or the top) at the top, and
/// its layers listed.
pub(in crate::app) fn buildup_detail<'a>(p: Palette, l: Language, lib: &Library, b: &BuildUp) -> Element<'a, Message> {
    let colour = |key: &str| lib.material(key).map_or([175, 182, 195], |m| m.colour);
    let hatch = |key: &str| lib.material(key).map_or(HatchKind::Generic, |m| m.hatch);
    let bands = b.layers.iter().map(|layer| (layer.thickness, hatch(&layer.material), colour(&layer.material))).collect();
    let total = b.thickness();
    let height = (total * 400.0).clamp(24.0, 150.0) as f32;
    let mut list = Column::new().spacing(2);
    let side = if b.role.counted_from_top() { l.text("Bovenzijde boven", "Top side up") } else { l.text("Buitenzijde boven", "Exterior side up") };
    list = list.push(small(side.to_string(), p));
    for layer in &b.layers {
        let material = lib.material(&layer.material);
        let c = rgb(colour(&layer.material));
        let swatch = container(text("")).width(10).height(10).style(move |_| Palette::swatch(c));
        let label = material.map_or(layer.material.clone(), |m| m.name(lang(l)).to_string());
        list = list.push(
            row![swatch, text(label).size(11).color(p.text).width(Fill).wrapping(Wrapping::WordOrGlyph), text(mm(layer.thickness, l)).size(11).color(p.text_secondary)]
                .spacing(6)
                .align_y(Center),
        );
    }
    let class = b.role.ifc_type_class();
    list = list.push(small(format!("{} mm · {class} {}", mm(total, l), b.role.predefined_type()), p));
    // what it costs per square metre, once each of its materials has a price per cubic metre
    if let Some(cost) = lib.buildup_cost(b) {
        let parts: Vec<String> = cost.parts().map(|(resource, price)| format!("{} {price:.2}", l.text(resource.names().0, resource.names().1))).collect();
        let checked = if cost.verified { "" } else { l.text(", richtprijs", ", a reference price") };
        list = list.push(small(format!("{} ({}{checked})", cost.label(), l.text("uit zijn materialen", "from its materials")), p)).push(small(parts.join(" · "), p));
    }
    // the thermal resistance of its layers together, once each of its materials says how it conducts
    if let Some(r) = lib.resistance(b) {
        list = list.push(small(format!("R {r:.2} m²K/W ({})", l.text("alleen de lagen", "the layers alone")), p));
    }
    column![canvas_widget(Section { bands, depth: total, line: p.text, plain: false }).width(Fill).height(height), list, buildup_levels(p, l, lib, b)].spacing(6).into()
}

/// A section through build-up `b` as a drawing of `detail` shows it: its outline, one hatch or
/// its layers, without hatches where the drawing does not hatch.
pub(in crate::app) fn buildup_drawn<'a>(p: Palette, lib: &Library, b: &BuildUp, detail: bim_library::template::Detail, hatched: bool, height: f32) -> Element<'a, Message> {
    let bands = b.drawn(detail).iter().map(|band| (band.thickness, band.material.and_then(|key| lib.material(key)).map_or(HatchKind::Generic, |m| m.hatch), [0, 0, 0])).collect::<Vec<_>>();
    let plain = !hatched || b.drawn(detail).iter().all(|band| band.material.is_none());
    canvas_widget(Section { bands, depth: b.thickness(), line: p.text, plain }).width(Fill).height(height).into()
}

/// A build-up at each level of detail, side by side: its outline at 200, its layers with their
/// hatches at 350, and at 500 as many things known of its materials as there are.
pub(in crate::app) fn buildup_levels<'a>(p: Palette, l: Language, lib: &Library, b: &BuildUp) -> Element<'a, Message> {
    use bim_library::detail::{Detail, Shown};
    let total = b.thickness();
    let height = (total * 300.0).clamp(24.0, 110.0) as f32;
    let mut levels = iced::widget::Row::new().spacing(6);
    for detail in Detail::ALL {
        let bands = b.at(detail).iter().map(|band| (band.thickness, band.material.and_then(|key| lib.material(key)).map_or(HatchKind::Generic, |m| m.hatch), [0, 0, 0])).collect();
        let look = canvas_widget(Section { bands, depth: total, line: p.text, plain: detail.material() == Shown::Outline }).width(Fill).height(height);
        // how much is filled in of the materials it is of, at this level
        let known: usize = b.layers.iter().map(|layer| layer.material.as_str()).collect::<std::collections::BTreeSet<_>>().into_iter().filter_map(|key| lib.material(key)).map(|m| m.data_at(detail, lang(l)).len()).sum();
        let about = format!("{} {}", known, l.text("gegevens", "data"));
        levels = levels.push(column![text(detail.name()).size(11).color(p.text), look, small(about, p)].spacing(2).width(Fill));
    }
    column![small(l.text("Detailniveaus", "Levels of detail").to_string(), p), levels].spacing(3).into()
}

/// A build-up's section alone: its layers as bands with their hatches, the exterior or the top up.
pub(in crate::app) fn buildup_section<'a>(p: Palette, lib: &Library, b: &BuildUp) -> Element<'a, Message> {
    let bands = b.layers.iter().map(|layer| (layer.thickness, lib.material(&layer.material).map_or(HatchKind::Generic, |m| m.hatch), lib.material(&layer.material).map_or([175, 182, 195], |m| m.colour))).collect();
    let total = b.thickness();
    let height = (total * 400.0).clamp(24.0, 150.0) as f32;
    canvas_widget(Section { bands, depth: total, line: p.text, plain: false }).width(Fill).height(height).into()
}

/// A system type drawn as its face, a few bays and rows of it as the kernel generates them, with a
/// section through its layers when it has any, and its grid, members, panels and layers listed.
pub(in crate::app) fn system_detail<'a>(p: Palette, l: Language, lib: &Library, t: &SystemType) -> Element<'a, Message> {
    let colour = |key: &str| lib.material(key).map_or([175, 182, 195], |m| m.colour);
    let material = |key: &str| lib.material(key).map_or(key.to_string(), |m| m.name(lang(l)).to_string());
    let line = |key: &str, what: String| -> Element<'a, Message> {
        let c = rgb(colour(key));
        let swatch = container(text("")).width(10).height(10).style(move |_| Palette::swatch(c));
        row![swatch, text(what).size(11).color(p.text).width(Fill).wrapping(Wrapping::WordOrGlyph)].spacing(6).align_y(Center).into()
    };
    let size = |w: f64, d: f64| format!("{}×{}", mm(w, l), mm(d, l));
    let mut list = Column::new().spacing(2);
    let pattern = t.grid.pattern.name(t.group, lang(l)).map_or(String::new(), |n| format!(" · {n}"));
    list = list.push(small(format!("{} {} × {} mm{pattern}", l.text("Raster", "Grid"), mm(t.grid.bay, l), mm(t.grid.row, l)), p));
    let members = member_word(t.group, l);
    list = list.push(line(&t.members.material, format!("{members}: {} {}", material(&t.members.material), size(t.members.width, t.members.depth))));
    if let Some(framing) = t.members.framing {
        list = list.push(small(
            format!(
                "{} {} · {} {} · {} {} mm",
                l.text("Onderregels", "Bottom plates"),
                framing.bottom_plates,
                l.text("bovenregels", "top plates"),
                framing.top_plates,
                l.text("latei", "header"),
                mm(framing.header, l)
            ),
            p,
        ));
        if let Some(unit) = framing.unit {
            list = list.push(small(format!("{} {} mm", l.text("Prefab-elementen tot", "Prefab units up to"), mm(unit, l)), p));
        }
        let lengths: Vec<String> = framing.lengths.iter().flatten().map(|u| mm(*u, l)).collect();
        if !lengths.is_empty() {
            list = list.push(small(format!("{} {} mm", l.text("Voorkeurslengtes", "Preferred lengths"), lengths.join(" · ")), p));
        }
        if let Some(shortest) = framing.shortest {
            list = list.push(small(format!("{} {} mm", l.text("Kortste element", "Shortest unit"), mm(shortest, l)), p));
        }
        for band in framing.wide.iter().flatten() {
            list = list.push(small(format!("{} {} mm: {} {} mm", l.text("Opening breder dan", "Opening wider than"), mm(band.over, l), l.text("latei", "header"), mm(band.high, l)), p));
        }
        let studs = match framing.studs {
            bim_library::StudStart::Start => None,
            bim_library::StudStart::End => Some(l.text("Stijlen vanaf het eind", "Studs from the end")),
            bim_library::StudStart::Centre => Some(l.text("Stijlen vanuit het midden", "Studs from the middle")),
        };
        if let Some(studs) = studs {
            list = list.push(small(studs.to_string(), p));
        }
        let c = framing.clearance;
        if c != bim_library::Clearance::default() {
            list = list.push(small(format!("{} {} · {} · {} mm", l.text("Stelruimte zijkant, boven, onder", "Clearance at the sides, top, bottom"), mm(c.sides, l), mm(c.top, l), mm(c.bottom, l)), p));
        }
    }
    list = list.push(line(&t.panels.material, format!("{}: {} {}", l.text("Panelen", "Panels"), material(&t.panels.material), mm(t.panels.thickness, l))));
    for layer in &t.layers {
        let sign = if layer.offset < 0.0 { "−" } else { "+" };
        let members = layer.members.as_ref().map_or(String::new(), |m| format!(", {} {}", material(&m.material), size(m.width, m.depth)));
        let what = format!(
            "{} {sign}{}: {} {}{members}, {} {} × {}",
            l.text("Laag", "Layer"),
            mm(layer.offset.abs(), l),
            material(&layer.panels.material),
            mm(layer.panels.thickness, l),
            l.text("raster", "grid"),
            mm(layer.grid.bay, l),
            mm(layer.grid.row, l)
        );
        list = list.push(line(&layer.panels.material, what));
    }
    if t.corners == Corner::Mitre {
        list = list.push(small(l.text("Hoeken in verstek", "Mitred corners").to_string(), p));
    }
    if let Some(height) = t.lying {
        list = list.push(small(format!("{} {} mm", l.text("Liggend op", "Lying at"), mm(height, l)), p));
    }
    let (class, predefined) = t.group.ifc_type();
    list = list.push(small(format!("{class} {predefined}"), p));
    let mut drawn = column![system_face(p, lib, t)].spacing(6);
    if !t.layers.is_empty() {
        drawn = drawn.push(system_cut(p, lib, t));
    }
    drawn.push(list).push(system_levels(p, l, lib, t)).into()
}

/// A look at a material on a tile: the hatch of a cut through it over a strip of its colour in the
/// 3D model.
pub(in crate::app) fn material_look<'a>(p: Palette, m: &Material) -> Element<'a, Message> {
    let c = rgb(m.colour);
    let colour = container(text("")).width(Fill).height(10).style(move |_| Palette::swatch(c));
    // its own hatch of the catalogue, where it has one
    if let Some(hatch) = m.catalogue_hatch() {
        return column![crate::app::libraries::tile_hatch_look(hatch, p, 56.0, crate::app::libraries::HATCH_LOOK_SCALE), colour].spacing(4).into();
    }
    column![canvas_widget(Section { bands: vec![(1.0, m.hatch, m.colour)], depth: 1.0, line: p.text, plain: false }).width(Fill).height(56), colour].spacing(4).into()
}

/// A look at a build-up on a tile: its section, `height` high whatever its thickness.
pub(in crate::app) fn buildup_look<'a>(p: Palette, lib: &Library, b: &BuildUp, height: f32) -> Element<'a, Message> {
    let bands = b.layers.iter().map(|layer| (layer.thickness, lib.material(&layer.material).map_or(HatchKind::Generic, |m| m.hatch), lib.material(&layer.material).map_or([175, 182, 195], |m| m.colour))).collect();
    canvas_widget(Section { bands, depth: b.thickness(), line: p.text, plain: false }).width(Fill).height(height).into()
}

/// A look at a system type on a tile: its face, `height` high.
pub(in crate::app) fn system_look<'a>(p: Palette, lib: &Library, t: &SystemType, height: f32) -> Element<'a, Message> {
    let face = elevation(t, lib, p.text);
    // as wide as the face is at that height, so it stands in the middle of its tile
    let width = ((height - 8.0) * (face.size[0] / face.size[1].max(1e-6)) as f32 + 8.0).clamp(24.0, 168.0);
    container(canvas_widget(face).width(width).height(height)).width(Fill).align_x(Center).into()
}

/// What the members of a system of `group` are: a frame's mullions and transoms, a ceiling's
/// profiles, or joints.
pub(in crate::app) fn member_word(group: SystemGroup, l: Language) -> &'static str {
    match group {
        SystemGroup::CurtainWall | SystemGroup::Frame | SystemGroup::TimberFrame | SystemGroup::MetalStud | SystemGroup::SteelFrame => l.text("Stijlen en regels", "Members"),
        SystemGroup::Ceiling => l.text("Profielen", "Profiles"),
        SystemGroup::Masonry | SystemGroup::Cladding | SystemGroup::Floor => l.text("Voegen", "Joints"),
    }
}

/// A system type's face alone, a few bays and rows of it as the kernel generates them.
pub(in crate::app) fn system_face<'a>(p: Palette, lib: &Library, t: &SystemType) -> Element<'a, Message> {
    let face = elevation(t, lib, p.text);
    // as high as the face's shape asks, in a canvas about 240 wide
    let tall = (240.0 * face.size[1] / face.size[0]).clamp(40.0, 170.0) as f32;
    canvas_widget(face).width(Fill).height(tall).into()
}

/// A section through a system type's face and layers alone, the exterior at the top.
pub(in crate::app) fn system_cut<'a>(p: Palette, lib: &Library, t: &SystemType) -> Element<'a, Message> {
    let section = system_section(t, lib, p.text);
    let height = (section.depth * 400.0).clamp(24.0, 150.0) as f32;
    canvas_widget(section).width(Fill).height(height).into()
}

/// The face of system type `t` as the kernel generates it, a few bays wide (as wide as a row is
/// high, at least 1.2 m) and rows high (a lying type as if it stood, without its layers), a framed
/// one with a window 1200 by 1200 in the middle as it frames one: its panels, then its members, as
/// rectangles along and up the face in their materials' colours.
fn elevation(t: &SystemType, lib: &Library, line: Color) -> Elevation {
    let bays = (t.grid.row.max(1.2) / t.grid.bay).ceil().clamp(2.0, 8.0);
    let rows = (0.9 / t.grid.row).ceil().clamp(1.0, 8.0);
    let (length, height) = (bays * t.grid.bay, rows * t.grid.row);
    let upright = SystemType { lying: None, layers: Vec::new(), ..t.clone() };
    let face = SystemDef { start: glam::DVec2::ZERO, end: glam::DVec2::new(length, 0.0), base: 0.0, height, spacing: glam::DVec2::ONE, member: glam::DVec2::ONE, panel: 1.0, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None };
    let typed = face.typed(&upright);
    let window = bim_core::Opening { along: (length - 1.2) / 2.0, sill: 0.9, width: 1.2, height: 1.2, framing: None };
    let with_window = typed.clone().filter(|_| t.members.framing.is_some()).map(|s| SystemDef { openings: vec![window], ..s });
    // without the window where it does not fit
    let mut parts = with_window.and_then(|s| bim_core::system::parts(&s).ok()).or_else(|| typed.and_then(|s| bim_core::system::parts(&s).ok())).unwrap_or_default();
    // panels first, so the members lie over their edges
    parts.sort_by_key(|part| part.class != "IfcPlate");
    let colour = |key: Option<&str>| key.and_then(|k| lib.material(k)).map_or([175, 182, 195], |m| m.colour);
    let rects = parts
        .iter()
        .map(|part| {
            let (lo, hi) = part.solid.bounds();
            ([lo.x, lo.z, hi.x, hi.z], colour(part.material.as_deref()))
        })
        .collect();
    Elevation { rects, size: [length, height], line }
}

/// A section through a system type's layers, the exterior at the top: each face as thick as its
/// deepest part, in its panels' hatch, and air where faces leave a gap.
fn system_section(t: &SystemType, lib: &Library, line: Color) -> Section {
    let bands = system_bands(t, lib, bim_library::detail::Detail::D350);
    let depth = bands.iter().map(|b| b.0).sum();
    Section { bands, depth, line, plain: false }
}

/// A profile drawn as its outline, with its sizes, area and second moments.
pub(in crate::app) fn profile_detail<'a>(p: Palette, shape: &ProfileShape, material: Option<&Material>, standard: Option<&str>) -> Element<'a, Message> {
    let mut lines = vec![match *shape {
        ProfileShape::Rectangle { width, depth } => format!("b {} · h {} mm", mm_en(width), mm_en(depth)),
        ProfileShape::Circle { diameter } => format!("d {} mm", mm_en(diameter)),
        ProfileShape::I { h, b, tw, tf, r, .. } | ProfileShape::U { h, b, tw, tf, r, .. } => format!("h {} · b {} · tw {} · tf {} · r {} mm", mm_en(h), mm_en(b), mm_en(tw), mm_en(tf), mm_en(r)),
        ProfileShape::L { h, b, t, r1, .. } => format!("h {} · b {} · t {} · r {} mm", mm_en(h), mm_en(b), mm_en(t), mm_en(r1)),
        ProfileShape::T { h, b, tw, tf, .. } => format!("h {} · b {} · tw {} · tf {} mm", mm_en(h), mm_en(b), mm_en(tw), mm_en(tf)),
        ProfileShape::Rhs { h, b, t, .. } => format!("h {} · b {} · t {} mm", mm_en(h), mm_en(b), mm_en(t)),
        ProfileShape::Chs { d, t } => format!("d {} · t {} mm", mm_en(d), mm_en(t)),
    }];
    if let Ok(props) = shape.props() {
        lines.push(format!("A {:.1} cm² · Iy {:.0} cm⁴ · Iz {:.0} cm⁴", props.area * 1e4, props.iu * 1e8, props.iv * 1e8));
    }
    if let Some(standard) = standard {
        lines.push(standard.to_string());
    }
    let mut list = Column::new().spacing(2);
    for line in lines {
        list = list.push(small(line, p));
    }
    column![profile_outline(p, shape, material, 130.0), list].spacing(6).into()
}

/// A profile's outline in its material's colour, `height` pixels high: a look at it. A small one
/// (a line of a list, a tile to pick) stands in the middle of its width; a large one at the left,
/// as the sections do.
pub(in crate::app) fn profile_outline<'a, M: 'a>(p: Palette, shape: &ProfileShape, material: Option<&Material>, height: f32) -> Element<'a, M> {
    let small = height < 80.0;
    let colour = material.map_or([95, 100, 110], |m| m.colour);
    // a small one needs no finer arcs than its pixels show
    let rings = shape.rings(if small { 5e-4 } else { 1e-4 }).unwrap_or_default();
    let size = shape.size();
    let outline = Outline { outer: rings.0, holes: rings.1, size: [size.x, size.y], fill: rgb(colour), line: p.text, centred: small };
    canvas_widget(outline).width(Fill).height(height).into()
}

/// Millimetres as in a designation: whole, or one decimal with a point.
fn mm_en(metres: f64) -> String {
    bim_library::millimetres(metres, Lang::En)
}

/// A section through layers: bands from the top down, each `thickness` of `depth` with its hatch.
struct Section {
    bands: Vec<(f64, HatchKind, [u8; 3])>,
    depth: f64,
    line: Color,
    /// Without hatches: the outlines alone, on the paper (a level of detail of 200).
    plain: bool,
}

impl canvas::Program<Message> for Section {
    type State = ();

    fn draw(&self, _state: &(), renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("Section");
        let mut frame = Frame::new(renderer, bounds.size());
        let width = (bounds.width - 2.0).min(220.0);
        let scale = (bounds.height - 2.0) / self.depth.max(1e-6) as f32; // px per metre
        let mut top = 1.0;
        for &(thickness, kind, _) in &self.bands {
            let h = thickness as f32 * scale;
            let band = Rectangle::new(Point::new(1.0, top), Size::new(width, h));
            if !self.plain {
                draw_hatch(&mut frame, band, kind.pattern(DrawingStandard::Nen47), scale);
            }
            top += h;
        }
        top = 1.0;
        for &(thickness, _, _) in &self.bands {
            let h = thickness as f32 * scale;
            frame.stroke(&Path::rectangle(Point::new(1.0, top), Size::new(width, h)), Stroke::default().with_color(self.line).with_width(1.0));
            top += h;
        }
        vec![frame.into_geometry()]
    }
}

/// A hatch in a band: its fill, then its lines (angle in degrees on paper, spacing in metres on
/// the model at `scale` px per metre), crossed lines, or one zigzag along the band.
pub(in crate::app) fn draw_hatch(frame: &mut Frame, band: Rectangle, hatch: bim_library::HatchPattern, scale: f32) {
    frame.fill_rectangle(band.position(), band.size(), rgb(hatch.fill));
    let ink = Stroke::default().with_color(rgb(hatch.line)).with_width(0.8);
    if hatch.zigzag {
        let (x0, x1, y0, y1) = (band.x, band.x + band.width, band.y, band.y + band.height);
        let step = band.height.max(4.0);
        let path = Path::new(|b| {
            b.move_to(Point::new(x0, y1));
            let mut x = x0;
            let mut up = true;
            while x < x1 {
                x = (x + step / 2.0).min(x1);
                b.line_to(Point::new(x, if up { y0 } else { y1 }));
                up = !up;
            }
        });
        frame.stroke(&path, ink);
        return;
    }
    if hatch.spacing <= 0.0 {
        return;
    }
    let spacing = (hatch.spacing as f32 * scale).max(3.0);
    // the second line of each pair, where the lines come in pairs: far enough to be seen as two
    let pair = (hatch.pair > 0.0).then(|| (hatch.pair as f32 * scale).clamp(2.0, spacing / 2.0));
    for angle in [hatch.angle as f32].into_iter().chain(hatch.crossed.then_some(hatch.angle as f32 + 90.0)) {
        for shift in [Some(0.0), pair].into_iter().flatten() {
            for (a, b) in hatch_lines(band, angle, spacing, shift) {
                frame.stroke(&Path::line(a, b), ink);
            }
        }
    }
}

/// A hatch of the catalogue over `area`: its fill (the paper where it has none), then its filled
/// areas, its lines and its dots, at `scale` px per millimetre of paper.
pub(in crate::app) fn draw_tile_hatch(frame: &mut Frame, area: Rectangle, hatch: &bim_library::Hatch, scale: f32) {
    let drawn = hatch.over([0.0, 0.0], [f64::from(area.width / scale), f64::from(area.height / scale)]);
    frame.fill_rectangle(area.position(), area.size(), drawn.fill.map_or(Color::WHITE, rgb));
    let at = |p: &[f64; 2]| Point::new(area.x + p[0] as f32 * scale, area.y + p[1] as f32 * scale);
    for (points, colour) in &drawn.areas {
        let outline = Path::new(|b| {
            b.move_to(at(&points[0]));
            for point in &points[1..] {
                b.line_to(at(point));
            }
            b.close();
        });
        frame.fill(&outline, rgb(*colour));
    }
    for strokes in &drawn.lines {
        let lines = Path::new(|b| {
            for [from, to] in &strokes.segments {
                b.move_to(at(from));
                b.line_to(at(to));
            }
        });
        frame.stroke(&lines, Stroke::default().with_color(rgb(strokes.colour)).with_width((strokes.width as f32 * scale).max(0.8)));
    }
    for dots in &drawn.dots {
        // (a dot no wider than a pixel or two is a square of that size)
        let side = (dots.width as f32 * scale).max(1.2);
        let marks = Path::new(|b| {
            for point in &dots.at {
                let centre = at(point);
                b.rectangle(Point::new(centre.x - side / 2.0, centre.y - side / 2.0), Size::new(side, side));
            }
        });
        frame.fill(&marks, rgb(dots.colour));
    }
}

/// The parallel lines `spacing` apart at `angle` degrees (anticlockwise on paper, so clockwise on
/// screen, whose y runs down) clipped to `band`, the whole of them moved `shift` across.
fn hatch_lines(band: Rectangle, angle: f32, spacing: f32, shift: f32) -> Vec<(Point, Point)> {
    let (sin, cos) = angle.to_radians().sin_cos();
    let d = (cos, -sin); // along the lines, on screen
    let n = (sin, cos); // across them
    let corners = [(band.x, band.y), (band.x + band.width, band.y), (band.x, band.y + band.height), (band.x + band.width, band.y + band.height)];
    let across: Vec<f32> = corners.iter().map(|c| c.0 * n.0 + c.1 * n.1).collect();
    let (lo, hi) = across.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
    let mut lines = Vec::new();
    let mut c = ((lo - shift) / spacing).ceil() * spacing + shift;
    while c <= hi {
        // the line n·p = c through the band: clip p = p0 + t d to the rectangle
        let p0 = (n.0 * c, n.1 * c);
        let (mut t0, mut t1) = (f32::NEG_INFINITY, f32::INFINITY);
        let mut inside = true;
        for (o, dir, min, max) in [(p0.0, d.0, band.x, band.x + band.width), (p0.1, d.1, band.y, band.y + band.height)] {
            if dir.abs() < 1e-6 {
                inside &= o >= min && o <= max;
            } else {
                let (a, b) = ((min - o) / dir, (max - o) / dir);
                t0 = t0.max(a.min(b));
                t1 = t1.min(a.max(b));
            }
        }
        if inside && t1 > t0 {
            lines.push((Point::new(p0.0 + d.0 * t0, p0.1 + d.1 * t0), Point::new(p0.0 + d.0 * t1, p0.1 + d.1 * t1)));
        }
        c += spacing;
    }
    lines
}

/// A profile's outline and holes, fitted in the canvas.
struct Outline {
    outer: Vec<glam::DVec2>,
    holes: Vec<Vec<glam::DVec2>>,
    size: [f64; 2],
    fill: Color,
    line: Color,
    /// In the middle of the canvas's width, not at its left.
    centred: bool,
}

impl<M> canvas::Program<M> for Outline {
    type State = ();

    fn draw(&self, _state: &(), renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("Outline");
        let mut frame = Frame::new(renderer, bounds.size());
        if self.outer.len() < 3 {
            return vec![frame.into_geometry()];
        }
        let margin = if self.centred { 2.0 } else { 4.0 };
        let scale = ((bounds.height - 2.0 * margin) / self.size[1].max(1e-6) as f32).min((bounds.width.min(220.0) - 2.0 * margin) / self.size[0].max(1e-6) as f32);
        let centre = Point::new(if self.centred { bounds.width / 2.0 } else { margin + self.size[0] as f32 * scale / 2.0 }, bounds.height / 2.0);
        let at = |q: &glam::DVec2| Point::new(centre.x + q.x as f32 * scale, centre.y - q.y as f32 * scale);
        let path = Path::new(|b| {
            for ring in std::iter::once(&self.outer).chain(&self.holes) {
                b.move_to(at(&ring[0]));
                for q in &ring[1..] {
                    b.line_to(at(q));
                }
                b.close();
            }
        });
        frame.fill(&path, canvas::Fill { style: canvas::Style::Solid(self.fill), rule: canvas::fill::Rule::EvenOdd });
        frame.stroke(&path, Stroke::default().with_color(self.line).with_width(1.0));
        vec![frame.into_geometry()]
    }
}

/// A system's face: rectangles (along, up, along, up) in their colours, fitted in the canvas.
struct Elevation {
    rects: Vec<([f64; 4], [u8; 3])>,
    size: [f64; 2],
    line: Color,
}

impl canvas::Program<Message> for Elevation {
    type State = ();

    fn draw(&self, _state: &(), renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("Elevation");
        let mut frame = Frame::new(renderer, bounds.size());
        let room = (bounds.width.min(260.0) - 8.0, bounds.height - 8.0);
        let scale = (room.0 / self.size[0].max(1e-6) as f32).min(room.1 / self.size[1].max(1e-6) as f32);
        let bottom = 4.0 + self.size[1] as f32 * scale;
        let edge = Stroke::default().with_color(Color { a: 0.6, ..self.line }).with_width(0.5);
        for (r, c) in &self.rects {
            let corner = Point::new(4.0 + r[0] as f32 * scale, bottom - r[3] as f32 * scale);
            let size = Size::new(((r[2] - r[0]) as f32 * scale).max(0.5), ((r[3] - r[1]) as f32 * scale).max(0.5));
            frame.fill_rectangle(corner, size, rgb(*c));
            frame.stroke(&Path::rectangle(corner, size), edge);
        }
        vec![frame.into_geometry()]
    }
}

/// Asks for a library file and reads it: the native dialog on the desktop, the browser's file
/// picker on the web.
fn import_task() -> Task<Message> {
    Task::perform(
        async {
            let file = rfd::AsyncFileDialog::new().set_title("Import library").add_filter("IFCX", &["ifcx"]).pick_file().await?;
            Some((file.file_name(), file.read().await))
        },
        |picked| Message::Library(LibraryMessage::Imported(picked)),
    )
}

/// The library file's bytes: IFCX of the library's types alone.
pub fn library_bytes(library: &Library, name: &str) -> Vec<u8> {
    let file = bim_library::ifcx::file(library, name, &format!("Open BIM Suite {}", env!("CARGO_PKG_VERSION")), &crate::export::ifcx::timestamp());
    serde_json::to_vec(&file).unwrap_or_default()
}

/// Asks where to save the library and writes it there.
#[cfg(not(target_arch = "wasm32"))]
fn export_task(library: &Library) -> Task<Message> {
    let library = library.clone();
    Task::perform(
        async move {
            let path = rfd::AsyncFileDialog::new().set_title("Export library").set_file_name("library.ifcx").add_filter("IFCX", &["ifcx"]).save_file().await?.path().to_path_buf();
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let bytes = library_bytes(&library, &name);
            Some(std::fs::write(&path, bytes).map(|()| name.clone()).map_err(|e| format!("Cannot save {name}: {e}")))
        },
        |done| Message::Library(LibraryMessage::Exported(done)),
    )
}

/// The browser has no save dialog: the library goes to the downloads.
#[cfg(target_arch = "wasm32")]
fn export_task(library: &Library) -> Task<Message> {
    let bytes = library_bytes(library, "library.ifcx");
    Task::done(Message::Library(LibraryMessage::Exported(Some(crate::web::download("library.ifcx", &bytes, "application/json").map(|()| "library.ifcx".to_string())))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn simulator(app: &App) -> iced_test::Simulator<'_, Message> {
        crate::app::test_ui(app, iced::Size::new(1400.0, 900.0))
    }

    fn click(app: &mut App, label: &str) {
        let mut ui = simulator(app);
        ui.click(label).unwrap_or_else(|_| panic!("no {label}"));
        let messages: Vec<Message> = ui.into_messages().collect();
        for m in messages {
            let _ = app.update(m);
        }
    }

    #[test]
    fn the_library_tab_lists_the_starter_library_and_draws_a_picked_type() {
        let mut app = App::default();
        click(&mut app, "Library");
        assert_eq!(app.explorer_tab, crate::app::ExplorerTab::Library);
        click(&mut app, "Walls");
        click(&mut app, "Brickwork-air cavity-PIR insulation-sand-lime brick 360");
        assert_eq!(app.library_view.picked, Some(Pick::BuildUp("wall.cavity-pir-360".into())));
        // its layers are listed under it
        {
            let mut ui = simulator(&app);
            assert!(ui.find("PIR insulation").is_ok());
            assert!(ui.find("Exterior side up").is_ok());
        }
        // the walls closed again, so the steel table is in view
        click(&mut app, "Walls");
        click(&mut app, "Steel profiles");
        click(&mut app, "HEA");
        click(&mut app, "HEA 200");
        assert_eq!(app.library_view.picked, Some(Pick::Steel("HEA 200".into())));
        let mut ui = simulator(&app);
        assert!(ui.find("A 53.8 cm² · Iy 3692 cm⁴ · Iz 1336 cm⁴").is_ok());
    }

    #[test]
    fn importing_a_library_file_adds_what_the_project_lacks() {
        let mut app = App::default();
        let mut other = Library::starter();
        other.add_linear_type(bim_library::LinearType::steel("column.hea-200", LinearRole::Column, "HEA 200").unwrap()).unwrap();
        let bytes = library_bytes(&other, "other.ifcx");
        let status = app.import_library("other.ifcx", &bytes);
        assert!(matches!(&status, Status::Loaded(s) if s == "other.ifcx: 1 added to the library"), "{status:?}");
        assert!(app.library.linear_type("column.hea-200").is_some());
        assert!(matches!(app.import_library("x.ifcx", b"{}"), Status::Error(_)));
    }

    #[test]
    fn a_layered_wall_written_as_ifc4_reads_back_with_its_layers() {
        use bim_core::{PlanarDef, Shape};
        use glam::DVec2;
        let mut app = App::default();
        app.new_model("Level 0");
        let wall = PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(5.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None };
        let id = app.add_element("Wall", None, Shape::Planar(wall)).unwrap();
        app.select_modelled(id);
        assert_eq!(app.assign_build_up("wall.cavity-pir-360"), 1);
        let scene = app.model.clone().unwrap();
        let said = |model: &crate::model::Model, element: u64, key: &str| model.element_props(element).into_iter().find(|(k, _)| k == key).map(|(_, v)| v);
        let layers = said(&scene, id.0, "Layers").expect("the modelled wall says its layers");
        let bytes = crate::export::to_bytes(&scene, &app.document_now(), "wall.ifc").unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        // a wall, not a proxy, with one layer set of four layers, the cavity ventilated
        assert_eq!((text.matches("=IFCWALL(").count(), text.matches("=IFCBUILDINGELEMENTPROXY(").count()), (1, 0), "{text}");
        assert_eq!((text.matches("=IFCMATERIALLAYERSET(").count(), text.matches("=IFCMATERIALLAYER(").count()), (1, 4));
        assert!(text.contains(",.T.,'air cavity'") && text.contains(",.F.,'brickwork'"), "the cavity alone is ventilated");
        assert!(text.contains("IFCMATERIALLAYERSETUSAGE(") && text.contains(".AXIS2.,.POSITIVE.,-0.18"), "centred on the axis");
        assert!(text.contains("'Brickwork-air cavity-PIR insulation-sand-lime brick 360'"));
        // read back: the same layers, thicknesses and material names, and the type's name
        let source = crate::loaders::Source::Bytes { name: "wall.ifc".into(), data: std::sync::Arc::new(bytes) };
        let back = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
        // one wall (its solids come by colour, each naming it)
        let mut read: Vec<u64> = back.layers.iter().flat_map(|l| l.elements.iter().map(|e| e.0)).collect();
        read.dedup();
        assert_eq!(read.len(), 1);
        assert_eq!(said(&back, read[0], "Layers"), Some(layers.clone()));
        assert_eq!(layers, "brickwork 100, air cavity 40, PIR insulation 100, sand-lime brick 120");
        assert_eq!(said(&back, read[0], "Type").as_deref(), Some("Brickwork-air cavity-PIR insulation-sand-lime brick 360"));
        assert_eq!(said(&back, read[0], "IfcType").as_deref(), Some("IfcWall"));
    }

    #[test]
    fn a_modelled_building_written_as_ifc4_has_its_openings_its_grid_and_extrusions() {
        use bim_core::{LinearDef, OpeningKind, PlanarDef, PointDef, ProfileDef, Shape};
        use glam::{DVec2, DVec3};
        let mut app = App::default();
        app.new_model("Level 0");
        let planar = |form, thickness| Shape::Planar(PlanarDef { form, thickness, openings: Vec::new(), build_up: None });
        let wall = app.add_element("Wall", None, planar(PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 0.0, height: 3.0 }, 0.2)).unwrap();
        let point = |x: f64, z: f64, size: DVec3, kind| Shape::Point(PointDef { at: DVec3::new(x, 0.0, z), rotation: 0.0, size, opening: Some(kind), mirrored: false, role: Default::default() });
        let door = app.add_element("Door", None, point(1.5, 0.0, DVec3::new(0.9, 0.04, 2.1), OpeningKind::Door)).unwrap();
        let window = app.add_element("Window", None, point(4.5, 0.9, DVec3::new(1.2, 0.04, 1.2), OpeningKind::Window)).unwrap();
        // apart from the wall and each other, so no joint changes their ends
        let slab = vec![DVec2::new(20.0, 0.0), DVec2::new(25.0, 0.0), DVec2::new(25.0, 4.0), DVec2::new(20.0, 4.0)];
        app.add_element("Floor", None, planar(PlanarForm::Slab { outline: slab, holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None }, 0.25)).unwrap();
        let linear = |start: DVec3, end: DVec3| Shape::Linear(LinearDef { start, end, profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() });
        app.add_element("Column", None, linear(DVec3::new(10.0, 5.0, 0.0), DVec3::new(10.0, 5.0, 3.0))).unwrap();
        app.add_element("Beam", None, linear(DVec3::new(12.0, 8.0, 3.0), DVec3::new(17.0, 8.0, 3.0))).unwrap();
        // two grid lines, one each way
        app.modeller.model.add_grid(DVec2::new(-1.0, -2.0), DVec2::new(-1.0, 10.0)).unwrap();
        app.modeller.model.add_grid(DVec2::new(-2.0, -1.0), DVec2::new(30.0, -1.0)).unwrap();
        app.show_modelled();
        let scene = app.model.clone().unwrap();
        let bytes = crate::export::to_bytes(&scene, &app.document_now(), "building.ifc").unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        let count = |what: &str| text.matches(what).count();
        // the door and the window each fill an opening that voids the wall
        assert_eq!((count("=IFCOPENINGELEMENT("), count("=IFCRELVOIDSELEMENT("), count("=IFCRELFILLSELEMENT(")), (2, 2, 2), "{text}");
        // one of each: found by its class
        let entity = |class: &str| text.lines().find(|l| l.contains(&format!("={class}("))).and_then(|l| l.split('=').next()).map(str::to_string).unwrap_or_else(|| panic!("{class}"));
        let (wall_ref, door_ref, window_ref) = (entity("IFCWALL"), entity("IFCDOOR"), entity("IFCWINDOW"));
        assert_eq!(text.lines().filter(|l| l.contains("=IFCRELVOIDSELEMENT(") && l.contains(&format!(",{wall_ref},"))).count(), 2);
        for filler in [&door_ref, &window_ref] {
            assert!(text.lines().any(|l| l.contains("=IFCRELFILLSELEMENT(") && l.ends_with(&format!(",{filler});"))), "{filler} fills an opening");
        }
        // the grid: one axis each way
        assert_eq!((count("=IFCGRID("), count("=IFCGRIDAXIS(")), (1, 2));
        // wall, slab, column and beam extruded; the door and window, of frames and leaves, stay triangles
        assert_eq!(count("=IFCEXTRUDEDAREASOLID("), 4 + 2, "four bodies and two openings");
        assert!(count("'SweptSolid'") >= 6 && count("'Tessellation'") >= 2);
        let _ = (wall, door, window);
        // read back by the app's own reader: the walls, slab, column, beam, door and window, and the grid
        let source = crate::loaders::Source::Bytes { name: "building.ifc".into(), data: std::sync::Arc::new(bytes) };
        let back = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
        let mut names: Vec<String> = back.project.grids.iter().map(|g| g.name.clone()).collect();
        names.sort();
        assert_eq!(names.len(), 2, "{names:?}");
        let mut classes: Vec<String> = back.props.keys().filter_map(|&id| back.element_props(id).into_iter().find(|(k, _)| k == "IfcType").map(|(_, v)| v)).collect();
        classes.sort();
        classes.dedup();
        for class in ["IfcWall", "IfcSlab", "IfcColumn", "IfcBeam", "IfcDoor", "IfcWindow"] {
            assert!(classes.iter().any(|c| c == class), "{class} in {classes:?}");
        }
    }

    #[test]
    fn a_selected_wall_takes_a_build_up_and_keeps_it_in_ifcx() {
        use bim_core::{PlanarDef, Shape};
        use glam::DVec2;
        let mut app = App::default();
        app.new_model("Level 0");
        let wall = PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(5.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None };
        let id = app.add_element("Wall", None, Shape::Planar(wall)).unwrap();
        app.select_modelled(id);
        assert_eq!(app.assignable(Role::Wall), vec![id]);
        assert!(app.assignable(Role::Floor).is_empty(), "a floor type does not fit a wall");
        assert_eq!(app.assign_build_up("wall.cavity-pir-360"), 1);
        let Shape::Planar(p) = &app.modeller.model.get(id).unwrap().shape else { panic!() };
        assert!((p.total_thickness() - 0.36).abs() < 1e-12 && p.build_up.as_ref().unwrap().id == "wall.cavity-pir-360");
        assert_eq!(app.selected_modelled(), vec![id], "it stays selected");
        // three solids (the cavity has none) in the colours of brick, PIR and sand-lime
        let parts = app.modeller.model.evaluate(id).unwrap();
        assert_eq!(parts.iter().map(|p| p.material.as_deref().unwrap()).collect::<Vec<_>>(), ["brick", "insulation-pir", "sand-lime"]);
        let scene = crate::app::modeller::viewer_model(&app.modeller.model, &[], &app.library);
        let colours: std::collections::HashSet<[u8; 4]> = scene.layers[0].colors.as_ref().unwrap().iter().copied().collect();
        assert!(colours.contains(&[205, 140, 115, 255]) && colours.contains(&[225, 220, 205, 255]), "{colours:?}");
        let props = scene.element_props(id.0);
        let prop = |k: &str| props.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
        assert_eq!(prop("Type").as_deref(), Some("Brickwork-air cavity-PIR insulation-sand-lime brick 360"));
        assert_eq!(prop("Layers").as_deref(), Some("brickwork 100, air cavity 40, PIR insulation 100, sand-lime brick 120"));
        // the definition, with its layers, goes into IFCX and comes back
        let definition: serde_json::Value = serde_json::from_str(&prop(crate::export::ifcx::DEFINITION).unwrap()).unwrap();
        let back: Vec<bim_core::Element> = serde_json::from_value(definition).unwrap();
        assert_eq!(back[0].shape, app.modeller.model.get(id).unwrap().shape);
    }

    #[test]
    fn the_library_tab_lists_the_system_types_and_draws_one() {
        let mut app = App::default();
        click(&mut app, "Library");
        click(&mut app, "Systems");
        click(&mut app, "Masonry");
        click(&mut app, "Brickwork 100 220×62.5 stretcher bond");
        assert_eq!(app.library_view.picked, Some(Pick::System("system.masonry-waal-stretcher".into())));
        let mut ui = simulator(&app);
        assert!(ui.find("Joints: mortar 10×90").is_ok());
        assert!(ui.find("Panels: brickwork 100").is_ok());
        // its face as the kernel makes it: six bays, eight courses, each shifted course with half
        // a brick at either end
        let face = elevation(app.library.system_type("system.masonry-waal-stretcher").unwrap(), &app.library, Color::BLACK);
        let bricks = face.rects.iter().filter(|(_, c)| *c == [205, 140, 115]).count();
        assert_eq!(bricks, 4 * 6 + 4 * 7);
        // a timber frame's section from the exterior in: the breather membrane, the frame, plywood,
        // the vapour control layer, the service zone, gypsum board
        let frame = app.library.system_type("system.timber-frame-140").unwrap().clone();
        let section = system_section(&frame, &app.library, Color::BLACK);
        let thick: Vec<String> = section.bands.iter().map(|b| format!("{:.4}", b.0)).collect();
        assert_eq!(thick, ["0.0005", "0.1400", "0.0180", "0.0002", "0.0450", "0.0125"]);
        drop(ui);
        click(&mut app, "Timber frames");
        click(&mut app, "Timber frame 38×140 c/c 600");
        let mut ui = simulator(&app);
        assert!(ui.find("Bottom plates 1 · top plates 1 · header 200 mm").is_ok() && ui.find("Prefab units up to 3300 mm").is_ok());
        // its face: the plates through, studs between them
        let face = elevation(&frame, &app.library, Color::BLACK);
        let timber = face.rects.iter().filter(|(_, c)| *c == [205, 165, 115]).map(|(r, _)| r[2] - r[0]).fold(0.0, f64::max);
        assert!((timber - face.size[0]).abs() < 1e-9, "a plate as long as the face");
        // a window in the middle, framed: its header 200 high over the window and its trimmers,
        // nothing in the window itself
        let header = face.rects.iter().find(|(r, _)| (r[3] - r[1] - 0.2).abs() < 1e-9).map(|(r, _)| *r).expect("a header");
        assert!((header[1] - 2.1).abs() < 1e-9 && (header[2] - header[0] - (1.2 + 2.0 * 0.038)).abs() < 1e-9, "{header:?}");
        let middle = (face.size[0] / 2.0, 1.5);
        assert!(face.rects.iter().all(|(r, _)| !(r[0] < middle.0 && middle.0 < r[2] && r[1] < middle.1 && middle.1 < r[3])));
    }

    #[test]
    fn a_selected_system_takes_a_system_type_with_its_layers() {
        use glam::DVec2;
        let mut app = App::default();
        app.new_model("Level 0");
        let s = SystemDef { start: DVec2::ZERO, end: DVec2::new(2.4, 0.0), base: 0.0, height: 2.7, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None };
        let id = app.add_element("Curtain wall", None, Shape::System(s)).unwrap();
        app.select_modelled(id);
        assert_eq!(app.assignable_systems("system.timber-frame-140"), vec![id]);
        assert!(app.assignable_systems("system.ceiling-600x600").is_empty(), "a lying type does not fit an upright system");
        assert_eq!(app.assign_system_type("system.timber-frame-140"), 1);
        assert_eq!(app.selected_modelled(), vec![id], "it stays selected");
        // the frame's plates and studs at 600 and the service zone's battens, mineral wool in both,
        // plywood and gypsum boards of 1200, the membranes in courses of 1.5 m
        let parts = app.modeller.model.evaluate(id).unwrap();
        let count = |m: &str| parts.iter().filter(|p| p.material.as_deref() == Some(m)).count();
        assert_eq!((count("timber"), count("mineral-wool"), count("plywood"), count("gypsum-board")), (2 * 7, 2 * 4, 2, 2));
        assert_eq!((count("breather-membrane"), count("vapour-control-membrane")), (2, 2));
        let scene = crate::app::modeller::viewer_model(&app.modeller.model, &[], &app.library);
        let colours: HashSet<[u8; 4]> = scene.layers[0].colors.as_ref().unwrap().iter().copied().collect();
        assert!(colours.contains(&[222, 196, 150, 255]) && colours.contains(&[240, 240, 236, 255]), "{colours:?}");
        let props = scene.element_props(id.0);
        let prop = |k: &str| props.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
        assert_eq!(prop("Type").as_deref(), Some("Timber frame 38×140 c/c 600"));
        // the definition, with its type, goes into IFCX and comes back
        let definition: serde_json::Value = serde_json::from_str(&prop(crate::export::ifcx::DEFINITION).unwrap()).unwrap();
        let back: Vec<bim_core::Element> = serde_json::from_value(definition).unwrap();
        assert_eq!(back[0].shape, app.modeller.model.get(id).unwrap().shape);
    }

    #[test]
    fn hatch_lines_stay_in_their_band() {
        let band = Rectangle::new(Point::new(10.0, 20.0), Size::new(100.0, 30.0));
        for angle in [0.0, 45.0, 90.0, 135.0] {
            let lines = hatch_lines(band, angle, 8.0, 0.0);
            assert!(!lines.is_empty(), "{angle}");
            for (a, b) in lines {
                for q in [a, b] {
                    assert!(q.x >= 10.0 - 1e-3 && q.x <= 110.0 + 1e-3 && q.y >= 20.0 - 1e-3 && q.y <= 50.0 + 1e-3, "{angle}: {q:?}");
                }
            }
        }
        assert_eq!(hatch_lines(band, 0.0, 8.0, 0.0).len(), 4, "horizontal lines 8 px apart in a band 30 high");
        // the second lines of pairs: the same lines moved across, those that still fall in the band
        // (at 24, 32, 40 and 48 the first; at 27, 35 and 43 the second, 51 is outside)
        let (first, second) = (hatch_lines(band, 0.0, 8.0, 0.0), hatch_lines(band, 0.0, 8.0, 3.0));
        assert_eq!(second.len(), 3);
        assert!(first.iter().zip(&second).all(|(a, b)| (b.0.y - a.0.y - 3.0).abs() < 1e-3), "{first:?} {second:?}");
    }

    #[test]
    fn brickwork_is_hatched_with_pairs_of_lines_in_a_drawing() {
        use bim_library::{DrawingStandard, HatchKind};
        // under NEN 47 the rows come twice, the second their gap across; elsewhere once
        let pattern: crate::hatching::Pattern = HatchKind::Brick.pattern(DrawingStandard::Nen47).into();
        assert_eq!(pattern.grids.len(), 2);
        let (a, b) = (&pattern.grids[0], &pattern.grids[1]);
        assert_eq!((a.angle, a.offset, a.origin), (b.angle, b.offset, [0.0, 0.0]));
        let (sin, cos) = a.angle.sin_cos();
        // (the second row's start lies its gap from the first row, measured across the rows)
        let across = -sin * b.origin[0] + cos * b.origin[1];
        let along = cos * b.origin[0] + sin * b.origin[1];
        assert!((across - 0.01875).abs() < 1e-12 && along.abs() < 1e-12 && (a.offset - 0.1125).abs() < 1e-12, "{b:?}");
        let din: crate::hatching::Pattern = HatchKind::Brick.pattern(DrawingStandard::Din1356).into();
        assert_eq!(din.grids.len(), 1);
    }
}
