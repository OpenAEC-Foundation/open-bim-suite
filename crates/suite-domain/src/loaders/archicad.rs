//! Archicad projects (.pln) and archives (.pla) of Archicad 24 to 29: walls (with their windows
//! and doors cut out), slabs and columns as extruded footprints, beams along their axis, roof
//! planes, library objects as meshes or simplified solids, meshes as terrain bodies and zones, grouped per story. Written
//! from a clean-room specification of the file structure (SPEC v0.9, section numbers in the
//! comments): a container of 16-byte items with QuickLZ groups, object records with associations,
//! stories, the element polygon, the wall fields, columns and beams with their cross-sections
//! (rectangular, round or an own profile), roof planes, windows and doors as openings, the place,
//! size and height of library objects, meshes with their triangulation cache, and zones. Window and
//! door frames, dynamic library scripts, curved roofs and zones cut by roofs are not
//! read yet.
//!
//! Archicad is Z up in metres, as the viewer: coordinates are taken as they are.

use super::{Loaded, Loader, Phase, Progress, Source};
use crate::model::{Layer, ProjectData};
use std::collections::HashMap;
use std::io::{BufReader, Cursor, Read};

mod container;
use container::*;
mod layouts;
use layouts::*;
mod packing;
use packing::*;
mod fields;
use fields::*;
mod shapes;
use shapes::*;
mod objects;
use objects::*;
mod profiles;
use profiles::*;

mod gdl;

pub struct ArchicadLoader;

impl Loader for ArchicadLoader {
    fn name(&self) -> &'static str {
        "Archicad"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["pln", "pla"]
    }

    fn load(&self, source: &Source) -> Result<Vec<Layer>, String> {
        self.load_with(source, &Progress::default()).map(|loaded| loaded.layers)
    }

    fn load_with(&self, source: &Source, progress: &Progress) -> Result<Loaded, String> {
        progress.set(Phase::Read);
        let records = read_source(source)?;
        progress.set(Phase::Convert);
        convert(records).map(|(loaded, _)| loaded)
    }
}

/// An object's identity: 16 bytes as they are in the file.
type Guid = [u8; 16];

/// A GUID written as 32 hex digits in file order.
const fn guid(hex: &str) -> Guid {
    const fn nibble(c: u8) -> u8 {
        match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            _ => panic!("not a hex digit"),
        }
    }
    let h = hex.as_bytes();
    let mut out = [0; 16];
    let mut i = 0;
    while i < 16 {
        out[i] = nibble(h[2 * i]) << 4 | nibble(h[2 * i + 1]);
        i += 1;
    }
    out
}

// §5: the classes the reader uses, the same in Archicad 24 to 29.
const WALL: Guid = guid("8245654faf33524eabfcc35d46765ec4");
const SLAB: Guid = guid("75125c944879d44187449d22d72ca486");
const STORY: Guid = guid("256b04bcd6271a46a6e56fa0e8594a95");
const STORY_LEVEL: Guid = guid("a2ca396b1e60744c9955f90ee308af98");
/// The association "element stands on story" (op 0x12 in the element, target the story).
const ON_STORY: Guid = guid("0312b67984ae884da9c620ead705e0bc");
/// §8.3 (v0.2): the association "top linked" (op 0x11 or 0x12 in a wall, target a link object).
const TOP_LINK: Guid = guid("47cc487b6772fd4c91339214ea18fb99");
/// §8.3 (v0.2): the class of the link object between a wall and the story its top is linked to.
const LINK: Guid = guid("4d04d664e803ec42bd568813cc6481cb");
/// §8.3 (v0.2): the association of a link object whose target is the top story.
const LINK_STORY: Guid = guid("805bf9ba56f23249b89103ff66848591");
// §5, §8.5–§8.7 (v0.3): columns and beams, their segments and cross-sections.
const COLUMN: Guid = guid("85ebe813335aa347a4d41e05296aec7e");
const BEAM: Guid = guid("85d2c2a57c5a684a95549eda9d4556ca");
const COLUMN_SEGMENT: Guid = guid("ab821a7acd69e640a7d876564f981cf9");
const BEAM_SEGMENT: Guid = guid("c67babcb3ae033419161c28ed3368672");
const SECTION_RECT: Guid = guid("551919c4c687b64fb0745f094fe9f6a6");
const SECTION_ROUND: Guid = guid("3929c1d605d9e040aa57f7c8d687dc7b");
const SECTION_PROFILE: Guid = guid("40ae258827f8574aa1c549d04c687c46");
/// §8.7: the association from a column, or a beam, to its segment.
const COLUMN_SEGMENT_LINK: Guid = guid("21864427dc9ae643b5aafc76e4cd62ce");
const BEAM_SEGMENT_LINK: Guid = guid("a72c76d520d95d45a37328ba6d47152a");
/// §8.7: the association from a segment to its cross-section.
const SECTION_LINK: Guid = guid("306cb86321a21c4284fb926c694bf611");
/// §8.5: the association from a column to the link object of its top (as walls, §8.3).
const COLUMN_TOP_LINK: Guid = guid("2dbcbe5e0bcf51478f557c2353c3fd14");
/// §5, §8.8 (v0.4): a roof plane (a single-plane roof, or a plane of a multi-plane roof).
const ROOF: Guid = guid("21764c9de9512345a3baf2121777bcbe");
/// §5, §8.9 (v0.5): windows and doors, and the associations from a wall to them.
const WINDOW: Guid = guid("a061f1934e4cf74da1004fd0e8c4f1e1");
const DOOR: Guid = guid("8976f0d8fa9cbe4faeb40a60b8e667ee");
const WALL_WINDOWS: Guid = guid("e67943c5d0af9a4b9887af5baeeccf84");
const WALL_DOORS: Guid = guid("02fe6b1f0cd6ae409ac8c3953ce12814");
/// §8.9: more openings in one wall are skipped and counted, so that cutting them stays fast
/// (open question Q-I25).
const MAX_OPENINGS: usize = 1000;
/// §5, §8.10 (v0.6): placed library objects, drawn as simplified solids.
const OBJECT: Guid = guid("c3ceefdbbf1b6748b8b3c4f7c859df61");
/// §8.10: the associations from an object to its 2D outline cache and to its library reference,
/// and from the library reference to the parameter block.
const OBJECT_OUTLINE: Guid = guid("bb882d2d03111b4282f1df5f07d5f5ce");
const OBJECT_LIBRARY: Guid = guid("3e459f182eea384eafe9660d1d25afc6");
const LIBRARY_PARAMETERS: Guid = guid("a4f0eb76efc23f48a1a828d3adde99a0");
/// §5 (v0.7): the classes of an object's outline cache, library reference and parameter block.
const OUTLINE: Guid = guid("d3858d46688b6d48903456beaad7ad95");
const EMBEDDED_PART: Guid = guid("93a4ef5691439649a0561f18c2e4efdf");
const ARCHIVE_PART: Guid = guid("2cf8aa6f31c18b4fb1d99706144935dd");
const LIBRARY: Guid = guid("3da3fc2b38bde349bf6d52ac8b850b9f");
const PARAMETERS: Guid = guid("7d22db11e4dbaf4588b66fddea993f71");
/// §5, §8.11 (v0.8): meshes (terrain), their triangulation cache and the association to it.
const MESH: Guid = guid("46ee2f8f3f6aac41a32b69e44dc6276d");
const MESH_CACHE: Guid = guid("b898e0c2e9a8bb4696c57200ead406f5");
const MESH_CACHE_LINK: Guid = guid("f876b988fd101e41891a5ecca8c7b2a7");
/// §5, §8.12 (v0.8): zones, and the association from a zone to the link object of its top.
const ZONE: Guid = guid("2e33d03ae2ef1a4992a65b14bfdd7229");
const ZONE_TOP_LINK: Guid = guid("563b426cda1e0540be1f6f8942311a7f");
/// §5, §8.13 (v0.8): the profile object of a profile cross-section, and the association to it.
const PROFILE: Guid = guid("d72bcdf4b1d4bf4ab13c59001907bbbd");
const PROFILE_LINK: Guid = guid("443b07ca55067d4097151a019e628139");
/// §5, §8.16.3 (v0.9): morphs, their body and the association to it.
const MORPH: Guid = guid("7b3c36e60e94eb4daf958b3b39e86bd2");
const MORPH_BODY: Guid = guid("ad8c58f158255c49820bf3bcf4651007");
const MORPH_BODY_LINK: Guid = guid("6bfa7fd50fc17f4fabe60fd52f2cc23e");
/// §5, §8.14 (v0.9): stairs, their scheme and the association to it.
const STAIR: Guid = guid("157f0ffab429054980fac6769109847b");
const STAIR_SCHEME: Guid = guid("9c2b80871011ba4dbf9c9eb8278960b0");
const STAIR_SCHEME_LINK: Guid = guid("3f141750bd7ce14683e68cf63b89a01c");
/// §5, §8.15 (v0.9): railings, their segments and caches, and the associations to them.
const RAILING: Guid = guid("1ae65a4c17af854b93e0005c987d5f5b");
const RAILING_SEGMENT: Guid = guid("9995f52972f9f744af1d1f24770725c3");
const SEGMENT_CACHE: Guid = guid("ae19929d03b4784b94ec589f66755d31");
const RAILING_CACHE: Guid = guid("70d5fb2294540647a3dc818ba797dc96");
const RAILING_SEGMENTS: Guid = guid("0d60448f1720d848aa573802cf7e9cc0");
const SEGMENT_CACHE_LINK: Guid = guid("3abf0f62397fd0439062793244e2e5f8");
const RAILING_CACHE_LINK: Guid = guid("e727811bef815a4c89ec484ca6e0ecbc");
/// §6: the unnamed story above the top story; its level counts, it is not shown.
const TOP_STORY: Guid = guid("f5c28e4f85caa148b54067746b76d419");

