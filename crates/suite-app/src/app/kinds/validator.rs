//! Data types of the validator product that the core holds (the app's state and messages).
//! They live here, below the product, so the core does not depend on it; the product
//! re-exports them at their old paths.

pub mod work_packages;
pub mod collab;
pub mod events;
pub mod rules;
pub mod inform;
pub mod rule_views;
pub mod classify;
pub mod cloud;
pub mod bcf_api;
pub mod bsdd;
pub mod share;
pub mod deviation;
pub mod state;
pub mod view;
pub mod packages;
pub mod reports;
pub mod clash;
