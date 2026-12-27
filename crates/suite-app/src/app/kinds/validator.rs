//! Data types of the validator product that the core holds (the app's state and messages).
//! They live here, below the product, so the core does not depend on it; the product
//! re-exports them at their old paths.

pub mod work_packages;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod collab;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod events;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod rules;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod inform;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod rule_views;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod classify;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod cloud;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod bcf_api;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod bsdd;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod share;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod layout;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod deviation;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod state;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod view;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod packages;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod reports;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod clash;
