//! A colour scheme of a floor plan: its rooms (or areas) filled in a colour per value of one of
//! their parameters, with the legend that says which colour is which value. The footprint of a
//! room is where the plan's cut goes through its body; the colours come in the order of the
//! values, so a drawing keeps them whatever else it shows.

use super::{cut_at, Shown};
use crate::document::{Align, Fill, Note, NOTE_HEIGHT};
use crate::model::Model;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

/// What a scheme colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Of {
    /// The spaces of the model (IfcSpace).
    Rooms,
    /// The areas of the model: its spatial zones (IfcSpatialZone, IfcExternalSpatialElement),
    /// the regions a plan of gross, rentable or other areas draws.
    Areas,
}

impl Of {
    fn key(self) -> &'static str {
        match self {
            Of::Rooms => "rooms",
            Of::Areas => "areas",
        }
    }

    /// Whether `class` is what this colours.
    fn is(self, class: &str) -> bool {
        let class = class.trim();
        let any = |names: &[&str]| names.iter().any(|n| class.eq_ignore_ascii_case(n));
        match self {
            Of::Rooms => any(&["IfcSpace"]),
            Of::Areas => any(&["IfcSpatialZone", "IfcExternalSpatialElement"]),
        }
    }

    /// The word in the name of a layer that holds only such elements.
    fn layer_word(self) -> &'static str {
        match self {
            Of::Rooms => "ifcspace",
            Of::Areas => "ifcspatialzone",
        }
    }
}

/// A scheme: what it colours and the parameter it colours by (its name, as the properties of the
/// elements have it, in any case).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scheme {
    pub of: Of,
    pub by: String,
    /// The colours picked by hand, by value; every other value has the next of the usual ones.
    pub colours: BTreeMap<String, [u8; 3]>,
}

/// Where a view keeps its scheme among its presentation values.
const KEY: &str = "colourScheme";

impl Scheme {
    /// A scheme in the usual colours.
    pub fn new(of: Of, by: &str) -> Scheme {
        Scheme { of, by: by.to_string(), colours: BTreeMap::new() }
    }

    /// The scheme a view's presentation values say.
    pub fn read(presentation: &Value) -> Option<Scheme> {
        let v = presentation.get(KEY)?;
        let by = v.get("by")?.as_str()?.trim();
        let of = if v.get("of").and_then(Value::as_str) == Some("areas") { Of::Areas } else { Of::Rooms };
        let colours = v.get("colours").and_then(|c| serde_json::from_value(c.clone()).ok()).unwrap_or_default();
        (!by.is_empty()).then(|| Scheme { of, by: by.to_string(), colours })
    }

    /// Sets a view's scheme among its presentation values, or takes it away.
    pub fn write(scheme: Option<&Scheme>, presentation: &mut Value) {
        if !presentation.is_object() {
            if scheme.is_none() {
                return;
            }
            *presentation = json!({});
        }
        match scheme {
            Some(s) => {
                presentation[KEY] = json!({"of": s.of.key(), "by": s.by});
                if !s.colours.is_empty() {
                    presentation[KEY]["colours"] = json!(s.colours);
                }
            }
            None => {
                presentation.as_object_mut().map(|o| o.remove(KEY));
            }
        }
    }
}

/// One line of the legend: a value, its colour, and what carries it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The value; empty where an element says none.
    pub value: String,
    pub color: [u8; 3],
    /// Their floor area together (square metres).
    pub area: f64,
    pub count: usize,
}

/// What a scheme gives a plan: a fill per element, and the legend's rows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Coloured {
    pub fills: Vec<Fill>,
    pub rows: Vec<Row>,
}

/// Colours that go with ink on white and with each other, taken in turn by value.
const PALETTE: [[u8; 3]; 12] = [
    [244, 177, 131], [169, 208, 142], [155, 194, 230], [255, 217, 102], [200, 162, 200], [142, 214, 214],
    [240, 150, 150], [196, 215, 155], [180, 180, 220], [230, 190, 140], [160, 200, 180], [220, 160, 190],
];

