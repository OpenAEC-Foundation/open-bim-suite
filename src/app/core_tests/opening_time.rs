#![allow(dead_code)]
//! What opening a file costs, in time and in memory, on a building that is made here. Run by hand:
//! `cargo test --release -p open-3d-viewer --lib opening_time -- --ignored --nocapture`.
use crate::app::App;
use crate::loaders;
use crate::model::Model;
use crate::view3d::viewport::chunks;
use suite_domain::parallel::on_one_thread;
use std::alloc::{GlobalAlloc, Layout, System};
use std::fmt::Write;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use std::sync::Arc;

/// The allocator of the tests: the system's, that counts what is held while asked to.
struct Counting;

static COUNTS: AtomicBool = AtomicBool::new(false);
static HELD: AtomicIsize = AtomicIsize::new(0);
static MOST: AtomicIsize = AtomicIsize::new(0);

impl Counting {
    fn note(by: isize) {
        if COUNTS.load(Relaxed) {
            let held = HELD.fetch_add(by, Relaxed) + by;
            if by > 0 {
                MOST.fetch_max(held, Relaxed);
            }
        }
    }
}

// SAFETY: every call goes to the system's allocator as it came; only the sizes are counted.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        Self::note(layout.size() as isize);
        System.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        Self::note(layout.size() as isize);
        System.alloc_zeroed(layout)
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        Self::note(-(layout.size() as isize));
        System.dealloc(at, layout)
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // (moved, the old and the new are held at once)
        Self::note(size as isize);
        let new = System.realloc(at, layout, size);
        Self::note(-(layout.size() as isize));
        new
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// Counts from here what is held: a test that asks runs on its own in its process.
pub fn count_from_here() {
    (HELD.store(0, Relaxed), MOST.store(0, Relaxed), COUNTS.store(true, Relaxed));
}

/// The bytes held more than where the count began.
pub fn held() -> isize {
    HELD.load(Relaxed)
}

/// What `work` gives, the shortest time of `times` in milliseconds, and the most it held at once
/// and what it left, in megabytes.
pub fn measured<T>(times: usize, work: impl Fn() -> T) -> (T, f64, f64, f64) {
    let mut best = f64::MAX;
    for _ in 1..times {
        let start = std::time::Instant::now();
        drop(work());
        best = best.min(start.elapsed().as_secs_f64() * 1e3);
    }
    (HELD.store(0, Relaxed), MOST.store(0, Relaxed), COUNTS.store(true, Relaxed));
    let start = std::time::Instant::now();
    let made = work();
    best = best.min(start.elapsed().as_secs_f64() * 1e3);
    COUNTS.store(false, Relaxed);
    (made, best, MOST.load(Relaxed) as f64 / 1e6, HELD.load(Relaxed) as f64 / 1e6)
}

