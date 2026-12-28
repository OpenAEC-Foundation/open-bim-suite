use super::*;

/// The layers a view shows otherwise than the model has them, by layer name: on (`true`) or off.
/// Empty: the view shows the layers as the model does.
pub type LayerSwitches = std::collections::BTreeMap<String, bool>;

/// How far a floor plan cuts above its level (metres), as is usual for floor plans.
pub const PLAN_CUT: f64 = 1.2;
/// How far a floor plan looks below its level (metres), so the floor it stands on shows.
pub const PLAN_DEPTH: f64 = 0.3;

/// How far a structural plan looks below its level (metres), so the beams under its floor show.
pub const STRUCTURAL_DEPTH: f64 = 1.0;
/// How far a ceiling plan cuts above its level (metres), under the ceilings.
pub const CEILING_CUT: f64 = 2.3;
/// How far a ceiling plan looks up from its cut (metres) when no level lies above its own.
pub const CEILING_DEPTH: f64 = 1.0;

/// The kind of drawing of a plan of the services (see [`Document::services_top`]).
pub const SERVICES_PLAN: &str = "services-plan";

/// The field of view a 3D view gets when its file names none (degrees, vertical).
pub const VIEW_3D_FOV: f64 = 45.0;

/// The kinds of plan a level has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlanKind {
    /// Seen from above, cut [`PLAN_CUT`] above its level, looking [`PLAN_DEPTH`] below it.
    #[default]
    Floor,
    /// The building's structure seen from above: cut as a floor plan, looking
    /// [`STRUCTURAL_DEPTH`] below its level; elements that carry nothing are left out.
    Structural,
    /// A reflected ceiling plan: cut [`CEILING_CUT`] above its level, looking up to the next
    /// level (else [`CEILING_DEPTH`] beyond its cut), drawn as the floor plan is oriented.
    Ceiling,
    /// The structure seen from under it but drawn as from above (a pile plan): cut under the
    /// foundation, looking up to its view depth; elements that carry nothing are left out.
    StructuralUp,
}

impl PlanKind {
    pub const ALL: [PlanKind; 4] = [PlanKind::Floor, PlanKind::Structural, PlanKind::Ceiling, PlanKind::StructuralUp];

    /// Its name in IFCX (`kind` of an `o3v::view::plan` node).
    pub fn key(self) -> &'static str {
        match self {
            PlanKind::Floor => "floor",
            PlanKind::Structural => "structural",
            PlanKind::Ceiling => "ceiling",
            PlanKind::StructuralUp => "structural-up",
        }
    }

    /// The kind named `key` in IFCX; a floor plan for anything else.
    pub fn from_key(key: &str) -> Self {
        Self::ALL.into_iter().find(|k| k.key() == key).unwrap_or_default()
    }

    /// Whether it looks up from its cut, not down.
    pub fn looks_up(self) -> bool {
        matches!(self, PlanKind::Ceiling | PlanKind::StructuralUp)
    }

    /// Whether its tab shows the model from below (a ceiling plan). A structural plan that looks
    /// up stays a view from above, as it is drawn.
    pub fn seen_from_below(self) -> bool {
        self == PlanKind::Ceiling
    }

    /// Whether it shows the structure only.
    pub fn structural(self) -> bool {
        matches!(self, PlanKind::Structural | PlanKind::StructuralUp)
    }
}

/// The lines a filled region is hatched with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hatch {
    Diagonal,
    /// Diagonal lines twice as far apart.
    Wide,
    Crossed,
    Horizontal,
    Vertical,
}

impl Hatch {
    pub const ALL: [Hatch; 5] = [Hatch::Diagonal, Hatch::Wide, Hatch::Crossed, Hatch::Horizontal, Hatch::Vertical];

    /// The ways its lines run (degrees, anticlockwise from x).
    pub fn directions(self) -> &'static [f64] {
        match self {
            Hatch::Diagonal | Hatch::Wide => &[45.0],
            Hatch::Crossed => &[45.0, 135.0],
            Hatch::Horizontal => &[0.0],
            Hatch::Vertical => &[90.0],
        }
    }

    /// How far apart its lines lie, against the usual distance.
    pub fn spacing(self) -> f64 {
        if self == Hatch::Wide { 2.0 } else { 1.0 }
    }
}

/// What the lines of a shape drawn on a view are together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShapeKind {
    /// Lines on from each other, open or closed.
    Polyline,
    Rectangle,
    Circle,
    Arc,
    Ellipse,
    /// A smooth curve through points, open or closed.
    Spline,
    /// A closed outline filled in: a region of the drawing shown as one thing.
    Region,
    /// A region hatched with lines in place of filled in.
    Hatched(Hatch),
    /// A closed outline that hides what the view draws within it.
    Mask,
    /// Lines and shapes kept together by hand (see [`Document::line_groups`]): never one of the
    /// view's shapes, what is in it stays what it is.
    Group,
}

