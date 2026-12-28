//! The Definition section of the right pane for a modelled element: its name and the sizes of its
//! definition typed in (a wall's height, thickness and base; a slab's thickness and top; a
//! member's profile and roll; an object's size and turn; a curtain wall's spacing, members and
//! panels), and the openings of a wall or a timber frame, added, typed in and removed.
//!
//! A size typed is used when its field is done (Enter) or left (Tab, a click elsewhere), when it is
//! valid and the kernel can make the element with it; else the element stays as it was and the
//! view's banner says why. Escape drops what was typed. A name follows its letters.

use crate::ext::modeller::*;
use crate::app::{prop_row, App, Message};
use crate::document::parse_elevation;
use crate::theme::Palette;
use bim_core::element::PlanarForm;
use bim_core::{ConnectionDef, ConnectionKind, Element, ElementId, Opening, PlanarDef, ProfileDef, Shape};
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::action::button;
use iced::widget::{column, container, row, text, text_input};
use iced::{Center, Element as Widget, Length};
use openaec_ui::design::a11y;
use openaec_ui::Language;

pub use crate::app::kinds::modeller::element_props::{ElementField, LevelDatum};
pub use crate::app::common::bars::{bars_of, bars_text, nets_text};

pub use crate::app::kinds::modeller::element_props::DOOR;
pub use crate::app::kinds::modeller::element_props::WINDOW;

mod reinforcing;
pub use reinforcing::ElementRebarExt;
mod joining;
pub use joining::ElementJoinExt;
mod line_edge;
pub use line_edge::JoinEdgeExt;
mod rows;
pub use rows::ElementRowsExt;

/// A number typed: metres (a comma or a point, `m` after it allowed), or degrees (`°` allowed).
pub(crate) fn number(typed: &str) -> Option<f64> {
    parse_elevation(typed.trim().trim_end_matches('°'))
}

/// The value of a reinforcement field.
fn rebar_value(r: &bim_core::reinforcement::Reinforcement, field: ElementField) -> Option<f64> {
    use ElementField as F;
    Some(match field {
        F::Cover => r.cover,
        F::TopBars => f64::from(r.top.count),
        F::TopBar => r.top.diameter,
        F::BottomBars => f64::from(r.bottom.count),
        F::BottomBar => r.bottom.diameter,
        F::SideBars => f64::from(r.side.count),
        F::SideBar => r.side.diameter,
        F::Stirrup => r.stirrup,
        F::StirrupSpacing => r.spacing,
        F::CornerBar => r.corner,
        _ => return None,
    })
}

/// The reinforcement with `field` set to `v`, when `field` is one of its own and `v` can be it.
fn rebar_with(mut r: bim_core::reinforcement::Reinforcement, field: ElementField, v: f64) -> Option<bim_core::reinforcement::Reinforcement> {
    use ElementField as F;
    let whole = v >= 0.0 && v.fract() == 0.0 && v <= 64.0;
    match field {
        F::Cover if v > 0.0 => r.cover = v,
        F::TopBars if whole => r.top.count = v as u32,
        F::TopBar if v > 0.0 => r.top.diameter = v,
        F::BottomBars if whole => r.bottom.count = v as u32,
        F::BottomBar if v > 0.0 => r.bottom.diameter = v,
        F::SideBars if whole => r.side.count = v as u32,
        F::SideBar if v > 0.0 => r.side.diameter = v,
        F::Stirrup if v > 0.0 => r.stirrup = v,
        F::StirrupSpacing if v > 0.0 => r.spacing = v,
        F::CornerBar if v > 0.0 => r.corner = v,
        _ => return None,
    }
    Some(r)
}

/// The covers of slab or wall `e` as its properties show them: its own; of an earlier file,
/// which gave the nets one instead, those.
pub(crate) fn shown_cover(e: &Element) -> bim_core::reinforcement::Cover {
    e.cover.clone().unwrap_or_else(|| e.nets.and_then(|n| n.cover).map_or_else(Default::default, bim_core::reinforcement::Cover::even))
}

/// The usual basket of the pile cap `member` is: bars Ø20 every 150 mm both ways in its underside,
/// 5 Ø12 both ways on top and stirrups Ø10 every 200 mm round it, 50 mm cover. `None` when it is no
/// block standing up that is longer than it is high.
fn basket_of(member: &bim_core::element::LinearDef) -> Option<bim_core::reinforcement::Reinforcement> {
    use bim_core::reinforcement::{Bars, Reinforcement};
    if !bim_core::is_block(member) {
        return None;
    }
    let section = member.profile.profile().ok()?;
    let size = section.outer().iter().fold(glam::DVec2::NEG_INFINITY, |a, p| a.max(*p)) - section.outer().iter().fold(glam::DVec2::INFINITY, |a, p| a.min(*p));
    let every = |over: f64| ((over - 0.16) / 0.15 + 1e-9).floor() as u32 + 1;
    Some(Reinforcement {
        cover: 0.05,
        top: Bars { count: 5, diameter: 0.012 },
        bottom: Bars { count: every(size.min_element()), diameter: 0.02 },
        side: Bars { count: every(size.max_element()), diameter: 0.02 },
        stirrup: 0.01,
        spacing: 0.2,
        basket: true,
        ..Default::default()
    })
}

/// The length, height and thickness of a wall; `None` for anything else.
fn wall_of(e: &Element) -> Option<[f64; 3]> {
    match &e.shape {
        Shape::Planar(p) => match &p.form {
            PlanarForm::Wall { start, end, height, .. } => Some([start.distance(*end), *height, p.total_thickness()]),
            _ => None,
        },
        _ => None,
    }
}

/// The value of a field of a slab's or a wall's nets.
fn nets_value(n: &bim_core::reinforcement::Nets, field: ElementField) -> Option<f64> {
    use ElementField as F;
    Some(match field {
        F::Cover => n.cover?,
        F::BottomBar => n.bottom.diameter,
        F::BottomSpacing => n.bottom.spacing,
        F::TopBar => n.top.map_or(0.0, |t| t.diameter),
        F::TopSpacing => n.top.map_or(0.0, |t| t.spacing),
        F::Cage(size) => size.of(n.cages.as_ref()?),
        _ => return None,
    })
}

/// The nets with `field` set to `v`, when `field` is one of their own and `v` can be it. A top
/// diameter of 0 takes the top net away; one typed where there is none gives it the bottom
/// net's spacing.
fn nets_with(mut n: bim_core::reinforcement::Nets, field: ElementField, v: f64) -> Option<bim_core::reinforcement::Nets> {
    use ElementField as F;
    match field {
        F::Cover if v > 0.0 => n.cover = Some(v),
        F::BottomBar if v > 0.0 => n.bottom.diameter = v,
        F::BottomSpacing if v > 0.0 => n.bottom.spacing = v,
        F::TopBar if v == 0.0 => n.top = None,
        F::TopBar if v > 0.0 => n.top = Some(bim_core::reinforcement::Net { diameter: v, spacing: n.top.map_or(n.bottom.spacing, |t| t.spacing) }),
        F::TopSpacing if v > 0.0 => n.top.as_mut()?.spacing = v,
        F::Cage(size) => n.cages = Some(size.with(n.cages?, v)?),
        _ => return None,
    }
    Some(n)
}

/// The face of a slab or a wall a cover field is of.
fn cover_face(field: ElementField) -> Option<bim_core::reinforcement::CoverFace> {
    use bim_core::reinforcement::CoverFace;
    match field {
        ElementField::CoverTop => Some(CoverFace::Top),
        ElementField::CoverBottom => Some(CoverFace::Bottom),
        ElementField::CoverSides => Some(CoverFace::Sides),
        ElementField::CoverSide(k) => Some(CoverFace::Side(k)),
        _ => None,
    }
}

/// The covers of a slab or a wall in a line, in millimetres: "top 30, bottom 40, sides 35".
/// `words`: the top, the bottom and the sides; a side of its own is named by its number.
pub(crate) fn cover_text(c: &bim_core::reinforcement::Cover, words: [&str; 3]) -> String {
    let mm = |v: f64| (v * 1000.0).round() as i64;
    let own = c.sides.iter().map(|(k, v)| format!("{} {}: {}", words[2], k + 1, mm(*v)));
    [format!("{} {}", words[0], mm(c.top)), format!("{} {}", words[1], mm(c.bottom)), format!("{} {}", words[2], mm(c.side))].into_iter().chain(own).collect::<Vec<_>>().join(", ")
}

