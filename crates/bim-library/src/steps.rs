//! Connections made of steps: what is done to two members where the one ends at the face of the
//! other, as data. A type of the library with such steps ([`crate::connection::Recipe::Steps`])
//! needs no code of its own, whatever its members are of: steel, timber, or runs of a service.
//!
//! The steps are laid out in the joint's own directions, from the point where the axis of the
//! member that stops meets the face of the one that runs through: **out** of that face, **across**
//! the member that stops (over its width) and **up** it (over its height). A size is a number of
//! metres and shares of three sizes the members give it ([`Measures`]), so a type fits every
//! section: `50 + 0,5h` is 50 mm more than half the height.
//!
//! Where more than one member stops at the one that runs through, every step is done for each of
//! them, in its own directions, until a step says whom the next ones are for ([`Step::For`]): a
//! plate they share is made once, for the first.

use crate::{millimetres, Lang};
use serde::{Deserialize, Serialize};

/// The sizes of the members a [`Size`] is measured by, in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measures {
    /// Of the one that stops, across.
    pub width: f64,
    /// Of the one that stops, up.
    pub height: f64,
    /// Of the one that runs through, from the face it is met at to the one behind it.
    pub depth: f64,
}

fn none(v: &f64) -> bool {
    *v == 0.0
}

/// A size or a place: metres, and shares of the sizes of the members.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Size {
    #[serde(skip_serializing_if = "none")]
    pub base: f64,
    #[serde(skip_serializing_if = "none")]
    pub width: f64,
    #[serde(skip_serializing_if = "none")]
    pub height: f64,
    #[serde(skip_serializing_if = "none")]
    pub depth: f64,
}

impl Size {
    pub const NONE: Size = Size::of(0.0);

    pub const fn of(base: f64) -> Self {
        Size { base, width: 0.0, height: 0.0, depth: 0.0 }
    }

    /// `base` and `share` of the width of the one that stops.
    pub const fn wide(share: f64, base: f64) -> Self {
        Size { base, width: share, height: 0.0, depth: 0.0 }
    }

    /// `base` and `share` of its height.
    pub const fn high(share: f64, base: f64) -> Self {
        Size { base, width: 0.0, height: share, depth: 0.0 }
    }

    /// `base` and `share` of the depth of the one that runs through.
    pub const fn deep(share: f64, base: f64) -> Self {
        Size { base, width: 0.0, height: 0.0, depth: share }
    }

    /// It in metres, for members that measure `m`.
    pub fn at(&self, m: &Measures) -> f64 {
        self.base + self.width * m.width + self.height * m.height + self.depth * m.depth
    }

    /// As it is typed: millimetres, and shares with the letter of what they are of (`b` the width,
    /// `h` the height, `d` the depth): `50 + 0.5h`.
    pub fn text(&self, lang: Lang) -> String {
        let mut text = String::new();
        let mut put = |value: f64, letter: &str| {
            if value == 0.0 {
                return;
            }
            let sign = match (text.is_empty(), value < 0.0) {
                (true, false) => "",
                (true, true) => "-",
                (false, false) => " + ",
                (false, true) => " - ",
            };
            let number = match value.abs() {
                v if letter.is_empty() => millimetres(v, lang),
                1.0 => String::new(),
                v => if lang.decimal_comma() { v.to_string().replace('.', ",") } else { v.to_string() },
            };
            text += &format!("{sign}{number}{letter}");
        };
        put(self.base, "");
        put(self.width, "b");
        put(self.height, "h");
        put(self.depth, "d");
        if text.is_empty() { "0".into() } else { text }
    }

    /// What is typed as [`Size::text`] writes it; none where it is no such size.
    pub fn typed(text: &str) -> Option<Self> {
        let mut size = Size::NONE;
        let plain: String = text.chars().filter(|c| !c.is_whitespace()).map(|c| if c == ',' { '.' } else { c.to_ascii_lowercase() }).collect();
        // every sign begins a term
        let mut terms: Vec<String> = Vec::new();
        for c in plain.chars() {
            if matches!(c, '+' | '-') || terms.is_empty() {
                terms.push(String::new());
            }
            terms.last_mut()?.push(c);
        }
        if terms.is_empty() {
            return None;
        }
        for term in &terms {
            let (sign, rest) = match term.strip_prefix('-') {
                Some(rest) => (-1.0, rest),
                None => (1.0, term.strip_prefix('+').unwrap_or(term)),
            };
            let (number, to, unit) = match rest.chars().last()? {
                'b' => (&rest[..rest.len() - 1], &mut size.width, 1.0),
                'h' => (&rest[..rest.len() - 1], &mut size.height, 1.0),
                'd' => (&rest[..rest.len() - 1], &mut size.depth, 1.0),
                _ => (rest, &mut size.base, 0.001),
            };
            let value = if number.is_empty() && unit == 1.0 { 1.0 } else { number.parse::<f64>().ok().filter(|v| v.is_finite())? };
            *to += sign * value * unit;
        }
        Some(size)
    }

