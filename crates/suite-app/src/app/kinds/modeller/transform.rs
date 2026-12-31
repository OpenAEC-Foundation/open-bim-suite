use bim_core::ElementId;
use glam::{DVec2, DVec3};
use openaec_ui::Language;

/// What the clicks do with the selected elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransformKind {
    Move,
    Copy,
    Rotate,
    Mirror,
    /// The line clicked first is where the point clicked next comes to lie: the elements move
    /// square to that line, as the align tool of the reference modeller does.
    Align,
    /// A row of copies, as the array tool of the reference modeller makes one: the two points
    /// say how far the second (or the last) comes from the first, then the number is typed.
    Array,
    /// Copies turned about a centre: the three points of a rotation say the angle to the second
    /// (or the last), then the number is typed.
    ArrayRadial,
    /// Larger or smaller about a base point: the second point says a length, the third what
    /// that length becomes; or the factor is typed. As the scale tool of the reference modeller:
    /// places and lengths follow, the thickness of a wall and the section of a beam stay.
    Scale,
    /// A box takes the ends of drawn lines, two points say how far they go; the other ends stay.
    Stretch,
}

impl TransformKind {
    pub const ALL: [TransformKind; 9] = [TransformKind::Move, TransformKind::Copy, TransformKind::Rotate, TransformKind::Mirror, TransformKind::Align, TransformKind::Array, TransformKind::ArrayRadial, TransformKind::Scale, TransformKind::Stretch];

    /// Its command id.
    pub fn id(self) -> &'static str {
        match self {
            TransformKind::Move => "model.move",
            TransformKind::Copy => "model.copy",
            TransformKind::Rotate => "model.rotate",
            TransformKind::Mirror => "model.mirror",
            TransformKind::Align => "model.align",
            TransformKind::Array => "model.array",
            TransformKind::ArrayRadial => "model.array-radial",
            TransformKind::Scale => "model.scale",
            TransformKind::Stretch => "edit.stretch",
        }
    }

    pub fn label(self, l: Language) -> &'static str {
        match self {
            TransformKind::Move => l.text("Verplaatsen", "Move"),
            TransformKind::Copy => l.text("Kopiëren", "Copy"),
            TransformKind::Rotate => l.text("Roteren", "Rotate"),
            TransformKind::Mirror => l.text("Spiegelen", "Mirror"),
            TransformKind::Align => l.text("Uitlijnen", "Align"),
            TransformKind::Array => l.text("Array", "Array"),
            TransformKind::ArrayRadial => l.text("Radiale array", "Radial array"),
            TransformKind::Scale => l.text("Schalen", "Scale"),
            TransformKind::Stretch => l.text("Rekken", "Stretch"),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            TransformKind::Move => "draw.coordinate",
            TransformKind::Copy => "object.add",
            TransformKind::Rotate => "view.orbit",
            TransformKind::Mirror => "transform.mirror",
            TransformKind::Align => "transform.flip-vertical",
            TransformKind::Array => "object.add",
            TransformKind::ArrayRadial => "view.orbit",
            TransformKind::Scale => "view.fit",
            TransformKind::Stretch => "transform.extend",
        }
    }

    /// The clicks it takes.
    pub fn clicks(self) -> usize {
        if self.turns() || self == TransformKind::Scale { 3 } else { 2 }
    }

    /// Whether its points are those of a rotation: a centre, a point to turn from and one to
    /// turn to.
    pub fn turns(self) -> bool {
        matches!(self, TransformKind::Rotate | TransformKind::ArrayRadial)
    }

    /// Whether it makes a number of copies, typed once its points are clicked.
    pub fn arrays(self) -> bool {
        matches!(self, TransformKind::Array | TransformKind::ArrayRadial)
    }

    /// The cursor over the view while it is on: the four arrows of a move, the plus of a copy,
    /// a crosshair for the ones that take points of another kind.
    pub fn pointer(self) -> iced::mouse::Interaction {
        use iced::mouse::Interaction;
        match self {
            TransformKind::Move => Interaction::Move,
            TransformKind::Copy | TransformKind::Array | TransformKind::ArrayRadial => Interaction::Copy,
            _ => Interaction::Crosshair,
        }
    }

    /// Whether it leaves what was selected where it is and makes new elements.
    pub fn copies(self) -> bool {
        matches!(self, TransformKind::Copy | TransformKind::Mirror | TransformKind::Array | TransformKind::ArrayRadial)
    }

    /// What to click next, `placed` points in.
    pub fn hint(self, l: Language, placed: usize) -> &'static str {
        match (self, placed) {
            (TransformKind::Move, 0) => l.text("Klik het beginpunt · X of Y: langs die as · Esc: stoppen", "Click the start point · X or Y: along that axis · Esc: stop"),
            (TransformKind::Copy, 0) => l.text("Kies het basispunt van de kopie, of typ de afstand en Enter · X of Y: langs die as", "Pick the base point for the copy, or type the distance and Enter · X or Y: along that axis"),
            (TransformKind::Copy, _) => l.text("Kies het doelpunt van de kopie", "Pick the destination for the copy"),
            (TransformKind::Array, 2..) | (TransformKind::ArrayRadial, 3..) => l.text("Typ het aantal · Tab: tot de tweede of de laatste · Enter of klik: maken · Esc: opnieuw", "Type the number · Tab: to the second or the last · Enter or click: make · Esc: start again"),
            (TransformKind::Rotate, 0) => l.text("Klik het draaipunt, of typ de hoek om het midden en Enter · Esc: stoppen", "Click the centre to turn about, or type the angle about the middle and Enter · Esc: stop"),
            (TransformKind::ArrayRadial, 0) => l.text("Klik het draaipunt · Esc: stoppen", "Click the centre to turn about · Esc: stop"),
            (TransformKind::Rotate | TransformKind::ArrayRadial, 1) => l.text("Klik een punt om vanaf te draaien · Esc: opnieuw", "Click a point to turn from · Esc: start again"),
            (TransformKind::Rotate | TransformKind::ArrayRadial, _) => l.text("Klik waar dat punt heen draait · Esc: opnieuw", "Click where that point turns to · Esc: start again"),
            (TransformKind::Scale, 0) => l.text("Klik het basispunt van de schaling, of typ de factor om het midden en Enter · X of Y: langs die as · Esc: stoppen", "Click the base point to scale about, or type the factor about the middle and Enter · X or Y: along that axis · Esc: stop"),
            (TransformKind::Scale, 1) => l.text("Klik een punt voor de lengte, of typ de factor en Enter · Esc: opnieuw", "Click a point for the length, or type the factor and Enter · Esc: start again"),
            (TransformKind::Scale, _) => l.text("Klik wat die lengte wordt, of typ de factor en Enter · Esc: opnieuw", "Click what that length becomes, or type the factor and Enter · Esc: start again"),
            (TransformKind::Mirror, 0) => l.text("Klik een punt van de spiegelas · Esc: stoppen", "Click a point of the mirror axis · Esc: stop"),
            (TransformKind::Mirror, _) => l.text("Klik een tweede punt van de spiegelas · Esc: opnieuw", "Click a second point of the mirror axis · Esc: start again"),
            (TransformKind::Align, 0) => l.text("Klik de lijn of het vlak om op uit te lijnen (stramien, wand, rand, vloer) · Esc: stoppen", "Click the line or face to align to (grid, wall, edge, floor) · Esc: stop"),
            (TransformKind::Align, _) => l.text("Klik het vlak dat erop komt: een einde of bovenkant rekt, een zijkant schuift · Esc: opnieuw", "Click the face that comes onto it: an end or top stretches, a side moves · Esc: start again"),
            (_, 0) => l.text("Klik het beginpunt · Esc: stoppen", "Click the start point · Esc: stop"),
            (_, _) => l.text("Klik het eindpunt · Esc: opnieuw", "Click the end point · Esc: start again"),
        }
    }
}

