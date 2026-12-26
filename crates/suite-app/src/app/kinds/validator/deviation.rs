#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use glam::Vec3;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What the comparison of a cloud with a model gave.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Summary {
    pub points: usize,
    /// Within the tolerance; further than it but near a surface; with no surface within reach.
    pub within: usize,
    pub off: usize,
    pub far: usize,
    /// Of the points near a surface: the mean distance and the largest (metres).
    pub mean: f32,
    pub worst: f32,
    /// How many points lie in each fifth of the tolerance, up to twice the tolerance, and beyond.
    pub histogram: [usize; 11],
    pub hot_spots: Vec<HotSpot>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A place where many points lie further from the model than allowed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HotSpot {
    /// The middle of its points.
    pub at: Vec3,
    pub points: usize,
    /// The furthest of them (metres).
    pub worst: f32,
}
