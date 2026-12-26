use openaec_ui::Language;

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
