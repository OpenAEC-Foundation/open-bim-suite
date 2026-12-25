//! The concrete cover of reinforcing steel by EN 1992-1-1 with the Dutch national annex.
//!
//! The nominal cover, the one on a drawing, is the least cover and what the work may be off:
//! `cnom = cmin + Δcdev`, with `cmin = max(cmin,b; cmin,dur; 10 mm)` and Δcdev 5 mm.
//!
//! - **Bond**, `cmin,b`: the diameter of the bar.
//! - **Durability**, `cmin,dur`: by the exposure class of the face and the structural class
//!   (table 4.4N as amended by the annex). The structural class starts at S4 for 50 years and
//!   goes up or down by table 4.3N: two up for 100 years, one up for 75; one down each for
//!   concrete strong enough for the exposure class, for the shape of a plate, and for a
//!   production of the concrete whose quality is assured.
//!
//! The values were taken from published tables that state them after the annex (NB with A1), and
//! agree with a published calculation; not from the standard itself. Not in here: concrete cast
//! against the ground or on an uneven face, abrasion, prestressing steel, fire, the lower
//! Δcdev of a measured production, and the limit one class lower for entrained air. An aid for
//! detailing, not a design check: an engineer answers for the cover.

/// What the work may be off (millimetres).
pub const DEVIATION: f64 = 5.0;
/// The least cover whatever the rest says (millimetres).
const LEAST: f64 = 10.0;

/// The exposure classes that ask a cover: those that attack the reinforcement. Freezing (XF) and
/// chemical attack (XA) ask it of the concrete, not of the cover.
pub const CLASSES: [&str; 11] = ["X0", "XC1", "XC2", "XC3", "XC4", "XD1", "XD2", "XD3", "XS1", "XS2", "XS3"];

/// The least cover for durability (millimetres) of structural classes S1 to S6, by column.
const DURABILITY: [[f64; 7]; 6] = [
    [10.0, 10.0, 10.0, 15.0, 20.0, 25.0, 25.0],
    [10.0, 10.0, 15.0, 20.0, 25.0, 30.0, 30.0],
    [10.0, 10.0, 20.0, 25.0, 30.0, 35.0, 35.0],
    [10.0, 15.0, 25.0, 30.0, 35.0, 40.0, 40.0],
    [15.0, 20.0, 30.0, 35.0, 40.0, 45.0, 45.0],
    [20.0, 25.0, 35.0, 40.0, 45.0, 50.0, 50.0],
];

/// The column of [`DURABILITY`] of an exposure class, and the cylinder strength (N/mm²) from
/// which the structural class goes one down.
fn of_class(class: &str) -> Option<(usize, f64)> {
    Some(match class.trim().to_ascii_uppercase().as_str() {
        "X0" => (0, 30.0),
        "XC1" => (1, 30.0),
        "XC2" | "XC3" => (2, 35.0),
        "XC4" => (3, 40.0),
        "XD1" | "XS1" => (4, 40.0),
        "XD2" => (5, 40.0),
        "XS2" => (5, 45.0),
        "XD3" | "XS3" => (6, 45.0),
        _ => return None,
    })
}

/// What the structural class of an element goes by.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Conditions {
    /// How long it is made for (years).
    pub life: f64,
    /// The cylinder strength of its concrete (N/mm²).
    pub fck: f64,
    /// It has the shape of a plate, and the work does not shift its reinforcement.
    pub plate: bool,
    /// The quality of the production of its concrete is assured.
    pub controlled: bool,
}

/// A cover asked, and what it comes from (millimetres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Asked {
    /// 1 to 6: S1 to S6.
    pub structural_class: u8,
    pub durability: f64,
    pub bond: f64,
    /// The cover to draw.
    pub nominal: f64,
}

/// The structural class (1 to 6) of an element whose face is in exposure class `class`.
pub fn structural_class(class: &str, conditions: &Conditions) -> Option<u8> {
    let (_, strong) = of_class(class)?;
    let up = if conditions.life > 75.0 { 2 } else { i32::from(conditions.life > 50.0) };
    let down = i32::from(conditions.fck >= strong) + i32::from(conditions.plate) + i32::from(conditions.controlled);
    Some((4 + up - down).clamp(1, 6) as u8)
}

