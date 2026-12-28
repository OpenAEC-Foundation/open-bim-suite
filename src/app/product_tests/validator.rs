#![allow(dead_code)]
//! Tests of the validator crate that drive `update` or the views, or need the hooks of the top, so they run here.

pub mod panel;
pub mod classify;
pub mod rule_views;
pub mod packages;
pub mod timing;
pub mod clash_timing;
pub mod formats;

/// Checks and clash runs from their start to what they leave, and what ends them in between.
pub mod checks;
