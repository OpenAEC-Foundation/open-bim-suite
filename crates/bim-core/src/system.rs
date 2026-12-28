//! The system generator: the members and panels of a system, and the type a system is made by.
//!
//! A system is a vertical face on its line ([`SystemDef`]), divided into equal bays along it and
//! rows up it. Its type, copied from a library as a build-up is, adds what a curtain wall alone
//! lacks: the pattern of its rows (a running bond shifts every second row half a bay), the material
//! of its members and of its panels, a framing of its members, and layers across the face, each
//! with a grid of its own (a timber frame's boards and membranes, its service zone). Without a type
//! a system is a plain curtain wall.
//!
//! Members on a grid are centred on its lines, the edges included, and meet as join elements do,
//! through the kernel's join geometry ([`crate::join`]). In a stacked grid the vertical members
//! run through and the horizontal ones stop against them; in a running bond the rows' lines run
//! through between the edges and the joints between the units stop against them, so a bond's
//! joints do not run through. At the face's corners the edge members meet as the type says: one
//! stopping against the other, which reaches the corner, or both mitred.
//!
//! Framed members (a timber frame's) lie inside the face, square cut: the plates run through along
//! its foot and its head (or those at the head between the end studs, which then reach it), the studs stand between them, one at either end and one at every bay's
//! centre from the start, and noggins stand between the studs at every row up from the foot. A
//! line on an edge member needs no member of its own, and a stud or a noggin that would overlap an
//! edge member stands against it, so a board's seam always has timber behind it.
//!
//! A framed face frames the system's openings (a timber frame's): a king stud either side runs from
//! plate to plate, a trimmer inside it carries the header over the opening, a window has a sill
//! under it, and cripple studs stand above the header (over the trimmers too) and below the sill
//! at the bay's centres. The bottom plates of timber run through under a door as well; the track of a cold-formed frame and the battens of a layer stop at it. Insulation and boards stop at the openings, a board cut around one
//! into rectangles: the strips beside it, then the pieces below and above it. Only framed systems
//! take openings.
//!
//! A frame longer than its framing's longest unit is made of prefab units ([`units`]): as few as
//! can be, as equal as can be, each with its own plates and end studs. A joint between two units
//! lies on a stud line or right beside an opening's framing, clear of its king studs; no board or
//! membrane crosses a joint.
//!
//! Panels fill the bays (or the cells of a frame) between the members, centred on their face. A
//! layer without members lays whole boards edge to edge from the face's start and foot, the last
//! ones cut to fit.
//!
//! Where two framed systems meet at a corner ([`corner`]) every face ends where the corner puts
//! it, past the end of the system's line or short of it. The frame's studs keep their centres from
//! the frame's own start; a framed layer's members and the seams of its boards follow them, the
//! first board cut to reach a stud line; and a member more stands behind the edge of a board that
//! ends short of a frame's end.
//!
//! Where a framed system ends against the side of another ([`tee`]) it stops at the other's frame,
//! and the other's layers on that side are left out across it: a face is then made stretch by
//! stretch, each with its own end members, and the frame behind it gets a stud either side of
//! the stretch its boards leave open.

use crate::element::{Division, Opening, PartSolid, SystemDef};
use crate::join::{self, JoinKind, Member, MemberEnd};
use crate::profile::Profile;
use crate::solid::{Axes, Plane, Solid};
use crate::{positive, Refusal, LINEAR_TOLERANCE};
use bim_library::system::{Cores, Corner, Framing, Gauge, Lintel, Pattern, Trimmer, StudStart, SystemLayer, SystemGroup, SystemType};
use bim_library::Library;
use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};
use std::iter::once;

mod assembly;
mod band;
mod corner;
mod face;
mod kept;
mod lying;
mod shaped;
mod tee;

pub(crate) use corner::{connection, connection_node, joined_parts};
pub use lying::{deck, planks, slab_seams};
pub use lying::{in_place_of, turned};
pub(crate) use lying::slab_side;
pub(crate) use band::body as band;
pub use assembly::{assemblies, mark, Assembly};
pub use corner::{corners, joined_frame, joined_units, Meeting};
pub use tee::{tees, Abutment, Tees};

/// The most parts one system is generated as; a system that would have more is refused.
pub const MAX_PARTS: usize = 50_000;
/// The narrowest strip a floor of whole slabs is cut to: what is left beside them and narrower
/// goes with the slab next to it (metres).
const NARROWEST: f64 = 0.05;

/// A system's type as the system keeps it: copied from the library, so the element is whole
/// without it. The sizes of the system's own face are its `spacing`, `member` and `panel`; this
/// holds the type's id, the pattern of the face's rows, the material of its members and its
/// panels, the framing of its members, and the layers across it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemTypeDef {
    pub id: String,
    /// What it is (a timber frame, a floor, a roof), and so its IFC class; not in older files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<SystemGroup>,
    #[serde(default, skip_serializing_if = "is_stack")]
    pub pattern: Pattern,
    pub member_material: String,
    pub panel_material: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<SystemLayer>,
    #[serde(default, skip_serializing_if = "is_butt")]
    pub corners: Corner,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub framing: Option<Framing>,
    /// Its members cold-formed of sheet: C studs seated in U tracks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gauge: Option<Gauge>,
    /// The system lies (a floor, a ceiling): its face is level, its `height` the width it reaches
    /// to the left of its line, its `base` the height of its top.
    #[serde(default, skip_serializing_if = "is_upright")]
    pub lying: bool,
    /// It lies as a ceiling, not as a floor.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ceiling: bool,
    /// A floor of slabs: how the slabs an opening cuts through are carried.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trimmer: Option<Trimmer>,
    /// Brickwork: how it is carried over an opening.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lintel: Option<Lintel>,
    /// Its bays are whole ones from its start, the last one cut to fit (a fitting slab), rather
    /// than equal ones.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole: bool,
    /// Its panels are hollow slabs with these cores, running across the system.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cores: Option<Cores>,
    /// How its bays are divided, where not in equal ones (or, slabs, whole from the start).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub division: Option<Division>,
}

fn is_upright(lying: &bool) -> bool {
    !*lying
}

fn is_butt(c: &Corner) -> bool {
    *c == Corner::Butt
}

fn is_stack(p: &Pattern) -> bool {
    *p == Pattern::Stack
}

impl SystemDef {
    /// How its bays are divided: as it is asked itself, else as its type is, else slabs whole
    /// from the start and anything else in equal bays.
    pub fn divided(&self) -> Division {
        let t = self.system_type.as_ref();
        self.division.or(t.and_then(|t| t.division)).unwrap_or(if t.is_some_and(|t| t.whole) { Division::FromStart } else { Division::Equal })
    }

    /// What it is: what its type says, else (an older file) what the id of its type says, else a
    /// floor where it lies and a curtain wall where it stands.
    pub fn group(&self) -> SystemGroup {
        let Some(t) = &self.system_type else { return SystemGroup::CurtainWall };
        t.group.or_else(|| SystemGroup::of_id(&t.id)).unwrap_or(if t.lying { SystemGroup::Floor } else { SystemGroup::CurtainWall })
    }

    /// Whether the system lies and slopes (a roof's plane).
    pub fn slopes(&self) -> bool {
        self.lies() && self.pitch.abs() > 1e-9
    }

    /// How thick a system is across its face, its layers with it (metres).
    pub fn thickness(&self) -> f64 {
        let own = self.member.y.max(self.panel) / 2.0;
        let layers = self.system_type.iter().flat_map(|t| &t.layers);
        let (lo, hi) = layers.fold((-own, own), |(lo, hi), l| (lo.min(l.offset - l.depth() / 2.0), hi.max(l.offset + l.depth() / 2.0)));
        hi - lo
    }

    /// Whether the system lies (a floor, a ceiling, a roof) rather than stands.
    pub fn lies(&self) -> bool {
        self.system_type.as_ref().is_some_and(|t| t.lying)
    }

    /// This system made by type `t`: its spacing, members and panels the type's, and the type kept
    /// with it. `None` when `t` lies (a floor, a ceiling) and the system stands, or the other way
    /// round: a system keeps the way it was laid out (see [`Self::laid`]).
    pub fn typed(self, t: &SystemType) -> Option<Self> {
        (t.lying.is_some() == self.lies()).then(|| self.of_type(t))
    }

    /// This system laid down as lying type `t` (a floor, a ceiling): its line one side of it, its
    /// `height` the width it reaches to the left of that line, its `base` the height of its top.
    /// `None` when `t` does not lie.
    pub fn laid(self, t: &SystemType) -> Option<Self> {
        t.lying.is_some().then(|| self.of_type(t))
    }

    fn of_type(mut self, t: &SystemType) -> Self {
        self.spacing = DVec2::new(t.grid.bay, t.grid.row);
        self.member = DVec2::new(t.members.width, t.members.depth);
        self.panel = t.panels.thickness;
        self.system_type = Some(SystemTypeDef {
            id: t.id.clone(),
            group: Some(t.group),
            pattern: t.grid.pattern,
            member_material: t.members.material.clone(),
            panel_material: t.panels.material.clone(),
            layers: t.layers.clone(),
            corners: t.corners,
            framing: t.members.framing,
            gauge: t.members.gauge,
            lying: t.lying.is_some(),
            ceiling: t.group == bim_library::system::SystemGroup::Ceiling,
            trimmer: t.trimmer,
            lintel: t.lintel,
            whole: t.whole,
            cores: t.cores,
            division: t.division,
        });
        self
    }

    /// This system made by type `id` of `library`; `None` when the library lacks it or it lies.
    pub fn typed_from(self, library: &Library, id: &str) -> Option<Self> {
        self.typed(library.system_type(id)?)
    }
}

