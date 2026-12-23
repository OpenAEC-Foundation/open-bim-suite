//! The steel connections a frame asks for: where its steel members meet, and what joins them
//! there. A model drawn member by member has its beams and columns but no connections; this
//! finds every place two steel members meet and proposes the connection a detailer would put
//! there, with sizes that follow from the profiles.
//!
//! - **Where members meet** ([`Meeting`]): an end of one on the span of another (a beam on a
//!   column's flange or web, a secondary beam on a main beam), two ends at a corner (a knee),
//!   two ends in one line (a splice), and a column's foot on what it stands on.
//! - **What joins them** follows the trade's habit: a beam on a column's flange and a knee get
//!   an end plate (rigid), a beam on a web gets a fin plate (a hinge), members in one line a
//!   splice, a column's foot a base plate.
//! - **The sizes** ([`end_plate`], [`fin_plate`], [`base_plate`]) follow the profile's depth and
//!   its thicknesses, and keep the least edge and pitch distances of bolts in their holes
//!   ([`spacing`]). They are a detailer's starting sizes, not a checked design: the forces in
//!   the frame are not known here.
//!
//! [`Model::connect_frame`] adds what is proposed, each as a connection of the model, and says
//! what it could not make and why.

use crate::element::{ConnectionDef, ConnectionKind, Element, PlanarDef, PlanarForm, Shape};
use crate::join::{BasePlate, EndPlate, FinPlate, Gusset, Member};
use crate::model::Model;
use crate::profile::ProfileDef;
use crate::{ElementId, Refusal};
use bim_library::ProfileShape;
use glam::{DVec2, DVec3};

/// How two steel members meet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Meeting {
    /// A beam's end on the flange of a column that runs through.
    OnFlange,
    /// A beam's end on the web of a column that runs through.
    OnWeb,
    /// A member's end on the span of a beam that runs through.
    OnBeam,
    /// Two ends at a corner: a column's head and a rafter's or a beam's end.
    Knee,
    /// Two ends in one line.
    InLine,
    /// A column's foot on what it stands on.
    Foot,
    /// A brace's end (a member that runs neither level nor upright) on a column or a beam.
    Brace,
}

impl Meeting {
    /// What the connection made there is called.
    pub fn name(self) -> &'static str {
        match self {
            Meeting::OnFlange | Meeting::Knee => "End plate",
            Meeting::OnWeb | Meeting::OnBeam => "Fin plate",
            Meeting::InLine => "Splice",
            Meeting::Foot => "Base plate",
            Meeting::Brace => "Gusset plate",
        }
    }
}

/// A connection the frame asks for: the member that runs through (or is stood on), the one that
/// ends there, what joins them and where.
#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    pub primary: ElementId,
    pub secondary: ElementId,
    pub kind: ConnectionKind,
    pub meeting: Meeting,
    pub at: DVec3,
    /// The plain join (a butt, a mitre) the two have already, which the connection takes the
    /// place of: a model drawn member by member joins its members so as they are drawn.
    pub replaces: Option<ElementId>,
}

/// The sizes of a steel section a connection is sized by (metres): its depth, its width, its web
/// and its flange, and whether it has a web a plate can be bolted through (an I or a channel).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Section {
    pub depth: f64,
    pub width: f64,
    pub web: f64,
    pub flange: f64,
    pub root: f64,
    pub open: bool,
}

impl Section {
    /// The section of a catalogue profile; none for a profile that is no steel section.
    pub fn of(profile: &ProfileDef) -> Option<Self> {
        let ProfileDef::Catalogue { shape, .. } = profile else { return None };
        Some(match *shape {
            ProfileShape::I { h, b, tw, tf, r, .. } | ProfileShape::U { h, b, tw, tf, r, .. } => Section { depth: h, width: b, web: tw, flange: tf, root: r, open: true },
            ProfileShape::T { h, b, tw, tf, r } => Section { depth: h, width: b, web: tw, flange: tf, root: r, open: false },
            ProfileShape::L { h, b, t, .. } => Section { depth: h, width: b, web: t, flange: t, root: 0.0, open: false },
            ProfileShape::Rhs { h, b, t, .. } => Section { depth: h, width: b, web: t, flange: t, root: 0.0, open: false },
            ProfileShape::Ledge { h, b, web, .. } => Section { depth: h, width: b, web, flange: h, root: 0.0, open: false },
            ProfileShape::Chs { d, t } => Section { depth: d, width: d, web: t, flange: t, root: 0.0, open: false },
            ProfileShape::Rectangle { width, depth } => Section { depth, width, web: width, flange: depth, root: 0.0, open: false },
            ProfileShape::Polygon { .. } => {
                let size = shape.size();
                Section { depth: size.y, width: size.x, web: size.x, flange: size.y, root: 0.0, open: false }
            }
            ProfileShape::Circle { diameter } => Section { depth: diameter, width: diameter, web: diameter, flange: diameter, root: 0.0, open: false },
        })
    }
}