    fn fits(&self) -> bool {
        self.base.abs() <= 5.0 && [self.width, self.height, self.depth].iter().all(|v| v.abs() <= 10.0) && self.base.is_finite()
    }
}

/// A direction of the joint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Along {
    Out,
    Across,
    Up,
}

/// What is done with a body of a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Act {
    /// It is a part of the connection: a plate, a block, a dowel.
    Part,
    /// It is added to the one that runs through (a corbel).
    AddThrough,
    /// It is added to the one that stops (a tenon).
    AddStops,
    /// It is taken out of the one that runs through (a housing).
    TakeThrough,
    /// It is taken out of the one that stops (a notch).
    TakeStops,
    /// It is taken out of both.
    TakeBoth,
}

impl Act {
    pub const ALL: [Act; 6] = [Act::Part, Act::AddThrough, Act::AddStops, Act::TakeThrough, Act::TakeStops, Act::TakeBoth];

    /// Its name in Dutch and in English.
    pub fn names(self) -> (&'static str, &'static str) {
        match self {
            Act::Part => ("onderdeel", "a part"),
            Act::AddThrough => ("vast aan het doorlopende", "added to the one running through"),
            Act::AddStops => ("vast aan het stoppende", "added to the one that stops"),
            Act::TakeThrough => ("uit het doorlopende", "taken out of the one running through"),
            Act::TakeStops => ("uit het stoppende", "taken out of the one that stops"),
            Act::TakeBoth => ("uit allebei", "taken out of both"),
        }
    }
}

/// How often a body of a step comes back, and how far apart: evenly about its place.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Repeat {
    pub count: u32,
    pub by: [Size; 3],
}

impl Default for Repeat {
    fn default() -> Self {
        Repeat { count: 1, by: [Size::NONE; 3] }
    }
}

impl Repeat {
    fn once(&self) -> bool {
        self.count == 1
    }

    /// `count` of them, `by` apart up the member that stops.
    pub const fn up(count: u32, by: Size) -> Self {
        Repeat { count, by: [Size::NONE, Size::NONE, by] }
    }

    pub const fn across(count: u32, by: Size) -> Self {
        Repeat { count, by: [Size::NONE, by, Size::NONE] }
    }
}

/// One step of a connection. Places are of the middle of what is made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "kebab-case")]
pub enum Step {
    /// The one that stops ends `gap` before the face of the other; below zero it goes in so deep.
    Stop { gap: Size },
    /// A block: `size` out, across and up.
    Block {
        at: [Size; 3],
        size: [Size; 3],
        act: Act,
        /// The key of its material, for a part.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        material: Option<String>,
        #[serde(default, skip_serializing_if = "Repeat::once")]
        repeat: Repeat,
    },
    /// A round body: a dowel, a rod, a hole.
    Rod {
        at: [Size; 3],
        along: Along,
        diameter: f64,
        length: Size,
        act: Act,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        material: Option<String>,
        #[serde(default, skip_serializing_if = "Repeat::once")]
        repeat: Repeat,
    },
    /// A bolt with its head and its nut, holding `grip` along it, in a hole through all it meets.
    Bolt {
        at: [Size; 3],
        along: Along,
        diameter: f64,
        hole: f64,
        grip: Size,
        #[serde(default, skip_serializing_if = "Repeat::once")]
        repeat: Repeat,
    },
    /// Fillet welds of this throat round the end of the one that stops, on what it ends at.
    Weld { throat: f64 },
    /// What follows is for one of the members that stop, counted from 1; for each of them at 0.
    For { member: u8 },
}

/// The most members that a step can be for one by one.
pub const MEMBERS: u8 = 8;

impl Step {
    /// What it is called in Dutch and in English.
    pub fn names(&self) -> (&'static str, &'static str) {
        match self {
            Step::Stop { .. } => ("Eind", "End"),
            Step::Block { .. } => ("Blok", "Block"),
            Step::Rod { .. } => ("Staaf", "Rod"),
            Step::Bolt { .. } => ("Bout", "Bolt"),
            Step::Weld { .. } => ("Las", "Weld"),
            Step::For { .. } => ("Voor wie", "For whom"),
        }
    }

    /// Whether it makes a part of the connection's own.
    pub fn has_part(&self) -> bool {
        matches!(self, Step::Bolt { .. } | Step::Weld { .. } | Step::Block { act: Act::Part, .. } | Step::Rod { act: Act::Part, .. })
    }