// Layouts (not in the specification; found in the files): a layout and its master are records
// whose 2D elements name them by an association; a drawing on a layout names the view it shows.
const LAYOUT: Guid = guid("3cafac32b8269345926cf81a205550ba");
const LINE_2D: Guid = guid("737dfebd781cca4a809b1b25747e3126");
const POLYLINE_2D: Guid = guid("228bdcb06dadf14b97335077b6588fc4");
const TEXT_2D: Guid = guid("ae7ec0e62a5a974595a973e7543ac91e");
const DRAWING: Guid = guid("528cbe2db393b546a0a92492c45c2ab3");
const DRAWING_SOURCE: Guid = guid("e30734bafd8ab74e9f53f197ff35c20e");
const VIEW: Guid = guid("9ac5e679eea35f41bb0e20f2930f9405");
/// The association from a 2D element to the layout or master layout it is drawn on.
const ON_LAYOUT: Guid = guid("0b279bbd4703cf4d92cfd2d872117ba1");
/// The associations from a drawing to its source, and from that to the view it shows.
const DRAWING_SOURCE_LINK: Guid = guid("48a34c00da048b4fbf9422d0e313040b");
const SOURCE_VIEW_LINK: Guid = guid("ab1c2077f6664749831dc851ba54217d");
/// The 2D elements of layouts kept at most: a bound on what a damaged file can ask for.
const MAX_LAYOUT_PARTS: usize = 200_000;

/// §1: the signature of a project and an archive.
const SIGNATURE: &[u8; 8] = b"ROF FDB ";
/// §2: a compressed group.
const GROUP: Guid = [0x79, 0xA8, 0xA9, 0x96, 0x45, 0xB4, 0x4A, 0xF3, 0x98, 0x38, 0x33, 0xC3, 0x3A, 0x06, 0x1B, 0x06];
/// §3: a free block.
const FREE_BLOCK: u16 = 0xFFDC;
/// §3: larger decoded payloads are taken to be damaged. Every buffer sized from a length in the
/// file is capped by this or by [`MAX_GROUP_CHUNK`], so a damaged or hostile file cannot make the
/// reader allocate more.
const MAX_PAYLOAD: usize = 64 << 20;
/// A larger block is skipped (and counted) without being read into memory.
const MAX_BLOCK: u64 = MAX_PAYLOAD as u64;
/// §2.2: a chunk of a group decodes to at most 1 MiB; allow some room (compressed and decoded).
const MAX_GROUP_CHUNK: u32 = 16 << 20;
/// §7, §8.2: the data of a wall or slab is a few kB; larger records are skipped, as the polygon
/// search tries every offset.
const MAX_ELEMENT_DATA: usize = 1 << 20;