/// A move, copy, turn or mirror under way: the elements it takes and the points clicked so far.
#[derive(Debug, Clone, PartialEq)]
pub struct Transform {
    pub kind: TransformKind,
    pub elements: Vec<ElementId>,
    /// The picked grid lines it takes too (of the modelled project).
    pub grids: Vec<usize>,
    /// The line to align to: a point on it and the way it runs.
    pub line: Option<(DVec2, DVec2)>,
    /// The plane to align to: a point of it and its unit normal (a line's is the upright plane
    /// through it; a face's is the face's own).
    pub plane: Option<(DVec3, DVec3)>,
    pub points: Vec<DVec3>,
    /// The detached component for a copy from a reference file. It is only
    /// inserted when a destination has been picked.
    pub copy_component: Option<Box<bim_core::Element>>,
    pub copy_faces: crate::app::kinds::modeller::placing::Faces,
    /// What is drawn on a floor plan that it takes in place of elements: the plan, and the run of
    /// its lines that is the line or shape picked.
    pub drawn: Option<(std::sync::Arc<str>, std::ops::Range<usize>)>,
    /// A dimension, a text or a section line picked on the drawing shown that it takes in place of
    /// elements: the view and the mark.
    pub mark: Option<(std::sync::Arc<str>, crate::app::drawings::marks::MarkPick)>,
    /// The axis a turn is about when that is not the vertical: square to the section shown, or
    /// that of the ring of the gizmo taken.
    pub upright: Option<DVec3>,
    /// The one axis (a unit vector in plan) a scaling goes along; none for the whole plan.
    pub along: Option<DVec2>,
    /// The objects of opened files it takes too: the model each is of, and which it is there.
    pub imported: Vec<(usize, crate::selection::Pickable)>,
    /// It moves the origin of this group, and nothing else.
    pub origin: Option<u64>,
    /// The ends of lines drawn on the plan shown that a stretch takes: each a line and which end.
    pub ends: Vec<(usize, usize)>,
}
