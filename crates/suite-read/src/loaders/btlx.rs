//! BTLx (.btlx): the XML production files of timber frame, CLT and beam elements, versions 1 and 2.
//!
//! Written after the public description of the format, without a file of a maker to try it on: what
//! that description leaves no doubt about is drawn, the rest is named.
//!
//! Each `Part` is an element at every place its `Transformations` give it: the shape the file
//! draws of it, when it has one (`Shape`, an `IndexedFaceSet` in the part's own coordinates), else
//! its blank. The blank spans `Length` along the part's x, `Height` along y and `Width` along z,
//! from its reference point, in millimetres. Of the processings the square cuts at its ends
//! (`JackRafterCut` at 90 and 90 degrees) shorten the blank, and what `cuts` knows is taken out of
//! it; all others are among the properties of the part by name, and counted in the project
//! information as not cut out.
//!
//! The layers are named after the assembly, element, storey or group a part belongs to and then
//! its kind, so that they lie in groups. A part without a place is laid beside the others.

use super::{xml, Loaded, Loader, Phase, Progress, Source};
use crate::model::{Layer, ProjectData};
use glam::{DMat3, DVec3};
use roxmltree::{Document, Node};
use std::collections::BTreeMap;

mod cuts;

/// The colour of a part the file gives none: spruce.
const WOOD: [u8; 3] = [214, 178, 128];
const MM: f64 = 0.001;
/// How many parts, each at each of its places, are drawn.
const MAX_PLACED: usize = 1_000_000;
/// The layers after which the kinds of the parts no longer get one of their own.
const MAX_LAYERS: usize = 500;
/// How many processings are taken out of one part, and of all parts together.
const MAX_CUTS: usize = 400;
const MAX_ALL_CUTS: usize = 100_000;

pub struct BtlxLoader;

impl Loader for BtlxLoader {
    fn name(&self) -> &'static str { "BTLx" }
    fn extensions(&self) -> &'static [&'static str] { &["btlx"] }
    fn load(&self, source: &Source) -> Result<Vec<Layer>, String> {
        self.load_with(source, &Progress::default()).map(|loaded| loaded.layers)
    }
    fn load_with(&self, source: &Source, progress: &Progress) -> Result<Loaded, String> {
        progress.set(Phase::Read);
        let data = source.read()?;
        progress.set(Phase::Convert);
        read(&xml::text(&data, "BTLx")?)
    }
}

fn number(node: Node, name: &str) -> Option<f64> {
    node.attribute(name)?.trim().replace(',', ".").parse().ok().filter(|v: &f64| v.is_finite())
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|n| n.is_element() && n.tag_name().name() == name)
}

/// A value a processing gives in an element of its own.
fn value(node: Node, name: &str) -> Option<f64> {
    child(node, name)?.text()?.trim().replace(',', ".").parse().ok().filter(|v: &f64| v.is_finite())
}

fn point(node: Node) -> Option<DVec3> {
    Some(DVec3::new(number(node, "X")?, number(node, "Y")?, number(node, "Z")?))
}

/// Where a part lies: its reference point and its axes.
struct Place {
    at: DVec3,
    axes: DMat3,
}

/// The place in a `Position`; the axes are written rounded, so they are made square again.
fn place(position: Node) -> Option<Place> {
    let x = point(child(position, "XVector")?)?.try_normalize()?;
    let y = point(child(position, "YVector")?)?;
    let y = (y - x * y.dot(x)).try_normalize()?;
    Some(Place { at: point(child(position, "ReferencePoint")?)?, axes: DMat3::from_cols(x, y, x.cross(y)) })
}

/// Triangles in the part's own coordinates, its corners apart.
type Body = Vec<[DVec3; 3]>;

fn blank(from: f64, to: f64, height: f64, width: f64) -> Body {
    let at = |k: usize| DVec3::new(if k & 1 == 0 { from } else { to }, if k & 2 == 0 { 0.0 } else { height }, if k & 4 == 0 { 0.0 } else { width });
    [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]]
        .iter().flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]]).map(|t| t.map(at)).collect()
}

