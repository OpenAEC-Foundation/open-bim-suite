//! The placement strip: while a modelling tool is on, a strip over the view holds the type and the
//! sizes its next element gets, as the option bars and type selectors of other modellers do
//! (`docs/superpowers/specs/2026-11-10-modeller-ribbon-design.md`).
//!
//! - **Type**: a wall's or slab's build-up and a curtain wall's system type from the project's
//!   library, a column's or beam's steel profile from the catalogue; or none, sized in the strip.
//! - **Sizes**: a wall's thickness, height and base; a slab's thickness and top; a member's
//!   profile size and height; an object's size; a door's or window's size and sill. An empty
//!   height runs up to the next level.
//! - **Location line**: whether a wall stands on the line drawn with its axis, its exterior face
//!   or its interior face (the exterior is on the wall's right). Walls drawn one after the other
//!   on a face still meet at their corners: the last one's end and the next one's start go to
//!   where their axes cross.
//! - **Alignment**: whether a beam lies on the line drawn with its axis, its left side or its
//!   right side (left and right as seen from its start to its end).
//! - **Grade**: a column's or beam's strength class (steel S235, concrete C30/37), kept with the
//!   element.
//! - **Chain**: whether the next wall, beam or curtain wall starts where the last one ended.
//!
//! A value is used as soon as it is valid; until then the field keeps what was typed. The preview
//! follows the strip, so what shows is what a click places.

use crate::ModellerExt3;
use crate::{TakeOverExt, SelectExt, SketchExt};
use crate::transform::TransformExt;
use crate::type_select::TypeSelectExt;
use crate::{reference, LinearPreset, ModelTool, Reference};
use crate::app::{App, Message};
use crate::document::parse_elevation;
use crate::theme::Palette;
use bim_core::element::PlanarForm;
use bim_core::{PlanarDef, Shape};
use glam::{DVec2, DVec3};
use openaec_ui::design::a11y::menu::pick_list;
use iced::widget::{button, container, text, text_input, Row};
use iced::{Center, Element, Fill};
use openaec_ui::Language;

pub use crate::app::kinds::modeller::placement::{LevelOn, LocationLine};

pub use crate::app::kinds::modeller::placement::Settings;

/// The strength classes the strip offers a column, a beam or a pile: every one the library has
/// the values of, for structural steel, concrete and timber.
pub fn grades() -> impl Iterator<Item = &'static str> {
    use bim_library::class::{classes, Family};
    [Family::Steel, Family::Concrete, Family::Timber].into_iter().flat_map(|of| classes().iter().filter(move |c| c.family == of).map(|c| c.name.as_str()))
}

pub use crate::app::kinds::modeller::placement::PlaceField;

pub use crate::app::kinds::modeller::placement::PlaceMessage;


#[easy_ext::ext(PlacementExt)]
pub impl App {
    /// Whether something is picked that [`Self::create_similar`] can make more of.
    fn can_create_similar(&self) -> bool {
        self.modeller.in_modeller && (!self.sel.is_empty() || self.mark_pick.is_some() || self.picked_grid.is_some() || self.picked_level.is_some())
    }

    /// What is selected has no tool that draws its like: a copy of it follows the cursor.
    fn copy_as_similar(&mut self) {
        self.select_tool();
        self.begin_transform(crate::transform::TransformKind::Copy);
    }

    /// Nothing can be made like what is picked: that is said, and how to go on.
    fn no_similar(&mut self, l: Language) {
        self.status = crate::app::Status::Error(l.text("Hiervan is geen vergelijkbaar object te maken. Selecteer een object van het model.", "Nothing similar can be made of this. Select an object of the model.").to_string());
    }

    /// Create similar: the tool that makes the element selected, with its type and sizes, so the
    /// next one drawn is like it. Of several of one kind the last says how; what no tool draws (a
    /// group, a selection of different things, a bar) is copied; a join takes the tool that joins.
    fn create_similar(&mut self, l: Language) {
        // what is picked on the drawing shown is no element, yet it has a tool that makes its
        // like: a dimension, a text, a level mark, a line, a section; and a grid line its own
        if let Some(pick) = self.mark_pick {
            use crate::app::drawings::marks::MarkPick;
            use crate::app::kinds::modeller::keys::ModelKey;
            let level_mark = |app: &Self, i: usize| app.shown_view().and_then(|view| app.document.view_notes(view)?.get(i).map(|n| n.level)).unwrap_or(false);
            let key = match pick {
                MarkPick::Dimension(_) => ModelKey::Dimension,
                MarkPick::Note(i) if level_mark(self, i) => ModelKey::LevelMark,
                MarkPick::Note(_) => ModelKey::Text,
                MarkPick::Line(_) => ModelKey::DrawLine,
                MarkPick::Section(_) => ModelKey::Section,
                // an image has no tool that draws one like it: it is laid from a file
                MarkPick::Image(_) | MarkPick::Sign(_) | MarkPick::Fill(_) | MarkPick::Crop => return self.no_similar(l),
            };
            return crate::key_actions::KeyActionsExt::model_key(self, key, l);
        }
        if self.picked_grid.is_some() && self.selected_modelled().is_empty() {
            return crate::key_actions::KeyActionsExt::model_key(self, crate::app::kinds::modeller::keys::ModelKey::Grid, l);
        }
        let chosen = self.selected_modelled();
        if chosen.is_empty() && self.sel.is_empty() && self.picked_level.is_some() {
            return self.copy_as_similar();
        }
        let mut one = None;
        if chosen.len() > 1 {
            let kind = |id: &bim_core::ElementId| self.modeller.model.get(*id).map(|e| (std::mem::discriminant(&e.shape), e.linear_kind(), matches!(&e.shape, Shape::Planar(p) if matches!(p.form, PlanarForm::Wall { .. }))));
            if crate::groups::GroupsExt::selected_group(self).is_some() || !chosen.iter().all(|id| kind(id) == kind(&chosen[0])) {
                return self.copy_as_similar();
            }
            one = chosen.last().and_then(|id| self.modeller.model.get(*id)).cloned();
        }
        let Some(e) = one.or_else(|| self.defined().cloned()).or_else(||self.copy_file_component().map(|e|*e)).or_else(|| {
            let shape = self.reference_wall_shape()?;
            Some(bim_core::Element::in_project(&self.modeller.model.grid, "", None, shape))
        }) else { return self.no_similar(l) };
        // (a bar by itself has no tool of one line)
        if e.linear_kind() == Some(bim_core::LinearKind::ReinforcingBar) {
            return self.copy_as_similar();
        }
        let level = e.level.as_deref().and_then(|path| self.document.level(path));
        let base_level = level.map(|l| l.elevation);
        let of = |tool: ModelTool| self.modeller.placement.of(tool);
        let (tool, settings) = match e.shape_in_project(&self.modeller.model.grid) {
            Shape::Planar(p) => {
                let kind = p.build_up.as_ref().map(|b| b.id.clone());
                match p.form {
                    // a wall up to its level stays so; one with a height of its own keeps it
                    PlanarForm::Wall { base, height, .. } => {
                        let source = base_level.or_else(|| self.document.levels().iter()
                            .min_by(|a,b| (a.elevation-base).abs().total_cmp(&(b.elevation-base).abs())).map(|l| l.elevation)).unwrap_or(0.);
                        (ModelTool::Wall, Settings { kind, width: p.total_thickness(), offset: base-source,
                            height: e.top.is_none().then_some(height), ..of(ModelTool::Wall) })
                    },
                    PlanarForm::Slab { role, top, .. } => {
                        let (z,storey,_) = self.work_plane();
                        let offset = top-z-if role==bim_core::SlabRole::Roof {storey} else {0.};
                        (ModelTool::Slab, Settings { kind, width: p.total_thickness(), role, offset, ..of(ModelTool::Slab) })
                    },
                    PlanarForm::Stair { height, risers, ref shape, railing, .. } => {
                        let width = if let bim_core::StairShape::Run { width, .. } = shape { *width } else { of(ModelTool::Stair).width };
                        let (mut s, turned) = (of(ModelTool::Stair), if let bim_core::StairShape::Spiral { turn, width, .. } = shape { Some((*turn, *width)) } else { None });
                        s.spiral = turned.is_some();
                        if let Some((turn, width)) = turned {
                            (s.mirrored, s.width) = (turn < 0.0, width);
                        } else if let bim_core::StairShape::Run { winders, .. } = shape {
                            (s.winders, s.width) = (*winders, width);
                        }
                        (ModelTool::Stair, Settings { height: Some(height), sill: risers as f64, railing, ..s })
                    }
                }
            }
            Shape::Linear(d) => {
                // one tool for every kind: the kind of the element and, for a run of a service, the
                // shape of its profile
                let kind = e.linear_kind().filter(|k| k.is_member() || k.is_service() || *k == bim_core::LinearKind::Pile).unwrap_or(bim_core::LinearKind::Beam);
                let tool = ModelTool::Linear(kind);
                if kind.is_service() {
                    use bim_library::ProfileShape as P;
                    let (width, depth, round) = match &d.profile {
                        bim_core::ProfileDef::Catalogue { shape: P::Chs { d, .. }, .. } => (*d, *d, true),
                        p if kind == bim_core::LinearKind::CableTray => {
                            let (w, h) = p.profile().map_or((0.3, 0.06), |q| (2.0 * q.support(glam::DVec2::X), 2.0 * q.support(glam::DVec2::Y)));
                            (w, h, false)
                        }
                        bim_core::ProfileDef::Catalogue { shape: P::Rhs { h, b, .. }, .. } => (*b, *h, false),
                        _ => (of(tool).width, of(tool).depth, false),
                    };
                    (tool, Settings { width, depth, round: round && (kind.has_section_choice() || kind.has_section_of_type()), service: e.service.filter(|v| Some(v.role()) == tool.service()), ..of(tool) })
                } else {
                let mut s = of(tool);
                match &d.profile {
                    bim_core::ProfileDef::Rectangle { width, height } => (s.kind, s.width, s.depth) = (None, *width, *height),
                    // a steel profile by its designation, a type of the library by its name
                    bim_core::ProfileDef::Catalogue { designation, .. } => {
                        let links = suite_app::app::type_follow::linear_links(&self.library);
                        let typed = suite_app::app::type_follow::link_of(&links,&e).map(|t|t.id.clone());
                        s.kind = typed.or_else(|| bim_core::ProfileDef::steel(designation).map(|_| designation.clone())).or(s.kind);
                    }
                    _ => {}
                }
                if kind.is_pile_candidate() {
                    // (of a pile the height of its head counts, of a column that of its foot)
                    let from = if reference(kind) == Reference::Hangs { d.start.z.max(d.end.z) } else { d.start.z.min(d.end.z) };
                    s.offset = from - self.work_plane().0;
                    s.height = Some((d.end.z-d.start.z).abs());
                } else if (d.end.z-d.start.z).abs() < 1e-6 {
                    if let Ok(section) = d.profile.profile() {
                        s.height = Some(d.start.z + section.support(glam::DVec2::Y) - self.work_plane().0);
                    }
                }
                s.grade = e.grade.clone();
                (tool, s)
                }
            }
            Shape::System(d) => (ModelTool::System, Settings { kind: d.system_type.as_ref().map(|t| t.id.clone()), height: e.top.is_none().then_some(d.height), ..of(ModelTool::System) }),
            Shape::Point(d) => {
                let tool = match d.opening {
                    Some(bim_core::OpeningKind::Door) => ModelTool::Door,
                    Some(bim_core::OpeningKind::Window) => ModelTool::Window,
                    Some(bim_core::OpeningKind::Void) => ModelTool::Void,
                    None if d.role.is_object() => ModelTool::Point,
                    None if e.cast_in.as_ref().is_some_and(|c| c.kind.recess()) => ModelTool::Recess,
                    None if e.cast_in.is_some() => ModelTool::CastIn,
                    None => ModelTool::Appliance,
                };
                let mut s = Settings { kind:e.object_type.clone(), width: d.size.x, height: Some(d.size.z), ..of(tool) };
                if matches!(tool, ModelTool::Point | ModelTool::Appliance | ModelTool::Recess) {
                    s.depth = d.size.y;
                }
                if let Some(form) = e.void_form() {
                    (s.depth, s.mirrored, s.round) = (form.draft, form.left, form.round);
                    if form.lying {
                        s.height = Some(d.size.y);
                    }
                }
                if tool == ModelTool::Appliance {
                    (s.appliance, s.service) = (d.role, e.service);
                }
                if let Some(cast) = e.cast_in.as_ref().filter(|_| tool.on_face()) {
                    s = Settings { cast_in: cast.kind, round: cast.kind.round(), neck: cast.neck.unwrap_or_default(), ..s };
                }
                (tool, s)
            }
            Shape::Connection(_) => {
                self.select_tool();
                self.sel.clear();
                self.toggle_pair_edit(crate::app::drawn_edit::PairKind::Trim);
                // the tool works over a floor plan
                if self.modeller.pair_edit.is_none() {
                    self.status = crate::app::Status::Error(l.text("Open eerst een plattegrond: daar maak je zo'n verbinding met twee klikken.", "Open a floor plan first: there two clicks make such a join.").to_string());
                }
                return;
            }
        };
        self.modeller.placement.set(tool, settings);
        // Start a fresh placement, including when a previous wall chain is still active.
        self.select_tool();
        self.sel.clear();
        self.start_model_tool(Some((tool, tool.label(l))));
        self.modeller.placement.studio=e.studio;
        self.modeller.points.clear();
    }
}