/// One face of a system: its offset across the system's face (to the right of its line, its
/// exterior, positive), its grid, its members (size in the face and across it, material), how they
/// meet at its corners or how they are framed, and its panels (thickness, material).
struct Face<'a> {
    offset: f64,
    spacing: DVec2,
    pattern: Pattern,
    corners: Corner,
    member: Option<(DVec2, Option<&'a str>)>,
    framing: Option<Framing>,
    gauge: Option<Gauge>,
    /// A face of slabs: no joint round its edge, and no row longer than the grid's.
    whole: bool,
    /// How its bays are divided along it.
    division: Division,
    panel: (f64, Option<&'a str>),
    /// How it is carried over an opening (brickwork).
    lintel: Option<Lintel>,
    /// The system's own grid, on a face with members on a stacked grid.
    own: Option<&'a crate::element::OwnGrid>,
    /// Its boards lap: each lies with its foot over the head of the one below.
    lapped: bool,
}

impl Face<'_> {
    fn width(&self) -> f64 {
        self.member.map_or(0.0, |(m, _)| m.x)
    }

    /// The bays and rows on a face `length` long and `height` high, and their size: with members,
    /// equal ones as near the grid's as fit, or (a face of whole bays) whole ones from the start,
    /// the last one, which is counted with them, ending at the face's end; without (boards), whole
    /// ones from the start and the foot, the last ones cut, which are counted with them.
    fn division(&self, length: f64, height: f64) -> (usize, usize, f64, f64) {
        // a count beyond any system's (and beyond what usize holds) is refused by the part count
        let count = |n: f64| (n.min(1e12) as usize).max(1);
        if self.member.is_none() {
            let whole = |extent: f64, pitch: f64| count(((extent - LINEAR_TOLERANCE) / pitch).ceil());
            return (whole(length, self.spacing.x), whole(height, self.spacing.y), self.spacing.x, self.spacing.y);
        }
        // lines of its own: as many bays as they make, and the narrowest of them
        if let Some(own) = self.own {
            let (us, vs) = own.stops(length, height);
            let least = |stops: &[f64]| stops.windows(2).map(|p| p[1] - p[0]).fold(f64::INFINITY, f64::min);
            return (us.len() - 1, vs.len() - 1, least(&us), least(&vs));
        }
        // slabs are no longer than the grid's row: that is the longest they are made
        let rows = if self.whole { count(((height - LINEAR_TOLERANCE) / self.spacing.y).ceil()) } else { count((height / self.spacing.y).round()) };
        if self.divided() != Division::Equal {
            // (one more than fit whole: a cut one at either end at most)
            let most = |extent: f64, pitch: f64| count(((extent - LINEAR_TOLERANCE) / pitch).ceil() + 1.0);
            let bays = most(length, self.spacing.x);
            if self.whole {
                return (bays, rows, self.spacing.x.min(length), height / rows as f64);
            }
            return (bays, most(height, self.spacing.y), self.spacing.x.min(length), self.spacing.y.min(height));
        }
        let bays = count((length / self.spacing.x).round());
        (bays, rows, length / bays as f64, height / rows as f64)
    }

    /// How its bays are divided: as it is asked, but a bond's rows always in equal ones.
    fn divided(&self) -> Division {
        if self.member.is_some() && self.framing.is_none() && self.pattern == Pattern::Stack { self.division } else { Division::Equal }
    }

    /// The lines between its bays along a face `length` long, from 0 to `length`. What is left
    /// beside the whole bays is wider than a member, or it goes with the bay next to it.
    fn lines(&self, length: f64) -> Vec<f64> {
        match self.own {
            Some(own) => own.stops(length, 0.0).0,
            None => self.cut(length, self.spacing.x, false),
        }
    }

    /// The lines between its rows up (or, lying, across) a face `height` high, from 0 to
    /// `height`: divided as its bays are, but rows of slabs equal and no longer than the grid's.
    fn rows(&self, height: f64) -> Vec<f64> {
        match self.own {
            Some(own) => own.stops(0.0, height).1,
            None => self.cut(height, self.spacing.y, true),
        }
    }

    /// The lines that divide `length` in bays of `p` (its rows, when `up`).
    fn cut(&self, length: f64, p: f64, up: bool) -> Vec<f64> {
        let (tol, w) = (LINEAR_TOLERANCE, self.width());
        // (a slab narrower than its grooved sides are deep is no slab)
        let least = if self.whole { w.max(NARROWEST) } else { w };
        let from_start = || -> Vec<f64> {
            let whole = (((length - least - tol) / p).ceil().clamp(1.0, 1e9)) as usize;
            (0..whole).map(|i| i as f64 * p).chain(once(length)).collect()
        };
        match if up && self.whole { Division::Equal } else { self.divided() } {
            Division::Equal => {
                let equal = Face { division: Division::Equal, ..*self };
                let (bays, bay) = if up { let (_, n, _, d) = equal.division(1.0, length); (n, d) } else { let (n, _, d, _) = equal.division(length, 1.0); (n, d) };
                (0..bays).map(|i| i as f64 * bay).chain(once(length)).collect()
            }
            Division::FromStart => from_start(),
            Division::FromEnd => from_start().into_iter().rev().map(|u| length - u).collect(),
            Division::Centred => {
                let whole = ((length + tol) / p).floor();
                let left = length - whole * p;
                if left <= tol || whole < 1.0 {
                    return from_start();
                }
                // what is left goes with a whole bay, halved over both ends: the cut bays are
                // wider than half a bay, as a ceiling's border tiles are set out
                let (whole, side) = (whole - 1.0, (left + p) / 2.0);
                let inner = (0..=whole.clamp(0.0, 1e9) as usize).map(|i| side + i as f64 * p);
                once(0.0).chain(inner.filter(|u| *u < length - tol)).chain(once(length)).collect()
            }
        }
    }

    /// At most how many parts it is generated as, with `openings` openings.
    fn most_parts(&self, length: f64, height: f64, openings: usize) -> usize {
        let (bays, rows, _, _) = self.division(length, height);
        if let Some(framing) = self.framing {
            // up to three studs more than the bays and a noggin row more than the rows, and fourteen
            // studs more for every opening (its king studs and its trimmers, doubled at most, and a
            // cripple over every trimmer); every stud cut in two by an opening, a noggin and a cell beside every stud in
            // every row; the plates, cut at every opening, its header and its sill
            let plates = (usize::from(framing.bottom_plates) + usize::from(framing.top_plates)).saturating_mul(openings + 1);
            let studs = bays.saturating_add(3).saturating_add(openings.saturating_mul(14));
            return studs.saturating_mul(rows.saturating_add(2)).saturating_mul(4).saturating_add(plates).saturating_add(openings.saturating_mul(2));
        }
        if self.member.is_none() {
            // every opening cuts a board into four pieces at most
            return bays.saturating_mul(rows).saturating_mul(openings.saturating_mul(3).saturating_add(1));
        }
        let cells = bays.saturating_mul(rows);
        match self.pattern {
            // the vertical members, the horizontal ones between them, the panels
            Pattern::Stack => (bays + 1).saturating_add(cells.saturating_add(bays)).saturating_add(cells),
            // the edges and the rows' lines, then per row one division and one panel more than
            // its bays at most
            // (a row of headers has two to a bay)
            _ => (rows + 3).saturating_add(rows.saturating_mul(bays + 1).saturating_mul(4)),
        }
    }

    /// At most how many parts more each joint between prefab units makes of it: a framed face made
    /// in units gets plates, two end studs and a noggin and a cell either side in every row; a face
    /// of boards one more board in every row.
    fn joint_parts(&self, height: f64) -> usize {
        let (_, rows, _, _) = self.division(1.0, height);
        match (self.framing, self.member) {
            (Some(framing), Some(_)) if framing.unit.is_some() => {
                let plates = usize::from(framing.bottom_plates) + usize::from(framing.top_plates);
                rows.saturating_add(2).saturating_mul(4).saturating_add(plates).saturating_add(2)
            }
            (_, None) => rows,
            _ => 0,
        }
    }

    /// The width of its first board where the frame's studs, `stud_bay` apart, start `phase` from
    /// its start: boards a whole number of stud bays wide start with one cut to reach a stud line,
    /// so their seams keep timber behind them. `None` where whole boards from its start do so, and
    /// for a face with members or a bond of its own.
    fn lead(&self, phase: f64, stud_bay: f64) -> Option<f64> {
        let tol = LINEAR_TOLERANCE;
        let bay = self.spacing.x;
        let bays = (bay / stud_bay).round();
        if self.member.is_some() || self.pattern != Pattern::Stack || bays < 1.0 || (bay - bays * stud_bay).abs() > tol {
            return None;
        }
        let first = phase + ((bay - phase + tol) / stud_bay).floor() * stud_bay;
        ((first - bay).abs() > tol).then_some(first)
    }

    /// Checks it: positive sizes, bays and rows wider than the members; a frame with room in every
    /// one of its `stretches` for its end studs and the members that stand in from them, between
    /// its plates for its studs, for the members either side of `posts`, and for the framing of
    /// its openings.
    fn check(&self, length: f64, height: f64, openings: &[Opening], stretches: &[Stretch], posts: &[(f64, f64)]) -> Result<(), Refusal> {
        let sizes = [self.spacing.x, self.spacing.y, self.panel.0];
        let member = self.member.map_or(Vec::new(), |(m, _)| vec![m.x, m.y]);
        if !sizes.into_iter().chain(member).all(positive) || !self.offset.is_finite() {
            return Err(Refusal::NotPositive);
        }
        if let (Some(framing), Some((m, _))) = (self.framing, self.member) {
            let plates = f64::from(framing.bottom_plates) + f64::from(framing.top_plates);
            let tol = LINEAR_TOLERANCE;
            let w = m.x;
            let room = [self.spacing.x - w, self.spacing.y - w, height - plates * w];
            let long = stretches.iter().all(|s| s.hi - s.lo - 2.0 * w - s.margin(0) - s.margin(1) > tol);
            if !room.into_iter().all(|r| r > tol) || !long || !positive(framing.header) || framing.unit.is_some_and(|u| !positive(u)) {
                return Err(Refusal::NotPositive);
            }
            // the members either side of a stretch the boards leave open: clear of the end studs,
            // of the members in from them and of one another
            let inside = |&(a, b): &(f64, f64)| stretches.iter().any(|s| a - w >= s.lo + w + s.margin(0) - tol && b + w <= s.hi - w - s.margin(1) + tol);
            if !posts.iter().all(|p| p.1 - p.0 > tol && inside(p)) || posts.windows(2).any(|p| p[1].0 - w < p[0].1 + w - tol) {
                return Err(Refusal::NotPositive);
            }
            return framed_openings(stretches, height, framing, w, openings, posts);
        }
        let (_, _, bay, row) = self.division(length, height);
        if bay - self.width() <= LINEAR_TOLERANCE || row - self.width() <= LINEAR_TOLERANCE {
            return Err(Refusal::NotPositive);
        }
        Ok(())
    }
}

