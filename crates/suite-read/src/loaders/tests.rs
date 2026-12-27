use super::*;

#[test]
fn an_extension_is_what_stands_behind_the_last_dot() {
    let said = [("house.IFC", "ifc"), ("a.b/house.Source.ifcX", "ifcx"), ("house", ""), ("house.", ""), (".ifc", ""), ("a.ifc/house", ""), ("", ""), ("ifc", "")];
    for (name, kind) in said {
        assert_eq!(extension(name), kind, "{name}");
        assert_eq!(has_extension(name, &["ifc", "ifcx"]), !kind.is_empty(), "{name}");
        assert_eq!(Source::File(name.into()).extension(), kind, "{name}");
    }
    assert!(!has_extension("house.ifc2", &["ifc"]) && !has_extension("house.ifc", &[]));
}
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn repo_file(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join(rel)
}

#[test]
fn imports_cityjson_landxml_and_cad_through_file_registry() {
    let city = load(&repo_file(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-models/cityjson-building.city.json"))).expect("CityJSON fixture");
    assert_eq!(city.format, "CityJSON");
    assert_eq!(city.triangle_count(), 12);
    assert_eq!(city.bounds.size(), [10., 8., 6.]);
    assert!(city.props.values().any(|value| value.contains("demo-building")));
    let terrain = load(&repo_file(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-models/landxml-terrain.xml"))).expect("LandXML fixture");
    assert_eq!(terrain.format, "LandXML");
    assert_eq!(terrain.triangle_count(), 2);
    let cad = load(&repo_file(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-models/cad-faces.dxf"))).expect("independent DXF fixture");
    assert_eq!(cad.triangle_count(), 2);
    assert_eq!(cad.bounds.size(), [1., 1., 0.]);
    for extension in ["dwg", "dxf", "json", "cityjson", "jsonl", "landxml", "xml"] {
        assert!(supported_extensions().contains(&extension), "{extension}");
    }
}

/// The robustness test must be able to fail: a reader that panics on a damaged file is reported.
#[test]
#[should_panic(expected = "damaged files made the reader panic")]
fn the_damage_check_reports_a_panic() {
    damage::assert_robust("broken", b"0123456789abcdef", |bytes| {
        let _ = bytes[15]; // truncated files are shorter than the seed
    });
}

#[test]
fn the_damage_check_passes_a_reader_that_rejects() {
    damage::assert_robust("careful", b"0123456789abcdef", |bytes| {
        let _ = bytes.get(15);
    });
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_panic_in_a_reader_becomes_an_error() {
    let message = guarded("broken.xyz", || -> u8 { panic!("index out of bounds") }).unwrap_err();
    assert!(message.starts_with("broken.xyz: the file is damaged"), "{message}");
    assert!(message.contains("index out of bounds"), "{message}");
    assert_eq!(guarded("fine.xyz", || 7).unwrap(), 7);
}

#[test]
fn a_load_gives_one_answer_the_model_or_that_it_was_cancelled() {
    let cube = Source::File(repo_file("test-models/test-cube.obj"));
    let progress = Progress::default();
    assert!(progress.cancel(), "nothing answered yet");
    assert_eq!(load_stack(std::slice::from_ref(&cube), &progress).err().as_deref(), Some(CANCELLED));
    assert!(!progress.answer(), "the reader has nothing to say any more");
    // the other way round: the model is on its way, there is nothing left to cancel
    let progress = Progress::default();
    assert!(progress.answer());
    assert!(!progress.cancel());
    assert!(load_stack(&[cube], &progress).is_ok());
}

#[test]
fn loads_obj_cube() {
    let m = load(&repo_file(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-models/test-cube.obj"))).expect("obj");
    assert!(m.triangle_count() >= 12, "{} triangles", m.triangle_count());
    assert!(m.bounds.is_valid());
}

#[test]
fn loads_stl_cube() {
    let m = load(&repo_file(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-models/test-cube.stl"))).expect("stl");
    assert_eq!(m.triangle_count(), 12);
    assert!(m.bounds.is_valid());
}

#[test]
fn loads_bytes_as_from_a_browser() {
    let data = std::fs::read(repo_file(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-models/test-cube.stl"))).unwrap();
    let source = Source::Bytes { name: "cube.STL".into(), data: Arc::new(data) };
    let m = load_with(&source, &Progress::default()).expect("stl bytes");
    assert_eq!(m.triangle_count(), 12);
    assert_eq!(m.file_name(), "cube.STL");
    assert!(m.file_size.get() > 0);
}

#[test]
fn extracted_readers_remain_registered() {
    for (extension, name) in [("skp", "SketchUp"), ("db1", "Tekla Structures"), ("ply", "PLY"), ("ndw", "Allplan"), ("dgn", "MicroStation DGN"), ("pln", "Archicad"), ("pla", "Archicad"), ("ipt", "Inventor"), ("iam", "Inventor"), ("3mf", "3MF"), ("dae", "COLLADA"), ("fbx", "FBX"), ("off", "OFF"), ("3ds", "3DS"), ("geojson", "GeoJSON"), ("gml", "CityGML"), ("citygml", "CityGML"), ("btlx", "BTLx"), ("usdz", "USD"), ("las", "LAS"), ("laz", "LAS"), ("e57", "E57"), ("xyz", "XYZ"), ("txt", "XYZ"), ("csv", "XYZ"), ("asc", "XYZ"), ("pts", "PTS"), ("ptx", "PTX"), ("pcd", "PCD"), ("shp", "Shapefile"), ("wrl", "VRML / X3D"), ("x3d", "VRML / X3D"), ("x3dv", "VRML / X3D"), ("amf", "AMF"), ("ifcx", "IFCX"), ("stp", "STEP"), ("step", "STEP"), ("stpz", "STEP"), ("3dm", "Rhino"), ("vwx", "Vectorworks"), ("sta", "Vectorworks"), ("sldprt", "SolidWorks"), ("sldasm", "SolidWorks"), ("par", "Solid Edge"), ("psm", "Solid Edge"), ("asm", "Solid Edge")] {
        let loader = registry().into_iter().find(|l| l.extensions().contains(&extension)).expect(extension);
        assert_eq!(loader.name(), name);
    }
}

#[test]
fn loads_ply_bytes_into_the_app_model() {
    let data = b"ply\nformat ascii 1.0\nelement vertex 4\nproperty float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0 255 0 0\n1 0 0 0 255 0\n1 1 0 0 0 255\n0 1 0 255 255 255\n4 0 1 2 3\n";
    let source = Source::Bytes { name: "scan.PLY".into(), data: Arc::new(data.to_vec()) };
    let model = load_with(&source, &Progress::default()).expect("PLY app adapter");
    assert_eq!(model.format, "PLY");
    assert_eq!(model.triangle_count(), 2);
    assert_eq!(model.bounds.min, [0.0; 3]);
    assert_eq!(model.bounds.max, [1.0, 1.0, 0.0]);
    let layer = &model.layers[0];
    assert_eq!(layer.name, "scan");
    assert_eq!(layer.normals, [0.0, 0.0, 1.0].repeat(4));
    assert_eq!(layer.colors.as_ref().unwrap()[0], [255, 0, 0, 255]);
    assert_eq!(layer.colors.as_ref().unwrap()[2], [0, 0, 255, 255]);
}

#[test]
fn a_tekla_model_folder_opens_as_its_model() {
    let root = std::env::temp_dir().join(format!("o3v-tekla-folder-{}", std::process::id()));
    let folder = root.join("Huis");
    std::fs::create_dir_all(&folder).unwrap();
    assert!(!opens_folder(&folder), "an empty folder is no model");
    assert!(loader_for(&Source::from(folder.as_path())).is_err());
    std::fs::write(folder.join("Huis.db1"), b"").unwrap();
    assert!(opens_folder(&folder));
    assert_eq!(loader_for(&Source::from(folder.as_path())).unwrap().name(), "Tekla Structures");
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn extracted_skp_reader_loads_files_and_browser_bytes() {
    let path = repo_file(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-models/TestModel.skp"));
    let file = load(&path).expect("SketchUp file");
    let source = Source::Bytes { name: "TestModel.SKP".into(), data: Arc::new(std::fs::read(path).unwrap()) };
    let bytes = load_with(&source, &Progress::default()).expect("SketchUp browser bytes");
    assert!(file.triangle_count() > 100);
    assert_eq!(file.triangle_count(), bytes.triangle_count());
    assert_eq!(file.bounds, bytes.bounds);
    assert_eq!(file.props, bytes.props);
    assert!(bytes.layers.iter().all(|l| l.colors.as_ref().is_some_and(|c| c.len() == l.vertex_count())));
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn default_desktop_registers_revit_in_the_open_dialog() {
    let extensions = supported_extensions();
    assert!(extensions.contains(&"rvt"));
    assert!(extensions.contains(&"rfa"));
    let source = Source::Bytes { name: "test.RVT".into(), data: Arc::new(Vec::new()) };
    let error = load_with(&source, &Progress::default()).unwrap_err();
    assert!(error.contains("Revit files open in the desktop app only"), "{error}");
}

#[test]
fn loads_the_model_a_dicom_file_carries() {
    // an Encapsulated STL of a 40 x 20 x 10 mm block: millimetres become metres
    let stl = load(&repo_file(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-models/dicom-implant-stl.dcm"))).expect("DICOM STL");
    assert_eq!(stl.format, "DICOM");
    assert_eq!(stl.triangle_count(), 12);
    let size = stl.bounds.size();
    assert!((size[0] - 0.04).abs() < 1e-6 && (size[1] - 0.02).abs() < 1e-6 && (size[2] - 0.01).abs() < 1e-6, "{size:?}");
    // an Encapsulated OBJ, coloured by the material library beside it, kept in its own frame
    let obj = load(&repo_file(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-models/dicom-obj/model.dcm"))).expect("DICOM OBJ");
    assert_eq!(obj.triangle_count(), 4);
    assert_eq!(obj.layers[0].color, [0.89, 0.85, 0.72]);
    assert!((obj.bounds.max[2] - 0.03).abs() < 1e-6 && obj.bounds.min[1] >= 0.0, "{:?}", obj.bounds);
    // the library alone says what it is
    let error = load(&repo_file(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-models/dicom-obj/material.dcm"))).unwrap_err();
    assert!(error.contains("material library"), "{error}");
}

#[test]
fn loads_3mf_through_its_reader() {
    let model = load(&repo_file(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-models/test-sphere.3mf"))).expect("3MF sphere");
    assert_eq!(model.format, "3MF");
    assert!(model.triangle_count() > 1000, "{}", model.triangle_count());
    // a 10 mm radius sphere, in metres
    assert!(model.bounds.size().iter().all(|&s| (s - 0.02).abs() < 0.001), "{:?}", model.bounds.size());
    assert!(model.props.values().any(|p| p.contains("\"Object id\"")));
}

#[test]
fn loads_an_opendrive_network_at_its_place() {
    let model = load(&repo_file(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-models/opendrive-street.xodr"))).expect("OpenDRIVE file");
    assert_eq!(model.format, "OpenDRIVE");
    let names: Vec<&str> = model.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["biking", "border", "driving", "parking", "shoulder", "sidewalk", "reference lines"]);
    // the lanes are pickable, with their road and lane
    assert!(model.props.values().any(|p| p.contains("\"Road name\":\"Hoofdstraat\"") && p.contains("\"Lane\":\"-3\"")));
    // the reference lines are lines, the lanes triangles
    let lines = model.layers.last().unwrap();
    assert!(lines.indices.is_empty() && !lines.lines.is_empty());
    // placed by the header offset in the Dutch grid, which the file properties name
    assert!(model.project.info.iter().any(|(k, v)| k == "Coordinate reference system" && v.contains("+proj=sterea")));
    assert!(model.project.info.iter().any(|(k, v)| k == "OpenDRIVE world origin" && v == "155000, 463000, 0"));
}

#[test]
fn loads_a_urdf_robot_with_its_mesh_file() {
    let model = load(&repo_file(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-models/urdf-arm/arm_description/urdf/arm.urdf"))).expect("URDF file");
    assert_eq!(model.format, "URDF");
    let names: Vec<&str> = model.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["base_link", "shoulder_link", "upper_arm_link", "upper_arm_link", "forearm_link", "tool_link"]);
    // the gripper (an STL in millimetres) is read from the package, scaled and placed at the
    // wrist, 0.9 m up and 0.5 m out, its fingers pointing on along X in the robot's orange
    let gripper = model.layers.last().unwrap();
    assert_eq!(gripper.color, [0.95, 0.45, 0.1]);
    let xs = gripper.positions.chunks_exact(3).map(|p| p[0]);
    let (lo, hi) = xs.fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
    assert!((lo - 0.49).abs() < 1e-4 && (hi - 0.56).abs() < 1e-4, "{lo} {hi}");
    assert!(gripper.positions.chunks_exact(3).all(|p| (p[2] - 0.9).abs() < 0.013));
    assert!(model.props.values().any(|p| p.contains("\"Joints\":\"base_turn › shoulder › elbow › wrist\"")));
    // in the browser there is no package to find the mesh in: the rest still opens
    let data = std::fs::read(repo_file(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-models/urdf-arm/arm_description/urdf/arm.urdf"))).unwrap();
    let source = Source::Bytes { name: "arm.urdf".into(), data: Arc::new(data) };
    let bytes = load_with(&source, &Progress::default()).expect("URDF bytes");
    assert_eq!(bytes.layers.len(), 5);
    assert!(bytes.project.info.iter().any(|(k, v)| k == "Mesh files not read" && v.contains("gripper.stl")));
}

#[test]
fn loads_a_magicavoxel_scene() {
    let model = load(&repo_file(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-models/voxel-house.vox"))).expect("MagicaVoxel file");
    assert_eq!(model.format, "MagicaVoxel");
    let names: Vec<&str> = model.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Huis", "Boom links", "Boom rechts"]);
    assert!(model.layers.iter().all(|l| l.colors.as_ref().is_some_and(|c| c.len() == l.vertex_count())));
    // the two trees are one model placed twice
    assert_eq!(model.layers[1].triangle_count(), model.layers[2].triangle_count());
    assert!(model.props.values().any(|p| p.contains("\"Model\":\"1\"")));
}

#[test]
fn rejects_unknown_extension() {
    let error = load(Path::new("x.unknownext")).unwrap_err();
    assert_eq!(error, "Unsupported file type: .unknownext");
    assert_eq!(desktop_only_error(&error), None);
}

#[test]
fn registers_ifc_on_every_target() {
    // the browser build opens IFC too (issue #92): the file dialog and the start screen offer it
    let loader = registry().into_iter().find(|l| l.extensions().contains(&"ifc")).expect("IFC loader");
    assert_eq!(loader.name(), "IFC");
    assert!(loader.extensions().contains(&"ifczip"));
    assert!(featured_formats().0.contains(&"IFC"));
    assert_eq!(desktop_only("ifc", &registry()), None);
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn desktop_only_formats_are_the_desktop_loaders() {
    // each format the browser points to the desktop app for is one the desktop opens
    let desktop = registry();
    for (name, extensions) in DESKTOP_ONLY {
        for extension in *extensions {
            let loader = desktop.iter().find(|l| l.extensions().contains(extension)).expect(extension);
            assert_eq!(loader.name(), *name);
            assert_eq!(desktop_only(extension, &desktop), None, "{extension}");
        }
    }
    assert!(featured_formats().0.contains(&"Revit"));
}

#[test]
fn points_desktop_only_formats_to_the_desktop_app() {
    // as in the browser build: the registry without the desktop-only loaders
    let web: Vec<&'static dyn Loader> =
        registry().into_iter().filter(|l| !DESKTOP_ONLY.iter().any(|(name, _)| *name == l.name())).collect();
    for (extension, format) in [("rvt", "Revit"), ("rfa", "Revit"), ("vxz", "Vertex BD"), ("vxm", "Vertex BD"), ("btl", "BTL")] {
        let error = unsupported(extension, &web);
        assert_eq!(error, format!("{format} needs the desktop app"));
        assert_eq!(desktop_only_error(&error), Some(format));
        assert!(desktop_only_message(format, true).contains("vereist de desktop-app"));
    }
    assert_eq!(unsupported("abc", &web), "Unsupported file type: .abc");
}

#[test]
#[cfg(target_arch = "wasm32")]
fn browser_points_revit_to_the_desktop_app() {
    let source = Source::Bytes { name: "house.RVT".into(), data: Arc::new(Vec::new()) };
    let error = load_with(&source, &Progress::default()).unwrap_err();
    assert_eq!(desktop_only_error(&error), Some("Revit"));
    assert!(!featured_formats().0.contains(&"Revit"));
}

#[test]
fn featured_formats_come_from_the_registry_in_order() {
    let (featured, others) = featured_formats();
    let names: Vec<&str> = registry().iter().map(|l| l.name()).collect();
    assert!(featured.iter().all(|name| names.contains(name)));
    assert_eq!(&featured[..2], ["IFC", if cfg!(target_arch = "wasm32") { "SketchUp" } else { "Revit" }]);
    assert!(featured.ends_with(&["SketchUp", "glTF", "OBJ", "STL", "PLY"]), "{featured:?}");
    assert!(others > 20, "{others}");
}