/// A choice of type in the strip: its id (`None`: generic) and its name.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub id: Option<String>,
    pub name: String,
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

/// A kind of the linear tool in the strip, named in the interface language.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Soort(LinearPreset, &'static str);

impl std::fmt::Display for Soort {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}

/// A service in the strip (`None`: not given), named in the interface language.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Served(pub(crate) Option<bim_core::Service>, &'static str);

/// The services a run of `role` can be of (every one when none is given), none first.
pub(crate) fn served(role: Option<bim_core::LinearRole>, l: Language) -> Vec<Served> {
    std::iter::once(Served(None, "-")).chain(bim_core::Service::ALL.into_iter().filter(|v| role.is_none_or(|role| v.role() == role)).map(|v| Served(Some(v), service_label(v, l)))).collect()
}

impl std::fmt::Display for Served {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}

pub use crate::app::kinds::modeller::placement::{service_label, Appliance, CastInChoice};

/// The name of a kind of cast-in item in the interface language.
pub fn cast_in_label(kind: bim_core::CastInKind, l: Language) -> &'static str {
    l.text(kind.name(true), kind.name(false))
}

/// The name of a kind of point element in the interface language.
pub fn appliance_label(role: bim_core::PointRole, l: Language) -> &'static str {
    use bim_core::PointRole as R;
    match role {
        R::Object => l.text("Object", "Object"),
        R::Railing => l.text("Leuning", "Railing"),
        R::Radiator => l.text("Radiator", "Radiator"),
        R::Boiler => l.text("Ketel", "Boiler"),
        R::Pump => l.text("Pomp", "Pump"),
        R::Fan => l.text("Ventilator", "Fan"),
        R::AirHandlingUnit => l.text("Luchtbehandelingskast", "Air handling unit"),
        R::AirTerminal => l.text("Rooster", "Air terminal"),
        R::Sanitary => l.text("Sanitair", "Sanitary fixture"),
        R::Valve => l.text("Afsluiter", "Valve"),
        R::Meter => l.text("Meter", "Meter"),
        R::Sprinkler => l.text("Sprinkler", "Sprinkler"),
        R::Damper => l.text("Regelklep", "Damper"),
        R::FireDamper => l.text("Brandklep", "Fire damper"),
        R::Silencer => l.text("Geluiddemper", "Silencer"),
        R::Tank => l.text("Vat", "Tank"),
        R::Outlet => l.text("Wandcontactdoos", "Socket outlet"),
        R::Light => l.text("Armatuur", "Light fixture"),
        R::Board => l.text("Groepenkast", "Distribution board"),
        R::HeatPump => l.text("Warmtepomp", "Heat pump"),
        R::FloorDrain => l.text("Vloerput", "Floor drain"),
        R::Switch => l.text("Schakelaar", "Switch"),
        R::Thermostat => l.text("Thermostaat", "Thermostat"),
        R::Sensor => l.text("Sensor", "Sensor"),
        R::Controller => l.text("Regelaar", "Controller"),
        R::CastIn => l.text("Instortvoorziening", "Cast-in item"),
    }
}

/// The sizes the service type `tool` places is made in, by their nominal names and in the order
/// of the library, and the one its settings `s` have; none without such a type.
fn sizes_of(library: &bim_library::Library, tool: ModelTool, s: &Settings) -> Option<(Vec<String>, Option<String>)> {
    let kind = tool.linear_kind().filter(|k| k.is_service())?;
    let series = library.service_type(s.kind.as_deref()?)?;
    let same = |size: &&bim_library::service::Size| (size.width - s.width).abs() < 1e-6 && (kind.is_round(s.round) || (size.height - s.depth).abs() < 1e-6);
    Some((series.sizes.iter().map(|size| size.nominal.clone()).collect(), series.sizes.iter().find(same).map(|size| size.nominal.clone())))
}

/// Whether what is placed as `role` can be of object type `t`: one of that kind of thing, and an
/// object without a kind of anything but what has a tool of its own.
pub(crate) fn takes_object(role: bim_core::PointRole, t: &bim_library::object::ObjectType) -> bool {
    use bim_core::PointRole as R;
    use bim_library::object::ObjectGroup as G;
    let of = match role {
        R::Object => return !matches!(t.group, G::Door | G::Window | G::Stair),
        R::CastIn => return false,
        R::Railing => Some(G::Railing),
        R::Radiator => Some(G::HeatEmitter),
        R::Boiler | R::HeatPump => Some(G::HeatSource),
        R::FloorDrain => Some(G::Drain),
        R::AirHandlingUnit => Some(G::VentilationUnit),
        R::AirTerminal => Some(G::AirTerminal),
        R::Sanitary => Some(G::Sanitary),
        R::Valve => Some(G::WaterFitting),
        R::Outlet => Some(G::Outlet),
        R::Light => Some(G::Luminaire),
        R::Board => Some(G::ElectricalEquipment),
        // (no group of their own: by the class the type says)
        R::Pump | R::Fan | R::Tank | R::Meter | R::Sprinkler | R::Damper | R::FireDamper | R::Silencer | R::Switch | R::Thermostat | R::Sensor | R::Controller => None,
    };
    // (one of the group that says a class of its own is another thing: a pump among the heat sources)
    let (class, _, predefined) = t.ifc();
    let same = class == role.class() && (role.class() != "IfcDamper" || (predefined == "FIREDAMPER") == (role == R::FireDamper));
    same || (of == Some(t.group) && (t.class.is_none() || !R::APPLIANCES.iter().any(|other| other.class() == class)))
}