/// The faces of system `s`: its own, then its type's layers.
fn faces(s: &SystemDef) -> Vec<Face<'_>> {
    let t = s.system_type.as_ref();
    let own = Face {
        offset: 0.0,
        spacing: s.spacing,
        pattern: t.map_or(Pattern::Stack, |t| t.pattern),
        corners: t.map_or(Corner::Butt, |t| t.corners),
        member: Some((s.member, t.map(|t| t.member_material.as_str()))),
        framing: t.and_then(|t| t.framing),
        gauge: t.and_then(|t| t.gauge),
        whole: t.is_some_and(|t| t.whole),
        division: s.divided(),
        panel: (s.panel, t.map(|t| t.panel_material.as_str())),
        lintel: t.and_then(|t| t.lintel),
        // (a framed or a bonded face keeps the grid of its type)
        own: s.grid.as_ref().filter(|_| !s.lies() && t.is_none_or(|t| t.framing.is_none() && t.pattern == Pattern::Stack)),
        lapped: false,
    };
    let layers = t.into_iter().flat_map(|t| &t.layers).map(|l| Face {
        offset: l.offset,
        spacing: DVec2::new(l.grid.bay, l.grid.row),
        pattern: l.grid.pattern,
        corners: Corner::Butt,
        member: l.members.as_ref().map(|m| (DVec2::new(m.width, m.depth), Some(m.material.as_str()))),
        framing: l.members.as_ref().and_then(|m| m.framing),
        gauge: l.members.as_ref().and_then(|m| m.gauge),
        whole: false,
        division: Division::Equal,
        panel: (l.panels.thickness, Some(l.panels.material.as_str())),
        // a leaf of brickwork among the layers is carried over an opening as the type says
        lintel: t.and_then(|t| t.lintel).filter(|_| l.members.as_ref().is_some_and(|m| m.framing.is_none()) && l.grid.pattern != Pattern::Stack),
        own: None,
        lapped: l.lapped,
    });
    std::iter::once(own).chain(layers).collect()
}

/// How one face of a system ends where the system meets another at a corner: how far it reaches
/// past the end of the system's line (negative where it stops short of it) and, a framed face, how
/// far in from its own end a member more stands, behind the edge of a board that ends there.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct FaceEnd {
    reach: f64,
    backing: Option<f64>,
}

/// How one face of a system is where another system stands against the system's side (a T
/// junction): the stretch of it that is left out, along the system's line from the line's start
/// (`None` where it runs on); a framed face that is left out, how far in from either edge of that
/// stretch a member more stands, as at an end; and a framed face that runs on, the stretch its
/// boards leave open, either side of which a member more stands behind their edges.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct FaceBreak {
    gap: Option<(f64, f64)>,
    back: [Option<f64>; 2],
    posts: Option<(f64, f64)>,
}

/// The ends of a system's faces at its start and at its end, one for every face as [`faces`] lists
/// them; none where the system ends on its line. And its faces where other systems stand against
/// its side: for each of those, one for every face.
#[derive(Debug, Clone, PartialEq, Default)]
struct Ends {
    start: Vec<FaceEnd>,
    end: Vec<FaceEnd>,
    breaks: Vec<Vec<FaceBreak>>,
}

/// A stretch left out of a face, from `from` along to `to` from the face's start, and how far in
/// from either edge of it a backing member stands.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Gap {
    from: f64,
    to: f64,
    back: [Option<f64>; 2],
}

/// A stretch of a face between its ends and its gaps, and how far in from its start and from its
/// end a backing member stands.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stretch {
    lo: f64,
    hi: f64,
    back: [Option<f64>; 2],
}

impl Stretch {
    /// How far in from end `k` its backing member stands; nothing without one.
    fn margin(&self, k: usize) -> f64 {
        self.back[k].unwrap_or(0.0)
    }
}

/// The stretches of a face `length` long, with backing members `back` in from its ends, that its
/// `gaps` (in order) leave.
fn stretches(length: f64, back: [Option<f64>; 2], gaps: &[Gap]) -> Vec<Stretch> {
    let mut left = Vec::with_capacity(gaps.len() + 1);
    let (mut lo, mut first) = (0.0, back[0]);
    for g in gaps {
        left.push(Stretch { lo, hi: g.from, back: [first, g.back[0]] });
        (lo, first) = (g.to, g.back[1]);
    }
    left.push(Stretch { lo, hi: length, back: [first, back[1]] });
    left
}

/// A face as it is generated: where it lies along the system's line and how it is laid out there.
struct Span {
    /// Where it starts and where it ends, along the line from the line's start.
    lo: f64,
    hi: f64,
    /// Where the frame's studs are counted from, from this face's start: the members of a framed
    /// layer stand at their centres from there.
    phase: f64,
    /// The width of its first board, cut so that the seams after it fall on the frame's studs.
    lead: Option<f64>,
    /// How far in from its start and from its end a backing member stands.
    back: [Option<f64>; 2],
    /// The system's openings and the joints between its prefab units, from this face's start.
    openings: Vec<Opening>,
    joints: Vec<f64>,
    /// The stretches left out of it where other systems stand against the system's side, and the
    /// stretches its boards leave open there, a member more either side; in order, from this
    /// face's start.
    gaps: Vec<Gap>,
    posts: Vec<(f64, f64)>,
}

/// A system checked and laid out, ready to be generated: its faces, each on its span, along `dir`.
struct Plan<'a> {
    faces: Vec<Face<'a>>,
    spans: Vec<Span>,
    dir: DVec3,
}

impl Plan<'_> {
    /// The lengths of the prefab units its frame is made of, from the frame's start.
    fn units(&self) -> Vec<f64> {
        let frame = &self.spans[0];
        let ends: Vec<f64> = once(0.0).chain(frame.joints.iter().copied()).chain(once(frame.hi - frame.lo)).collect();
        ends.windows(2).map(|u| u[1] - u[0]).collect()
    }
}

/// Freeze the actual face subdivisions, including nonuniform end bays.
pub fn editable_grid(s: &SystemDef) -> crate::OwnGrid {
    s.grid.clone().unwrap_or_else(|| {
        let face = faces(s).remove(0);
        let interior = |mut stops: Vec<f64>| {
            stops.pop();
            stops.into_iter().skip(1).collect()
        };
        crate::OwnGrid {
            along: interior(face.lines(s.start.distance(s.end))),
            up: interior(face.rows(s.height)),
            ..Default::default()
        }
    })
}

/// The ordinary linear definition of one upright or rail in project space.
/// Its axis, section and roll use the same local axes as the generated face.
pub fn grid_linear(s: &SystemDef, column: usize, row: Option<usize>) -> Option<crate::LinearDef> {
    let own = editable_grid(s);
    if s.lies() || !s.openings.is_empty() || own.released.contains(&(column, row))
        || s.system_type.as_ref().is_some_and(|t| t.framing.is_some() || t.pattern != Pattern::Stack || t.whole)
    {
        return None;
    }
    let dir = (s.end - s.start).try_normalize()?;
    let (xs, zs) = own.stops(s.start.distance(s.end), s.height);
    let at = |x: f64, z: f64| (s.start + dir * x).extend(s.base + z);
    let x = *xs.get(column)?;
    let (w, d) = (s.member.x, s.member.y);
    let (start, end, width, height, roll) = if let Some(j) = row {
        if j == 0 && own.open_base { return None; }
        let z = *zs.get(j)?;
        let next = *xs.get(column + 1)?;
        let gap = |i| if own.released.contains(&(i, None)) { 0.0 } else { w / 2.0 };
        (at(x + gap(column), z), at(next - gap(column + 1), z), d, w, 0.0)
    } else {
        (at(x, -w / 2.0), at(x, s.height + w / 2.0), w, d, dir.y.atan2(dir.x))
    };
    Some(crate::LinearDef {
        start, end, profile: crate::ProfileDef::Rectangle { width, height },
        roll, role: Default::default(),
    })
}

/// The members and panels of system `s`, face by face.
pub fn parts(s: &SystemDef) -> Result<Vec<PartSolid>, Refusal> {
    if s.lies() {
        return kept::parts(s, |s| build(s, &Ends::default()));
    }
    build(s, &Ends::default())
}

/// The members and panels of system `s`, its faces ending as `ends` say.
fn build(s: &SystemDef, ends: &Ends) -> Result<Vec<PartSolid>, Refusal> {
    // a roof's plane is made level, tipped about its eave and cut plumb to its outline
    if s.slopes() {
        return lying::sloped(s);
    }
    // a lying system in an outline is laid over the rectangle that holds it and cut to it
    let bounded = lying::bounded(s)?;
    let (s, outline) = match &bounded {
        Some((rectangle, outline)) => (rectangle, Some(outline.as_slice())),
        None => (s, None),
    };
    // a standing one with an outline in its face is made as its rectangle and cut to it
    let shaped = shaped::bounded(s)?;
    let (s, face) = match &shaped {
        Some((rectangle, face)) => (rectangle, Some(face.as_slice())),
        None => (s, None),
    };
    let plan = plan(s, ends)?;
    // a standing face runs up; a lying one runs level to the left of its line, its layers stacked
    // upwards, the top of the highest at the system's base
    let own = s.member.y.max(s.panel) / 2.0;
    let above = s.system_type.as_ref().map_or(0.0, |t| t.layers.iter().map(|l| l.offset + l.depth() / 2.0).fold(own, f64::max));
    let (up, sunk) = if s.lies() { (DVec3::Z.cross(plan.dir), above) } else { (DVec3::Z, 0.0) };
    let right = plan.dir.cross(up);
    let mut parts = Vec::new();
    for (f, span) in plan.faces.iter().zip(&plan.spans) {
        let origin = s.start.extend(s.base - sunk) + plan.dir * span.lo;
        let line = Line { origin, dir: plan.dir, up, right, length: span.hi - span.lo, height: s.height, phase: span.phase, lead: span.lead, back: span.back, gaps: span.gaps.clone(), posts: span.posts.clone() };
        let made = parts.len();
        line.generate(f, &span.openings, &span.joints, &mut parts)?;
        if f.lapped {
            lap(&mut parts[made..], origin, up, right, f);
        }
    }
    if s.lies() {
        let length = plan.spans[0].hi - plan.spans[0].lo;
        return lying::finish(s, &plan.faces[0], length, s.base - sunk + own, outline, parts);
    }
    match face {
        // (its frame's joints, along its line)
        Some(face) => shaped::cut(s, face, &plan.spans[0].joints.iter().map(|u| plan.spans[0].lo + u).collect::<Vec<_>>(), parts),
        None => Ok(parts),
    }
}

