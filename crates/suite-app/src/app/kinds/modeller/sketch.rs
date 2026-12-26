use bim_core::ElementId;
use glam::{DVec2, DVec3};
use openaec_ui::Language;

#[derive(Debug, Clone)]
pub struct ProfileMove {
    pub motion: super::point_move::PointMove,
    pub drag: ProfileDrag,
}

/// Always move from the original profile. Snapping onto another corner and
/// dragging away again must not pull the other corner along with it.
#[derive(Debug, Clone)]
pub struct ProfileDrag {
    pub before: Vec<Segment>,
    pub targets: [DVec2; 2],
    /// More points that go with the targets: the ends of the other lines of a selection moved at once.
    pub with: Vec<DVec2>,
    /// The points selected by themselves, where they were: they stay selected where they come.
    pub corners: Vec<DVec2>,
}
/// A reference stays in its file until a changed sketch is accepted.
#[derive(Debug, Clone)]
pub struct FileSketch {
    pub scene: u64,
    pub shown: u64,
    pub original: Vec<Segment>,
}

#[derive(Debug, Clone)]
pub enum SurfaceAction {
    Select(usize),
    Value(usize, String),
    Add,
    Remove,
    Normal,
}

#[derive(Debug, Clone)]
pub struct SurfacePage {
    pub origin: DVec2,
    pub top: f64,
    pub grade: bim_core::surface::Grade,
    pub detached: bool,
    pub segments: Vec<Segment>,
    pub input: [Option<String>; 6],
}

#[derive(Debug, Clone)]
pub struct SurfaceEdit {
    pub role: bim_core::SlabRole,
    pub thickness: f64,
    pub active: usize,
    pub pages: Vec<SurfacePage>,
    pub changed: bool,
    pub custom: bool,
}

/// A profile sketch, open.
#[derive(Debug, Clone)]
pub struct Sketch {
    pub surface: Option<SurfaceEdit>,
    pub vertex: Option<DVec2>,
    /// The points selected by themselves, when there are several: a move takes them and no others.
    pub corners: Vec<DVec2>,
    pub moving: Option<ProfileMove>,
    pub rise: Option<(DVec2,DVec2)>,
    pub file: Option<FileSketch>,
    /// The native element whose outline is open.
    pub element: Option<ElementId>,
    /// A new floor's name and level, as the Slab tool gives them.
    pub new: Option<(&'static str, Option<String>)>,
    /// The sketch is a stair's: what is drawn becomes a stair, not a floor.
    pub stair: bool,
    /// The sketch is a driving zone's: what is drawn becomes a zone, a slab that carries values
    /// for the piles driven in it.
    pub zone: bool,
    /// The sketch is a free body's: what is drawn becomes a face to push up.
    pub body: bool,
    /// The sketch is of area reinforcement on this slab: of a new one, or of one it has.
    pub bars: Option<(ElementId, Option<usize>)>,
    /// A stair's line: where it climbs along, from its foot.
    pub path: Vec<DVec2>,
    /// The lines of a roof's outline with an angle of their own (degrees; 0: no slope, a gable),
    /// each by its two ends.
    pub slopes: Vec<(DVec2, DVec2, f64)>,
    /// The height the sketch lies at: the floor's top (scene coordinates).
    pub top: f64,
    pub segments: Vec<Segment>,
    pub tool: SketchTool,
    /// The point clicked first, of a line, a rectangle or an arc under way.
    pub first: Option<DVec2>,
    /// The end of an arc under way, clicked second.
    pub second: Option<DVec2>,
    /// Where the next click would land, while the cursor is over the viewport.
    pub cursor: Option<DVec2>,
    /// The line picked.
    pub picked: Option<usize>,
    /// The lines selected when there are several (see `Sketch::chosen`); it counts only while `picked` is one of them.
    pub selection: Vec<usize>,
    /// With Pick lines: the line a click takes where the cursor rests, lit before the click.
    pub tracing: Option<Segment>,
    /// The point being dragged, where it is now.
    pub held: Option<ProfileDrag>,
    /// Why Tab could not finish it.
    pub error: Option<SketchError>,
    /// The first letter of a two-letter command, typed and waiting for its second (LI, TR ...).
    pub pending: Option<char>,
    /// The points clicked so far of a spline under way.
    pub spline: Vec<DVec2>,
    /// The sketch of a wall: where its face stands. None for a floor's, which lies at `top`.
    pub face: Option<Face>,
}

impl Sketch {
    /// The lines selected, in order: the selection while the line picked is part of it, else the
    /// line picked alone, else none.
    pub fn chosen(&self) -> Vec<usize> {
        let Some(picked) = self.picked.filter(|i| *i < self.segments.len()) else { return Vec::new() };
        if self.selection.contains(&picked) {
            let mut lines: Vec<usize> = self.selection.iter().copied().filter(|i| *i < self.segments.len()).collect();
            lines.sort_unstable();
            lines.dedup();
            lines
        } else {
            vec![picked]
        }
    }