/// `v` rounded up to a whole `step`.
fn up(v: f64, step: f64) -> f64 {
    ((v / step) - 1e-9).ceil() * step
}

/// The bolt a section of `depth` is fastened with, and its hole: M16 under 200 mm, M20 under
/// 450 mm, M24 from there; the hole 2 mm wider.
pub fn bolt(depth: f64) -> (f64, f64) {
    let d = if depth < 0.2 { 0.016 } else if depth < 0.45 { 0.020 } else { 0.024 };
    (d, d + 0.002)
}

/// The end plate of a member with `section`: as thick as its flange and at least 10 mm, in whole
/// 5 mm; two rows of two bolts, three from 300 mm deep and four from 500 mm; reaching past the
/// profile three holes wide, in whole 10 mm, so a bolt stands a hole and a half from the edges.
pub fn end_plate(section: Section) -> EndPlate {
    let (bolt, hole) = bolt(section.depth);
    EndPlate {
        thickness: up(section.flange.max(0.01), 0.005).min(0.03),
        margin: up(3.0 * hole, 0.01).max(0.06),
        bolt,
        hole,
        rows: if section.depth < 0.3 { 2 } else if section.depth < 0.5 { 3 } else { 4 },
        follows_profile: false,
        weld: throat(section.flange.min(up(section.flange.max(0.01), 0.005))),
    }
}

/// The throat of a fillet weld on steel `thin` thick: half of it, in whole millimetres, 3 mm at
/// least and 8 at most.
pub fn throat(thin: f64) -> f64 {
    up(0.5 * thin, 0.001).clamp(0.003, 0.008)
}

/// The fin plate of a member with `section`: as thick as its web and at least 8 mm, in whole
/// 2 mm; M20 bolts 80 mm apart from 200 mm deep where two fit on the flat of the web, else M16
/// bolts 60 mm apart; as many as fit, six at most. None where fewer than two fit: one bolt is no
/// connection.
pub fn fin_plate(section: Section) -> Option<FinPlate> {
    let flat = section.depth - 2.0 * (section.flange + section.root);
    let rows = |edge: f64| ((flat / (2.0 * edge)) + 1e-9).floor().min(6.0);
    let (bolt, edge) = if section.depth >= 0.2 && rows(0.04) >= 2.0 { (0.020, 0.04) } else { (0.016, 0.03) };
    (section.open && rows(edge) >= 2.0).then(|| FinPlate { thickness: up(section.web.max(0.008), 0.002), gap: 0.01, edge, bolt, hole: bolt + 0.002, rows: rows(edge) as u32, weld: throat(up(section.web.max(0.008), 0.002)) })
}

/// The gusset plate of a brace with `section`: as thick as its web and at least 8 mm, in whole
/// 2 mm; the bolt its depth asks for, two of them and three from 200 mm deep, twice their
/// diameter from the ends and four times apart; the brace 20 mm from the face.
pub fn gusset(section: Section) -> Gusset {
    let (bolt, hole) = bolt(section.depth);
    let thickness = up(section.web.max(0.008), 0.002).min(0.02);
    Gusset { thickness, gap: 0.02, edge: 2.0 * bolt, bolt, hole, rows: if section.depth < 0.2 { 2 } else { 3 }, weld: throat(thickness) }
}

/// The base plate of a column with `section`: one and a half times as thick as its flange and at
/// least 20 mm, in whole 5 mm, on 30 mm of grout with four M24 anchors; a column under 160 mm
/// deep stands on 15 mm with M20 anchors.
pub fn base_plate(section: Section) -> BasePlate {
    if section.depth < 0.16 {
        return BasePlate { thickness: 0.015, margin: 0.07, grout: 0.03, bolt: 0.020, hole: 0.026, length: 0.3, weld: throat(section.flange) };
    }
    BasePlate { thickness: up((1.5 * section.flange).max(0.02), 0.005).min(0.04), weld: throat(section.flange), ..BasePlate::default() }
}