/// Lays the boards `parts` of face `f` lapped, as tiles and slates lie: each with its foot raised by
/// half its thickness and its head lowered by as much, so it lies over the head of the one below.
/// `origin` is the face's foot, `up` runs up it and `right` out of it.
fn lap(parts: &mut [PartSolid], origin: DVec3, up: DVec3, right: DVec3, f: &Face) {
    let (row, thickness) = (f.spacing.y, f.panel.0);
    for part in parts {
        let at = |p: DVec3| (p - origin).dot(up);
        // the row it lies in: a cut piece slopes as the whole one does
        let foot = part.solid.positions.iter().map(|p| at(*p)).fold(f64::INFINITY, f64::min);
        let foot = ((foot + 1e-6) / row).floor() * row;
        for p in &mut part.solid.positions {
            *p += right * (thickness * (0.5 - (at(*p) - foot) / row));
        }
    }
}

/// Checks system `s`, its faces ending as `ends` say, and lays it out: every face on its span, the
/// frame split into its prefab units, the other faces following the frame's studs. Everything that
/// refuses a system is found here, before any of its parts is made.
fn plan<'a>(s: &'a SystemDef, ends: &Ends) -> Result<Plan<'a>, Refusal> {
    let tol = LINEAR_TOLERANCE;
    if !positive(s.height) {
        return Err(Refusal::NotPositive);
    }
    let d = s.end - s.start;
    let length = d.length();
    if !positive(length) {
        return Err(Refusal::ZeroLength);
    }
    let faces = faces(s);
    // openings are framed: by the system's own face and by every face with members; a lying
    // system is cut where they are
    let at = |ends: &[FaceEnd], i: usize| ends.get(i).copied().unwrap_or_default();
    let rough = if s.lies() { lying::cut(s, &faces[0], length)? } else { rough_openings(s, &faces) };
    let mut spans: Vec<Span> = Vec::with_capacity(faces.len());
    for (i, f) in faces.iter().enumerate() {
        let (start, end) = (at(&ends.start, i), at(&ends.end, i));
        let (lo, hi) = (-start.reach, length + end.reach);
        if !positive(hi - lo) {
            return Err(Refusal::NotPositive);
        }
        let framed = f.framing.is_some();
        let back = [start.backing, end.backing].map(|b| b.filter(|_| framed));
        let openings: Vec<Opening> = rough.iter().map(|o| Opening { along: o.along - lo, ..*o }).collect();
        // where other systems stand against the system's side
        let breaks = || ends.breaks.iter().filter_map(|b| b.get(i));
        let mut gaps: Vec<Gap> = breaks().filter_map(|b| b.gap.map(|(from, to)| Gap { from: from - lo, to: to - lo, back: b.back.map(|d| d.filter(|_| framed)) })).collect();
        gaps.sort_by(|a, b| a.from.total_cmp(&b.from));
        let mut posts: Vec<(f64, f64)> = breaks().filter_map(|b| b.posts.filter(|_| framed)).map(|(a, b)| (a - lo, b - lo)).collect();
        posts.sort_by(|a, b| a.0.total_cmp(&b.0));
        // a gap lies inside the face, clear of the next one; members on a grid cannot leave one
        let inside = gaps.iter().all(|g| g.to - g.from > tol && g.from > tol && g.to < hi - lo - tol) && gaps.windows(2).all(|g| g[1].from > g[0].to + tol);
        if !inside || (!gaps.is_empty() && f.member.is_some() && !framed) {
            return Err(Refusal::NotPositive);
        }
        f.check(hi - lo, s.height, &openings, &stretches(hi - lo, back, &gaps), &posts)?;
        spans.push(Span { lo, hi, phase: 0.0, lead: None, back, openings, joints: Vec::new(), gaps, posts });
    }
    let most = faces.iter().zip(&spans).map(|(f, span)| f.most_parts(span.hi - span.lo, s.height, s.openings.len())).fold(0usize, usize::saturating_add);
    if most > MAX_PARTS {
        return Err(Refusal::TooManyParts);
    }
    // the frame's prefab units; the other faces follow the frame's studs from where it starts
    let frame = spans[0].lo;
    // a joint keeps two members' widths clear of the members a T junction puts in a face that is
    // made in units
    let mut keep_out: Vec<(f64, f64)> = Vec::new();
    for (f, span) in faces.iter().zip(&spans) {
        if let (Some(_), Some((m, _))) = (f.framing.and_then(|f| f.unit), f.member) {
            let (shift, clear) = (span.lo - frame, 2.0 * m.x);
            keep_out.extend(span.posts.iter().map(|&(a, b)| (a - clear + shift, b + clear + shift)));
            keep_out.extend(span.gaps.iter().map(|g| (g.from - clear - g.back[0].unwrap_or(0.0) + shift, g.to + clear + g.back[1].unwrap_or(0.0) + shift)));
        }
    }
    // where the studs are counted from, and the user's joints, both along the frame from its start
    let shift = stud_shift(&faces[0], spans[0].hi - frame);
    let breaks: Vec<f64> = s.breaks.iter().map(|b| b - frame).collect();
    let joints = joints(&faces, spans[0].hi - frame, &spans[0].openings, spans[0].back.map(|b| b.unwrap_or(0.0)), &keep_out, shift, &breaks)?;
    let stud_bay = faces[0].framing.map(|_| faces[0].spacing.x);
    let mut more = joints.len().saturating_mul(faces.iter().map(|f| f.joint_parts(s.height)).fold(0usize, usize::saturating_add));
    for (f, span) in faces.iter().zip(&mut spans) {
        let length = span.hi - span.lo;
        let start = frame - span.lo;
        span.joints = joints.iter().map(|u| u + start).filter(|&u| u > tol && u < length - tol).collect();
        span.phase = start + shift;
        span.lead = stud_bay.and_then(|bay| f.lead(span.phase, bay));
        // a backing member is a stud more, with a noggin and a cell beside it in every row; a cut
        // first board is a column of boards more. A gap ends a frame with a stud either side and
        // its backing members, and cuts its plates; boards get a column more. A stretch the
        // boards leave open puts two studs in a frame and makes room for a third between them.
        let (_, rows, _, _) = f.division(1.0, s.height);
        let cuts = s.openings.len().saturating_add(1);
        let (mut studs, mut columns, mut plates) = (span.back.iter().flatten().count(), usize::from(span.lead.is_some()), 0usize);
        if let Some(framing) = f.framing {
            let ended: usize = span.gaps.iter().map(|g| 2 + g.back.iter().flatten().count()).sum();
            studs = studs.saturating_add(ended).saturating_add(span.posts.len().saturating_mul(3));
            plates = span.gaps.len().saturating_mul(usize::from(framing.bottom_plates) + usize::from(framing.top_plates)).saturating_mul(cuts);
        } else if f.member.is_none() {
            columns = columns.saturating_add(span.gaps.len());
        }
        let boards = columns.saturating_mul(rows).saturating_mul(cuts.saturating_mul(3));
        more = more.saturating_add(studs.saturating_mul(rows.saturating_add(2)).saturating_mul(4)).saturating_add(boards).saturating_add(plates);
    }
    if most.saturating_add(more) > MAX_PARTS {
        return Err(Refusal::TooManyParts);
    }
    Ok(Plan { faces, spans, dir: (d / length).extend(0.0) })
}

/// The lengths of the prefab units system `s` is made of, from its start: its whole length, unless
/// its framing has a longest unit that it is longer than.
pub fn units(s: &SystemDef) -> Result<Vec<f64>, Refusal> {
    let length = (s.end - s.start).length();
    let faces = faces(s);
    let joints = joints(&faces, length, &rough_openings(s, &faces), [0.0; 2], &[], stud_shift(&faces[0], length), &s.breaks)?;
    let ends: Vec<f64> = once(0.0).chain(joints).chain(once(length)).collect();
    Ok(ends.windows(2).map(|u| u[1] - u[0]).collect())
}

/// The openings of system `s` as its frame makes them: each as much larger than itself as the
/// framing of the system's own face, the first of `faces`, stands clear of it. A door keeps its
/// foot. A system that is not framed has its openings as they are.
fn rough_openings(s: &SystemDef, faces: &[Face]) -> Vec<Opening> {
    let Some(c) = faces.first().and_then(|f| f.framing).map(|f| f.clearance) else { return s.openings.clone() };
    let larger = |o: &Opening| {
        let under = if is_door(o) { 0.0 } else { c.bottom };
        Opening { along: o.along - c.sides, width: o.width + 2.0 * c.sides, sill: o.sill - under, height: o.height + under + c.top, ..*o }
    };
    s.openings.iter().map(larger).collect()
}

/// How far along a frame `length` long its studs are counted from: nothing from its start, what
/// is left of its last bay from its end, and from its middle so that a stud stands there.
fn stud_shift(face: &Face, length: f64) -> f64 {
    let bay = face.spacing.x;
    match face.framing.map(|f| f.studs) {
        Some(StudStart::End) if bay > 0.0 => length.rem_euclid(bay),
        Some(StudStart::Centre) if bay > 0.0 => (length / 2.0).rem_euclid(bay),
        _ => 0.0,
    }
}