/// What a sort of reinforcement is called.
pub fn sort_name(sort: bim_core::reinforcement::BarSort, l: Language) -> &'static str {
    let (nl, en) = sort.names();
    if l == Language::Dutch { nl } else { en }
}

/// A sort of reinforcement as a list shows it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct SortChoice(bim_core::reinforcement::BarSort, Language);

impl std::fmt::Display for SortChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(sort_name(self.0, self.1))
    }
}

/// A row that says a sort of reinforcement and picks another.
fn sort_row<'a>(p: crate::theme::Palette, l: Language, label: &'static str, now: Option<bim_core::reinforcement::BarSort>, message: impl Fn(bim_core::reinforcement::BarSort) -> Message + 'a) -> Widget<'a, Message> {
    let choices = bim_core::reinforcement::BarSort::ALL.map(|sort| SortChoice(sort, l)).to_vec();
    let pick = openaec_ui::design::a11y::menu::pick_list(choices, now.map(|sort| SortChoice(sort, l)), move |c| message(c.0)).placeholder(l.text("Kies", "Pick")).text_size(12).padding([2, 6]).width(iced::Length::FillPortion(3));
    row![text(label).size(12).color(p.text_secondary).width(iced::Length::FillPortion(2)), pick].spacing(6).align_y(iced::Center).into()
}

/// The value of a field of extra `k` of `extras`, when the field is one of its own.
fn extra_value(extras: &[bim_core::reinforcement::Extra], field: ElementField) -> Option<f64> {
    use bim_core::reinforcement::Extra;
    use ElementField as F;
    Some(match (field, extras) {
        (F::ExtraFrom(k), _) => match extras.get(k)? {
            Extra::Stirrups { from, .. } | Extra::Bars { from, .. } => *from,
            Extra::Line { .. } | Extra::Starters { .. } | Extra::HeadHairpins { .. } => return None,
        },
        (F::ExtraTo(k), _) => match extras.get(k)? {
            Extra::Stirrups { to, .. } | Extra::Bars { to, .. } => *to,
            Extra::Line { .. } | Extra::Starters { .. } | Extra::HeadHairpins { .. } => return None,
        },
        (F::ExtraDiameter(k), _) => match extras.get(k)? {
            Extra::Stirrups { diameter, .. } | Extra::Bars { diameter, .. } | Extra::Line { diameter, .. } | Extra::Starters { diameter, .. } | Extra::HeadHairpins { diameter, .. } => *diameter,
        },
        (F::ExtraAmount(k), _) => match extras.get(k)? {
            Extra::Stirrups { spacing, .. } | Extra::Line { spacing, .. } | Extra::Starters { spacing, .. } | Extra::HeadHairpins { spacing, .. } => *spacing,
            Extra::Bars { count, .. } => f64::from(*count),
        },
        (F::ExtraLength(k), _) => match extras.get(k)? {
            Extra::Line { length, .. } => *length,
            Extra::Starters { up, .. } => *up,
            Extra::HeadHairpins { leg, .. } => *leg,
            _ => return None,
        },
        (F::ExtraInto(k), _) => match extras.get(k)? {
            Extra::Starters { into, .. } => *into,
            _ => return None,
        },
        _ => return None,
    })
}

/// `extras` with `field` of one of them set to `v`, when `v` can be it.
fn extras_with(mut extras: Vec<bim_core::reinforcement::Extra>, field: ElementField, v: f64) -> Option<Vec<bim_core::reinforcement::Extra>> {
    use bim_core::reinforcement::Extra;
    use ElementField as F;
    extra_value(&extras, field)?;
    match field {
        F::ExtraFrom(k) if v >= 0.0 => match &mut extras[k] {
            Extra::Stirrups { from, .. } | Extra::Bars { from, .. } => *from = v,
            Extra::Line { .. } | Extra::Starters { .. } | Extra::HeadHairpins { .. } => return None,
        },
        F::ExtraTo(k) if v > 0.0 => match &mut extras[k] {
            Extra::Stirrups { to, .. } | Extra::Bars { to, .. } => *to = v,
            Extra::Line { .. } | Extra::Starters { .. } | Extra::HeadHairpins { .. } => return None,
        },
        F::ExtraDiameter(k) if v > 0.0 => match &mut extras[k] {
            Extra::Stirrups { diameter, .. } | Extra::Bars { diameter, .. } | Extra::Line { diameter, .. } | Extra::Starters { diameter, .. } | Extra::HeadHairpins { diameter, .. } => *diameter = v,
        },
        F::ExtraAmount(k) if v > 0.0 => match &mut extras[k] {
            Extra::Stirrups { spacing, .. } | Extra::Line { spacing, .. } | Extra::Starters { spacing, .. } | Extra::HeadHairpins { spacing, .. } => *spacing = v,
            Extra::Bars { count, .. } if v.fract() == 0.0 && v <= 64.0 => *count = v as u32,
            Extra::Bars { .. } => return None,
        },
        F::ExtraLength(k) if v > 0.0 => match &mut extras[k] {
            Extra::Line { length, .. } => *length = v,
            Extra::Starters { up, .. } => *up = v,
            Extra::HeadHairpins { leg, .. } => *leg = v,
            _ => return None,
        },
        F::ExtraInto(k) if v > 0.0 => match &mut extras[k] {
            Extra::Starters { into, .. } => *into = v,
            _ => return None,
        },
        _ => return None,
    }
    Some(extras)
}