impl ShapeKind {
    /// The kinds a shape of a view can be.
    pub const ALL: [ShapeKind; 13] = [ShapeKind::Polyline, ShapeKind::Rectangle, ShapeKind::Circle, ShapeKind::Arc, ShapeKind::Ellipse, ShapeKind::Spline, ShapeKind::Region, ShapeKind::Mask, ShapeKind::Hatched(Hatch::Diagonal), ShapeKind::Hatched(Hatch::Wide), ShapeKind::Hatched(Hatch::Crossed), ShapeKind::Hatched(Hatch::Horizontal), ShapeKind::Hatched(Hatch::Vertical)];

    /// Whether its outline is filled: in the drawing's ink, or to hide what lies under it.
    pub fn fills(self) -> bool {
        self == ShapeKind::Mask || self.region()
    }

    /// Whether it is a region of the drawing: filled in or hatched.
    pub fn region(self) -> bool {
        matches!(self, ShapeKind::Region | ShapeKind::Hatched(_))
    }

    /// Its name in IFCX (`shapes` of a view).
    pub fn key(self) -> &'static str {
        match self {
            ShapeKind::Polyline => "polyline",
            ShapeKind::Rectangle => "rectangle",
            ShapeKind::Circle => "circle",
            ShapeKind::Arc => "arc",
            ShapeKind::Ellipse => "ellipse",
            ShapeKind::Spline => "spline",
            ShapeKind::Region => "region",
            ShapeKind::Hatched(Hatch::Diagonal) => "hatch-diagonal",
            ShapeKind::Hatched(Hatch::Wide) => "hatch-wide",
            ShapeKind::Hatched(Hatch::Crossed) => "hatch-crossed",
            ShapeKind::Hatched(Hatch::Horizontal) => "hatch-horizontal",
            ShapeKind::Hatched(Hatch::Vertical) => "hatch-vertical",
            ShapeKind::Mask => "mask",
            ShapeKind::Group => "group",
        }
    }

    /// The kind named `key` in IFCX.
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.key() == key)
    }
}

/// A shape drawn on a view: a run of the view's lines that is one thing, picked and removed
/// together. A line alone needs none. The lines stay what is drawn, exported and read by a
/// program that knows no shapes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub kind: ShapeKind,
    /// Its first line among the view's lines, and how many it has.
    pub first: usize,
    pub count: usize,
}

impl Shape {
    /// The places of its lines among the view's.
    pub fn run(&self) -> std::ops::Range<usize> {
        self.first..self.first + self.count
    }
}