/// A location line in the strip, named in the interface language.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Located(LocationLine, &'static str);

impl std::fmt::Display for Located {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}


/// What of a run lies at the height typed, named in the interface language.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Levelled(LevelOn, &'static str);

impl std::fmt::Display for Levelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}

/// How many winders a turn of a stair gets when it is to have them.
const WINDERS: usize = 3;

/// The fields `tool` shows, with their labels.
pub fn fields(tool: ModelTool, round: bool, l: Language) -> Vec<(PlaceField, &'static str)> {
    use PlaceField as F;
    let thickness = (F::Width, l.text("Dikte", "Thickness"));
    let (width, depth, height) = ((F::Width, l.text("Breedte", "Width")), (F::Depth, l.text("Diepte", "Depth")), (F::Height, l.text("Hoogte", "Height")));
    let base = (F::Offset, l.text("Basis", "Base"));
    match tool {
        ModelTool::Wall => vec![thickness, height, base],
        ModelTool::Slab => vec![thickness, (F::Offset, l.text("Bovenkant", "Top height"))],
        ModelTool::Stair => vec![width, height, (F::Sill, l.text("Aantal optreden", "Risers")), (F::Depth, l.text("Aantrede", "Going")), base],
        ModelTool::Linear(kind) => match reference(kind) {
            Reference::Stands => vec![width, depth, height, base, (F::Sill, l.text("Draaiing (°)", "Turn (°)"))],
            Reference::Hangs => vec![width, depth, (F::Height, l.text("Lengte", "Length")), (F::Offset, l.text("Kop boven niveau", "Head above level")), (F::Sill, l.text("Draaiing (°)", "Turn (°)"))],
            Reference::Top => vec![width, (F::Depth, l.text("Profielhoogte", "Profile height")), (F::Height, l.text("Bovenkant", "Top height")), (F::Offset, l.text("Stijging", "Rise"))],
            Reference::Centre => {
                // a round section has a diameter only; a kind that falls (a pipe) a fall as well
                let mut rows = if kind.is_round(round) { vec![(F::Width, l.text("Diameter", "Diameter"))] } else { vec![width, (F::Depth, l.text("Hoogte", "Height"))] };
                rows.extend([(F::Height, l.text("Hoogte boven niveau", "Height above level")), (F::Offset, l.text("Stijging", "Rise"))]);
                rows.extend(kind.takes_fall().then(|| (F::Sill, l.text("Afschot (1:n)", "Fall (1:n)"))));
                rows
            }
        },
        ModelTool::System => vec![height, base],
        ModelTool::Point | ModelTool::Appliance => vec![width, depth, height, base],
        // a round item has a diameter; its length is along its axis, and its height is where it
        // goes in a wall clicked in a plan
        ModelTool::CastIn => {
            let mut rows = vec![if round { (F::Width, l.text("Diameter", "Diameter")) } else { width }];
            rows.extend((!round).then_some(depth));
            rows.extend([(F::Height, l.text("Lengte", "Length")), (F::Offset, l.text("Hoogte in wand (plattegrond)", "Height in wall (plan)"))]);
            rows
        }
        ModelTool::Recess => vec![
            (F::Width, l.text("Breedte (mm)", "Width (mm)")),
            (F::Depth, l.text("Vanaf de rand (mm)", "In from the edge (mm)")),
            (F::Height, l.text("Diepte (mm)", "Depth (mm)")),
            (F::NeckWidth, l.text("Halsbreedte (mm)", "Neck width (mm)")),
            (F::NeckLength, l.text("Halslengte (mm)", "Neck length (mm)")),
        ],
        ModelTool::Door => vec![width, height],
        ModelTool::Window => vec![width, height, (F::Sill, l.text("Borstwering", "Sill"))],
        ModelTool::Void if round => vec![(F::Width, l.text("Diameter", "Diameter")), (F::Sill, l.text("Borstwering", "Sill")), (F::Depth, l.text("Lossing", "Draft"))],
        ModelTool::Void => vec![width, height, (F::Sill, l.text("Borstwering", "Sill")), (F::Depth, l.text("Lossing", "Draft"))],
    }
}

/// A field's value in `s`, as the strip shows it.
fn shown(s: &Settings, field: PlaceField) -> String {
    // (a recess in millimetres)
    let recess = s.cast_in.recess();
    let m = |v: f64| if recess { crate::document::short_mm(v) } else { format!("{v:.3}") };
    match field {
        PlaceField::NeckWidth => m(s.neck.width),
        PlaceField::NeckLength => m(s.neck.length),
        PlaceField::Width => m(s.width),
        PlaceField::Depth => m(s.depth),
        PlaceField::Height => s.height.map(m).unwrap_or_default(),
        PlaceField::Offset => m(s.offset),
        // a stair's steps are counted; none typed: as many as its height asks
        PlaceField::Sill if s.sill >= 2.0 && s.sill.fract() == 0.0 => format!("{}", s.sill as u64),
        PlaceField::Sill if s.sill >= 2.0 => format!("{}", (s.sill * 1000.0).round() / 1000.0),
        PlaceField::Sill => m(s.sill),
    }
}

/// `s` with `field` typed as `typed`, if that is a value it can take: sizes above 0, a sill not
/// below 0, a height left empty (up to the next level) where the tool allows it. A beam's height
/// is where its top lies to its level, so it may be 0 or below it (a foundation beam); so may a
/// service run's centre (a pipe under the floor).
/// The library's role of what the Slab tool makes as `role`.
pub(crate) fn slab_role(role: bim_core::SlabRole) -> bim_library::Role {
    match role {
        bim_core::SlabRole::Floor => bim_library::Role::Floor,
        bim_core::SlabRole::Roof => bim_library::Role::Roof,
        bim_core::SlabRole::Ceiling => bim_library::Role::Ceiling,
        // a ramp is built up as a floor is
        bim_core::SlabRole::Ramp => bim_library::Role::Floor,
    }
}

/// The role of the build-ups `tool` draws with settings `s`.
fn buildup_role(tool: ModelTool, s: &Settings) -> bim_library::Role {
    if tool == ModelTool::Wall { bim_library::Role::Wall } else { slab_role(s.role) }
}

/// The building system the Slab tool makes a roof of with `s`: its type, where that is one.
pub(crate) fn roof_system<'a>(library: &'a bim_library::Library, s: &Settings) -> Option<&'a bim_library::SystemType> {
    let id = s.kind.as_deref().filter(|_| s.role == bim_core::SlabRole::Roof)?;
    library.system_type(id).filter(|t| t.group == bim_library::SystemGroup::Roof)
}

/// The material and the thickness of the type of `s` when `tool` draws walls, floors or roofs
/// and that type is of one layer: such a type's thickness can be typed.
fn one_layer_of(library: &bim_library::Library, tool: ModelTool, s: &Settings) -> Option<(String, f64)> {
    if !matches!(tool, ModelTool::Wall | ModelTool::Slab) {
        return None;
    }
    match &library.buildup(s.kind.as_deref()?)?.layers[..] {
        [layer] => Some((layer.material.clone(), layer.thickness)),
        _ => None,
    }
}

pub fn with_typed(tool: ModelTool, s: &Settings, field: PlaceField, typed: &str) -> Option<Settings> {
    let mut s = s.clone();
    let typed = typed.trim();
    if field == PlaceField::Sill && typed.is_empty() && tool == ModelTool::Stair {
        s.sill = 0.0;
        return Some(s);
    }
    if field == PlaceField::Height && typed.is_empty() {
        let storey = matches!(tool, ModelTool::Wall | ModelTool::System | ModelTool::Stair) || tool.linear_kind().is_some_and(|k| reference(k) != Reference::Centre);
        s.height = None;
        return storey.then_some(s);
    }
    // a pipe's fall is typed as 50 or as 1:50
    let typed = if tool.linear_kind().is_some_and(bim_core::LinearKind::takes_fall) && field == PlaceField::Sill { typed.strip_prefix("1:").unwrap_or(typed).trim() } else { typed };
    let v = parse_elevation(typed)?;
    let v = if s.cast_in.recess() { v / 1000.0 } else { v };
    match field {
        PlaceField::NeckWidth if v > 0.0 => s.neck.width = v,
        PlaceField::NeckLength if v > 0.0 => s.neck.length = v,
        PlaceField::Width if v > 0.0 => s.width = v,
        PlaceField::Depth if v > 0.0 => s.depth = v,
        // a stair with no going runs from click to click
        PlaceField::Depth if v == 0.0 && tool == ModelTool::Stair => s.depth = 0.0,
        // an opening with no draft goes straight through
        PlaceField::Depth if v == 0.0 && tool == ModelTool::Void => s.depth = 0.0,
        PlaceField::Height if v > 0.0 || tool.linear_kind().is_some_and(|k| !reference(k).plumb()) => s.height = Some(v),
        PlaceField::Offset => s.offset = v,
        PlaceField::Sill if v >= 0.0 => s.sill = v,
        _ => return None,
    }
    Some(s)
}

#[easy_ext::ext(PlacementExt2)]
pub impl App {
    /// What the tool on places next.
    fn tool_settings(&self) -> Option<(ModelTool, Settings)> {
        let (tool, _) = self.modeller.tool?;
        Some((tool, self.modeller.placement.of(tool)))
    }