/// The value of `field` in `shape` (scene coordinates), if the shape has it.
pub fn value(shape: &Shape, field: ElementField) -> Option<f64> {
    use ElementField as F;
    let opening = |o: &[Opening], i: usize| o.get(i).copied();
    match (shape, field) {
        (Shape::Point(p), F::Width) => Some(p.size.x),
        (Shape::Point(p), F::Depth) => Some(p.size.y),
        (Shape::Point(p), F::Height) => Some(p.size.z),
        (Shape::Point(p), F::Base) => Some(p.at.z),
        (Shape::Point(p), F::Turn) => Some(p.rotation.to_degrees()),
        (Shape::Linear(l), F::Width) => match l.profile {
            ProfileDef::Rectangle { width, .. } => Some(width),
            ProfileDef::Catalogue {shape:bim_library::ProfileShape::Rhs { b, .. },..} if l.role.is_service() => Some(b),
            _ => None,
        },
        (Shape::Linear(l), F::Depth) => match l.profile {
            ProfileDef::Rectangle { height, .. } => Some(height),
            ProfileDef::Catalogue {shape:bim_library::ProfileShape::Rhs { h, .. },..} if l.role.is_service() => Some(h),
            _ => None,
        },
        (Shape::Linear(l), F::Diameter) => match l.profile {
            ProfileDef::Circle { diameter } => Some(diameter),
            ProfileDef::Catalogue {shape:bim_library::ProfileShape::Chs { d, .. },..} if l.role.is_service() => Some(d),
            _ => None,
        },
        (Shape::Linear(l), F::AxisLength) => Some(l.start.distance(l.end)),
        (Shape::Linear(l), F::Base) if l.role.is_service() => Some(l.start.z),
        (Shape::Linear(l), F::Turn) => Some(l.roll.to_degrees()),
        (Shape::Linear(l), F::Fall) => fall(l),
        (Shape::Linear(l), F::Invert) => inverts(l).map(|(start, _)| start),
        (Shape::Planar(PlanarDef { form: PlanarForm::Wall { height, .. }, .. }), F::Height) => Some(*height),
        (Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, .. }, .. }), F::Base) => Some(*base),
        (Shape::Planar(PlanarDef { form: PlanarForm::Slab { top, .. }, .. }), F::Base) => Some(*top),
        (Shape::Planar(PlanarDef { form: PlanarForm::Slab { slope, .. }, .. }), F::Slope) => Some(slope.map_or(0.0, |s| s.angle.to_degrees())),
        (Shape::System(s), F::Slope) if s.lies() => Some(s.pitch.to_degrees()),
        (Shape::Planar(PlanarDef { form: PlanarForm::Slab { slope: Some(s), outline, .. }, .. }), F::Eave) => Some((s.edge % outline.len().max(1) + 1) as f64),
        (Shape::Planar(PlanarDef { form: PlanarForm::Stair { height, .. }, .. }), F::Height) => Some(*height),
        (Shape::Planar(PlanarDef { form: PlanarForm::Stair { base, .. }, .. }), F::Base) => Some(*base),
        (Shape::Planar(PlanarDef { form: PlanarForm::Stair { risers, .. }, .. }), F::Risers) => Some(*risers as f64),
        (Shape::Planar(PlanarDef { form: PlanarForm::Stair { shape: bim_core::StairShape::Run { width, .. } | bim_core::StairShape::Spiral { width, .. }, .. }, .. }), F::Width) => Some(*width),
        (Shape::Planar(PlanarDef { form: PlanarForm::Stair { shape: bim_core::StairShape::Spiral { turn, .. }, .. }, .. }), F::Turn) => Some(turn.to_degrees()),
        (Shape::Planar(PlanarDef { form: PlanarForm::Stair { shape: bim_core::StairShape::Run { path, winders, .. }, .. }, .. }), F::Winders) if path.len() > 2 => Some(*winders as f64),
        (Shape::Planar(p), F::Thickness) => Some(p.total_thickness()),
        (Shape::Planar(p), F::Along(i)) => opening(&p.openings, i).map(|o| o.along),
        (Shape::Planar(p), F::Sill(i)) => opening(&p.openings, i).map(|o| o.sill),
        (Shape::Planar(p), F::OpeningWidth(i)) => opening(&p.openings, i).map(|o| o.width),
        (Shape::Planar(p), F::OpeningHeight(i)) => opening(&p.openings, i).map(|o| o.height),
        (Shape::System(s), F::Height) => Some(s.height),
        (Shape::System(s), F::Base) => Some(s.base),
        (Shape::System(s), F::Thickness) => Some(s.panel),
        // the way the slabs of a floor run, from 0 up to 180
        (Shape::System(s), F::Turn) if s.lies() => Some(((s.end - s.start).perp().to_angle().to_degrees() + 1e-9).rem_euclid(180.0)),
        (Shape::System(s), F::Width) => Some(s.member.x),
        (Shape::System(s), F::Depth) => Some(s.member.y),
        (Shape::System(s), F::SpacingAlong) => Some(s.spacing.x),
        (Shape::System(s), F::SpacingUp) => Some(s.spacing.y),
        (Shape::System(s), F::Along(i)) => opening(&s.openings, i).map(|o| o.along),
        (Shape::System(s), F::Sill(i)) => opening(&s.openings, i).map(|o| o.sill),
        (Shape::System(s), F::OpeningWidth(i)) => opening(&s.openings, i).map(|o| o.width),
        (Shape::System(s), F::OpeningHeight(i)) => opening(&s.openings, i).map(|o| o.height),
        // its own header, else the one its type gives an opening of its width
        (Shape::System(s), F::OpeningHeader(i)) => {
            let framing = s.system_type.as_ref()?.framing?;
            opening(&s.openings, i).map(|o| o.framing.and_then(|f| f.header).unwrap_or_else(|| framing.header_for(o.width + 2.0 * framing.clearance.sides)))
        }
        (Shape::System(s), F::OpeningKings(i)) => opening(&s.openings, i).map(|o| f64::from(o.studs_beside().0)),
        (Shape::System(s), F::OpeningTrimmers(i)) => opening(&s.openings, i).map(|o| f64::from(o.studs_beside().1)),
        (Shape::System(s), F::Break(i)) => s.breaks.get(i).copied(),
        (Shape::System(s), F::GridAlong(i)) => s.grid.as_ref()?.along.get(i).copied(),
        (Shape::System(s), F::GridUp(i)) => s.grid.as_ref()?.up.get(i).copied(),
        (Shape::Connection(c), F::Bevel) => c.line.bevel,
        (Shape::Connection(c), F::JoinGap) => Some(c.line.gap.unwrap_or(0.0)),
        (Shape::Connection(c), F::Rebate) => c.line.rebate,
        (Shape::Connection(c), F::CoreLayer(i)) => c.line.core.and_then(|core| core.get(i).map(|k| f64::from(*k) + 1.0)),
        (Shape::Connection(ConnectionDef { edge: Some(bim_core::EdgePiece { profile: ProfileDef::Rectangle { width, .. }, .. }), .. }), F::EdgeWidth) => Some(*width),
        (Shape::Connection(ConnectionDef { edge: Some(bim_core::EdgePiece { profile: ProfileDef::Rectangle { height, .. }, .. }), .. }), F::EdgeHeight) => Some(*height),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Bend(e), .. }), F::BendFactor) => Some(e.radius),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Tee(e), .. }), F::FittingLength) => Some(e.length),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Transition(e), .. }), F::FittingLength) => Some(e.length),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Cap(e), .. }), F::FittingLength) => Some(e.length),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Coupling(e), .. }), F::FittingLength) => Some(e.length),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Joint(j), .. }), F::Joint(p)) => Some(j.shown(p)),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::FinPlate(e), .. }), f) => match f {
            F::PlateThickness => Some(e.thickness),
            F::PlateMargin => Some(e.edge),
            F::Bolt => Some(e.bolt),
            F::Hole => Some(e.hole),
            F::BoltRows => Some(f64::from(e.rows)),
            _ => None,
        },
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::BasePlate(e), .. }), f) => match f {
            F::PlateThickness => Some(e.thickness),
            F::PlateMargin => Some(e.margin),
            F::Bolt => Some(e.bolt),
            F::Hole => Some(e.hole),
            F::Grout => Some(e.grout),
            F::AnchorLength => Some(e.length),
            _ => None,
        },
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::EndPlate(e) | ConnectionKind::Splice(e), .. }), f) => match f {
            F::PlateThickness => Some(e.thickness),
            F::PlateMargin => Some(e.margin),
            F::Bolt => Some(e.bolt),
            F::Hole => Some(e.hole),
            F::BoltRows => Some(f64::from(e.rows)),
            _ => None,
        },
        _ => None,
    }
}

/// The openings of `shape` and how long it is, if it can have openings: a wall, or a system whose
/// type is framed (a timber frame).
/// The levels of the inside bottom of a pipe or a duct that does not stand upright, at its start
/// and at its end: its axis less half its height inside.
pub(crate) fn inverts(l: &bim_core::LinearDef) -> Option<(f64, f64)> {
    use bim_library::ProfileShape;
    if !l.role.is_service() || (l.end - l.start).truncate().length() < 1e-6 {
        return None;
    }
    let under = match &l.profile {
        ProfileDef::Catalogue { shape: ProfileShape::Chs { d, t }, .. } => d / 2.0 - t,
        ProfileDef::Catalogue { shape: ProfileShape::Rhs { h, t, .. }, .. } => h / 2.0 - t,
        _ => return None,
    };
    Some((l.start.z - under, l.end.z - under))
}

/// The fall of a pipe that does not stand upright, as the n of 1:n; 0 when it lies level.
fn fall(l: &bim_core::LinearDef) -> Option<f64> {
    let run = (l.end - l.start).truncate().length();
    if !bim_core::LinearKind::of_service(l.role).is_some_and(bim_core::LinearKind::takes_fall) || run < 1e-6 {
        return None;
    }
    let drop = (l.end.z - l.start.z).abs();
    Some(if drop < 1e-9 { 0.0 } else { run / drop })
}

fn openings_of(shape: &Shape) -> Option<(&[Opening], f64)> {
    match shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, openings, .. }) => Some((openings, (end - start).length())),
        Shape::System(s) if s.lies() || s.system_type.as_ref().is_some_and(|t| t.framing.is_some()) => Some((&s.openings, (s.end - s.start).length())),
        _ => None,
    }
}

/// The openings of `shape` to change, if it can have openings.
pub(crate) fn openings_mut(shape: &mut Shape) -> Option<&mut Vec<Opening>> {
    match shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, openings, .. }) => Some(openings),
        Shape::System(s) if s.lies() || s.system_type.as_ref().is_some_and(|t| t.framing.is_some()) => Some(&mut s.openings),
        _ => None,
    }
}

