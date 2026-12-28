//! The readers of every format but the suite's own (IFCX and IFC, see `suite_domain::loaders`).
//!
//! To add a format: implement [`Loader`] in a new module and add it to [`readers`].

pub use suite_domain::loaders::*;

mod bounds;
mod btlx;
mod polygon;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod damaged;
mod gltf;
mod placed;
mod svx;
mod tiles;
mod obj;
mod stl;
#[cfg(not(target_arch = "wasm32"))]
mod rvt;
#[cfg(not(target_arch = "wasm32"))]
mod rvt_browser;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod rvt_saves;
#[cfg(not(target_arch = "wasm32"))]
mod rvt_drawings;
#[cfg(not(target_arch = "wasm32"))]
mod rvt_drafts;
#[cfg(not(target_arch = "wasm32"))]
mod rvt_tags;
#[cfg(not(target_arch = "wasm32"))]
mod rvt_schedules;
#[cfg(not(target_arch = "wasm32"))]
mod rvt_props;
#[cfg(not(target_arch = "wasm32"))]
mod rvt_filters;
mod skp;
mod sldprt;
mod solidedge;
mod vwx;
#[cfg(not(target_arch = "wasm32"))]
mod smc;
mod tekla;
mod tekla_analysis;
mod tbp;
mod ply;
mod cityjson;
mod landxml;
pub mod cad;
mod allplan;
mod dgn;
mod archicad;
mod inventor;
#[cfg(not(target_arch = "wasm32"))]
mod vertex;
mod threemf;
mod collada;
mod fbx;
mod off;
mod max3ds;
mod geojson;
mod citygml;
mod usd;
mod las;
mod e57;
mod xml;
mod xyz;
mod ptx;
mod splat;
mod ascgrid;
mod shapefile;
mod vrml;
mod amf;
mod step;
mod e2k;
mod ifcfem;
mod ifcfem_project;
mod sam;
mod fem;
mod rhino;
mod blend;
mod fcstd;
mod dicom;
mod xodr;
mod urdf;
mod vox;

/// Adds the readers of this crate to those of the suite's own files. Call once at start.
pub fn install() {
    add(readers());
}

/// The readers of this crate, in the order they are asked.
fn readers() -> Vec<&'static dyn Loader> {
    vec![
    &skp::SkpLoader, &tekla::TeklaLoader, &gltf::GltfLoader, &tiles::TilesLoader, &svx::SvxLoader, &obj::ObjLoader { y_up: true }, &stl::StlLoader, &ply::PlyLoader,
    &cityjson::CityJsonLoader, &landxml::LandXmlLoader, &threemf::ThreeMfLoader, &collada::ColladaLoader,
    &fbx::FbxLoader, &off::OffLoader, &max3ds::Max3dsLoader, &geojson::GeoJsonLoader, &citygml::CityGmlLoader, &usd::UsdLoader,
    &las::LasLoader, &e57::E57Loader, &xyz::PtsLoader, &ptx::PtxLoader, &splat::SpzLoader,
    &shapefile::ShapefileLoader, &vrml::VrmlLoader, &amf::AmfLoader,
    &step::StepLoader, &sam::SamLoader, &e2k::E2kLoader, &ifcfem::IfcFemLoader, &fem::VtkLoader, &fem::INP, &fem::BDF, &fem::MSH, &fem::S2K, &fem::SAF, &rhino::RhinoLoader, &vwx::VwxLoader, &sldprt::SldprtLoader, &solidedge::SolidEdgeLoader, &blend::BlendLoader, &fcstd::FcstdLoader, &dicom::DicomLoader, &xodr::XodrLoader, &urdf::UrdfLoader, &vox::VoxLoader, &cad::CadLoader, &btlx::BtlxLoader, &allplan::AllplanLoader, &dgn::DgnLoader, &archicad::ArchicadLoader, &inventor::InventorLoader,
    #[cfg(not(target_arch = "wasm32"))]
    &rvt::RvtLoader,
    #[cfg(not(target_arch = "wasm32"))]
    &vertex::VertexLoader,
    #[cfg(not(target_arch = "wasm32"))]
    &vertex::BtlLoader,
    #[cfg(not(target_arch = "wasm32"))]
    &smc::SmcLoader,
    &tbp::TbpLoader,
    // last: `.txt` and `.csv` are only point clouds when nothing else claims them
    &xyz::XyzLoader,
    ]
}

/// The damaged files of the robustness tests, shared with `tests/malformed_input.rs`; the reader
/// modules feed it the files their own tests write.
#[cfg(test)]
#[path = "../../../../tests/common/mod.rs"]
pub mod damage;

#[cfg(test)]
mod tests;

/// The tests of this crate open files as the app does.
#[cfg(test)]
#[ctor::ctor]
fn install_for_tests() {
    install();
}