    /// Every point selected: the one held, those selected by themselves and the ends of the lines
    /// selected.
    pub fn marked(&self) -> Vec<DVec2> {
        let ends = self.chosen().into_iter().filter_map(|i| self.segments.get(i)).flat_map(|s| [s.a, s.b]);
        self.vertex.into_iter().chain(self.corners.iter().copied()).chain(ends).collect()
    }

    /// Selects exactly `lines`; the last of them is the line picked.
    pub fn choose(&mut self, lines: Vec<usize>) {
        self.picked = lines.last().copied();
        self.selection = lines;
    }

    /// Where point `p` of the sketch is in the scene.
    pub fn lift(&self, p: DVec2) -> DVec3 {
        match self.face {
            Some(f) => f.origin + f.along * p.x + DVec3::Z * p.y,
            None => p.extend(self.top + self.rise.map_or(0.0, |(origin, gradient)| (p - origin).dot(gradient))),
        }
    }
}

/// A line of the sketch, in plan: from `a` to `b`, straight or an arc with `bulge` (the tangent
/// of a quarter of its angle, above zero where it bows to the right of its way).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub a: DVec2,
    pub b: DVec2,
    pub bulge: f64,
    /// The line is a piece of a curve (a spline, an ellipse, a circle) that runs on in the pieces
    /// it joins: Trim takes the whole stretch of the curve between two crossings, not one piece.
    pub curve: bool,
}

/// What a click in the sketch does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SketchTool {
    /// Picks a line; a drag moves a point.
    #[default]
    Pick,
    Copy,
    Line,
    Rectangle,
    Circle,
    Arc,
    /// An ellipse from its centre, the end of one axis and a point that gives the other half axis.
    Ellipse,
    /// Takes over the line under the click: a wall's side, a floor's edge, a grid line.
    Trace,
    Trim,
    /// A smooth curve through the points clicked, kept as short straight lines.
    Spline,
    /// The line a stair climbs along, from its foot: each click a point of it.
    Path,
}

/// Why the lines of a sketch make no outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SketchError {
    /// No lines.
    Empty,
    /// A line ends where no other begins.
    Gap,
    /// More than two lines meet in a point.
    Branch,
    /// A stair's sketch without the line it climbs along.
    NoPath,
    /// A loop inside a wall's outline is not a rectangle with level and plumb sides.
    OpeningNotSquare,
    /// A loop inside a system floor's outline is not a rectangle along its laying direction.
    OpeningNotAlong,
    /// The outline of a wall is not a rectangle: the kernel's wall is a straight prism with openings.
    WallProfile,
}

impl SketchError {
    pub fn reason(self, l: Language) -> &'static str {
        match self {
            Self::Empty => l.text("De schets heeft geen lijnen", "The sketch has no lines"),
            Self::Gap => l.text("De omtrek is niet gesloten", "The outline is not closed"),
            Self::Branch => l.text("In een punt komen meer dan twee lijnen samen", "More than two lines meet in a point"),
            Self::NoPath => l.text("Teken de looplijn (LP) van de voet naar de kop van de trap", "Draw the line it climbs along (LP), from the foot of the stair to its head"),
            Self::OpeningNotAlong => l.text("Een opening in een systeemvloer is een rechthoek langs de legrichting", "An opening in a system floor is a rectangle along its laying direction"),
            Self::OpeningNotSquare => l.text("Een opening in een wand is een rechthoek, waterpas en te lood", "An opening in a wall is a rectangle, level and plumb"),
            Self::WallProfile => l.text("Een wand is een rechthoek met openingen: een schuine bovenkant of een trap in de onderkant kan niet", "A wall is a rectangle with openings: a sloped top or a stepped base is not possible"),
        }
    }
}

/// The face of a standing wall a sketch is drawn in: a point of the sketch is so far `along` it
/// from `origin` and so far up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Face {
    pub origin: DVec3,
    pub along: DVec3,
}