/// §6, §8: the records as layers of walls and slabs, one element each, on their stories.
fn convert(records: Records) -> Result<(Loaded, Stats), String> {
    let mut stats = Stats { walls_skipped: records.walls_too_large, slabs_skipped: records.slabs_too_large, ..Stats::default() };
    // §6: a story's level is in a story-level record whose 0x12 association targets the story
    let mut level_of: HashMap<Guid, f64> = HashMap::new();
    for (targets, z) in &records.levels {
        if let Some(story) = targets.iter().find(|t| records.stories.contains_key(*t) || **t == TOP_STORY) {
            level_of.entry(*story).or_insert(*z);
        }
    }
    let mut levels: Vec<f64> = level_of.values().copied().collect();
    levels.sort_by(f64::total_cmp);
    levels.dedup();
    let mut stories: Vec<(&Guid, &(String, i16), f64)> = records
        .stories
        .iter()
        .filter(|(g, _)| **g != TOP_STORY)
        .filter_map(|(g, s)| Some((g, s, *level_of.get(g)?)))
        .collect();
    stories.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.1 .1.cmp(&b.1 .1)));
    // unnamed stories are shown by their index
    let story_name = |(name, index): &(String, i16)| if name.trim().is_empty() { format!("Story {index}") } else { name.clone() };
    let names: HashMap<Guid, String> = stories.iter().map(|(g, s, _)| (**g, story_name(s))).collect();
    stats.stories = stories.iter().map(|(_, s, z)| (s.0.clone(), *z)).collect();
    stats.levels = levels.clone();

    let mut walls = Layer { name: "Walls".into(), color: [0.86, 0.84, 0.80], ..Layer::default() };
    let mut slabs = Layer { name: "Slabs".into(), color: [0.66, 0.68, 0.72], ..Layer::default() };
    let mut columns = Layer { name: "Columns".into(), color: [0.78, 0.76, 0.72], ..Layer::default() };
    let mut beams = Layer { name: "Beams".into(), color: [0.74, 0.70, 0.64], ..Layer::default() };
    let mut roofs = Layer { name: "Roofs".into(), color: [0.62, 0.42, 0.36], ..Layer::default() };
    // §8.9: the opening volumes start hidden, as those of IFC files
    let mut openings = Layer { name: "Openings".into(), color: [0.55, 0.75, 0.9], hidden: true, ..Layer::default() };
    let mut objects = Layer { name: "Objects".into(), color: [0.72, 0.64, 0.52], ..Layer::default() };
    let mut terrain = Layer { name: "Terrain".into(), color: [0.56, 0.64, 0.46], ..Layer::default() };
    // §8.12: zones overlap walls, slabs and roofs: half transparent, and hidden at first as the
    // spaces of IFC files
    let mut zones = Layer { name: "Zones".into(), color: [0.58, 0.74, 0.9], hidden: true, ..Layer::default() };
    let mut morphs = Layer { name: "Morphs".into(), color: [0.70, 0.70, 0.66], ..Layer::default() };
    let mut stairs = Layer { name: "Stairs".into(), color: [0.80, 0.78, 0.74], ..Layer::default() };
    // §8.15: the band of a railing half transparent, its rail and posts not
    let mut railings = Layer { name: "Railings".into(), color: [0.60, 0.62, 0.66], colors: Some(Vec::new()), ..Layer::default() };
    let mut next_id = 0u64;
    let mut add = |layer: &mut Layer,
                   record: &Record,
                   z: (f64, f64),
                   draw: &dyn Fn(&mut Layer) -> bool,
                   mut props: serde_json::Map<String, serde_json::Value>|
     -> bool {
        let first = layer.indices.len() as u32;
        if !draw(layer) {
            return false;
        }
        next_id += 1;
        layer.elements.push((next_id, first, layer.indices.len() as u32 - first));
        props.insert("GUID".into(), hex(&record.guid).into());
        if let Some(level) = record.story.and_then(|s| names.get(&s)) {
            props.insert("level".into(), level.clone().into());
        }
        props.insert("Bottom elevation".into(), crate::document::millimetres_text(z.0, 0).into());
        props.insert("Top elevation".into(), crate::document::millimetres_text(z.1, 0).into());
        layer.props.push((next_id, serde_json::Value::Object(props).to_string()));
        true
    };

    for record in &records.walls {
        let Some(f) = wall_fields(&record.data) else {
            stats.walls_skipped += 1;
            stats.openings_wall_skipped += record.openings.len();
            continue;
        };
        let polygon = find_polygon(&record.data);
        let stored = polygon.as_ref().and_then(|p| p.z);
        let has_polygon = polygon.as_ref().is_some_and(|p| p.coords >= 3);
        // §8.3: the top story of the link object, when it is a story with a level
        let linked = record
            .top_link
            .and_then(|link| records.top_links.get(&link))
            .and_then(|targets| targets.iter().find_map(|t| Some((t, *level_of.get(t)?))));
        let z = stored.unwrap_or_else(|| {
            let e = record.story.and_then(|s| level_of.get(&s)).copied().unwrap_or(0.0);
            wall_heights(&f, e, linked.map(|l| l.1))
        });
        // a top not above the bottom is damaged or not understood
        if z.1.is_nan() || z.0.is_nan() || z.1 <= z.0 {
            stats.walls_no_height += 1;
            stats.walls_skipped += 1;
            stats.openings_wall_skipped += record.openings.len();
            continue;
        }
        let footprint = match polygon {
            Some(p) if has_polygon => Some(p.contours),
            _ => wall_rectangle(&f).map(|r| vec![r]),
        };
        let mut props = serde_json::Map::new();
        props.insert("Name".into(), (if f.id.is_empty() { "Wall" } else { &f.id }).into());
        props.insert("category".into(), "Wall".into());
        let [t0, t1] = f.thickness.map(|t| (t * 1000.0).round());
        props.insert("Thickness".into(), (if t0 == t1 { format!("{t0:.0} mm") } else { format!("{t0:.0}–{t1:.0} mm") }).into());
        let top = match linked {
            Some((story, _)) => format!("linked to {}", names.get(story).map_or("the story above the top story", String::as_str)),
            None => "not linked".to_string(),
        };
        props.insert("Top".into(), top.into());
        // §8.9: the windows and doors, as blocks along the reference line from its start
        let e = record.story.and_then(|s| level_of.get(&s)).copied().unwrap_or(0.0);
        let [x1, y1, x2, y2] = f.line;
        let length = (x2 - x1).hypot(y2 - y1);
        let dir = [(x2 - x1) / length, (y2 - y1) / length];
        let mut cuts: Vec<([f64; 4], Guid, bool, OpeningFields)> = Vec::new();
        stats.openings_too_many += record.openings.len().saturating_sub(MAX_OPENINGS);
        for opening in record.openings.iter().take(MAX_OPENINGS) {
            let Some((door, data)) = records.openings.get(opening) else {
                stats.openings_missing += 1;
                continue;
            };
            match opening_fields(data).filter(|_| length >= 1e-9) {
                Some(o) => cuts.push(([o.middle - o.width / 2.0, o.middle + o.width / 2.0, e + o.sill, e + o.sill + o.height], *opening, *door, o)),
                None => stats.openings_unreadable += 1,
            }
        }
        if !cuts.is_empty() {
            props.insert("Openings".into(), cuts.len().to_string().into());
        }
        let wall_name = if f.id.is_empty() { "Wall".to_string() } else { f.id.clone() };
        let footprint_of_wall = footprint.clone();
        let drawn = footprint.is_some_and(|contours| {
            let boxes: Vec<[f64; 4]> = cuts.iter().map(|c| c.0).collect();
            let pieces = cut_openings(Prism { contours, z }, [x1, y1], dir, &boxes);
            add(&mut walls, record, z, &|layer| pieces.iter().fold(false, |any, piece| push_prism(layer, piece) | any), props)
        });
        if drawn {
            // the opening volumes: through the wall's footprint, square to its reference line
            let normal = [-dir[1], dir[0]];
            let across = footprint_of_wall.iter().flatten().flatten().map(|p| (p[0] - x1) * normal[0] + (p[1] - y1) * normal[1]);
            let (v0, v1) = across.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
            for ([a, b, low, high], guid, door, o) in cuts {
                let at = |s: f64, v: f64| [x1 + dir[0] * s + normal[0] * v, y1 + dir[1] * s + normal[1] * v];
                let prism = Prism { contours: vec![vec![at(a, v0), at(b, v0), at(b, v1), at(a, v1)]], z: (low, high) };
                let mut props = serde_json::Map::new();
                props.insert("Name".into(), o.id.clone().into());
                props.insert("category".into(), "Opening".into());
                props.insert("Type".into(), (if door { "Door" } else { "Window" }).into());
                props.insert("Size".into(), format!("{:.0} × {:.0} mm", o.width * 1000.0, o.height * 1000.0).into());
                props.insert("Sill".into(), crate::document::millimetres_text(o.sill, 0).into());
                props.insert("Wall".into(), wall_name.clone().into());
                let element = Record { guid, story: record.story, top_link: None, segment: None, openings: Vec::new(), cache: None, data: Vec::new() };
                if add(&mut openings, &element, (low, high), &|layer| push_prism(layer, &prism), props) {
                    let (width, height, middle, sill) = (o.width, o.height, o.middle, o.sill);
                    stats.openings.push(OpeningOut { name: o.id, door, wall: wall_name.clone(), wall_length: length, middle, width, height, sill });
                } else {
                    stats.openings_unreadable += 1;
                }
            }
        } else {
            stats.openings_wall_skipped += cuts.len();
        }
        if drawn {
            stats.walls += 1;
            stats.walls_polygon += usize::from(has_polygon);
            stats.walls_stored_heights += usize::from(stored.is_some());
            *(if linked.is_some() { &mut stats.walls_linked } else { &mut stats.walls_unlinked }) += 1;
        } else {
            stats.walls_skipped += 1;
        }
    }

    // §8.1: a slab needs its polygon and the z cache
    for record in &records.slabs {
        let drawn = find_polygon(&record.data).and_then(|p| Some(Prism { z: p.z?, contours: p.contours })).is_some_and(|prism| {
            let mut props = serde_json::Map::new();
            props.insert("Name".into(), "Slab".into());
            props.insert("category".into(), "Slab".into());
            add(&mut slabs, record, prism.z, &|layer| push_prism(layer, &prism), props)
        });
        if drawn {
            stats.slabs += 1;
            if let Some(p) = find_polygon(&record.data) {
                let [x, y, _] = ranges(p.contours[0].iter().map(|q| [q[0], q[1], 0.0]));
                let area = p.contours.iter().enumerate().map(|(k, c)| if k == 0 { area(c).abs() } else { -area(c).abs() }).sum();
                stats.slab_list.push(SlabOut { guid: hex(&record.guid), x, y, z: p.z.unwrap_or_default(), area });
            }
        } else {
            stats.slabs_skipped += 1;
        }
    }

    // §8.5: columns, vertical prisms of their section, with heights as walls (§8.3)
    stats.columns_skipped = records.columns_too_large;
    for record in &records.columns {
        let Some(f) = column_fields(&record.data) else {
            stats.columns_skipped += 1;
            continue;
        };
        let section = match section_of(&records, record.segment) {
            Ok(section) => section,
            Err(why) => {
                *(if matches!(why, NoSection::Profile) { &mut stats.columns_profile } else { &mut stats.columns_no_section }) += 1;
                stats.columns_skipped += 1;
                continue;
            }
        };
        let linked = record
            .top_link
            .and_then(|link| records.top_links.get(&link))
            .and_then(|targets| targets.iter().find_map(|t| Some((t, *level_of.get(t)?))));
        let e = record.story.and_then(|s| level_of.get(&s)).copied().unwrap_or(0.0);
        let bottom = e + f.bottom_offset;
        let top = linked.map_or(bottom + f.height, |(_, level)| level + f.top_offset);
        if f.incline.is_some() && !matches!(section, Section::Round(a,b) if (a-b).abs() < 1e-8) {
            stats.columns_skipped += 1;
            continue;
        }
        // §8.13: a profile column, each fill a prism, placed as the section of §8.5
        if let Section::Profile(Some(guid)) = section {
            let shape = records.profiles[&guid].as_ref().unwrap();
            let fills = shape.fills();
            let (s, c) = f.rotation.sin_cos();
            let place = |p: &[f64; 2]| [f.center[0] + c * p[0] - s * p[1], f.center[1] + s * p[0] + c * p[1]];
            let prisms: Vec<Prism> = fills.iter().map(|fill| Prism { contours: fill.iter().map(|k| k.iter().map(place).collect()).collect(), z: (bottom, top) }).collect();
            let mut props = serde_json::Map::new();
            props.insert("Name".into(), (if f.id.is_empty() { "Column" } else { &f.id }).into());
            props.insert("category".into(), "Column".into());
            if f.from_anchor {
                props.insert("Position".into(), "Inferred from insertion point (empty axis cache)".into());
            }
            props.insert("Section".into(), profile_text(shape).into());
            let drawn = top > bottom && add(&mut columns, record, (bottom, top), &|layer| prisms.iter().fold(false, |any, p| push_prism(layer, p) | any), props);
            if drawn {
                let [x, y, _] = ranges(prisms.iter().flat_map(|p| p.contours.iter().flatten().map(|q| [q[0], q[1], 0.0])));
                let (fills, area) = (fills.len(), fills_area(&fills));
                stats.profile_blocks += usize::from(shape.fills.is_none());
                let (points, bbox, block) = (shape.points, shape.bbox, shape.fills.is_none());
                stats.profiles.push(ProfileOut { name: f.id.clone(), beam: false, flag: None, fills, points, bbox, area, block, x, y, z: (bottom, top) });
                stats.columns.push(ColumnOut { name: f.id, center: f.center, anchor: f.anchor, section, z: (bottom, top), linked: linked.is_some() });
            } else {
                stats.columns_skipped += 1;
            }
            continue;
        }
        let footprint = column_footprint(&f, section);
        let drawn = top > bottom
            && footprint.is_some_and(|contour| {
                let prism = Prism { contours: vec![contour], z: (bottom, top) };
                let mut props = serde_json::Map::new();
                props.insert("Name".into(), (if f.id.is_empty() { "Column" } else { &f.id }).into());
                props.insert("category".into(), "Column".into());
                if f.from_anchor {
                    props.insert("Position".into(), "Inferred from insertion point (empty axis cache)".into());
                }
                props.insert("Section".into(), section_text(section).into());
                let link = match linked {
                    Some((story, _)) => format!("linked to {}", names.get(story).map_or("the story above the top story", String::as_str)),
                    None => "not linked".to_string(),
                };
                props.insert("Top".into(), link.into());
                if let (Some(delta), Section::Round(d,_)) = (f.incline,section) {
                    let ends = inclined_column(f.center,delta,d/2.0,bottom,top);
                    props.insert("Position".into(), "Sloping axis".into());
                    add(&mut columns, record, (bottom, top), &|layer| push_hull(layer, &ends), props)
                } else {
                    add(&mut columns, record, (bottom, top), &|layer| push_prism(layer, &prism), props)
                }
            });
        if drawn {
            stats.columns.push(ColumnOut { name: f.id, center: f.center, anchor: f.anchor, section, z: (bottom, top), linked: linked.is_some() });
        } else {
            stats.columns_skipped += 1;
        }
    }

    // §8.6: beams, from their top along the axis down by their height
    stats.beams_skipped = records.beams_too_large;
    for record in &records.beams {
        let Some(f) = beam_fields(&record.data) else {
            stats.beams_skipped += 1;
            continue;
        };
        let section = match section_of(&records, record.segment) {
            Ok(section) => section,
            Err(why) => {
                *(if matches!(why, NoSection::Profile) { &mut stats.beams_profile } else { &mut stats.beams_no_section }) += 1;
                stats.beams_skipped += 1;
                continue;
            }
        };
        let e = record.story.and_then(|s| level_of.get(&s)).copied().unwrap_or(0.0);
        // §8.13: a profile beam, its profile's origin on the axis
        if let Section::Profile(Some(guid)) = section {
            let shape = records.profiles[&guid].as_ref().unwrap();
            let flag = record.data.get(f.q + 95).copied();
            if !matches!(flag, Some(0 | 1)) {
                stats.profile_odd_flags += 1;
            }
            let fills = shape.fills();
            let Some(beam) = ProfileBeam::new(&f, e, flag == Some(1)) else {
                stats.beams_skipped += 1;
                continue;
            };
            let [x, y, z] = ranges(fills.iter().flatten().flatten().flat_map(|p| [beam.at(*p, 0.0), beam.at(*p, 1.0)]));
            let mut props = serde_json::Map::new();
            props.insert("Name".into(), (if f.id.is_empty() { "Beam" } else { &f.id }).into());
            props.insert("category".into(), "Beam".into());
            props.insert("Section".into(), profile_text(shape).into());
            if flag == Some(1) {
                props.insert("Profile".into(), "mirrored".into());
            }
            if add(&mut beams, record, z, &|layer| push_profile_beam(layer, &beam, &fills), props) {
                stats.profile_blocks += usize::from(shape.fills.is_none());
                let (fill_count, area, points, bbox, block) = (fills.len(), fills_area(&fills), shape.points, shape.bbox, shape.fills.is_none());
                stats.profiles.push(ProfileOut { name: f.id.clone(), beam: true, flag, fills: fill_count, points, bbox, area, block, x, y, z });
                let [x1, y1, x2, y2] = f.line;
                let top = (e + f.top.0 + shape.bbox[3], e + f.top.1 + shape.bbox[3]);
                stats.beams.push(BeamOut { name: f.id, start: [x1, y1], end: [x2, y2], section, top });
            } else {
                stats.beams_skipped += 1;
            }
            continue;
        }
        let drawn = beam_ends(&f, e, section).is_some_and(|ends| {
            let z = ends.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p[2]), hi.max(p[2])));
            let mut props = serde_json::Map::new();
            props.insert("Name".into(), (if f.id.is_empty() { "Beam" } else { &f.id }).into());
            props.insert("category".into(), "Beam".into());
            props.insert("Section".into(), section_text(section).into());
            if f.top.0 != f.top.1 {
                props.insert("Slope".into(), format!("{:.0} mm over the beam", (f.top.1 - f.top.0) * 1000.0).into());
            }
            add(&mut beams, record, z, &|layer| push_hull(layer, &ends), props)
        });
        if drawn {
            let [x1, y1, x2, y2] = f.line;
            stats.beams.push(BeamOut { name: f.id, start: [x1, y1], end: [x2, y2], section, top: (e + f.top.0, e + f.top.1) });
        } else {
            stats.beams_skipped += 1;
        }
    }

    // §8.8: roof planes, their polygon between two sloped planes
    stats.roofs_skipped = records.roofs_too_large;
    for record in &records.roofs {
        let Some(polygon) = find_polygon(&record.data).filter(|p| p.at >= 300) else {
            stats.roofs_no_polygon += 1;
            stats.roofs_skipped += 1;
            continue;
        };
        let e = record.story.and_then(|s| level_of.get(&s)).copied().unwrap_or(0.0);
        let Some((f, planes)) = roof_fields(&record.data, polygon.at).and_then(|f| {
            let planes = RoofPlanes::new(&f, e, &polygon.contours[0])?;
            Some((f, planes))
        }) else {
            stats.roofs_unreadable += 1;
            stats.roofs_skipped += 1;
            continue;
        };
        // §8.16.2: a roof of thickness 0 is a helper body for solid element operations
        if f.thickness == 0.0 {
            stats.roofs_zero_thickness += 1;
            stats.roofs_skipped += 1;
            continue;
        }
        let range = |v: &mut dyn Iterator<Item = f64>| v.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
        let points = || polygon.contours.iter().flatten().copied();
        let z = (range(&mut points().map(|p| planes.bottom(p))).0, range(&mut points().map(|p| planes.top(p))).1);
        let mut props = serde_json::Map::new();
        props.insert("Name".into(), (if f.id.is_empty() { "Roof" } else { &f.id }).into());
        props.insert("category".into(), "Roof".into());
        props.insert("Pitch".into(), format!("{:.2}°", f.pitch).into());
        props.insert("Thickness".into(), crate::document::millimetres_text(f.thickness, 0).into());
        if add(&mut roofs, record, z, &|layer| push_solid(layer, &polygon.contours, &|p| planes.bottom(p), &|p| planes.top(p)), props) {
            let (x, y) = (range(&mut points().map(|p| p[0])), range(&mut points().map(|p| p[1])));
            stats.roofs.push(RoofOut { name: f.id, pitch: f.pitch, thickness: f.thickness, x, y, z });
        } else {
            stats.roofs_unreadable += 1;
            stats.roofs_skipped += 1;
        }
    }

    stats.openings_skipped = stats.openings_missing + stats.openings_unreadable + stats.openings_wall_skipped + stats.openings_too_many;

    // §8.10: placed library objects as meshes or simplified solids
    stats.objects_unreadable = records.objects_too_large;
    let mut script_faces = 0usize;
    for object in &records.objects {
        let outline = object.outline.and_then(|g| records.outlines.get(&g));
        let library = object.library.and_then(|g| records.libraries.get(&g));
        let params = library.and_then(|l| l.0).and_then(|p| records.parameters.get(&p));
        let height = params.and_then(|p| p.get("zzyzx").copied());
        let fields = object_fields(&object.data, outline.map(|o| &o.xy)).and_then(|f| match height {
            Some(0.0) => Err(ObjectSkip::Flat),
            Some(h) if h < 0.0 => Err(ObjectSkip::Unreadable),
            _ => Ok(f),
        });
        let f = match fields {
            Ok(f) => f,
            Err(why) => {
                *(match why {
                    ObjectSkip::Ambiguous => &mut stats.objects_ambiguous,
                    ObjectSkip::Flat => &mut stats.objects_flat,
                    ObjectSkip::Unreadable => &mut stats.objects_unreadable,
                }) += 1;
                continue;
            }
        };
        // no ZZYZX: a fixed height in the library part's code; drawn 1 m high
        let h = height.unwrap_or(1.0);
        let e = level_of.get(&object.story).copied().unwrap_or(0.0);
        let z = (e + f.z, e + f.z + h);
        let (footprint, shape) = object_footprint(&f, outline.and_then(|o| o.bounds));
        let name = library.and_then(|l| l.1.clone()).unwrap_or_else(|| "Object".to_string());
        let mut props = serde_json::Map::new();
        props.insert("Name".into(), name.clone().into());
        props.insert("category".into(), "Object".into());
        let mm = |v: f64| format!("{:.0}", v * 1000.0);
        props.insert("Size".into(), format!("{} × {} × {} mm", mm(f.size[0]), mm(f.size[1]), mm(h)).into());
        if height.is_none() {
            props.insert("Height".into(), "unknown (drawn 1000 mm high)".into());
        }
        let record = Record { guid: object.guid, story: Some(object.story), top_link: None, segment: None, openings: Vec::new(), cache: None, data: Vec::new() };
        let body = object.library.and_then(|id| records.part_keys.get(&id)).and_then(|k| records.scripts.get(k));
        let mapping = library.and_then(|l| l.0).and_then(|id| records.mappings.get(&id));
        if let (Some(body), Some(&mapping)) = (body, mapping) {
            let m = gdl::placement(mapping, f.at, f.rotation, z.0);
            let [x, y, bounds] = ranges(body.vertices.iter().map(|&v| gdl::point(&m, v)));
            if script_faces + body.faces.len() <= 1_000_000 && [x, y, bounds].iter().all(|&(a, b)| a >= -1e7 && b <= 1e7 && b >= a) {
                let mut attributes = props.clone();
                attributes.remove("Height");
                attributes.insert("Geometry".into(), "GDL mesh".into());
                let size = [x.1 - x.0, y.1 - y.0, bounds.1 - bounds.0];
                attributes.insert("Size".into(), format!("{} × {} × {} mm", mm(size[0]), mm(size[1]), mm(size[2])).into());
                if add(&mut objects, &record, bounds, &|layer| push_morph(layer, body, &m, 0.0), attributes) {
                    stats.objects_scripted += 1;
                    script_faces += body.faces.len();
                    stats.objects.push(ObjectOut { name, size, height_known: true, shape, x, y, z: bounds });
                    continue;
                }
            }
        }
        let prism = Prism { contours: vec![footprint], z };
        let parts = params.filter(|_| shape == ObjectShape::Turned && height.is_some()).and_then(|p| furniture(&name, p, &prism));
        props.insert("Geometry".into(), if parts.is_some() { "Simplified from parameters" } else { "Bounding box" }.into());
        let bodies = parts.as_deref().unwrap_or_else(|| std::slice::from_ref(&prism));
        if add(&mut objects, &record, z, &|layer| bodies.iter().fold(false, |any, body| push_prism(layer, body) | any), props) {
            stats.objects_detailed += usize::from(parts.is_some());
            let range = |k: usize| prism.contours[0].iter().map(|p| p[k]).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
            stats.objects.push(ObjectOut { name, size: [f.size[0], f.size[1], h], height_known: height.is_some(), shape, x: range(0), y: range(1), z });
        } else {
            stats.objects_unreadable += 1;
        }
    }
    stats.objects_skipped = stats.objects_ambiguous + stats.objects_flat + stats.objects_unreadable;

    // §8.11: meshes, their top from the triangulation cache (or the outline), a flat bottom
    stats.meshes_unreadable = records.meshes_too_large;
    for record in &records.meshes {
        let data = &record.data;
        let Some(polygon) = find_polygon(data).filter(|p| p.at >= 115) else {
            stats.meshes_no_polygon += 1;
            continue;
        };
        let p = polygon.at;
        let (reference, thickness) = (f64_at(data, p - 115).unwrap(), f64_at(data, p - 60).unwrap());
        if ![reference, thickness].iter().all(|v| v.is_finite() && v.abs() < 10_000.0) {
            stats.meshes_unreadable += 1;
            continue;
        }
        let e = record.story.and_then(|s| level_of.get(&s)).copied().unwrap_or(0.0);
        let cache = record.cache.and_then(|c| records.mesh_caches.get(&c)).and_then(Option::as_ref);
        let surface = match cache {
            Some(cache) => {
                stats.mesh_bad_triangles += cache.bad_triangles;
                Surface { points: cache.vertices.iter().map(|v| [v[0], v[1], e + reference + v[2]]).collect(), triangles: cache.triangles.clone() }
            }
            None => {
                let Some(heights) = mesh_outline_heights(data, polygon.end, polygon.coords) else {
                    stats.meshes_unreadable += 1;
                    continue;
                };
                // the outline (with holes) triangulated by ear clipping, each point at its height;
                // the points inside the outline are left out
                let points: Vec<[f64; 3]> = polygon.contours.iter().zip(&polygon.indices).flat_map(|(c, numbers)| {
                    c.iter().zip(numbers).map(|(q, &k)| [q[0], q[1], e + reference + heights[k]])
                }).collect();
                let mut flat = Vec::new();
                let mut holes = Vec::new();
                for (k, c) in polygon.contours.iter().enumerate() {
                    if k > 0 {
                        holes.push(flat.len() / 2);
                    }
                    flat.extend(c.iter().flat_map(|q| [q[0] - points[0][0], q[1] - points[0][1]]));
                }
                let triangles = earcutr::earcut(&flat, &holes, 2).unwrap_or_default();
                stats.meshes_without_cache += 1;
                Surface { points, triangles: triangles.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect() }
            }
        };
        let used: Vec<usize> = {
            let mut used: Vec<usize> = surface.triangles.iter().flatten().copied().filter(|&i| i < surface.points.len()).collect();
            used.sort_unstable();
            used.dedup();
            used
        };
        let range = |v: &mut dyn Iterator<Item = f64>| v.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
        let top = range(&mut used.iter().map(|&i| surface.points[i][2]));
        let bottom = e + reference - thickness;
        // a bottom at or above the lowest point of the top: the top only
        let top_only = bottom >= top.0;
        let name = id_ending_at(data, p - 115).map(|(name, _)| name).filter(|n| !n.is_empty()).unwrap_or_else(|| "Mesh".to_string());
        let mut props = serde_json::Map::new();
        props.insert("Name".into(), name.clone().into());
        props.insert("category".into(), "Mesh".into());
        props.insert("Surface".into(), (if cache.is_some() { "from the triangulation cache" } else { "from the outline (no cache)" }).into());
        if top_only {
            props.insert("Body".into(), "top surface only (the bottom is not below it)".into());
        }
        let outer = std::cell::Cell::new(None);
        let z = (if top_only { top.0 } else { bottom }, top.1);
        let drawn = add(&mut terrain, record, z, &|layer| {
            outer.set(push_terrain(layer, &surface, bottom, top_only));
            outer.get().is_some()
        }, props);
        if drawn {
            stats.meshes_top_only += usize::from(top_only);
            let (x, y) = (range(&mut used.iter().map(|&i| surface.points[i][0])), range(&mut used.iter().map(|&i| surface.points[i][1])));
            let (vertices, triangles, outer_edges) = (used.len(), surface.triangles.len(), outer.get().unwrap_or(0));
            stats.meshes.push(MeshOut { name, cached: cache.is_some(), vertices, triangles, outer_edges, reference, thickness, x, y, top, bottom });
        } else {
            stats.meshes_unreadable += 1;
        }
    }
    stats.meshes_skipped = stats.meshes_no_polygon + stats.meshes_unreadable;

    // §8.12: zones, prisms of their polygon from their bottom to their (linked) top
    let mut rooms = Vec::new();
    stats.zones_unreadable = records.zones_too_large;
    for record in &records.zones {
        let data = &record.data;
        let Some(polygon) = find_polygon(data).filter(|p| p.at >= 100) else {
            stats.zones_no_polygon += 1;
            continue;
        };
        let q = polygon.at - 63;
        let Some((number, i)) = id_ending_at(data, q) else {
            stats.zones_no_number += 1;
            continue;
        };
        let name = id_ending_at(data, i.saturating_sub(2)).map(|(name, _)| name.trim_end().to_string()).unwrap_or_default();
        let [bottom_offset, height, floor] = [0, 8, 16].map(|k| f64_at(data, q + k).unwrap_or(f64::NAN));
        if ![bottom_offset, height, floor].iter().all(|v| v.is_finite() && v.abs() < 1000.0) {
            stats.zones_unreadable += 1;
            continue;
        }
        let e = record.story.and_then(|s| level_of.get(&s)).copied().unwrap_or(0.0);
        let bottom = e + bottom_offset;
        // the top linked to a story: its level plus T; else the floor layer and the height
        let linked = record
            .top_link
            .and_then(|link| records.top_links.get(&link))
            .and_then(|targets| targets.iter().find_map(|t| Some((t, *level_of.get(t)?))));
        let top_offset = data.len().checked_sub(33).and_then(|at| f64_at(data, at)).filter(|t| t.is_finite() && t.abs() < 1000.0);
        let top = match (linked, top_offset) {
            (Some((_, level)), Some(t)) => level + t,
            _ if height <= 0.0 => {
                stats.zones_no_height += 1;
                continue;
            }
            _ => bottom + floor + height,
        };
        if top.is_nan() || top <= bottom {
            stats.zones_no_height += 1;
            continue;
        }
        let area = polygon.contours.iter().enumerate().map(|(k, c)| if k == 0 { area(c).abs() } else { -area(c).abs() }).sum::<f64>();
        let mut props = serde_json::Map::new();
        props.insert("Name".into(), (if name.is_empty() { number.clone() } else { format!("{number} {name}") }).into());
        props.insert("category".into(), "Zone".into());
        props.insert("Number".into(), number.clone().into());
        props.insert("Zone name".into(), name.clone().into());
        props.insert("Area".into(), format!("{area:.2} m² (computed)").into());
        let link = match linked.filter(|_| top_offset.is_some()) {
            Some((story, _)) => format!("linked to {}", names.get(story).map_or("the story above the top story", String::as_str)),
            None => "not linked".to_string(),
        };
        props.insert("Top".into(), link.into());
        let prism = Prism { contours: polygon.contours.clone(), z: (bottom, top) };
        if add(&mut zones, record, (bottom, top), &|layer| push_prism(layer, &prism), props) {
            let range = |k: usize| polygon.contours[0].iter().map(|p| p[k]).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
            let linked = linked.is_some() && top_offset.is_some();
            rooms.push(crate::model::Room {
                number: number.clone(),
                name: name.clone(),
                level: record.story.and_then(|story| names.get(&story).cloned()),
                extra: vec![
                    ("Area".into(), format!("{area:.2} m² (computed)")),
                    ("Height".into(), crate::document::millimetres_text(top - bottom, 0)),
                ],
            });
            stats.zones.push(ZoneOut { number, name, linked, holes: polygon.contours.len() - 1, z: (bottom, top), x: range(0), y: range(1), area });
        } else {
            stats.zones_unreadable += 1;
        }
    }
    stats.zones_skipped = stats.zones_no_polygon + stats.zones_no_number + stats.zones_unreadable + stats.zones_no_height;
    zones.colors = Some(vec![[148, 189, 230, 90]; zones.vertex_count()]);

    // §8.16.3: morphs, their body placed by their matrix; a body may serve several morphs
    stats.morphs_no_body = records.morphs_too_large;
    for record in &records.morphs {
        let Some(body) = record.cache.and_then(|b| records.bodies.get(&b)).and_then(Option::as_ref) else {
            stats.morphs_no_body += 1;
            continue;
        };
        let Some((name, m)) = morph_fields(&record.data) else {
            stats.morphs_no_matrix += 1;
            continue;
        };
        let e = record.story.and_then(|s| level_of.get(&s)).copied().unwrap_or(0.0);
        let world = |v: &[f64; 3]| [m[0] * v[0] + m[1] * v[1] + m[2] * v[2] + m[3], m[4] * v[0] + m[5] * v[1] + m[6] * v[2] + m[7], m[8] * v[0] + m[9] * v[1] + m[10] * v[2] + m[11] + e];
        let [x, y, z] = ranges(body.faces.iter().flatten().flatten().map(|&i| world(&body.vertices[i])));
        let mut props = serde_json::Map::new();
        props.insert("Name".into(), (if name.is_empty() { "Morph".to_string() } else { name.clone() }).into());
        props.insert("category".into(), "Morph".into());
        props.insert("Faces".into(), body.faces.len().to_string().into());
        if body.open {
            props.insert("Body".into(), "open (an edge with one face)".into());
        }
        if add(&mut morphs, record, z, &|layer| push_morph(layer, body, &m, e), props) {
            stats.morphs_open += usize::from(body.open);
            stats.morphs.push(MorphOut { name, faces: body.faces.len(), open: body.open, x, y, z });
        } else {
            stats.morphs_no_body += 1;
        }
    }
    stats.morphs_skipped = stats.morphs_no_body + stats.morphs_no_matrix;

    // §8.14: stairs, a block per tread from the scheme, at the heights of the walking order
    stats.stairs_fields = records.stairs_too_large;
    for record in &records.stairs {
        let Some(f) = stair_fields(&record.data) else {
            stats.stairs_fields += 1;
            continue;
        };
        let scheme = record.cache.and_then(|c| records.schemes.get(&c)).and_then(Option::as_ref).filter(|s| s.risers.len() == f.risers);
        let Some(scheme) = scheme else {
            stats.stairs_scheme += 1;
            continue;
        };
        // does the walking order start (f) and end (g') with a riser?
        let nt = scheme.treads.len();
        let centroid = |k: usize| {
            let c = &scheme.treads[k][0];
            [c.iter().map(|p| p[0]).sum::<f64>() / c.len() as f64, c.iter().map(|p| p[1]).sum::<f64>() / c.len() as f64]
        };
        let s = |j: usize, a: usize, b: usize| {
            let r = scheme.risers[j - 1];
            let (m, ca, cb) = ([(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0], centroid(a), centroid(b));
            let d = [cb[0] - ca[0], cb[1] - ca[1]];
            ((m[0] - ca[0]) * d[0] + (m[1] - ca[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1])
        };
        let starts = nt == 1 || s(1, 0, 1) < 0.0;
        let ends = nt >= 2 && s(f.risers, nt - 2, nt - 1) > 1.0;
        if f.risers != nt - 1 + usize::from(starts) + usize::from(ends) {
            stats.stairs_sequence += 1;
            continue;
        }
        let e = record.story.and_then(|s| level_of.get(&s)).copied().unwrap_or(0.0);
        let bottom = e + f.bottom_offset;
        let m = f.m;
        let place = |p: &[f64; 2]| [f.origin[0] + p[0] * m[0] + p[1] * m[3], f.origin[1] + p[0] * m[1] + p[1] * m[4]];
        let mut blocks = Vec::with_capacity(nt);
        for (i, tread) in scheme.treads.iter().enumerate() {
            let top = bottom + (i + usize::from(starts)) as f64 * f.riser;
            if i == 0 && !starts {
                // a tread on the floor the stair starts from
                stats.stairs_floor_treads += 1;
                continue;
            }
            blocks.push(Prism { contours: tread.iter().map(|c| c.iter().map(place).collect()).collect(), z: (top - f.riser, top) });
        }
        let mut props = serde_json::Map::new();
        props.insert("Name".into(), (if f.id.is_empty() { "Stair" } else { &f.id }).into());
        props.insert("category".into(), "Stair".into());
        props.insert("Risers".into(), format!("{} × {:.1} mm", f.risers, f.riser * 1000.0).into());
        props.insert("Going".into(), crate::document::millimetres_text(f.going, 1).into());
        let top = bottom + f.height;
        if add(&mut stairs, record, (bottom, top), &|layer| blocks.iter().fold(false, |any, b| push_prism(layer, b) | any), props) {
            let [x, y, _] = ranges(scheme.treads.iter().flat_map(|t| t[0].iter()).map(|p| {
                let q = place(p);
                [q[0], q[1], 0.0]
            }));
            let first = bottom + usize::from(starts) as f64 * f.riser;
            let tread_z = (first, bottom + (nt - 1 + usize::from(starts)) as f64 * f.riser);
            let mirrored = m[0] * m[4] - m[1] * m[3] < 0.0;
            let (risers, riser, going) = (f.risers, f.riser, f.going);
            stats.stairs.push(StairOut { name: f.id, risers, riser, going, z: (bottom, top), starts_with_riser: starts, treads: nt, tread_z, mirrored, x, y });
        } else {
            stats.stairs_fields += 1;
        }
    }
    stats.stairs_skipped = stats.stairs_fields + stats.stairs_scheme + stats.stairs_sequence;

    // §8.15: railings, per segment a band, a rail on top and posts, from the segment caches
    for record in &records.railings {
        let lines: Vec<SegmentLines> = record
            .openings
            .iter()
            .filter_map(|segment| {
                let lines = records.railing_segments.get(segment).copied().flatten().and_then(|c| records.segment_caches.get(&c).copied().flatten());
                if lines.is_none() {
                    stats.railing_bad_segments += 1;
                }
                lines
            })
            .collect();
        let name = id_strings(&record.data).map(|(id, _)| id).find(|id| !id.is_empty()).unwrap_or_else(|| "Railing".to_string());
        let bbox = record.cache.and_then(|c| records.railing_boxes.get(&c).copied().flatten());
        if lines.is_empty() && bbox.is_none() {
            stats.railings_skipped += 1;
            continue;
        }
        let height = lines.first().map(|l| l.upper[0][2] - l.lower[0][2]);
        let mut props = serde_json::Map::new();
        props.insert("Name".into(), name.clone().into());
        props.insert("category".into(), "Railing".into());
        if let Some(h) = height {
            props.insert("Height".into(), crate::document::millimetres_text(h, 0).into());
        } else {
            props.insert("Body".into(), "its bounding box (no segment that reads)".into());
        }
        let points = || lines.iter().flat_map(|l| [l.lower[0], l.lower[1], l.upper[0], l.upper[1]]);
        let [x, y, z] = match bbox.filter(|_| lines.is_empty()) {
            Some(b) => [(b[0], b[2]), (b[1], b[3]), (b[4], b[5])],
            None => ranges(points()),
        };
        let draw = |layer: &mut Layer| -> bool {
            let colour = |layer: &mut Layer, from: usize, alpha: u8| {
                let new = layer.positions.len() / 3 - from;
                layer.colors.get_or_insert_with(Vec::new).extend(std::iter::repeat_n([153, 158, 168, alpha], new));
            };
            let mut any = false;
            if lines.is_empty() {
                let [x0, y0, x1, y1, z0, z1] = bbox.unwrap();
                let from = layer.positions.len() / 3;
                any |= push_prism(layer, &Prism { contours: vec![vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]], z: (z0, z1) });
                colour(layer, from, 110);
                return any;
            }
            let mut posts: Vec<[f64; 3]> = Vec::new();
            for (k, l) in lines.iter().enumerate() {
                let h = l.upper[0][2] - l.lower[0][2];
                // the band, 0.02 thick, half transparent; the rail on top, 0.05 × 0.05
                let from = layer.positions.len() / 3;
                any |= push_along(layer, l.lower[0], l.lower[1], 0.01, (0.0, h));
                colour(layer, from, 110);
                let from = layer.positions.len() / 3;
                any |= push_along(layer, l.upper[0], l.upper[1], 0.025, (-0.025, 0.025));
                colour(layer, from, 255);
                // posts at each segment's start and at the end of the last one, once per point
                let mut ends = vec![l.lower[0]];
                if k + 1 == lines.len() {
                    ends.push(l.lower[1]);
                }
                for p in ends {
                    if posts.iter().any(|q| (0..3).all(|c| (q[c] - p[c]).abs() < 1e-6)) {
                        continue;
                    }
                    posts.push(p);
                    let square = vec![vec![[p[0] - 0.025, p[1] - 0.025], [p[0] + 0.025, p[1] - 0.025], [p[0] + 0.025, p[1] + 0.025], [p[0] - 0.025, p[1] + 0.025]]];
                    let from = layer.positions.len() / 3;
                    any |= push_prism(layer, &Prism { contours: square, z: (p[2], p[2] + h) });
                    colour(layer, from, 255);
                }
            }
            any
        };
        if add(&mut railings, record, z, &draw, props) {
            let length = lines.iter().map(|l| (l.lower[1][0] - l.lower[0][0]).hypot(l.lower[1][1] - l.lower[0][1])).sum();
            stats.railings_boxed += usize::from(lines.is_empty());
            let (segments, boxed) = (lines.len(), lines.is_empty());
            stats.railings.push(RailingOut { guid: hex(&record.guid), name, segments, length, height: height.unwrap_or(z.1 - z.0), boxed, x, y, z });
        } else {
            stats.railings_skipped += 1;
        }
    }

    let elements =
        stats.walls
            + stats.slabs
            + stats.columns.len()
            + stats.beams.len()
            + stats.roofs.len()
            + stats.objects.len()
            + stats.meshes.len()
            + stats.zones.len()
            + stats.morphs.len()
            + stats.stairs.len()
            + stats.railings.len();
    if elements == 0 {
        // §10: Archicad 17 to 23 share the container but not the records
        return Err(format!(
            "Archicad: no walls, slabs, columns, beams, roofs, library objects, meshes or zones found ({} walls, {} slabs, {} \
             columns, {} beams, {} roofs, {} objects, {} meshes and {} zones skipped). This reader supports Archicad 24 to 29; \
             projects from Archicad 17 to 23 are not supported yet.",
            stats.walls_skipped,
            stats.slabs_skipped,
            stats.columns_skipped,
            stats.beams_skipped,
            stats.roofs_skipped,
            stats.objects_skipped,
            stats.meshes_skipped,
            stats.zones_skipped
        ));
    }

    let mut info = vec![
        ("Archicad walls".into(), format!("{} read, {} skipped", stats.walls, stats.walls_skipped)),
        ("Archicad slabs".into(), format!("{} read, {} skipped", stats.slabs, stats.slabs_skipped)),
        (
            "Archicad wall heights".into(),
            format!(
                "{} stored in the file; tops of {} linked to a story, {} not linked",
                stats.walls_stored_heights, stats.walls_linked, stats.walls_unlinked
            ),
        ),
        ("Archicad columns".into(), skipped_text(stats.columns.len(), stats.columns_skipped, stats.columns_profile, stats.columns_no_section)),
        ("Archicad beams".into(), skipped_text(stats.beams.len(), stats.beams_skipped, stats.beams_profile, stats.beams_no_section)),
        (
            "Archicad profile sections".into(),
            format!(
                "{} beams and {} columns drawn from their profile, {} of them as its bounding box{}",
                stats.profiles.iter().filter(|p| p.beam).count(),
                stats.profiles.iter().filter(|p| !p.beam).count(),
                stats.profile_blocks,
                if stats.profile_odd_flags > 0 { format!("; {} mirror flags neither 0 nor 1", stats.profile_odd_flags) } else { String::new() }
            ),
        ),
        ("Archicad roofs".into(), roof_text(&stats)),
        ("Archicad openings".into(), opening_text(&stats)),
        ("Archicad library objects".into(), object_text(&stats)),
        ("Archicad meshes".into(), mesh_text(&stats)),
        ("Archicad stairs".into(), {
            let mut text = reasons(stats.stairs.len(), stats.stairs_skipped, &[
                (stats.stairs_fields, "whose fields do not read"),
                (stats.stairs_scheme, "without a scheme that reads"),
                (stats.stairs_sequence, "whose risers and treads do not add up"),
            ]);
            if stats.stairs_floor_treads > 0 {
                text += &format!("; {} treads on the floor left out", stats.stairs_floor_treads);
            }
            text
        }),
        ("Archicad railings".into(), {
            let mut text = reasons(stats.railings.len(), stats.railings_skipped, &[]);
            for (n, what) in [(stats.railings_boxed, "drawn as their bounding box"), (stats.railing_bad_segments, "segments that do not read")] {
                if n > 0 {
                    text += &format!("; {n} {what}");
                }
            }
            text
        }),
        ("Archicad morphs".into(), {
            let mut text = reasons(stats.morphs.len(), stats.morphs_skipped, &[
                (stats.morphs_no_body, "without a body that reads"),
                (stats.morphs_no_matrix, "without a placement"),
            ]);
            if stats.morphs_open > 0 {
                text += &format!("; {} open", stats.morphs_open);
            }
            text
        }),
        ("Archicad zones".into(), reasons(stats.zones.len(), stats.zones_skipped, &[
            (stats.zones_no_polygon, "without a polygon"),
            (stats.zones_no_number, "without a number"),
            (stats.zones_unreadable, "whose fields do not read"),
            (stats.zones_no_height, "without a height"),
        ])),
        (
            "Archicad elements not read yet".into(),
            "Window and door frames, glass and leaves, unsupported library scripts (simplified or boxed), morph materials, curved roofs and \
             shells, and zones cut by roofs"
                .into(),
        ),
    ];
    if records.damaged > 0 {
        info.push(("Archicad damaged blocks".into(), records.damaged.to_string()));
    }
    let project = ProjectData {
        info,
        rooms,
        sheets: layout_sheets(&records),
        levels: stories.iter().map(|(g, _, z)| (names[*g].clone(), *z as f32)).collect(),
        ..ProjectData::default()
    };
    let layers = [walls, slabs, columns, beams, roofs, openings, objects, terrain, zones, morphs, stairs, railings].into_iter().filter(|l| !l.indices.is_empty()).collect();
    Ok((Loaded { structural: Vec::new(), origin: None, layers, views: Vec::new(), project }, stats))
}

