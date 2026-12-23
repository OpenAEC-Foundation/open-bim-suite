//! Tests that came with the crates of the products but need the top layer (`update`, the views),
//! so they run here.

pub mod commands;
pub mod fm;
pub mod input;
pub mod site;
pub mod docs;
pub mod library;
pub mod modeller;
pub mod modeller_showcase;
pub mod timber_house;
pub mod piles;
#[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
pub mod pointcloud;
pub mod type_select;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod validator;