/// The shape the file draws of a part, when it lies within its blank.
fn shape(part: Node, size: DVec3) -> Option<Body> {
    let mut body = Body::new();
    for faces in child(part, "Shape")?.children().filter(|n| n.is_element() && n.tag_name().name() == "IndexedFaceSet") {
        let numbers = |text: &str| -> Option<Vec<f64>> { text.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()).map(|w| w.parse().ok()).collect() };
        let points: Vec<DVec3> = numbers(child(faces, "Coordinate")?.attribute("point")?)?.chunks_exact(3).map(DVec3::from_slice).collect();
        for face in numbers(faces.attribute("coordIndex")?)?.split(|k| *k < 0.0) {
            let corners: Vec<DVec3> = face.iter().map(|k| points.get(*k as usize).copied()).collect::<Option<_>>()?;
            body.extend(super::polygon::triangles(&corners).into_iter().map(|t| t.map(|k| corners[k])));
        }
    }
    // one that does not is in other coordinates than is thought here: the blank is sure
    let slack = 1.0 + 0.001 * size.max_element();
    let within = body.iter().flatten().all(|p| p.is_finite() && p.min_element() >= -slack && (*p - size).max_element() <= slack);
    (within && !body.is_empty()).then_some(body)
}

/// Processings by name.
type Counted = BTreeMap<String, usize>;

fn count(counted: &mut Counted, name: &str) { *counted.entry(name.to_string()).or_default() += 1; }

/// A part as its processings leave it.
struct Machined {
    body: Body,
    /// What the square cuts at its ends leave of its length.
    kept: [f64; 2],
    cut: Counted,
    /// What is not cut out of it.
    left: Counted,
}

/// The part of `size` (its length, height and width) with its processings, at most `room` of
/// them taken out of its blank.
fn machined(part: Node, size: DVec3, room: usize) -> Machined {
    let (mut kept, mut cut, mut left, mut others) = ([0.0, size.x], Counted::new(), Counted::new(), Vec::new());
    for p in child(part, "Processings").into_iter().flat_map(|list| list.children()).filter(|n| n.is_element()) {
        let name = p.tag_name().name();
        let done = p.attribute("Process") != Some("no");
        let square = |angle: &str| value(p, angle).is_none_or(|a| (a - 90.0).abs() < 1e-6);
        // square to the part it is the same whichever of the four long sides it is given on
        let side = p.attribute("ReferencePlaneID").and_then(|id| id.trim().parse::<u32>().ok()).unwrap_or(1);
        if name == "JackRafterCut" && done && square("Angle") && square("Inclination") && (1..=4).contains(&side) {
            let at = value(p, "StartX").unwrap_or(0.0);
            match child(p, "Orientation").and_then(|o| o.text()).map(str::trim) {
                Some("start") if at < kept[1] => { kept[0] = f64::max(kept[0], at); count(&mut cut, name); continue }
                Some("end") if at > kept[0] => { kept[1] = f64::min(kept[1], at); count(&mut cut, name); continue }
                _ => {}
            }
        }
        if done && others.len() < room.min(MAX_CUTS) { others.push(p) } else { count(&mut left, name) }
    }
    let whole = cuts::Blank { size: size * MM, kept: kept.map(|x| x * MM) };
    let (mut tools, mut names) = (Vec::new(), Vec::new());
    for p in others {
        let name = p.tag_name().name();
        match cuts::cut(p, &whole) {
            Some(cuts::Cut::Out(tool)) => { tools.push(tool); names.push(name) }
            Some(cuts::Cut::Nothing) => count(&mut cut, name),
            None => count(&mut left, name),
        }
    }
    let carved = if tools.is_empty() { None } else { cuts::carved(&whole, &tools) };
    for (k, name) in names.into_iter().enumerate() {
        let gone = carved.as_ref().is_some_and(|(_, failed)| !failed.contains(&k));
        count(if gone { &mut cut } else { &mut left }, name);
    }
    let body = carved.map_or_else(|| blank(kept[0], kept[1], size.y, size.z), |(body, _)| body);
    Machined { body, kept, cut, left }
}

fn list(counted: &Counted) -> String {
    counted.iter().map(|(name, count)| format!("{name}: {count}")).collect::<Vec<_>>().join(", ")
}