    /// Starts the linear tool as `kind` (a duct with the section `round`), or, with the linear tool
    /// on, switches it to them without leaving it. `toggle`: the same kind pressed again stops
    /// the tool, as every command of the ribbon does; the right pane does not.
    fn linear_tool(&mut self, kind: bim_core::LinearKind, round: bool, toggle: bool) {
        let tool = ModelTool::Linear(kind);
        let label = LinearPreset::of_section(kind, round).label(crate::app::generated_language());
        // the section of a duct is a parameter of its settings, not another tool
        let settings = self.modeller.placement.of(tool);
        let section = kind.has_section_choice() && settings.round != round;
        let on = self.modeller.tool.map(|t| t.0);
        if on == Some(tool) && !toggle && !section {
            return;
        }
        if section {
            self.modeller.placement.set(tool, settings.with_section(round));
        }
        if matches!(on, Some(ModelTool::Linear(_))) && (on != Some(tool) || section) {
            // what was clicked belongs to the kind before
            self.modeller.tool = Some((tool, label));
            self.modeller.points.clear();
            self.modeller.last_heading = None;
            self.modeller.placement.typing = None;
            self.modeller.refusal = None;
        } else {
            self.set_model_tool(Some((tool, label)));
        }
    }

    /// Something the strip sends.
    fn place_message(&mut self, message: PlaceMessage) {
        let Some((tool, mut s)) = self.tool_settings() else { return };
        let placement = &mut self.modeller.placement;
        match message {
            PlaceMessage::Kind(kind) => {
                let of_type = tool.linear_kind().is_some_and(bim_core::LinearKind::has_section_of_type);
                if kind.is_none() && of_type && s.round {
                    // (no type any more: the usual one, a tray of its usual size)
                    let usual = Settings::default_for(tool);
                    (s.round, s.width, s.depth) = (false, usual.width, usual.depth);
                }
                if let Some(series) = kind.as_deref().and_then(|id| self.library.service_type(id)) {
                    if series.carrier==bim_library::service::Carrier::Duct || of_type {
                        s.round=series.section==bim_library::service::Section::Round;
                    }
                    if let Some(size) = series.sizes.iter().min_by(|a,b| {
                        let distance = |size: &bim_library::service::Size| (size.width-s.width).abs() + (size.height-s.depth).abs();
                        distance(a).total_cmp(&distance(b))
                    }) {
                        s.width = size.width;
                        s.depth = size.height;
                    }
                }
                // an object is as large as its type and hangs where the type says
                if let Some(t) = kind.as_deref().and_then(|id| self.library.object_type(id)).filter(|_| matches!(tool, ModelTool::Point | ModelTool::Appliance)) {
                    [s.width, s.depth] = [t.size[0], t.size[1]];
                    s.height = Some(t.size[2]);
                    s.offset = t.base;
                }
                s.kind = kind;
                // a type of one layer: the thickness shown is its own, and typed over it another
                if let Some((_, thickness)) = one_layer_of(&self.library, tool, &s) {
                    s.width = thickness;
                }
                // a roof system: the pitch it is usually laid at
                if let Some(t) = roof_system(&self.library, &s).filter(|_| tool == ModelTool::Slab) {
                    s.sill = t.pitch.unwrap_or(0.0);
                }
            }
            PlaceMessage::Size(nominal) => {
                let Some(size) = s.kind.as_deref().and_then(|id| self.library.service_type(id)).and_then(|series| series.size(&nominal)) else { return };
                (s.width, s.depth) = (size.width, size.height);
                // what was typed gives way to the size
                placement.typing = None;
            }
            PlaceMessage::Material(material) => {
                s.kind = material.and_then(|key| {
                    let own = crate::app::common::own_buildups::one_layer(&self.library, buildup_role(tool, &s), &key, s.width);
                    if self.library.buildup(&own.id).is_none() {
                        self.library.add_buildup(own.clone()).ok()?;
                    }
                    Some(own.id)
                });
            }
            PlaceMessage::Location(location) => s.location = location,
            PlaceMessage::LevelOn(level_on) => s.level_on = level_on,
            PlaceMessage::Grade(grade) => s.grade = grade,
            PlaceMessage::Linear(kind, round) => return self.linear_tool(kind, round, false),
            PlaceMessage::Service(service) => s.service = service,
            PlaceMessage::Appliance(role) => s = s.of_appliance(role),
            // its usual size, but the height in a wall stays as typed
            PlaceMessage::CastIn(kind) => s = Settings { offset: s.offset, ..s.of_cast_in(kind) },
            PlaceMessage::Railing(on) => s.railing = on,
            PlaceMessage::Spiral(on) => s.spiral = on,
            PlaceMessage::Winders(on) => s.winders = if on { WINDERS } else { 0 },
            PlaceMessage::Mirrored(on) => s.mirrored = on,
            PlaceMessage::Round(on) => s.round = on,
            PlaceMessage::Role(role) => {
                if s.role != role {
                    s.role = role;
                    s.kind = None;
                }
            }
            PlaceMessage::Rectangle(on) => {
                placement.rectangle = on;
                self.modeller.points.clear();
                placement.last_wall = None;
            }
            PlaceMessage::Chain(on) => {
                placement.chain = on;
                if !on {
                    // the next element starts afresh
                    self.modeller.points.clear();
                    placement.last_wall = None;
                }
                return;
            }
            PlaceMessage::Done => {
                placement.typing = None;
                // a thickness typed over a type of one layer: the type of that thickness
                if let Some((material, thickness)) = one_layer_of(&self.library, tool, &s).filter(|(_, t)| (t - s.width).abs() > 1e-6) {
                    let _ = thickness;
                    let own = crate::app::common::own_buildups::one_layer(&self.library, buildup_role(tool, &s), &material, s.width);
                    if self.library.buildup(&own.id).is_some() || self.library.add_buildup(own.clone()).is_ok() {
                        s.kind = Some(own.id);
                        placement.set(tool, s);
                    }
                }
                return;
            }
            PlaceMessage::Field(field, typed) => {
                if let Some(typed_in) = with_typed(tool, &s, field, &typed) {
                    s = typed_in;
                    if matches!(field, PlaceField::Width | PlaceField::Depth) && s.kind.as_deref().and_then(|id| self.library.service_type(id)).is_some_and(|series| !series.sizes.iter().any(|v| (v.width-s.width).abs() < 1e-6 && (tool.linear_kind().is_some_and(|k| k.is_round(s.round)) || (v.height-s.depth).abs() < 1e-6))) {
                        s.kind = None;
                    }
                    // an object of another size is not of the type
                    if matches!(field, PlaceField::Width | PlaceField::Depth | PlaceField::Height) && s.kind.as_deref().and_then(|id| self.library.object_type(id)).is_some_and(|t| t.size != [s.width, s.depth, s.height.unwrap_or(t.size[2])]) {
                        s.kind = None;
                    }
                }
                placement.typing = Some((field, typed));
            }
        }
        placement.set(tool, s);
    }

    /// The group of building systems the System tool places: its type's, and without a type the
    /// curtain wall's.
    fn system_group(&self) -> bim_library::SystemGroup {
        let kind = self.modeller.placement.of(ModelTool::System).kind;
        kind.as_deref().and_then(|id| self.library.system_type(id)).map_or(bim_library::SystemGroup::CurtainWall, |t| t.group)
    }

    /// The button of a group of building systems: the System tool (named `name`) with the first
    /// type of the group, or off when it is on with that group. The type picked of a group stays
    /// while the group does.
    fn start_system_tool(&mut self, group: bim_library::SystemGroup, name: &'static str) {
        if group == bim_library::SystemGroup::Roof {
            return self.start_roof_system(name);
        }
        if group == bim_library::SystemGroup::Floor {
            // slabs are laid as a floor is drawn: in an outline sketched, on its level
            if self.system_tool_on(group) {
                return self.start_model_tool(None);
            }
            let mut s = self.modeller.placement.of(ModelTool::Slab);
            if self.floor_type(&s).is_none() {
                let types = || self.library.system_types_of(group);
                let Some(first) = types().find(|t| t.whole).or_else(|| types().next()) else { return };
                s.kind = Some(first.id.clone());
            }
            s.role = bim_core::SlabRole::Floor;
            self.modeller.placement.set(ModelTool::Slab, s);
            if self.modeller.tool.is_none_or(|(t, _)| t != ModelTool::Slab) {
                let l = Language::ALL.into_iter().find(|&l| ModelTool::System.label(l) == name).unwrap_or(Language::English);
                self.start_model_tool(Some((ModelTool::Slab, ModelTool::Slab.label(l))));
            }
            return;
        }
        let on = self.modeller.tool.is_some_and(|(t, _)| t == ModelTool::System);
        if self.system_group() != group {
            // the generic curtain wall stays the curtain wall's own start
            let first = self.library.system_types_of(group).next().map(|t| t.id.clone());
            if group != bim_library::SystemGroup::CurtainWall && first.is_none() {
                return;
            }
            if on {
                self.set_model_tool(None);
            }
            let mut s = self.modeller.placement.of(ModelTool::System);
            s.kind = first.filter(|_| group != bim_library::SystemGroup::CurtainWall);
            self.modeller.placement.set(ModelTool::System, s);
        }
        self.set_model_tool(Some((ModelTool::System, name)));
    }

    /// Whether the Slab tool is on, making a roof of a building system.
    fn roof_system_on(&self) -> bool {
        self.modeller.tool.is_some_and(|(t, _)| t == ModelTool::Slab) && roof_system(&self.library, &self.modeller.placement.of(ModelTool::Slab)).is_some()
    }