/// "8 drawn as boxes (1 with an unknown height), 1 skipped (1 two-dimensional)".
/// "4 read, 1 skipped (1 without a number)".
fn reasons(read: usize, skipped: usize, why: &[(usize, &str)]) -> String {
    let mut out = format!("{read} read, {skipped} skipped");
    let why: Vec<String> = why.iter().filter(|(n, _)| *n > 0).map(|(n, what)| format!("{n} {what}")).collect();
    if !why.is_empty() {
        out += &format!(" ({})", why.join(", "));
    }
    out
}

/// "1 read, 0 skipped; 1 from its outline, without cache".
fn mesh_text(stats: &Stats) -> String {
    let mut out = reasons(stats.meshes.len(), stats.meshes_skipped, &[
        (stats.meshes_no_polygon, "without a polygon"),
        (stats.meshes_unreadable, "whose fields do not read"),
    ]);
    for (n, what) in [
        (stats.meshes_without_cache, "from its outline, without cache"),
        (stats.meshes_top_only, "as a top surface only"),
        (stats.mesh_bad_triangles, "cache triangles left out"),
    ] {
        if n > 0 {
            out += &format!("; {n} {what}");
        }
    }
    out
}

fn object_text(stats: &Stats) -> String {
    let unknown = stats.objects.iter().filter(|o| !o.height_known).count();
    let mut out = format!("{} drawn as boxes ({unknown} with an unknown height), {} skipped", stats.objects.len() - stats.objects_detailed - stats.objects_scripted, stats.objects_skipped);
    if stats.objects_detailed > 0 {
        out.insert_str(0, &format!("{} simplified from parameters, ", stats.objects_detailed));
    }
    if stats.objects_scripted > 0 {
        out.insert_str(0, &format!("{} from GDL meshes, ", stats.objects_scripted));
    }
    let why: Vec<String> = [
        (stats.objects_ambiguous, "without a single place for their fields"),
        (stats.objects_flat, "two-dimensional"),
        (stats.objects_unreadable, "whose fields do not read"),
    ]
    .iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, what)| format!("{n} {what}"))
    .collect();
    if !why.is_empty() {
        out += &format!(" ({})", why.join(", "));
    }
    out
}

