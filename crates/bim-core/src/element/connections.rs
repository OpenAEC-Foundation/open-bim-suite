//! Connections: how two members are joined, how fixed the joint is, the finish of an edge and
//! the join of two lines.

use super::*;

/// How a connection joins its members.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionKind {
    /// The secondary member stops at the face of the primary one, which runs through.
    Butt,
    /// Both members are cut by the plane that halves the angle between them.
    Mitre,
    /// The secondary member runs on to the deepest face of the primary that its section meets
    /// (an I-section's web) and is cut around the rest of the primary's outline: the butt that
    /// follows the first member's profile (see [`crate::join::JoinKind::ButtToProfile`]).
    ButtToProfile,
    /// The primary element cuts its body out of the secondary one (a beam through a wall, a duct
    /// through a slab). Any two elements with a body; the secondary keeps what is left.
    Cut,
    /// A steel end plate: the secondary stops a plate's thickness short of the primary's face,
    /// and a plate against that face is bolted to the primary (see [`crate::join::EndPlate`]).
    EndPlate(crate::join::EndPlate),
    /// A steel fin plate: the secondary stops a gap short of the primary's face, and a plate
    /// welded to that face is bolted through the secondary's web (see [`crate::join::FinPlate`]).
    FinPlate(crate::join::FinPlate),
    /// A steel splice: two members in one line each stop a plate's thickness short of where they
    /// meet, and the plates on their ends are bolted together (sizes as [`crate::join::EndPlate`]).
    Splice(crate::join::EndPlate),
    /// A steel base plate: the secondary (a column) stands on the primary on a plate, a bed of
    /// grout and four anchors (see [`crate::join::BasePlate`]).
    BasePlate(crate::join::BasePlate),
    /// A steel gusset plate: the secondary (a brace) stops short of the primary's face, and a
    /// plate welded to that face in the plane of the two is bolted through the brace (see
    /// [`crate::join::Gusset`]).
    Gusset(crate::join::Gusset),
    /// A connector of the catalogue: one parametric connection of one to four members, of steel,
    /// timber or precast concrete (see [`crate::connector`]). One of a single member (a cap, a
    /// base plate) has it as its primary and its secondary.
    Joint(bim_library::joint::Joint),
    /// A bend between two runs of a building service that meet end to end: both stop short of the
    /// corner and a fitting turns from the one into the other (see [`crate::join::Bend`]).
    Bend(crate::join::Bend),
    /// A tee: a run of a building service that ends on the side of another, which runs through; a
    /// fitting takes its end (see [`crate::join::Tee`]).
    Tee(crate::join::Tee),
    /// Two runs of a building service in one line with different profiles: a fitting goes from
    /// the one into the other (see [`crate::join::Transition`]).
    Transition(crate::join::Transition),
    /// A cap on an open end of a run of a building service (see [`crate::join::Cap`]). It has the
    /// one run as its primary and its secondary.
    Cap(crate::join::Cap),
    /// Two runs of a building service in one line with one profile: a fitting goes round the ends
    /// of both (see [`crate::join::Coupling`]).
    Coupling(crate::join::Coupling),
    /// Made as its steps say ([`ConnectionDef::steps`]), which its type of the library has: the
    /// one connection for what no kind of its own does, whatever its members are of.
    Steps,
    /// The two are not joined where they meet: two building systems that would meet at a corner
    /// or a T junction are each made as they are alone, and two linear members get no join.
    Apart,
}

/// What a connection is to the analysis model: whether it passes a bending moment on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fixity {
    /// A hinge: it passes forces on, no moment.
    Pinned,
    /// It passes moments on.
    Rigid,
    /// It passes moments on and turns with them: a rotational spring (see
    /// [`ConnectionDef::stiffness`]).
    SemiRigid,
}

impl ConnectionKind {
    /// Whether it is a fitting between service runs (a bend, a tee, a transition, a coupling): a body of its
    /// own in the run, where a butt or a mitre is only the way two members are cut.
    pub fn is_fitting(&self) -> bool {
        self.meeting().is_some_and(Meeting::is_fitting)
    }

    /// How it joins its members where that is a butt, a mitre or a fitting; none for the others
    /// (the plates, a cut, members kept apart).
    pub fn meeting(&self) -> Option<Meeting> {
        match self {
            ConnectionKind::Butt => Some(Meeting::Butt),
            ConnectionKind::Mitre => Some(Meeting::Mitre),
            ConnectionKind::ButtToProfile => Some(Meeting::ButtToProfile),
            ConnectionKind::Bend(_) => Some(Meeting::Bend),
            ConnectionKind::Tee(_) => Some(Meeting::Tee),
            ConnectionKind::Transition(_) => Some(Meeting::Transition),
            ConnectionKind::Cap(_) => Some(Meeting::Cap),
            ConnectionKind::Coupling(_) => Some(Meeting::Coupling),
            _ => None,
        }
    }