    /// The button of the roof systems: the sketch of a roof, as the Roof tool opens it, with a
    /// roof system for its type (the one used last, else the first) at its usual pitch; or off
    /// when it is on.
    fn start_roof_system(&mut self, name: &'static str) {
        use crate::sketch::SketchExt;
        if self.roof_system_on() {
            return self.set_model_tool(None);
        }
        let mut s = self.modeller.placement.of(ModelTool::Slab);
        if roof_system(&self.library, &s).is_none() {
            let Some(first) = self.library.system_types_of(bim_library::SystemGroup::Roof).next() else { return };
            s.kind = Some(first.id.clone());
            s.sill = first.pitch.unwrap_or(0.0);
        }
        s.role = bim_core::SlabRole::Roof;
        self.modeller.placement.set(ModelTool::Slab, s);
        // from the plain floor or roof straight to this one: its sketch starts afresh
        if self.modeller.tool.is_some_and(|(t, _)| t == ModelTool::Slab) {
            self.set_model_tool(None);
        }
        let language = Language::ALL.into_iter().find(|&l| ModelTool::System.label(l) == name);
        let name = language.map_or(name, |l| bim_library::SystemGroup::Roof.name(crate::app::kinds::library::explorer_tab::lang(l)));
        self.start_model_tool(Some((ModelTool::Slab, name)));
    }

    /// The type of slabs the Slab tool lays with settings `s`, if it is not one floor of layers.
    fn floor_type(&self, s: &Settings) -> Option<&bim_library::SystemType> {
        self.library.system_type(s.kind.as_deref()?).filter(|t| t.group == bim_library::SystemGroup::Floor)
    }

    /// Whether the button of `group` is on.
    fn system_tool_on(&self, group: bim_library::SystemGroup) -> bool {
        if group == bim_library::SystemGroup::Roof {
            return self.roof_system_on();
        }
        match self.modeller.tool {
            Some((ModelTool::System, _)) => self.system_group() == group,
            Some((ModelTool::Slab, _)) if group == bim_library::SystemGroup::Floor => {
                let s = self.modeller.placement.of(ModelTool::Slab);
                s.role == bim_core::SlabRole::Floor && self.floor_type(&s).is_some()
            }
            _ => false,
        }
    }

    /// Whether `material` is what the hollow slabs of a floor are of: a floor of that alone is
    /// drawn as one solid, without its joints and cores.
    fn of_slabs(&self, material: &str) -> bool {
        self.library.system_types_of(bim_library::SystemGroup::Floor).any(|t| t.cores.is_some() && t.panels.material == material)
    }

    /// Said behind the hint of `tool` where what it places next does not show in the floor plan
    /// that is open: how high above its level it comes. Empty where it shows.
    fn unseen_note(&self, tool: ModelTool, l: Language) -> String {
        let range = self.active_plan.as_deref().and_then(|p| self.document.plan(p)).and_then(|plan| self.document.plan_range(plan));
        let Some((low, mut high)) = range else { return String::new() };
        // (a plan of the services shows those over its cut too)
        if matches!(tool, ModelTool::Linear(kind) if kind.is_service()) {
            let plan = self.active_plan.as_deref().and_then(|p| self.document.plan(p));
            high = plan.and_then(|plan| self.document.services_top(plan)).unwrap_or(high);
        }
        let level = self.work_plane().0;
        let (bottom, top) = match self.shape_for(tool, DVec3::new(0.0, 0.0, level), DVec3::new(1.0, 1.0, level)) {
            Shape::Linear(d) => {
                let half = if d.start.truncate().distance(d.end.truncate()) < 1e-6 { 0.0 } else { d.profile.profile().map_or(0.0, |p| p.outer().iter().map(|q| q.y).fold(0.0, f64::max)) };
                (d.start.z.min(d.end.z) - half, d.start.z.max(d.end.z) + half)
            }
            Shape::Planar(d) => match d.form {
                PlanarForm::Slab { top, .. } => (top - d.thickness, top),
                _ => return String::new(),
            },
            Shape::System(d) if d.lies() => (d.base - d.panel, d.base),
            _ => return String::new(),
        };
        if bottom <= high && top >= low {
            return String::new();
        }
        let at = crate::element_props::shown_mm(&format!("{:.4}", top - level));
        format!(" · {}", l.text("bovenkant {n} mm boven het niveau: niet te zien in deze plattegrond", "its top {n} mm above the level: not shown in this plan").replace("{n}", &at))
    }

