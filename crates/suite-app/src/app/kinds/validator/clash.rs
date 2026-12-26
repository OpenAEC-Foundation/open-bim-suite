
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// How two elements clash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Their surfaces cross.
    Crossing,
    /// The first lies inside the second, or the second inside the first.
    Inside,
    /// They are nearer than the clearance.
    Near,
    /// The second stands in the line of sight to the first (a sight-line test).
    Hidden,
    /// The opening `a` lacks steel around it (a frame test): which sides, as the bits of
    /// [`frame`], is in the clash's distance.
    Unframed,
    /// The first lies above the second within the distance asked (an above test): its distance
    /// is the gap.
    Above,
    /// An element outside the bounds of a measure test: the element is both `a` and `b`, and
    /// the distance is the value measured (m³, m² or m).
    Measured(crate::app::kinds::validator::rules::Measure),
    /// An element (a room) that holds too few or too many (a must-rule): it is both `a` and
    /// `b`, and the distance is the count or sum it holds.
    Counted(crate::app::kinds::validator::rules::Measure),
    /// The second stands in the space to work at the first (a test for room): how far from it is
    /// the distance.
    Blocked,
}
