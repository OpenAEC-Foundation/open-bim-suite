//! The Definition section of the right pane for a modelled element: its name and the sizes of its
//! definition typed in (a wall's height, thickness and base; a slab's thickness and top; a
//! member's profile and roll; an object's size and turn; a curtain wall's spacing, members and
//! panels), and the openings of a wall or a timber frame, added, typed in and removed.
//!
//! A value is used as soon as it is valid and the kernel can make the element with it, as the
//! View section does; until then the field keeps what was typed and the view's banner says why.
//! Enter shows the value in use again.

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
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Bend(e), .. }), F::BendFactor) => Some(e.radius),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Tee(e), .. }), F::FittingLength) => Some(e.length),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Transition(e), .. }), F::FittingLength) => Some(e.length),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Cap(e), .. }), F::FittingLength) => Some(e.length),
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
        (Shape::Connection(c), F::JoinGap) if v >= 0.0 => c.line.gap = (v > 0.0).then_some(v),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Bend(e), .. }), F::BendFactor) => set(&mut e.radius),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Tee(e), .. }), F::FittingLength) => set(&mut e.length),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Transition(e), .. }), F::FittingLength) => set(&mut e.length),
        (Shape::Connection(ConnectionDef { kind: ConnectionKind::Cap(e), .. }), F::FittingLength) => set(&mut e.length),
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
        if let Some(text) = self.void_field_text(e, field).or_else(|| crate::recesses::field_text(e, field)) {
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

    /// Commit the new axis once. Intermediate keystrokes must not break existing joints.
    fn finish_element_field(&mut self) {
        if let Some((id, field, typed)) = self.modeller.typing.take() {
            let several = if field == ElementField::Grade { self.selected_graded() } else { Vec::new() };
            if field == ElementField::Flow {
                return self.give_flow(&typed);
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

    /// Gives the selected member the usual reinforcement (a beam or a column its bars and
    /// stirrups, a slab or a wall its nets), or takes its reinforcement away. Refused when a
    /// member's section is no rectangle or the bars do not fit.
    fn reinforce(&mut self, on: bool) {
        let Some(e) = self.defined().cloned() else { return };
        self.modeller.refusal = None;
        let mut changed = e.clone();
        match &e.shape {
            // only a kind that may carry reinforcement is given it (it can always be taken away)
            Shape::Linear(_) if on && !e.linear_kind().is_some_and(bim_core::LinearKind::may_carry_reinforcement) => return,
            Shape::Linear(member) => {
                changed.reinforcement = on.then(Default::default);
                // a round one: its bars all round it
                let round = member.profile.profile().is_ok_and(|p| bim_core::reinforcement::round_section(&p).is_some());
                if let (true, Some(r)) = (round, &mut changed.reinforcement) {
                    r.bottom.count = 6;
                }
                // a block standing up, less high than it is long: a pile cap
                if on && !round {
                    changed.reinforcement = basket_of(member).or(changed.reinforcement);
                }
            }
            Shape::Planar(_) => changed.nets = on.then(Default::default),
            _ => return,
        }
        // what was drawn besides it goes with it
        if !on {
            changed.extras.clear();
        }
        match bars_of(&self.modeller.model, &changed) {
            Some(Err(refusal)) => self.modeller.refusal = Some(refusal),
            _ if changed != e => self.change_element(changed),
            _ => {}
        }
    }

    /// Lays the reinforcement of the selected member as the basket of a pile cap, or as a cage
    /// again. Refused when it does not fit.
    fn set_basket(&mut self, on: bool) {
        let Some(e) = self.defined().cloned() else { return };
        let (Shape::Linear(member), Some(now)) = (&e.shape, e.reinforcement) else { return };
        self.modeller.refusal = None;
        let bare = bim_core::reinforcement::Reinforcement { basket: on, ..Default::default() };
        let laid = if on { basket_of(member).unwrap_or(bim_core::reinforcement::Reinforcement { side: now.bottom, ..bare }) } else { bare };
        let changed = Element { reinforcement: Some(laid), ..e.clone() };
        match bars_of(&self.modeller.model, &changed) {
            Some(Err(refusal)) => self.modeller.refusal = Some(refusal),
            _ if changed != e => self.change_element(changed),
            _ => {}
        }
    }

    /// Gives the selected wall, reinforced or not yet, cages round its openings instead of nets,
    /// or its nets again. Refused when they do not fit in its thickness.
    fn set_cages(&mut self, on: bool) {
        let Some(e) = self.defined().filter(|e| wall_of(e).is_some()).cloned() else { return };
        self.modeller.refusal = None;
        let mut changed = e.clone();
        let mut nets = e.nets.unwrap_or_default();
        nets.cages = on.then(|| nets.cages.unwrap_or_default());
        changed.nets = Some(nets);
        match bars_of(&self.modeller.model, &changed) {
            Some(Err(refusal)) => self.modeller.refusal = Some(refusal),
            _ if changed != e => self.change_element(changed),
            _ => {}
        }
    }

    /// The walls equal to `e`: as long, high and thick, with the same openings in the same places
    /// (within 5 mm), but reinforced otherwise.
    fn equal_walls(&self, e: &Element) -> Vec<bim_core::ElementId> {
        let Some(own) = wall_of(e) else { return Vec::new() };
        let near = |a: f64, b: f64| (a - b).abs() < 0.005;
        let openings = |id| {
            let mut all: Vec<[f64; 4]> = self.modeller.model.openings_of(id).iter().map(|o| [o.along, o.sill, o.width, o.height]).collect();
            all.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
            all
        };
        let mine = openings(e.id);
        self.modeller
            .model
            .iter()
            .filter(|o| o.id != e.id && (o.nets != e.nets || o.covers() != e.covers()) && wall_of(o).is_some_and(|w| (0..3).all(|k| near(w[k], own[k]))))
            .filter(|o| {
                let theirs = openings(o.id);
                theirs.len() == mine.len() && theirs.iter().flatten().zip(mine.iter().flatten()).all(|(a, b)| near(*a, *b))
            })
            .map(|o| o.id)
            .collect()
    }

    /// The elements of the type of `e`, which is reinforced, that have no reinforcement yet:
    /// members of its profile, walls or slabs of its build-up and thickness.
    fn bare_alike<'a>(&'a self, e: &'a Element) -> impl Iterator<Item = &'a Element> {
        self.modeller.model.iter().filter(move |o| {
            o.id != e.id && o.reinforcement.is_none() && o.nets.is_none()
                && match (&e.shape, &o.shape) {
                    (Shape::Linear(l), Shape::Linear(m)) => e.reinforcement.is_some() && e.linear_kind() == o.linear_kind() && l.profile == m.profile,
                    (Shape::Planar(p), Shape::Planar(q)) => {
                        let of = |d: &PlanarDef| (std::mem::discriminant(&d.form), d.build_up.as_ref().map(|b| b.id.clone()));
                        e.nets.is_some() && (p.total_thickness() - q.total_thickness()).abs() < 1e-6 && of(p) == of(q)
                    }
                    _ => false,
                }
        })
    }

    /// Gives every element of the type of the selected one that has no reinforcement the one it
    /// has; one step. A member need not be as long: what is closer or more near an end of the
    /// selected one is so near that end of the others. An element it does not fit is left out.
    fn reinforce_type(&mut self) {
        let Some(e) = self.defined().cloned() else { return };
        let length = |e: &Element| if let Shape::Linear(l) = &e.shape { l.start.distance(l.end) } else { 0.0 };
        let with = |o: &Element| {
            let extras = if e.nets.is_some() { Vec::new() } else { e.extras.iter().filter_map(|x| x.along_another(length(&e), length(o))).collect() };
            Element { reinforcement: e.reinforcement, nets: e.nets, cover: if e.nets.is_some() { e.cover.clone() } else { o.cover.clone() }, extras, ..o.clone() }
        };
        let mut alike: Vec<Element> = self.bare_alike(&e).map(with).collect();
        alike.retain(|o| !matches!(bars_of(&self.modeller.model, o), Some(Err(_))));
        self.reinforced_as(&e, alike);
    }

    /// The button that does so; none where no other is without.
    fn reinforce_type_row<'a>(&self, e: &Element, p: Palette, l: Language) -> Option<Widget<'a, Message>> {
        let bare = self.bare_alike(e).count();
        if bare == 0 { return None }
        let word = format!("{} {bare} {}", l.text("Zelfde wapening op", "Same reinforcement on"), l.text("van dit type zonder wapening", "of this type without any"));
        Some(a11y::named(button(text(word.clone()).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::ReinforceType), a11y::Role::Button, word))
    }

    /// Gives every wall equal to the selected one its reinforcement and its cover; one step.
    fn reinforce_equal(&mut self) {
        let Some(e) = self.defined().cloned() else { return };
        let walls: Vec<Element> = self.equal_walls(&e).into_iter().filter_map(|id| self.modeller.model.get(id)).map(|o| Element { nets: e.nets, cover: e.cover.clone(), ..o.clone() }).collect();
        self.reinforced_as(&e, walls);
    }

    /// Puts `changed`, the elements that got the reinforcement of `e`, in the model.
    fn reinforced_as(&mut self, e: &Element, changed: Vec<Element>) {
        if changed.is_empty() {
            return;
        }
        self.modeller.refusal = None;
        match self.modeller.model.edit_connected(changed, &[]) {
            Ok(ids) => {
                self.joins_follow(&ids);
                self.show_modelled();
                self.select_modelled(e.id);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// Gives `e` the extras `extras`, when its reinforcement can be made with them; else the
    /// refusal is told and it stays as it was.
    fn change_extras(&mut self, e: &Element, extras: Vec<bim_core::reinforcement::Extra>) {
        let mut changed = e.clone();
        changed.extras = extras;
        match bars_of(&self.modeller.model, &changed) {
            Some(Err(refusal)) => self.modeller.refusal = Some(refusal),
            _ => {
                self.modeller.refusal = None;
                self.change_element(changed);
            }
        }
    }

    /// Changes the covers of slab or wall `e`, when its reinforcement still fits inside them;
    /// else the refusal is told and it stays as it was. The nets of an earlier file have a cover
    /// of their own where their element has none: that becomes the element's.
    fn change_cover(&mut self, e: &Element, change: impl FnOnce(&mut bim_core::reinforcement::Cover)) {
        let mut cover = shown_cover(e);
        change(&mut cover);
        let mut changed = e.clone();
        if e.cover.is_none() {
            if let Some(nets) = &mut changed.nets {
                nets.cover = None;
            }
        }
        changed.cover = Some(cover);
        self.modeller.refusal = None;
        match bars_of(&self.modeller.model, &changed) {
            Some(Err(refusal)) => self.modeller.refusal = Some(refusal),
            _ if changed != *e => self.change_element(changed),
            _ => {}
        }
    }

    /// Side `k` of the selected slab or wall has the cover of its sides again.
    fn clear_cover_side(&mut self, k: usize) {
        let Some(e) = self.defined().cloned() else { return };
        self.modeller.typing = None;
        self.change_cover(&e, |c| c.clear(k));
    }

    /// The nets of the selected slab or wall get a cover of their own (to start with that of
    /// its top), or lie inside the covers of their element again.
    fn set_own_cover(&mut self, own: bool) {
        let Some(e) = self.defined().cloned() else { return };
        let mut changed = e.clone();
        let cover = shown_cover(&e);
        let Some(nets) = &mut changed.nets else { return };
        nets.cover = own.then_some(cover.top);
        changed.cover = Some(cover);
        self.modeller.typing = None;
        self.modeller.refusal = None;
        match bars_of(&self.modeller.model, &changed) {
            Some(Err(refusal)) => self.modeller.refusal = Some(refusal),
            _ if changed != e => self.change_element(changed),
            _ => {}
        }
    }

    /// The covers of slab or wall `e`: of its faces, of each side with one of its own, and
    /// whether its nets have a cover of their own instead.
    fn cover_rows(&self, e: &Element, p: crate::theme::Palette, l: Language) -> iced::widget::Column<'static, Message> {
        use ElementField as F;
        let field = |label: &str, f: ElementField| field_row(p, label, self.element_field_text(e, f), f);
        let press = |label: &'static str, message: Message| a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(message), a11y::Role::Button, label);
        let wall = matches!(&e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }));
        let (top, bottom) = if wall { (l.text("Dekking rechts (m)", "Cover right (m)"), l.text("Dekking links (m)", "Cover left (m)")) } else { (l.text("Dekking boven (m)", "Cover top (m)"), l.text("Dekking onder (m)", "Cover bottom (m)")) };
        let mut rows = column![field(top, F::CoverTop), field(bottom, F::CoverBottom), field(l.text("Dekking zijkant (m)", "Cover sides (m)"), F::CoverSides)].spacing(5);
        for (k, _) in &shown_cover(e).sides {
            rows = rows.push(field(&format!("{} {} (m)", l.text("Dekking zijde", "Cover side"), k + 1), F::CoverSide(*k))).push(press(l.text("Als de andere zijden", "As the other sides"), Message::CoverSideClear(*k)));
        }
        // (of an earlier file the nets' cover is shown as the element's)
        match e.nets.as_ref().filter(|_| e.cover.is_some()).map(|n| n.cover.is_some()) {
            Some(true) => rows.push(field(l.text("Dekking wapening (m)", "Reinforcement cover (m)"), F::Cover)).push(press(l.text("Dekking van het element", "Cover of the element"), Message::CoverOwn(false))),
            _ if e.nets.is_some() => rows.push(press(l.text("Eigen dekking wapening", "Own reinforcement cover"), Message::CoverOwn(true))),
            _ => rows,
        }
    }

    /// Gives the selected member closer stirrups over a metre at both its ends (half their usual
    /// spacing), more bars above its bottom bars over its whole length, or more bars below its
    /// top bars at both its ends; one step.
    fn add_member_extra(&mut self, what: crate::app::kinds::modeller::rebar::MemberExtra) {
        use bim_core::reinforcement::Extra;
        use crate::app::kinds::modeller::rebar::MemberExtra;
        let Some(e) = self.defined().cloned() else { return };
        let (Shape::Linear(l), Some(r)) = (&e.shape, e.reinforcement) else { return };
        let (first, last) = (r.cover, l.start.distance(l.end) - r.cover);
        let over = 1.0_f64.min((last - first) / 3.0);
        let mut extras = e.extras.clone();
        let ends = [(first, first + over), (last - over, last)];
        match what {
            MemberExtra::EndStirrups => extras.extend(ends.map(|(from, to)| Extra::Stirrups { from, to, diameter: r.stirrup, spacing: r.spacing / 2.0, sort: None })),
            MemberExtra::Below => extras.push(Extra::Bars { from: first, to: last, count: 2, diameter: r.bottom.diameter, top: false, sort: None }),
            MemberExtra::EndTops => extras.extend(ends.map(|(from, to)| Extra::Bars { from, to, count: 2, diameter: r.top.diameter, top: true, sort: None })),
        }
        self.change_extras(&e, extras);
    }

    /// Takes extra `k` of the selected element away.
    fn remove_extra(&mut self, k: usize) {
        let Some(e) = self.defined().cloned() else { return };
        if k < e.extras.len() {
            let mut extras = e.extras.clone();
            extras.remove(k);
            self.modeller.typing = None;
            self.change_extras(&e, extras);
        }
    }

    /// Says what extra `k` of the selected element is for.
    fn set_extra_sort(&mut self, k: usize, sort: bim_core::reinforcement::BarSort) {
        let Some(e) = self.defined().cloned() else { return };
        let mut extras = e.extras.clone();
        let Some(extra) = extras.get_mut(k) else { return };
        extra.set_sort(sort);
        self.change_extras(&e, extras);
    }

    /// The loose reinforcing bars selected.
    fn selected_bars(&self) -> Vec<bim_core::ElementId> {
        self.selected_modelled().into_iter().filter(|id| self.modeller.model.get(*id).is_some_and(|e| e.kind_data.bar().is_some())).collect()
    }

    /// Says what the selected loose bars are for, all of them in one step.
    fn set_bar_sort(&mut self, sort: bim_core::reinforcement::BarSort) {
        let changed: Vec<Element> = self.selected_bars().into_iter().filter_map(|id| {
            let mut e = self.modeller.model.get(id)?.clone();
            e.kind_data.bar_mut()?.sort = Some(sort);
            Some(e)
        }).collect();
        if !changed.is_empty() && self.modeller.model.edit_connected(changed, &[]).is_ok() {
            self.show_modelled();
        }
    }

    /// The buttons that register the columns among `ids` as piles and that make those columns
    /// again; each only where there is something for it to do.
    fn pile_switches(&self, ids: &[bim_core::ElementId], l: Language) -> Vec<Widget<'static, Message>> {
        let any = |of: &dyn Fn(&bim_core::Element) -> bool| ids.iter().filter_map(|id| self.modeller.model.get(*id)).any(of);
        let register = any(&|e| e.linear_kind().is_some_and(bim_core::LinearKind::may_register_as_pile));
        let release = any(&|e| self.may_release_pile(e));
        [(register, l.text("Opnemen in paalstaat", "Register as pile"), Message::DesignatePiles), (release, l.text("Uit paalstaat halen", "Take out of pile schedule"), Message::ReleasePiles)]
            .into_iter()
            .filter(|(shown, ..)| *shown)
            .map(|(_, label, message)| a11y::named(button(text(label).size(12)).on_press(message), a11y::Role::Button, label))
            .collect()
    }

    /// The button that flips the selected members about their own axis; none when their left and
    /// right sides are the same.
    fn flip_row<'a>(&self, p: crate::theme::Palette, l: Language) -> Option<Widget<'a, Message>> {
        if self.members_to_flip().is_empty() { return None }
        let word = l.text("Links en rechts wisselen", "Swap left and right");
        Some(a11y::named(button(text(word).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::FlipMembers), a11y::Role::Button, word))
    }

    /// The row that says what the selected loose bars are for, to pick; none without such bars.
    fn bar_sort_row<'a>(&self, p: crate::theme::Palette, l: Language) -> Option<Widget<'a, Message>> {
        let bars = self.selected_bars();
        let sorts: Vec<_> = bars.iter().filter_map(|id| Some(self.modeller.model.get(*id)?.kind_data.bar()?.sort)).collect();
        let first = *sorts.first()?;
        let now = first.filter(|_| sorts.iter().all(|s| *s == first));
        Some(sort_row(p, l, l.text("Soort wapening", "Sort of reinforcement"), now, Message::BarSort))
    }

    /// Makes extra `k` of the selected element the next of its forms: a member's bars below or
    /// on top; a line's bars hairpins, straight on top or straight below.
    fn next_extra_form(&mut self, k: usize) {
        use bim_core::reinforcement::{Extra, LineForm};
        let Some(e) = self.defined().cloned() else { return };
        let mut extras = e.extras.clone();
        match extras.get_mut(k) {
            Some(Extra::Bars { top, .. }) => *top = !*top,
            Some(Extra::Starters { left, floor, .. }) => {
                // the other side of the floor; once both had their turn, the next floor the wall meets, if any
                let floors = self.modeller.model.footings_of(&e);
                let either = bim_core::reinforcement::footing_at(&floors, *floor).is_none_or(|f| f.inward_left.is_none());
                if floors.len() < 2 || either && *left {
                    *left = !*left;
                } else {
                    *left = true;
                    *floor = if usize::from(*floor) + 1 < floors.len() { *floor + 1 } else { 0 };
                }
            }
            Some(Extra::Line { form, .. }) => {
                *form = match form {
                    LineForm::Hairpin => LineForm::Top,
                    LineForm::Top => LineForm::Bottom,
                    LineForm::Bottom => LineForm::Hairpin,
                }
            }
            _ => return,
        }
        self.change_extras(&e, extras);
    }

    /// Gives the selected wall starter bars along its foot (`head` false) or hairpins over its head,
    /// with the usual sizes (a wall with no nets gets its usual ones first): the starter's slab leg
    /// points to the side the slab it stands on lies on. Refused when they do not fit; one step.
    fn add_wall_bars(&mut self, head: bool) {
        use bim_core::reinforcement::Extra;
        let Some(e) = self.defined().cloned() else { return };
        if !matches!(&e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. })) {
            return;
        }
        self.modeller.refusal = None;
        let mut changed = e.clone();
        changed.nets.get_or_insert_with(Default::default);
        // into the first floor the wall meets that has no starters yet
        let floors = self.modeller.model.footings_of(&e);
        let taken = |k: u8| e.extras.iter().any(|x| matches!(x, Extra::Starters { floor, .. } if *floor == k));
        let floor = (0..floors.len() as u8).find(|k| !taken(*k)).unwrap_or(0);
        let left = floors.get(usize::from(floor)).and_then(|f| f.inward_left).unwrap_or(true);
        changed.extras.push(if head { Extra::HeadHairpins { diameter: 0.008, spacing: 0.1, leg: 0.3, sort: None } } else { Extra::Starters { diameter: 0.008, spacing: 0.1, up: 0.9, into: 0.8, left, floor, sort: None } });
        match bars_of(&self.modeller.model, &changed) {
            Some(Err(refusal)) => self.modeller.refusal = Some(refusal),
            _ => self.change_element(changed),
        }
    }

    /// The buttons that give a wall starter bars and hairpins over its head; none for another element.
    fn wall_bar_buttons<'a>(&self, e: & Element, p: crate::theme::Palette, l: Language) -> iced::widget::Column<'a, Message> {
        let press = |label: &'static str, message: Message| a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(message), a11y::Role::Button, label);
        let mut rows = column![].spacing(5);
        if matches!(&e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. })) {
            rows = rows.push(press(l.text("Stekken toevoegen", "Add starter bars"), Message::AddStarters)).push(press(l.text("Haarspelden over de kop", "Add hairpins over the head"), Message::AddHeadHairpins));
        }
        rows
    }

    /// The rows of the extras of `e` in the properties: of each its sizes to type, its form to
    /// change and a button that takes it away.
    fn extra_rows<'a>(&self, e: & Element, p: crate::theme::Palette, l: Language) -> iced::widget::Column<'a, Message> {
        use bim_core::reinforcement::{Extra, LineForm};
        use ElementField as F;
        let field = |label: &str, f: ElementField| field_row(p, label, self.element_field_text(e, f), f);
        let press = |label: &'static str, message: Message| a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(message), a11y::Role::Button, label);
        let mut rows = column![].spacing(5);
        for (k, extra) in e.extras.iter().enumerate() {
            let n = k + 1;
            match extra {
                Extra::Stirrups { .. } => {
                    rows = rows
                        .push(prop_row(p, format!("{} {n}", l.text("Traject", "Stretch")), l.text("beugels", "stirrups").to_string()))
                        .push(field(l.text("Van (m)", "From (m)"), F::ExtraFrom(k)))
                        .push(field(l.text("Tot (m)", "To (m)"), F::ExtraTo(k)))
                        .push(field(l.text("Beugel (m)", "Stirrup (m)"), F::ExtraDiameter(k)))
                        .push(field(l.text("Beugelafstand (m)", "Stirrup spacing (m)"), F::ExtraAmount(k)));
                }
                Extra::Bars { top, .. } => {
                    rows = rows
                        .push(prop_row(p, format!("{} {n}", l.text("Traject", "Stretch")), if *top { l.text("bijleg boven", "extra bars on top") } else { l.text("bijleg onder", "extra bars below") }.to_string()))
                        .push(field(l.text("Van (m)", "From (m)"), F::ExtraFrom(k)))
                        .push(field(l.text("Tot (m)", "To (m)"), F::ExtraTo(k)))
                        .push(field(l.text("Aantal staven", "Number of bars"), F::ExtraAmount(k)))
                        .push(field(l.text("Diameter (m)", "Diameter (m)"), F::ExtraDiameter(k)))
                        .push(press(l.text("Onder / boven", "Below / on top"), Message::ExtraForm(k)));
                }
                Extra::Line { form, .. } => {
                    let what = match form {
                        LineForm::Hairpin => l.text("haarspelden", "hairpins"),
                        LineForm::Top => l.text("bijleg boven", "extra bars on top"),
                        LineForm::Bottom => l.text("bijleg onder", "extra bars below"),
                    };
                    rows = rows
                        .push(prop_row(p, format!("{} {n}", l.text("Lijn", "Line")), what.to_string()))
                        .push(field(l.text("Diameter (m)", "Diameter (m)"), F::ExtraDiameter(k)))
                        .push(field(l.text("H.o.h. (m)", "Spacing (m)"), F::ExtraAmount(k)))
                        .push(field(l.text("Lengte (m)", "Length (m)"), F::ExtraLength(k)))
                        .push(press(l.text("Haarspeld / boven / onder", "Hairpin / top / bottom"), Message::ExtraForm(k)));
                }
                Extra::Starters { left, floor, .. } => {
                    // at the edge of a slab there is one side the leg can lie: no choice
                    let floors = self.modeller.model.footings_of(e);
                    let footing = bim_core::reinforcement::footing_at(&floors, *floor);
                    let left = &bim_core::reinforcement::starter_side(*left, footing);
                    let either = footing.is_none_or(|f| f.inward_left.is_none());
                    rows = rows
                        .push(prop_row(p, format!("{} {n}", l.text("Stekken", "Starters")), if *left { l.text("naar links", "to the left") } else { l.text("naar rechts", "to the right") }.to_string()))
                        .push(field(l.text("Diameter (m)", "Diameter (m)"), F::ExtraDiameter(k)))
                        .push(field(l.text("H.o.h. (m)", "Spacing (m)"), F::ExtraAmount(k)))
                        .push(field(l.text("Been in wand (m)", "Leg in wall (m)"), F::ExtraLength(k)))
                        .push(field(l.text("Been in vloer (m)", "Leg in slab (m)"), F::ExtraInto(k)));
                    if let Some(f) = footing.filter(|_| floors.len() > 1) {
                        rows = rows.push(prop_row(p, l.text("In vloer op", "Into floor at").to_string(), format!("{:+.3} m", f.top)));
                    }
                    if floors.len() > 1 {
                        rows = rows.push(press(l.text("Andere kant of vloer", "Other side or floor"), Message::ExtraForm(k)));
                    } else if either {
                        rows = rows.push(press(l.text("Links / rechts", "Left / right"), Message::ExtraForm(k)));
                    }
                }
                Extra::HeadHairpins { .. } => {
                    rows = rows
                        .push(prop_row(p, format!("{} {n}", l.text("Haarspelden", "Hairpins")), l.text("over de kop van de wand", "over the head of the wall").to_string()))
                        .push(field(l.text("Diameter (m)", "Diameter (m)"), F::ExtraDiameter(k)))
                        .push(field(l.text("H.o.h. (m)", "Spacing (m)"), F::ExtraAmount(k)))
                        .push(field(l.text("Been (m)", "Leg (m)"), F::ExtraLength(k)));
                }
            }
            rows = rows.push(sort_row(p, l, l.text("Soort wapening", "Sort of reinforcement"), Some(extra.sort()), move |sort| Message::ExtraSort(k, sort)));
            rows = rows.push(press(l.text("Traject verwijderen", "Remove stretch"), Message::ExtraRemove(k)));
        }
        rows
    }

    /// A click of the Reinforcement tool selected an element: it gets the usual reinforcement,
    /// unless it has one already. The tool stays on.
    fn reinforce_clicked(&mut self) {
        if self.defined().is_some_and(|e| e.reinforcement.is_none() && e.nets.is_none()) {
            self.reinforce(true);
        } else {
            self.modeller.refusal = None;
        }
    }

    /// The selected wall reaches up to the underside of the lowest roof or floor above it (raised
    /// to reach it where it was lower), or is let go of it; one step.
    fn attach_top(&mut self, on: bool) {
        let Some(mut e) = self.defined().cloned() else { return };
        if !on {
            if e.under.take().is_some() {
                self.change_element(e);
            }
            return;
        }
        let Some((above, needed)) = self.modeller.model.slab_above(&e) else { return };
        e.under = Some(above);
        if e.top.is_none() {
            if let Shape::Planar(PlanarDef { form: PlanarForm::Wall { height, .. }, .. }) = &mut e.shape {
                *height = height.max(needed);
            }
        }
        self.change_element(e);
    }

    /// The selected wall stands on the highest floor or roof below it (made longer down to it where
    /// it stood over it), or is let go of it; one step.
    fn attach_base(&mut self, on: bool) {
        let Some(mut e) = self.defined().cloned() else { return };
        if !on {
            if e.on.take().is_some() {
                self.change_element(e);
            }
            return;
        }
        let Some((below, low)) = self.modeller.model.slab_below(&e) else { return };
        e.on = Some(below);
        if let Shape::Planar(PlanarDef { form: PlanarForm::Wall { height, base, .. }, openings, .. }) = &mut e.shape {
            let down = *base - low;
            if down > 0.0 {
                (*base, *height) = (low, *height + down);
                // what is in it stays where it is
                openings.iter_mut().for_each(|o| o.sill += down);
            }
        }
        self.change_element(e);
    }

    /// Adds a door (with no sill) or a window in the middle of the selected wall or timber frame,
    /// if it fits.
    fn add_opening(&mut self, door: bool) {
        let Some(e) = self.defined().cloned() else { return };
        let mut shape = e.shape_in_project(&self.modeller.model.grid);
        let Some((_, length)) = openings_of(&shape) else { return };
        let (width, height, sill) = if door { DOOR } else { WINDOW };
        if let Some(openings) = openings_mut(&mut shape) {
            openings.push(Opening { along: (length - width) / 2.0, sill, width, height, framing: None });
        }
        self.modeller.refusal = None;
        self.change_shape(&e, shape);
    }

    /// Adds an opening to the selected floor (a lying system), in its middle: a rectangular one
    /// 600 square, or a round one of 200.
    /// Divides the bays of the selected system as `division` says.
    fn set_division(&mut self, division: bim_core::Division) {
        let Some(e) = self.defined().cloned() else { return };
        let mut shape = e.shape_in_project(&self.modeller.model.grid);
        let Shape::System(s) = &mut shape else { return };
        s.division = Some(division);
        self.modeller.refusal = None;
        self.change_shape(&e, shape);
    }

    fn add_recess(&mut self, round: bool) {
        let Some(e) = self.defined().cloned() else { return };
        let mut shape = e.shape_in_project(&self.modeller.model.grid);
        let Shape::System(s) = &mut shape else { return };
        if !s.lies() {
            return;
        }
        // in the middle of what it covers, measured from its line's start
        let Some(dir) = (s.end - s.start).try_normalize() else { return };
        let outline = crate::slab_handles::lying_outline(s).unwrap_or_default();
        let middle = outline.iter().fold(glam::DVec2::ZERO, |sum, p| sum + *p) / outline.len().max(1) as f64 - s.start;
        let (u, v) = (middle.dot(dir), middle.dot(dir.perp()));
        let size = if round { 0.2 } else { 0.6 };
        let framing = round.then(|| bim_core::OpeningFraming { round: true, ..Default::default() });
        s.openings.push(Opening { along: u - size / 2.0, sill: v - size / 2.0, width: size, height: size, framing });
        self.modeller.refusal = None;
        self.change_shape(&e, shape);
    }

    /// Gives the selected join another kind (a cut stays a cut). An end plate starts with its
    /// default sizes.
    fn set_join_kind(&mut self, kind: ConnectionKind) {
        let Some(e) = self.defined().cloned() else { return };
        let Shape::Connection(c) = &e.shape else { return };
        // (a bend of another make is the same kind of join, made otherwise)
        let other_make = match (&c.kind, &kind) {
            (ConnectionKind::Bend(now), ConnectionKind::Bend(to)) => now.make != to.make && now.radius == to.radius,
            (ConnectionKind::Transition(now), ConnectionKind::Transition(to)) => now.offset.is_some() && to.offset.is_some() && now.offset != to.offset,
            _ => false,
        };
        if c.kind == ConnectionKind::Cut || !other_make && std::mem::discriminant(&c.kind) == std::mem::discriminant(&kind) {
            return;
        }
        let mut changed = e.clone();
        // (the stiffness was that of the other kind)
        changed.shape = Shape::Connection(ConnectionDef { kind, stiffness: None, ..c.clone() });
        self.modeller.refusal = None;
        self.change_element(changed);
    }

    /// Gives the selected join the recipe of a type of the library, sizes and all (a cut stays a
    /// cut, and a join of members takes no cut). One with an edge finish is for a join of two
    /// planar elements, and only for that: it keeps the gap the join has unless it says one.
    fn set_join_recipe_impl(&mut self, kind: ConnectionKind, line: bim_core::LineJoin, stiffness: Option<f64>) {
        let Some(e) = self.defined().cloned() else { return };
        let Shape::Connection(c) = &e.shape else { return };
        let planars = c.members().all(|id| self.modeller.model.get(id).is_some_and(|e| e.base() == bim_core::BaseKind::Planar));
        if c.kind == ConnectionKind::Cut || kind == ConnectionKind::Cut || planars != line.finish.is_some() {
            return;
        }
        let line = if planars { bim_core::LineJoin { finish: line.finish, bevel: line.bevel, gap: line.gap.or(c.line.gap), ..c.line } } else { c.line };
        // a cap stays on the end it is on, which its type does not say; no other join becomes one
        let kind = match (kind, c.kind) {
            (ConnectionKind::Cap(cap), ConnectionKind::Cap(on)) => ConnectionKind::Cap(bim_core::join::Cap { at_end: on.at_end, ..cap }),
            (ConnectionKind::Cap(_), _) | (_, ConnectionKind::Cap(_)) => return,
            // (nor does one of a bend say how it is made)
            (ConnectionKind::Bend(bend), ConnectionKind::Bend(now)) => ConnectionKind::Bend(bim_core::join::Bend { make: now.make, ..bend }),
            // (nor one of a tee how its branch leaves the run)
            (ConnectionKind::Tee(tee), ConnectionKind::Tee(now)) => ConnectionKind::Tee(bim_core::join::Tee { make: now.make, turned: now.turned, ..tee }),
            // (nor one of a transition that it lies between two lines)
            (ConnectionKind::Transition(made), ConnectionKind::Transition(now)) => ConnectionKind::Transition(bim_core::join::Transition { offset: now.offset, ..made }),
            (kind, _) => kind,
        };
        let made = ConnectionDef { kind, line, stiffness, ..c.clone() };
        if made == *c {
            return;
        }
        let mut changed = e.clone();
        changed.shape = Shape::Connection(made);
        self.modeller.refusal = None;
        self.change_element(changed);
    }

    /// The selected elements with a body (not connections), in the order they were picked.
    fn selected_bodies_in_order(&self) -> Vec<bim_core::ElementId> {
        self.selected_modelled().into_iter().filter(|id| self.modeller.model.get(*id).is_some_and(|e| e.base() != bim_core::BaseKind::Connection)).collect()
    }

    /// Whether exactly two walls or slabs are selected, which a line join can join.
    fn selected_planars(&self) -> bool {
        let planar = |id: bim_core::ElementId| self.modeller.model.get(id).is_some_and(|e| matches!(&e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. } | PlanarForm::Slab { .. }, .. })));
        let picked = self.selected_bodies_in_order();
        picked.len() == 2 && picked.into_iter().all(planar)
    }

    /// Joins the wall and the slab, or the two slabs (or walls), selected, as the model joins
    /// them unless told otherwise (a slab runs through over a wall, the thicker one of two slabs
    /// does). Two joined already take the join again. What cannot be joined (not touching) is
    /// refused.
    fn join_planes(&mut self, name: &str) {
        self.modeller.refusal = None;
        if !self.selected_planars() {
            self.modeller.refusal = Some(bim_core::Refusal::WallJoin);
            return;
        }
        let picked = self.selected_bodies_in_order();
        let made = match self.modeller.model.line_join_default(picked[0], picked[1]) {
            Ok(made) => made,
            Err(refusal) => {
                self.modeller.refusal = Some(refusal);
                return;
            }
        };
        self.put_join(name, made);
    }

    /// Whether three or more walls are selected, which can be joined where they meet.
    fn selected_wall_node(&self) -> bool {
        let wall = |id: bim_core::ElementId| self.modeller.model.get(id).is_some_and(|e| matches!(&e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. })));
        let picked = self.selected_bodies_in_order();
        picked.len() >= 3 && picked.into_iter().all(wall)
    }

    /// Joins the three or more walls selected in one connection: the one picked first runs
    /// through and the others stop at its face, or (`through` false) all are mitred to the
    /// centre. Walls that do not meet at one point are refused.
    fn join_walls(&mut self, through: bool, name: &str) {
        self.modeller.refusal = None;
        if !self.selected_wall_node() {
            self.modeller.refusal = Some(bim_core::Refusal::WallJoin);
            return;
        }
        let kind = if through { ConnectionKind::Butt } else { ConnectionKind::Mitre };
        let Some(made) = ConnectionDef::of(kind, &self.selected_bodies_in_order()) else { return };
        self.put_join(name, made);
    }

    /// Lets the selected end plate follow the profile it is bolted to (against the web of an
    /// I-section), or lie on its outermost face.
    fn set_join_on_web(&mut self, on: bool) {
        let Some(e) = self.defined().cloned() else { return };
        let Shape::Connection(c) = &e.shape else { return };
        let ConnectionKind::EndPlate(plate) = c.kind else { return };
        if plate.follows_profile == on {
            return;
        }
        let mut changed = e.clone();
        changed.shape = Shape::Connection(ConnectionDef { kind: ConnectionKind::EndPlate(bim_core::join::EndPlate { follows_profile: on, ..plate }), ..c.clone() });
        self.modeller.refusal = None;
        self.change_element(changed);
    }

    /// Lets member `id` of the selected join run through: it becomes its primary, the others
    /// keep their order.
    fn join_through(&mut self, id: bim_core::ElementId) {
        let Some(e) = self.defined().cloned() else { return };
        let Shape::Connection(c) = &e.shape else { return };
        if c.primary == id || !c.joins(id) {
            return;
        }
        let members: Vec<_> = std::iter::once(id).chain(c.members().filter(|m| *m != id)).collect();
        let Some(turned) = ConnectionDef::of(c.kind, &members) else { return };
        let mut changed = e.clone();
        changed.shape = Shape::Connection(ConnectionDef { line: c.line, stiffness: c.stiffness, ..turned });
        self.modeller.refusal = None;
        self.change_element(changed);
    }

    /// Makes connection `made`, or gives the connection that joins the same members already its
    /// definition.
    fn put_join(&mut self, name: &str, made: ConnectionDef) {
        let same = |c: &ConnectionDef| {
            let mut a: Vec<_> = c.members().collect();
            let mut b: Vec<_> = made.members().collect();
            a.sort();
            b.sort();
            c.kind != ConnectionKind::Cut && a == b
        };
        let existing = self.modeller.model.iter().find(|e| matches!(&e.shape, Shape::Connection(c) if same(c))).cloned();
        if let Some(mut joined) = existing {
            let id = joined.id;
            joined.shape = Shape::Connection(made);
            match self.modeller.model.replace(joined) {
                Ok(()) => {
                    self.show_modelled();
                    self.select_modelled(id);
                }
                Err(refusal) => self.modeller.refusal = Some(refusal),
            }
            return;
        }
        let level = self.modeller.model.get(made.primary).and_then(|e| e.level.clone());
        // made, the join is the selection: its properties turn it or finish it
        match self.add_element(name, level, Shape::Connection(made)) {
            Ok(id) => self.select_modelled(id),
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// Gives the selected join of planar elements another edge finish: square (the primary runs
    /// through), mitre or bevel. A join of parts left apart is made again for it.
    fn set_join_finish(&mut self, finish: bim_core::EdgeFinish) {
        let Some(e) = self.defined().cloned() else { return };
        let Shape::Connection(c) = &e.shape else { return };
        if c.kind == ConnectionKind::Cut || (c.kind != ConnectionKind::Apart && c.line.finish == Some(finish)) {
            return;
        }
        let kind = match (c.kind, finish) {
            (ConnectionKind::Apart, bim_core::EdgeFinish::Square) => ConnectionKind::Butt,
            (ConnectionKind::Apart, _) => ConnectionKind::Mitre,
            (kind, _) => kind,
        };
        let mut changed = e.clone();
        changed.shape = Shape::Connection(ConnectionDef { kind, line: bim_core::LineJoin { finish: Some(finish), ..c.line }, ..c.clone() });
        self.modeller.refusal = None;
        self.change_element(changed);
    }

    /// Changes the line join properties of the selected join of walls.
    fn set_join_line(&mut self, change: impl FnOnce(&mut bim_core::LineJoin)) {
        let Some(e) = self.defined().cloned() else { return };
        let Shape::Connection(c) = &e.shape else { return };
        let mut joined = c.clone();
        change(&mut joined.line);
        if joined == *c {
            return;
        }
        let mut changed = e.clone();
        changed.shape = Shape::Connection(joined);
        self.modeller.refusal = None;
        self.change_element(changed);
    }

    /// Turns the selected join round: its other member becomes the primary (the one that runs
    /// through).
    fn swap_join(&mut self) {
        let Some(e) = self.defined().cloned() else { return };
        let Shape::Connection(c) = &e.shape else { return };
        let mut changed = e.clone();
        changed.shape = Shape::Connection(ConnectionDef { primary: c.secondary, secondary: c.primary, ..c.clone() });
        self.modeller.refusal = None;
        self.change_element(changed);
    }

    /// Gives opening `index` of the selected timber frame the framing of its type again.
    fn reset_opening_framing(&mut self, index: usize) {
        let Some(e) = self.defined().cloned() else { return };
        let mut shape = e.shape_in_project(&self.modeller.model.grid);
        let Shape::System(s) = &mut shape else { return };
        if let Some(o) = s.openings.get_mut(index).filter(|o| o.framing.is_some()) {
            o.framing = None;
            self.modeller.refusal = None;
            self.change_shape(&e, shape);
        }
    }

    /// Asks for a joint between two prefab units of the selected timber frame: on the stud line
    /// nearest the middle of the longest unit it has now where a joint can be made.
    fn add_break(&mut self) {
        let Some(e) = self.defined().cloned() else { return };
        let Ok(units) = bim_core::system::joined_units(&self.modeller.model, &e) else { return };
        let mut shape = e.shape_in_project(&self.modeller.model.grid);
        let Shape::System(s) = &mut shape else { return };
        let Some(longest) = (0..units.len()).max_by(|a, b| units[*a].total_cmp(&units[*b])) else { return };
        let (from, length) = (units[..longest].iter().sum::<f64>(), units[longest]);
        let bay = s.spacing.x.max(bim_core::LINEAR_TOLERANCE);
        // the stud lines inside that unit, the one nearest its middle first
        let mut lines: Vec<f64> = (1..).map(|k| k as f64 * bay).skip_while(|u| *u <= from + bay / 2.0).take_while(|u| *u < from + length - bay / 2.0).collect();
        lines.sort_by(|a, b| (a - from - length / 2.0).abs().total_cmp(&(b - from - length / 2.0).abs()));
        let fits = |at: f64| {
            let mut tried = s.clone();
            tried.breaks.push(at);
            bim_core::system::units(&tried).is_ok()
        };
        self.modeller.refusal = None;
        match lines.into_iter().find(|at| fits(*at)) {
            Some(at) => {
                s.breaks.push(at);
                self.change_shape(&e, shape);
            }
            None => self.modeller.refusal = Some(bim_core::Refusal::NoUnitJoint),
        }
    }

    /// Takes back joint `index` of those asked for in the selected timber frame.
    fn remove_break(&mut self, index: usize) {
        let Some(e) = self.defined().cloned() else { return };
        let mut shape = e.shape_in_project(&self.modeller.model.grid);
        let Shape::System(s) = &mut shape else { return };
        if index < s.breaks.len() {
            s.breaks.remove(index);
            self.modeller.refusal = None;
            self.change_shape(&e, shape);
        }
    }

    /// Removes opening `index` of the selected wall or timber frame.
    fn remove_opening(&mut self, index: usize) {
        let Some(e) = self.defined().cloned() else { return };
        let mut shape = e.shape_in_project(&self.modeller.model.grid);
        if let Some(openings) = openings_mut(&mut shape).filter(|o| index < o.len()) {
            openings.remove(index);
            self.change_shape(&e, shape);
        }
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

    fn change_element(&mut self, changed: Element) {
        let id = changed.id;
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
            (l.text("Lengte", "Length").to_string(), format!("{:.3} m", (m.end - m.start).length())),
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
            let input = crate::app::common::view_props::said_field(text_input(hint, &shown).on_input(move |t| Message::ElementField(field, t)).size(12).padding([3, 6]), &name, &shown);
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
            crate::app::common::view_props::said_field(text_input(said, &shown).on_input(move |t| Message::ElementField(field, t)).size(12).padding([3, 6]), said, &shown)
        };
        let act = |label: &'static str, change: C| button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(false, s)).on_press(Message::Facts(change));
        let mut rows = column![text(l.text("Eigen eigenschappen", "Own properties")).size(12).color(p.text_secondary)].spacing(5);
        for k in 0..e.facts.len() {
            let off = a11y::named(button(text("×").size(12)).padding([2, 6]).style(move |_, s| p.row_button(s)).on_press(Message::Facts(C::Remove(k))), a11y::Role::Button, l.text("Eigenschap weghalen", "Remove the property"));
            rows = rows.push(row![input(k, true), input(k, false), off].spacing(4).align_y(iced::Alignment::Center));
            // one property for all of a kind
            let name = e.facts[k].0.trim().to_string();
            if !name.is_empty() {
                let on = self.document.asks(e.class(), &name);
                let kind = crate::browser::class_label(e.class(), l).to_lowercase();
                rows = rows.push(iced::widget::checkbox(on).label(l.text("Vragen van alle {kind}", "Ask of all {kind}").replace("{kind}", &kind)).on_toggle(move |on| Message::Facts(C::Ask(name.clone(), on))).size(14).text_size(11));
            }
        }
        rows.push(row![act(l.text("+ Eigenschap", "+ Property"), C::Add), act(l.text("+ Planning", "+ Planning"), C::Planning), act(l.text("+ Kosten", "+ Costs"), C::Costs)].spacing(4).wrap())
    }

    /// See [`Self::definition_rows`]; under them the properties the user gave the element.
    fn element_properties(&self, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        let e = self.defined()?;
        Some(column![self.definition_rows(p, l)?, self.fact_rows(e, p, l)].spacing(10).into())
    }

    /// The Definition section: the selected modelled element's values to type in, and the openings
    /// of a wall or a timber frame.
    fn definition_rows(&self, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        if !self.annotates { return None; }
        // area reinforcement picked: its own properties, not those of its slab
        if let Some(rows) = self.area_rows(p, l) {
            return Some(rows);
        }
        // a whole group picked: its name, whether it is an assembly, and then its mark
        if let Some(group) = crate::groups::GroupsExt::selected_group(self).and_then(|id| self.modeller.model.group(id)) {
            use crate::app::kinds::modeller::explorer::{ExplorerMessage, GroupMessage};
            let id = group.id;
            let typing = |mark: bool, own: &str| match &self.modeller.group_typing {
                Some((of, m, text)) if *of == id && *m == mark => text.clone(),
                _ => own.to_string(),
            };
            let typed = move |mark: bool| move |text: String| Message::Explorer(ExplorerMessage::Group(GroupMessage::Typed { id, mark, text }));
            let done = || Message::Explorer(ExplorerMessage::Group(GroupMessage::Done));
            let line = |label: &'static str, value: String, mark: bool| -> Widget<'static, Message> {
                row![
                    text(label).size(12).color(p.text_secondary).width(Length::FillPortion(2)),
                    container(a11y::node(
                        text_input("", &value).on_input(typed(mark)).on_submit(done()).size(12).padding([2, 6]),
                        a11y::Node::new(a11y::Role::TextField, label).value(value.clone()),
                    ))
                    .width(Length::FillPortion(3)),
                ]
                .spacing(8)
                .align_y(Center)
                .into()
            };
            let mut rows = column![
                line(l.text("Groepsnaam", "Group name"), typing(false, &group.name), false),
                prop_row(p, l.text("Elementen", "Elements").into(), group.members.len().to_string()),
                iced::widget::checkbox(group.assembly)
                    .label(l.text("Samenstel (assembly)", "Assembly"))
                    .on_toggle(move |on| Message::Explorer(ExplorerMessage::Group(GroupMessage::Assembly(id, on))))
                    .size(14)
                    .text_size(12),
            ]
            .spacing(5);
            if group.assembly {
                rows = rows.push(line(l.text("Merk", "Mark"), typing(true, group.mark.as_deref().unwrap_or_default()), true));
            }
            // the point it is moved and turned by, and the parts of the gizmo that stands there
            let moving = self.modeller.transform.as_ref().is_some_and(|t| t.origin == Some(id));
            let at = group.origin.map_or_else(|| l.text("midden van de groep", "middle of the group").to_string(), |o| {
                let mm = |v: f64| format!("{:.0}", v * 1000.0);
                format!("{} · {} · {} mm", mm(o.x), mm(o.y), mm(o.z))
            });
            rows = rows.push(prop_row(p, l.text("Nulpunt (x · y · z)", "Origin (x · y · z)").into(), at));
            let act = |word: &'static str, message: Option<GroupMessage>| {
                a11y::named(button(text(word).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press_maybe(message.map(|m| Message::Explorer(ExplorerMessage::Group(m)))), a11y::Role::Button, word)
            };
            rows = rows.push(act(if moving { l.text("Klik het nieuwe nulpunt · stoppen", "Click the new origin · stop") } else { l.text("Nulpunt verplaatsen", "Move the origin") }, Some(GroupMessage::MoveOrigin(id))));
            if group.origin.is_some() {
                rows = rows.push(act(l.text("Nulpunt naar het midden", "Origin to the middle"), Some(GroupMessage::ResetOrigin(id))));
            }
            {
                use crate::app::kinds::modeller::gizmo::GizmoSwitch;
                let parts = self.gizmo_parts;
                for switch in std::iter::once(GizmoSwitch::Shown).chain(GizmoSwitch::PARTS.into_iter().filter(|_| parts.shown)) {
                    rows = rows.push(iced::widget::checkbox(parts.has(switch)).label(switch.label(l)).on_toggle(move |_| Message::ToggleGizmo(switch)).size(14).text_size(12));
                }
            }
            // its drawing: a plan and two sections of it alone, with their dimensions, on a sheet
            let word = if group.assembly { l.text("Samensteltekening", "Assembly drawing") } else { l.text("Groepstekening", "Group drawing") };
            rows = rows.push(a11y::named(button(text(word).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::ElementDrawing(l)), a11y::Role::Button, word));
            return Some(rows.into());
        }
        if self.defined().is_none() {
            // several loose bars: what they are for, all of them at once
            if let Some(sort) = self.bar_sort_row(p, l) { return Some(column![sort].into()); }
            if self.selected_modelled().len() > 1 {
                let mut rows: Vec<Widget<'static, Message>> = self.flip_row(p, l).into_iter().collect();
                rows.extend(self.grades_row(p, l));
                rows.extend(self.flow_row(p, l));
                rows.extend(self.pile_switches(&self.selected_modelled(), l));
                rows.extend(self.mark_sheets_row(p, l));
                return (!rows.is_empty()).then(|| iced::widget::Column::with_children(rows).spacing(5).into());
            }
            let source = self.source_gripped()?;
            let Shape::Linear(axis) = source.shape else { return None };
            let edit = l.text("Sweep bewerken", "Edit sweep");
            let label = l.text("Lengte (mm)", "Length (mm)");
            let length = axis.start.distance(axis.end);
            return Some(column![
                a11y::named(button(text(edit).size(12)).on_press(Message::EditMode), a11y::Role::Button, edit),
                prop_row(p, label.into(), shown_mm(&format!("{length:.4}"))),
                prop_row(p, l.text("Profiel", "Profile").into(), axis.profile.name()),
            ].spacing(5).into());
        }
        let e = self.defined()?;
        let shape = e.shape_in_project(&self.modeller.model.grid);
        let field = |label: &str, f: ElementField| field_row(p, label, self.element_field_text(e, f), f);
        use ElementField as F;
        let mut rows = column![field(l.text("Naam", "Name"), F::Name)].spacing(5);
        if let Some(bim_core::studio::StudioDesign::Assembly { frame_id,parts,.. }) = e.studio.as_deref() {
            let editor=if frame_id.is_some() {"Open Frame Studio"} else {"Open Stair Studio"};
            rows=rows.push(prop_row(p,l.text("Bewerken (Tab)","Edit (Tab)").into(),editor.to_owned()))
                .push(prop_row(p,l.text("Onderdelen","Parts").into(),parts.len().to_string()));
            for (f,name) in [(F::Base,l.text("Basis (m)","Base (m)")),(F::Turn,l.text("Draaiing (°)","Turn (°)"))] {
                if value(&shape,f).is_some() { rows=rows.push(field(name,f)); }
            }
            return Some(rows.into());
        }
        // what is cast into another element: what it is, its sizes, and the element that holds it
        if let (Some(cast), Shape::Point(point)) = (&e.cast_in, &shape) {
            let dutch = l == openaec_ui::Language::Dutch;
            let host = self.modeller.model.get(cast.host).map_or_else(|| "-".to_string(), |h| h.name.clone());
            if cast.kind.recess() {
                rows = rows.push(prop_row(p, l.text("Soort", "Kind").into(), cast.kind.name(dutch).to_string()));
                for (f, name) in crate::recesses::rows(cast.kind, l) {
                    rows = rows.push(field(name, f));
                }
                rows = rows.push(prop_row(p, l.text("Sparing in", "Recess in").into(), host));
                return Some(rows.into());
            }
            rows = rows
                .push(prop_row(p, l.text("Soort", "Kind").into(), cast.kind.name(dutch).to_string()))
                .push(prop_row(p, l.text("Aanduiding", "Designation").into(), cast.kind.designation(point.size)))
                .push(field(if cast.kind.round() { l.text("Diameter (m)", "Diameter (m)") } else { l.text("Breedte (m)", "Width (m)") }, F::Width));
            if !cast.kind.round() {
                rows = rows.push(field(l.text("Diepte (m)", "Depth (m)"), F::Depth));
            }
            // a sleeve is as long as its host is thick
            rows = if cast.kind.through() { rows.push(prop_row(p, l.text("Lengte (mm)", "Length (mm)").into(), shown_mm(&self.element_field_text(e, F::Height)))) } else { rows.push(field(l.text("Lengte (m)", "Length (m)"), F::Height)) };
            rows = rows.push(prop_row(p, l.text("Ingestort in", "Cast into").into(), host));
            return Some(rows.into());
        }
        if e.void_form().is_some() {
            return Some(self.void_rows(e, rows, p, l).into());
        }
        rows = self.frame_void_row(e, rows, p, l);
        rows = self.host_void_rows(e, rows, p, l);
        if let Some(sort) = self.bar_sort_row(p, l) { rows = rows.push(sort); }
        if let Shape::Linear(axis) = &shape {
            if axis.role.is_service() {
                rows=rows.push(field(l.text("Lengte (m)","Length (m)"), F::AxisLength))
                    .push(prop_row(p,l.text("Profiel","Section").into(),axis.profile.name()));
            }
            if axis.role.is_member() {
                let edit = if self.modeller.edit.is_some() { l.text("Sweep afronden", "Finish sweep") } else { l.text("Sweep bewerken", "Edit sweep") };
                rows = rows.push(a11y::named(button(text(edit).size(12)).on_press(Message::EditMode), a11y::Role::Button, edit))
                    .push(field(l.text("Lengte (m)", "Length (m)"), F::AxisLength))
                    .push(prop_row(p, l.text("Profiel", "Profile").into(), axis.profile.name()));
                if let Some(flip) = self.flip_row(p, l) { rows = rows.push(flip); }
            }
        }
        // a drawing of this element alone, on a sheet of its own
        if crate::app::drawings::element_drawing::frame(&shape).is_some() {
            let word = if e.reinforcement.is_some() || e.plate_bars().is_some() { l.text("Wapeningstekening", "Reinforcement drawing") } else { l.text("Elementtekening", "Element drawing") };
            rows = rows.push(button(text(word).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::ElementDrawing(l)));
        }
        if let Some(number) = e.pile_number() {
            rows = rows.push(text(format!("{} {number:02}", l.text("Paalnummer", "Pile number"))).size(12))
                .push(field(l.text("Paalmerk", "Pile mark"), F::PileMark));
        }
        if let Some(pile) = self.pile_rows(e, p, l).or_else(|| self.zone_rows(e, p, l)) {
            rows = rows.push(pile);
        }
        rows = rows.extend(self.pile_switches(&[e.id], l));
        let has = |f: F| value(&shape, f).is_some();
        let fields: [(F, &str); 15] = [
            (F::Height, l.text("Hoogte (m)", "Height (m)")),
            (F::Risers, l.text("Aantal optreden", "Risers")),
            (F::Winders, l.text("Treden per bocht", "Winders per turn")),
            (F::Thickness, l.text("Dikte (m)", "Thickness (m)")),
            (F::Base, l.text("Basis (m)", "Base (m)")),
            (F::Width, l.text("Breedte (m)", "Width (m)")),
            (F::Depth, l.text("Diepte (m)", "Depth (m)")),
            (F::Diameter, l.text("Diameter (m)", "Diameter (m)")),
            (F::Turn, l.text("Draaiing (°)", "Turn (°)")),
            (F::Slope, l.text("Helling (°)", "Slope (°)")),
            (F::Eave, l.text("Dakvoet (rand nr.)", "Eave (edge no.)")),
            (F::Fall, l.text("Afschot (1:n)", "Fall (1:n)")),
            (F::Invert, l.text("Binnenonderkant begin (m)", "Invert at start (m)")),
            (F::SpacingAlong, l.text("Raster langs (m)", "Spacing along (m)")),
            (F::SpacingUp, l.text("Raster omhoog (m)", "Spacing up (m)")),
        ];
        let system_type = match &shape {
            Shape::System(bim_core::SystemDef { system_type: Some(t), .. }) => Some(t),
            _ => None,
        };
        if let Some(t) = system_type {
            // a frame made in prefab units: their lengths, its frame as long as its corners make it
            let asked = matches!(&e.shape, Shape::System(s) if !s.breaks.is_empty());
            if t.framing.is_some_and(|f| f.unit.is_some()) || asked {
                if let Ok(units) = bim_core::system::joined_units(&self.modeller.model, e) {
                    let lengths: Vec<String> = units.iter().map(|u| bim_library::millimetres(*u, crate::app::kinds::library::explorer_tab::lang(l))).collect();
                    rows = rows.push(prop_row(p, l.text("Prefab-elementen", "Prefab units").to_string(), lengths.join(" + ")));
                }
            }
            // where it meets another frame in a corner: which of the two runs through
            let ends = [l.text("Hoek bij begin", "Corner at start"), l.text("Hoek bij eind", "Corner at end")];
            for (meeting, end) in bim_core::system::corners(&self.modeller.model, e).into_iter().zip(ends) {
                let Some(meeting) = meeting else { continue };
                let role = if meeting.through { l.text("Loopt door", "Runs through") } else { l.text("Stopt tegen de andere", "Stops against the other") };
                rows = rows.push(prop_row(p, end.to_string(), role.to_string()));
            }
            // where it stands against the side of another frame, and how many stand against its own
            let tees = bim_core::system::tees(&self.modeller.model, e);
            let ends = [l.text("T-aansluiting bij begin", "T junction at start"), l.text("T-aansluiting bij eind", "T junction at end")];
            for (_, end) in tees.ends.into_iter().zip(ends).filter(|(with, _)| with.is_some()) {
                rows = rows.push(prop_row(p, end.to_string(), l.text("Staat tegen de andere", "Stands against the other").to_string()));
            }
            if !tees.sides.is_empty() {
                rows = rows.push(prop_row(p, l.text("Wanden ertegenaan", "Frames against it").to_string(), tees.sides.len().to_string()));
            }
        }
        // a floor of slabs lies: what is a wall's height is how far its slabs span, and its base is
        // where its top is
        let lies = matches!(&shape, Shape::System(s) if s.lies());
        let fields = fields.map(|(f, label)| match f {
            F::Height if lies => (f, l.text("Overspanning (m)", "Span (m)")),
            F::Base if lies => (f, l.text("Bovenkant (m)", "Top (m)")),
            _ => (f, label),
        });
        for (f, label) in fields.into_iter().filter(|(f, _)| has(*f) && !(e.surface.is_some() && matches!(f, F::Slope | F::Eave))) {
            // what the type gives is shown, not typed (the selector at the top names the type)
            let fixed = match f {
                // a top that reaches a level gives the height
                F::Height => e.top.is_some(),
                _ => crate::type_select::type_defined(e, f),
            };
            rows = if fixed { rows.push(given_row(p, label, self.element_field_text(e, f))) } else { rows.push(field(label, f)) };
        }
        if let Some(falls) = crate::falls::FallsExt::fall_rows(self, e, p, l) {
            rows = rows.push(falls);
        }
        if let Some(pit) = crate::excavation::ExcavationExt::dig_rows(self, e, p, l) {
            rows = rows.push(pit);
        }
        if let Some(dormers) = crate::dormers::DormersExt::dormer_rows(self, e, p, l) {
            rows = rows.push(dormers);
        }
        if let Some(ties) = crate::ties::TiesExt::tie_rows(self, e, p, l) {
            rows = rows.push(ties);
        }
        if let Some(paint) = crate::paint::PaintExt::paint_rows(self, e, p, l) {
            rows = rows.push(paint);
        }
        if let Some(mass) = crate::massing::MassingExt::mass_rows(self, e, p, l) {
            rows = rows.push(mass);
        }
        // a door, a window or an opening: into another wall
        if crate::openings::OpeningsExt::walled_opening(self).is_some() {
            let (label, on) = if self.modeller.rehosting.is_some() { (l.text("Klik op de wand", "Click the wall"), true) } else { (l.text("Naar andere wand", "To another wall"), false) };
            rows = rows.push(a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.ribbon_button(on, s)).on_press(Message::PickWall), a11y::Role::Button, label));
        }
        // a wall: up to the roof or floor above it, or let go of it
        if matches!(&shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. })) {
            let press = |label: &'static str, message: Message| a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(message), a11y::Role::Button, label);
            match e.under.and_then(|id| self.modeller.model.get(id)) {
                Some(above) => {
                    rows = rows
                        .push(prop_row(p, l.text("Bovenkant tot onder", "Top up to the underside of").to_string(), above.name.clone()))
                        .push(press(l.text("Bovenkant losmaken", "Let go of the top"), Message::AttachTop(false)));
                }
                None if self.modeller.model.slab_above(e).is_some() => {
                    rows = rows.push(press(l.text("Bovenkant tot dak of vloer erboven", "Top up to the roof or floor above"), Message::AttachTop(true)));
                }
                None => {}
            }
        }
        // and down to the floor or roof it stands on
        if matches!(&shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. })) {
            let press = |label: &'static str, message: Message| a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(message), a11y::Role::Button, label);
            match e.on.and_then(|id| self.modeller.model.get(id)) {
                Some(below) => {
                    rows = rows
                        .push(prop_row(p, l.text("Onderkant op", "Foot on").to_string(), below.name.clone()))
                        .push(press(l.text("Onderkant losmaken", "Let go of the foot"), Message::AttachBase(false)));
                }
                None if self.modeller.model.slab_below(e).is_some() => {
                    rows = rows.push(press(l.text("Onderkant op vloer of dak eronder", "Foot on the floor or roof below"), Message::AttachBase(true)));
                }
                None => {}
            }
        }
        // a slab is a floor, a roof or a ceiling: the same element, to change into another
        if let Shape::Planar(PlanarDef { form: PlanarForm::Slab { role, .. }, .. }) = &shape {
            let mut kinds = iced::widget::Row::new().spacing(4);
            for (of, name) in [(bim_core::SlabRole::Floor, l.text("Vloer", "Floor")), (bim_core::SlabRole::Roof, l.text("Dak", "Roof")), (bim_core::SlabRole::Ceiling, l.text("Plafond", "Ceiling"))] {
                let on = *role == of;
                let choice = button(text(name).size(12)).padding([3, 10])
                    .style(move |_, st| p.ribbon_button(on, st))
                    .on_press(Message::SlabRole(of));
                kinds = kinds.push(a11y::named(choice, a11y::Role::Button, name));
            }
            rows = rows.push(prop_row(p, l.text("Soort", "Kind").to_string(), String::new())).push(kinds);
        }
        // a member: its strength class, its ends and its length
        let kind = e.linear_kind();
        if kind.is_some_and(bim_core::LinearKind::takes_grade) {
            rows = rows.push(field(l.text("Sterkteklasse", "Grade"), F::Grade));
        }
        // a member's reinforcement: given and taken away, its sizes, and what it weighs
        if kind.is_some_and(bim_core::LinearKind::may_carry_reinforcement) {
            let label = if e.reinforcement.is_some() { l.text("Wapening verwijderen", "Remove reinforcement") } else { l.text("Wapening", "Reinforcement") };
            rows = rows.push(a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::Reinforce(e.reinforcement.is_none())), a11y::Role::Button, label));
            if let (Some(r), Some(Ok(bars))) = (&e.reinforcement, bars_of(&self.modeller.model, e)) {
                let weight: f64 = bars.iter().map(|b| b.weight()).sum();
                rows = rows
                    .push(prop_row(p, l.text("Wapening", "Reinforcement").to_string(), format!("{} · {weight:.0} kg", bars_text(r))))
                    .push(field(l.text("Dekking (m)", "Cover (m)"), F::Cover));
                let hoops = bars.iter().any(|b| matches!(b.shape, bim_core::reinforcement::BarShape::Hoop(_)));
                if e.linear_kind() == Some(bim_core::LinearKind::Column) && !hoops {
                    let label = l.text("Poerkorf", "Pile cap basket");
                    rows = rows.push(a11y::node(iced::widget::checkbox(r.basket).label(label).on_toggle(Message::Basket).size(14).text_size(12), a11y::Node::new(a11y::Role::CheckBox, label).checked(r.basket)));
                }
                rows = if r.basket {
                    rows.push(field(l.text("Staven onder, langs", "Bottom bars, along"), F::BottomBars))
                        .push(field(l.text("Diameter onder, langs (m)", "Bottom diameter, along (m)"), F::BottomBar))
                        .push(field(l.text("Staven onder, dwars", "Bottom bars, across"), F::SideBars))
                        .push(field(l.text("Diameter onder, dwars (m)", "Bottom diameter, across (m)"), F::SideBar))
                        .push(field(l.text("Staven boven, elke richting", "Top bars, each way"), F::TopBars))
                        .push(field(l.text("Diameter boven (m)", "Top diameter (m)"), F::TopBar))
                } else if bars.iter().any(|b| matches!(b.shape, bim_core::reinforcement::BarShape::Hoop(_))) {
                    rows.push(field(l.text("Staven rondom", "Bars all round"), F::BottomBars))
                        .push(field(l.text("Diameter staven (m)", "Bar diameter (m)"), F::BottomBar))
                } else {
                    let rows = rows
                        .push(field(l.text("Staven boven", "Top bars"), F::TopBars))
                        .push(field(l.text("Diameter boven (m)", "Top diameter (m)"), F::TopBar))
                        .push(field(l.text("Staven onder", "Bottom bars"), F::BottomBars))
                        .push(field(l.text("Diameter onder (m)", "Bottom diameter (m)"), F::BottomBar))
                        .push(field(l.text("Flankstaven per zijde", "Bars up each side"), F::SideBars));
                    if r.side.count > 0 { rows.push(field(l.text("Diameter flank (m)", "Side diameter (m)"), F::SideBar)) } else { rows }
                };
                rows = rows
                    .push(field(l.text("Beugel (m)", "Stirrup (m)"), F::Stirrup))
                    .push(field(l.text("Beugelafstand (m)", "Stirrup spacing (m)"), F::StirrupSpacing));
                if bars.iter().any(|b| b.kind == bim_core::reinforcement::BarKind::Lying) {
                    rows = rows.push(field(l.text("Hoekstaven (m)", "Corner bars (m)"), F::CornerBar));
                }
                rows = rows.push(self.extra_rows(e, p, l));
                if !r.basket {
                    use crate::app::kinds::modeller::rebar::MemberExtra;
                    let add = |label: &'static str, what| a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::ExtraAdd(what)), a11y::Role::Button, label);
                    rows = rows
                        .push(add(l.text("Dichtere beugels aan beide einden", "Closer stirrups at both ends"), MemberExtra::EndStirrups))
                        .push(add(l.text("Bijleg onder over de lengte", "Extra bars below along it"), MemberExtra::Below))
                        .push(add(l.text("Bijleg boven aan beide einden", "Extra bars on top at both ends"), MemberExtra::EndTops));
                }
                if !self.slab_ties().is_empty() {
                    let label = l.text("Koppelhaarspelden naar de vloer", "Hairpins into the slab");
                    rows = rows.push(a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::TieToSlab), a11y::Role::Button, label));
                }
                if let Some(row) = self.reinforce_type_row(e, p, l) {
                    rows = rows.push(row);
                }
            }
        }
        if let Shape::Planar(PlanarDef { form: PlanarForm::Stair { height, risers, shape, .. }, .. }) = &shape {
            rows = rows.push(crate::dutch_stair::DutchStairExt::dutch_stair_rows(self, *height, *risers, shape, p, l));
        }
        // a slab's or a wall's nets: given and taken away, their sizes, and what they weigh
        if matches!(&shape, Shape::Planar(_)) {
            rows = rows.push(field(l.text("Sterkteklasse", "Grade"), F::Grade)).push(self.cover_rows(e, p, l)).push(crate::dutch_cover::DutchCoverExt::dutch_cover_rows(self, e, p, l));
            let label = match (e.nets.is_some(), e.bar_areas.is_empty()) {
                (true, true) => l.text("Wapening verwijderen", "Remove reinforcement"),
                (true, false) => l.text("Basisnet verwijderen", "Remove base net"),
                (false, true) => l.text("Wapening", "Reinforcement"),
                (false, false) => l.text("Basisnet", "Base net"),
            };
            rows = rows.push(a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::Reinforce(e.nets.is_none())), a11y::Role::Button, label));
            rows = rows.push(self.area_list(e, p, l));
            if let (Some(n), Some(Ok(bars))) = (&e.nets, bars_of(&self.modeller.model, e)) {
                let weight: f64 = bars.iter().map(|b| b.weight()).sum();
                let holed = wall_of(e).is_some() && !self.modeller.model.openings_of(e.id).is_empty();
                let press = |label: String, message: Message| a11y::named(button(text(label.clone()).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(message), a11y::Role::Button, label);
                let equal = self.equal_walls(e).len();
                if equal > 0 {
                    rows = rows.push(press(format!("{} {equal} {}", l.text("Zelfde wapening op", "Same reinforcement on"), if equal == 1 { l.text("gelijke wand", "equal wall") } else { l.text("gelijke wanden", "equal walls") }), Message::ReinforceEqual));
                }
                if let Some(row) = self.reinforce_type_row(e, p, l) {
                    rows = rows.push(row);
                }
                if holed {
                    let on = n.cages.is_some();
                    let label = l.text("Korven rond openingen", "Cages round openings");
                    rows = rows.push(a11y::node(iced::widget::checkbox(on).label(label).on_toggle(Message::Cages).size(14).text_size(12), a11y::Node::new(a11y::Role::CheckBox, label).checked(on)));
                    if on {
                        rows = rows
                            .push(prop_row(p, l.text("Wapening", "Reinforcement").to_string(), format!("{} · {weight:.0} kg", nets_text(n, true, "", ""))));
                        for size in bim_core::reinforcement::CageSize::ALL {
                            let (nl, en) = size.names();
                            rows = rows.push(field(l.text(nl, en), F::Cage(*size)));
                        }
                    }
                }
                if !(holed && n.cages.is_some()) {
                // the nets of a wall lie on its left and its right, as its covers do
                let wall = matches!(&e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }));
                let [low, high, low_bar, low_spacing, high_bar, high_spacing] = if wall {
                    [l.text("links", "left"), l.text("rechts", "right"), l.text("Net links Ø (m)", "Left net Ø (m)"), l.text("Net links h.o.h. (m)", "Left net spacing (m)"), l.text("Net rechts Ø (m)", "Right net Ø (m)"), l.text("Net rechts h.o.h. (m)", "Right net spacing (m)")]
                } else {
                    [l.text("onder", "bottom"), l.text("boven", "top"), l.text("Ondernet Ø (m)", "Bottom net Ø (m)"), l.text("Ondernet h.o.h. (m)", "Bottom net spacing (m)"), l.text("Bovennet Ø (m)", "Top net Ø (m)"), l.text("Bovennet h.o.h. (m)", "Top net spacing (m)")]
                };
                rows = rows
                    .push(prop_row(p, l.text("Wapening", "Reinforcement").to_string(), format!("{} · {weight:.0} kg", nets_text(n, false, low, high))))
                    .push(field(low_bar, F::BottomBar))
                    .push(field(low_spacing, F::BottomSpacing))
                    .push(field(high_bar, F::TopBar))
                    .push(field(high_spacing, F::TopSpacing))
                    .push(self.wall_bar_buttons(e, p, l))
                    .push(self.extra_rows(e, p, l));
                }
            }
        }
        for (label, value) in self.member_rows(e, l) {
            rows = rows.push(prop_row(p, label, value));
        }
        // between levels: the level it stands on and the one its top reaches
        rows = rows.push(self.base_level_row(e, p, l));
        rows = rows.push(self.top_rows(e, p, l));
        // a wall: how it is joined to the walls it meets
        rows = rows.push(self.wall_joint_rows(e, p, l));
        // a join: its kind to choose, and an end plate's sizes
        if let Shape::Connection(ConnectionDef { kind: ConnectionKind::Joint(j), .. }) = &shape {
            let Shape::Connection(c) = &shape else { return None };
            rows = rows.push(self.connector_rows(p, l, c, *j));
        }
        if let Shape::Connection(c) = &shape {
            if !matches!(c.kind, ConnectionKind::Cut | ConnectionKind::Joint(_)) {
                let choice = |label: &str, kind: ConnectionKind| {
                    let on = std::mem::discriminant(&c.kind) == std::mem::discriminant(&kind);
                    a11y::named(button(text(label.to_string()).size(12))
                        .padding([3, 10])
                        .style(move |_, s| if on { p.primary_button(s) } else { p.row_button(s) })
                        .on_press(Message::JoinKind(kind)),a11y::Role::Button,label)
                };
                let name = |id: bim_core::ElementId| self.modeller.model.get(id).map_or_else(String::new, |e| e.name.clone());
                let systems = [c.primary, c.secondary].iter().any(|id| self.modeller.model.get(*id).is_some_and(|e| e.base() == bim_core::BaseKind::System));
                let planars = c.members().all(|id| self.modeller.model.get(id).is_some_and(|e| e.base() == bim_core::BaseKind::Planar));
                let linear=self.modeller.model.get(c.primary).and_then(|e|e.linear_kind());
                if linear.is_some() {
                    // (a cap has its one run as both its members)
                    let members = if c.primary == c.secondary { 1 } else { usize::MAX };
                    for (i,id) in c.members().enumerate().take(members) {
                        rows=rows.push(prop_row(p, if i==0 {l.text("Hoofdelement","Primary").to_string()} else {format!("{} {i}",l.text("Aansluiting","Branch"))}, name(id)));
                    }
                }
                let walls = c.members().all(|id| self.modeller.model.get(id).is_some_and(|e| e.shape.is_wall()));
                rows = if planars && !c.others.is_empty() {
                    // three or more walls at one point: one runs through, or all are mitred
                    let rows = rows.push(row![choice(l.text("Eén loopt door", "One runs through"), ConnectionKind::Butt), choice(l.text("Alles verstek", "All mitred"), ConnectionKind::Mitre)].spacing(6));
                    if c.kind == ConnectionKind::Butt {
                        c.members().fold(rows, |rows, id| {
                            if id == c.primary {
                                rows.push(prop_row(p, l.text("Loopt door", "Runs through").to_string(), name(id)))
                            } else {
                                let go = a11y::named(button(text(l.text("Laten doorlopen", "Let it run through")).size(11)).padding([2, 8]).style(move |_, s| p.row_button(s)).on_press(Message::JoinThrough(id)), a11y::Role::Button, l.text("Laten doorlopen", "Let it run through"));
                                rows.push(row![text(name(id)).size(12).width(Length::Fill), go].align_y(Center))
                            }
                        })
                    } else {
                        rows
                    }
                } else if planars {
                    // planar elements meeting along a line: how their edges are finished
                    let finish = |label: &str, f: bim_core::EdgeFinish| {
                        let on = c.kind != ConnectionKind::Apart && c.finish() == f;
                        button(text(label.to_string()).size(12))
                            .padding([3, 10])
                            .style(move |_, s| if on { p.primary_button(s) } else { p.row_button(s) })
                            .on_press(Message::JoinFinish(f))
                    };
                    let lap = walls.then(|| finish(l.text("Liplas", "Half lap"), bim_core::EdgeFinish::Lap));
                    let rows = rows
                        .push(text(l.text("Randafwerking", "Edge finish")).size(12).color(p.text_secondary))
                        .push(
                            row![
                                finish(l.text("Haaks", "Square"), bim_core::EdgeFinish::Square),
                                finish(l.text("Verstek", "Mitre"), bim_core::EdgeFinish::Mitre),
                                finish(l.text("Afgeschuind", "Bevel"), bim_core::EdgeFinish::Bevel),
                            ]
                            .push(lap)
                            .push(choice(l.text("Los", "Apart"), ConnectionKind::Apart))
                            .spacing(6)
                            .wrap(),
                        )
                        .push(self.join_type_picker(p, l, c));
                    let joined = c.kind != ConnectionKind::Apart;
                    let rows = if joined && c.finish() == bim_core::EdgeFinish::Bevel { rows.push(field(l.text("Afschuinafstand (m)", "Bevel distance (m)"), F::Bevel)) } else { rows };
                    // square: one runs through, the other stops at its face
                    if joined && c.finish() == bim_core::EdgeFinish::Square && c.others.is_empty() {
                        let turn = a11y::named(button(text(l.text("Andere loopt door", "Other runs through")).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::SwapJoin), a11y::Role::Button, l.text("Andere loopt door", "Other runs through"));
                        rows.push(prop_row(p, l.text("Loopt door", "Runs through").to_string(), name(c.primary))).push(prop_row(p, l.text("Stopt ertegen", "Stops against it").to_string(), name(c.secondary))).push(turn)
                    } else {
                        rows
                    }
                } else if systems {
                    // two building systems: joined butt (the first runs through a corner) or apart
                    let turn = a11y::named(button(text(l.text("Andere loopt door", "Other runs through")).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::SwapJoin), a11y::Role::Button, l.text("Andere loopt door", "Other runs through"));
                    let rows = rows.push(row![choice(l.text("Stomp", "Butt"), ConnectionKind::Butt), choice(l.text("Los", "Apart"), ConnectionKind::Apart)].spacing(6));
                    if c.kind == ConnectionKind::Butt {
                        rows.push(prop_row(p, l.text("Loopt door", "Runs through").to_string(), name(c.primary))).push(prop_row(p, l.text("Stopt ertegen", "Stops against it").to_string(), name(c.secondary))).push(turn)
                    } else {
                        rows
                    }
                } else if matches!(c.kind, ConnectionKind::Cap(_)) {
                    rows.push(self.join_type_picker(p, l, c)).push(field(l.text("Lengte (m)", "Fitting length (m)"), F::FittingLength))
                } else if let Some(base)=linear.filter(|k|k.is_service()) {
                    let role=base.service_role();
                    let tee = ConnectionKind::Tee(bim_core::join::Tee::of(role));
                    let tee = self.fitting_of_type(&ConnectionDef { kind: tee, ..c.clone() }).unwrap_or(tee);
                    let mut options=row![choice(if c.others.is_empty() { l.text("T-stuk","Tee") } else { l.text("Kruisstuk","Cross") }, tee)].spacing(4);
                    if c.others.is_empty() {
                        // a bend as the type of the runs has it
                        let bend = ConnectionKind::Bend(bim_core::join::Bend::of(role));
                        let bend = self.fitting_of_type(&ConnectionDef { kind: bend, ..c.clone() }).unwrap_or(bend);
                        options=options.push(choice(l.text("Bocht","Bend"),bend))
                            .push(choice(l.text("Verloop","Transition"),ConnectionKind::Transition(bim_core::join::Transition::of(role))));
                    }
                    rows=rows.push(options).push(self.join_type_picker(p,l,c));
                    match c.kind {
                        ConnectionKind::Bend(bend)=>{
                            use bim_core::join::BendMake;
                            let makes=BendMake::ALL.iter().fold(row![].spacing(4),|makes,make|{
                                let label=match make {
                                    BendMake::Smooth=>l.text("Vloeiend","Smooth"),
                                    BendMake::Segments=>l.text("Segmenten","Segments"),
                                    BendMake::Mitre=>l.text("Verstek","Mitre"),
                                };
                                let on=bend.make==*make;
                                makes.push(a11y::named(button(text(label).size(12)).padding([3,10])
                                    .style(move |_,s| if on {p.primary_button(s)} else {p.row_button(s)})
                                    .on_press(Message::JoinKind(ConnectionKind::Bend(bim_core::join::Bend{make:*make,..bend}))),a11y::Role::Button,label))
                            });
                            rows.push(makes).push(field(l.text("Radiusfactor","Radius factor"),F::BendFactor))
                        }
                        ConnectionKind::Transition(made) if made.offset.is_some()=>{
                            use bim_core::join::{Offset,Transition};
                            let makes=Offset::ALL.iter().fold(row![].spacing(4),|makes,make|{
                                let label=match make {
                                    Offset::Straight=>l.text("Recht","Straight"),
                                    Offset::Round=>l.text("Vloeiend","Smooth"),
                                };
                                let on=made.offset==Some(*make);
                                makes.push(a11y::named(button(text(label).size(12)).padding([3,10])
                                    .style(move |_,s| if on {p.primary_button(s)} else {p.row_button(s)})
                                    .on_press(Message::JoinKind(ConnectionKind::Transition(Transition{offset:Some(*make),..made}))),a11y::Role::Button,label))
                            });
                            rows.push(makes).push(field(l.text("Lengte (m)","Fitting length (m)"),F::FittingLength))
                        }
                        ConnectionKind::Tee(made)=>{
                            use bim_core::join::{Tee,TeeMake};
                            let button_of=|label:&'static str,on:bool,to:Tee|a11y::named(button(text(label).size(12)).padding([3,10])
                                .style(move |_,s| if on {p.primary_button(s)} else {p.row_button(s)})
                                .on_press(Message::JoinKind(ConnectionKind::Tee(to))),a11y::Role::Button,label);
                            for makes in TeeMake::ALL.chunks(3) {
                                rows=rows.push(makes.iter().fold(row![].spacing(4),|line,make|{
                                    let label=match make {
                                        TeeMake::Straight=>l.text("Recht","Straight"),
                                        TeeMake::Saddle=>l.text("Zadel","Saddle"),
                                        TeeMake::Shoe=>l.text("Schoen","Shoe"),
                                        TeeMake::Cone=>l.text("Conisch","Conical"),
                                        TeeMake::Wye=>l.text("Y 45°","Wye 45°"),
                                    };
                                    line.push(button_of(label,made.make==*make,Tee{make:*make,..made}))
                                }));
                            }
                            // which way along the run it leans
                            if made.make.leans() {
                                rows=rows.push(button_of(l.text("Andere kant op","The other way"),made.turned,Tee{turned:!made.turned,..made}));
                            }
                            rows.push(field(l.text("Lengte (m)","Fitting length (m)"),F::FittingLength))
                        }
                        ConnectionKind::Transition(_)=>rows.push(field(l.text("Lengte (m)","Fitting length (m)"),F::FittingLength)),
                        _=>rows
                    }
                } else {
                    let library = l.text("Kies uit de catalogus…", "Pick from the catalogue…");
                    rows = rows.push(a11y::named(button(text(library).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::Connector(crate::app::kinds::modeller::connectors::ConnectorMessage::Open(true))), a11y::Role::Button, library));
                    rows=rows.push(row![choice(l.text("Kopplaat","End plate"),ConnectionKind::EndPlate(bim_core::join::EndPlate::default())),
                        choice(l.text("Lip","Fin plate"),ConnectionKind::FinPlate(bim_core::join::FinPlate::default()))].spacing(4))
                        .push(row![choice(l.text("Stomp","Butt"),ConnectionKind::Butt),choice(l.text("Stomp op profiel","Butt to profile"),ConnectionKind::ButtToProfile)].spacing(4))
                        .push(self.join_type_picker(p,l,c));
                    if c.others.is_empty() {
                        rows.push(row![choice(l.text("Verstek","Mitre"),ConnectionKind::Mitre),
                            choice(l.text("Stuik","Splice"),ConnectionKind::Splice(bim_core::join::EndPlate::default())),
                            choice(l.text("Voetplaat","Base plate"),ConnectionKind::BasePlate(bim_core::join::BasePlate::default()))].spacing(4))
                    } else {rows}
                };
            }
            if let Some(row) = self.join_alike_row(c, p, l) {
                rows = rows.push(row);
            }
            // walls may be kept apart by a joint, as prefab elements are
            if matches!(c.kind, ConnectionKind::Butt | ConnectionKind::Mitre) && c.members().all(|id| self.modeller.model.get(id).is_some_and(|e| e.shape.is_wall())) {
                let set = |label: &'static str, on: bool, message: Message| {
                    a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| if on { p.primary_button(s) } else { p.row_button(s) }).on_press(message), a11y::Role::Button, label)
                };
                let gap = c.line.gap;
                rows = rows.push(text(l.text("Voeg", "Joint gap")).size(12).color(p.text_secondary)).push(
                    row![
                        set(l.text("Geen voeg", "No gap"), gap.is_none(), Message::JoinGap(None)),
                        set(l.text("Prefab, 10 mm", "Prefab, 10 mm"), gap == Some(0.01), Message::JoinGap(Some(0.01))),
                    ]
                    .spacing(6),
                );
                if gap.is_some() {
                    rows = rows.push(field(l.text("Voegbreedte (m)", "Gap width (m)"), F::JoinGap));
                    rows = rows.push(row![set(l.text("Gevuld", "Filled"), !c.line.open, Message::JoinFilled(true)), set(l.text("Open", "Left open"), c.line.open, Message::JoinFilled(false))].spacing(6));
                    if c.finish() == bim_core::EdgeFinish::Square {
                        rows = rows.push(text(l.text("Eind van de wand die stopt", "End of the wall that stops")).size(12).color(p.text_secondary)).push(
                            row![
                                set(l.text("Evenwijdig aan de andere", "Parallel to the other"), !c.line.square_end, Message::JoinSquareEnd(false)),
                                set(l.text("Haaks op zichzelf", "Square to itself"), c.line.square_end, Message::JoinSquareEnd(true)),
                            ]
                            .spacing(6)
                            .wrap(),
                        );
                    }
                }
            }
            // what it is to the analysis model
            if let Some(fixity) = c.fixity() {
                let word = match fixity {
                    bim_core::Fixity::Pinned => l.text("Scharnierend", "Pinned"),
                    bim_core::Fixity::Rigid => l.text("Momentvast", "Rigid"),
                    bim_core::Fixity::SemiRigid => l.text("Verend", "Semi-rigid"),
                };
                // the stiffness is the engineer's: with none given the kind says what it is
                rows = rows
                    .push(prop_row(p, l.text("Voor de berekening", "For the analysis").to_string(), word.to_string()))
                    .push(field(l.text("Rotatiestijfheid (kNm/rad)", "Rotational stiffness (kNm/rad)"), F::Stiffness));
            }
            if matches!(c.kind, ConnectionKind::FinPlate(_)) {
                rows = rows
                    .push(field(l.text("Plaatdikte (m)", "Plate thickness (m)"), F::PlateThickness))
                    .push(field(l.text("Randafstand (m)", "Edge distance (m)"), F::PlateMargin))
                    .push(field(l.text("Bout (m)", "Bolt (m)"), F::Bolt))
                    .push(field(l.text("Gat (m)", "Hole (m)"), F::Hole))
                    .push(field(l.text("Aantal bouten", "Number of bolts"), F::BoltRows));
            }
            if matches!(c.kind, ConnectionKind::BasePlate(_)) {
                rows = rows
                    .push(field(l.text("Plaatdikte (m)", "Plate thickness (m)"), F::PlateThickness))
                    .push(field(l.text("Plaat voorbij profiel (m)", "Plate past profile (m)"), F::PlateMargin))
                    .push(field(l.text("Ondersabeling (m)", "Grout (m)"), F::Grout))
                    .push(field(l.text("Anker (m)", "Anchor (m)"), F::Bolt))
                    .push(field(l.text("Gat (m)", "Hole (m)"), F::Hole))
                    .push(field(l.text("Ankerlengte (m)", "Anchor length (m)"), F::AnchorLength));
            }
            if matches!(c.kind, ConnectionKind::EndPlate(_) | ConnectionKind::Splice(_)) {
                rows = rows
                    .push(field(l.text("Plaatdikte (m)", "Plate thickness (m)"), F::PlateThickness))
                    .push(field(l.text("Plaat voorbij profiel (m)", "Plate past profile (m)"), F::PlateMargin))
                    .push(field(l.text("Bout (m)", "Bolt (m)"), F::Bolt))
                    .push(field(l.text("Gat (m)", "Hole (m)"), F::Hole))
                    .push(field(l.text("Bouten per rij", "Bolts per row"), F::BoltRows));
            }
            // an end plate lies on the outermost face, or against the web of an I-section
            if let ConnectionKind::EndPlate(plate) = c.kind {
                let on = plate.follows_profile;
                let label = l.text("Plaat tegen het lijf", "Plate against the web");
                rows = rows.push(a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| if on { p.primary_button(s) } else { p.row_button(s) }).on_press(Message::JoinOnWeb(!on)), a11y::Role::Button, label));
            }
        }
        // a system with a grid of its own: how its bays are divided along its line
        if let Shape::System(s) = &shape {
            let t = s.system_type.as_ref();
            if t.is_none_or(|t| t.framing.is_none() && t.pattern == bim_library::Pattern::Stack) {
                let now = s.divided();
                let name = |d: bim_core::Division| match d {
                    bim_core::Division::Equal => l.text("Gelijk verdeeld", "Equal bays"),
                    bim_core::Division::FromStart => l.text("Heel vanaf begin", "Whole from the start"),
                    bim_core::Division::FromEnd => l.text("Heel vanaf eind", "Whole from the end"),
                    bim_core::Division::Centred => l.text("Gecentreerd", "Centred"),
                };
                rows = rows.push(text(format!("{}: {}", l.text("Verdeling", "Division"), name(now))).size(12));
                let pick = |d: bim_core::Division| a11y::named(button(text(name(d)).size(11)).padding([2, 8]).style(move |_, s| p.row_button(s)).on_press(Message::SetDivision(d)), a11y::Role::Button, name(d));
                rows = rows.push(row![pick(bim_core::Division::Equal), pick(bim_core::Division::FromStart)].spacing(6)).push(row![pick(bim_core::Division::FromEnd), pick(bim_core::Division::Centred)].spacing(6));
            }
        }
        // a floor made as a system: its openings, across it where a wall's are up it
        let lying = matches!(&shape, Shape::System(s) if s.lies());
        if lying {
            rows = rows.push(field(l.text("Richting platen (°)", "Slab direction (°)"), F::Turn));
        }
        if let (true, Some((openings, _))) = (lying, openings_of(&shape)) {
            for i in 0..openings.len() {
                let round = openings[i].framing.is_some_and(|f| f.round);
                let kind = if round { l.text("Ronde sparing", "Round opening") } else { l.text("Sparing", "Opening") };
                let remove = a11y::named(button(text(l.text("Verwijderen", "Remove")).size(11)).padding([2, 8]).style(move |_, s| p.row_button(s)).on_press(Message::RemoveOpening(i)), a11y::Role::Button, l.text("Verwijderen", "Remove"));
                rows = rows
                    .push(row![text(format!("{kind} {}", i + 1)).size(12).width(Length::Fill), remove].align_y(Center))
                    .push(field(l.text("Vanaf begin (m)", "From start (m)"), F::Along(i)))
                    .push(field(l.text("Uit de lijn (m)", "Off the line (m)"), F::Sill(i)));
                rows = if round {
                    rows.push(field(l.text("Diameter (m)", "Diameter (m)"), F::OpeningWidth(i)))
                } else {
                    rows.push(field(l.text("Breedte (m)", "Width (m)"), F::OpeningWidth(i))).push(field(l.text("Lengte (m)", "Length (m)"), F::OpeningHeight(i)))
                };
            }
            let add = |label: &str, round: bool| a11y::named(button(text(label.to_string()).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::AddRecess(round)), a11y::Role::Button, label);
            rows = rows.push(row![add(l.text("Sparing toevoegen", "Add opening"), false), add(l.text("Ronde sparing toevoegen", "Add round opening"), true)].spacing(6));
            // the plan its slabs are laid from: on a sheet of the project, or as a file
            let label = l.text("Legplan op blad", "Laying plan on a sheet");
            rows = rows.push(a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::LayingSheet(l)), a11y::Role::Button, label));
            let label = l.text("Legplan…", "Laying plan…");
            rows = rows.push(a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::ElementDrawings(l)), a11y::Role::Button, label));
            rows = rows.push(sheets_button(p, l.text("Legplan op blad", "Laying plan on a sheet"), l));
        }
        if let (false, Some((openings, _))) = (lying, openings_of(&shape)) {
            for i in 0..openings.len() {
                let kind = if openings[i].sill <= bim_core::LINEAR_TOLERANCE { l.text("Deur", "Door") } else { l.text("Raam", "Window") };
                let remove = a11y::named(button(text(l.text("Verwijderen", "Remove")).size(11)).padding([2, 8]).style(move |_, s| p.row_button(s)).on_press(Message::RemoveOpening(i)), a11y::Role::Button, l.text("Verwijderen", "Remove"));
                rows = rows
                    .push(row![text(format!("{kind} {}", i + 1)).size(12).width(Length::Fill), remove].align_y(Center))
                    .push(field(l.text("Vanaf begin (m)", "From start (m)"), F::Along(i)))
                    .push(field(l.text("Borstwering (m)", "Sill (m)"), F::Sill(i)))
                    .push(field(l.text("Breedte (m)", "Width (m)"), F::OpeningWidth(i)))
                    .push(field(l.text("Hoogte (m)", "Height (m)"), F::OpeningHeight(i)));
                // in a timber frame: its framing, the type's until it is given its own
                if matches!(&shape, Shape::System(_)) {
                    rows = rows
                        .push(field(l.text("Latei (m)", "Header (m)"), F::OpeningHeader(i)))
                        .push(field(l.text("Doorgaande stijlen per zijde", "King studs per side"), F::OpeningKings(i)))
                        .push(field(l.text("Zijstijlen per zijde", "Trimmers per side"), F::OpeningTrimmers(i)));
                    if openings[i].framing.is_some() {
                        let reset = a11y::named(button(text(l.text("Als het type", "As the type")).size(11)).padding([2, 8]).style(move |_, s| p.row_button(s)).on_press(Message::ResetOpeningFraming(i)), a11y::Role::Button, l.text("Als het type", "As the type"));
                        rows = rows.push(row![text(l.text("Eigen regelwerk", "Framing of its own")).size(12).width(Length::Fill), reset].align_y(Center));
                    }
                }
            }
            let add = |label: &str, door: bool| a11y::named(button(text(label.to_string()).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::AddOpening(door)), a11y::Role::Button, label);
            rows = rows.push(row![add(l.text("Deur toevoegen", "Add door"), true), add(l.text("Raam toevoegen", "Add window"), false)].spacing(6));
        }
        // a curtain wall with a grid of its own: its lines, each typed where it stands or removed
        if let Shape::System(s) = &shape {
            if let Some(own) = s.grid.as_ref().filter(|_| crate::curtain::has_grid(s)) {
                let small = |label: &'static str, message: Message| a11y::named(button(text(label).size(11)).padding([2, 8]).style(move |_, s| p.row_button(s)).on_press(message), a11y::Role::Button, label);
                for i in 0..own.along.len() {
                    rows = rows
                        .push(row![text(format!("{} {}", l.text("Staande rasterlijn", "Upright grid line"), i + 1)).size(12).width(Length::Fill), small(l.text("Verwijderen", "Remove"), Message::RemoveGridLine(true, i))].align_y(Center))
                        .push(field(l.text("Vanaf begin (m)", "From start (m)"), F::GridAlong(i)));
                }
                for i in 0..own.up.len() {
                    rows = rows
                        .push(row![text(format!("{} {}", l.text("Liggende rasterlijn", "Level grid line"), i + 1)).size(12).width(Length::Fill), small(l.text("Verwijderen", "Remove"), Message::RemoveGridLine(false, i))].align_y(Center))
                        .push(field(l.text("Boven de voet (m)", "Above its foot (m)"), F::GridUp(i)));
                }
                if own.released.is_empty() {
                    rows = rows.push(small(l.text("Gelijke vakken", "Equal bays"), Message::EqualGrid));
                }
            }
        }
        // a timber frame: the joints between its prefab units that were asked for
        if let Shape::System(s) = &shape {
            if s.system_type.as_ref().is_some_and(|t| t.framing.is_some()) {
                for i in 0..s.breaks.len() {
                    let remove = a11y::named(button(text(l.text("Verwijderen", "Remove")).size(11)).padding([2, 8]).style(move |_, s| p.row_button(s)).on_press(Message::RemoveBreak(i)), a11y::Role::Button, l.text("Verwijderen", "Remove"));
                    rows = rows
                        .push(row![text(format!("{} {}", l.text("Elementnaad", "Unit joint"), i + 1)).size(12).width(Length::Fill), remove].align_y(Center))
                        .push(field(l.text("Vanaf begin (m)", "From start (m)"), F::Break(i)));
                }
                let add = a11y::named(button(text(l.text("Elementnaad toevoegen", "Add unit joint")).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::AddBreak), a11y::Role::Button, l.text("Elementnaad toevoegen", "Add unit joint"));
                rows = rows.push(add);
                // the drawings its units are made from in the workshop
                let draw = a11y::named(button(text(l.text("Elementtekeningen…", "Element drawings…")).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::ElementDrawings(l)), a11y::Role::Button, l.text("Elementtekeningen…", "Element drawings…"));
                rows = rows.push(draw).push(sheets_button(p, l.text("Elementtekeningen op blad", "Element drawings on sheets"), l));
                // the frame is chosen first: what stands on a sheet is laid out round its title block
                rows = rows.push(text(l.text("Tekeningkader (alle bladen)", "Drawing frame (all sheets)")).size(12).color(p.text_secondary));
                let framed = &self.house.framed().key;
                let frames = self.offered_styles().into_iter().map(|style| {
                    let on = style.key == *framed;
                    let name = style.company.name.clone();
                    let choose = Message::House(crate::app::kinds::library::house::HouseMessage::Frame(style.key));
                    button(text(name).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(on, s)).on_press(choose).into()
                });
                rows = rows.push(iced::widget::Row::with_children(frames).spacing(4).wrap());
                let set = l.text("Hele tekeningset op bladen", "Whole drawing set on sheets");
                rows = rows.push(a11y::named(button(text(set).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::FramedSet(l)), a11y::Role::Button, set));
            }
        }
        // a run, a fitting or an appliance of the building services: its connectors and its network
        rows = self.service_rows(e, rows, p, l);
        let base = match e.base() {
            bim_core::BaseKind::Point => l.text("Puntvormig", "Point"),
            bim_core::BaseKind::Linear => l.text("Lijnvormig", "Linear"),
            bim_core::BaseKind::Planar => l.text("Vlak", "Planar"),
            bim_core::BaseKind::System => l.text("Systeem", "System"),
            bim_core::BaseKind::Connection => l.text("Verbinding", "Connection"),
        };
        rows = rows.push(prop_row(p, l.text("Basiselement", "Base element").to_string(), base.to_string()));
        Some(rows.into())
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
            text_input("", &value).on_input(move |typed| Message::ElementField(field, if metres { typed_mm(&typed) } else { typed })).on_submit(Message::ElementFieldDone).size(12).padding([2, 6]),
            a11y::Node::new(a11y::Role::TextField, label).value(value.clone()),
        ))
        .width(Length::FillPortion(3)),
    ]
    .spacing(8)
    .align_y(Center)
    .into()
}
