#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use crate::app::kinds::validator::deviation::Summary;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
use std::sync::Arc;

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What the panel keeps of it.
#[derive(Debug)]
pub struct State {
    /// The tolerance as typed (millimetres).
    pub tolerance: String,
    pub summary: Option<Summary>,
    pub running: bool,
    pub run: u64,
    /// The clouds' own colours, to give back: the open model's place, its layer, its colours.
    pub own: Vec<(usize, usize, Option<Vec<[u8; 4]>>)>,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Default for State {
    fn default() -> Self {
        State { tolerance: "20".into(), summary: None, running: false, run: 0, own: Vec::new() }
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
#[derive(Debug, Clone)]
pub enum Event {
    Tolerance(String),
    Compare,
    /// Moves the scan onto the model, then compares.
    Align,
    /// The colours of the points per layer of the scene, and the summary.
    Done(u64, Arc<Vec<(usize, Vec<[u8; 4]>)>>, Summary),
    Off,
    Pick(usize),
    Issues,
}
