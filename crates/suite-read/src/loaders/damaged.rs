//! No file, however broken, stops the program: every reader is given a small valid file of its
//! format, then the same file cut off, changed, with counts of billions, and files made to trap a
//! reader (parts that hold themselves, brackets within brackets). It must answer in words or with
//! a model, within a time and a memory bound.
//!
//! A stack that runs full, a memory that runs out and a loop without end take the whole process, so
//! the readers run in a process of their own: this test program, started again for one test. It
//! says which file it is at; when it stops there, that is the finding, and it goes on after it.
//!
//! `DAMAGE_ROUNDS` sets how many damaged variants each file gets; `DAMAGE_FILES` names a folder of
//! files that take part too (read only).

use super::damage::{catch_noting, harm, CUTS};
use super::{load_with, Progress, Source};
use opencaddocument::acadrust;
use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::BTreeMap;
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// What a reader may take for one of these small files.
const MOST_MEMORY: isize = 768 << 20;
/// How long it may take, on a computer that is busy with other tests.
const MOST_TIME: Duration = Duration::from_secs(12);
/// The stack of the thread the program opens files on.
const STACK: usize = 2 << 20;

/// The system's allocator; in the process that reads damaged files it counts, and refuses what is
/// beyond [`MOST_MEMORY`].
struct Bounded;

static COUNTING: AtomicBool = AtomicBool::new(false);
static LIVE: AtomicIsize = AtomicIsize::new(0);
/// Refusals say where they are (`DAMAGE_TRACE`): slow, so only for a file already found.
static TRACING: AtomicBool = AtomicBool::new(false);

fn refused(size: usize) -> bool {
    if LIVE.fetch_add(size as isize, Ordering::Relaxed).saturating_add_unsigned(size) <= MOST_MEMORY {
        return false;
    }
    LIVE.fetch_sub(size as isize, Ordering::Relaxed);
    if TRACING.swap(false, Ordering::Relaxed) {
        COUNTING.store(false, Ordering::Relaxed);
        println!("asks for {size} bytes at {}", ours(&std::backtrace::Backtrace::force_capture().to_string()));
        COUNTING.store(true, Ordering::Relaxed);
    }
    true
}

unsafe impl GlobalAlloc for Bounded {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) && refused(layout.size()) {
            return std::ptr::null_mut();
        }
        System.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) && refused(layout.size()) {
            return std::ptr::null_mut();
        }
        System.alloc_zeroed(layout)
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        if COUNTING.load(Ordering::Relaxed) {
            LIVE.fetch_sub(layout.size() as isize, Ordering::Relaxed);
        }
        System.dealloc(at, layout)
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            if refused(size) {
                return std::ptr::null_mut();
            }
            LIVE.fetch_sub(layout.size() as isize, Ordering::Relaxed);
        }
        System.realloc(at, layout, size)
    }
}

#[global_allocator]
static ALLOCATOR: Bounded = Bounded;

/// The first places of a backtrace that are not the standard library's or this file's.
fn ours(trace: &str) -> String {
    let places: Vec<&str> = trace.lines().filter_map(|l| l.trim().strip_prefix("at ")).filter(|p| !p.contains("rustc") && !p.contains("library/") && !p.contains("damaged.rs")).take(3).collect();
    places.join(" < ")
}

/// A file a reader opens: its name (the extension chooses the reader) and its bytes.
struct Seed {
    name: String,
    data: Vec<u8>,
    /// The files in a zip container are damaged too, each before it is packed again: damage to a
    /// packed file only shows that it is damaged.
    zipped: bool,
    /// Read as it is: a file made to trap a reader.
    trap: bool,
}

fn seed(name: &str, data: impl Into<Vec<u8>>) -> Seed {
    let data = data.into();
    let zipped = [".3mf", ".fcstd", ".tbp", ".skp"].iter().any(|e| name.to_lowercase().ends_with(e)) && data.windows(4).any(|w| w == b"PK\x03\x04");
    Seed { name: name.into(), data, zipped, trap: false }
}

fn trap(name: &str, data: impl Into<Vec<u8>>) -> Seed {
    Seed { name: name.into(), data: data.into(), zipped: false, trap: true }
}

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, data) in entries {
        out.start_file(*name, stored).unwrap();
        out.write_all(data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

/// The `k`-th damaged variant of a file.
fn variant(seed: &Seed, k: usize) -> (String, Vec<u8>) {
    if seed.trap {
        return ("as it is".into(), seed.data.clone());
    }
    if seed.zipped && k >= CUTS && k % 4 != 0 {
        // what comes before the container stays before it
        let front = seed.data.windows(4).position(|w| w == b"PK\x03\x04").unwrap_or(0);
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&seed.data[front..])).expect("the seed is a zip");
        let at = k % archive.len();
        let mut what = String::new();
        let files: Vec<(String, Vec<u8>)> = (0..archive.len()).map(|n| {
            let mut file = archive.by_index(n).unwrap();
            let mut data = Vec::new();
            file.read_to_end(&mut data).unwrap();
            let name = file.name().unwrap().to_string();
            if n == at {
                let (harmed, bytes) = harm(&data, k / 4 * 3 + k % 4);
                what = format!("{name}: {harmed}");
                data = bytes;
            }
            (name, data)
        }).collect();
        let files: Vec<(&str, &[u8])> = files.iter().map(|(name, data)| (name.as_str(), data.as_slice())).collect();
        return (what, [&seed.data[..front], &zip(&files)].concat());
    }
    harm(&seed.data, k)
}