/// How high the header over opening `o` is: its own, else its framing's for its width.
fn header_of(framing: &Framing, o: &Opening) -> f64 {
    o.framing.and_then(|f| f.header).unwrap_or_else(|| framing.header_for(o.width))
}

/// How far either side of opening `o` its king studs and trimmers reach, members `w` wide.
fn beside(o: &Opening, w: f64) -> f64 {
    let (kings, trimmers) = o.studs_beside();
    f64::from(u16::from(kings) + u16::from(trimmers)) * w
}

/// Where a frame `length` long with `openings` is split into prefab units: by the framing of the
/// system's own face, the first of `faces`, clear of the members `margins` in from either end and
/// outside the stretches `keep_out`; its studs counted from `shift` along it, and the user's own
/// joints at `breaks`.
fn joints(faces: &[Face], length: f64, openings: &[Opening], margins: [f64; 2], keep_out: &[(f64, f64)], shift: f64, breaks: &[f64]) -> Result<Vec<f64>, Refusal> {
    match faces.first().map(|f| (f.framing, f.member, f.spacing.x)) {
        Some((Some(framing), Some((m, _)), bay)) => unit_joints(length, bay, framing, m.x, openings, margins, keep_out, shift, breaks),
        _ => Ok(Vec::new()),
    }
}

/// Where a frame `length` long, its studs `w` wide at `bay` from `shift`, is split into prefab
/// units. The user's own joints at `breaks` come first: each must lie where a joint can. What lies
/// between them is split by the framing, where it is longer than its `unit`: into units of the
/// first of its `lengths` that fits (or as near under it as a joint can lie), one after the other,
/// the last one what is left; else, or
/// where none of those fits, into as few units as can be, as equal as can be. No unit is shorter
/// than its `shortest`. A joint lies on a stud line or right beside an opening's framing, with an
/// end stud either side of it clear of the frame's end studs, the members `margins` in from either
/// end and the openings' king studs, and outside the stretches `keep_out`. With no such joints the
/// frame is refused.
#[allow(clippy::too_many_arguments)]
fn unit_joints(length: f64, bay: f64, framing: Framing, w: f64, openings: &[Opening], margins: [f64; 2], keep_out: &[(f64, f64)], shift: f64, breaks: &[f64]) -> Result<Vec<f64>, Refusal> {
    let tol = LINEAR_TOLERANCE;
    let longest = framing.unit.unwrap_or(f64::INFINITY);
    if breaks.is_empty() && length <= longest + tol {
        return Ok(Vec::new());
    }
    let shortest = framing.shortest.unwrap_or(0.0).max(2.0 * w);
    let free = |u: f64| keep_out.iter().all(|&(a, b)| u <= a + tol || u >= b - tol);
    let clear = |u: f64| free(u) && u >= 2.0 * w + margins[0] - tol && u <= length - 2.0 * w - margins[1] + tol && openings.iter().all(|o| u <= o.along - beside(o, w) - w + tol || u >= o.along + o.width + beside(o, w) + w - tol);
    let mut own: Vec<f64> = breaks.to_vec();
    own.sort_by(f64::total_cmp);
    own.dedup_by(|a, b| (*a - *b).abs() < tol);
    if !own.iter().all(|&u| clear(u)) {
        return Err(Refusal::NoUnitJoint);
    }
    let lines = (length / bay).floor().min(1e7) as usize;
    let beside_openings = openings.iter().flat_map(|o| [o.along - beside(o, w) - w, o.along + o.width + beside(o, w) + w]);
    let mut places: Vec<f64> = (0..=lines).map(|k| shift + k as f64 * bay).chain(beside_openings).filter(|&u| clear(u)).collect();
    places.sort_by(f64::total_cmp);
    places.dedup_by(|a, b| (*a - *b).abs() < tol);
    // a stretch from `lo` to `hi` in as few units as can be, as equal as can be
    let equal = |lo: f64, hi: f64| -> Result<Vec<f64>, Refusal> {
        let inside: Vec<f64> = places.iter().copied().filter(|&u| u > lo + tol && u < hi - tol).collect();
        let nearest = |target: f64| {
            let i = inside.partition_point(|&u| u < target);
            [i.checked_sub(1), Some(i).filter(|&i| i < inside.len())].into_iter().flatten().map(|i| inside[i]).min_by(|a, b| (a - target).abs().total_cmp(&(b - target).abs()))
        };
        let fewest = ((hi - lo - tol) / longest).ceil() as usize;
        for n in fewest.max(2)..=inside.len() + 1 {
            let mut joints: Vec<f64> = (1..n).filter_map(|k| nearest(lo + (hi - lo) * k as f64 / n as f64)).collect();
            joints.dedup_by(|a, b| (*a - *b).abs() < tol);
            let ends: Vec<f64> = once(lo).chain(joints.iter().copied()).chain(once(hi)).collect();
            if ends.windows(2).all(|u| u[1] - u[0] <= longest + tol && u[1] - u[0] >= shortest - tol) {
                return Ok(joints);
            }
        }
        Err(Refusal::NoUnitJoint)
    };
    let preferred: Vec<f64> = framing.lengths.iter().flatten().copied().filter(|l| *l <= longest + tol).collect();
    let mut joints = Vec::new();
    let bounds: Vec<f64> = once(0.0).chain(own.iter().copied()).chain(once(length)).collect();
    for (k, stretch) in bounds.windows(2).enumerate() {
        let (mut at, hi) = (stretch[0], stretch[1]);
        if k > 0 {
            joints.push(at);
        }
        if hi - at < shortest - tol {
            return Err(Refusal::NoUnitJoint);
        }
        while hi - at > longest + tol {
            // the first preferred length a joint can end; where none can, as near under the first
            // of them as a joint can lie
            let fits = |u: f64| u - at >= shortest - tol && hi - u >= shortest - tol;
            let exact = preferred.iter().find_map(|&l| places.iter().copied().find(|&u| (u - at - l).abs() <= tol && fits(u)));
            let next = exact.or_else(|| preferred.iter().find_map(|&l| places.iter().copied().rev().find(|&u| u <= at + l + tol && fits(u))));
            match next {
                Some(u) => {
                    joints.push(u);
                    at = u;
                }
                None => {
                    joints.extend(equal(at, hi)?);
                    break;
                }
            }
        }
    }
    Ok(joints)
}

/// Rectangles `rects` cut at the joints `joints` along (in order), so none crosses one.
fn split(rects: Vec<[f64; 4]>, joints: &[f64]) -> Vec<[f64; 4]> {
    let tol = LINEAR_TOLERANCE;
    let mut cut = Vec::with_capacity(rects.len());
    for mut r in rects {
        for &u in joints {
            if u > r[0] + tol && u < r[2] - tol {
                cut.push([r[0], r[1], u, r[3]]);
                r[0] = u;
            }
        }
        cut.push(r);
    }
    cut
}

/// Rectangles `rects` less the stretches `gaps` along (in order), each left out over its whole
/// height.
fn outside(rects: Vec<[f64; 4]>, gaps: &[Gap]) -> Vec<[f64; 4]> {
    let tol = LINEAR_TOLERANCE;
    let mut left = Vec::with_capacity(rects.len());
    for mut r in rects {
        for g in gaps {
            if g.to <= r[0] + tol || g.from >= r[2] - tol {
                continue;
            }
            if g.from > r[0] + tol {
                left.push([r[0], r[1], g.from, r[3]]);
            }
            r[0] = g.to.min(r[2]);
        }
        if r[2] - r[0] > tol {
            left.push(r);
        }
    }
    left
}

/// A face's line: where the face starts, along it, to its right, and how long and high it is; and
/// how it is laid out, as its [`Span`] says: where the frame's studs start from its start, the
/// width of a cut first board, the backing members in from either end, the stretches left out of
/// it and the stretches its boards leave open.
struct Line {
    origin: DVec3,
    dir: DVec3,
    /// Up the face: the vertical for a standing face, level for a lying one.
    up: DVec3,
    right: DVec3,
    length: f64,
    height: f64,
    phase: f64,
    lead: Option<f64>,
    back: [Option<f64>; 2],
    gaps: Vec<Gap>,
    posts: Vec<(f64, f64)>,
}

/// A member being generated: its centre line as a join member, and the planes its joins trim its
/// ends to, with what they add to it and take out of it.
struct Piece {
    released: bool,
    member: Member,
    start: Option<Plane>,
    end: Option<Plane>,
    additions: Vec<Solid>,
    removals: Vec<Solid>,
}

impl Line {
    /// A point of face `f`: `u` along the line, `v` up it.
    fn at(&self, f: &Face, u: f64, v: f64) -> DVec3 {
        self.origin + self.dir * u + self.up * v + self.right * f.offset
    }

    /// A vertical member of `f` at `u`, its centre line from `from` up to `to`.
    fn vertical(&self, f: &Face, size: DVec2, u: f64, from: f64, to: f64) -> Result<Piece, Refusal> {
        let member = Member { axes: Axes::new(self.at(f, u, from), self.dir, self.up)?, length: to - from, profile: Profile::rectangle(size.x, size.y)? };
        Ok(Piece { released: false, member, start: None, end: None, additions: Vec::new(), removals: Vec::new() })
    }

    /// A horizontal member of `f` at `v`, its centre line from `from` along to `to`.
    fn horizontal(&self, f: &Face, size: DVec2, v: f64, from: f64, to: f64) -> Result<Piece, Refusal> {
        let member = Member { axes: Axes::new(self.at(f, from, v), self.right, self.dir)?, length: to - from, profile: Profile::rectangle(size.y, size.x)? };
        Ok(Piece { released: false, member, start: None, end: None, additions: Vec::new(), removals: Vec::new() })
    }

    /// A panel of face `f`, `du` by `dv` from (`u`, `v`), centred on the face.
    fn panel(&self, f: &Face, u: f64, v: f64, du: f64, dv: f64) -> Result<PartSolid, Refusal> {
        let (thickness, material) = f.panel;
        let axes = Axes::new(self.at(f, u, v) - self.right * (thickness / 2.0), self.dir, self.right)?;
        let p = DVec2::new;
        let face = Profile::new(vec![p(0.0, 0.0), p(du, 0.0), p(du, dv), p(0.0, dv)], Vec::new())?;
        Ok(PartSolid { class: "IfcPlate", solid: Solid::extrude(&face, &axes, thickness)?, material: material.map(str::to_string) })
    }