/// The cover asked of a face in exposure class `class` over bars of `diameter` (metres; 0: none
/// yet). `None` for what is no class that asks a cover.
pub fn asked(class: &str, diameter: f64, conditions: &Conditions) -> Option<Asked> {
    let structural_class = structural_class(class, conditions)?;
    let durability = DURABILITY[usize::from(structural_class) - 1][of_class(class)?.0];
    let bond = diameter.max(0.0) * 1000.0;
    Some(Asked { structural_class, durability, bond, nominal: durability.max(bond).max(LEAST) + DEVIATION })
}

#[cfg(test)]
mod tests {
    use super::*;

    const USUAL: Conditions = Conditions { life: 50.0, fck: 25.0, plate: false, controlled: false };

    #[test]
    fn the_cover_for_fifty_years_is_that_of_structural_class_s4() {
        let nominal = CLASSES.map(|c| asked(c, 0.010, &USUAL).unwrap().nominal);
        // 5 mm on the least covers 10, 15, 25, 25, 30 and 35 to 40
        assert_eq!(nominal, [15.0, 20.0, 30.0, 30.0, 35.0, 40.0, 45.0, 45.0, 40.0, 45.0, 45.0]);
        assert_eq!(asked("xc4 ", 0.010, &USUAL).map(|a| a.structural_class), Some(4));
        assert_eq!((asked("XF1", 0.010, &USUAL), asked("", 0.0, &USUAL)), (None, None));
    }

    #[test]
    fn a_published_calculation_comes_out_the_same() {
        // a foundation beam for 100 years in C30/37 with Ø16: S6, 35 for durability, 40 to draw
        let hundred = Conditions { life: 100.0, fck: 30.0, ..USUAL };
        assert_eq!(asked("XC3", 0.016, &hundred), Some(Asked { structural_class: 6, durability: 35.0, bond: 16.0, nominal: 40.0 }));
        // the same with its production assured, in XC4: S5, 35 and 40
        assert_eq!(asked("XC4", 0.016, &Conditions { controlled: true, ..hundred }), Some(Asked { structural_class: 5, durability: 35.0, bond: 16.0, nominal: 40.0 }));
        // a quay wall in the tidal zone for 100 years: 50 for durability
        assert_eq!(asked("XS3", 0.016, &hundred).unwrap().durability, 50.0);
        // XS1 in C45/55 goes one class down from S4 and with another one: S2, 25
        assert_eq!(asked("XS1", 0.016, &Conditions { fck: 45.0, controlled: true, ..USUAL }).map(|a| (a.structural_class, a.durability)), Some((2, 25.0)));
    }

    #[test]
    fn the_structural_class_goes_by_life_strength_shape_and_production() {
        let class = |c: &str, conditions: Conditions| structural_class(c, &conditions).unwrap();
        assert_eq!([50.0, 75.0, 100.0].map(|life| class("XC1", Conditions { life, ..USUAL })), [4, 5, 6]);
        // concrete just strong enough for the exposure class, and just not
        for (c, strong) in [("XC1", 30.0), ("XC3", 35.0), ("XC4", 40.0), ("XD2", 40.0), ("XS2", 45.0), ("XD3", 45.0)] {
            assert_eq!((class(c, Conditions { fck: strong, ..USUAL }), class(c, Conditions { fck: strong - 5.0, ..USUAL })), (3, 4), "{c}");
        }
        // everything in its favour ends at S1, never under it
        assert_eq!(class("XC1", Conditions { fck: 50.0, plate: true, controlled: true, ..USUAL }), 1);
        // a thick bar asks more than the surroundings do
        assert_eq!(asked("XC1", 0.032, &USUAL).unwrap().nominal, 37.0);
        // a harsher class or structural class never asks less
        for rows in DURABILITY.windows(2) {
            assert!(rows[0].iter().zip(&rows[1]).all(|(a, b)| a <= b));
        }
        assert!(DURABILITY.iter().all(|row| row.windows(2).all(|w| w[0] <= w[1])));
    }
}