fn read(text: &str) -> Result<Loaded, String> {
    super::bounds::nesting(text, "BTLx")?;
    let document = Document::parse(text).map_err(|e| format!("BTLx: the file is not sound XML ({e})"))?;
    let root = document.root_element();
    if root.tag_name().name() != "BTLx" {
        return Err(format!("BTLx: this is an XML file, but not a BTLx file: it begins with <{}>", root.tag_name().name()));
    }
    let mut layers: BTreeMap<String, Layer> = BTreeMap::new();
    let (mut parts, mut placed, mut without_size, mut without_place, mut drawn) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let (mut cut, mut left, mut room) = (Counted::new(), Counted::new(), MAX_ALL_CUTS);
    let mut origin = None;
    let mut beside = 0.0;
    for part in root.descendants().filter(|n| n.is_element() && n.tag_name().name() == "Part") {
        parts += 1;
        let size = [number(part, "Length"), number(part, "Height"), number(part, "Width")].map(|v| v.filter(|v| *v > 0.0));
        let [Some(length), Some(height), Some(width)] = size else { without_size += 1; continue };
        let size = DVec3::new(length, height, width);
        let own = shape(part, size);
        // a shape of its own has its processings already
        let made = machined(part, size, if own.is_some() { 0 } else { room });
        let (kept, open) = (made.kept, made.left);
        let (body, own) = own.map_or((made.body, false), |body| (body, true));
        drawn += usize::from(own);
        let mut places: Vec<Place> = child(part, "Transformations").into_iter().flat_map(|list| list.children())
            .filter(|n| n.is_element() && n.tag_name().name() == "Transformation").filter_map(|t| place(child(t, "Position")?)).collect();
        if places.is_empty() {
            without_place += 1;
            places.push(Place { at: DVec3::new(0.0, beside, 0.0), axes: DMat3::IDENTITY });
            beside += height + 100.0;
        }
        if !own {
            room -= room.min(made.cut.values().sum());
            for (all, of_part) in [(&mut cut, &made.cut), (&mut left, &open)] {
                for (name, count) in of_part { *all.entry(name.clone()).or_default() += count; }
            }
        }
        let said = |name: &str| part.attribute(name).map(str::trim).filter(|v| !v.is_empty());
        // what it belongs to, and what kind of part it is
        let group = ["AssemblyNumber", "ElementNumber", "Storey", "Group", "Package"].iter().find_map(|name| said(name));
        let kind = said("Designation").or(said("Annotation")).unwrap_or("Part");
        let mut name = group.map_or_else(|| kind.to_string(), |group| format!("{group} › {kind}"));
        // (a file that names every part apart does not get a layer for each)
        if layers.len() >= MAX_LAYERS && !layers.contains_key(&name) { name = group.unwrap_or("Part").to_string(); }
        let color = child(part, "Colour").and_then(|c| {
            let of = |name: &str| number(c, name).filter(|v| (0.0..=255.0).contains(v)).map(|v| v as u8);
            Some([of("Red")?, of("Green")?, of("Blue")?])
        }).unwrap_or(WOOD);
        let mut props = serde_json::Map::new();
        if let Some(designation) = said("Designation") { props.insert("Name".into(), designation.into()); }
        props.insert("Type".into(), "Part".into());
        for a in part.attributes().filter(|a| !a.value().trim().is_empty()) { props.insert(a.name().into(), a.value().trim().into()); }
        if let Some(comment) = child(part, "Comment").and_then(|c| c.text()).map(str::trim).filter(|c| !c.is_empty()) { props.insert("Comment".into(), comment.into()); }
        if kept != [0.0, length] && !own { props.insert("Length after its end cuts".into(), format!("{}", kept[1] - kept[0]).into()); }
        let mut all = open.clone();
        for (name, count) in &made.cut { *all.entry(name.clone()).or_default() += count; }
        let named = if own { vec![("Processings", &all)] } else { vec![("Processings cut out", &made.cut), ("Processings not cut out", &open)] };
        for (title, named) in named.into_iter().filter(|(_, named)| !named.is_empty()) { props.insert(title.into(), list(named).into()); }
        let props = serde_json::Value::Object(props).to_string();
        let layer = layers.entry(name.clone()).or_insert_with(|| Layer { name, color: color.map(|v| f32::from(v) / 255.0), colors: Some(Vec::new()), ..Layer::default() });
        for place in places {
            placed += 1;
            if placed > MAX_PLACED { return Err("BTLx: the file has more parts than can be drawn".into()); }
            // measured from the first part, when the project lies far from the zero of its drawing
            let origin = *origin.get_or_insert(if place.at.abs().max_element() * MM > 10_000.0 { place.at } else { DVec3::ZERO });
            let first = u32::try_from(layer.indices.len()).map_err(|_| "BTLx: too many faces in one layer")?;
            for t in &body {
                let corners = t.map(|p| ((place.at - origin + place.axes * p) * MM).as_vec3());
                let Some(normal) = (corners[1] - corners[0]).cross(corners[2] - corners[0]).try_normalize() else { continue };
                for p in corners {
                    layer.indices.push((layer.positions.len() / 3) as u32);
                    layer.positions.extend(p.to_array());
                    layer.normals.extend(normal.to_array());
                    layer.colors.as_mut().unwrap().push([color[0], color[1], color[2], 255]);
                }
            }
            let count = layer.indices.len() as u32 - first;
            layer.elements.push((placed as u64, first, count));
            layer.props.push((placed as u64, props.clone()));
        }
    }
    if placed == 0 {
        return Err(if parts == 0 { "BTLx: there are no parts in the file".into() } else { format!("BTLx: none of the {parts} parts in the file says its length, height and width") });
    }
    let mut project = ProjectData::default();
    let mut say = |name: &str, what: String| if !what.is_empty() { project.info.push((name.into(), what)); };
    say("BTLx version", root.attribute("Version").unwrap_or_default().into());
    if let Some(named) = child(root, "Project") {
        for a in named.attributes().filter(|a| !a.value().trim().is_empty() && a.name() != "GUID") { say(&format!("Project {}", a.name()), a.value().trim().into()); }
    }
    say("Parts", format!("{parts}, placed {placed} times"));
    if drawn > 0 { say("Parts with a shape of their own", drawn.to_string()); }
    if without_place > 0 { say("Parts without a place, laid beside each other", without_place.to_string()); }
    if without_size > 0 { say("Parts without a size, not shown", without_size.to_string()); }
    say("Processings cut out", list(&cut));
    say("Processings not cut out", list(&left));
    if let Some(origin) = origin.filter(|o| *o != DVec3::ZERO) { say("Origin (mm)", format!("{}, {}, {}", origin.x, origin.y, origin.z)); }
    Ok(Loaded { structural: Vec::new(), origin: None, layers: layers.into_values().collect(), views: Vec::new(), project })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two studs of one wall of which one is shortened, a CLT panel with a hole drawn as a shape
    /// and a loose batten: written by hand after the description of the format.
    const FILE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<BTLx xmlns="https://www.design2machine.com" Version="2.0.0" Language="en">
  <Project Name="Shed">
    <Parts>
      <Part SingleMemberNumber="1" ElementNumber="W1" Designation="Stud" Annotation="left" Material="Spruce" TimberGrade="C24" Count="2" Length="2500.000" Height="140.000" Width="45.000">
        <Transformations>
          <Transformation><Position><ReferencePoint X="0" Y="0" Z="0"/><XVector X="0" Y="0" Z="1"/><YVector X="0" Y="1" Z="0"/></Position></Transformation>
          <Transformation><Position><ReferencePoint X="600" Y="0" Z="0"/><XVector X="0" Y="0" Z="1"/><YVector X="0" Y="1" Z="0"/></Position></Transformation>
        </Transformations>
        <Processings>
          <JackRafterCut Process="yes" ReferencePlaneID="2"><Orientation>end</Orientation><StartX>2400.000</StartX><StartY>0</StartY><StartDepth>0</StartDepth><Angle>90</Angle><Inclination>90</Inclination></JackRafterCut>
          <JackRafterCut Process="yes" ReferencePlaneID="2"><Orientation>start</Orientation><StartX>0</StartX><Angle>45</Angle><Inclination>90</Inclination></JackRafterCut>
          <Drilling Process="yes" ReferencePlaneID="1"><StartX>1000</StartX><StartY>20</StartY><Diameter>16</Diameter></Drilling>
          <Tenon Process="yes" ReferencePlaneID="1"/>
        </Processings>
      </Part>
      <Part SingleMemberNumber="2" Designation="Panel" Count="1" Length="1000" Height="1000" Width="100">
        <Transformations><Transformation><Position><ReferencePoint X="0" Y="2000" Z="0"/><XVector X="1" Y="0" Z="0"/><YVector X="0" Y="1" Z="0"/></Position></Transformation></Transformations>
        <Colour Red="10" Green="20" Blue="30" Transparency="0"/>
        <Shape><IndexedFaceSet convex="false" coordIndex="0 1 2 3 -1 4 5 6 7 -1"><Coordinate point="0 0 0 500 0 0 500 1000 0 0 1000 0 0 0 100 500 0 100 500 1000 100 0 1000 100"/></IndexedFaceSet></Shape>
        <Processings><Slot/></Processings>
      </Part>
      <Part SingleMemberNumber="3" Count="1" Length="300" Height="50" Width="20"/>
    </Parts>
  </Project>
</BTLx>"#;

    fn size(layer: &Layer, element: usize) -> ([f32; 3], [f32; 3]) {
        let (_, first, count) = layer.elements[element];
        layer.indices[first as usize..(first + count) as usize].iter().map(|k| &layer.positions[3 * *k as usize..][..3])
            .fold(([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]), |(low, high), p| ([0, 1, 2].map(|k| low[k].min(p[k])), [0, 1, 2].map(|k| high[k].max(p[k]))))
    }

    fn close(a: [f32; 3], b: [f32; 3]) -> bool { (0..3).all(|k| (a[k] - b[k]).abs() < 1e-5) }

    #[test]
    fn parts_stand_at_their_places_in_their_size_by_what_they_belong_to() {
        let source = Source::Bytes { name: "shed.btlx".into(), data: std::sync::Arc::new(FILE.as_bytes().to_vec()) };
        let model = crate::loaders::load_with(&source, &Progress::default()).unwrap();
        assert_eq!(model.format, "BTLx");
        let names: Vec<&str> = model.layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Panel", "Part", "W1 › Stud"]);
        // the studs stand up: their length along z, their height along y and their width against
        // x; the square cut takes 100 mm off
        let studs = &model.layers[2];
        assert_eq!(studs.elements.len(), 2);
        let (low, high) = size(studs, 1);
        assert!(close(low, [0.555, 0.0, 0.0]) && close(high, [0.6, 0.14, 2.4]), "{low:?} {high:?}");
        // each box is closed and looks out
        let at = |k: u32| glam::Vec3::from_slice(&studs.positions[3 * k as usize..]);
        let volume: f32 = studs.indices.chunks_exact(3).map(|t| at(t[0]).dot(at(t[1]).cross(at(t[2]))) / 6.0).sum();
        // (less the corner of the oblique cut and a hole of the depth it has when none is said)
        let hole = bim_core::profile::Profile::circle(0.016).unwrap().area() as f32 * 0.05;
        assert!((volume - 2.0 * (0.14 * 0.045 * 2.4 - 0.14 * 0.14 / 2.0 * 0.045 - hole)).abs() < 1e-6, "{volume}");
        let read = read(FILE).unwrap();
        let props: serde_json::Value = serde_json::from_str(&read.layers[2].props[0].1).unwrap();
        assert_eq!((props["Name"].as_str(), props["TimberGrade"].as_str(), props["Processings not cut out"].as_str()), (Some("Stud"), Some("C24"), Some("Tenon: 1")));
        assert_eq!(props["Processings cut out"].as_str(), Some("Drilling: 1, JackRafterCut: 2"));
        // the panel as the file draws it, in its colour
        let (low, high) = size(&model.layers[0], 0);
        assert!(close(low, [0.0, 2.0, 0.0]) && close(high, [0.5, 3.0, 0.1]), "{low:?} {high:?}");
        assert_eq!(model.layers[0].colors.as_ref().unwrap()[0], [10, 20, 30, 255]);
        let info = |key: &str| model.project.info.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
        assert_eq!((info("BTLx version"), info("Project Name"), info("Processings not cut out")), (Some("2.0.0"), Some("Shed"), Some("Tenon: 1")));
        assert_eq!(info("Processings cut out"), Some("Drilling: 1, JackRafterCut: 2"));
        assert_eq!(info("Parts without a place, laid beside each other"), Some("1"));
    }

    #[test]
    fn a_shape_outside_its_blank_is_not_trusted() {
        let far = FILE.replace("point=\"0 0 0 500 0 0", "point=\"0 9000 0 500 0 0");
        let loaded = read(&far).unwrap();
        let (low, high) = size(&loaded.layers[0], 0);
        assert!(close(low, [0.0, 2.0, 0.0]) && close(high, [1.0, 3.0, 0.1]), "{low:?} {high:?}");
    }

    #[test]
    fn a_file_that_cannot_be_read_says_why() {
        for (text, word) in [
            ("<BTLx", "not sound XML"), ("<LandXML/>", "begins with <LandXML>"), ("<BTLx><Project><Parts/></Project></BTLx>", "no parts"),
            ("<BTLx><Project><Parts><Part Length=\"10\"/></Parts></Project></BTLx>", "none of the 1 parts"),
        ] {
            let why = read(text).err().unwrap();
            assert!(why.contains(word), "{why}");
        }
        crate::loaders::damage::assert_robust("BTLx", FILE.as_bytes(), |bytes| {
            let _ = read(&String::from_utf8_lossy(bytes));
        });
    }
}
