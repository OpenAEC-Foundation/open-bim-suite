/// A part of the gizmo of a selection, by its axis (0 to 2: x, y, z).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// An arrow: along that axis.
    Arrow(usize),
    /// The square in the middle: over the plane.
    Square,
    /// A ring: a turn about that axis.
    Ring(usize),
}

/// Which parts of the gizmo show: the whole of it, the arrows, the square and each ring. A
/// setting of the program, kept between sessions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct GizmoParts {
    pub shown: bool,
    pub arrows: bool,
    pub square: bool,
    pub rings: [bool; 3],
}

impl Default for GizmoParts {
    fn default() -> Self {
        Self { shown: true, arrows: true, square: true, rings: [true; 3] }
    }
}

/// One switch of [`GizmoParts`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GizmoSwitch {
    Shown,
    Arrows,
    Square,
    Ring(usize),
}

impl GizmoSwitch {
    pub const PARTS: [GizmoSwitch; 5] = [GizmoSwitch::Arrows, GizmoSwitch::Square, GizmoSwitch::Ring(0), GizmoSwitch::Ring(1), GizmoSwitch::Ring(2)];

    pub fn label(self, l: openaec_ui::Language) -> &'static str {
        match self {
            GizmoSwitch::Shown => l.text("Gizmo tonen", "Show the gizmo"),
            GizmoSwitch::Arrows => l.text("Pijlen: verplaatsen langs een as", "Arrows: move along an axis"),
            GizmoSwitch::Square => l.text("Vierkant: verplaatsen in het vlak", "Square: move over the plane"),
            GizmoSwitch::Ring(0) => l.text("Ring X: draaien om x", "Ring X: turn about x"),
            GizmoSwitch::Ring(1) => l.text("Ring Y: draaien om y", "Ring Y: turn about y"),
            GizmoSwitch::Ring(_) => l.text("Ring Z: draaien om z", "Ring Z: turn about z"),
        }
    }
}

impl GizmoParts {
    fn field(&mut self, switch: GizmoSwitch) -> &mut bool {
        match switch {
            GizmoSwitch::Shown => &mut self.shown,
            GizmoSwitch::Arrows => &mut self.arrows,
            GizmoSwitch::Square => &mut self.square,
            GizmoSwitch::Ring(k) => &mut self.rings[k.min(2)],
        }
    }

    pub fn has(mut self, switch: GizmoSwitch) -> bool {
        *self.field(switch)
    }

    pub fn toggle(&mut self, switch: GizmoSwitch) {
        let on = self.field(switch);
        *on = !*on;
    }
}

/// What moves by the gizmo of a selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gizmo {
    pub part: Part,
}

/// What the canvas of the gizmo says.
#[derive(Debug, Clone, Copy)]
pub enum GizmoEvent {
    Press(Part),
    Drag { x: f32, y: f32, width: f32, height: f32 },
    Release,
}