    /// What a steel connection is to the analysis model: a fin plate is a hinge, an end plate
    /// and a splice pass moments on, and a base plate with its four anchors is taken as a hinge. `None` for a join that is no connection of its own (a butt, a mitre,
    /// a cut).
    pub fn fixity(&self) -> Option<Fixity> {
        match self {
            ConnectionKind::FinPlate(_) | ConnectionKind::BasePlate(_) | ConnectionKind::Gusset(_) => Some(Fixity::Pinned),
            ConnectionKind::EndPlate(_) | ConnectionKind::Splice(_) => Some(Fixity::Rigid),
            ConnectionKind::Joint(j) => {
                use bim_library::joint::{Form, Material, Param, Place};
                match j.form {
                    // what is only an end, no joint
                    Form::Cap | Form::Stiffener => None,
                    // (the wall of a tube bends under its blind bolts)
                    Form::EndPlate if j.blind() => Some(Fixity::Pinned),
                    Form::EndPlate | Form::Welded if matches!(j.place, Place::ColumnFlange | Place::Knee | Place::Line) => Some(Fixity::Rigid),
                    Form::Splice | Form::Socket | Form::Loops => Some(Fixity::Rigid),
                    Form::Cover if j.on(Param::Flanges) => Some(Fixity::Rigid),
                    Form::Rods if j.of == Material::Timber => Some(Fixity::Rigid),
                    _ => Some(Fixity::Pinned),
                }
            }
            _ => None,
        }
    }
}

/// How a planar element's edge is finished where it meets another along a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeFinish {
    /// The connection's primary runs through; the other stops square at its face.
    Square,
    /// Both are cut along the plane through their inner and their outer corner (for two of one
    /// thickness, the plane that halves the angle between them).
    Mitre,
    /// The mitre with its outer corner cut off square to it, at the bevel distance from the
    /// joint ([`LineJoin::bevel`]; by default the thicker element's thickness).
    Bevel,
    /// A half lap of two walls: each keeps half its thickness where they meet. At a corner the
    /// outer half of the primary runs on to the secondary's outer face and its inner half stops at
    /// the inner one, the secondary filling what is left; two in line reach half a thickness past
    /// each other. An end on another wall's side stops there, as a square one.
    Lap,
}

/// The properties of a join where planar elements meet along a line (two walls, a wall and a
/// slab, two slabs), beside its kind. All are optional: a plain line join follows its kind.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct LineJoin {
    /// How the edges are finished. None: by the kind, square for a butt (its primary runs
    /// through), a mitre for every other (bevelled where the corner is too sharp for one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish: Option<EdgeFinish>,
    /// How far from the joint a bevel cuts the mitre off, along it towards its outer corner
    /// (metres, above zero), for a bevel asked for and for a corner too sharp for a mitre alike.
    /// None: the thicker element's thickness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bevel: Option<f64>,
    /// How far apart two walls are kept where they meet (metres, above zero): the joint of prefab
    /// elements, filled unless `open`. None: they touch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
    /// With a gap: the end that stops is square to its own wall, and the filling takes the wedge
    /// that leaves; else it runs parallel to the face it stops at.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub square_end: bool,
    /// The gap is left open: nothing fills it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub open: bool,
    /// How deep the one that stops goes on into the one that runs through, which makes room for it
    /// (metres, above zero): a floor let into a wall. For a square join, without a gap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rebate: Option<f64>,
    /// The layer of the primary's build-up and that of the secondary's that meet each other: the
    /// secondary's goes on through what the primary has before its own, the other layers of the
    /// secondary stop at the primary's face. For a square join of two, without a gap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core: Option<[u8; 2]>,
    /// The end of the wall that runs through a corner is closed by the layer on its outer side,
    /// which goes round the others there. For a square join of two walls.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wrapped: bool,
}

/// A profile along the edge where two planar elements meet (a corner post, a ridge beam, an edge
/// strip): its middle where their middle planes cross. Both make room for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EdgePiece {
    pub profile: crate::ProfileDef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
}

impl LineJoin {
    /// Whether it says nothing beyond the kind (and so is not written).
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    /// The bevel distance for elements whose thicker one is `thicker` thick: the one set, else
    /// that thickness.
    pub fn bevel_distance(&self, thicker: f64) -> f64 {
        self.bevel.unwrap_or(thicker)
    }