/// What is short in the bolt distances of a connection: from a bolt to an edge at least 1.2
/// times its hole, between bolts at least 2.2 times (the least distances of bolts in a steel
/// plate). Empty when all are kept, and for a connection without bolts.
pub fn spacing(kind: &ConnectionKind) -> Vec<&'static str> {
    let mut short = Vec::new();
    let mut check = |edge: f64, pitch: Option<f64>, hole: f64| {
        if edge < 1.2 * hole - 1e-9 {
            short.push("a bolt stands nearer an edge than 1.2 times its hole");
        }
        if pitch.is_some_and(|p| p < 2.2 * hole - 1e-9) {
            short.push("the bolts stand nearer each other than 2.2 times their hole");
        }
    };
    match kind {
        ConnectionKind::EndPlate(p) | ConnectionKind::Splice(p) => check(p.margin / 2.0, None, p.hole),
        ConnectionKind::FinPlate(p) => check(p.edge, Some(2.0 * p.edge), p.hole),
        ConnectionKind::Gusset(p) => check(p.edge, Some(2.0 * p.edge), p.hole),
        ConnectionKind::BasePlate(p) => check(p.margin / 2.0, None, p.hole),
        _ => {}
    }
    short
}

/// A steel member of the model: its element, its frame and its section.
struct Steel {
    id: ElementId,
    member: Member,
    section: Section,
    level: Option<String>,
}

impl Steel {
    fn upright(&self) -> bool {
        self.member.axes.z.z.abs() > 0.9
    }

    /// A brace: it runs neither level nor upright (more than some 9° off both), and is an angle,
    /// a tube or a bar, or an I or a channel steeper than some 25°: one that slopes less is a
    /// rafter, which ends on a plate as a beam does.
    fn brace(&self) -> bool {
        let slope = self.member.axes.z.z.abs();
        !self.upright() && slope > 0.15 && (!self.section.open || slope > 0.42)
    }

    /// Its two ends, each with the direction from it into the member.
    fn ends(&self) -> [(DVec3, DVec3); 2] {
        [(self.member.start(), self.member.axes.z), (self.member.end(), -self.member.axes.z)]
    }

    /// How far along it (0 at its start, 1 at its end) the point nearest `q` on its axis lies,
    /// and how far `q` is from that point.
    fn nearest(&self, q: DVec3) -> (f64, f64) {
        let along = ((q - self.member.start()).dot(self.member.axes.z) / self.member.length).clamp(0.0, 1.0);
        (along, q.distance(self.member.start() + self.member.axes.z * (along * self.member.length)))
    }

    /// How far a point may lie from its axis and still be on it: its profile's reach and a little.
    fn reach(&self) -> f64 {
        self.section.depth.max(self.section.width) / 2.0 + 0.05
    }
}

/// How near its end a point on a member's axis counts as at that end (metres along it).
const AT_END: f64 = 0.05;

fn steel_members(model: &Model) -> Vec<Steel> {
    model
        .iter()
        .filter_map(|e| {
            let Shape::Linear(l) = e.shape_in_project(&model.grid) else { return None };
            if !l.role.is_member() {
                return None;
            }
            Some(Steel { id: e.id, section: Section::of(&l.profile)?, member: Member::of(&l).ok()?, level: e.level.clone() })
        })
        .collect()
}

/// The join of the model between `a` and `b`, if there is one (a cut is no join), and whether it
/// is a plain one that only trims them (a butt, a mitre): that one a steel connection replaces.
fn joint(model: &Model, a: ElementId, b: ElementId) -> Option<(ElementId, bool)> {
    model.connections_of(a).find_map(|e| match &e.shape {
        Shape::Connection(c) if c.kind != ConnectionKind::Cut && c.joins(b) => Some((e.id, c.others.is_empty() && matches!(c.kind, ConnectionKind::Butt | ConnectionKind::Mitre | ConnectionKind::ButtToProfile))),
        _ => None,
    })
}

/// Whether a connection that is more than a plain join joins `a` and `b` already.
fn joined(model: &Model, a: ElementId, b: ElementId) -> bool {
    joint(model, a, b).is_some_and(|(_, plain)| !plain)
}

