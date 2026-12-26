
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A rule set in the list to choose from.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice(pub usize, pub String);

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A status or a priority in a list to choose from: as BCF names it, and as the interface says it.
#[derive(Debug, Clone, PartialEq)]
pub struct Label(pub &'static str, pub String);

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl std::fmt::Display for Label {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}
