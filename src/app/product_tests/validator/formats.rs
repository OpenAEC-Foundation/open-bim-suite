#![allow(dead_code)]
//! The same small building as IFC-SPF and as IFCX is the same to all that looks at it: the element
//! tree, the properties pane and the Validator.

use crate::app::ext::*;
use crate::app::App;
use crate::loaders::ifc_facts::Facet;
use suite_app::app::common::element_tree::TreeBy;
use suite_validator::panel::*;
use std::sync::Arc;

/// Two walls on two storeys: one of a type, with a fire rating, a class and a system it is part
/// of; the other of concrete.
const STEP: &str = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('s.ifc','',(''),(''),'','','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;
#1=IFCCARTESIANPOINT((0.,0.,0.));
#2=IFCDIRECTION((0.,0.,1.));
#4=IFCAXIS2PLACEMENT3D(#1,$,$);
#5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#4,$);
#6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);
#7=IFCUNITASSIGNMENT((#6));
#8=IFCPROJECT('0YvctVUKr0kugbFTf53O9L',$,'Two walls',$,$,$,$,(#5),#7);
#9=IFCLOCALPLACEMENT($,#4);
#10=IFCBUILDING('1YvctVUKr0kugbFTf53O9L',$,'House',$,$,#9,$,$,.ELEMENT.,$,$,$);
#11=IFCBUILDINGSTOREY('2YvctVUKr0kugbFTf53O9L',$,'Ground floor',$,$,#9,$,$,.ELEMENT.,0.);
#12=IFCBUILDINGSTOREY('3YvctVUKr0kugbFTf53O9L',$,'First floor',$,$,#9,$,$,.ELEMENT.,3.);
#13=IFCRELAGGREGATES('4YvctVUKr0kugbFTf53O9L',$,$,$,#8,(#10));
#14=IFCRELAGGREGATES('5YvctVUKr0kugbFTf53O9L',$,$,$,#10,(#11,#12));
#15=IFCCARTESIANPOINT((0.,0.));
#16=IFCAXIS2PLACEMENT2D(#15,$);
#17=IFCRECTANGLEPROFILEDEF(.AREA.,$,#16,4.,0.2);
#18=IFCEXTRUDEDAREASOLID(#17,#4,#2,2.5);
#19=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#18));
#20=IFCPRODUCTDEFINITIONSHAPE($,$,(#19));
#21=IFCWALL('6YvctVUKr0kugbFTf53O9L',$,'Outer wall',$,$,#9,#20,$,$);
#22=IFCEXTRUDEDAREASOLID(#17,#4,#2,2.);
#23=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#22));
#24=IFCPRODUCTDEFINITIONSHAPE($,$,(#23));
#25=IFCWALL('7YvctVUKr0kugbFTf53O9L',$,'Core wall',$,$,#9,#24,$,$);
#26=IFCRELCONTAINEDINSPATIALSTRUCTURE('8YvctVUKr0kugbFTf53O9L',$,$,$,(#21),#11);
#27=IFCRELCONTAINEDINSPATIALSTRUCTURE('9YvctVUKr0kugbFTf53O9L',$,$,$,(#25),#12);
#30=IFCWALLTYPE('aYvctVUKr0kugbFTf53O9L',$,'Cavity 200',$,$,$,$,$,$,.STANDARD.);
#31=IFCRELDEFINESBYTYPE('bYvctVUKr0kugbFTf53O9L',$,$,$,(#21),#30);
#32=IFCMATERIAL('Brickwork',$,$);
#33=IFCMATERIALLAYER(#32,0.2,$,$,$,$,$);
#34=IFCMATERIALLAYERSET((#33),'Cavity 200',$);
#35=IFCMATERIALLAYERSETUSAGE(#34,.AXIS2.,.POSITIVE.,0.,$);
#36=IFCRELASSOCIATESMATERIAL('cYvctVUKr0kugbFTf53O9L',$,$,$,(#21),#35);
#37=IFCMATERIAL('Concrete',$,$);
#38=IFCRELASSOCIATESMATERIAL('dYvctVUKr0kugbFTf53O9L',$,$,$,(#25),#37);
#40=IFCPROPERTYSINGLEVALUE('FireRating',$,IFCLABEL('REI 60'),$);
#41=IFCPROPERTYSINGLEVALUE('IsExternal',$,IFCBOOLEAN(.T.),$);
#42=IFCPROPERTYSET('eYvctVUKr0kugbFTf53O9L',$,'Pset_WallCommon',$,(#40,#41));
#43=IFCRELDEFINESBYPROPERTIES('fYvctVUKr0kugbFTf53O9L',$,$,$,(#21),#42);
#44=IFCSYSTEM('gYvctVUKr0kugbFTf53O9L',$,'Fire compartment 1',$,$);
#45=IFCRELASSIGNSTOGROUP('hYvctVUKr0kugbFTf53O9L',$,$,$,(#21),$,#44);
#46=IFCCLASSIFICATION($,$,$,'NL-SfB',$,$,$);
#47=IFCCLASSIFICATIONREFERENCE($,'21.11','Outer walls',#46,$,$);
#48=IFCRELASSOCIATESCLASSIFICATION('iYvctVUKr0kugbFTf53O9L',$,$,$,(#21),#47);
ENDSEC;\nEND-ISO-10303-21;\n";

const IFCX: &str = r#"{"header": {"id": "two-walls", "ifcxVersion": "ifcx_alpha"}, "imports": [], "schemas": {}, "data": [
  {"path": "project", "children": {"House": "house"}, "attributes": {"bsi::ifc::class": {"code": "IfcProject"}, "bsi::ifc::prop::Name": "Two walls"}},
  {"path": "house", "children": {"Ground": "ground", "First": "first"}, "attributes": {"bsi::ifc::class": {"code": "IfcBuilding"}, "bsi::ifc::prop::Name": "House"}},
  {"path": "ground", "children": {"A": "a"}, "attributes": {"bsi::ifc::class": {"code": "IfcBuildingStorey"}, "bsi::ifc::prop::Name": "Ground floor"}},
  {"path": "first", "children": {"B": "b"}, "attributes": {"bsi::ifc::class": {"code": "IfcBuildingStorey"}, "bsi::ifc::prop::Name": "First floor",
    "usd::xformop": {"transform": [[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,3,1]]}}},
  {"path": "a", "children": {"Body": "box"}, "inherits": {"type": "cavity"}, "attributes": {"bsi::ifc::class": {"code": "IfcWall"}, "bsi::ifc::prop::Name": "Outer wall",
    "bsi::ifc::prop::FireRating": "REI 60", "bsi::ifc::prop::IsExternal": true, "nlsfb::class": {"code": "21.11", "name": "Outer walls"}, "bsi::ifc::system::partofsystem": [{"ref": "fire"}]}},
  {"path": "b", "children": {"Body": "box"}, "inherits": {"material": "concrete"}, "attributes": {"bsi::ifc::class": {"code": "IfcWall"}, "bsi::ifc::prop::Name": "Core wall"}},
  {"path": "cavity", "attributes": {"bsi::ifc::class": {"code": "IfcWallType"}, "bsi::ifc::prop::Name": "Cavity 200"}},
  {"path": "concrete", "attributes": {"bsi::ifc::material": {"code": "Concrete"}, "bsi::ifc::prop::Name": "Concrete"}},
  {"path": "fire", "attributes": {"bsi::ifc::class": {"code": "IfcSystem"}, "bsi::ifc::prop::Name": "Fire compartment 1"}},
  {"path": "box", "attributes": {"usd::usdgeom::mesh": {"points": [[-2,-0.1,0],[2,-0.1,0],[2,0.1,0],[-2,0.1,0],[-2,-0.1,2],[2,-0.1,2],[2,0.1,2],[-2,0.1,2]],
    "faceVertexCounts": [4,4,4,4,4,4], "faceVertexIndices": [3,2,1,0, 4,5,6,7, 0,1,5,4, 1,2,6,5, 2,3,7,6, 3,0,4,7]}}}
]}"#;