/// `shape` with `field` set to `v` (scene coordinates), if the shape has it.
pub fn with_value(shape: &Shape, field: ElementField, v: f64) -> Option<Shape> {
    use ElementField as F;
    let mut shape = shape.clone();
    let set = |slot: &mut f64| *slot = v;
    match (&mut shape, field) {
        (Shape::Point(p), F::Width) => set(&mut p.size.x),
        (Shape::Point(p), F::Depth) => set(&mut p.size.y),
        (Shape::Point(p), F::Height) => set(&mut p.size.z),
        (Shape::Point(p), F::Base) => set(&mut p.at.z),
        (Shape::Point(p), F::Turn) => p.rotation = v.to_radians(),
        (Shape::Linear(l), F::Base) if l.role.is_service() => {
            l.end.z += v - l.start.z;
            l.start.z = v;
        }
        (Shape::Linear(l), F::Width | F::Depth | F::Diameter) if l.role.is_service() && matches!(l.profile,ProfileDef::Catalogue{..}) => {
            use bim_library::ProfileShape;
            let (round,width,depth,wall) = match (&l.profile,field) {
                (ProfileDef::Catalogue {shape:ProfileShape::Chs {t,..},..},F::Diameter) => (true,v,v,*t),
                (ProfileDef::Catalogue {shape:ProfileShape::Rhs {t,h,..},..},F::Width) => (false,v,*h,*t),
                (ProfileDef::Catalogue {shape:ProfileShape::Rhs {t,b,..},..},F::Depth) => (false,*b,v,*t),
                _ => return None,
            };
            if !v.is_finite() || v<=2.*wall {return None}
            // (a flat oval keeps its round ends)
            let oval = matches!(&l.profile, ProfileDef::Catalogue { shape, .. } if shape.is_flat_oval()) && width != depth;
            l.profile=crate::service_profile(bim_core::LinearKind::of_service(l.role)?,round,width,depth,Some(wall));
            if let ProfileDef::Catalogue { shape, .. } = &mut l.profile {
                if oval {
                    *shape = ProfileShape::flat_oval(width, depth, wall);
                }
            }
        }
        (Shape::Linear(l), F::Width) => match &mut l.profile {
            ProfileDef::Rectangle { width, .. } => set(width),
            _ => return None,
        },
        (Shape::Linear(l), F::Depth) => match &mut l.profile {
            ProfileDef::Rectangle { height, .. } => set(height),
            _ => return None,
        },
        (Shape::Linear(l), F::Diameter) => match &mut l.profile {
            ProfileDef::Circle { diameter } => set(diameter),
            _ => return None,
        },
        (Shape::Linear(l), F::AxisLength) if v.is_finite() && v > 0. => {
            l.end = l.start + (l.end - l.start).try_normalize()? * v;
        }
        (Shape::Linear(l), F::Turn) => l.roll = v.to_radians(),
        // the whole run goes up or down with it
        (Shape::Linear(l), F::Invert) => {
            let by = v - inverts(l)?.0;
            l.start.z += by;
            l.end.z += by;
        }
        // its high end stays where it is, its low end drops (the end, when it lies level)
        (Shape::Linear(l), F::Fall) if v >= 0.0 && fall(l).is_some() => {
            let drop = if v > 0.0 { (l.end - l.start).truncate().length() / v } else { 0.0 };
            if l.end.z > l.start.z {
                l.start.z = l.end.z - drop;
            } else {
                l.end.z = l.start.z - drop;
            }
        }
        // (the line the slabs bear on keeps running the way it did, as near as can be)
        (Shape::System(s), F::Turn) if s.lies() => {
            let way = -glam::DVec2::from_angle(v.to_radians()).perp();
            let way = if way.dot(s.end - s.start) < 0.0 { -way } else { way };
            *s = bim_core::system::turned(s, way)?;
        }
        (Shape::Planar(PlanarDef { form: PlanarForm::Wall { height, .. }, .. }), F::Height) => set(height),
        (Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, .. }, .. }), F::Base) => set(base),
        (Shape::Planar(PlanarDef { form: PlanarForm::Slab { top, .. }, .. }), F::Base) => set(top),
        (Shape::System(s), F::Slope) if s.lies() && (0.0..=85.0).contains(&v) => s.pitch = v.to_radians(),
        // no slope: it lies level again; its eave stays the edge it was
        (Shape::Planar(PlanarDef { form: PlanarForm::Slab { slope, .. }, .. }), F::Slope) => {
            let edge = slope.map_or(0, |s| s.edge);
            *slope = (v.abs() > 1e-9).then(|| bim_core::Slope { edge, angle: v.to_radians() });
        }
        (Shape::Planar(PlanarDef { form: PlanarForm::Slab { slope: Some(s), outline, .. }, .. }), F::Eave) if v >= 1.0 && v.fract() == 0.0 && v <= outline.len() as f64 => s.edge = v as usize - 1,
        (Shape::Planar(PlanarDef { form: PlanarForm::Stair { height, .. }, .. }), F::Height) => set(height),
        (Shape::Planar(PlanarDef { form: PlanarForm::Stair { base, .. }, .. }), F::Base) => set(base),
        (Shape::Planar(PlanarDef { form: PlanarForm::Stair { risers, .. }, .. }), F::Risers) if v >= 2.0 && v.fract() == 0.0 && v <= 10_000.0 => *risers = v as usize,
        (Shape::Planar(PlanarDef { form: PlanarForm::Stair { shape: bim_core::StairShape::Run { width, .. } | bim_core::StairShape::Spiral { width, .. }, .. }, .. }), F::Width) => set(width),
        (Shape::Planar(PlanarDef { form: PlanarForm::Stair { shape: bim_core::StairShape::Spiral { turn, .. }, .. }, .. }), F::Turn) if v.abs() >= 1.0 && v.abs() <= 3600.0 => *turn = v.to_radians(),
        (Shape::Planar(PlanarDef { form: PlanarForm::Stair { shape: bim_core::StairShape::Run { winders, .. }, .. }, .. }), F::Winders) if (0.0..=12.0).contains(&v) && v.fract() == 0.0 => *winders = v as usize,
        // a layered element is as thick as its type's layers
        (Shape::Planar(p), F::Thickness) if p.build_up.is_none() => set(&mut p.thickness),
        (Shape::Planar(p), F::Along(i)) => set(&mut p.openings.get_mut(i)?.along),
        (Shape::Planar(p), F::Sill(i)) => set(&mut p.openings.get_mut(i)?.sill),
        (Shape::Planar(p), F::OpeningWidth(i)) => set(&mut p.openings.get_mut(i)?.width),
        (Shape::Planar(p), F::OpeningHeight(i)) => set(&mut p.openings.get_mut(i)?.height),
        // (what lies in its face goes along: its outline, the lines of its own grid)
        (Shape::System(s), F::Height) if !s.lies() => *s = s.on_face(s.start, s.end, s.base, v),
        (Shape::System(s), F::Height) => set(&mut s.height),
        (Shape::System(s), F::Base) => set(&mut s.base),
        // a typed system's members and panels are its type's
        (Shape::System(s), F::Thickness) if s.system_type.is_none() => set(&mut s.panel),
        (Shape::System(s), F::Width) if s.system_type.is_none() => set(&mut s.member.x),
        (Shape::System(s), F::Depth) if s.system_type.is_none() => set(&mut s.member.y),
        (Shape::System(s), F::SpacingAlong) => set(&mut s.spacing.x),
        (Shape::System(s), F::SpacingUp) => set(&mut s.spacing.y),
        (Shape::System(s), F::Along(i)) => set(&mut s.openings.get_mut(i)?.along),
        (Shape::System(s), F::Sill(i)) => set(&mut s.openings.get_mut(i)?.sill),
        (Shape::System(s), F::OpeningWidth(i)) => set(&mut s.openings.get_mut(i)?.width),
        (Shape::System(s), F::OpeningHeight(i)) => set(&mut s.openings.get_mut(i)?.height),
        (Shape::System(s), F::OpeningHeader(i)) if v > 0.0 => s.openings.get_mut(i)?.framing.get_or_insert_with(Default::default).header = Some(v),
        // one or two either side; one is what the type gives, so it is not kept
        (Shape::System(s), F::OpeningKings(i)) if v == 1.0 || v == 2.0 => s.openings.get_mut(i)?.framing.get_or_insert_with(Default::default).kings = Some(v as u8).filter(|n| *n > 1),
        (Shape::System(s), F::OpeningTrimmers(i)) if v == 1.0 || v == 2.0 => s.openings.get_mut(i)?.framing.get_or_insert_with(Default::default).trimmers = Some(v as u8).filter(|n| *n > 1),
        (Shape::System(s), F::Break(i)) => set(s.breaks.get_mut(i)?),
        (Shape::System(s), F::GridAlong(i)) => set(s.grid.as_mut()?.along.get_mut(i)?),
        (Shape::System(s), F::GridUp(i)) => set(s.grid.as_mut()?.up.get_mut(i)?),
        (Shape::Connection(c), F::Bevel) if v > 0.0 => c.line.bevel = Some(v),
        (Shape::Connection(c), F::JoinGap) if v >= 0.0 => c.line.set_gap((v > 0.0).then_some(v)),
        (Shape::Connection(c), F::Rebate) if v > 0.0 => c.line.rebate = Some(v),
        (Shape::Connection(c), F::CoreLayer(i)) if (1.0..=255.0).contains(&v) && v.fract() == 0.0 => *c.line.core.as_mut()?.get_mut(i)? = v as u8 - 1,
        (Shape::Connection(ConnectionDef { edge: Some(bim_core::EdgePiece { profile: ProfileDef::Rectangle { width, .. }, .. }), .. }), F::EdgeWidth) => set(width),
        (Shape::Connection(ConnectionDef { edge: Some(bim_core::EdgePiece { profile: ProfileDef::Rectangle { height, .. }, .. }), .. }), F::EdgeHeight) => set(height),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Bend(e), .. }), F::BendFactor) => set(&mut e.radius),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Tee(e), .. }), F::FittingLength) => set(&mut e.length),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Transition(e), .. }), F::FittingLength) => set(&mut e.length),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Cap(e), .. }), F::FittingLength) => set(&mut e.length),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Coupling(e), .. }), F::FittingLength) => set(&mut e.length),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Joint(j), .. }), F::Joint(p)) => *j = j.typed(p, v)?,
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::FinPlate(e), .. }), f) => match f {
            F::PlateThickness => set(&mut e.thickness),
            F::PlateMargin => set(&mut e.edge),
            F::Bolt => set(&mut e.bolt),
            F::Hole => set(&mut e.hole),
            F::BoltRows if v >= 1.0 && v.fract() == 0.0 && v <= 64.0 => e.rows = v as u32,
            _ => return None,
        },
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::BasePlate(e), .. }), f) => match f {
            F::PlateThickness => set(&mut e.thickness),
            F::PlateMargin => set(&mut e.margin),
            F::Bolt => set(&mut e.bolt),
            F::Hole => set(&mut e.hole),
            F::Grout => set(&mut e.grout),
            F::AnchorLength => set(&mut e.length),
            _ => return None,
        },
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::EndPlate(e) | ConnectionKind::Splice(e), .. }), f) => match f {
            F::PlateThickness => set(&mut e.thickness),
            F::PlateMargin => set(&mut e.margin),
            F::Bolt => set(&mut e.bolt),
            F::Hole => set(&mut e.hole),
            // a whole number of bolts, at least one
            F::BoltRows if v >= 1.0 && v.fract() == 0.0 && v <= 64.0 => e.rows = v as u32,
            _ => return None,
        },
        _ => return None,
    }
    Some(shape)
}