/// "6 doors and 8 windows cut, 1 skipped (1 whose fields do not read)".
fn opening_text(stats: &Stats) -> String {
    let doors = stats.openings.iter().filter(|o| o.door).count();
    let mut out = format!("{doors} doors and {} windows cut, {} skipped", stats.openings.len() - doors, stats.openings_skipped);
    let why: Vec<String> = [
        (stats.openings_missing, "without a record"),
        (stats.openings_unreadable, "whose fields do not read"),
        (stats.openings_wall_skipped, "in a wall that is not drawn"),
        (stats.openings_too_many, "past the first 1000 of one wall"),
    ]
    .iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, what)| format!("{n} {what}"))
    .collect();
    if !why.is_empty() {
        out += &format!(" ({})", why.join(", "));
    }
    out
}

/// "2 read, 1 skipped (1 without a polygon)".
fn roof_text(stats: &Stats) -> String {
    let mut out = format!("{} read, {} skipped", stats.roofs.len(), stats.roofs_skipped);
    let why: Vec<String> = [
        (stats.roofs_no_polygon, "without a polygon"),
        (stats.roofs_unreadable, "with fields that do not read"),
        (stats.roofs_zero_thickness, "with thickness 0 (helper bodies)"),
    ]
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, what)| format!("{n} {what}"))
        .collect();
    if !why.is_empty() {
        out += &format!(" ({})", why.join(", "));
    }
    out
}