/// The connections the steel members of `model` ask for, where none joins them yet: every
/// meeting once, in the order of the members.
pub fn propose(model: &Model) -> Vec<Proposal> {
    let steel = steel_members(model);
    let mut proposals: Vec<Proposal> = Vec::new();
    let taken = |proposals: &[Proposal], a: ElementId, b: ElementId| proposals.iter().any(|p| (p.primary, p.secondary) == (a, b) || (p.primary, p.secondary) == (b, a));
    for s in &steel {
        for (q, into) in s.ends() {
            // a brace ends on one gusset: on the column there, else on the first member it meets
            if s.brace() {
                let meets = |p: &&Steel| p.id != s.id && !p.brace() && p.nearest(q).1 <= p.reach() && into.dot(p.member.axes.z).abs() < 0.985 && !joined(model, p.id, s.id) && !taken(&proposals, p.id, s.id);
                let on = steel.iter().filter(meets).find(|p| p.upright()).or_else(|| steel.iter().find(meets));
                if let Some(p) = on {
                    proposals.push(Proposal { primary: p.id, secondary: s.id, kind: ConnectionKind::Gusset(gusset(s.section)), meeting: Meeting::Brace, at: q, replaces: None });
                }
                continue;
            }
            for p in steel.iter().filter(|p| p.id != s.id && !p.brace()) {
                let (along, off) = p.nearest(q);
                if off > p.reach() || joined(model, p.id, s.id) || taken(&proposals, p.id, s.id) {
                    continue;
                }
                let from_end = along.min(1.0 - along) * p.member.length;
                let parallel = into.dot(p.member.axes.z).abs() > 0.999;
                let proposal = if from_end > AT_END {
                    // an end on the span of a member that runs through
                    if parallel {
                        continue;
                    }
                    let web = into.dot(p.member.axes.x).abs() > into.dot(p.member.axes.y).abs();
                    let meeting = match (p.upright(), p.section.open && web) {
                        (true, true) => Meeting::OnWeb,
                        (true, false) => Meeting::OnFlange,
                        (false, _) => Meeting::OnBeam,
                    };
                    let kind = match meeting {
                        // a post on a beam, or a member without a web to bolt through, ends on a plate
                        Meeting::OnFlange => Some(ConnectionKind::EndPlate(end_plate(s.section))),
                        _ if s.upright() || !s.section.open => Some(ConnectionKind::EndPlate(end_plate(s.section))),
                        _ => fin_plate(s.section).map(ConnectionKind::FinPlate),
                    };
                    let Some(kind) = kind else { continue };
                    Proposal { primary: p.id, secondary: s.id, kind, meeting, at: q, replaces: None }
                } else if steel.iter().any(|t| t.id != p.id && t.id != s.id && { let (along, off) = t.nearest(q); off <= t.reach() && along.min(1.0 - along) * t.member.length > AT_END }) {
                    // two ends at a member that runs through there: each is joined to that one
                    continue;
                } else if parallel {
                    Proposal { primary: p.id.min(s.id), secondary: p.id.max(s.id), kind: ConnectionKind::Splice(end_plate(s.section)), meeting: Meeting::InLine, at: q, replaces: None }
                } else {
                    // a corner: the column runs through, the other ends on it
                    let (through, ending) = if s.upright() && !p.upright() { (s, p) } else { (p, s) };
                    Proposal { primary: through.id, secondary: ending.id, kind: ConnectionKind::EndPlate(end_plate(ending.section)), meeting: Meeting::Knee, at: q, replaces: None }
                };
                proposals.push(proposal);
            }
        }
    }
    // the feet: a column's lower end on a member that is no steel, or on a slab
    for column in steel.iter().filter(|s| s.upright()) {
        let foot = if column.member.start().z <= column.member.end().z { column.member.start() } else { column.member.end() };
        let under = model.iter().find(|e| {
            if steel.iter().any(|s| s.id == e.id) || joined(model, e.id, column.id) {
                return false;
            }
            match e.shape_in_project(&model.grid) {
                Shape::Linear(l) if l.role.is_member() => {
                    let top = if l.start.z >= l.end.z { l.start } else { l.end };
                    (top - foot).truncate().length() < 0.1 && (top.z - foot.z).abs() < 0.1
                }
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, top, slope: None, .. }, .. }) => (top - foot.z).abs() < 0.1 && inside(&outline, foot.truncate()),
                _ => false,
            }
        });
        if let Some(under) = under {
            proposals.push(Proposal { primary: under.id, secondary: column.id, kind: ConnectionKind::BasePlate(base_plate(column.section)), meeting: Meeting::Foot, at: foot, replaces: None });
        }
    }
    for proposal in &mut proposals {
        proposal.replaces = joint(model, proposal.primary, proposal.secondary).map(|(id, _)| id);
    }
    proposals
}