type Props = serde_json::Map<String, Value>;

/// The IFC class an element says it is, from its properties.
fn class_of(props: &Props) -> Option<&str> {
    ["IfcType", "Class", "class"].iter().find_map(|k| props.get(*k)?.as_str())
}

/// The value of a parameter, whichever case, bare or after a set's name (`Pset::Department`).
fn value_of(props: &Props, by: &str) -> String {
    let by = by.to_lowercase();
    let hit = props.iter().find(|(k, _)| {
        let k = k.to_lowercase();
        k == by || k.ends_with(&format!("::{by}")) || k.ends_with(&format!(".{by}"))
    });
    hit.map(|(_, v)| crate::model::value_text(v)).unwrap_or_default().trim().to_string()
}

/// The elements `of` names in the model, each with its layer and properties: those whose class
/// says so, and the elements of a layer named for the class where they say none.
fn elements_of(model: &Model, of: Of) -> Vec<(usize, u64, Props)> {
    let mut out = Vec::new();
    for (i, layer) in model.layers.iter().enumerate().filter(|(_, l)| !l.points) {
        let by_name = layer.name.to_lowercase().contains(of.layer_word());
        for &(id, _, _) in &layer.elements {
            let props: Props = model.props.get(&id).and_then(|j| serde_json::from_str(j).ok()).unwrap_or_default();
            if class_of(&props).map_or(by_name, |c| of.is(c)) {
                out.push((i, id, props));
            }
        }
    }
    out
}

/// The parameters the elements `of` names have, in alphabetical order: what a scheme can colour
/// by.
pub fn keys(model: &Model, of: Of) -> Vec<String> {
    let mut all: Vec<String> = elements_of(model, of).into_iter().flat_map(|(_, _, p)| p.into_iter().map(|(k, _)| k)).collect();
    // what says what they are, or is made for the app, is no parameter to colour by
    all.retain(|k| !["IfcType", "Class", "class", "GlobalId", "level", "Perimeter", "Height", "Volume"].contains(&k.as_str()) && !k.starts_with("o3v::"));
    all.sort_by_key(|k| k.to_lowercase());
    all.dedup();
    all
}

/// The area a face's outlines hold (square metres): an outline inside another is a hole.
fn area(loops: &[Vec<[f32; 2]>]) -> f64 {
    let size = |l: &Vec<[f32; 2]>| {
        (0..l.len())
            .map(|k| {
                let (a, b) = (l[k], l[(k + 1) % l.len()]);
                f64::from(a[0]) * f64::from(b[1]) - f64::from(b[0]) * f64::from(a[1])
            })
            .sum::<f64>()
            .abs()
            / 2.0
    };
    loops
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let depth = loops.iter().enumerate().filter(|(j, o)| *j != i && size(o) > size(l) && bim_core::predicates::even_odd(o.as_slice(), l[0])).count();
            if depth % 2 == 0 { size(l) } else { -size(l) }
        })
        .sum()
}

