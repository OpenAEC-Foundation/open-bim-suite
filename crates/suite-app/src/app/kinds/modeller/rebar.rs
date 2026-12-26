use openaec_ui::Language;

/// More reinforcement a member gets in the usual place, from its pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberExtra {
    /// Closer stirrups at both its ends.
    EndStirrups,
    /// Bars above its bottom bars, over its whole length.
    Below,
    /// Bars below its top bars, at both its ends.
    EndTops,
}

/// A reinforcement tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RebarTool {
    /// The usual reinforcement of what is clicked.
    Usual,
    /// Stirrups over a stretch of a member.
    Stirrups,
    /// More bars over a stretch of a member, or straight bars along a line in a slab.
    Bars,
    /// Hairpins along a line in a slab.
    Hairpins,
    /// Nets over a part of the slab that is clicked, drawn as a sketch.
    Area,
    /// The concrete cover of the face of a slab or a wall that is clicked.
    Cover,
}

/// A size of area reinforcement that is typed (millimetres, the turn in degrees).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AreaField {
    Name,
    BottomBar,
    BottomSpacing,
    TopBar,
    TopSpacing,
    /// A cover of its own; empty: that of its slab.
    Cover,
    /// How far its bars run on past its outline.
    Beyond,
    Turn,
}

/// What is done with area reinforcement, each by its place among the areas of the selected slab.
#[derive(Debug, Clone, PartialEq)]
pub enum AreaMessage {
    /// Pick this area of this slab.
    Pick(bim_core::ElementId, usize),
    /// Back to the slab itself.
    Element,
    /// Draw a new one.
    Draw,
    /// Edit its outline.
    Outline(usize),
    Remove(usize),
    /// It lies there instead of the nets of the slab, or besides them.
    Instead(usize, bool),
    /// Its bars run on past its outline over the lap the rules ask.
    Lap(usize),
    Typed(usize, AreaField, String),
}

impl RebarTool {
    pub fn label(self, l: Language) -> &'static str {
        match self {
            RebarTool::Usual => l.text("Wapening", "Reinforcement"),
            RebarTool::Stirrups => l.text("Beugels", "Stirrups"),
            RebarTool::Bars => l.text("Bijleg", "Extra bars"),
            RebarTool::Hairpins => l.text("Haarspelden", "Hairpins"),
            RebarTool::Area => l.text("Vlakwapening", "Area reinforcement"),
            RebarTool::Cover => l.text("Dekking", "Cover"),
        }
    }

    /// What to click next; `started`: the first click is made.
    pub fn hint(self, l: Language, started: bool) -> &'static str {
        match (self, started) {
            (RebarTool::Usual, _) => l.text("Klik een balk, kolom, vloer of wand · Esc: stoppen", "Click a beam, a column, a slab or a wall · Esc: stop"),
            (RebarTool::Area, _) => l.text("Klik een vloer waar de eerste hoek van het gebied komt · Esc: stoppen", "Click a slab where the first corner of the area comes · Esc: stop"),
            (RebarTool::Cover, _) => l.text("Klik een vlak van een vloer of wand · Esc: stoppen", "Click a face of a slab or a wall · Esc: stop"),
            (_, true) => l.text("Klik het einde · Esc: opnieuw", "Click the end · Esc: start again"),
            (RebarTool::Stirrups, false) => l.text("Klik op een balk of kolom waar het traject begint · Esc: stoppen", "Click a beam or a column where the stretch starts · Esc: stop"),
            (RebarTool::Bars, false) => l.text("Klik op een balk, kolom of vloer waar de bijleg begint · Esc: stoppen", "Click a beam, a column or a slab where the extra bars start · Esc: stop"),
            (RebarTool::Hairpins, false) => l.text("Klik op een vloer waar de lijn begint · Esc: stoppen", "Click a slab where the line starts · Esc: stop"),
        }
    }
}
