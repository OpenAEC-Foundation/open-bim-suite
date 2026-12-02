//! The Validator product: model checking, rules, clash and room checks, work packages and reports.

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod collab;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub(in crate::app) mod classify;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub(in crate::app) mod clash_words;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub(in crate::app) mod cloud;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub(in crate::app) mod inform;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub(in crate::app) mod reports;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub(in crate::app) mod room_checks;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub(in crate::app) mod rule_views;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub(in crate::app) mod shape_checks;
pub mod work_packages;