    /// Framed face `f`, stretch by stretch between its gaps and unit by unit (split at `joints`
    /// when its framing is made in units): its plates, its end studs, its openings each between
    /// its king studs, the studs and noggins between those, and the cells between all of them,
    /// inside the face.
    #[allow(clippy::too_many_arguments)]
    fn framed(&self, f: &Face, framing: Framing, size: DVec2, material: Option<&str>, openings: &[Opening], joints: &[f64], parts: &mut Vec<PartSolid>) -> Result<(), Refusal> {
        let mut openings: Vec<&Opening> = openings.iter().collect();
        openings.sort_by(|a, b| a.along.total_cmp(&b.along));
        let mut frame = Frame { line: self, face: f, size, members: Vec::new(), cells: Vec::new(), plates: (framing.bottom_plates, framing.top_plates) };
        let tol = LINEAR_TOLERANCE;
        // the system's own frame is cut at every joint; a framed layer only where it is made in units
        let joints = if framing.unit.is_some() || f.offset == 0.0 { joints } else { &[] };
        for s in stretches(self.length, self.back, &self.gaps) {
            let between = joints.iter().copied().filter(|&u| u > s.lo + tol && u < s.hi - tol);
            let ends: Vec<f64> = once(s.lo).chain(between).chain(once(s.hi)).collect();
            for (k, unit) in ends.windows(2).enumerate() {
                let (start, end) = (unit[0], unit[1]);
                let inside: Vec<&Opening> = openings.iter().copied().filter(|o| o.along > start && o.along < end).collect();
                let posts: Vec<(f64, f64)> = self.posts.iter().copied().filter(|p| p.0 > start && p.1 < end).collect();
                // the backing members stand at the stretch's ends: in its first unit and in its last
                let back = [s.back[0].filter(|_| k == 0), s.back[1].filter(|_| k + 2 == ends.len())];
                frame.unit(framing, start, end, &inside, &posts, back)?;
            }
        }
        for m in &frame.members {
            parts.push(PartSolid { class: "IfcMember", solid: join::finish(&m.member, None, None, &[], &[])?, material: material.map(str::to_string) });
        }
        // an air cavity between the members is no part
        for c in frame.cells.iter().filter(|_| f.panel.1 != Some("air")) {
            parts.push(self.panel(f, c[0], c[1], c[2] - c[0], c[3] - c[1])?);
        }
        Ok(())
    }

    fn generate(&self, f: &Face, openings: &[Opening], joints: &[f64], parts: &mut Vec<PartSolid>) -> Result<(), Refusal> {
        if let (Some(framing), Some((size, material))) = (f.framing, f.member) {
            return self.framed(f, framing, size, material, openings, joints, parts);
        }
        self.grid(f, openings, joints, parts)
    }
}

impl Frame<'_> {
    /// One unit of a frame, from `start` along to `end`, with `openings` in it (in order): its
    /// plates (those of a cold-formed frame or of a layer stopping at the doors), its end studs, and between them each
    /// opening between its king studs, filled between. A member stands `back` in from its start
    /// or from its end where a board's edge needs one, with a pocket between it and the end stud;
    /// and one either side of each of the stretches `posts` that the boards leave open, the pocket
    /// between the two filled as any bay.
    #[allow(clippy::too_many_arguments)]
    fn unit(&mut self, framing: Framing, start: f64, end: f64, openings: &[&Opening], posts: &[(f64, f64)], back: [Option<f64>; 2]) -> Result<(), Refusal> {
        let w = self.size.x;
        let height = self.line.height;
        let (bottom, top) = (f64::from(framing.bottom_plates) * w, height - f64::from(framing.top_plates) * w);
        let frame = self;
        // the plate of the timber frame itself runs through under a door; the track of a cold-formed
        // one and the battens of a layer stop at it
        let stops = frame.face.gauge.is_some() || frame.face.offset != 0.0;
        for k in 0..framing.bottom_plates {
            let v = (f64::from(k) + 0.5) * w;
            let mut from = start;
            for o in openings.iter().filter(|o| stops && is_door(o)) {
                frame.track(v, from, o.along, w, k + 1 == framing.bottom_plates)?;
                from = o.along + o.width;
            }
            frame.track(v, from, end, w, k + 1 == framing.bottom_plates)?;
        }
        for k in 0..framing.top_plates {
            // over the end studs, or between them
            let inset = if framing.top_between { w } else { 0.0 };
            frame.rail(height - (f64::from(k) + 0.5) * w, start + inset, end - inset, w)?;
        }
        let ends_at = if framing.top_between { height } else { top };
        frame.stud(start + w / 2.0, bottom, ends_at)?;
        let mut from = start + w;
        if let Some(d) = back[0] {
            frame.fill(from, start + d, bottom, top)?;
            frame.stud(start + d + w / 2.0, bottom, top)?;
            from = start + d + w;
        }
        // the openings and the stretches the boards leave open, in order along
        let mut stops: Vec<(f64, f64, Option<&Opening>)> = openings.iter().map(|o| (o.along, o.along + o.width, Some(*o))).chain(posts.iter().map(|&(a, b)| (a, b, None))).collect();
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (a, b, opening) in stops {
            let Some(o) = opening else {
                frame.fill(from, a - w, bottom, top)?;
                frame.stud(a - w / 2.0, bottom, top)?;
                frame.fill(a, b, bottom, top)?;
                frame.stud(b + w / 2.0, bottom, top)?;
                from = b + w;
                continue;
            };
            let head = o.sill + o.height;
            let header = header_of(&framing, o);
            let (kings, trimmers) = o.studs_beside();
            let (inner, side) = (f64::from(trimmers) * w, beside(o, w));
            frame.fill(from, a - side, bottom, top)?;
            // the king studs from plate to plate, the trimmers inside them up to the header
            for k in 0..kings {
                let out = inner + (f64::from(k) + 0.5) * w;
                frame.stud(a - out, bottom, top)?;
                frame.post(b + out, bottom, top, true)?;
            }
            for k in 0..trimmers {
                let out = (f64::from(k) + 0.5) * w;
                frame.stud(a - out, bottom, head)?;
                frame.post(b + out, bottom, head, true)?;
                // cripples over the trimmers, so a board's seam on the jamb has timber behind it
                frame.stud(a - out, head + header, top)?;
                frame.post(b + out, head + header, top, true)?;
            }
            frame.rail(head + header / 2.0, a - inner, b + inner, header)?;
            // and cripples between them at the bay's centres
            frame.fill(a, b, head + header, top)?;
            if !is_door(o) {
                frame.rail(o.sill - w / 2.0, a, b, w)?;
                frame.fill(a, b, bottom, o.sill - w)?;
            }
            from = b + side;
        }
        frame.fill(from, back[1].map_or(end - w, |d| end - d - w), bottom, top)?;
        if let Some(d) = back[1] {
            frame.stud(end - d - w / 2.0, bottom, top)?;
            frame.fill(end - d, end - w, bottom, top)?;
        }
        frame.post(end - w / 2.0, bottom, ends_at, true)
    }
}

impl Line {
    /// Opening `o` of this face as the rectangle it takes (`[u0, v0, u1, v1]`) and the solid that
    /// cuts it through the whole of the face.
    fn hole(&self, o: &Opening) -> Result<([f64; 4], Solid), Refusal> {
        let r = [o.along, o.sill.max(0.0), o.along + o.width, o.sill + o.height];
        // a door's hole runs on under the face's foot, so nothing of a member is left there
        let foot = if o.sill <= LINEAR_TOLERANCE { r[1] - 1.0 } else { r[1] };
        let axes = Axes::new(self.origin - self.right, self.dir, self.right)?;
        let ring = vec![DVec2::new(r[0], foot), DVec2::new(r[2], foot), DVec2::new(r[2], r[3]), DVec2::new(r[0], r[3])];
        Ok((r, Solid::extrude(&Profile::new(ring, Vec::new())?, &axes, 2.0)?))
    }