    /// Whether its sizes are ones it can have.
    fn check(&self) -> Result<(), &'static str> {
        let round = |d: f64| if d.is_finite() && (0.002..=0.5).contains(&d) { Ok(()) } else { Err("a diameter between 2 and 500 mm") };
        let sizes = |of: &[Size]| if of.iter().all(Size::fits) { Ok(()) } else { Err("sizes of at most 5 m") };
        let (at, repeat) = match self {
            Step::Stop { gap } => return sizes(&[*gap]),
            Step::Weld { throat } => return if throat.is_finite() && (0.002..=0.03).contains(throat) { Ok(()) } else { Err("a weld of 2 to 30 mm") },
            Step::For { member } => return if *member <= MEMBERS { Ok(()) } else { Err("a member of the first eight") },
            Step::Block { at, size, repeat, .. } => {
                sizes(size)?;
                (at, repeat)
            }
            Step::Rod { at, diameter, length, repeat, .. } => {
                round(*diameter)?;
                sizes(&[*length])?;
                (at, repeat)
            }
            Step::Bolt { at, diameter, hole, grip, repeat, .. } => {
                round(*diameter)?;
                if !(hole.is_finite() && *hole >= *diameter && *hole <= diameter + 0.006) {
                    return Err("holes as wide as the bolts, or up to 6 mm wider");
                }
                sizes(&[*grip])?;
                (at, repeat)
            }
        };
        sizes(at)?;
        sizes(&repeat.by)?;
        if (1..=50).contains(&repeat.count) { Ok(()) } else { Err("each step one to fifty times") }
    }
}

/// Whether `steps` can be those of a connection.
pub fn check(steps: &[Step]) -> Result<(), &'static str> {
    if !(1..=50).contains(&steps.len()) {
        return Err("one to fifty steps");
    }
    // (one for each whom the steps are for)
    if steps.split(|s| matches!(s, Step::For { .. })).any(|of| of.iter().filter(|s| matches!(s, Step::Stop { .. })).count() > 1) {
        return Err("one end for the member that stops");
    }
    steps.iter().try_for_each(Step::check)
}

/// The steps of `steps` for the member that stops as the `branch`th, counted from 0.
pub fn of_branch(steps: &[Step], branch: usize) -> impl Iterator<Item = &Step> {
    let mut on = true;
    steps.iter().filter(move |step| {
        if let Step::For { member } = step {
            on = *member == 0 || usize::from(*member) == branch + 1;
            return false;
        }
        on
    })
}

/// The steps of `beam` let 20 mm into the side of a post, over its whole section.
pub fn housed() -> Vec<Step> {
    let into = 0.02;
    vec![
        Step::Stop { gap: Size::of(-into) },
        Step::Block { at: [Size::of(-into / 2.0), Size::NONE, Size::NONE], size: [Size::of(into), Size::wide(1.0, 0.0), Size::high(1.0, 0.0)], act: Act::TakeThrough, material: None, repeat: Repeat::default() },
    ]
}

/// The steps of a member on a bearer of 50 × 50 mm under it, held to the other by two screws.
pub fn on_a_bearer() -> Vec<Step> {
    let side = 0.05;
    let under = Size::high(-0.5, -side / 2.0);
    vec![
        Step::Stop { gap: Size::NONE },
        Step::Block { at: [Size::of(side / 2.0), Size::NONE, under], size: [Size::of(side), Size::wide(1.0, 0.0), Size::of(side)], act: Act::Part, material: Some("timber".into()), repeat: Repeat::default() },
        Step::Rod { at: [Size::of(0.0), Size::NONE, under], along: Along::Out, diameter: 0.006, length: Size::of(2.0 * side), act: Act::Part, material: Some("steel".into()), repeat: Repeat::across(2, Size::wide(0.5, 0.0)) },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_typed_as_it_is_shown() {
        let m = Measures { width: 0.1, height: 0.3, depth: 0.2 };
        for (typed, metres) in [("50", 0.05), ("0.5h", 0.15), ("50 + 0,5h", 0.2), ("b - 10", 0.09), ("-20", -0.02), ("-0.5h-25", -0.175), ("2d", 0.4), ("0", 0.0)] {
            let size = Size::typed(typed).unwrap_or_else(|| panic!("{typed}"));
            assert!((size.at(&m) - metres).abs() < 1e-12, "{typed}: {}", size.at(&m));
            for lang in Lang::ALL {
                let again = Size::typed(&size.text(lang)).unwrap_or_else(|| panic!("{}", size.text(lang)));
                assert!((again.at(&m) - metres).abs() < 1e-9, "{typed}: {}", size.text(lang));
            }
        }
        for wrong in ["", "x", "5 5h h", "+", "1e999"] {
            assert_eq!(Size::typed(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn steps_hold_together_and_are_kept_as_they_are() {
        for steps in [housed(), on_a_bearer()] {
            check(&steps).unwrap();
            let text = serde_json::to_string(&steps).unwrap();
            assert_eq!(serde_json::from_str::<Vec<Step>>(&text).unwrap(), steps, "{text}");
        }
        assert!(check(&[]).is_err());
        let end = Step::Stop { gap: Size::NONE };
        assert!(check(&[end.clone(), end]).is_err());
        assert!(check(&[Step::Bolt { at: [Size::NONE; 3], along: Along::Up, diameter: 0.02, hole: 0.018, grip: Size::NONE, repeat: Repeat::default() }]).is_err());
    }
}
