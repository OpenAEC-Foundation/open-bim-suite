
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What a report takes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// The checks, the clashes and the issues.
    All,
    /// The issues alone.
    Issues,
}