/// What the suite says of the file, in words, whatever numbers its elements have.
fn said(name: &str, text: &str) -> Vec<String> {
    use suite_validator::inform::{Event as I, CLASS, GROUPS, IN_FILE};
    let source = crate::loaders::Source::Bytes { name: name.into(), data: Arc::new(text.as_bytes().to_vec()) };
    let mut app = App::default();
    app.set_model(Arc::new(crate::loaders::load_with(&source, &Default::default()).expect(name)));
    let mut out = Vec::new();
    let model = app.model.clone().unwrap();
    out.push(format!("levels {:?}", model.project.levels));
    for by in TreeBy::ALL.into_iter().filter(|by| *by != TreeBy::Model) {
        app.element_tree.by = by;
        for branch in app.element_tree().iter() {
            for (under, leaves) in &branch.under {
                out.push(format!("tree {by:?}: {} / {under}: {:?}", branch.name, leaves.iter().map(|l| l.name.as_str()).collect::<Vec<_>>()));
            }
        }
    }
    let _ = app.collab_update(Event::Tab(Tab::Colours));
    for key in [CLASS, IN_FILE, GROUPS] {
        let key = app.collab.inform.keys.iter().find(|k| k.key == key).cloned().expect("a property to colour by");
        let _ = app.collab_update(Event::Inform(I::ColourBy(key.clone())));
        out.extend(app.collab.inform.legend.iter().map(|row| format!("colours {}: {} {}", key.key, row.value, row.ids.len())));
    }
    let mut ids: Vec<(String, u64)> = model.layers.iter().flat_map(|l| &l.elements).map(|e| (model.element_props(e.0).into_iter().find(|(k, _)| k == "Name").unwrap().1, e.0)).collect();
    ids.sort();
    ids.dedup();
    for (name, id) in ids {
        let class = model.element_props(id).into_iter().find(|(k, _)| k == "IfcType").map(|(_, v)| v);
        out.push(format!("{name}: of {class:?}"));
        for key in ["FireRating", "Pset_WallCommon.FireRating", "IsExternal"] {
            out.push(format!("{name}: {key} {:?}", app.facts_source().property(id, key)));
        }
        for facts in app.element_facts(id) {
            match facts.facet {
                Facet::Classification | Facet::PartOf => out.push(format!("{name}: {:?} {:?}", facts.facet, facts.rows)),
                Facet::Type => out.push(format!("{name}: type {:?}", facts.rows.iter().filter(|(k, _)| k == "Class" || k == "Name").collect::<Vec<_>>())),
                Facet::Material if name == "Core wall" => out.push(format!("{name}: material {:?}", facts.rows)),
                _ => {}
            }
        }
    }
    out
}

