/// What is made of a mass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MassPart {
    Floors,
    Walls,
    Roofs,
    /// The body itself stays.
    Keep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MassOptions {
    pub floors: bool,
    pub walls: bool,
    pub roofs: bool,
    pub keep: bool,
}

impl Default for MassOptions {
    fn default() -> Self {
        Self { floors: true, walls: true, roofs: true, keep: false }
    }
}

impl MassOptions {
    pub fn set(&mut self, part: MassPart, on: bool) {
        *match part {
            MassPart::Floors => &mut self.floors,
            MassPart::Walls => &mut self.walls,
            MassPart::Roofs => &mut self.roofs,
            MassPart::Keep => &mut self.keep,
        } = on;
    }
}

/// The building made of a free body.
#[derive(Debug, Clone, Copy)]
pub enum MassMessage {
    Part(MassPart, bool),
    Make,
}