/// "4 read, 2 skipped (1 with a profile section, 1 without a section)".
fn skipped_text(read: usize, skipped: usize, profile: usize, no_section: usize) -> String {
    let mut out = format!("{read} read, {skipped} skipped");
    let why: Vec<String> = [(profile, "with a profile section"), (no_section, "without a section")]
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, what)| format!("{n} {what}"))
        .collect();
    if !why.is_empty() {
        out += &format!(" ({})", why.join(", "));
    }
    out
}

/// The signed area of a contour (positive: counter-clockwise).
fn area(c: &[[f64; 2]]) -> f64 {
    (0..c.len()).map(|i| {
        let (a, b) = (c[i], c[(i + 1) % c.len()]);
        a[0] * b[1] - b[0] * a[1]
    }).sum::<f64>() / 2.0
}

/// Adds a prism to the layer: the footprint (outer contour minus holes) as bottom and top, and a
/// side face per edge, flat shaded. False when nothing could be drawn.
fn push_prism(layer: &mut Layer, prism: &Prism) -> bool {
    let (z0, z1) = (prism.z.0.min(prism.z.1), prism.z.0.max(prism.z.1));
    push_solid(layer, &prism.contours, &|_| z0, &|_| z1)
}

/// Adds a body to the layer: the footprint (outer contour minus holes) with vertical sides, its
/// underside and top at the heights `bottom` and `top` give for each corner (planes, for a
/// sloped roof), flat shaded. False when nothing could be drawn or the top is not above the
/// underside everywhere.
fn push_solid(layer: &mut Layer, footprint: &[Vec<[f64; 2]>], bottom: &dyn Fn([f64; 2]) -> f64, top: &dyn Fn([f64; 2]) -> f64) -> bool {
    let Some(contours) = clean_contours(footprint) else { return false };
    // caps, triangulated near the first point for precision
    let origin = contours[0][0];
    let mut flat = Vec::new();
    let mut holes = Vec::new();
    for (k, c) in contours.iter().enumerate() {
        if k > 0 {
            holes.push(flat.len() / 2);
        }
        flat.extend(c.iter().flat_map(|p| [p[0] - origin[0], p[1] - origin[1]]));
    }
    let Ok(triangles) = earcutr::earcut(&flat, &holes, 2) else { return false };
    if triangles.is_empty() {
        return false;
    }
    let points: Vec<[f64; 2]> = contours.iter().flatten().copied().collect();
    let (z0, z1): (Vec<f64>, Vec<f64>) = points.iter().map(|&p| (bottom(p), top(p))).unzip();
    if z0.iter().zip(&z1).any(|(a, b)| !a.is_finite() || !b.is_finite() || b - a <= 1e-6) {
        return false;
    }
    let vertex = |layer: &mut Layer, p: [f64; 2], z: f64, n: [f32; 3]| {
        layer.positions.extend([p[0] as f32, p[1] as f32, z as f32]);
        layer.normals.extend(n);
        (layer.positions.len() / 3 - 1) as u32
    };
    // the normal of a cap triangle, pointing up (`sign` 1) or down (-1)
    let normal = |a: [f64; 3], b: [f64; 3], c: [f64; 3], sign: f64| {
        let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if length > 1e-15 { n.map(|v| (sign * v / length) as f32) } else { [0.0, 0.0, sign as f32] }
    };
    for t in triangles.chunks_exact(3) {
        let (a, b, c) = (t[0], t[1], t[2]);
        let (pa, pb, pc) = (points[a], points[b], points[c]);
        let ccw = (pb[0] - pa[0]) * (pc[1] - pa[1]) - (pb[1] - pa[1]) * (pc[0] - pa[0]) > 0.0;
        // top counter-clockwise from above, bottom clockwise
        let (a, b) = if ccw { (a, b) } else { (b, a) };
        let at = |i: usize, z: &[f64]| [points[i][0], points[i][1], z[i]];
        let n = normal(at(a, &z1), at(b, &z1), at(c, &z1), 1.0);
        let top = [a, b, c].map(|i| vertex(layer, points[i], z1[i], n));
        layer.indices.extend(top);
        let n = normal(at(a, &z0), at(b, &z0), at(c, &z0), -1.0);
        let bottom = [a, c, b].map(|i| vertex(layer, points[i], z0[i], n));
        layer.indices.extend(bottom);
    }
    let mut start = 0;
    for c in &contours {
        for i in 0..c.len() {
            let (k, l) = (start + i, start + (i + 1) % c.len());
            let (p, q) = (points[k], points[l]);
            let length = (q[0] - p[0]).hypot(q[1] - p[1]);
            // outwards: right of the edge (outer counter-clockwise, holes clockwise)
            let n = [((q[1] - p[1]) / length) as f32, (-(q[0] - p[0]) / length) as f32, 0.0];
            let quad = [(p, z0[k]), (q, z0[l]), (q, z1[l]), (p, z1[k])].map(|(p, z)| vertex(layer, p, z, n));
            layer.indices.extend([quad[0], quad[1], quad[2], quad[0], quad[2], quad[3]]);
        }
        start += c.len();
    }
    true
}

#[cfg(test)]
pub(super) mod tests;