/// Regenerated drawing handles. Only the owner-relative offsets are saved.
#[derive(Debug, Clone, PartialEq)]
pub enum TagTarget {
    Label(usize),
    Offset(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SymbolHit {
    pub element: u64,
    pub centre: [f64; 2],
    pub radius: f64,
    pub lines: std::ops::Range<usize>,
}

impl SymbolHit {
    /// The head and either arm of the cross select the same element.
    pub fn contains(&self, at: [f64;2], tolerance: f64) -> bool {
        let [x,y] = [0,1].map(|i|(at[i]-self.centre[i]).abs());
        x.hypot(y) <= self.radius + tolerance ||
            (x.max(y) <= 2. * self.radius + tolerance && x.min(y) <= tolerance)
    }
}

/// A plan of a level: the model seen from above (or from below, a ceiling plan), cut at
/// [`PlanView::cut`] above its level.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanView {
    pub orthophoto: Option<crate::raster::OrthoPhoto>,
    /// The images laid on it by hand (a photo, a scan, a logo): each where it lies in the plan.
    pub images: Vec<crate::raster::PlacedImage>,
    /// The IfcX path, a UUID.
    pub path: String,
    pub name: String,
    /// The path of its level.
    pub level: String,
    pub kind: PlanKind,
    /// The cut above the level (metres).
    pub cut: f64,
    /// How far it looks below the level (metres); a ceiling plan: how far it looks up from its
    /// cut.
    pub depth: f64,
    /// The scale its texts and dimensions are sized for (1 : this), as in its own tab.
    pub scale: f64,
    /// The kind of drawing it is, by the key the project's drawing standard has it under: it is
    /// drawn by that kind's rules. `None`: the kind usual for what it is.
    pub drawing: Option<String>,
    /// Authored line pens, grid visibility and view placement.
    pub presentation: Value,
    /// Its dimensions, shown wherever it is placed.
    pub dimensions: Vec<Dimension>,
    /// Its texts, shown wherever it is placed.
    pub notes: Vec<Note>,
    /// Its labels: each holds on to an element and says what its type asks of it.
    pub labels: Vec<Label>,
    /// The lines drawn on it that are no model: the shapes and leaders of its tags (x, y, metres).
    pub lines: Vec<[[f64; 2]; 2]>,
    /// The line type each of those lines holds, by its place; a line past the end holds the
    /// standard type.
    pub line_types: Vec<Option<String>>,
    /// Which runs of those lines are one shape each (a rectangle, a circle).
    pub shapes: Vec<Shape>,
    /// What the modelled project says on it by itself, made again after every change of the
    /// model and not kept in the file: the names and areas of its spaces.
    pub tags: Vec<Note>,
    /// Generate plan symbols from the actual piles. Existing authored plans opt in explicitly.
    pub pile_symbols: bool,
    pub pile_tag_marks: bool,
    /// Per-element tag offset in model metres, relative to the pile head.
    pub pile_offsets: std::collections::BTreeMap<u64, [f64; 2]>,
    /// Regenerated tag index, element identity, and head used by drag editing.
    pub pile_tags: Vec<(usize, u64, [f64; 2])>,
    pub tag_targets: Vec<(usize, TagTarget)>,
    pub symbol_hits: Vec<SymbolHit>,
    pub corner_labels: bool,
    pub office_symbol_lines: usize,
    /// The pens of the lines it draws by itself, in their order: so many lines, their colour and
    /// their width (millimetres on paper). Lines past them have the usual pen.
    pub symbol_pens: Vec<(usize, [u8; 3], f64)>,
    pub symbol_fills: Vec<Fill>,
    /// What its colour scheme (kept in its presentation) fills and says, made again from the model
    /// whenever the view is cut: a fill per room or area, and the notes of the legend; the notes
    /// also stand at the end of `tags`.
    pub scheme_fills: Vec<Fill>,
    pub scheme_notes: Vec<Note>,
    /// And the lines it draws by itself: the swings of its doors.
    pub symbols: Vec<[[f64; 2]; 2]>,
    /// The regions drawn on it in one colour that are no model, under its lines.
    pub fills: Vec<Fill>,
    /// What it shows of the model in plan: lower left and upper right (x, y, metres); `None`:
    /// all of it.
    pub crop: Option<([f64; 2], [f64; 2])>,
    /// Its own layers: those it shows otherwise than the model.
    pub layers: LayerSwitches,
    pub discipline: Option<bim_library::drawing::Discipline>,
    /// The elements hidden in it with Hide or Isolate.
    pub hidden: Arc<UnitKeySet>,
}

impl SectionView {
    /// What its mark on a floor plan says: a section its letter (the last word of "Section A", and
    /// of "Section A-A" the A that stands at each end),
    /// an elevation the side it looks at (the first word of "North elevation").
    pub fn mark(&self) -> String {
        if let Some(mark) = self.presentation["mark"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            return mark.to_owned();
        }
        let word = match self.kind {
            SectionKind::Section => self.name.rsplit(' ').next(),
            SectionKind::Elevation | SectionKind::Isometric => self.name.split(' ').next(),
        };
        let word = word.unwrap_or(&self.name);
        // its letter stands at both ends of its line: "A-A" says it for the two of them
        match word.split_once('-') {
            Some((one, other)) if one == other && !one.is_empty() && self.kind == SectionKind::Section => one.to_string(),
            _ => word.to_string(),
        }
    }
}

/// Authored information on a pile legend; shaft, length and end levels follow its members.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PileLegendField {
    Report,
    Advice,
    Execution,
    Datum,
    /// How its table is laid out: `lengths` for a column per length, else a row per pile tip.
    Layout,
    Foot(String),
    Uncut(String),
    Cutoff(String),
}

/// The kinds of view along a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SectionKind {
    /// Cut along its line, inside the model.
    #[default]
    Section,
    /// Outside the model, looking at a side of it: it cuts nothing.
    Elevation,
    /// The model from a corner and from above, its three directions equally long: it cuts
    /// nothing. Its line gives the way it looks (to the left of it), as of a section.
    Isometric,
}

impl SectionKind {
    /// Its name in IFCX (`kind` of an `o3v::view::section` node).
    pub fn key(self) -> &'static str {
        match self {
            SectionKind::Section => "section",
            SectionKind::Elevation => "elevation",
            SectionKind::Isometric => "isometric",
        }
    }

    /// The kind named `key` in IFCX; a section for anything else.
    pub fn from_key(key: &str) -> Self {
        match key {
            "elevation" => SectionKind::Elevation,
            "isometric" => SectionKind::Isometric,
            _ => SectionKind::Section,
        }
    }
}