/// Whether `q` lies inside `outline` (an even number of its edges to the right of it: outside).
fn inside(outline: &[DVec2], q: DVec2) -> bool {
    let n = outline.len();
    (0..n).filter(|&i| {
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        (a.y > q.y) != (b.y > q.y) && q.x < a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x)
    }).count() % 2 == 1
}

/// What [`Model::connect_frame`] did: the connections it made, each with how its members meet,
/// and what it proposed but the model refused, with the reason.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Connected {
    pub made: Vec<(ElementId, Meeting)>,
    pub refused: Vec<(Proposal, Refusal)>,
}

impl Model {
    /// Joins the steel frame: adds every connection [`propose`] asks for, named after what it is
    /// and on the level of the member it ends. One the model refuses (a shape it cannot cut) is
    /// left out and told; the others are made all the same.
    pub fn connect_frame(&mut self) -> Connected {
        let mut done = Connected::default();
        for proposal in propose(self) {
            let level = self.get(proposal.secondary).and_then(|e| e.level.clone()).or_else(|| steel_members(self).into_iter().find(|s| s.id == proposal.primary).and_then(|s| s.level));
            let grid = self.grid;
            let connection = Shape::Connection(ConnectionDef::new(proposal.kind, proposal.primary, proposal.secondary));
            // a plain join between the two becomes the connection: the same element, renamed
            let made = match proposal.replaces.and_then(|id| self.get(id).cloned()) {
                Some(mut plain) => {
                    plain.shape = connection;
                    plain.name = proposal.meeting.name().to_string();
                    let id = plain.id;
                    self.replace(plain).map(|()| id)
                }
                None => self.add(Element::in_project(&grid, proposal.meeting.name(), level, connection)),
            };
            match made {
                Ok(id) => done.made.push((id, proposal.meeting)),
                Err(why) => done.refused.push((proposal, why)),
            }
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::LinearDef;
    use crate::tile::TileGrid;

    fn steel(start: [f64; 3], end: [f64; 3], profile: &str) -> Shape {
        Shape::Linear(LinearDef { start: DVec3::from(start), end: DVec3::from(end), profile: ProfileDef::steel(profile).unwrap(), roll: 0.0, role: Default::default() })
    }

    fn add(model: &mut Model, shape: Shape) -> ElementId {
        let grid = model.grid;
        model.add(Element::in_project(&grid, "e", None, shape)).unwrap()
    }

    fn section(profile: &str) -> Section {
        Section::of(&ProfileDef::steel(profile).unwrap()).unwrap()
    }

    #[test]
    fn the_sizes_follow_the_profile_and_keep_the_bolt_distances() {
        // an IPE 300: flange 10.7, web 7.1, root 15
        let plate = end_plate(section("IPE 300"));
        assert_eq!((plate.thickness, plate.bolt, plate.hole, plate.rows, plate.margin), (0.015, 0.020, 0.022, 3, 0.07));
        let fin = fin_plate(section("IPE 300")).unwrap();
        // 300 − 2 × (10.7 + 15) = 248.6 flat: three bolts 80 apart
        assert_eq!((fin.thickness, fin.bolt, fin.edge, fin.rows), (0.008, 0.020, 0.04, 3));
        // a small beam takes smaller bolts, closer together
        let small = fin_plate(section("IPE 160")).unwrap();
        assert_eq!((small.bolt, small.edge, small.rows), (0.016, 0.03, 2));
        // an IPE 200 has 159 mm of flat web: two M20 bolts do not fit, two M16 bolts do
        let between = fin_plate(section("IPE 200")).unwrap();
        assert_eq!((between.bolt, between.rows), (0.016, 2));
        // too shallow for two bolts: no fin plate; a tube has no web to bolt through
        assert_eq!(fin_plate(section("IPE 100")), None);
        assert!(bim_library::profile::steel_profiles().iter().filter(|p| matches!(p.shape, ProfileShape::Rhs { .. } | ProfileShape::Chs { .. })).all(|p| fin_plate(Section::of(&ProfileDef::steel(&p.designation).unwrap()).unwrap()).is_none()));
        // a heavy column stands on a thicker plate
        assert_eq!(base_plate(section("HEB 300")).thickness, 0.03);
        assert_eq!(base_plate(section("HEA 140")).bolt, 0.020);
        // every size made for every section of the library keeps the bolt distances
        for p in bim_library::profile::steel_profiles() {
            let s = Section::of(&ProfileDef::steel(&p.designation).unwrap()).unwrap();
            let kinds = [Some(ConnectionKind::EndPlate(end_plate(s))), fin_plate(s).map(ConnectionKind::FinPlate), Some(ConnectionKind::BasePlate(base_plate(s)))];
            for kind in kinds.into_iter().flatten() {
                assert!(spacing(&kind).is_empty(), "{}: {kind:?} {:?}", p.designation, spacing(&kind));
            }
        }
        // and a plate with its bolts too near the edge is told
        assert_eq!(spacing(&ConnectionKind::FinPlate(FinPlate { edge: 0.02, ..FinPlate::default() })).len(), 2);
    }

    /// A portal of two bays: three columns on a slab, two main beams between them, a secondary
    /// beam on the first main beam, and a tie into the web of the middle column.
    fn portal() -> (Model, [ElementId; 8]) {
        let mut m = Model::new(TileGrid::default());
        let slab = add(&mut m, Shape::Planar(PlanarDef {
            form: PlanarForm::Slab { outline: vec![DVec2::new(-1.0, -5.0), DVec2::new(11.0, -5.0), DVec2::new(11.0, 5.0), DVec2::new(-1.0, 5.0)], holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None },
            thickness: 0.3,
            openings: Vec::new(),
            build_up: None,
        }));
        // the columns' webs lie in the plane of the portal (y = 0): rolled a quarter, so a beam
        // along x lands on a flange
        let column = |m: &mut Model, x: f64| {
            let grid = m.grid;
            m.add(Element::in_project(&grid, "column", None, Shape::Linear(LinearDef { start: DVec3::new(x, 0.0, 0.0), end: DVec3::new(x, 0.0, 4.0), profile: ProfileDef::steel("HEA 200").unwrap(), roll: std::f64::consts::FRAC_PI_2, role: Default::default() }))).unwrap()
        };
        let (a, b, c) = (column(&mut m, 0.0), column(&mut m, 5.0), column(&mut m, 10.0));
        // a beam ends on the head of the first column (a knee) and on the span of the middle one
        let first = add(&mut m, steel([0.0, 0.0, 4.0], [5.0, 0.0, 3.0], "IPE 300"));
        let second = add(&mut m, steel([5.0, 0.0, 3.0], [10.0, 0.0, 3.0], "IPE 300"));
        let secondary = add(&mut m, steel([7.5, 0.0, 3.0], [7.5, 4.0, 3.0], "IPE 200"));
        let tie = add(&mut m, steel([5.0, 0.0, 2.0], [5.0, 4.0, 2.0], "IPE 160"));
        (m, [slab, a, b, c, first, second, secondary, tie])
    }

    #[test]
    fn a_frame_gets_the_connection_that_fits_every_place_its_members_meet() {
        let (m, [slab, a, b, c, first, second, secondary, tie]) = portal();
        let proposals = propose(&m);
        let found = |primary: ElementId, secondary: ElementId| proposals.iter().find(|p| (p.primary, p.secondary) == (primary, secondary)).map(|p| (p.meeting, p.kind.clone()));
        let plate = |profile: &str| ConnectionKind::EndPlate(end_plate(section(profile)));
        // the first beam: a knee on the head of column a, and on the flange of column b
        assert_eq!(found(a, first), Some((Meeting::Knee, plate("IPE 300"))));
        assert_eq!(found(b, first), Some((Meeting::OnFlange, plate("IPE 300"))));
        assert_eq!(found(b, second), Some((Meeting::OnFlange, plate("IPE 300"))));
        assert_eq!(found(c, second), Some((Meeting::OnFlange, plate("IPE 300"))));
        // the secondary beam on the main beam, and the tie into the web of column b: fin plates
        assert_eq!(found(second, secondary), Some((Meeting::OnBeam, ConnectionKind::FinPlate(fin_plate(section("IPE 200")).unwrap()))));
        assert_eq!(found(b, tie), Some((Meeting::OnWeb, ConnectionKind::FinPlate(fin_plate(section("IPE 160")).unwrap()))));
        // every column stands on the slab on a base plate
        for column in [a, b, c] {
            assert_eq!(found(slab, column), Some((Meeting::Foot, ConnectionKind::BasePlate(base_plate(section("HEA 200"))))));
        }
        // each meeting once, and the free ends of the secondary beam and the tie get nothing
        assert_eq!(proposals.len(), 9, "{:?}", proposals.iter().map(|p| (p.primary, p.secondary, p.meeting)).collect::<Vec<_>>());
    }

    #[test]
    fn connecting_the_frame_makes_the_connections_once_and_tells_what_it_could_not() {
        let (mut m, [_, a, _, _, first, ..]) = portal();
        let before = m.len();
        let done = m.connect_frame();
        assert_eq!((done.made.len(), done.refused.len()), (9, 0), "{:?}", done.refused);
        assert_eq!(m.len(), before + done.made.len());
        // what was made is a connection of the model, named after what it is, with parts of its own
        let (knee, meeting) = done.made.iter().find(|(id, _)| matches!(&m.get(*id).unwrap().shape, Shape::Connection(c) if (c.primary, c.secondary) == (a, first))).copied().expect("the knee is made");
        assert_eq!((meeting, m.get(knee).unwrap().name.as_str(), m.get(knee).unwrap().class()), (Meeting::Knee, "End plate", "IfcElementAssembly"));
        assert!(!m.evaluate(knee).unwrap().is_empty());
        // a column stands on the slab on its plate and its grout: 50 mm over it
        let (foot, _) = done.made.iter().find(|(_, meeting)| *meeting == Meeting::Foot).copied().expect("a base plate");
        let Shape::Connection(base) = &m.get(foot).unwrap().shape else { panic!() };
        let (lo, _) = m.evaluate(base.secondary).unwrap()[0].solid.bounds();
        assert!((lo.z - 0.05).abs() < 1e-9, "{lo}");
        assert_eq!(m.evaluate(foot).unwrap().iter().filter(|p| p.class == "IfcMechanicalFastener").count(), 4);
        // a second time there is nothing left to join
        assert!(propose(&m).is_empty());
        let again = m.connect_frame();
        assert!(again.made.is_empty());
    }

    #[test]
    fn a_plain_join_becomes_the_connection_and_one_kept_apart_stays_apart() {
        let (mut m, [_, a, b, _, first, second, ..]) = portal();
        // as a model drawn member by member has them: the beam butts on the column
        let butt = add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Butt, a, first)));
        // and two the user keeps apart
        add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Apart, b, second)));
        let before = m.len();
        let done = m.connect_frame();
        assert!(done.refused.is_empty(), "{:?}", done.refused);
        // the butt is the end plate now, the same element; the pair kept apart got none
        assert!(done.made.contains(&(butt, Meeting::Knee)));
        assert!(matches!(&m.get(butt).unwrap().shape, Shape::Connection(c) if matches!(c.kind, ConnectionKind::EndPlate(_))));
        assert_eq!(m.get(butt).unwrap().name, "End plate");
        assert_eq!((done.made.len(), m.len()), (8, before + 7));
    }

    #[test]
    fn a_connection_has_its_welds_as_parts_sized_by_the_steel_they_join() {
        // half the thinner steel, in whole millimetres, between 3 and 8
        assert_eq!((throat(0.0107), throat(0.004), throat(0.03)), (0.006, 0.003, 0.008));
        let (mut m, [_, a, b, _, first, _, _, tie]) = portal();
        let done = m.connect_frame();
        let parts_of = |primary: ElementId, secondary: ElementId| {
            let id = done.made.iter().map(|(id, _)| *id).find(|id| matches!(&m.get(*id).unwrap().shape, Shape::Connection(c) if (c.primary, c.secondary) == (primary, secondary))).unwrap();
            m.evaluate(id).unwrap()
        };
        // the beam on its end plate: a weld along each flange and on each side of the web
        let knee = parts_of(a, first);
        let welds: Vec<_> = knee.iter().filter(|p| p.class == "IfcFastener").collect();
        assert_eq!(welds.len(), 4);
        // along a flange: the width of an IPE 300 (150 mm) of a 6 mm throat: 150 × 6² (mm³)
        let longest = welds.iter().map(|w| w.solid.volume()).fold(0.0, f64::max);
        assert!((welds[0].solid.volume() - 0.15 * 0.006 * 0.006).abs() < 1e-9, "{}", welds[0].solid.volume());
        assert!(longest >= welds[0].solid.volume());
        // the tie's fin plate: a weld on each side of the plate, as long as the plate is high
        let fin = parts_of(b, tie);
        let welds: Vec<_> = fin.iter().filter(|p| p.class == "IfcFastener").collect();
        assert_eq!(welds.len(), 2);
        let plate = fin_plate(section("IPE 160")).unwrap();
        assert!((welds[0].solid.volume() - plate.size().1 * plate.weld * plate.weld).abs() < 1e-9, "{}", welds[0].solid.volume());
    }

    #[test]
    fn a_brace_ends_on_a_gusset_plate_at_each_of_its_ends() {
        let mut m = Model::new(TileGrid::default());
        // a braced bay: two columns, a beam over them, and a brace from the foot of the one to
        // the head of the other
        let column = |m: &mut Model, x: f64| add(m, steel([x, 0.0, 0.0], [x, 0.0, 4.0], "HEA 200"));
        let (a, b) = (column(&mut m, 0.0), column(&mut m, 5.0));
        add(&mut m, steel([0.0, 0.0, 4.0], [5.0, 0.0, 4.0], "IPE 300"));
        let brace = add(&mut m, steel([0.0, 0.0, 0.3], [5.0, 0.0, 3.6], "HEA 100"));
        let proposals = propose(&m);
        let gussets: Vec<_> = proposals.iter().filter(|p| p.meeting == Meeting::Brace).collect();
        // one at each end, on the column there, and nothing else joins the brace
        assert_eq!(gussets.iter().map(|p| (p.primary, p.secondary)).collect::<Vec<_>>(), [(a, brace), (b, brace)]);
        assert_eq!(proposals.iter().filter(|p| p.primary == brace || p.secondary == brace).count(), 2);
        assert_eq!(gussets[0].kind, ConnectionKind::Gusset(gusset(section("HEA 100"))));
        // a rafter of the same section that slopes a little is no brace: it gets a plate on its end
        let rafter = add(&mut m, steel([0.0, 3.0, 4.0], [5.0, 3.0, 5.0], "HEA 100"));
        add(&mut m, steel([0.0, 3.0, 0.0], [0.0, 3.0, 4.0], "HEA 200"));
        assert!(propose(&m).iter().any(|p| p.secondary == rafter && p.meeting == Meeting::Knee));
        m.remove(rafter);
        assert!(spacing(&gussets[0].kind).is_empty());
        let whole = m.evaluate(brace).unwrap()[0].solid.volume();
        let done = m.connect_frame();
        assert!(done.refused.is_empty(), "{:?}", done.refused);
        // each gusset: a plate, two bolts and a weld on each side of the plate, a hinge
        for (id, _) in done.made.iter().filter(|(_, meeting)| *meeting == Meeting::Brace) {
            let parts = m.evaluate(*id).unwrap();
            assert_eq!(parts.iter().map(|p| p.class).collect::<Vec<_>>(), ["IfcPlate", "IfcMechanicalFastener", "IfcMechanicalFastener", "IfcFastener", "IfcFastener"]);
            let Shape::Connection(c) = &m.get(*id).unwrap().shape else { panic!() };
            assert_eq!((c.kind.fixity(), m.get(*id).unwrap().class(), m.get(*id).unwrap().name.as_str()), (Some(crate::Fixity::Pinned), "IfcElementAssembly", "Gusset plate"));
            // the plate stands outside the column: none of it within the column's flange faces
            let (lo, hi) = parts[0].solid.bounds();
            let inside = if c.primary == a { hi.x.min(0.095) - lo.x.max(-0.095) } else { hi.x.min(5.095) - lo.x.max(4.905) };
            assert!(inside < 1e-6, "{lo} {hi}");
        }
        // the brace is cut short at both ends and drilled for its bolts
        assert!(m.evaluate(brace).unwrap()[0].solid.volume() < whole);
    }

    #[test]
    fn members_in_one_line_are_spliced_and_members_apart_are_left() {
        let mut m = Model::new(TileGrid::default());
        let a = add(&mut m, steel([0.0, 0.0, 3.0], [6.0, 0.0, 3.0], "IPE 300"));
        let b = add(&mut m, steel([6.0, 0.0, 3.0], [12.0, 0.0, 3.0], "IPE 300"));
        // a beam that passes a metre over them meets neither
        add(&mut m, steel([3.0, -2.0, 4.0], [3.0, 2.0, 4.0], "IPE 200"));
        // and a timber beam on them is no steel member
        add(&mut m, Shape::Linear(LinearDef { start: DVec3::new(9.0, 0.0, 3.0), end: DVec3::new(9.0, 3.0, 3.0), profile: ProfileDef::Rectangle { width: 0.07, height: 0.2 }, roll: 0.0, role: Default::default() }));
        let proposals = propose(&m);
        assert_eq!(proposals.len(), 1);
        assert_eq!((proposals[0].primary, proposals[0].secondary, proposals[0].meeting), (a, b, Meeting::InLine));
        let done = m.connect_frame();
        assert_eq!((done.made.len(), done.refused.len()), (1, 0), "{:?}", done.refused);
        assert_eq!(m.get(done.made[0].0).unwrap().name, "Splice");
    }
}
