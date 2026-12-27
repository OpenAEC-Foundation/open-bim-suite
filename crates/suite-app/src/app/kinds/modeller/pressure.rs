/// What the ducts and the pipes are coloured by in place of the service they are of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunColour {
    /// How much flows through them.
    Flow,
    /// How fast it flows.
    Speed,
    /// What is lost to friction in every metre.
    Friction,
}

impl RunColour {
    pub const ALL: [RunColour; 3] = [RunColour::Flow, RunColour::Speed, RunColour::Friction];

    /// The command that switches it on and off.
    pub fn command(self) -> &'static str {
        match self {
            RunColour::Flow => "mep.colour-flow",
            RunColour::Speed => "mep.colour-speed",
            RunColour::Friction => "mep.colour-friction",
        }
    }

    pub fn label(self, l: openaec_ui::Language) -> &'static str {
        match self {
            RunColour::Flow => l.text("Kleur: volumestroom", "Colour: flow"),
            RunColour::Speed => l.text("Kleur: snelheid", "Colour: speed"),
            RunColour::Friction => l.text("Kleur: wrijving", "Colour: friction"),
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            RunColour::Flow => "m³/h",
            RunColour::Speed => "m/s",
            RunColour::Friction => "Pa/m",
        }
    }
}

/// The colours the runs show in place of those of their services.
#[derive(Debug, Clone, Default)]
pub struct RunColours {
    /// What they stand for; none: every element has its own.
    pub by: Option<RunColour>,
    pub of: std::collections::HashMap<bim_core::ElementId, [u8; 3]>,
    /// The least and the most, of the ducts and of the pipes: they are coloured apart, as what is
    /// slow in a duct is fast in a pipe.
    pub ranges: Vec<(bim_core::LinearKind, f64, f64)>,
}