/// A section or an elevation: the model seen level, looking to the left of the line `from` →
/// `to` (plan, metres), cut along that line and seen as far as `depth` beyond it. An elevation
/// stands outside the model, so it cuts nothing. Its drawing has `u` along the line (from
/// `from`) and `v` up (the model's height).
#[derive(Debug, Clone, PartialEq)]
pub struct SectionView {
    /// The IfcX path, a UUID.
    pub path: String,
    pub name: String,
    pub kind: SectionKind,
    pub from: [f64; 2],
    pub to: [f64; 2],
    /// How far it looks beyond its line (metres).
    pub depth: f64,
    /// The scale its texts and dimensions are sized for (1 : this), as in its own tab.
    pub scale: f64,
    /// The kind of drawing it is, by the key the project's drawing standard has it under: it is
    /// drawn by that kind's rules. `None`: the kind usual for what it is.
    pub drawing: Option<String>,
    /// Authored line pens, grid visibility and view placement.
    pub presentation: Value,
    /// Its dimensions, in its drawing's (u, v).
    pub dimensions: Vec<Dimension>,
    /// Its texts, in its drawing's (u, v).
    pub notes: Vec<Note>,
    /// The lines drawn on it that are no model: the shapes and leaders of its tags (u, v).
    pub lines: Vec<[[f64; 2]; 2]>,
    /// The line type each of those lines holds (see [`PlanView::line_types`]).
    pub line_types: Vec<Option<String>>,
    /// The labels of elements on it (see [`Label`]); how far one was moved is in (u, v).
    pub labels: Vec<Label>,
    /// The section type it holds, by name; none: it is of the type whose values it has, if any.
    pub ty: Option<String>,
    /// Which runs of those lines are one shape each (a rectangle, a circle).
    pub shapes: Vec<Shape>,
    /// The regions drawn on it in one colour that are no model, under its lines.
    pub fills: Vec<Fill>,
    /// What it shows, in its drawing's (u, v); `None`: all of it.
    pub crop: Option<([f64; 2], [f64; 2])>,
    /// Its own layers: those it shows otherwise than the model.
    pub layers: LayerSwitches,
    pub discipline: Option<bim_library::drawing::Discipline>,
    /// The elements hidden in it with Hide or Isolate.
    pub hidden: Arc<UnitKeySet>,
    /// What it says and draws by itself, made again from the model with every change.
    pub own: OwnMarks,
}

/// Plans, sections and sheets that were made in one go: a drawing set (see
/// [`Document::take_pages`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pages {
    pub plans: Vec<PlanView>,
    pub sections: Vec<SectionView>,
    pub sheets: Vec<Sheet>,
}

/// What a section or an elevation says and draws by itself: its texts, its lines with their pens
/// (as [`PlanView::symbol_pens`]) and its fills.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OwnMarks {
    pub tags: Vec<Note>,
    pub symbols: Vec<[[f64; 2]; 2]>,
    pub pens: Vec<(usize, [u8; 3], f64)>,
    pub fills: Vec<Fill>,
    /// Which of those texts are its labels (as [`PlanView::tag_targets`]).
    pub tag_targets: Vec<(usize, TagTarget)>,
}

impl SectionView {
    /// Along the line (unit, plan) and the way it looks (unit, plan: to the left of the line).
    pub fn axes(&self) -> ([f64; 2], [f64; 2]) {
        let (dx, dy) = (self.to[0] - self.from[0], self.to[1] - self.from[1]);
        let run = dx.hypot(dy).max(1e-9);
        let along = [dx / run, dy / run];
        (along, [-along[1], along[0]])
    }

    /// The height it is cut level at, looking down, when it is a level section: its drawing then has
    /// `u` along its line and `v` to the left of it, so it turns with what it is a section of.
    pub fn level(&self) -> Option<f64> {
        self.presentation["cut_level"].as_f64().filter(|_| self.kind == SectionKind::Section)
    }

    /// Whether it stands upright on its line: no isometric view and no level section.
    pub fn is_upright(&self) -> bool {
        !self.is_isometric() && self.level().is_none()
    }

    /// Whether it cuts the rooms upright: they are labelled in it as on a floor plan, a label's
    /// room being the one at its point of the drawing.
    pub fn cuts_rooms(&self) -> bool {
        self.kind == SectionKind::Section && self.level().is_none()
    }

