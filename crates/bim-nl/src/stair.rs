//! The least a stair has to be by the Dutch building decree (Besluit bouwwerken leefomgeving)
//! in a building that is there: table 3.20 and article 3.21.
//!
//! These are the lowest limits the decree has; a new building asks more of a stair, and that is
//! not in here. Nor are the headroom, the handrail and the space at the foot and the head of the
//! stair: they lie outside the stair itself. An aid for drawing, not a permit check.

/// The least width of a stair (metres).
pub const WIDTH: f64 = 0.7;
/// The least depth of a tread on the climbing line.
pub const TREAD: f64 = 0.13;
/// The most a step goes up.
pub const RISER: f64 = 0.22;
/// The least size of a landing, both ways.
pub const LANDING: f64 = 0.7;

/// Half a millimetre: a size is typed and rounded to that.
const ROUNDING: f64 = 5e-4;

/// What of a stair is held to a limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Width,
    Tread,
    Riser,
    Landing,
}

/// The sizes of a stair (metres); what it has not is left out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stair {
    pub width: Option<f64>,
    pub tread: f64,
    pub riser: f64,
    pub landing: Option<f64>,
}

/// A size of a stair beside its limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Finding {
    pub size: Size,
    pub is: f64,
    pub limit: f64,
    pub meets: bool,
}

/// Every size of `stair` beside the limit of a building that is there.
pub fn existing(stair: &Stair) -> Vec<Finding> {
    let least = |size, is: f64, limit| Finding { size, is, limit, meets: is >= limit - ROUNDING };
    let mut found: Vec<Finding> = stair.width.map(|w| least(Size::Width, w, WIDTH)).into_iter().collect();
    found.push(least(Size::Tread, stair.tread, TREAD));
    found.push(Finding { size: Size::Riser, is: stair.riser, limit: RISER, meets: stair.riser <= RISER + ROUNDING });
    found.extend(stair.landing.map(|w| least(Size::Landing, w, LANDING)));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stair_is_held_to_every_limit_it_has_a_size_for() {
        let usual = Stair { width: Some(0.9), tread: 0.22, riser: 0.185, landing: None };
        assert!(existing(&usual).iter().all(|f| f.meets) && existing(&usual).len() == 3);
        // on its limits it meets them, just past them it does not
        let least = Stair { width: Some(0.7), tread: 0.13, riser: 0.22, landing: Some(0.7) };
        assert!(existing(&least).iter().all(|f| f.meets));
        let past = Stair { width: Some(0.69), tread: 0.129, riser: 0.221, landing: Some(0.69) };
        assert_eq!(existing(&past).iter().filter(|f| !f.meets).count(), 4);
        // a stair in an outline has no one width
        assert!(existing(&Stair { width: None, ..usual }).iter().all(|f| f.size != Size::Width));
    }
}