    /// Face `f` on a grid: its members on the grid's lines, joined, and its panels (or boards) in
    /// its bays, cut around `openings` and at the prefab units' `joints`.
    fn grid(&self, f: &Face, openings: &[Opening], joints: &[f64], parts: &mut Vec<PartSolid>) -> Result<(), Refusal> {
        let (_, _, bay, row) = f.division(self.length, self.height);
        let w = f.width();
        // brickwork is carried over an opening by a lintel: whole courses high, bearing either
        // side; it takes the place of the bricks and joints there, as an opening does
        let lintels: Vec<Opening> = match f.lintel.filter(|_| f.framing.is_none() && f.member.is_some() && row > LINEAR_TOLERANCE) {
            Some(rule) => openings
                .iter()
                .filter_map(|o| {
                    let head = o.sill.max(0.0) + o.height;
                    let courses = ((rule.height + w) / row).ceil().max(1.0);
                    // up to where the bricks of its last course would end: the joint over it stays.
                    // In courses far higher than a lintel (elements) it is as high as its rule
                    // says, and the elements over it are cut to fit on it.
                    let high = if row > 2.0 * rule.height { rule.height } else { courses * row - w / 2.0 };
                    let (from, to) = ((o.along - rule.bearing).max(0.0), (o.along + o.width + rule.bearing).min(self.length));
                    (head + high < self.height - LINEAR_TOLERANCE && to - from > LINEAR_TOLERANCE).then_some(Opening { along: from, sill: head, width: to - from, height: high, framing: None })
                })
                .collect(),
            None => Vec::new(),
        };
        let held: Vec<Opening>;
        let openings: &[Opening] = if lintels.is_empty() {
            openings
        } else {
            held = openings.iter().chain(&lintels).copied().collect();
            &held
        };
        for l in &lintels {
            let lintel = self.panel(f, l.along, l.sill, l.width, l.height)?;
            parts.push(PartSolid { class: "IfcBeam", material: Some("concrete".to_string()), ..lintel });
        }
        // where division `i` along is, and row `j` up
        let lines = f.lines(self.length);
        let bays = lines.len() - 1;
        let line = |i: usize| lines[i];
        let ups = f.rows(self.height);
        let rows = ups.len() - 1;
        let up = |j: usize| ups[j];
        // a panel between the lines `w` apart, up to the face's end and head (where boards are
        // cut), cut around the openings and left out of the face's gaps
        let panel = |u: f64, v: f64, du: f64, dv: f64| -> Result<Vec<PartSolid>, Refusal> {
            let (u1, v1) = (u + du.min(self.length - u), v + dv.min(self.height - v));
            // slabs have no joint round the face's edge: they run to it
            let tol = LINEAR_TOLERANCE;
            let edge = |at: bool| if f.whole && at { 0.0 } else { w / 2.0 };
            let r = [u + edge(u < tol), v + edge(v < tol), u1 - edge(u1 > self.length - tol), v1 - edge(v1 > self.height - tol)];
            outside(split(around(r, openings), joints), &self.gaps).into_iter().map(|r| self.panel(f, r[0], r[1], r[2] - r[0], r[3] - r[1])).collect()
        };
        let mut pieces: Vec<Piece> = Vec::new();
        // the joins between members: their kind, the member that runs through (or the first of a
        // mitre) and the one that stops
        let mut joins: Vec<(JoinKind, usize, usize)> = Vec::new();
        let corner = match f.corners {
            Corner::Butt => JoinKind::Butt,
            Corner::Mitre => JoinKind::Mitre,
        };
        let mitred = f.corners == Corner::Mitre;
        // an edge's vertical member reaches the outer faces of the rows' lines at the bottom and the
        // top, unless the corners are mitred, where both members meet on their centre lines
        let span = |edge: bool| if edge && mitred { (0.0, self.height) } else { (-w / 2.0, self.height + w / 2.0) };
        match f.pattern {
            Pattern::Stack => {
                if let Some((size, _)) = f.member {
                    // the vertical members on every division along run through; the horizontal
                    // ones on every division up stop against them, a mitre at the corners
                    // (a face of slabs has none on its edges: the slabs run to them)
                    let mut verticals: Vec<Option<usize>> = Vec::with_capacity(bays + 1);
                    for i in 0..=bays {
                        let on_edge = i == 0 || i == bays;
                        if f.whole && on_edge {
                            verticals.push(None);
                            continue;
                        }
                        let (from, to) = if f.whole { (0.0, self.height) } else { span(on_edge) };
                        // Retain the joint cut on neighbouring rails without emitting
                        // a second solid for the released upright.
                        let mut upright = self.vertical(f, size, line(i), from, to)?;
                        upright.released = f.own.is_some_and(|g| g.released.contains(&(i, None)));
                        pieces.push(upright);
                        verticals.push(Some(pieces.len() - 1));
                    }
                    for i in 0..bays {
                        for j in 0..=rows {
                            let edge_row = j == 0 || j == rows;
                            if (f.whole && edge_row) || f.own.is_some_and(|grid| (j == 0 && grid.open_base) || grid.released.contains(&(i, Some(j)))) {
                                continue;
                            }
                            pieces.push(self.horizontal(f, size, up(j), line(i), line(i + 1))?);
                            let h = pieces.len() - 1;
                            for (k, last) in [(i, i == 0), (i + 1, i + 1 == bays)] {
                                if let Some(v) = verticals[k] {
                                    joins.push((if edge_row && last { corner } else { JoinKind::Butt }, v, h));
                                }
                            }
                        }
                    }
                }
                // boards behind a cut first one start where it ends
                let columns: Vec<(f64, f64)> = match self.lead.filter(|_| f.member.is_none()) {
                    Some(first) => {
                        let whole = ((self.length - first - LINEAR_TOLERANCE) / bay).ceil().clamp(0.0, 1e12) as usize;
                        once((0.0, first)).chain((0..whole).map(|i| (first + i as f64 * bay, bay))).collect()
                    }
                    None if f.member.is_some() => (0..bays).map(|i| (line(i), line(i + 1) - line(i))).collect(),
                    None => (0..bays).map(|i| (i as f64 * bay, bay)).collect(),
                };
                // (an air cavity between the members is no part)
                for (i, (u, du)) in columns.into_iter().enumerate().filter(|_| f.panel.1 != Some("air")) {
                    for j in 0..rows {
                        let (v, dv) = (up(j), if f.member.is_some() { up(j + 1) - up(j) } else { row });
                        match f.own.and_then(|own| own.panel(i, j)) {
                            Some(crate::element::BayPanel::Open) => {}
                            // a closed panel is a cladding of the members' material, a door a leaf
                            Some(crate::element::BayPanel::Solid) => {
                                let material = f.member.and_then(|(_, m)| m).map(str::to_string);
                                parts.extend(panel(u, v, du, dv)?.into_iter().map(|p| PartSolid { class: "IfcCovering", material: material.clone(), ..p }));
                            }
                            Some(crate::element::BayPanel::Door) => parts.extend(panel(u, v, du, dv)?.into_iter().map(|p| PartSolid { class: "IfcDoor", material: None, ..p })),
                            None => parts.extend(panel(u, v, du, dv)?),
                        }
                    }
                }
            }
            bond => {
                // the edges and the rows' lines; the rows' lines stop against the edges, a mitre
                // at the corners
                let mut lines_up: Vec<usize> = Vec::new();
                if let Some((size, _)) = f.member {
                    let (from, to) = span(true);
                    pieces.push(self.vertical(f, size, 0.0, from, to)?);
                    let first = pieces.len() - 1;
                    pieces.push(self.vertical(f, size, self.length, from, to)?);
                    let last = pieces.len() - 1;
                    for j in 0..=rows {
                        pieces.push(self.horizontal(f, size, j as f64 * row, 0.0, self.length)?);
                        let h = pieces.len() - 1;
                        let kind = if j == 0 || j == rows { corner } else { JoinKind::Butt };
                        joins.push((kind, first, h));
                        joins.push((kind, last, h));
                        lines_up.push(h);
                    }
                }
                for j in 0..rows {
                    let v = j as f64 * row;
                    // the divisions of this row as its bond lays it (every bay, shifted half a
                    // bay in every second row, for a stretcher bond); one too close to the one
                    // before it (or to the end) is left out
                    let (shift, units) = bond.course(j, bay);
                    let mut lines = vec![0.0];
                    let (mut u, mut k) = (shift, 0usize);
                    while u < self.length && k <= 4 * (bays + 2) {
                        if u - lines[lines.len() - 1] > w + LINEAR_TOLERANCE && self.length - u > w + LINEAR_TOLERANCE {
                            lines.push(u);
                        }
                        u += units[k % units.len()] * bay;
                        k += 1;
                    }
                    lines.push(self.length);
                    if let Some((size, _)) = f.member {
                        // the joints between the units stop against the rows' lines, so they do
                        // not run through
                        for &u in &lines[1..lines.len() - 1] {
                            pieces.push(self.vertical(f, size, u, j as f64 * row, (j + 1) as f64 * row)?);
                            let joint = pieces.len() - 1;
                            joins.push((JoinKind::Butt, lines_up[j], joint));
                            joins.push((JoinKind::Butt, lines_up[j + 1], joint));
                        }
                    }
                    for pair in lines.windows(2) {
                        parts.extend(panel(pair[0], v, pair[1] - pair[0], row)?);
                    }
                }
            }
        }
        // the joins, as a join element's, through the kernel's join geometry
        for (kind, a, b) in joins {
            let done = join::cuts(kind, &[pieces[a].member.clone(), pieces[b].member.clone()])?;
            let piece = |k: usize| if k == 0 { a } else { b };
            for (k, end, plane) in done.trims {
                let p = &mut pieces[piece(k)];
                match end {
                    MemberEnd::Start => p.start = Some(plane),
                    MemberEnd::End => p.end = Some(plane),
                }
            }
            for (k, solid) in done.additions {
                pieces[piece(k)].additions.push(solid);
            }
            for (k, solid) in done.removals {
                pieces[piece(k)].removals.push(solid);
            }
            parts.extend(done.parts);
        }
        let material = f.member.and_then(|(_, m)| m).map(str::to_string);
        // a face on a grid has its members cut where an opening lies: what is in it is left out,
        // what runs through it ends at it. (A framed face frames its openings instead.)
        let tools: Vec<([f64; 4], Solid)> = if f.framing.is_none() { openings.iter().map(|o| self.hole(o)).collect::<Result<_, _>>()? } else { Vec::new() };
        for p in pieces.into_iter().filter(|piece| !piece.released) {
            let mut solid = join::finish(&p.member, p.start, p.end, &p.additions, &p.removals)?;
            let mut gone = false;
            for (r, tool) in &tools {
                let tol = LINEAR_TOLERANCE;
                let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
                for q in &solid.positions {
                    let at = [(*q - self.origin).dot(self.dir), (*q - self.origin).dot(self.up)];
                    (lo, hi) = ([lo[0].min(at[0]), lo[1].min(at[1])], [hi[0].max(at[0]), hi[1].max(at[1])]);
                }
                if hi[0] <= r[0] + tol || lo[0] >= r[2] - tol || hi[1] <= r[1] + tol || lo[1] >= r[3] - tol {
                    continue;
                }
                if lo[0] >= r[0] - tol && hi[0] <= r[2] + tol && lo[1] >= r[1] - tol && hi[1] <= r[3] + tol {
                    gone = true;
                    break;
                }
                match crate::boolean::boolean(&solid, tool, crate::boolean::BooleanOp::Difference) {
                    Ok(left) => solid = left,
                    Err(Refusal::Empty) => {
                        gone = true;
                        break;
                    }
                    Err(refusal) => return Err(refusal),
                }
            }
            if gone {
                continue;
            }
            parts.push(PartSolid { class: "IfcMember", solid, material: material.clone() });
        }
        Ok(())
    }
}

/// Whether an opening is a door: it has no sill.
fn is_door(o: &Opening) -> bool {
    o.sill <= LINEAR_TOLERANCE
}