    /// The plane it is cut along, and how far it looks beyond that.
    pub fn plane(&self) -> CutPlane {
        CutPlane { from: self.from, to: self.to, depth: self.depth, level: self.level() }
    }

    /// Whether it is an isometric view.
    pub fn is_isometric(&self) -> bool {
        self.kind == SectionKind::Isometric
    }

    /// Its drawing in the model: the model point of its origin, and the model directions of its
    /// u and v. A section and an elevation stand upright on their line, a level section lies at its
    /// height; an isometric view leans back, square to the way it looks.
    pub fn frame(&self) -> [[f64; 3]; 3] {
        let (along, n) = self.axes();
        let origin = [self.from[0], self.from[1], 0.0];
        let u = [along[0], along[1], 0.0];
        if let Some(z) = self.level() {
            return [[origin[0], origin[1], z], u, [n[0], n[1], 0.0]];
        }
        if !self.is_isometric() {
            return [origin, u, [0.0, 0.0, 1.0]];
        }
        let (sin, cos) = ISOMETRIC_TILT.sin_cos();
        [origin, u, [n[0] * sin, n[1] * sin, cos]]
    }

    /// The model point of point `q` of its drawing.
    pub fn place(&self, q: [f64; 2]) -> [f64; 3] {
        let [o, u, v] = self.frame();
        std::array::from_fn(|k| o[k] + u[k] * q[0] + v[k] * q[1])
    }

    /// Where a model point is seen on its drawing.
    pub fn seen(&self, p: [f64; 3]) -> [f64; 2] {
        let [o, u, v] = self.frame();
        let on = |axis: [f64; 3]| (0..3).map(|k| (p[k] - o[k]) * axis[k]).sum();
        [on(u), on(v)]
    }

    /// The way it looks (unit).
    pub fn looks(&self) -> [f64; 3] {
        let (_, n) = self.axes();
        if self.level().is_some() {
            return [0.0, 0.0, -1.0];
        }
        if !self.is_isometric() {
            return [n[0], n[1], 0.0];
        }
        let (sin, cos) = ISOMETRIC_TILT.sin_cos();
        [n[0] * cos, n[1] * cos, -sin]
    }
}

/// The plane a section is cut along: upright through the line `from` → `to` looking to its left,
/// or, with a `level`, lying at that height along the line and looking down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CutPlane {
    pub from: [f64; 2],
    pub to: [f64; 2],
    /// How far it looks beyond the plane (metres).
    pub depth: f64,
    pub level: Option<f64>,
}

impl CutPlane {
    /// Where a model point lies in the section's drawing (u, v), and how far beyond the plane.
    pub fn seen(&self, p: [f64; 3]) -> [f64; 3] {
        let (dx, dy) = (self.to[0] - self.from[0], self.to[1] - self.from[1]);
        let run = dx.hypot(dy).max(1e-9);
        let (d, n) = ([dx / run, dy / run], [-dy / run, dx / run]);
        let (x, y) = (p[0] - self.from[0], p[1] - self.from[1]);
        let (u, across) = (x * d[0] + y * d[1], x * n[0] + y * n[1]);
        match self.level {
            None => [u, p[2], across],
            Some(z) => [u, across, z - p[2]],
        }
    }
}

/// How far an isometric view looks down (radians): so that the three directions of a box are
/// drawn equally long.
pub const ISOMETRIC_TILT: f64 = 0.615_479_708_670_387_3;

/// Where a 3D view looks from and to (world, Z up, metres), and how.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera3d {
    pub eye: [f64; 3],
    pub target: [f64; 3],
    /// In perspective, else parallel (orthographic).
    pub perspective: bool,
    /// The vertical field of view (degrees).
    pub fov: f64,
}

/// A 3D view's section box: its limits in its own frame, which is the world turned by −`turn`
/// (radians, counter-clockwise seen from above) about the vertical through `pivot` (metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewBox {
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub turn: f64,
    pub pivot: [f64; 3],
}

/// A 3D view: the model as its camera sees it, within its section box, with its own layers and
/// hidden elements.
#[derive(Debug, Clone, PartialEq)]
pub struct View3d {
    /// The IfcX path, a UUID.
    pub path: String,
    pub name: String,
    pub camera: Camera3d,
    /// Its section box, when it has one on.
    pub section: Option<ViewBox>,
    /// Its own layers: those it shows otherwise than the model.
    pub layers: LayerSwitches,
    pub discipline: Option<bim_library::drawing::Discipline>,
    /// The elements hidden in it with Hide or Isolate.
    pub hidden: Arc<UnitKeySet>,
    /// What it shows of the loads and results of a structural analysis model.
    pub analysis: Option<crate::structural::diagrams::Shown>,
}
