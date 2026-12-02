//! The data types of the products that the core holds: the fields of `App` and the payloads of
//! `Message`. They live here, below the products, so the core does not depend on them; each
//! product re-exports its types at their old paths.

pub mod fm;
pub mod library;
pub mod modeller;
pub mod validator;
pub mod docs;
pub mod site;
pub mod pointcloud;
pub mod remote;