/// The elements a scheme colours, filled where the plane at height `z` goes through them, each in
/// the colour of its value; the values in order, one colour each.
pub fn colour(model: &Model, scheme: &Scheme, z: f32) -> Coloured {
    let elements = elements_of(model, scheme.of);
    let ids: HashSet<u64> = elements.iter().map(|(_, id, _)| *id).collect();
    // only the layers that hold them are cut
    let on: HashSet<usize> = elements.iter().map(|(i, _, _)| *i).collect();
    let layers: Vec<bool> = (0..model.layers.len()).map(|i| on.contains(&i)).collect();
    let faces = cut_at(model, Shown::layers(&layers), z).fills;
    let value_of_id: BTreeMap<u64, String> = elements.iter().map(|(_, id, props)| (*id, value_of(props, &scheme.by))).collect();
    let mut values: Vec<String> = value_of_id.values().cloned().collect();
    values.sort_by_key(|v| (v.is_empty(), v.to_lowercase()));
    values.dedup();
    let color_of = |value: &str| scheme.colours.get(value).copied().unwrap_or(PALETTE[values.iter().position(|v| v == value).unwrap_or(0) % PALETTE.len()]);
    let mut rows: Vec<Row> = values.iter().map(|v| Row { value: v.clone(), color: color_of(v), area: 0.0, count: 0 }).collect();
    let mut fills: Vec<(f64, Fill)> = Vec::new();
    for face in faces {
        let Some(id) = face.element.filter(|id| ids.contains(id)) else { continue };
        let value = &value_of_id[&id];
        let size = area(&face.loops);
        if let Some(row) = rows.iter_mut().find(|r| &r.value == value) {
            row.area += size;
            row.count += 1;
        }
        let loops = face.loops.iter().map(|l| l.iter().map(|p| [f64::from(p[0]), f64::from(p[1])]).collect()).collect();
        fills.push((size, Fill { loops, color: color_of(value) }));
    }
    // an area lies in a larger one (the rentable in the gross): the larger is filled first, or it
    // would cover the other
    fills.sort_by(|a, b| b.0.total_cmp(&a.0));
    let fills = fills.into_iter().map(|(_, fill)| fill).collect();
    // a value no element has at this height is no row
    rows.retain(|r| r.count > 0);
    Coloured { fills, rows }
}

