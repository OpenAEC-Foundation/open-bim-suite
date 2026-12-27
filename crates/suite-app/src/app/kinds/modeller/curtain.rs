use bim_core::ElementId;
use openaec_ui::Language;

/// A part of the selected curtain wall that is picked by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurtainPart {
    /// Line `index` of its grid between its edges: an upright one, or a level one.
    Line { upright: bool, index: usize },
    /// One member: the upright on line `column`, or the rail on line `row` in bay `column`.
    Member { column: usize, row: Option<usize> },
}

/// The part picked, of which curtain wall, and its move under way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PickedPart {
    pub element: ElementId,
    pub part: CurtainPart,
    pub moving: Option<LineMove>,
}

/// A line of a curtain wall's grid on the move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineMove {
    /// Where on the face the cursor took it; none before the cursor was over it.
    pub from: Option<f64>,
    /// Where the line is now, on the face.
    pub at: f64,
    /// Begun with G or MV: it follows the cursor and a click puts it down.
    pub by_key: bool,
    /// MV: the click on its base point is still to come.
    pub asked: bool,
    /// Where the button went down, for a click that moves nothing.
    pub pressed: [f32; 4],
}

/// What the overlay of a picked part reports.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PartEvent {
    /// The button went down on the line, at (x, y) in a viewport of width × height.
    Press { x: f32, y: f32, width: f32, height: f32 },
    Drag { x: f32, y: f32, width: f32, height: f32 },
    Release,
    /// The pin was clicked: the member is let go from its wall, or goes back into it.
    Pin,
}

/// A tool on the grid of a curtain wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurtainTool {
    /// Adds a grid line where it is clicked; with Shift takes the nearest away.
    Line,
    /// Release one grid member as a regular linear element.
    Member,
    /// Steps the bay clicked through glass, closed and open.
    Panel,
}

impl CurtainTool {
    pub const ALL: [CurtainTool; 3] = [CurtainTool::Line, CurtainTool::Panel, CurtainTool::Member];

    pub fn id(self) -> &'static str {
        match self {
            CurtainTool::Line => "model.curtain-line",
            CurtainTool::Member => "model.curtain-member",
            CurtainTool::Panel => "model.curtain-panel",
        }
    }

    pub fn label(self, l: Language) -> &'static str {
        match self {
            CurtainTool::Line => l.text("Rasterlijn", "Grid line"),
            CurtainTool::Member => l.text("Profiel losmaken", "Unpin member"),
            CurtainTool::Panel => l.text("Paneel", "Panel"),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            CurtainTool::Line => "curtain.new",
            CurtainTool::Member => "draw.line",
            CurtainTool::Panel => "draw.filled-area",
        }
    }

    pub fn hint(self, l: Language) -> &'static str {
        match self {
            CurtainTool::Line => l.text(
                "Rasterlijn: klik op een vliesgevel (bij de voet of de kop: staand, bij een eind: liggend) · sleep een lijn om hem te verplaatsen · Shift + klik: lijn weghalen · Esc: stoppen",
                "Grid line: click a curtain wall (near its foot or head: upright, near an end: level) · drag a line to move it · Shift + click: take a line away · Esc: stop",
            ),
            CurtainTool::Member => l.text("Klik op een stijl of regel om het profiel los te maken", "Click a mullion or transom to unpin it and edit its profile"),
            CurtainTool::Panel => l.text("Paneel: klik een vak · glas, dicht, deur, open · Esc: stoppen", "Panel: click a bay · glass, closed, door, open · Esc: stop"),
        }
    }
}