fn cases(seed: &Seed, rounds: usize) -> usize {
    match seed.trap {
        true => 1,
        // a large file takes longer
        false => CUTS + if seed.data.len() > 20_000 { rounds / 3 } else { rounds },
    }
}

/// The files of all formats, small and valid.
fn seeds() -> Vec<Seed> {
    let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-models");
    let file = |path: &str| seed(path.rsplit('/').next().unwrap(), std::fs::read(models.join(path)).unwrap());
    let mut all = vec![
        file("test-cube.obj"),
        file("test-cube.stl"),
        seed("part.stl", "solid part\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid part\n"),
        file("test-cube.vtk"),
        file("cad-faces.dxf"),
        file("dicom-implant-stl.dcm"),
        file("dicom-obj/model.dcm"),
        file("opendrive-street.xodr"),
        file("rhino/attributes.3dm"),
        file("test-sphere.3mf"),
        file("voxel-house.vox"),
        file("3d-tiles/batchedColors.b3dm"),
        file("legacy/openskp_legacy_v3_textured.skp"),
        file("TestModel.skp"),
        file("cityjson-building.city.json"),
        file("landxml-terrain.xml"),
        seed("part.gltf", super::gltf::tests::triangle(r#"[{"mesh":0},{"mesh":1,"scale":[-1,1,1],"children":[0]}]"#, r#""materials":[{"name":"Red"}],"#)),
        seed("part.off", "OFF\n4 2 0\n0 0 0\n1 0 0\n1 1 0\n0 1 0\n3 0 1 2 255 0 0\n4 0 1 2 3\n"),
        seed("part.ply", "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n"),
        seed("part.amf", super::amf::tests::AMF),
        seed("part.dae", super::collada::tests::DAE),
        seed("ascii.fbx", super::fbx::tests::ASCII),
        seed("part.wrl", super::vrml::tests::WRL),
        seed("part.x3d", r#"<X3D><Scene><Transform translation="1 0 0"><Shape><Appearance><Material diffuseColor="1 0 0"/></Appearance><IndexedFaceSet coordIndex="0 1 2 -1"><Coordinate point="0 0 0 1 0 0 0 1 0"/></IndexedFaceSet></Shape><Shape><Box size="1 2 3"/></Shape></Transform></Scene></X3D>"#),
        seed("part.usda", super::usd::tests::USDA),
        seed("part.blend", super::blend::tests::squares(&[[1.0; 3], [-1.0, 2.0, 1.0]])),
        seed("block.stp", super::step::tests::block()),
        seed("part.3ds", super::max3ds::tests::file()),
        seed("plate.par", super::solidedge::tests::plate()),
        seed("frame.e2k", super::e2k::tests::FRAME),
        seed("frame.s2k", super::fem::tests::PORTAL),
        seed("block.vtk", super::fem::tests::BLOCK),
        seed("beam.ifcfem", super::ifcfem::tests::BEAM),
        seed("small.3dm", super::rhino::tests::rhino7()),
        seed("tb000151.ndw", super::allplan::tests::file(3, "Ground floor plan", &super::allplan::tests::sample_stream())),
        seed("plate.ipt", inventor_read::synth::part(&inventor_read::synth::Solid::plate_with_hole(4.0, 0.5, 1.0), 2, 230, inventor_read::synth::Ending::EndRecord)),
        seed("part.fcstd", freecad()),
        seed("robot.urdf", ROBOT),
        seed("post.inp", "*NODE\n1,0,0,0\n2,1,0,0\n3,1,1,0\n4,0,1,0\n5,0,0,3\n*ELEMENT, TYPE=S4, ELSET=FLOOR\n1,1,2,3,4\n*ELEMENT, TYPE=B31, ELSET=POST\n2,1,5\n*NSET, NSET=ALL, GENERATE\n1,5,1\n*BOUNDARY\nALL,1,6\n"),
        seed("floor.msh", "$MeshFormat\n2.2 0 8\n$EndMeshFormat\n$Nodes\n4\n1 0 0 0\n2 1 0 0\n3 1 1 0\n4 0 1 0\n$EndNodes\n$Elements\n1\n1 3 2 1 1 1 2 3 4\n$EndElements\n"),
        seed("floor.bdf", "BEGIN BULK\nGRID,1,,0.,0.,0.\nGRID,2,,1.,0.,0.\nGRID,3,,1.,1.,0.\nGRID,4,,0.,1.,0.\nCQUAD4,1,1,1,2,3,4\nPSHELL,1,1,0.2\nENDDATA\n"),
        seed("plot.geojson", r#"{"type":"FeatureCollection","features":[{"type":"Feature","properties":{"height":3},"geometry":{"type":"Polygon","coordinates":[[[0,0],[10,0],[10,10],[0,10],[0,0]]]}}]}"#),
        seed("scan.ptx", "2\n2\n0 0 0\n1 0 0\n0 1 0\n0 0 1\n1 0 0 0\n0 1 0 0\n0 0 1 0\n0 0 0 1\n1 0 0 0.5\n2 0 0 0.5\n1 1 0 0.5\n2 1 0 0.5\n"),
        seed("scan.pcd", "VERSION 0.7\nFIELDS x y z\nSIZE 4 4 4\nTYPE F F F\nCOUNT 1 1 1\nWIDTH 3\nHEIGHT 1\nPOINTS 3\nDATA ascii\n0 0 0\n1 0 0\n0 1 0\n"),
        seed("scan.xyz", "0 0 0\n1 0 0\n0 1 0\n5 5 5\n"),
        seed("height.asc", "ncols 3\nnrows 2\nxllcorner 155000\nyllcorner 463000\ncellsize 1\nNODATA_value -9999\n1 2 3\n4 5 -9999\n"),
        seed("project.tbp", zip(&[
            ("p/p", b"<Project SchemaVersion=\"6\"><Identifier>project://projects/p</Identifier><Name>Kap</Name><UnitType>Millimeter</UnitType></Project>"),
            ("p/modelreferences/a", b"<ModelFile SchemaVersion=\"6\"><AxisX><X>1</X><Y>0</Y><Z>0</Z></AxisX><AxisY><X>0</X><Y>1</Y><Z>0</Z></AxisY><AxisZ><X>0</X><Y>0</Y><Z>1</Z></AxisZ><Location>files/a.ifcZIP</Location><Name>wall</Name><Position><X>0</X><Y>0</Y><Z>0</Z></Position></ModelFile>"),
            ("p/files/a.ifcZIP", &zip(&[("wall.ifc", &std::fs::read(models.join("ifc-wall-opening.ifc")).unwrap())])),
        ])),
    ];
    for (k, data) in [
        super::archicad::tests::synthetic_file(),
        super::archicad::tests::columns_and_beams_file(),
        super::archicad::tests::roofs_file(),
        super::archicad::tests::openings_file(),
        super::archicad::tests::objects_file(),
        super::archicad::tests::meshes_and_zones_file(),
        super::archicad::tests::profiles_file(),
        super::archicad::tests::arcs_file(),
        super::archicad::tests::morphs_file(),
        super::archicad::tests::stairs_file(),
    ].into_iter().enumerate() {
        all.push(seed(&format!("part{k}.pln"), data));
    }
    let mut drawing = acadrust::CadDocument::new();
    let corner = |x: f64, y: f64| acadrust::Vector3::new(x, y, 0.0);
    drawing.add_entity(acadrust::EntityType::Face3D(acadrust::entities::Face3D::new(corner(0., 0.), corner(1000., 0.), corner(1000., 1000.), corner(0., 1000.)))).unwrap();
    drawing.add_entity(acadrust::EntityType::Line(acadrust::Line::from_coords(0., 0., 0., 3000., 0., 0.))).unwrap();
    let mut solid = acadrust::entities::Solid3D::new();
    solid.set_sat_document(&acadrust::entities::acis::primitives::build_cylinder([0.0; 3], 500.0, 2000.0));
    drawing.add_entity(acadrust::EntityType::Solid3D(solid)).unwrap();
    all.push(seed("part.dwg", acadrust::DwgWriter::write_to_vec(&drawing).unwrap()));
    let mut text = Vec::new();
    acadrust::DxfWriter::new(&drawing).write_to_writer(&mut text).unwrap();
    all.push(seed("solid.dxf", text));
    all.push(seed("model.smc", coordination()));
    all.extend(traps());
    if let Some(folder) = std::env::var_os("DAMAGE_FILES") {
        let mut paths: Vec<_> = std::fs::read_dir(folder).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
        paths.sort();
        all.extend(paths.iter().map(|p| seed(&p.file_name().unwrap().to_string_lossy(), std::fs::read(p).unwrap())));
    }
    all
}

const ROBOT: &str = r#"<robot name="arm"><material name="red"><color rgba="1 0 0 1"/></material>
<link name="base"><visual><origin xyz="0 0 1" rpy="0 0 1.57"/><geometry><box size="1 2 3"/></geometry><material name="red"/></visual></link>
<link name="arm"><visual><geometry><cylinder radius="0.1" length="2"/></geometry></visual></link>
<joint name="turn" type="revolute"><parent link="base"/><child link="arm"/><origin xyz="0 0 2"/></joint></robot>"#;

/// A FreeCAD document of a shape (a square on a plane and the same edges on a curved surface) and
/// a mesh of a triangle.
fn freecad() -> Vec<u8> {
    let mut brep = "DBRep_DrawableShape\n\nCASCADE Topology V1, (c) Matra-Datavision\nLocations 1\n1\n1 0 0 0\n0 1 0 0\n0 0 1 50\n\
        Curve2ds 4\n1 0 0 1 0\n1 1 0 0 1\n1 1 1 -1 0\n1 0 1 0 -1\n\
        Curves 4\n1 0 0 0 1 0 0\n1 1000 0 0 0 1 0\n1 1000 1000 0 -1 0 0\n1 0 1000 0 0 -1 0\nPolygon3D 0\nPolygonOnTriangulations 0\n\
        Surfaces 2\n1 0 0 0 0 0 1 1 0 0 0 1 0\n8 0 0 2 1 0 0 500 0 1000 500 500 0 900 500 1000 900 1000 0 500 1000 1000 500\nTriangulations 0\n\nTShapes 8\n".to_string();
    for k in 1..=4 {
        brep += &format!("Ed\n 1e-07 1 1 0\n1 {k} 0 0 1000\n2 {k} 2 0 0 1\n0\n\n0101000\n*\n");
    }
    brep += "Wi\n\n0101100\n+8 0 +7 0 +6 0 +5 0 *\nFa\n0 1e-07 1 0\n\n0111000\n+4 0 *\nFa\n0 1e-07 2 0\n\n0111000\n+4 0 *\nCo\n\n1100000\n+3 0 +2 1 *\n\n+1 0\n";
    let mut mesh = vec![0u8; 264];
    mesh.extend([3u32, 1].iter().flat_map(|n| n.to_le_bytes()));
    mesh.extend([0f32, 0., 0., 100., 0., 0., 0., 100., 0.].iter().flat_map(|n| n.to_le_bytes()));
    mesh.extend([0u32, 1, 2, u32::MAX, u32::MAX, u32::MAX].iter().flat_map(|n| n.to_le_bytes()));
    let document = r#"<Document><Objects Count="3"><Object type="App::Part" name="Whole"/><Object type="Part::Feature" name="Shape"/><Object type="Mesh::Feature" name="Mesh"/></Objects><ObjectData Count="3">
        <Object name="Whole"><Properties><Property name="Group"><LinkList count="2"><Link value="Shape"/><Link value="Mesh"/></LinkList></Property><Property name="Placement"><PropertyPlacement Px="10" Py="0" Pz="0" Q0="0" Q1="0" Q2="0" Q3="1"/></Property></Properties></Object>
        <Object name="Shape"><Properties><Property name="Shape"><Part file="Shape.brp"/></Property></Properties></Object>
        <Object name="Mesh"><Properties><Property name="Mesh"><Mesh file="Mesh.bms"/></Property></Properties></Object></ObjectData></Document>"#;
    zip(&[("Document.xml", document.as_bytes()), ("Shape.brp", brep.as_bytes()), ("Mesh.bms", &mesh)])
}

fn java_text(text: &str) -> Vec<u8> {
    [&(text.len() as u16).to_be_bytes()[..], text.as_bytes()].concat()
}

/// A class of a Java object stream: its flags, its fields and the class it is derived from.
fn java_class(name: &str, flags: u8, fields: &[(u8, &str)], parent: Option<Vec<u8>>) -> Vec<u8> {
    let mut out = [&[0x72][..], &java_text(name), &[0; 8], &[flags], &(fields.len() as u16).to_be_bytes()].concat();
    for (kind, field) in fields {
        out.push(*kind);
        out.extend(java_text(field));
        if matches!(kind, b'L' | b'[') {
            out.push(0x74);
            out.extend(java_text("Lx;"));
        }
    }
    out.push(0x78);
    out.extend(parent.unwrap_or(vec![0x70]));
    out
}

/// A coordination file: a model with a wall that is one triangle.
fn coordination() -> Vec<u8> {
    let array = |class: &str, count: u32, items: Vec<u8>| [&[0x75][..], &java_class(class, 2, &[], None), &count.to_be_bytes(), &items].concat();
    let corners = array("[F", 9, [0f32, 0., 0., 1000., 0., 0., 0., 1000., 0.].iter().flat_map(|v| v.to_be_bytes()).collect());
    let one = |value: i32| array("[I", 1, value.to_be_bytes().to_vec());
    let shape = [&[0x73][..], &java_class("x.BoundaryRepresentation", 2, &[(b'[', "vertices"), (b'[', "strips"), (b'[', "contours")], None), &corners, &one(3), &one(1)].concat();
    let entity = java_class("x.Entity", 2, &[(b'I', "id"), (b'L', "children")], None);
    let wall = [&[0x73][..], &java_class("x.SEntity", 2, &[(b'L', "label")], Some(entity)), &[0, 0, 0, 7], &array("[Lx.GEntity;", 1, shape), &[0x74], &java_text("Wall")].concat();
    let model = [&[0x73][..], &java_class("x.Model", 3, &[(b'L', "serializedResource")], None), &[0x74], &java_text("house.ifc"), &wall, &[0x78]].concat();
    [&[0xac, 0xed, 0, 5][..], &model].concat()
}

/// Files made to trap a reader.
fn traps() -> Vec<Seed> {
    const DEEP: usize = 30_000;
    const TWICE: usize = 40;
    let mut all = Vec::new();
    // elements within elements
    for (name, open, close) in [
        ("deep.dae", "<node>", "</node>"),
        ("deep.amf", "<object>", "</object>"),
        ("deep.x3d", "<Group>", "</Group>"),
        ("deep.xml", "<Surface>", "</Surface>"),
        ("deep.gml", "<gml:member>", "</gml:member>"),
        ("deep.xodr", "<road>", "</road>"),
        ("deep.urdf", "<link>", "</link>"),
        ("deep.vtu", "<Piece>", "</Piece>"),
    ] {
        let (root, end) = match name {
            "deep.dae" => ("<COLLADA><library_visual_scenes><visual_scene id=\"s\">", "</visual_scene></library_visual_scenes><scene><instance_visual_scene url=\"#s\"/></scene></COLLADA>"),
            "deep.amf" => ("<amf>", "</amf>"),
            "deep.x3d" => ("<X3D><Scene>", "</Scene></X3D>"),
            "deep.xml" => ("<LandXML>", "</LandXML>"),
            "deep.gml" => ("<CityModel xmlns:gml=\"http://www.opengis.net/gml\">", "</CityModel>"),
            "deep.xodr" => ("<OpenDRIVE>", "</OpenDRIVE>"),
            "deep.urdf" => ("<robot name=\"r\">", "</robot>"),
            _ => ("<VTKFile type=\"UnstructuredGrid\">", "</VTKFile>"),
        };
        // far too deep, and as deep as is let through
        for (name, deep) in [(name.to_string(), DEEP), (name.replace("deep", "within"), 250)] {
            all.push(trap(&name, format!("{root}{}{}{end}", open.repeat(deep), close.repeat(deep))));
        }
    }
    for (name, open) in [("deep.geojson", "{\"type\":\"Feature\",\"geometry\":["), ("deep.city.json", "{\"a\":["), ("deep.gltf", "{\"asset\":["), ("deep.samjson", "[["), ("deep.ifcx", "{\"data\":[")] {
        all.push(trap(name, open.repeat(DEEP)));
    }
    all.push(trap("nested.geojson", format!("{}{{\"type\":\"Point\",\"coordinates\":[0,0]}}{}", "{\"type\":\"GeometryCollection\",\"geometries\":[".repeat(50), "]}".repeat(50))));
    for (name, deep) in [("deep.usda", DEEP), ("within.usda", 250)] {
        all.push(trap(name, format!("#usda 1.0\n{}{}", "def Xform \"a\" {\n".repeat(deep), "}\n".repeat(deep))));
    }
    all.push(trap("deep.fbx", format!("; FBX 7.4.0 project file\n{}", "Objects:  {\n".repeat(DEEP))));
    all.push(trap("deep.wrl", format!("#VRML V2.0 utf8\n{}", "Group { children [ ".repeat(DEEP))));
    all.push(trap("deep.stp", format!("ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN'));\nENDSEC;\nDATA;\n#1=A({}{});\nENDSEC;\nEND-ISO-10303-21;\n", "(".repeat(DEEP), ")".repeat(DEEP))));
    // Java objects within each other, and arrays that say they hold billions
    let link = java_class("x.Link", 2, &[(b'L', "next")], None);
    all.push(trap("deep.smc", [&[0xac, 0xed, 0, 5, 0x73][..], &link, &[0x73, 0x71, 0, 0x7e, 0, 0].repeat(1_200_000)].concat()));
    let classes: Vec<u8> = (0..2_000).flat_map(|_| { let mut one = java_class("x.A", 2, &[], None); one.pop(); one }).collect();
    all.push(trap("long.smc", [&[0xac, 0xed, 0, 5, 0x76][..], &classes, &[0x70]].concat()));
    all.push(trap("many.smc", [&[0xac, 0xed, 0, 5, 0x75][..], &java_class("[F", 2, &[], None), &[0x7f; 40]].concat()));
    // sets of sets, twice as many each
    let sets: String = (1..TWICE).map(|k| format!("*NSET, NSET=S{k}\nS{0}, S{0}\n", k - 1)).collect();
    all.push(trap("twice.inp", format!("*NODE, NSET=S0\n1,0,0,0\n*NSET, NSET=S0\n1, 1\n{sets}")));
    // a part that holds the one before it twice, and one that holds itself
    let shape = "Shape { geometry Box { size 1 1 1 } }";
    let mut wrl = format!("#VRML V2.0 utf8\nDEF A0 {shape}\n");
    (1..TWICE).for_each(|k| wrl += &format!("DEF A{k} Group {{ children [ USE A{0} USE A{0} ] }}\n", k - 1));
    all.push(trap("twice.wrl", wrl));
    let mut chain = format!("#VRML V2.0 utf8\nDEF A0 {shape}\n");
    (1..DEEP).for_each(|k| chain += &format!("DEF A{k} Group {{ children USE A{} }}\n", k - 1));
    all.push(trap("chain.wrl", chain));
    let mesh = r##"<library_geometries><geometry id="g"><mesh><source id="p"><float_array id="f" count="9">0 0 0 1 0 0 0 1 0</float_array><technique_common><accessor source="#f" count="3" stride="3"/></technique_common></source><vertices id="v"><input semantic="POSITION" source="#p"/></vertices><triangles count="1"><input semantic="VERTEX" source="#v" offset="0"/><p>0 1 2</p></triangles></mesh></geometry></library_geometries>"##;
    let nodes: String = (1..TWICE).map(|k| format!("<node id=\"n{k}\"><instance_node url=\"#n{0}\"/><instance_node url=\"#n{0}\"/></node>", k - 1)).collect();
    let scene = |nodes: &str, top: &str| format!("<COLLADA>{mesh}<library_nodes>{nodes}</library_nodes><library_visual_scenes><visual_scene id=\"s\"><node><instance_node url=\"#{top}\"/></node></visual_scene></library_visual_scenes><scene><instance_visual_scene url=\"#s\"/></scene></COLLADA>");
    all.push(trap("twice.dae", scene(&format!("<node id=\"n0\"><instance_geometry url=\"#g\"/></node>{nodes}"), &format!("n{}", TWICE - 1))));
    all.push(trap("itself.dae", scene("<node id=\"n\"><instance_geometry url=\"#g\"/><instance_node url=\"#n\"/><instance_node url=\"#n\"/></node>", "n")));
    let object = "<object id=\"0\"><mesh><vertices><vertex><coordinates><x>0</x><y>0</y><z>0</z></coordinates></vertex><vertex><coordinates><x>1</x><y>0</y><z>0</z></coordinates></vertex><vertex><coordinates><x>0</x><y>1</y><z>0</z></coordinates></vertex></vertices><volume><triangle><v1>0</v1><v2>1</v2><v3>2</v3></triangle></volume></mesh></object>";
    let instance = |of: usize| format!("<instance objectid=\"{of}\"/>").repeat(2);
    let twice: String = (1..30).map(|k| format!("<constellation id=\"{k}\">{}</constellation>", instance(k - 1))).collect();
    all.push(trap("twice.amf", format!("<amf>{object}{twice}</amf>")));
    all.push(trap("itself.amf", format!("<amf>{object}<constellation id=\"1\">{}{}</constellation><constellation id=\"2\">{}</constellation></amf>", instance(1), instance(0), instance(1))));
    let children: Vec<String> = (0..TWICE).map(|k| if k + 1 < TWICE { format!(r#"{{"children":[{0},{0}]}}"#, k + 1) } else { r#"{"mesh":0}"#.into() }).collect();
    all.push(trap("twice.gltf", super::gltf::tests::triangle(&format!("[{}]", children.join(",")), r#""materials":[{}],"#)));
    all.push(trap("itself.gltf", super::gltf::tests::triangle(r#"[{"mesh":0,"children":[1,1]},{"children":[0,1,0]}]"#, r#""materials":[{}],"scene":0,"scenes":[{"nodes":[0,0]}],"#)));
    let object = |id: usize, inside: &str| format!("<object id=\"{id}\" type=\"model\">{inside}</object>");
    let package = |objects: &str, build: usize| {
        let model = format!("<model unit=\"millimeter\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\"><resources>{objects}</resources><build><item objectid=\"{build}\"/></build></model>");
        zip(&[("[Content_Types].xml", b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"/>"), ("_rels/.rels", b"<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Target=\"/3D/3dmodel.model\" Id=\"r\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>"), ("3D/3dmodel.model", model.as_bytes())])
    };
    let triangle = object(1, "<mesh><vertices><vertex x=\"0\" y=\"0\" z=\"0\"/><vertex x=\"1\" y=\"0\" z=\"0\"/><vertex x=\"0\" y=\"1\" z=\"0\"/></vertices><triangles><triangle v1=\"0\" v2=\"1\" v3=\"2\"/></triangles></mesh>");
    let held = |of: usize| format!("<components>{}</components>", format!("<component objectid=\"{of}\"/>").repeat(2));
    let twice: String = (2..TWICE).map(|k| object(k, &held(k - 1))).collect();
    all.push(trap("twice.3mf", package(&format!("{triangle}{twice}"), TWICE - 1)));
    all.push(trap("itself.3mf", package(&format!("{triangle}{}", object(2, &held(2))), 2)));
    // blocks of a drawing
    let insert = |of: &str| format!("0\nINSERT\n8\n0\n2\n{of}\n10\n0\n20\n0\n30\n0\n");
    let block = |name: &str, inside: &str| format!("0\nBLOCK\n8\n0\n2\n{name}\n70\n0\n10\n0\n20\n0\n30\n0\n{inside}0\nENDBLK\n8\n0\n");
    let face = "0\n3DFACE\n8\n0\n10\n0\n20\n0\n30\n0\n11\n1\n21\n0\n31\n0\n12\n1\n22\n1\n32\n0\n13\n0\n23\n1\n33\n0\n";
    let drawing = |blocks: &str, top: &str| format!("0\nSECTION\n2\nBLOCKS\n{blocks}0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{}0\nENDSEC\n0\nEOF\n", insert(top));
    let twice: String = (1..30).map(|k| block(&format!("B{k}"), &insert(&format!("B{}", k - 1)).repeat(2))).collect();
    all.push(trap("twice.dxf", drawing(&format!("{}{twice}", block("B0", face)), "B29")));
    all.push(trap("itself.dxf", drawing(&block("B0", &format!("{face}{}", insert("B0"))), "B0")));
    all.push(trap("itself.stp", "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN'));\nENDSEC;\nDATA;\n#1=SHAPE_REPRESENTATION('',(#1,#2),#1);\n#2=AXIS2_PLACEMENT_3D('',#2,#2,#1);\n#3=MANIFOLD_SOLID_BREP('',#4);\n#4=CLOSED_SHELL('',(#5));\n#5=ADVANCED_FACE('',(#5),#5,.T.);\nENDSEC;\nEND-ISO-10303-21;\n"));
    all.push(trap("itself.usda", "#usda 1.0\ndef Xform \"a\" (references = </a>)\n{\n}\ndef Xform \"b\" (references = </c>)\n{\n}\ndef Xform \"c\" (references = </b>)\n{\n    def Mesh \"m\" (inherits = </c>)\n    {\n    }\n}\n"));
    // links, each hung on the one before; and in a ring
    let links = |n: usize, ring: bool| {
        let link: String = (0..n).map(|k| format!("<link name=\"l{k}\"><visual><geometry><box size=\"1 1 1\"/></geometry></visual></link>")).collect();
        let joint: String = (0..n).filter(|k| ring || *k > 0).map(|k| format!("<joint name=\"j{k}\" type=\"fixed\"><parent link=\"l{}\"/><child link=\"l{k}\"/></joint>", (k + n - 1) % n)).collect();
        format!("<robot name=\"r\">{link}{joint}</robot>")
    };
    all.push(trap("chain.urdf", links(10_000, false)));
    all.push(trap("ring.urdf", links(5, true)));
    // counts of billions, and corners that are not there
    all.push(trap("many.off", "OFF\n4294967295 4294967295 0\n0 0 0\n"));
    all.push(trap("many.ply", "ply\nformat binary_little_endian 1.0\nelement vertex 4000000000\nproperty float x\nproperty float y\nproperty float z\nelement face 4000000000\nproperty list uint int vertex_indices\nend_header\n0123456789ab"));
    // records without properties, and a list as long as a number can say
    for (name, rest) in [("empty.ply", ""), ("faces.ply", "element face 1\nproperty list uchar int vertex_indices\n")] {
        all.push(trap(name, format!("ply\nformat ascii 1.0\nelement thing 18446744073709551615\nelement vertex 18446744073709551615\n{rest}end_header\n0 0 0\n")));
    }
    all.push(trap("list.ply", [&b"ply\nformat binary_little_endian 1.0\nelement note 2\nproperty list double double words\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n"[..], &1e300f64.to_le_bytes(), &[0; 40]].concat()));
    all.push(trap("many.obj", "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\nf 1 2 4000000000\nf -9 -8 -7\nf 0 0 0\n"));
    all.push(trap("many.vtk", "# vtk DataFile Version 3.0\nx\nASCII\nDATASET STRUCTURED_POINTS\nDIMENSIONS 100000 100000 100000\nORIGIN 0 0 0\nSPACING 1 1 1\n"));
    all.push(trap("many.vti", "<VTKFile type=\"ImageData\" version=\"1.0\"><ImageData WholeExtent=\"0 99999 0 99999 0 99999\" Origin=\"0 0 0\" Spacing=\"1 1 1\"><Piece Extent=\"0 99999 0 99999 0 99999\"/></ImageData></VTKFile>"));
    let frame = super::e2k::tests::FRAME.replace("  LINE  \"C1\"  COLUMN  \"1\"  \"1\"  1", "  LINE  \"C1\"  COLUMN  \"1\"  \"1\"  -1e30");
    all.push(trap("many.e2k", frame.replace("$ END OF", "$ AREA CONNECTIVITIES\n  AREA \"F1\" FLOOR 1e15 \"1\" \"2\" \"1\" 0 0 0\n  AREA \"F2\" FLOOR 1e30 \"1\" \"2\" \"1\" 0 0 0\n$ END OF")));
    all.push(trap("many.pcd", "VERSION 0.7\nFIELDS x y z\nSIZE 4 4 4\nTYPE F F F\nCOUNT 1 1 1\nWIDTH 4000000000\nHEIGHT 4000000000\nPOINTS 4000000000\nDATA binary_compressed\n\u{1}\u{1}\u{1}\u{1}\u{1}\u{1}\u{1}\u{1}abc"));
    all.push(trap("many.ptx", "4000000000\n4000000000\n0 0 0\n1 0 0\n0 1 0\n0 0 1\n1 0 0 0\n0 1 0 0\n0 0 1 0\n0 0 0 1\n0 0 0 0.5\n"));
    all.push(trap("many.asc", "ncols 4000000000\nnrows 4000000000\nxllcorner 0\nyllcorner 0\ncellsize 1\nNODATA_value -9999\n1 2 3\n"));
    all.push(trap("many.inp", "*NODE, NSET=N\n1,0,0,0\n1000000000,1,0,0\n*NGEN\n1,1000000000,1\n*ELEMENT, TYPE=B31\n1,1,1000000000\n*ELGEN\n1,1000000000,1,1,1000000000,1,1\n*NSET, NSET=A, GENERATE\n1,1000000000,1\n*BOUNDARY\nA,1,6\n"));
    all.push(trap("many.bdf", "BEGIN BULK\nGRID,1,,0.,0.,0.\nGRID,2,,1.,0.,0.\nCBAR,1,1,1,2\nSPC1,1,123,1,THRU,1000000000\nENDDATA\n"));
    all.push(trap("many.msh", "$MeshFormat\n4.1 0 8\n$EndMeshFormat\n$Nodes\n4000000000 4000000000 1 4000000000\n2 1 0 4000000000\n1\n$EndNodes\n$Elements\n4000000000 4000000000 1 4\n$EndElements\n"));
    all
}

/// The process that reads damaged files ends itself at one that takes too long.
const TOO_LONG: i32 = 86;
/// What it says of that one.
const SLOW: &str = "takes more than";

/// Runs only as [`no_damaged_file_stops_a_reader`] starts it: file `DAMAGE_SEED`, from variant
/// `DAMAGE_FROM` on.
#[test]
#[ignore = "run by no_damaged_file_stops_a_reader in a process of its own"]
fn read_damaged_files() {
    let number = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok());
    let (Some(which), Some(from)) = (number("DAMAGE_SEED"), number("DAMAGE_FROM")) else { return };
    let seed = Arc::new(seeds().swap_remove(which));
    let until = if std::env::var_os("DAMAGE_TRACE").is_some() { from + 1 } else { cases(&seed, rounds()) };
    TRACING.store(std::env::var_os("DAMAGE_TRACE").is_some(), Ordering::Relaxed);
    let (send, receive) = mpsc::channel();
    let begun = Instant::now();
    std::thread::Builder::new().stack_size(STACK).spawn(move || {
        // whole, it opens
        if from == 0 && !seed.trap {
            if let Err(why) = load_with(&source(&seed, seed.data.clone()), &Progress::default()) {
                println!("|> finding -1 undamaged it does not open: {why}");
            }
        }
        for k in from..until {
            let (what, data) = variant(&seed, k);
            println!("|> at {k} {what}");
            let source = source(&seed, data);
            LIVE.store(0, Ordering::Relaxed);
            COUNTING.store(true, Ordering::Relaxed);
            let at = Instant::now();
            let (outcome, place) = catch_noting(|| load_with(&source, &Progress::default()).map(|m| m.triangle_count()));
            COUNTING.store(false, Ordering::Relaxed);
            let took = at.elapsed().as_millis();
            match (outcome, place) {
                (Err(place), _) | (_, Some(place)) => println!("|> finding {k} panic {}", place.replace(['\n', '\r'], " ")),
                (Ok(answer), None) => println!("|> took {took} {k} {}", if answer.is_ok() { "model" } else { "refused" }),
            }
            if send.send(()).is_err() {
                return;
            }
        }
    }).unwrap();
    let mut last = begun;
    while receive.recv_timeout(MOST_TIME).is_ok() {
        last = Instant::now();
    }
    if last.elapsed() >= MOST_TIME {
        println!("|> finding -1 {SLOW} {} s", MOST_TIME.as_secs());
        std::process::exit(TOO_LONG);
    }
}

fn source(seed: &Seed, data: Vec<u8>) -> Source {
    Source::Bytes { name: seed.name.clone(), data: Arc::new(data) }
}

fn rounds() -> usize {
    std::env::var("DAMAGE_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(240)
}

/// A panic within a library that is not in this repository: the loader makes an error in words of
/// it (`guarded`), so it costs the file and not the program. One of our own is repaired.
fn elsewhere(place: &str) -> bool {
    let place = place.replace('\\', "/");
    place.contains("/registry/src/") || place.contains("/git/checkouts/") || place.contains("/library/")
}

#[test]
fn no_damaged_file_stops_a_reader() {
    let seeds = seeds();
    let names: Vec<(String, usize)> = seeds.iter().map(|s| (s.name.clone(), cases(s, rounds()))).collect();
    let next = AtomicUsize::new(0);
    let found: Mutex<BTreeMap<String, (String, u32)>> = Mutex::new(BTreeMap::new());
    let elsewhere_found: Mutex<BTreeMap<String, u32>> = Mutex::new(BTreeMap::new());
    let slowest: Mutex<Vec<(u64, String)>> = Mutex::new(Vec::new());
    let models = AtomicUsize::new(0);
    let program = std::env::current_exe().unwrap();
    let run = |seed: usize, from: usize, trace: bool| {
        let mut command = std::process::Command::new(&program);
        command.args(["--exact", "loaders::damaged::read_damaged_files", "--ignored", "--nocapture", "--test-threads=1"]);
        command.env("DAMAGE_SEED", seed.to_string()).env("DAMAGE_FROM", from.to_string());
        if trace {
            command.env("DAMAGE_TRACE", "1");
        }
        command.output().unwrap()
    };
    let work = || loop {
        let which = next.fetch_add(1, Ordering::Relaxed);
        let Some((name, count)) = names.get(which) else { return };
        let note = |what: &str, at: &str| {
            found.lock().unwrap().entry(format!("{name}: {what}")).or_insert_with(|| (at.to_string(), 0)).1 += 1;
        };
        let mut from = 0;
        // (a computer that is busy with other work can hold a file up: only one that takes too
        // long twice does so by itself)
        let mut held_up = None;
        for start in 0.. {
            let output = run(which, from, false);
            let said = String::from_utf8_lossy(&output.stdout);
            let (mut at, mut case) = (from, String::new());
            // (the test program's own words may stand before the first of ours)
            for line in said.lines().filter_map(|l| l.split_once("|> ").map(|(_, l)| l)) {
                let mut words = line.splitn(3, ' ');
                match (words.next(), words.next(), words.next()) {
                    (Some("at"), Some(k), what) => (at, case) = (k.parse().unwrap_or(at), what.unwrap_or_default().to_string()),
                    (Some("finding"), _, Some(what)) if what.starts_with(SLOW) && held_up != Some(at) => {}
                    (Some("finding"), _, Some(what)) if elsewhere(what) => *elsewhere_found.lock().unwrap().entry(format!("{name}: {what}")).or_default() += 1,
                    (Some("finding"), _, Some(what)) => note(what, &format!("{at} ({case})")),
                    (Some("took"), Some(ms), Some(rest)) => {
                        slowest.lock().unwrap().push((ms.parse().unwrap_or(0), format!("{name} {at} ({case})")));
                        models.fetch_add(rest.ends_with("model") as usize, Ordering::Relaxed);
                    }
                    _ => {}
                }
            }
            if output.status.success() {
                break;
            }
            if output.status.code() == Some(TOO_LONG) && held_up != Some(at) {
                (held_up, from) = (Some(at), at);
                continue;
            }
            if output.status.code() != Some(TOO_LONG) {
                let why = String::from_utf8_lossy(&output.stderr);
                let why = why.lines().find(|l| l.contains("overflowed") || l.contains("allocation")).map_or_else(|| format!("{:?} {}", output.status, why.lines().next_back().unwrap_or_default()), str::to_string);
                let place = match why.contains("allocation") {
                    true => String::from_utf8_lossy(&run(which, at, true).stdout).lines().find_map(|l| l.split_once("asks for ").map(|(_, l)| l.to_string())).unwrap_or_default(),
                    false => String::new(),
                };
                note(&format!("{} {place}", why.split(" bytes ").last().unwrap_or(&why)), &format!("{at} ({case})"));
            }
            from = at + 1;
            if from >= *count {
                break;
            }
            if start == 12 {
                note("gave up after 12 of them", "");
                break;
            }
        }
    };
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
    std::thread::scope(|s| (0..workers).for_each(|_| drop(s.spawn(&work))));
    let mut slowest = slowest.into_inner().unwrap();
    slowest.sort_by(|a, b| b.cmp(a));
    eprintln!("{} files read, {} of them gave a model; the slowest: {:?}", slowest.len(), models.load(Ordering::Relaxed), &slowest[..slowest.len().min(12)]);
    for (what, times) in elsewhere_found.into_inner().unwrap() {
        eprintln!("caught in a library, {times} times: {what}");
    }
    let found = found.into_inner().unwrap();
    let report: Vec<String> = found.iter().map(|(what, (first, times))| format!("panicked or stopped {times} times, first at {first}: {what}")).collect();
    assert!(report.is_empty(), "damaged files stopped a reader:\n{}", report.join("\n"));
}