/// Checks openings against a frame `height` high framed as `framing`, its members `w` wide: each
/// with its king studs in one of the frame's `stretches`, inside its end studs and the members in
/// from them, and clear of the members either side of `posts`; its header under the top plates
/// and, a window, its sill over the bottom plates; their framing apart.
fn framed_openings(stretches: &[Stretch], height: f64, framing: Framing, w: f64, openings: &[Opening], posts: &[(f64, f64)]) -> Result<(), Refusal> {
    let tol = LINEAR_TOLERANCE;
    let (bottom, top) = (f64::from(framing.bottom_plates) * w, height - f64::from(framing.top_plates) * w);
    let mut spans = Vec::with_capacity(openings.len());
    for o in openings {
        if !positive(o.width) || !positive(o.height) || !o.along.is_finite() || !o.sill.is_finite() {
            return Err(Refusal::NotPositive);
        }
        let (from, to) = (o.along - beside(o, w), o.along + o.width + beside(o, w));
        let along = stretches.iter().any(|s| from - w >= s.lo + s.margin(0) - tol && to + w <= s.hi - s.margin(1) + tol) && posts.iter().all(|&(a, b)| to <= a - w + tol || from >= b + w - tol);
        let foot = if is_door(o) { o.sill >= -tol } else { o.sill - w >= bottom - tol };
        let header = header_of(&framing, o);
        if !positive(header) || !along || !foot || o.sill + o.height + header > top + tol {
            return Err(Refusal::OpeningOutside);
        }
        spans.push((from, to));
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    if spans.windows(2).any(|p| p[1].0 < p[0].1 - tol) {
        return Err(Refusal::OpeningsOverlap);
    }
    Ok(())
}

/// Rectangle `r` (`[u0, v0, u1, v1]`) less the openings: for each, the strips beside it, then the
/// pieces below and above it.
fn around(r: [f64; 4], openings: &[Opening]) -> Vec<[f64; 4]> {
    let tol = LINEAR_TOLERANCE;
    let mut rects = vec![r];
    for o in openings {
        let (a, b, s, t) = (o.along, o.along + o.width, o.sill.max(0.0), o.sill + o.height);
        let mut cut = Vec::with_capacity(rects.len() + 3);
        for r in rects {
            if a >= r[2] - tol || b <= r[0] + tol || s >= r[3] - tol || t <= r[1] + tol {
                cut.push(r);
                continue;
            }
            if a > r[0] + tol {
                cut.push([r[0], r[1], a, r[3]]);
            }
            if b < r[2] - tol {
                cut.push([b, r[1], r[2], r[3]]);
            }
            let (u0, u1) = (a.max(r[0]), b.min(r[2]));
            if s > r[1] + tol {
                cut.push([u0, r[1], u1, s]);
            }
            if t < r[3] - tol {
                cut.push([u0, t, u1, r[3]]);
            }
        }
        rects = cut;
    }
    rects
}

/// A framed face being laid out: its members and the cells between them, as rectangles
/// `[u0, v0, u1, v1]` in the face.
struct Frame<'a> {
    line: &'a Line,
    face: &'a Face<'a>,
    size: DVec2,
    members: Vec<Piece>,
    cells: Vec<[f64; 4]>,
    /// How many plates the framing has at its foot and at its head.
    plates: (u8, u8),
}

/// The C section of a cold-formed stud `width` by `depth` of sheet `g`: its web at the side its
/// `x` is negative (or positive, `turned`), its lips at the other.
fn c_section(width: f64, depth: f64, g: Gauge, turned: bool) -> Result<Profile, Refusal> {
    let (w, h, t) = (width / 2.0, depth / 2.0, g.thickness);
    let lip = g.lip.max(t);
    let side = if turned { -1.0 } else { 1.0 };
    let p = |x: f64, y: f64| DVec2::new(side * x, y);
    let mut ring = vec![p(-w, -h), p(w, -h)];
    if lip > t + LINEAR_TOLERANCE {
        ring.extend([p(w, -h + lip), p(w - t, -h + lip)]);
    }
    ring.extend([p(w - t, -h + t), p(-w + t, -h + t), p(-w + t, h - t), p(w - t, h - t)]);
    if lip > t + LINEAR_TOLERANCE {
        ring.extend([p(w - t, h - lip), p(w, h - lip)]);
    }
    ring.extend([p(w, h), p(-w, h)]);
    Profile::new(ring, Vec::new())
}

/// The U section of a cold-formed track `depth` across and `high` of sheet `t` thick: its web
/// where its `y` is positive (or negative, `turned`).
fn u_section(depth: f64, high: f64, t: f64, turned: bool) -> Result<Profile, Refusal> {
    let (d, h) = (depth / 2.0, high / 2.0);
    let side = if turned { -1.0 } else { 1.0 };
    let p = |x: f64, y: f64| DVec2::new(x, side * y);
    Profile::new(vec![p(-d, h), p(d, h), p(d, -h), p(d - t, -h), p(d - t, h - t), p(-d + t, h - t), p(-d + t, -h), p(-d, -h)], Vec::new())
}

impl Frame<'_> {
    /// A stud centred at `u`, from `from` up to `to`, if that is a length.
    fn stud(&mut self, u: f64, from: f64, to: f64) -> Result<(), Refusal> {
        self.post(u, from, to, false)
    }

    /// A stud as [`Self::stud`]; a cold-formed one a C section, its web toward the frame's start
    /// or, `turned`, toward its end. It fits between the flanges of the tracks and is seated in
    /// them: down to the web of the bottom plate it stands on, up to the web of the plate, the
    /// header or the sill it ends under.
    fn post(&mut self, u: f64, from: f64, to: f64, turned: bool) -> Result<(), Refusal> {
        let tol = LINEAR_TOLERANCE;
        if to - from <= tol {
            return Ok(());
        }
        let Some(g) = self.face.gauge else {
            self.members.push(self.line.vertical(self.face, self.size, u, from, to)?);
            return Ok(());
        };
        let (w, seat) = (self.size.x, self.size.x - g.thickness);
        let on_plate = self.plates.0 > 0 && (from - f64::from(self.plates.0) * w).abs() < tol;
        let under_none = (to - self.line.height).abs() < tol;
        let (lo, hi) = (if on_plate { from - seat } else { from }, if under_none { to } else { to + seat });
        let mut piece = self.line.vertical(self.face, self.size, u, lo, hi)?;
        piece.member.profile = c_section(w, self.size.y - 2.0 * g.thickness, g, turned)?;
        self.members.push(piece);
        Ok(())
    }

    /// A horizontal member as [`Self::rail`], a cold-formed one a track open upward when `up`:
    /// the plate the studs stand in.
    fn track(&mut self, v: f64, from: f64, to: f64, high: f64, up: bool) -> Result<(), Refusal> {
        if to - from <= LINEAR_TOLERANCE {
            return Ok(());
        }
        let mut piece = self.line.horizontal(self.face, DVec2::new(high, self.size.y), v, from, to)?;
        if let Some(g) = self.face.gauge {
            // the web at the head of the section, or at its foot when it opens upward
            let head_is_y = piece.member.axes.y.dot(self.line.up) > 0.0;
            piece.member.profile = u_section(self.size.y, high, g.thickness, head_is_y == up)?;
        }
        self.members.push(piece);
        Ok(())
    }

    /// A horizontal member `high` in the face, centred at `v`, from `from` along to `to`, if that
    /// is a length.
    fn rail(&mut self, v: f64, from: f64, to: f64, high: f64) -> Result<(), Refusal> {
        self.track(v, from, to, high, false)
    }

    /// Fills the room between members ending at `lo` and starting at `hi`, from `v0` up to `v1`:
    /// studs at the bay's centres, noggins between them at the rows, and the cells between those.
    fn fill(&mut self, lo: f64, hi: f64, v0: f64, v1: f64) -> Result<(), Refusal> {
        let tol = LINEAR_TOLERANCE;
        if hi - lo <= tol || v1 - v0 <= tol {
            return Ok(());
        }
        let w = self.size.x;
        let studs = inner_lines(lo, hi, self.face.spacing.x, w, self.line.phase);
        for &u in &studs {
            self.stud(u, v0, v1)?;
        }
        let noggins = inner_lines(v0, v1, self.face.spacing.y, w, 0.0);
        let mut edges = vec![lo];
        for &u in &studs {
            edges.extend([u - w / 2.0, u + w / 2.0]);
        }
        edges.push(hi);
        let mut bands = vec![v0];
        for &v in &noggins {
            bands.extend([v - w / 2.0, v + w / 2.0]);
        }
        bands.push(v1);
        // studs that stand against one another have no noggin or cell between them
        for column in edges.chunks(2).filter(|c| c[1] - c[0] > tol) {
            for &v in &noggins {
                self.rail(v, column[0], column[1], w)?;
            }
            for band in bands.chunks(2).filter(|b| b[1] - b[0] > tol) {
                self.cells.push([column[0], band[0], column[1], band[1]]);
            }
        }
        Ok(())
    }
}

/// The centres of the members `w` wide a frame needs between an edge member ending at `lo` and one
/// starting at `hi`: one at every multiple of `pitch` from `phase`, where the frame starts (the
/// face's foot, up it). A line on an edge member needs none; a member that would overlap one
/// stands against it instead, unless there is no room for it.
fn inner_lines(lo: f64, hi: f64, pitch: f64, w: f64, phase: f64) -> Vec<f64> {
    let tol = LINEAR_TOLERANCE;
    let mut lines: Vec<f64> = Vec::new();
    if hi - lo < w {
        return lines;
    }
    let first = ((lo - phase) / pitch).floor() as i64 + 1;
    for k in first.. {
        let at = phase + k as f64 * pitch;
        if at >= hi - tol {
            break;
        }
        if at <= lo + tol {
            continue;
        }
        let at = at.clamp(lo + w / 2.0, hi - w / 2.0);
        if lines.last().is_some_and(|&last| at - last < w - tol) {
            continue;
        }
        lines.push(at);
    }
    lines
}

#[cfg(test)]
mod tests;