/// A building of `count` elements as IFC: walls and round columns on ten storeys, each with its
/// place, its colour, its material and two property sets.
pub fn building(count: usize) -> Vec<u8> {
    let mut s = String::from("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('building.ifc','',(''),(''),'','','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
        #1=IFCCARTESIANPOINT((0.,0.,0.));\n#2=IFCDIRECTION((0.,0.,1.));\n#3=IFCDIRECTION((1.,0.,0.));\n#4=IFCAXIS2PLACEMENT3D(#1,#2,#3);\n\
        #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#4,$);\n#6=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n#7=IFCUNITASSIGNMENT((#6));\n\
        #8=IFCPROJECT('0project',$,'Building',$,$,$,$,(#5),#7);\n#9=IFCLOCALPLACEMENT($,#4);\n#10=IFCCARTESIANPOINT((0.,0.));\n#11=IFCAXIS2PLACEMENT2D(#10,$);\n\
        #12=IFCMATERIAL('Concrete',$,$);\n#13=IFCMATERIAL('Steel',$,$);\n");
    for k in 0..10 {
        let _ = writeln!(s, "#{}=IFCBUILDINGSTOREY('storey{k}',$,'{k:02}',$,$,#9,$,$,.ELEMENT.,{}.);", 20 + k, k * 3000);
    }
    for k in 0..8 {
        let _ = writeln!(s, "#{}=IFCCOLOURRGB($,0.{k},0.5,0.4);\n#{}=IFCSURFACESTYLERENDERING(#{0},0.,$,$,$,$,$,$,.NOTDEFINED.);\n#{}=IFCSURFACESTYLE('s{k}',.BOTH.,(#{1}));", 40 + k, 50 + k, 60 + k);
    }
    for k in 0..count {
        let id = 100 + k * 40;
        let (x, y, z) = ((k / 10 % 100) * 5000, (k / 1000) * 4000, (k % 10) * 3000);
        let round = k % 3 == 0;
        let _ = writeln!(s, "#{id}=IFCCARTESIANPOINT(({x}.,{y}.,{z}.));\n#{}=IFCAXIS2PLACEMENT3D(#{id},$,$);\n#{}=IFCLOCALPLACEMENT(#9,#{});", id + 1, id + 2, id + 1);
        // (each its own sizes: exporters share few of them)
        let _ = match round {
            true => writeln!(s, "#{}=IFCCIRCLEPROFILEDEF(.AREA.,$,#11,{}.);", id + 3, 200 + k % 97),
            false => writeln!(s, "#{}=IFCRECTANGLEPROFILEDEF(.AREA.,$,#11,{}.,200.);", id + 3, 3000 + k % 971),
        };
        let kind = if round { "IFCCOLUMN" } else { "IFCWALL" };
        // (its GlobalId has 22 letters: without one it is no object to the reader of the facts)
        let _ = writeln!(
            s,
            "#{}=IFCEXTRUDEDAREASOLID(#{},#4,#2,2800.);\n#{}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#{}));\n#{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{}));\n#{}={kind}('g{k:021}',$,'Element {k}',$,$,#{},#{},'{k}',.NOTDEFINED.);\n#{}=IFCSTYLEDITEM(#{},(#{}),$);",
            id + 4, id + 3, id + 5, id + 4, id + 6, id + 5, id + 7, id + 2, id + 6, id + 8, id + 4, 60 + k % 8
        );
        let _ = writeln!(s, "#{}=IFCRELASSOCIATESMATERIAL('m{k:020}',$,$,$,(#{}),#{});", id + 9, id + 7, 12 + k % 2);
        for set in 0..2 {
            let first = id + 10 + set * 14;
            let list: Vec<String> = (0..12).map(|p| format!("#{}", first + p)).collect();
            for p in 0..12 {
                let _ = writeln!(s, "#{}=IFCPROPERTYSINGLEVALUE('Property {p}',$,IFCLABEL('value {} of {k}'),$);", first + p, p + set);
            }
            let _ = writeln!(s, "#{}=IFCPROPERTYSET('p{set}{k:019}',$,'Pset_{set}',$,({}));\n#{}=IFCRELDEFINESBYPROPERTIES('r{set}{k:019}',$,$,$,(#{}),#{});", first + 12, list.join(","), first + 13, id + 7, first + 12);
        }
    }
    for k in 0..10 {
        let list: Vec<String> = (k..count).step_by(10).map(|e| format!("#{}", 107 + e * 40)).collect();
        if !list.is_empty() {
            let _ = writeln!(s, "#{}=IFCRELCONTAINEDINSPATIALSTRUCTURE('c{k}',$,$,$,({}),#{});", 70 + k, list.join(","), 20 + k);
        }
    }
    s.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    s.into_bytes()
}

fn source(count: usize) -> loaders::Source {
    loaders::Source::Bytes { name: "building.ifc".into(), data: Arc::new(building(count)) }
}

pub mod tests {
    use super::*;

    /// Does `work` three times on one thread and three times on all, and says what it took.
    fn compared<T>(what: &str, work: impl Fn() -> T) -> T {
        let (_, alone, ..) = on_one_thread(|| measured(3, &work));
        let (made, ms, most, left) = measured(3, &work);
        println!("{what}: {ms:.0} ms (on one thread {alone:.0} ms), {most:.0} MB held at most, {left:.0} MB after");
        made
    }

    #[test]
    #[ignore = "measures"]
    fn opening_time_of_a_large_building() {
        let file = source(20_000);
        println!("20 000 elements in {:.0} MB, times in ms:", file.len() as f64 / 1e6);
        let load = || loaders::load_first(std::slice::from_ref(&file), &loaders::Progress::default()).expect("the building");
        let model = compared("reading it", load);
        println!("({} triangles, {:.0} MB of geometry and properties)", model.triangle_count(), model.bytes() as f64 / 1e6);
        let files: Vec<Arc<Model>> = (0..4).map(|_| Arc::new(load())).collect();
        let places: Vec<glam::DVec3> = (0..4).map(|k| glam::DVec3::new(600.0 * k as f64, 0.0, 0.0)).collect();
        let labels = vec![("Structure".to_string(), "Engineer".to_string()); 4];
        let scene = Arc::new(compared("one scene of four of them", || Model::combine_labelled(&files, &places, &[0.0; 4], &labels)));
        // what was done to it once more before, though its layers were ready in their own files
        compared("(making its layers ready again)", || Model::new("again".into(), "", scene.layers.iter().cloned().collect()));
        compared("the window taking the scene", || {
            let mut app = App::default();
            app.set_scene(scene.clone());
            app
        });
        let (low, cell) = (glam::Vec3::from(scene.bounds.min), scene.bounds.radius() / 10.0);
        compared("its triangles in chunks for the first frame", || chunks::chunked_layers(scene.layers.iter().map(|l| (l, &[][..])).collect(), low, cell));
    }
}
