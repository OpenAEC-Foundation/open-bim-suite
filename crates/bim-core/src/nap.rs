//! Heights against the national datum (NAP).
//!
//! A project has a zero level of its own (its *peil*): the level every other level is measured
//! from. The project knows how that zero lies against the datum, as `zero`: the height of peil 0
//! in metres relative to NAP (peil 0 = NAP +1.250 is `zero = 1.25`). A level, a level mark or an
//! element's level can then be shown relative to the project zero, relative to NAP, or both.
//!
//! Heights are metres, shown to the millimetre with a sign. A height that rounds to zero is
//! shown as `+0.000`, never as `-0.000`.

/// How a height is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LevelBasis {
    /// Relative to the project zero: `+2.700`.
    #[default]
    Peil,
    /// Relative to NAP: `NAP +3.950`.
    Nap,
    /// Both: `+2.700 = NAP +3.950`.
    Both,
}

impl LevelBasis {
    /// Every basis, in the order a choice lists them.
    pub const ALL: [LevelBasis; 3] = [LevelBasis::Peil, LevelBasis::Nap, LevelBasis::Both];

    /// The word a file keeps it under.
    pub fn key(self) -> &'static str {
        match self {
            LevelBasis::Peil => "peil",
            LevelBasis::Nap => "nap",
            LevelBasis::Both => "both",
        }
    }

    /// The basis a file's word names.
    pub fn from_key(key: &str) -> Option<LevelBasis> {
        LevelBasis::ALL.into_iter().find(|b| b.key() == key)
    }
}

/// The height relative to NAP of a height `level` relative to the project zero, where the zero
/// lies at `zero` above NAP.
pub fn nap_height(level: f64, zero: f64) -> f64 {
    level + zero
}

/// The height relative to the project zero of a height `nap` relative to NAP.
pub fn peil_height(nap: f64, zero: f64) -> f64 {
    nap - zero
}

/// `z` with its sign and three decimals: `+2.700`, `-1.250`, `+0.000`.
pub fn signed(z: f64) -> String {
    let z = if z.abs() < 0.0005 { 0.0 } else { z };
    format!("{z:+.3}")
}

/// A height `level` relative to the project zero as text, on `basis`. `zero` is where the zero
/// lies above NAP; without it (the project does not say) a height is shown relative to the zero
/// whatever the basis.
pub fn level_label(level: f64, zero: Option<f64>, basis: LevelBasis) -> String {
    let Some(zero) = zero.filter(|z| z.is_finite()) else { return signed(level) };
    let nap = format!("NAP {}", signed(nap_height(level, zero)));
    match basis {
        LevelBasis::Peil => signed(level),
        LevelBasis::Nap => nap,
        LevelBasis::Both => format!("{} = {nap}", signed(level)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_height_converts_between_peil_and_nap() {
        // peil 0 lies 1.25 m above NAP: a floor 2.70 m above peil lies 3.95 m above NAP
        assert!((nap_height(2.7, 1.25) - 3.95).abs() < 1e-12);
        assert!((peil_height(3.95, 1.25) - 2.7).abs() < 1e-12);
        // peil 0 below NAP: a floor at peil -0.30 lies at NAP -1.55 when peil 0 is NAP -1.25
        assert!((nap_height(-0.3, -1.25) + 1.55).abs() < 1e-12);
        assert_eq!(peil_height(nap_height(1.234, 0.5), 0.5), 1.234);
    }

    #[test]
    fn a_height_is_shown_on_the_basis_asked() {
        assert_eq!(level_label(0.0, Some(1.25), LevelBasis::Both), "+0.000 = NAP +1.250");
        assert_eq!(level_label(0.0, Some(1.25), LevelBasis::Peil), "+0.000");
        assert_eq!(level_label(0.0, Some(1.25), LevelBasis::Nap), "NAP +1.250");
        assert_eq!(level_label(2.7, Some(1.25), LevelBasis::Both), "+2.700 = NAP +3.950");
        assert_eq!(level_label(-1.5, Some(1.25), LevelBasis::Both), "-1.500 = NAP -0.250");
        assert_eq!(level_label(-0.2, Some(-1.25), LevelBasis::Nap), "NAP -1.450");
    }

    #[test]
    fn without_a_reference_height_every_basis_shows_the_peil() {
        for basis in LevelBasis::ALL {
            assert_eq!(level_label(2.7, None, basis), "+2.700");
            assert_eq!(level_label(2.7, Some(f64::NAN), basis), "+2.700");
        }
    }

    #[test]
    fn a_height_that_rounds_to_zero_has_no_minus_sign() {
        assert_eq!(signed(-0.0001), "+0.000");
        assert_eq!(level_label(-1.2499, Some(1.25), LevelBasis::Nap), "NAP +0.000");
        assert_eq!(signed(-0.0006), "-0.001");
    }

    #[test]
    fn the_basis_comes_back_from_its_key() {
        for basis in LevelBasis::ALL {
            assert_eq!(LevelBasis::from_key(basis.key()), Some(basis));
        }
        assert_eq!(LevelBasis::from_key("sea"), None);
    }
}
