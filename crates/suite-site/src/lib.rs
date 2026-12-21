//! The GIS and map parts: maps, geo data, terrain and origins.

// the core of the application, under the paths the code of the product has always used
use suite_app::*;

pub mod gis;
pub use gis::GisExt;
pub mod geo;
pub use geo::GeoExt;
pub mod map;
pub use map::MapExt;
pub mod terrain;
pub use terrain::TerrainExt;

/// The extension traits of this product, under the path the code has always used them by.
pub(crate) mod ext {
    pub(crate) mod site {
        pub(crate) use crate::{GeoExt, GisExt, MapExt, TerrainExt};
    }
}