    /// Whether what it sets can be: a bevel distance and a gap set are above zero.
    pub fn check(&self) -> Result<(), crate::Refusal> {
        if [self.bevel, self.gap, self.rebate].into_iter().flatten().any(|d| !(d.is_finite() && d > crate::LINEAR_TOLERANCE)) {
            return Err(crate::Refusal::NotPositive);
        }
        if self.enters() && self.gap.is_some() {
            return Err(crate::Refusal::GapAndRebate);
        }
        Ok(())
    }

    /// Gives it gap `gap`, or none; with one the elements no longer go into each other.
    pub fn set_gap(&mut self, gap: Option<f64>) {
        self.gap = gap;
        if gap.is_some() {
            (self.rebate, self.core) = (None, None);
        }
    }

    /// Whether what stops goes on into what runs through.
    pub fn enters(&self) -> bool {
        self.rebate.is_some() || self.core.is_some()
    }

    /// Whether its joint is a body of its own: a gap that is filled.
    pub fn filled(&self) -> bool {
        self.gap.is_some() && !self.open
    }
}

/// A connection between elements: two linear ones joined (butt, mitre), any two with a body where
/// one cuts the other, planar elements where they meet along a line (two walls, a wall and a
/// slab, two slabs: see [`LineJoin`]), or two framed building systems where they meet at an edge
/// (a corner or a T junction): butt, the primary running through at a corner, or apart.
///
/// Its members are its primary, its secondary and its further members (`others`): a connection
/// of three or more walls meeting at one point names them all, the primary running through where
/// its finish is square. Linear junctions name their spine first, then all branches at one station. A connection read from a file
/// written before further members or line join properties existed reads with none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectionDef {
    pub kind: ConnectionKind,
    pub primary: ElementId,
    pub secondary: ElementId,
    /// Its members after the primary and the secondary, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<ElementId>,
    /// How planar elements meeting along a line are finished there; plain for others.
    #[serde(default, skip_serializing_if = "LineJoin::is_plain")]
    pub line: LineJoin,
    /// A profile along the edge where two planar elements meet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<EdgePiece>,
    /// What a connection of kind [`ConnectionKind::Steps`] does, step by step: a copy of what its
    /// type says.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<bim_library::steps::Step>,
    /// Its rotational stiffness in kNm/rad, where it is known: as its type has it or as it was
    /// typed, never worked out here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stiffness: Option<f64>,
    /// The key of the connection type it was given from the project's library, whose changes it
    /// follows; none for one with sizes of its own, and for one no type was picked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_id: Option<String>,
}

impl ConnectionDef {
    /// A connection of `kind` between `primary` and `secondary`, with plain properties.
    pub fn new(kind: ConnectionKind, primary: ElementId, secondary: ElementId) -> Self {
        Self { kind, primary, secondary, others: Vec::new(), line: LineJoin::default(), edge: None, steps: Vec::new(), stiffness: None, type_id: None }
    }

    /// Refuses a stiffness that is none: not above zero, or no number.
    pub(crate) fn check_stiffness(&self) -> Result<(), crate::Refusal> {
        if self.stiffness.is_some_and(|k| !(k.is_finite() && k > 0.0)) { Err(crate::Refusal::NotPositive) } else { Ok(()) }
    }

    /// What it is to the analysis model: semi-rigid where its stiffness is given, else as its
    /// kind says (see [`ConnectionKind::fixity`]).
    pub fn fixity(&self) -> Option<Fixity> {
        self.kind.fixity().map(|f| if self.stiffness.is_some() { Fixity::SemiRigid } else { f })
    }

    /// A connection of `kind` between all of `members` (the first is the primary, the second
    /// the secondary); `None` for fewer than two.
    pub fn of(kind: ConnectionKind, members: &[ElementId]) -> Option<Self> {
        let [primary, secondary, others @ ..] = members else { return None };
        Some(Self { others: others.to_vec(), ..Self::new(kind, *primary, *secondary) })
    }

    /// Its members: the primary, the secondary and the others, in order.
    pub fn members(&self) -> impl Iterator<Item = ElementId> + '_ {
        [self.primary, self.secondary].into_iter().chain(self.others.iter().copied())
    }

    /// The connection with its first two members turned round: the other runs through. What is said
    /// of each goes with it.
    pub fn turned(&self) -> Self {
        let line = LineJoin { core: self.line.core.map(|[a, b]| [b, a]), ..self.line };
        Self { primary: self.secondary, secondary: self.primary, line, ..self.clone() }
    }

    /// Whether element `id` is one of its members.
    pub fn joins(&self, id: ElementId) -> bool {
        self.members().any(|m| m == id)
    }

    /// How the edges of planar elements it joins are finished: as its properties say, else
    /// square for a butt and a mitre for every other kind.
    pub fn finish(&self) -> EdgeFinish {
        self.line.finish.unwrap_or(if self.kind == ConnectionKind::Butt { EdgeFinish::Square } else { EdgeFinish::Mitre })
    }
}
