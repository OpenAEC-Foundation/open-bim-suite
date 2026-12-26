//! Models of other programs, opened and saved as IFC.

use crate::{export, loaders};
use std::path::PathBuf;

fn repo_file(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join(rel)
}

/// Every test model of the repository (all formats the viewer opens) saves as IFC.
#[test]
fn saves_test_models_as_ifc() {
    let dir = std::env::temp_dir().join(format!("o3v-ifc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut saved = 0;
    for entry in std::fs::read_dir(repo_file("test-models")).unwrap() {
        let path = entry.unwrap().path();
        let Ok(model) = loaders::load(&path) else { continue };
        // point clouds are left out of IFC: nothing to save
        if model.triangle_count() == 0 {
            continue;
        }
        let out = dir.join(path.file_stem().unwrap()).with_extension("ifc");
        export::save(&model, &crate::document::Document::from_model(&model), &out, true).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let text = std::fs::read_to_string(&out).unwrap();
        assert!(text.starts_with("ISO-10303-21;") && text.trim_end().ends_with("END-ISO-10303-21;"));
        assert!(text.contains("IFCTRIANGULATEDFACESET("), "{}: no geometry", path.display());
        // and as IFC 4x3
        export::save_schema(&model, &crate::document::Document::from_model(&model), &out, true, export::IfcSchema::Ifc4x3).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let text = std::fs::read_to_string(&out).unwrap();
        assert!(text.contains("FILE_SCHEMA(('IFC4X3_ADD2'));") && text.contains("IFCTRIANGULATEDFACESET("), "{}", path.display());
        saved += 1;
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(saved >= 3, "only {saved} test models saved");
}

/// Every Rhino test model saves as IFC: polysurfaces, extrusions, meshes and SubD as
/// IfcBuildingElementProxy with their Rhino object type and id, curves, texts and hatches as
/// IfcAnnotation (curves as polylines), each with its Rhino properties.
#[test]
fn saves_rhino_models_as_ifc() {
    let dir = std::env::temp_dir().join(format!("o3v-rhino-ifc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut saved = 0;
    for entry in std::fs::read_dir(repo_file(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-models/rhino"))).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "3dm") {
            continue;
        }
        let model = loaders::load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let out = dir.join(path.file_stem().unwrap()).with_extension("ifc");
        export::save(&model, &crate::document::Document::from_model(&model), &out, true).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let text = std::fs::read_to_string(&out).unwrap();
        assert!(text.trim_end().ends_with("END-ISO-10303-21;"), "{}", path.display());
        // triangles, or only curves (linetypes.3dm) as polylines
        let geometry = text.contains("IFCTRIANGULATEDFACESET(") || text.contains("=IFCINDEXEDPOLYCURVE(");
        assert!(geometry, "{}: no geometry", path.display());
        assert!(text.contains("IFCPROPERTYSET(") && text.contains("'Rhino'"), "{}: no Rhino properties", path.display());
        if path.file_stem().is_some_and(|s| s == "lights") {
            // five lights with a place, as annotations; the box a proxy
            assert_eq!(text.matches("=IFCANNOTATION(").count(), 5, "{}", path.display());
            assert_eq!(text.matches("=IFCBUILDINGELEMENTPROXY(").count(), 1, "{}", path.display());
        }
        if path.file_stem().is_some_and(|s| s == "clipping") {
            assert_eq!(text.matches("=IFCANNOTATION(").count(), 3, "{}", path.display());
        }
        if path.file_stem().is_some_and(|s| s == "drafting") {
            // 7 curves, 6 texts and 5 hatches
            assert_eq!(text.matches("=IFCANNOTATION(").count(), 18);
            assert!(text.matches("=IFCINDEXEDPOLYCURVE(").count() >= 7);
            assert!(text.contains("'Annotation','Curve3D'") && text.contains("'Annotation','Tessellation'"));
            assert!(text.contains("IFCCURVESTYLE("));
            assert!(!text.contains("=IFCBUILDINGELEMENTPROXY("));
        }
        // read back, the curves are lines again: of their elements, in their places
        if path.file_stem().is_some_and(|s| s == "drafting" || s == "linetypes") {
            let back = loaders::load(&out).unwrap_or_else(|e| panic!("{}: {e}", out.display()));
            let lines: usize = back.layers.iter().map(|l| l.lines.len() / 2).sum();
            let curve_elements: usize = back.layers.iter().map(|l| l.line_elements.len()).sum();
            let before: usize = model.layers.iter().map(|l| l.lines.len() / 2).sum();
            assert_eq!(lines, before, "{}: line segments read back", path.display());
            assert!(curve_elements >= 7, "{}: {curve_elements} curve elements", path.display());
            let size = |m: &crate::model::Model| m.bounds.size();
            let (a, b) = (size(&model), size(&back));
            assert!((0..3).all(|k| (a[k] - b[k]).abs() < 1e-4), "{}: {a:?} against {b:?}", path.display());
        }
        if path.file_stem().is_some_and(|s| s == "dimensions") {
            // 9 dimensions, 2 leaders and 2 circles (curves)
            assert_eq!(text.matches("=IFCANNOTATION(").count(), 13);
            assert!(text.contains("'Dimension'") && text.contains("'Leader'"));
        }
        // the triangles of a small model (the stair is 4.4 mm high) are not lost to the
        // coordinate grid
        if path.file_stem().is_some_and(|s| s == "stairs") {
            let written: usize = text
                .split("IFCTRIANGULATEDFACESET(")
                .skip(1)
                .map(|set| set.split(",$)").next().unwrap_or("").matches("),(").count() + 1)
                .sum();
            let drawn = model.triangle_count();
            assert!(written as f64 >= 0.98 * drawn as f64, "stairs: {written} of {drawn} triangles written");
        }
        if path.file_stem().is_some_and(|s| s == "primitives") {
            assert!(text.contains("=IFCBUILDINGELEMENTPROXY(") && text.contains("'Polysurface'"), "object type");
            assert!(!text.contains("=IFCANNOTATION("));
        }
        saved += 1;
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(saved >= 10, "only {saved} Rhino models saved");
}