    /// The name of what `tool`, named `name`, places next. A system drawn with a type is named
    /// after the type's group (a timber frame, masonry, cladding), in the language the tool is
    /// named in; anything else after its tool.
    fn placed_name(&self, tool: ModelTool, name: &'static str) -> &'static str {
        let kind = self.modeller.placement.of(tool).kind;
        let group = kind.as_deref().and_then(|id| self.library.system_type(id)).map(|t| t.group);
        let language = Language::ALL.into_iter().find(|&l| tool.label(l) == name);
        match (tool, group, language) {
            // an appliance is named for what it is: Radiator 1, Boiler 1
            (ModelTool::Appliance, _, Some(l)) => appliance_label(self.modeller.placement.of(tool).appliance, l),
            (ModelTool::System, Some(group), Some(l)) => group.name(crate::app::kinds::library::explorer_tab::lang(l)),
            _ => name,
        }
    }

    /// How far from the line from `a` to `b` (scene coordinates) the axis of an element of `kind`
    /// lies, so that the side picked lies on the line. Its width is its profile's, turned as
    /// placed.
    fn side_shift(&self, kind: bim_core::LinearKind, a: DVec3, b: DVec3, s: &Settings) -> DVec3 {
        let d = (b - a).truncate();
        if s.location == LocationLine::Centre || d.length() <= 0.0 {
            return DVec3::ZERO;
        }
        let Shape::Linear(l) = crate::tool_shape(ModelTool::Linear(kind), a, b, 0.0, 0.0, s, &self.library) else { return DVec3::ZERO };
        let width = l.profile.profile().map_or(s.width, |p| {
            let (lo, hi) = p.outer().iter().fold((f64::MAX, f64::MIN), |(lo, hi), q| (lo.min(q.x), hi.max(q.x)));
            hi - lo
        });
        d.normalize().perp().extend(0.0) * s.location.shift(width)
    }

    /// The axis of the beam (or another element of `kind`) its tool places on the line from `a`
    /// to `b` (scene coordinates): moved so the side picked lies on the line.
    fn beam_axis(&self, kind: bim_core::LinearKind, a: DVec3, b: DVec3, s: &Settings) -> (DVec3, DVec3) {
        let left = self.side_shift(kind, a, b, s);
        (a + left, b + left)
    }

    /// The axis of the run its tool places on the line from `a` to `b` (scene coordinates): moved
    /// so the side picked lies on the line. A run that starts or ends on another run or on a
    /// connector is not moved, as it would miss it. One chained to the run before starts where
    /// the two axes cross; where they do not (it goes straight on in another size, or comes from
    /// a riser) it goes on from that one's end.
    fn run_axis(&self, kind: bim_core::LinearKind, a: DVec3, b: DVec3, s: &Settings) -> (DVec3, DVec3) {
        let last = self.chained_run();
        if s.location == LocationLine::Centre && last.is_none_or(|(_, end, _)| end.distance(a.truncate()) < 1e-6) {
            return (a, b);
        }
        let Some(way) = (b - a).truncate().try_normalize() else {
            // a riser stands on the end of the run before it
            return last.map_or((a, b), |(_, end, _)| (end.extend(a.z), end.extend(b.z)));
        };
        let onto = self.meets_run(kind, b);
        let left = if onto || (last.is_none() && self.meets_run(kind, a)) { DVec3::ZERO } else { self.side_shift(kind, a, b, s) };
        let (from, to) = (a + left, b + left);
        let Some((start, end, open)) = last else { return (from, to) };
        // (not where only a long way on two lines that run nearly the same way would cross)
        let near = 4.0 * left.length().max(end.distance(a.truncate())) + 1e-6;
        let corner = crate::grips::crossing(start, end, from.truncate(), to.truncate())
            .filter(|x| open && x.distance(end) <= near && (*x - start).dot(end - start) > 0.0 && (to.truncate() - *x).dot(way) > 0.0);
        match corner {
            Some(x) => (x.extend(from.z), to),
            None if onto => (end.extend(from.z), to),
            None => (end.extend(from.z), to + (way.perp() * (end - from.truncate()).dot(way.perp())).extend(0.0)),
        }
    }

    /// The axis (in plan) of the run placed last while chaining, if there is one, and whether
    /// nothing is joined to its end.
    fn chained_run(&self) -> Option<(DVec2, DVec2, bool)> {
        let id = self.modeller.placement.last_wall.filter(|_| !self.modeller.points.is_empty())?;
        let model = &self.modeller.model;
        match model.get(id).filter(|e| e.linear_kind().is_some_and(bim_core::LinearKind::is_service))?.shape_in_project(&model.grid) {
            Shape::Linear(l) => Some((l.start.truncate(), l.end.truncate(), model.open_service_ends(id).iter().any(|p| p.distance(l.end) < 1e-6))),
            _ => None,
        }
    }

    /// Whether `p` lies, seen from above, on a run of `kind` or on an open connector a run of it
    /// lands on. The run placed last while chaining does not count.
    fn meets_run(&self, kind: bim_core::LinearKind, p: DVec3) -> bool {
        use crate::services::ModellerServicesExt;
        let flat = |q: DVec3| q.truncate().extend(0.0);
        let (model, last) = (&self.modeller.model, self.modeller.placement.last_wall);
        let on_run = model.iter().filter(|e| e.linear_kind() == Some(kind) && Some(e.id) != last).any(|e| match e.shape_in_project(&model.grid) {
            Shape::Linear(l) => bim_core::join::to_segment(flat(p), flat(l.start), flat(l.end)) < 1e-3,
            _ => false,
        });
        on_run || self.open_connectors(ModelTool::Linear(kind)).iter().any(|c| flat(c.at).distance(flat(p)) < 1e-3)
    }

    /// `run`, whose top or bottom is what its height was typed for, at the height of the run it
    /// goes on from when that one's top or bottom is at the same height: the two are of another
    /// size, and what joins them lies on one axis.
    fn on_axis_before(&self, kind: bim_core::LinearKind, run: bim_core::LinearDef, s: &Settings) -> bim_core::LinearDef {
        if s.level_on == LevelOn::Centre {
            return run;
        }
        let model = &self.modeller.model;
        let level = run.start.z + s.level_on.above_axis(&run.profile);
        let before = model.iter().filter(|e| e.linear_kind() == Some(kind)).find_map(|e| {
            let Shape::Linear(l) = e.shape_in_project(&model.grid) else { return None };
            [l.start, l.end].into_iter().find(|p| p.truncate().distance(run.start.truncate()) < 1e-3 && (p.z + s.level_on.above_axis(&l.profile) - level).abs() < 1e-6)
        });
        let up = DVec3::Z * before.map_or(0.0, |p| p.z - run.start.z);
        bim_core::LinearDef { start: run.start + up, end: run.end + up, ..run }
    }

    /// The axis of the wall the Wall tool places on the line from `a` to `b` (scene coordinates):
    /// moved to its location line, and, chained to a wall placed on a face before, starting
    /// where the two axes cross.
    fn wall_axis(&self, a: DVec3, b: DVec3, s: &Settings) -> (DVec3, DVec3) {
        // as thick as the wall that is placed: a type of one layer is as thick as was typed, not
        // as the type of the list is
        let thickness = match crate::tool_shape(ModelTool::Wall, a, b, 0.0, 0.0, s, &self.library) {
            Shape::Planar(wall) => wall.thickness,
            _ => s.width,
        };
        let shift = s.location.shift(thickness);
        let d = (b - a).truncate();
        if shift == 0.0 || d.length() <= 0.0 {
            return (a, b);
        }
        let left = d.normalize().perp().extend(0.0) * shift;
        let (mut a, b) = (a + left, b + left);
        if let Some((p, q)) = self.chained_wall() {
            if let Some(x) = crate::grips::crossing(p, q, a.truncate(), b.truncate()) {
                a = x.extend(a.z);
            }
        }
        (a, b)
    }

    /// The axis (in plan) of the wall placed last while chaining, if there is one.
    fn chained_wall(&self) -> Option<(DVec2, DVec2)> {
        let id = self.modeller.placement.last_wall.filter(|_| !self.modeller.points.is_empty())?;
        match self.modeller.model.get(id)?.shape_in_project(&self.modeller.model.grid) {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => Some((start, end)),
            _ => None,
        }
    }

    /// The types the active tool's Type list offers, each with its id (none: generic) and its name
    /// in language `l`, and the id of the one picked. `None` while no tool with types is on. For
    /// the remote control, which cannot open the list.
    fn tool_types(&self, l: Language) -> Option<(Vec<(Option<String>, String)>, Option<String>)> {
        let (tool, s) = self.tool_settings()?;
        let choices = self.kinds(tool, l)?;
        Some((choices.into_iter().map(|c| (c.id, c.name)).collect(), s.kind))
    }

    /// The other lists of the active tool's strip, for the remote control, which cannot open a
    /// list: each with its name (`service`, `kind`), what it offers (the names in English and in
    /// language `l`) and the one picked (in English). Empty while the tool has none.
    fn tool_options(&self, l: Language) -> Vec<(&'static str, Vec<(String, String)>, String)> {
        let Some((tool, s)) = self.tool_settings() else { return Vec::new() };
        let mut lists = Vec::new();
        if tool.linear_kind().is_some() {
            let kinds = ModelTool::LINEAR.iter().map(|p| (p.en.to_string(), p.label(l).to_string())).collect();
            let picked = LinearPreset::of_section(tool.linear_kind().unwrap_or(bim_core::LinearKind::Beam), s.round).en.to_string();
            lists.push(("kind", kinds, picked));
        }
        if tool == ModelTool::Appliance {
            let kinds = bim_core::PointRole::APPLIANCES.into_iter().map(|r| (appliance_label(r, Language::English).to_string(), appliance_label(r, l).to_string())).collect();
            lists.push(("kind", kinds, appliance_label(s.appliance, Language::English).to_string()));
        }
        if tool.on_face() {
            let kinds = crate::recesses::kinds(tool).iter().copied().map(|k| (k.name(false).to_string(), cast_in_label(k, l).to_string())).collect();
            lists.push(("kind", kinds, s.cast_in.name(false).to_string()));
        }
        if tool.service().is_some() || tool == ModelTool::Appliance {
            let fits = |v: &bim_core::Service| tool.service().is_none_or(|role| v.role() == role);
            let services = std::iter::once(("-".to_string(), "-".to_string())).chain(bim_core::Service::ALL.into_iter().filter(fits).map(|v| (v.name().to_string(), service_label(v, l).to_string()))).collect();
            lists.push(("service", services, s.service.map_or("-", |v| v.name()).to_string()));
        }
        if let Some((sizes, picked)) = sizes_of(&self.library, tool, &s) {
            let sizes = sizes.into_iter().map(|size| (size.clone(), size)).collect();
            lists.push(("size", sizes, picked.unwrap_or_else(|| "-".to_string())));
        }
        if matches!(tool, ModelTool::Wall | ModelTool::Slab) {
            // the material of a wall, a floor or a roof of one layer
            let lang = crate::app::kinds::library::explorer_tab::lang(l);
            let name = |m: &bim_library::Material, lang| m.name(lang).to_string();
            let materials = std::iter::once(("-".to_string(), "-".to_string())).chain(self.library.materials.iter().map(|m| (name(m, bim_library::Lang::En), name(m, lang)))).collect();
            let picked = one_layer_of(&self.library, tool, &s).and_then(|(key, _)| self.library.material(&key).map(|m| name(m, bim_library::Lang::En)));
            lists.push(("material", materials, picked.unwrap_or_else(|| "-".to_string())));
        }
        lists
    }

    /// Picks `wanted` (a name of [`App::tool_options`], in English or the interface language, any
    /// case) in list `list` of the active tool's strip, as choosing it there does. False when the
    /// tool has no such list or the list no such name.
    fn pick_tool_option(&mut self, list: &str, wanted: &str, l: Language) -> bool {
        let is = |en: &str, own: &str| en.eq_ignore_ascii_case(wanted) || own.to_lowercase() == wanted.to_lowercase();
        if !self.tool_options(l).iter().any(|(name, options, _)| *name == list && options.iter().any(|(en, own)| is(en, own))) {
            return false;
        }
        let message = match list {
            "size" => self
                .tool_settings()
                .and_then(|(tool, s)| sizes_of(&self.library, tool, &s))
                .and_then(|(sizes, _)| sizes.into_iter().find(|size| is(size, size)))
                .map(PlaceMessage::Size),
            "material" => Some(PlaceMessage::Material(self.library.materials.iter().find(|m| is(m.name(bim_library::Lang::En), m.name(crate::app::kinds::library::explorer_tab::lang(l)))).map(|m| m.key.clone()))),
            "kind" if self.modeller.tool.is_some_and(|t| t.0.linear_kind().is_some()) => ModelTool::LINEAR.iter().find(|p| is(p.en, p.label(l))).map(|p| PlaceMessage::Linear(p.kind, p.round)),
            "kind" if self.modeller.tool.is_some_and(|t| t.0.on_face()) => bim_core::CastInKind::ALL.into_iter().chain(bim_core::CastInKind::RECESSES).find(|k| is(k.name(false), cast_in_label(*k, l))).map(PlaceMessage::CastIn),
            "kind" => bim_core::PointRole::APPLIANCES.into_iter().find(|r| is(appliance_label(*r, Language::English), appliance_label(*r, l))).map(PlaceMessage::Appliance),
            _ => Some(PlaceMessage::Service(bim_core::Service::ALL.into_iter().find(|v| is(v.name(), service_label(*v, l))))),
        };
        let Some(message) = message else { return false };
        let _ = self.update(Message::Place(message));
        true
    }

    /// Picks type `id` for the active tool, as its Type list does.
    fn pick_tool_type(&mut self, id: Option<String>) {
        let _ = self.update(Message::Place(PlaceMessage::Kind(id)));
    }

    /// The strip over the view while a tool is on: the tool's name, its type, its sizes, then
    /// what goes with the tool (location line, chain).
    fn placement_bar(&self, p: Palette, l: Language) -> Option<Element<'static, Message>> {
        let (tool, s) = self.tool_settings()?;
        // (a long name goes on under itself, not over its value)
        let label = |t: &'static str| text(t).size(12).color(p.text_secondary);
        // each value with its name, one under the other: the right pane is narrow
        fn pair<'a>(name: impl Into<Element<'a, Message>>, value: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
            Row::new().spacing(8).align_y(Center).push(container(name).width(iced::Length::FillPortion(2))).push(container(value).width(iced::Length::FillPortion(3))).into()
        }
        let mut bar = iced::widget::Column::new().spacing(5);
        // the linear tool: which kind it places, switched without leaving the tool
        if let Some(kind) = tool.linear_kind() {
            let options: Vec<Soort> = ModelTool::LINEAR.iter().map(|p| Soort(*p, p.label(l))).collect();
            let picked = options.iter().find(|o| o.0.kind == kind && (!kind.has_section_choice() || o.0.round == s.round)).copied();
            let pick = pick_list(options, picked, |o: Soort| Message::Place(PlaceMessage::Linear(o.0.kind, o.0.round))).text_size(12).padding([2, 6]).width(150);
            bar = bar.push(pair(label(l.text("Soort", "Kind")), pick));
        }
        // (its type is picked in the selector at the top of the pane: see `type_select`)
        let one_layer = one_layer_of(&self.library, tool, &s);
        if matches!(tool, ModelTool::Wall | ModelTool::Slab) {
            // what it is made of: the type of that material alone, as thick as typed below, so
            // its cut is hatched as the material
            let lang = crate::app::kinds::library::explorer_tab::lang(l);
            let none = Choice { id: None, name: "-".to_string() };
            let choices: Vec<Choice> = std::iter::once(none)
                .chain(self.library.materials.iter().filter(|m| tool != ModelTool::Slab || !self.of_slabs(&m.key) || one_layer.as_ref().is_some_and(|(own, _)| *own == m.key)).map(|m| Choice { id: Some(m.key.clone()), name: m.name(lang).to_string() }))
                .collect();
            let picked = choices.iter().find(|c| c.id == one_layer.as_ref().map(|(material, _)| material.clone())).cloned();
            let pick = pick_list(choices, picked, |c: Choice| Message::Place(PlaceMessage::Material(c.id))).text_size(12).padding([2, 6]).width(150);
            bar = bar.push(pair(label(l.text("Materiaal", "Material")), pick));
        }
        // the sizes the type of a run is made in; another size typed below is of no type
        if let Some((sizes, picked)) = sizes_of(&self.library, tool, &s) {
            let pick = pick_list(sizes, picked, |size: String| Message::Place(PlaceMessage::Size(size))).text_size(12).padding([2, 6]).width(150);
            bar = bar.push(pair(label(l.text("Maat", "Size")), pick));
        }
        let typing = self.modeller.placement.typing.clone();
        let linked = matches!(self.modeller.placement.studio.as_deref(),Some(bim_core::studio::StudioDesign::Assembly{..}));
        let mut listed = fields(tool, s.round, l);
        if s.cast_in == bim_core::CastInKind::Slot {
            listed.retain(|(f, _)| !matches!(f, PlaceField::NeckWidth | PlaceField::NeckLength));
        }
        if linked {
            listed.retain(|(f,_)| *f==PlaceField::Offset || (tool==ModelTool::Window && *f==PlaceField::Sill));
            bar=bar.push(text(l.text("Na plaatsing bewerken met Tab","Edit in Studio with Tab after placement")).size(12));
        }
        // a roof: the angle its eaves rise at (0: flat)
        if tool == ModelTool::Slab && s.role == bim_core::SlabRole::Roof {
            listed.push((PlaceField::Sill, l.text("Helling (°)", "Slope (°)")));
            // a system is as thick as its layers
            if roof_system(&self.library, &s).is_some() {
                listed.retain(|(f, _)| *f != PlaceField::Width);
            }
        }
        for (field, name) in listed {
            // a typed element's thickness is its type's
            let members = tool.linear_kind().is_some_and(|k| k.is_member() || k == bim_core::LinearKind::Pile);
            let fixed = field == PlaceField::Width && s.kind.is_some() && (matches!(tool, ModelTool::Wall | ModelTool::Slab) || members) && one_layer.is_none();
            let fixed = fixed || (field == PlaceField::Depth && s.kind.is_some() && members);
            // the size of an object is its type's
            let fixed = fixed || (s.kind.is_some() && matches!(tool, ModelTool::Point | ModelTool::Appliance) && matches!(field, PlaceField::Width | PlaceField::Depth | PlaceField::Height));
            // a stair's steps not typed are counted from its height: the field is empty and says so
            let counted = tool == ModelTool::Stair && field == PlaceField::Sill && s.sill < 2.0;
            let value = match &typing {
                Some((f, typed)) if *f == field => typed.clone(),
                _ if counted => String::new(),
                // a typed wall or floor is as thick as its type's layers together: the field
                // says that, not what was typed before the type was picked
                _ if fixed && matches!(tool, ModelTool::Wall | ModelTool::Slab) => match s.kind.as_deref().and_then(|id| bim_core::BuildUpDef::from_library(&self.library, id)) {
                    Some(build_up) => format!("{:.3}", build_up.layers.iter().map(|layer| layer.thickness).sum::<f64>()),
                    None if tool == ModelTool::Slab && self.library.system_type(s.kind.as_deref().unwrap_or_default()).is_some() => {
                        self.library.system_type(s.kind.as_deref().unwrap_or_default()).map(|t| format!("{:.3}", t.panels.thickness)).unwrap_or_default()
                    }
                    None => shown(&s, field),
                },
                _ => shown(&s, field),
            };
            let hint = if field == PlaceField::Height { l.text("tot niveau", "to level") } else if counted { l.text("uit hoogte", "from height") } else { "" };
            // a length: in millimetres, as everywhere (a recess is typed in them as it is)
            let length = !s.cast_in.recess() && !name.contains('°') && !name.contains("1:n") && !(tool == ModelTool::Stair && field == PlaceField::Sill);
            let name = if length { format!("{name} (mm)") } else { name.to_string() };
            let value = if length { crate::element_props::shown_mm(&value) } else { value };
            let input = text_input(hint, &value).size(12).padding([2, 6]).width(68);
            let input = if fixed { input } else { input.on_input(move |t| Message::Place(PlaceMessage::Field(field, if length { crate::element_props::typed_mm(&t) } else { t }))).on_submit(Message::Place(PlaceMessage::Done)) };
            let named = openaec_ui::design::a11y::node(input.width(Fill), openaec_ui::design::a11y::Node::new(openaec_ui::design::a11y::Role::TextField, name.clone()).value(value.clone()).disabled(fixed));
            bar = bar.push(pair(text(name).size(12).color(p.text_secondary), named));
        }
        if tool == ModelTool::Slab {
            // a floor, a roof or a ceiling: made the same, classed and listed apart
            for (role, name) in [(bim_core::SlabRole::Floor, l.text("Vloer", "Floor")), (bim_core::SlabRole::Roof, l.text("Dak", "Roof")), (bim_core::SlabRole::Ceiling, l.text("Plafond", "Ceiling"))] {
                let on = s.role == role;
                bar = bar.push(button(text(name).size(12)).padding([3, 10]).style(move |_, st| p.ribbon_button(on, st)).on_press(Message::Place(PlaceMessage::Role(role))));
            }
        }
        if tool.linear_kind().is_some_and(bim_core::LinearKind::takes_grade) {
            let none = Choice { id: None, name: "-".to_string() };
            let choices: Vec<Choice> = std::iter::once(none).chain(grades().map(|g| Choice { id: Some(g.to_string()), name: g.to_string() }))
.collect();
            let picked = choices.iter().find(|c| c.id == s.grade).cloned();
            let pick = pick_list(choices, picked, |c: Choice| Message::Place(PlaceMessage::Grade(c.id))).text_size(12).padding([2, 6]).width(150);
            bar = bar.push(pair(label(l.text("Sterkteklasse", "Grade")), pick));
        }
        if tool == ModelTool::Appliance {
            let options: Vec<Appliance> = bim_core::PointRole::APPLIANCES.into_iter().map(|r| Appliance(r, appliance_label(r, l))).collect();
            let picked = options.iter().find(|o| o.0 == s.appliance).copied();
            let pick = pick_list(options, picked, |o: Appliance| Message::Place(PlaceMessage::Appliance(o.0))).text_size(12).padding([2, 6]).width(170);
            bar = bar.push(pair(label(l.text("Soort", "Kind")), pick));
        }
        if tool.on_face() {
            let options: Vec<CastInChoice> = crate::recesses::kinds(tool).iter().map(|&k| CastInChoice(k, cast_in_label(k, l))).collect();
            let picked = options.iter().find(|o| o.0 == s.cast_in).copied();
            let pick = pick_list(options, picked, |o: CastInChoice| Message::Place(PlaceMessage::CastIn(o.0))).text_size(12).padding([2, 6]).width(170);
            bar = bar.push(pair(label(l.text("Soort", "Kind")), pick));
        }
        if tool.service().is_some() || tool == ModelTool::Appliance {
            // the service the run is of: it is coloured by it and joins only runs of its own
            let role = tool.service();
            let options = served(role, l);
            let picked = options.iter().find(|o| o.0 == s.service).copied();
            let pick = pick_list(options, picked, |o: Served| Message::Place(PlaceMessage::Service(o.0))).text_size(12).padding([2, 6]).width(170);
            bar = bar.push(pair(label(l.text("Systeem", "System")), pick));
        }
        if tool == ModelTool::Wall || tool.linear_kind().is_some_and(|k| !reference(k).plumb()) {
            let options: Vec<Located> = LocationLine::ALL.iter().map(|&k| Located(k, k.label(tool, l))).collect();
            let picked = options.iter().find(|o| o.0 == s.location).copied();
            let name = if tool == ModelTool::Wall { l.text("Locatielijn", "Location line") } else { l.text("Uitlijning", "Alignment") };
            bar = bar.push(label(name)).push(pick_list(options, picked, |o: Located| Message::Place(PlaceMessage::Location(o.0))).text_size(12).padding([2, 6]).width(120));
        }
        if tool.linear_kind().is_some_and(|k| reference(k) == Reference::Centre) {
            let options: Vec<Levelled> = LevelOn::ALL.iter().map(|&k| Levelled(k, k.label(l))).collect();
            let picked = options.iter().find(|o| o.0 == s.level_on).copied();
            let pick = pick_list(options, picked, |o: Levelled| Message::Place(PlaceMessage::LevelOn(o.0))).text_size(12).padding([2, 6]).width(100);
            bar = bar.push(pair(label(l.text("Hoogte van", "Height of")), pick));
        }
        if tool == ModelTool::Stair && !linked {
            // its sketch: an outline and the line it climbs along, or that line alone with landings
            let on = self.modeller.sketch.as_ref().is_some_and(|s| s.stair);
            let sketch = button(text(l.text("Schets", "Sketch")).size(12)).padding([3, 10]).style(move |_, st| p.ribbon_button(on, st)).on_press(Message::StairSketch);
            let railed = s.railing;
            let railing = button(text(l.text("Leuning", "Railing")).size(12)).padding([3, 10]).style(move |_, st| p.ribbon_button(railed, st)).on_press(Message::Place(PlaceMessage::Railing(!railed)));
            let toggle = |name: &'static str, on: bool, message: PlaceMessage| button(text(name).size(12)).padding([3, 10]).style(move |_, st| p.ribbon_button(on, st)).on_press(Message::Place(message));
            bar = bar.push(sketch).push(railing).push(toggle(l.text("Spiltrap", "Spiral"), s.spiral, PlaceMessage::Spiral(!s.spiral)));
            // which way it turns, or what a drawn stair has where it turns
            bar = if s.spiral {
                bar.push(toggle(l.text("Rechtsom", "Clockwise"), s.mirrored, PlaceMessage::Mirrored(!s.mirrored)))
            } else {
                bar.push(toggle(l.text("Verdreven treden", "Winders"), s.winders > 0, PlaceMessage::Winders(s.winders == 0)))
            };
        }
        if tool == ModelTool::Void {
            let round = s.round;
            let shape = button(text(l.text("Rond", "Round")).size(12)).padding([3, 10]).style(move |_, st| p.ribbon_button(round, st)).on_press(Message::Place(PlaceMessage::Round(!round)));
            bar = bar.push(shape);
            // which face of the wall it is widest at
            let on = s.mirrored;
            let wide = button(text(l.text("Wijde kant binnen", "Wide side inside")).size(12)).padding([3, 10]).style(move |_, st| p.ribbon_button(on, st)).on_press(Message::Place(PlaceMessage::Mirrored(!on)));
            bar = bar.push(wide);
        }
        if ModelTool::OPENINGS.contains(&tool) && !linked {
            // one Frame button on the ribbon: a door or a window is chosen here
            for kind in ModelTool::OPENINGS {
                let on = kind == tool;
                let name = kind.label(l);
                // the kind in use cannot be pressed (that would stop the tool) but shows as on, not greyed
                let pick = button(text(name).size(12)).padding([3, 10]).style(move |_, st| p.ribbon_button(on, if on { button::Status::Active } else { st })).on_press_maybe((!on).then_some(Message::ModelTool(Some((kind, name)))));
                bar = bar.push(pick);
            }
        }
        if tool == ModelTool::Door {
            // which jamb it hangs on: the plan draws its leaf and swing from there
            let on = s.mirrored;
            let mirror = button(text(l.text("Andersom draaiend", "Hung the other way")).size(12)).padding([3, 10]).style(move |_, st| p.ribbon_button(on, st)).on_press(Message::Place(PlaceMessage::Mirrored(!on)));
            bar = bar.push(mirror);
        }
        if tool == ModelTool::Wall {
            let on = self.modeller.placement.rectangle;
            let rectangle = button(text(l.text("Rechthoek", "Rectangle")).size(12)).padding([3, 10]).style(move |_, st| p.ribbon_button(on, st)).on_press(Message::Place(PlaceMessage::Rectangle(!on)));
            bar = bar.push(rectangle);
        }
        if tool.chains() {
            let on = self.modeller.placement.chain;
            let chain = button(text(l.text("Ketting", "Chain")).size(12)).padding([3, 10]).style(move |_, st| p.ribbon_button(on, st)).on_press(Message::Place(PlaceMessage::Chain(!on)));
            bar = bar.push(chain);
        }
        let finish = button(text(l.text("Klaar (Enter)", "Finish (Enter)")).size(12))
            .padding([3, 10]).style(move |_, st| p.ribbon_button(false, st)).on_press(Message::ModelTool(None));
        Some(container(bar.push(finish)).padding([2, 8]).width(Fill).into())
    }

    /// The types `tool` can take, generic first; `None` for a tool without types.
    fn kinds(&self, tool: ModelTool, l: Language) -> Option<Vec<Choice>> {
        let lang = crate::app::kinds::library::explorer_tab::lang(l);
        let generic = Choice { id: None, name: l.text("Generiek", "Generic").to_string() };
        let mut choices = vec![generic];
        match tool {
            ModelTool::Wall | ModelTool::Slab => {
                let role = match (tool, self.modeller.placement.of(tool).role) {
                    (ModelTool::Wall, _) => bim_library::Role::Wall,
                    (_, bim_core::SlabRole::Floor) => bim_library::Role::Floor,
                    (_, bim_core::SlabRole::Roof) => bim_library::Role::Roof,
                    (_, bim_core::SlabRole::Ceiling) => bim_library::Role::Ceiling,
                    (_, bim_core::SlabRole::Ramp) => bim_library::Role::Floor,
                };
                // a floor of slabs, a ceiling of tiles: systems laid in the outline sketched. They go
                // first, and in the place of a type that only has the slabs' material
                let group = match role {
                    bim_library::Role::Floor => Some(bim_library::SystemGroup::Floor),
                    bim_library::Role::Ceiling => Some(bim_library::SystemGroup::Ceiling),
                    _ => None,
                };
                let laid = |c: &Choice| c.id.as_deref().and_then(|id| self.library.system_type(id)).is_some_and(|t| Some(t.group) == group);
                let mut systems: Vec<Choice> = self.system_choices(Some(true), l).into_iter().filter(laid).collect();
                // (slabs before floors of joists)
                systems.sort_by_key(|c| !c.id.as_deref().and_then(|id| self.library.system_type(id)).is_some_and(|t| t.whole));
                choices.extend(systems);
                let picked = self.modeller.placement.of(tool).kind;
                let solid = |c: &Choice| c.id != picked && c.id.as_deref().and_then(|id| self.library.buildup(id)).is_some_and(|b| matches!(&b.layers[..], [one] if self.of_slabs(&one.material)));
                choices.extend(self.buildup_choices(role, l).into_iter().filter(|c| !solid(c)));
                // a roof can be made of a building system too: those go first when one is picked
                if role == bim_library::Role::Roof {
                    let systems = self.library.system_types_of(bim_library::SystemGroup::Roof).map(|t| Choice { id: Some(t.id.clone()), name: self.library.system_name(&t.id, lang).unwrap_or_else(|| t.id.clone()) }).collect::<Vec<_>>();
                    let at = if roof_system(&self.library, &self.modeller.placement.of(tool)).is_some() { 1 } else { choices.len() };
                    choices.splice(at..at, systems);
                }
            }
            ModelTool::Linear(kind) if kind.is_member() || kind == bim_core::LinearKind::Pile => {
                // the library's own types of the kind (a catalogue's among them), then the steel table
                let role = kind.library_role()?;
                choices.extend(self.linear_choices(role, l));
            }
            ModelTool::System => {
                // the types of the group the tool was started with go first
                let group = self.system_group();
                let mut systems = self.system_choices(None, l);
                systems.sort_by_key(|c| c.id.as_deref().and_then(|id| self.library.system_type(id)).is_none_or(|t| t.group != group));
                choices.extend(systems);
            }
            ModelTool::Linear(kind) => {
                use bim_library::service::Section;
                // (a flat oval has a width and a height, as a rectangular one)
                let round = kind.is_round(self.modeller.placement.of(tool).round);
                let fits = |series: &&bim_library::service::ServiceType| kind.has_section_of_type() || (series.section == Section::Round) == round;
                choices.extend(kind.carriers().flat_map(|carrier| self.library.service_types_of(carrier)).filter(fits)
                    .map(|series| Choice { id: Some(series.id.clone()), name: series.name(lang).to_string() }));
            }
            ModelTool::Point | ModelTool::Appliance => {
                let role = if tool == ModelTool::Appliance { self.modeller.placement.of(tool).appliance } else { bim_core::PointRole::Object };
                choices.extend(self.library.object_types.iter().filter(|t| takes_object(role, t)).map(|t| Choice { id: Some(t.id.clone()), name: t.name(lang).to_string() }));
            }
            ModelTool::CastIn | ModelTool::Recess | ModelTool::Stair | ModelTool::Door | ModelTool::Window | ModelTool::Void => return None,
        }
        Some(choices)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_strength_class_of_the_library_can_be_picked() {
        let offered: Vec<&str> = super::grades().collect();
        // the usual ones, and the higher classes of precast concrete and piles
        for grade in ["S235", "S275", "S355", "S420", "S460", "C20/25", "C35/45", "C45/55", "C50/60", "C18", "C24", "D30", "GL24h", "GL28h"] {
            assert_eq!(offered.iter().filter(|g| **g == grade).count(), 1, "{grade}");
        }
        // no class of a bolt or of reinforcement for a member
        assert!(!offered.contains(&"8.8") && !offered.contains(&"B500B"));
    }
}