#[test]
fn a_building_says_the_same_as_ifc_and_as_ifcx() {
    let (step, ifcx) = (said("walls.ifc", STEP), said("walls.ifcx", IFCX));
    assert_eq!(step, ifcx, "\n{step:#?}\n{ifcx:#?}");
    // and what they say is what stands in them
    for line in [
        "tree Level: Ground floor / IfcWall: [\"Outer wall\"]",
        "tree Class: IfcWall / Cavity 200: [\"Outer wall\"]",
        "tree Group: Fire compartment 1 / IfcWall: [\"Outer wall\"]",
        "colours @class: IfcWall 2",
        "colours @classes-in-file: 21.11 Outer walls 1",
        "Outer wall: Pset_WallCommon.FireRating Some(\"REI 60\")",
        "Core wall: material [(\"Material\", \"Concrete\")]",
    ] {
        assert!(ifcx.iter().any(|said| said == line), "{line} in {ifcx:#?}");
    }
}

/// Where the time goes in a file of many elements, each with a type, a material and a mesh of its
/// own: `cargo test --lib large_ifcx -- --ignored --nocapture`. Beside it what the document model
/// that keeps every value as JSON takes for the text alone.
#[test]
#[ignore = "makes files of up to a hundred megabytes"]
fn a_large_ifcx_file() {
    use std::fmt::Write;
    use web_time::Instant;
    for elements in [10_000, 40_000] {
        let mut text = r#"{"header":{"ifcxVersion":"ifcx_alpha"},"imports":[],"schemas":{},"data":[{"path":"kind","attributes":{"bsi::ifc::class":{"code":"IfcWallType"},"bsi::ifc::prop::Name":"Cavity"}},{"path":"brick","attributes":{"bsi::ifc::material":{"code":"Brick"},"bsi::ifc::presentation::diffuseColor":[0.8,0.4,0.2]}}"#.to_string();
        for k in 0..elements {
            write!(text, r#",{{"path":"w{k}","children":{{"Body":"b{k}"}},"inherits":{{"type":"kind","material":"brick"}},"attributes":{{"bsi::ifc::class":{{"code":"IfcWall"}},"bsi::ifc::prop::Name":"W{k}","bsi::ifc::prop::FireRating":"R60","usd::xformop":{{"transform":[[1,0,0,0],[0,1,0,0],[0,0,1,0],[{k},0,0,1]]}}}}}},{{"path":"b{k}","attributes":{{"usd::usdgeom::mesh":{{"points":["#).unwrap();
            let points: Vec<String> = (0..64).map(|p| format!("[{:.4},{:.4},{:.4}]", p as f32 * 0.0137, (p * p) as f32 * 0.0011, (p % 7) as f32 * 0.31)).collect();
            let corners: Vec<String> = (0..62).map(|t| format!("{t},{},{}", t + 1, t + 2)).collect();
            write!(text, r#"{}],"faceVertexIndices":[{}]}}}}}}"#, points.join(","), corners.join(",")).unwrap();
        }
        write!(text, r#",{{"path":"s","children":{{"#).unwrap();
        for k in 0..elements {
            write!(text, r#"{}"W{k}":"w{k}""#, if k == 0 { "" } else { "," }).unwrap();
        }
        text.push_str(r#"},"attributes":{"bsi::ifc::class":{"code":"IfcBuildingStorey"}}}]}"#);
        let data = Arc::new(text.into_bytes());
        let started = Instant::now();
        let document = ifcx_core::parser::from_slice(&data).expect("the shared document model reads it");
        let text_alone = started.elapsed().as_millis();
        drop(document);
        let source = crate::loaders::Source::Bytes { name: "large.ifcx".into(), data: data.clone() };
        let started = Instant::now();
        let model = crate::loaders::load_with(&source, &Default::default()).unwrap();
        println!("{elements} elements, {} MB: opened in {} ms ({} triangles); the text alone as JSON values {text_alone} ms", data.len() >> 20, started.elapsed().as_millis(), model.triangle_count());
        assert_eq!(model.triangle_count(), 62 * elements);
    }
}