/// The legend of a scheme, its upper left corner at `at` (plan metres) on a drawing at 1 :
/// `scale`: a title, then a swatch and a line per row.
pub fn legend(scheme: &Scheme, rows: &[Row], at: [f64; 2], scale: f64) -> (Vec<Fill>, Vec<Note>) {
    let line = scale * NOTE_HEIGHT * 2.2;
    let side = scale * NOTE_HEIGHT * 1.6;
    let note = |text: String, x: f64, y: f64, size: f64| Note { at: [x, y], text, size, align: Align::Left, angle: 0.0, face: Default::default(), level: false, ty: None, rule: None };
    let mut fills = Vec::new();
    let mut notes = vec![note(scheme.by.clone(), at[0], at[1] - line * 0.8, NOTE_HEIGHT * 1.2)];
    for (k, row) in rows.iter().enumerate() {
        let top = at[1] - line * (k as f64 + 1.5);
        let (x0, y0) = (at[0], top - side);
        fills.push(Fill { loops: vec![vec![[x0, y0], [x0 + side, y0], [x0 + side, y0 + side], [x0, y0 + side]]], color: row.color });
        let value = if row.value.is_empty() { "-".to_string() } else { row.value.clone() };
        notes.push(note(format!("{value}  ({:.1} m²)", row.area), x0 + side * 1.5, y0 + side * 0.15, NOTE_HEIGHT));
    }
    (fills, notes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Layer;
    use std::path::PathBuf;

    /// Boxes `(id, lo, hi, name)` as the elements of one layer, each with its name as property.
    fn layer(name: &str, class: &str, boxes: &[(u64, [f32; 3], [f32; 3], &str)]) -> Layer {
        let mut layer = Layer { name: name.into(), ..Layer::default() };
        for &(id, [x0, y0, z0], [x1, y1, z1], label) in boxes {
            let base = (layer.positions.len() / 3) as u32;
            for z in [z0, z1] {
                for (x, y) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
                    layer.positions.extend([x, y, z]);
                }
            }
            let first = layer.indices.len() as u32;
            for t in [[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7]] {
                layer.indices.extend(t.map(|i| base + i));
            }
            layer.elements.push((id, first, 36));
            layer.props.push((id, json!({"IfcType": class, "Name": label, "Department": if label == "Hall" { "Common" } else { "Care" }}).to_string()));
        }
        layer
    }

    fn plan_model() -> Model {
        let rooms = layer("Spaces: Level 0", "IfcSpace", &[(1, [0.0, 0.0, 0.0], [4.0, 3.0, 2.6], "Kitchen"), (2, [4.0, 0.0, 0.0], [6.0, 3.0, 2.6], "Hall"), (3, [0.0, 3.0, 0.0], [4.0, 5.0, 2.6], "Kitchen")]);
        let wall = layer("IfcWall", "IfcWall", &[(4, [0.0, 0.0, 0.0], [6.0, 0.2, 2.6], "Wall")]);
        Model::new(PathBuf::from("rooms.ifc"), "IFC", vec![rooms, wall])
    }

    fn by(key: &str) -> Scheme {
        Scheme::new(Of::Rooms, key)
    }

    #[test]
    fn rooms_are_filled_in_a_colour_per_value_with_the_area_of_each() {
        let coloured = colour(&plan_model(), &by("Name"), 1.2);
        // three rooms, the wall is none; two values
        assert_eq!(coloured.fills.len(), 3);
        assert_eq!(coloured.rows.len(), 2);
        let (hall, kitchen) = (&coloured.rows[0], &coloured.rows[1]);
        assert_eq!((hall.value.as_str(), kitchen.value.as_str()), ("Hall", "Kitchen"), "in the order of the values");
        // Kitchen: 4 x 3 and 4 x 2; Hall: 2 x 3
        assert!((kitchen.area - 20.0).abs() < 1e-3 && kitchen.count == 2, "{kitchen:?}");
        assert!((hall.area - 6.0).abs() < 1e-3 && hall.count == 1, "{hall:?}");
        assert_ne!(hall.color, kitchen.color);
        // the two kitchens share a colour
        let of_color = |c: [u8; 3]| coloured.fills.iter().filter(|f| f.color == c).count();
        assert_eq!((of_color(kitchen.color), of_color(hall.color)), (2, 1));
    }

    #[test]
    fn another_parameter_gives_other_colours_and_a_cut_above_the_rooms_gives_none() {
        let by_department = colour(&plan_model(), &by("department"), 1.2);
        assert_eq!(by_department.rows.iter().map(|r| (r.value.as_str(), r.count)).collect::<Vec<_>>(), [("Care", 2), ("Common", 1)]);
        assert!(colour(&plan_model(), &by("Name"), 3.0).fills.is_empty(), "the rooms end under 2.6 m");
        // a parameter nobody has: one value, empty
        let none = colour(&plan_model(), &by("Fire"), 1.2);
        assert_eq!(none.rows.len(), 1);
        assert!(none.rows[0].value.is_empty());
    }

    #[test]
    fn areas_are_the_spatial_zones_not_the_rooms() {
        let zones = layer("Spaces: Zones", "IfcSpatialZone", &[(7, [0.0, 0.0, 0.0], [6.0, 5.0, 2.6], "Gross")]);
        let rooms = layer("Spaces: Level 0", "IfcSpace", &[(1, [0.0, 0.0, 0.0], [4.0, 3.0, 2.6], "Kitchen")]);
        let model = Model::new(PathBuf::from("areas.ifc"), "IFC", vec![rooms, zones]);
        let areas = colour(&model, &Scheme::new(Of::Areas, "Name"), 1.2);
        assert_eq!(areas.rows.len(), 1);
        assert!((areas.rows[0].area - 30.0).abs() < 1e-3);
        assert_eq!(colour(&model, &by("Name"), 1.2).rows[0].value, "Kitchen");
        assert_eq!(keys(&model, Of::Rooms), ["Department", "Name"]);
    }

    #[test]
    fn an_area_within_another_is_filled_over_it() {
        let zones = layer("Spaces: Zones", "IfcSpatialZone", &[(7, [1.0, 1.0, 0.0], [3.0, 3.0, 2.6], "Rentable"), (8, [0.0, 0.0, 0.0], [6.0, 5.0, 2.6], "Gross")]);
        let model = Model::new(PathBuf::from("zones.ifc"), "IFC", vec![zones]);
        let coloured = colour(&model, &Scheme::new(Of::Areas, "Name"), 1.2);
        let colour_of = |value: &str| coloured.rows.iter().find(|r| r.value == value).unwrap().color;
        assert_eq!(coloured.fills.iter().map(|f| f.color).collect::<Vec<_>>(), [colour_of("Gross"), colour_of("Rentable")], "the larger first");
    }

    #[test]
    fn a_room_with_a_hole_counts_without_it() {
        let loops = vec![vec![[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]], vec![[1.0, 1.0], [2.0, 1.0], [2.0, 2.0], [1.0, 2.0]]];
        assert!((area(&loops) - 15.0).abs() < 1e-9);
    }

    #[test]
    fn the_legend_has_a_title_and_a_swatch_and_a_line_per_row() {
        let coloured = colour(&plan_model(), &by("Name"), 1.2);
        let (fills, notes) = legend(&by("Name"), &coloured.rows, [10.0, 5.0], 100.0);
        assert_eq!((fills.len(), notes.len()), (2, 3));
        assert_eq!(notes[0].text, "Name");
        assert!(notes[1].text.starts_with("Hall") && notes[1].text.contains("6.0 m²"), "{}", notes[1].text);
        assert_eq!(fills[0].color, coloured.rows[0].color);
        // rows go down from the corner
        assert!(notes[1].at[1] < notes[0].at[1] && notes[2].at[1] < notes[1].at[1]);
        assert!(fills.iter().all(|f| f.loops[0].iter().all(|p| p[0] >= 10.0 && p[1] <= 5.0)));
    }

    #[test]
    fn a_plan_keeps_its_scheme_in_the_file_and_what_it_made_through_new_tags() {
        use crate::document::Document;
        let mut doc = Document::default();
        doc.add_level("Level 0", 0.0).expect("a level");
        let level = doc.levels()[0].path.clone();
        let plan = doc.add_plan(&level).expect("a plan");
        assert!(doc.set_colour_scheme(&plan, Some(by("Name"))));
        assert!(!doc.set_colour_scheme(&plan, Some(by("Name"))), "nothing changes");
        let coloured = colour(&plan_model(), &by("Name"), 1.2);
        let (swatches, notes) = legend(&by("Name"), &coloured.rows, [8.0, 5.0], 100.0);
        doc.set_scheme_result(&plan, coloured.fills.iter().cloned().chain(swatches).collect(), notes.clone());
        assert_eq!(doc.view_fills(&plan).count(), 3 + 2, "the rooms and the swatches");
        assert!(notes.iter().all(|n| doc.view_tags(&plan).contains(n)));
        // the plan says its spaces again: the legend stays, once
        doc.set_plan_tags(|_| (vec![], vec![]));
        assert_eq!(doc.view_tags(&plan).len(), notes.len());
        doc.set_scheme_result(&plan, Vec::new(), Vec::new());
        assert!(doc.view_tags(&plan).is_empty() && doc.view_fills(&plan).next().is_none());
        // and the scheme itself comes back from the file
        let nodes: Vec<(String, Value)> = doc.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
        let mut back = Document::default();
        back.add_level("Level 0", 0.0).expect("a level");
        back.adopt_ifcx(&nodes);
        assert_eq!(back.colour_scheme(&plan), Some(by("Name")));
        assert!(doc.set_colour_scheme(&plan, None) && doc.colour_scheme(&plan).is_none());
    }

    #[test]
    fn a_scheme_is_kept_among_the_presentation_values() {
        let mut presentation = Value::Null;
        let areas = Scheme::new(Of::Areas, "Name");
        Scheme::write(Some(&areas), &mut presentation);
        assert_eq!(Scheme::read(&presentation), Some(areas.clone()));
        assert!(presentation[KEY].get("colours").is_none());
        // with the colours picked by hand
        let own = Scheme { colours: BTreeMap::from([("Hall".to_string(), [255, 0, 128])]), ..areas };
        Scheme::write(Some(&own), &mut presentation);
        assert_eq!(Scheme::read(&presentation), Some(own));
        presentation["mark"] = "A".into();
        Scheme::write(None, &mut presentation);
        assert_eq!(Scheme::read(&presentation), None);
        assert_eq!(presentation["mark"], "A", "what else it holds stays");
    }
}
