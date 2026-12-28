//! Whether elements that a Revit file holds more than once are read as they were saved last. The
//! reader has tests of that with files made for it; this one asks it of real ones.

use rvt_core::{cfb::partition_number, Cfb};
use std::collections::{BTreeMap, HashMap};

const FT: f64 = 0.3048;
/// Structural framing and columns, and architectural columns.
const MEMBERS: [i32; 3] = [-2001320, -2001330, -2000100];

/// The box of an element (low and high corner, ft).
type Box6 = [f64; 6];

fn diagonal(b: &Box6) -> f64 { (0..3).map(|k| (b[k + 3] - b[k]).powi(2)).sum::<f64>().sqrt() }

/// The boxes of the elements that are in more than one save of a file, the oldest save first; none
/// where a save keeps no box.
fn saves(path: &std::path::Path) -> BTreeMap<u64, Vec<Option<Box6>>> {
    let mut partitions = rvt_core::read_partitions(&Cfb::open(path).expect("a compound file")).expect("partitions");
    partitions.sort_by_key(|p| partition_number(&p.stream));
    // chain 0 is the project; before 2015 it was kept another way
    let projects: Vec<_> = partitions.iter().filter_map(|p| p.chains.first()).filter(|c| c.bits == Some(64) || c.bits.is_some() && c.version.is_some_and(|v| v >= 2015)).collect();
    let kind = projects.iter().max_by_key(|c| c.elements.len()).map(|c| (c.bits, c.version));
    let mut found: BTreeMap<u64, Vec<Option<Box6>>> = BTreeMap::new();
    for chain in projects.into_iter().filter(|c| Some((c.bits, c.version)) == kind) {
        for e in &chain.elements { found.entry(e.id).or_default().push(e.bbox); }
    }
    found.retain(|_, boxes| boxes.len() > 1);
    found
}

/// Every element has the box of its newest save, and no beam or column that was made longer or
/// shorter is still drawn as long as it was. `O3V_RVT_SAVES` names the files (read only), parted
/// as in `PATH`.
#[test]
#[ignore = "reads the Revit files named in O3V_RVT_SAVES"]
fn members_are_as_long_as_they_were_saved_last() {
    let Some(files) = std::env::var_os("O3V_RVT_SAVES") else {
        eprintln!("skipped: set O3V_RVT_SAVES to Revit files that were saved more than once");
        return;
    };
    let mut wrong = Vec::new();
    for (n, path) in std::env::split_paths(&files).enumerate() {
        let saves = saves(&path);
        let doc = rvt_read::Document::open(&path).expect("rvt");
        let older = saves.iter().filter(|(id, boxes)| doc.element(**id).and_then(|e| e.bbox) != boxes[boxes.len() - 1]).count();
        // how large each element is drawn (m, y up: a diagonal is as long either way)
        let mut drawn: HashMap<u64, ([f32; 3], [f32; 3])> = HashMap::new();
        for batch in rvt_export::mesh::scene(&doc).batches {
            for &(id, first, count) in &batch.elements {
                let (low, high) = drawn.entry(id).or_insert(([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]));
                for &i in &batch.indices[first as usize..(first + count) as usize] {
                    for k in 0..3 {
                        let v = batch.positions[3 * i as usize + k];
                        (low[k], high[k]) = (low[k].min(v), high[k].max(v));
                    }
                }
            }
        }
        let (mut changed, mut seen, mut newest, mut outdated) = (0, 0, 0, 0);
        for (id, boxes) in &saves {
            if !doc.element(*id).is_some_and(|e| MEMBERS.contains(&e.category)) { continue; }
            let (Some(first), Some(last)) = (boxes[0], boxes[boxes.len() - 1]) else { continue };
            let (first, last) = (diagonal(&first) * FT, diagonal(&last) * FT);
            if (first - last).abs() <= 0.05 * last { continue; }
            changed += 1;
            let Some((low, high)) = drawn.get(id).filter(|(low, high)| low[0] <= high[0]) else { continue };
            seen += 1;
            let size = (0..3).map(|k| f64::from(high[k] - low[k]).powi(2)).sum::<f64>().sqrt();
            newest += usize::from((size - last).abs() <= 0.05 * last);
            outdated += usize::from((size - first).abs() <= 0.01 * first && (size - last).abs() > 0.05 * last);
        }
        println!("file {}: {} elements in more than one save, {older} not as saved last; {changed} beams and columns of another length since, {seen} drawn: {newest} as saved last, {outdated} as saved first", n + 1, saves.len());
        if older + outdated > 0 { wrong.push(n + 1); }
        assert!(!saves.is_empty(), "file {} holds nothing twice: it proves nothing", n + 1);
    }
    assert!(wrong.is_empty(), "files with elements of an older save: {wrong:?}");
}