#[easy_ext::ext(ElementPropsExt)]
pub impl App {
    /// The members selected, two or more, where all that is selected has a strength class.
    fn selected_graded(&self) -> Vec<bim_core::ElementId> {
        let ids = self.selected_modelled();
        let graded = |id: &bim_core::ElementId| self.modeller.model.get(*id).and_then(Element::linear_kind).is_some_and(bim_core::LinearKind::takes_grade);
        if ids.len() > 1 && ids.iter().all(graded) { ids } else { Vec::new() }
    }

    /// For several members at once: their strength class, open where they do not share it. It is
    /// given to all of them on Enter, as one step to take back.
    fn grades_row(&self, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        let ids = self.selected_graded();
        let first = *ids.first()?;
        let grade = |id: &bim_core::ElementId| self.modeller.model.get(*id).and_then(|e| e.grade.clone()).unwrap_or_default();
        let typed = self.modeller.typing.as_ref().filter(|(id, f, _)| *id == first && *f == ElementField::Grade).map(|(_, _, typed)| typed.clone());
        let shown = typed.unwrap_or_else(|| Some(grade(&first)).filter(|own| ids.iter().all(|id| grade(id) == *own)).unwrap_or_default());
        Some(field_row(p, l.text("Sterkteklasse", "Grade"), shown, ElementField::Grade))
    }

    /// Gives every member of `ids` the strength class typed; an empty one takes it away.
    fn give_grade(&mut self, ids: &[bim_core::ElementId], typed: &str) {
        let grade = Some(typed.trim().to_string()).filter(|g| !g.is_empty());
        let changed: Vec<Element> = ids.iter().filter_map(|id| self.modeller.model.get(*id)).filter(|e| e.grade != grade).map(|e| Element { grade: grade.clone(), ..e.clone() }).collect();
        if changed.is_empty() {
            return;
        }
        match self.modeller.model.edit_connected(changed, &[]) {
            Ok(_) => {
                self.show_modelled();
                self.select_modelled_all(ids);
            }
            Err(why) => self.modeller.refusal = Some(why),
        }
    }

    /// For several elements at once: their drawings, one sheet for every mark among them.
    fn mark_sheets_row(&self, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        let sheets = self.pieces_to_draw().len();
        if sheets == 0 { return None; }
        let word = l.text("Merkbladen maken", "Make mark sheets");
        let make = a11y::named(button(text(word).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::ElementDrawing(l)), a11y::Role::Button, word);
        let count = if sheets == 1 { l.text("1 blad", "1 sheet").to_string() } else { format!("{sheets} {}", l.text("bladen", "sheets")) };
        Some(row![make, text(count).size(11).color(p.text_secondary)].spacing(6).align_y(Center).into())
    }

