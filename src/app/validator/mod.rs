//! The Validator product: model checking, rules, clash and room checks, work packages and reports.

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod collab;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub(in crate::app) mod classify;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use classify::ClassifyExt;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub(in crate::app) mod clash_words;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use clash_words::ClashWordsExt;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub(in crate::app) mod cloud;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use cloud::CloudExt;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub(in crate::app) mod inform;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use inform::InformExt;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub(in crate::app) mod reports;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use reports::ReportsExt;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub(in crate::app) mod room_checks;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use room_checks::RoomChecksExt;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub(in crate::app) mod rule_views;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use rule_views::RuleViewsExt;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub(in crate::app) mod shape_checks;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use shape_checks::ShapeChecksExt;
pub mod work_packages;