    /// What a field shows: what is being typed in it, else the value in use.
    fn element_field_text(&self, e: &Element, field: ElementField) -> String {
        if let Some((id, f, typed)) = &self.modeller.typing {
            if *id == e.id && *f == field {
                return typed.clone();
            }
        }
        if field == ElementField::Name {
            return e.name.clone();
        }
        if let ElementField::Asked(k) = field {
            let Some(name) = self.document.parameters_of(e.class()).nth(k) else { return String::new() };
            return e.facts.iter().find(|(n, _)| n == name).map_or(String::new(), |(_, value)| value.clone());
        }
        if field == ElementField::SpeedLimit {
            return self.speed_limit(e).to_string();
        }
        if field == ElementField::FrictionLimit {
            return self.modeller.friction_limit.map_or(String::new(), |v| v.to_string());
        }
        if field == ElementField::BesideCount {
            return self.modeller.beside_count.unwrap_or(1).to_string();
        }
        if field == ElementField::Beside {
            return format!("{:.0}", self.modeller.beside.unwrap_or(crate::services::BESIDE) * 1000.0);
        }
        if matches!(field, ElementField::SystemName | ElementField::SystemColour) {
            let said = self.modeller.model.named_system_of(e.id);
            return match field {
                ElementField::SystemName => said.map_or(String::new(), |s| s.name.clone()),
                _ => said.and_then(|s| s.colour).map_or(String::new(), |[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}")),
            };
        }
        if let ElementField::FactName(k) | ElementField::FactValue(k) = field {
            return e.facts.get(k).map_or(String::new(), |(name, value)| if matches!(field, ElementField::FactName(_)) { name.clone() } else { value.clone() });
        }
        if let Some(text) = self.void_field_text(e, field).or_else(|| self.stop_field_text(e, field)).or_else(|| self.bow_field_text(e, field)).or_else(|| crate::recesses::field_text(e, field)) {
            return text;
        }
        if let (ElementField::Joint(p), Shape::Connection(ConnectionDef { kind: ConnectionKind::Joint(j), .. })) = (field, &e.shape) {
            return crate::connectors::shown(j, p);
        }
        if let Some(text) = self.pile_field_text(e, field).or_else(|| self.zone_field_text(e, field)) {
            return text;
        }
        // a bevel not set is the thicker element's thickness
        if let (ElementField::Bevel, Shape::Connection(c)) = (field, &e.shape) {
            let thickest = c.members().filter_map(|id| match &self.modeller.model.get(id)?.shape {
                Shape::Planar(p) => Some(p.total_thickness()),
                _ => None,
            });
            return format!("{:.3}", c.line.bevel.unwrap_or_else(|| thickest.fold(0.0, f64::max)));
        }
        if let (ElementField::Stiffness, Shape::Connection(c)) = (field, &e.shape) {
            return c.stiffness.map_or(String::new(), |k| k.to_string());
        }
        if field == ElementField::PileMark { return e.pile_mark().unwrap_or_default().to_string(); }
        if field == ElementField::Grade {
            return e.grade.clone().unwrap_or_default();
        }
        if let (ElementField::Cage(_), Some(v)) = (field, e.nets.as_ref().and_then(|n| nets_value(n, field))) {
            return format!("{}", (v * 10.0).round() / 10.0);
        }
        let digits = match field {
            ElementField::Turn | ElementField::Slope => 1,
            ElementField::AxisLength => 5,
            ElementField::BoltRows | ElementField::Risers | ElementField::Winders | ElementField::Eave | ElementField::Fall | ElementField::TopBars | ElementField::BottomBars | ElementField::SideBars => 0,
            _ => 3,
        };
        if let Some(v) = extra_value(&e.extras, field) {
            let whole = matches!(field, ElementField::ExtraAmount(k) if matches!(e.extras[k], bim_core::reinforcement::Extra::Bars { .. }));
            return if whole { format!("{v:.0}") } else { format!("{v:.3}") };
        }
        if let Some(face) = cover_face(field).filter(|_| matches!(e.shape, Shape::Planar(_))) {
            return format!("{:.3}", shown_cover(e).at(face));
        }
        if let Some(v) = e.reinforcement.as_ref().and_then(|r| rebar_value(r, field)).or_else(|| e.nets.as_ref().and_then(|n| nets_value(n, field))) {
            return format!("{v:.digits$}");
        }
        value(&e.shape_in_project(&self.modeller.model.grid), field).map_or(String::new(), |v| format!("{v:.digits$}"))
    }

    /// Takes what is typed in a field of the right pane: a size waits until the field is done or
    /// left, so that 150 is never 1 mm first; what does not wait is used as it is typed.
    fn hold_element_field(&mut self, field: ElementField, typed: String) {
        if !field.waits() {
            self.modeller.typing_waits = false;
            return self.type_element_field(field, typed);
        }
        let Some(first) = self.selected_modelled().first().copied() else { return };
        self.modeller.refusal = None;
        self.modeller.typing = Some((first, field, typed));
        self.modeller.typing_waits = true;
    }

    /// Escape in a field: what is typed there is dropped, and it shows the value in use.
    fn drop_element_field(&mut self) {
        self.modeller.typing_waits = false;
        self.modeller.typing = None;
        self.modeller.refusal = None;
    }

    /// Whether `message` comes from doing something else than typing on in the field whose value
    /// waits.
    fn leaves_element_field(&self, message: &Message) -> bool {
        match message {
            Message::ElementTyping(field, _) => !self.modeller.typing.as_ref().is_some_and(|(_, f, _)| f == field),
            Message::ElementFieldDone | Message::ElementFieldDrop | Message::ElementFieldTab(_) => false,
            _ => crate::leaving::leaves_a_field(message),
        }
    }

    /// Enter in a field, or it is left: what waits in it is used, as one step, and the field shows
    /// the value in use. A new axis is made here once: in between it must not break joints.
    fn finish_element_field(&mut self) {
        if std::mem::take(&mut self.modeller.typing_waits) {
            if let Some((id, field, typed)) = self.modeller.typing.take() {
                // (never on another element than the one it was typed for)
                if self.selected_modelled().first() == Some(&id) {
                    self.type_element_field(field, typed);
                }
            }
        }
        if let Some((id, field, typed)) = self.modeller.typing.take() {
            let several = if field == ElementField::Grade { self.selected_graded() } else { Vec::new() };
            if field == ElementField::Flow {
                return self.give_flow(&typed);
            }
            if crate::pressure::is_field(field) {
                return self.give_fitting(field, &typed);
            }
            if several.first() == Some(&id) {
                return self.give_grade(&several, &typed);
            }
            if let Some(e) = self.defined().filter(|e| e.id == id).cloned() {
                let shape = e.shape_in_project(&self.modeller.model.grid);
                use ElementField as F;
                let service=e.linear_kind().is_some_and(bim_core::LinearKind::is_service);
                if field!=F::AxisLength && !(service && matches!(field,F::Width|F::Depth|F::Diameter|F::Base|F::Fall|F::Invert|F::Turn)) {return}
                if let Some(updated) = number(&typed).and_then(|v| with_value(&shape, field, v)).filter(|s| *s != shape) {
                    let mut updated = updated;
                    if let (Shape::Linear(old), Shape::Linear(new)) = (&shape, &mut updated) {
                        if e.is_pile() && old.start.z < old.end.z {
                            new.start += old.end - new.end;
                            new.end = old.end;
                        }
                    }
                    let mut changed = e.reshaped(&self.modeller.model.grid, updated);
                    if service && matches!(field,F::Width|F::Depth|F::Diameter) {
                        // Only retain a catalogue link for an exact nominal size.
                        if let Some(id) = changed.service_type.as_deref() {
                            match crate::type_select::service_retyped(&self.library,&changed,id) {
                                Some(nominal) if [F::Width,F::Depth,F::Diameter].iter().all(|f|
                                    value(&nominal.shape,*f) == value(&changed.shape,*f)) => changed=nominal,
                                _ => changed.service_type=None,
                            }
                        }
                    }
                    changed.top = None;
                    self.change_element(changed);
                }
            }
        }
    }

    /// Takes what is typed in a field, and uses it when it is valid and the kernel can make the
    /// element with it.
    fn type_element_field(&mut self, field: ElementField, typed: String) {
        if let ElementField::Area(k, of) = field {
            return self.area_message(crate::app::kinds::modeller::rebar::AreaMessage::Typed(k, of, typed), Language::Dutch);
        }
        if let (ElementField::Joint(param), true) = (field, self.selected_modelled().len() > 1) {
            return self.type_on_connectors(param, typed);
        }
        if let ElementField::Asked(k) = field {
            return self.answer(k, typed);
        }
        if let ElementField::Load(of) = field {
            return self.type_floor_load(of, typed);
        }
        if let (ElementField::Grade, Some(first)) = (field, self.selected_graded().first().copied()) {
            self.modeller.refusal = None;
            self.modeller.typing = Some((first, field, typed));
            return;
        }
        if field == ElementField::Flow {
            if let Some(first) = self.selected_terminals().first().copied() {
                self.modeller.refusal = None;
                self.modeller.typing = Some((first, field, typed));
            }
            return;
        }
        if crate::pressure::is_field(field) {
            if let Some(first) = self.selected_with(field).first().copied() {
                self.modeller.refusal = None;
                self.modeller.typing = Some((first, field, typed));
            }
            return;
        }
        let Some(e) = self.defined().cloned() else { return };
        self.modeller.refusal = None;
        use ElementField as F;
        if field == F::AxisLength || (e.linear_kind().is_some_and(bim_core::LinearKind::is_service)
            && matches!(field,F::Width|F::Depth|F::Diameter|F::Base|F::Fall|F::Invert|F::Turn)) {
            self.modeller.typing = Some((e.id, field, typed));
            return;
        }
        if field == ElementField::SpeedLimit {
            if let Some(speed) = number(&typed).filter(|v| *v >= 0.05 && *v <= 50.0) {
                self.modeller.speed_limit = Some(speed);
            }
            self.modeller.typing = Some((e.id, field, typed));
            return;
        }
        if field == ElementField::FrictionLimit {
            let limit = number(&typed).filter(|v| *v >= 0.01 && *v <= 10_000.0);
            if limit.is_some() || typed.trim().is_empty() {
                self.modeller.friction_limit = limit;
            }
            self.modeller.typing = Some((e.id, field, typed));
            return;
        }
        if field == ElementField::BesideCount {
            if let Some(count) = typed.trim().parse().ok().filter(|n| (1..=crate::services::MOST_BESIDE).contains(n)) {
                self.modeller.beside_count = Some(count);
            }
            self.modeller.typing = Some((e.id, field, typed));
            return;
        }
        if field == ElementField::Beside {
            if let Some(mm) = number(&typed).filter(|mm| mm.abs() >= 1.0 && mm.abs() <= 10_000.0) {
                self.modeller.beside = Some(mm / 1000.0);
            }
            self.modeller.typing = Some((e.id, field, typed));
            return;
        }
        if matches!(field, ElementField::SystemName | ElementField::SystemColour) {
            self.type_of_system(&e, field, &typed);
            self.modeller.typing = Some((e.id, field, typed));
            return;
        }
        // what the type gives is not typed in
        if crate::type_select::type_defined(&e, field) {
            return;
        }
        if field == ElementField::Name {
            let name = typed.trim();
            if !name.is_empty() && name != e.name {
                let mut renamed = e.clone();
                renamed.name = name.to_string();
                self.change_element(renamed);
            }
        } else if let ElementField::FactName(k) | ElementField::FactValue(k) = field {
            let mut changed = e.clone();
            if let Some((name, value)) = changed.facts.get_mut(k) {
                *if matches!(field, ElementField::FactName(_)) { name } else { value } = typed.clone();
            }
            if changed != e {
                self.change_element(changed);
            }
        } else if crate::recesses::is_field(field) {
            if let Some(changed) = number(&typed).and_then(|v| crate::recesses::with_field(&e, field, v / 1000.0)).filter(|c| *c != e) {
                self.change_element(changed);
            }
        } else if matches!(field, ElementField::StopDepth | ElementField::StopRating) {
            self.type_stop_field(&e, field, &typed);
        } else if field == ElementField::Bow {
            self.type_bow(&e, &typed);
        } else if crate::voids::is_void_field(field) {
            self.type_void_field(&e, field, &typed);
        } else if crate::pile_props::is_pile_field(field) {
            self.type_pile_field(&e, field, &typed);
        } else if crate::pile_props::is_zone_field(field) {
            self.type_zone_field(&e, field, &typed);
        } else if field == ElementField::PileMark && e.pile_number().is_some() {
            let mark = typed.trim();
            let value = (!mark.is_empty()).then(|| mark.to_string());
            if value.as_deref() != e.pile_mark() {
                let mut changed = e.clone();
                changed.kind_data.pile_mut().mark = value;
                self.change_element(changed);
            }
        } else if let (ElementField::Stiffness, Shape::Connection(c)) = (field, &e.shape) {
            // nothing typed: not known
            let stiffness = number(&typed).filter(|k| *k > 0.0);
            if stiffness != c.stiffness && (stiffness.is_some() || typed.trim().is_empty()) {
                let mut changed = e.clone();
                changed.shape = Shape::Connection(ConnectionDef { stiffness, ..c.clone() });
                self.change_element(changed);
            }
        } else if field == ElementField::Grade {
            let grade = Some(typed.trim().to_string()).filter(|g| !g.is_empty());
            if grade != e.grade {
                let mut graded = e.clone();
                graded.grade = grade;
                self.change_element(graded);
            }
        } else if extra_value(&e.extras, field).is_some() {
            // used when the element can be made with it
            if let Some(changed) = number(&typed).and_then(|v| extras_with(e.extras.clone(), field, v)).filter(|c| *c != e.extras) {
                self.change_extras(&e, changed);
            }
        } else if let Some(r) = e.reinforcement.filter(|r| rebar_value(r, field).is_some()) {
            // used when the bars still fit in the section
            if let Some(changed) = number(&typed).and_then(|v| rebar_with(r, field, v)).filter(|c| *c != r) {
                let mut reinforced = e.clone();
                reinforced.reinforcement = Some(changed);
                match bars_of(&self.modeller.model, &reinforced) {
                    Some(Err(refusal)) => self.modeller.refusal = Some(refusal),
                    _ => self.change_element(reinforced),
                }
            }
        } else if let Some(face) = cover_face(field).filter(|_| matches!(e.shape, Shape::Planar(_))) {
            if let Some(v) = number(&typed).filter(|v| *v > 0.0) {
                self.change_cover(&e, |c| c.set(face, v));
            }
        } else if let Some(n) = e.nets.filter(|n| nets_value(n, field).is_some()) {
            // used when the nets still fit in the thickness
            if let Some(changed) = number(&typed).and_then(|v| nets_with(n, field, v)).filter(|c| *c != n) {
                let mut reinforced = e.clone();
                reinforced.nets = Some(changed);
                match bars_of(&self.modeller.model, &reinforced) {
                    Some(Err(refusal)) => self.modeller.refusal = Some(refusal),
                    _ => self.change_element(reinforced),
                }
            }
        } else if let Some(shape) = number(&typed).and_then(|v| with_value(&e.shape_in_project(&self.modeller.model.grid), field, v)) {
            if field == ElementField::Height && e.top.is_some() {
                // a height typed is the element's own: its top lets its level go
                let mut freed = e.reshaped(&self.modeller.model.grid, shape);
                freed.top = None;
                self.change_element(freed);
            } else {
                self.change_shape(&e, shape);
            }
        }
        self.modeller.typing = Some((e.id, field, typed));
    }

    /// Gives element `e` a new definition (scene coordinates), if the kernel can make it.
    fn change_shape(&mut self, e: &Element, shape: Shape) {
        let grid = self.modeller.model.grid;
        let mut changed = e.reshaped(&grid, shape);
        changed.id = e.id;
        self.change_element(changed);
    }

    /// The selected slab takes `role` (floor, roof or ceiling): the same planar element with
    /// another IFC class, as one step.

    /// Puts `changed` in the place of the element with its id, if the kernel can make it; else
    /// keeps the element and shows why.
    /// The selected slab takes `role` (floor, roof or ceiling): the same planar element with
    /// another IFC class, as one step.

    fn set_slab_role(&mut self, role: bim_core::SlabRole) {
        let Some(e) = self.defined().cloned() else { return };
        let grid = self.modeller.model.grid;
        let shape = e.shape_in_project(&grid);
        match shape.with_slab_role(role) {
            Some(changed) if changed != shape => self.change_element(e.reshaped(&grid, changed)),
            _ => {}
        }
    }

    fn change_element(&mut self, mut changed: Element) {
        let id = changed.id;
        // a join that gets sizes of its own is no longer of the type it was given
        if let (Shape::Connection(now), Some(Shape::Connection(before))) = (&mut changed.shape, self.modeller.model.get(id).map(|e| &e.shape)) {
            crate::app::joined::let_go(&self.library, &self.modeller.model, before, now);
        }
        match self.modeller.model.edit_connected(vec![changed], &[]) {
            Ok(ids) => {
                self.joins_follow(&ids);
                self.show_modelled();
                self.select_modelled(id);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// What the properties show of a member besides what is typed: where it starts and ends (x; y;
    /// z in metres, scene coordinates) and how long it is. Nothing for another element. Its ends
    /// are moved in edit mode (Tab).
    fn member_rows(&self, e: &Element, l: Language) -> Vec<(String, String)> {
        let Shape::Linear(m) = e.shape_in_project(&self.modeller.model.grid) else { return Vec::new() };
        let point = |q: glam::DVec3| format!("{:.3}; {:.3}; {:.3}", q.x, q.y, q.z);
        vec![
            (l.text("Begin", "Start").to_string(), point(m.start)),
            (l.text("Eind", "End").to_string(), point(m.end)),
            (l.text("Lengte", "Length").to_string(), crate::document::metres_text((m.end - m.start).length(), 3)),
        ]
    }

    /// A property more for the selected element, or one less. One step to take back.
    fn change_facts(&mut self, change: crate::app::kinds::modeller::element_props::FactChange) {
        use crate::app::kinds::modeller::element_props::FactChange as C;
        let Some(mut e) = self.defined().cloned() else { return };
        if let C::Ask(name, on) = &change {
            let class = e.class();
            self.document.ask(class, name, *on);
            return;
        }
        let more: &[&str] = match change {
            C::Ask(..) => &[],
            C::Add => &[""],
            C::Planning => &["PlannedStart", "PlannedFinish"],
            C::Costs => &["Cost"],
            C::Remove(k) => {
                if k < e.facts.len() {
                    e.facts.remove(k);
                }
                &[]
            }
        };
        for name in more {
            // (what it has already is not given twice)
            if name.is_empty() || !e.facts.iter().any(|(n, _)| n == name) {
                e.facts.push((name.to_string(), String::new()));
            }
        }
        self.modeller.typing = None;
        if self.defined() != Some(&e) {
            self.change_element(e);
        }
    }

    /// Every element selected of one kind, with that kind; none when they are of several.
    fn asked_selection(&self) -> Option<(&'static str, Vec<&Element>)> {
        let selected: Vec<&Element> = self.selected_modelled().into_iter().filter_map(|id| self.modeller.model.get(id)).collect();
        let class = selected.first()?.class();
        selected.iter().all(|e| e.class() == class).then_some((class, selected))
    }

    /// Lets every element selected say `typed` of the property at `k` the project asks of them.
    fn answer(&mut self, k: usize, typed: String) {
        let Some((class, selected)) = self.asked_selection() else { return };
        let Some(name) = self.document.parameters_of(class).nth(k).map(str::to_string) else { return };
        let ids: Vec<ElementId> = selected.iter().map(|e| e.id).collect();
        let changed: Vec<Element> = (selected.into_iter())
            .filter_map(|e| {
                let mut now = e.clone();
                match now.facts.iter_mut().find(|(n, _)| *n == name) {
                    Some((_, value)) => *value = typed.clone(),
                    None if typed.is_empty() => {}
                    None => now.facts.push((name.clone(), typed.clone())),
                }
                (now != *e).then_some(now)
            })
            .collect();
        if !changed.is_empty() {
            match self.modeller.model.edit_connected(changed, &[]) {
                Ok(_) => {
                    self.show_modelled();
                    crate::groups::GroupsExt::select_modelled_group(self, &ids);
                }
                Err(refusal) => self.modeller.refusal = Some(refusal),
            }
        }
        self.modeller.typing = Some((ids[0], ElementField::Asked(k), typed));
    }

    /// What the project asks of the kind of the elements selected, to be filled in for all of
    /// them at once.
    fn asked_rows(&self, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        let (class, selected) = self.asked_selection().filter(|_| self.annotates)?;
        let names: Vec<String> = self.document.parameters_of(class).map(str::to_string).collect();
        if names.is_empty() {
            return None;
        }
        let mut rows = column![].spacing(5);
        for (k, name) in names.into_iter().enumerate() {
            let field = ElementField::Asked(k);
            let shown = self.element_field_text(selected[0], field);
            let alike = selected.iter().all(|e| self.element_field_text(e, field) == shown);
            let typing = matches!(&self.modeller.typing, Some((_, f, _)) if *f == field);
            let (shown, hint) = if alike || typing { (shown, l.text("Waarde", "Value")) } else { (String::new(), l.text("Verschillend", "Various")) };
            let input = waiting_field(text_input(hint, &shown).size(12).padding([3, 6]), field, &name, &shown);
            rows = rows.push(row![text(name).size(12).color(p.text_secondary).width(Length::FillPortion(2)), container(input).width(Length::FillPortion(3))].spacing(8).align_y(Center));
        }
        Some(rows.into())
    }

    /// The properties the user gave the element: a name and what it says a row, and what adds one.
    fn fact_rows(&self, e: &Element, p: Palette, l: Language) -> iced::widget::Column<'static, Message> {
        use crate::app::kinds::modeller::element_props::FactChange as C;
        let input = |k: usize, name: bool| {
            let field = if name { ElementField::FactName(k) } else { ElementField::FactValue(k) };
            let said = if name { l.text("Naam van de eigenschap", "Name of the property") } else { l.text("Waarde", "Value") };
            let shown = self.element_field_text(e, field);
            waiting_field(text_input(said, &shown).size(12).padding([3, 6]), field, said, &shown)
        };
        let act = |label: &'static str, change: C| button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(false, s)).on_press(Message::Facts(change));
        let mut rows = column![text(l.text("Eigen eigenschappen", "Own properties")).size(12).color(p.text_secondary)].spacing(5);
        for k in 0..e.facts.len() {
            let off = a11y::named(button(text("×").size(12)).padding([2, 6]).style(move |_, s| p.row_button(s)).on_press(Message::Facts(C::Remove(k))), a11y::Role::Button, l.text("Eigenschap weghalen", "Remove the property"));
            rows = rows.push(row![input(k, true), input(k, false), off].spacing(4).align_y(iced::Alignment::Center));
            // one property for all of a kind
            // (named as its field shows it: a click on the tick uses what is typed there first)
            let name = self.element_field_text(e, ElementField::FactName(k)).trim().to_string();
            if !name.is_empty() {
                let on = self.document.asks(e.class(), &name);
                let kind = crate::browser::class_label(e.class(), l).to_lowercase();
                rows = rows.push(iced::widget::checkbox(on).label(l.text("Vragen van alle {kind}", "Ask of all {kind}").replace("{kind}", &kind)).on_toggle(move |on| Message::Facts(C::Ask(name.clone(), on))).size(14).text_size(11));
            }
        }
        rows.push(row![act(l.text("+ Eigenschap", "+ Property"), C::Add), act(l.text("+ Planning", "+ Planning"), C::Planning), act(l.text("+ Kosten", "+ Costs"), C::Costs)].spacing(4).wrap())
    }

}

/// The button that puts the workshop's drawings of the selected system on sheets of the project.
fn sheets_button(p: Palette, label: &'static str, l: Language) -> iced::Element<'static, Message> {
    a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::ElementSheets(l)), a11y::Role::Button, label).into()
}

pub use crate::document::{shown_mm, typed_mm};

/// A value that is given and not typed, as [`field_row`] shows it: a length in millimetres.
pub(crate) fn given_row(p: Palette, label: &str, value: String) -> Widget<'static, Message> {
    let value = if label.contains("(m)") { shown_mm(&value) } else { value };
    prop_row(p, label.replace("(m)", "(mm)"), value)
}

/// `input` for `field` of the element selected: what is typed waits until it is done or left, and
/// Escape drops it. `label` and `value` are what reads the screen or drives the app knows it by.
pub(crate) fn waiting_field(input: iced::widget::TextInput<'static, Message>, field: ElementField, label: &str, value: &str) -> Widget<'static, Message> {
    let input = input.on_input(move |typed| Message::ElementTyping(field, typed)).on_submit(Message::ElementFieldDone);
    let input = crate::leaving::leaving(input, Message::ElementFieldDone, Message::ElementFieldDrop, Message::ElementFieldTab);
    a11y::node(input, a11y::Node::new(a11y::Role::TextField, label).value(value))
}

/// A value to type in: its label, and a field that sends what is typed. A length the label gives
/// in metres is shown and typed in millimetres; a level (of a pile, a zone) stays in metres.
pub(crate) fn field_row(p: Palette, label: &str, value: String, field: ElementField) -> Widget<'static, Message> {
    use ElementField as F;
    let level = matches!(field, F::PileHead(_) | F::PileTip(_) | F::ZoneHead(_) | F::ZoneTip(_));
    let metres = label.contains("(m)") && !level;
    let label = &*if metres { label.replace("(m)", "(mm)") } else { label.to_string() };
    let value = if metres { shown_mm(&value) } else { value };
    row![
        text(label.to_string()).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2)),
        container(a11y::node(
            crate::leaving::leaving(
                text_input("", &value).on_input(move |typed| Message::ElementTyping(field, if metres { typed_mm(&typed) } else { typed })).on_submit(Message::ElementFieldDone).size(12).padding([2, 6]),
                Message::ElementFieldDone,
                Message::ElementFieldDrop,
                Message::ElementFieldTab,
            ),
            a11y::Node::new(a11y::Role::TextField, label).value(value.clone()),
        ))
        .width(Length::FillPortion(3)),
    ]
    .spacing(8)
    .align_y(Center)
    .into()
}
