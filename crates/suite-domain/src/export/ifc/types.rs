//! The types of the elements (IfcWallType, IfcBeamType, ...), what elements are of one type, and
//! the quantities and sizes that follow from the definition of a modelled element.

use super::classes::class;
use super::{enumeration, real, refs, text, Guids, Step};
use bim_core::element::PlanarForm;
use bim_core::{Element, ProfileDef, Shape, StairShape};
use std::io::{self, Write};

/// A type to write: its class is that of its elements.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Type {
    pub class: &'static str,
    pub name: String,
    /// The predefined type of its elements.
    pub kind: &'static str,
    /// The file of the scene it was read from and its record there, whose property sets it keeps.
    pub record: Option<(u32, u32)>,
    /// Which of the materials (the build-ups, the profiles) it is made of.
    pub made: Option<Made>,
    /// The diameter and the length of a bolt (metres).
    pub bolt: Option<[f64; 2]>,
    /// The items of the library whose property sets it has (the paths of their nodes).
    pub sets_of: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Made {
    /// A build-up, by its place among those of the file.
    BuildUp(usize),
    /// A profile of a material, by its place among those of the file.
    Profile(usize),
}

/// Whether elements of `of` can have a type: an IFC class of its own for it exists.
pub(super) fn has_type(of: &str, x3: bool) -> bool {
    matches!(of, "IFCDOOR" | "IFCWINDOW" | "IFCFURNITURE" | "IFCMECHANICALFASTENER" | "IFCREINFORCINGBAR") || class(of, x3).is_some_and(|c| c.typed)
}

impl Type {
    /// Writes it with the property sets `sets`.
    pub fn write(&self, f: &mut Step<impl Write>, id: &str, sets: &[u64]) -> io::Result<u64> {
        let kind = if self.kind.is_empty() { "NOTDEFINED" } else { self.kind };
        let name = text(&self.name);
        let sets = if sets.is_empty() { "$".to_string() } else { refs(sets) };
        // one of a kind of its own says which: by its name
        let element_type = if kind == "USERDEFINED" { name.as_str() } else { "$" };
        let kind = enumeration(kind);
        let after = match self.class {
            "IFCDOOR" | "IFCWINDOW" => format!("{kind},.NOTDEFINED.,$,$"),
            "IFCFURNITURE" => format!(".NOTDEFINED.,{kind}"),
            "IFCMECHANICALFASTENER" => match self.bolt {
                Some([diameter, length]) => format!("{kind},{},{}", real(diameter), real(length)),
                None => format!("{kind},$,$"),
            },
            "IFCREINFORCINGBAR" => format!("{kind},$,$,$,$,$,$"),
            _ => kind,
        };
        f.add(format!("{}TYPE({},$,{name},$,$,{sets},$,$,{element_type},{after})", self.class, text(id)))
    }
}

/// The name of the type of a modelled element, as its properties say it: of its build-up or its
/// building system, of its profile, or of the object type of the library it is one of (`object`).
pub(super) fn type_name(element: &Element, props: &[(String, String)], object: Option<&bim_library::object::ObjectType>) -> Option<String> {
    let get = |k: &str| props.iter().find(|(p, _)| p == k).map(|(_, v)| v.trim()).filter(|v| !v.is_empty());
    match &element.shape {
        Shape::Planar(_) | Shape::System(_) => get("Type").map(str::to_string),
        // (an outline of its own is one element's, no type)
        Shape::Linear(l) if matches!(l.profile, ProfileDef::Polygon { .. }) => None,
        Shape::Linear(_) => get("Profile").map(str::to_string),
        Shape::Point(_) => object.map(|o| o.names.get(bim_library::Lang::En).to_string()),
        _ => None,
    }
}

/// The items of the library a modelled element is of (the paths of their nodes) that have property
/// sets of their own: its service type, and its build-up, system type, object type, or the linear
/// type of its profile's name (`linear`, by their names).
pub(super) fn with_sets(element: &Element, sets: &std::collections::BTreeMap<String, Vec<bim_library::sets::PropertySet>>, linear: &std::collections::HashMap<String, String>) -> Vec<String> {
    use bim_library::link::LinkKind;
    if sets.is_empty() {
        return Vec::new();
    }
    let made = match &element.shape {
        Shape::Planar(p) => p.build_up.as_ref().map(|b| LinkKind::BuildUp.path(&b.id)),
        Shape::System(s) => s.system_type.as_ref().map(|t| LinkKind::System.path(&t.id)),
        Shape::Point(_) => element.object_type.as_deref().map(|id| LinkKind::Object.path(id)),
        Shape::Linear(l) => linear.get(&l.profile.name()).cloned(),
        Shape::Connection(c) => c.type_id.as_deref().map(|id| LinkKind::Connection.path(id)),
    };
    element.service_type.as_deref().map(|id| LinkKind::Service.path(id)).into_iter().chain(made).filter(|item| sets.contains_key(item)).collect()
}

/// The predefined type of a modelled stair by how it runs: straight, or turning by quarters.
pub(super) fn stair_kind(element: &Element) -> Option<&'static str> {
    let Shape::Planar(p) = &element.shape else { return None };
    let PlanarForm::Stair { shape, .. } = &p.form else { return None };
    match shape {
        StairShape::Spiral { .. } => Some("SPIRAL_STAIR"),
        StairShape::Run { path, winders, .. } => {
            let ways: Vec<glam::DVec2> = path.windows(2).filter_map(|w| (w[1] - w[0]).try_normalize()).collect();
            let square = ways.windows(2).all(|w| w[0].dot(w[1]).abs() < 1e-3);
            match ways[..] {
                [_] => Some("STRAIGHT_RUN_STAIR"),
                [_, _] if square => Some(if *winders > 0 { "QUARTER_WINDING_STAIR" } else { "QUARTER_TURN_STAIR" }),
                [a, _, b] if square && a.dot(b) < -0.999 => Some(if *winders > 0 { "HALF_WINDING_STAIR" } else { "HALF_TURN_STAIR" }),
                _ => None,
            }
        }
        StairShape::Outline { .. } => None,
    }
}

/// How high and how wide a modelled door or window is, over all.
pub(super) fn overall(element: &Element) -> Option<[f64; 2]> {
    match &element.shape {
        Shape::Point(p) => Some([p.size.z, p.size.x]),
        Shape::System(s) => Some([s.height, s.start.distance(s.end)]),
        _ => None,
    }
    .filter(|size| size.iter().all(|v| *v > 0.0))
}

/// The diameter and the length of a modelled bar that is straight and round.
pub(super) fn bar(element: &Element) -> Option<[f64; 2]> {
    let Shape::Linear(l) = &element.shape else { return None };
    let ProfileDef::Circle { diameter } = &l.profile else { return None };
    element.hairpin_leg().is_none().then(|| [*diameter, l.start.distance(l.end)])
}

/// A quantity: its name and its value in metres, square metres or cubic metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Quantity {
    Length(&'static str, f64),
    Area(&'static str, f64),
    Volume(&'static str, f64),
}

/// The base quantities of a modelled element of `class`, in the set IFC has for them: the sizes
/// its definition gives, `volume`, what its body measures (none when that is not closed), and `long`, the length of
/// a run along the way it goes.
pub(super) fn quantities(class: &str, element: &Element, volume: Option<f64>, long: Option<f64>) -> Option<(&'static str, Vec<Quantity>)> {
    use Quantity::{Area, Length, Volume};
    let mut out = Vec::new();
    let mut net = volume.filter(|v| *v > 0.0).map(|v| Volume("NetVolume", v));
    let name = match (class, &element.shape) {
        ("IFCWALL", Shape::Planar(p)) => {
            let PlanarForm::Wall { start, end, height, .. } = &p.form else { return None };
            out.extend([Length("Length", element.arc().map_or(start.distance(*end), |arc| arc.length())), Length("Width", p.total_thickness()), Length("Height", *height)]);
            "Qto_WallBaseQuantities"
        }
        ("IFCSLAB", Shape::Planar(p)) => {
            out.push(Length("Width", p.total_thickness()));
            "Qto_SlabBaseQuantities"
        }
        ("IFCCOVERING", Shape::Planar(p)) => {
            out.push(Length("Width", p.total_thickness()));
            net = None;
            "Qto_CoveringBaseQuantities"
        }
        ("IFCWALL", Shape::System(s)) => {
            out.extend([Length("Length", s.start.distance(s.end)), Length("Height", s.height)]);
            "Qto_WallBaseQuantities"
        }
        ("IFCCURTAINWALL", Shape::System(s)) => {
            out.extend([Length("Length", s.start.distance(s.end)), Length("Height", s.height)]);
            net = None;
            "Qto_CurtainWallQuantities"
        }
        ("IFCDOOR" | "IFCWINDOW", _) => {
            let [height, width] = overall(element)?;
            out.extend([Length("Width", width), Length("Height", height), Area("Area", width * height)]);
            net = None;
            if class == "IFCDOOR" { "Qto_DoorBaseQuantities" } else { "Qto_WindowBaseQuantities" }
        }
        (_, Shape::Linear(l)) => {
            let (name, bears) = match class {
                "IFCBEAM" => ("Qto_BeamBaseQuantities", true),
                "IFCCOLUMN" => ("Qto_ColumnBaseQuantities", true),
                "IFCMEMBER" => ("Qto_MemberBaseQuantities", true),
                "IFCPILE" => ("Qto_PileBaseQuantities", true),
                "IFCDUCTSEGMENT" => ("Qto_DuctSegmentBaseQuantities", false),
                "IFCPIPESEGMENT" => ("Qto_PipeSegmentBaseQuantities", false),
                "IFCCABLECARRIERSEGMENT" => ("Qto_CableCarrierSegmentBaseQuantities", false),
                _ => return None,
            };
            out.push(Length("Length", long.unwrap_or(l.start.distance(l.end))));
            if let Some(profile) = l.profile.profile().ok().filter(|_| bears) {
                out.push(Area("CrossSectionArea", profile.area()));
            }
            net = net.filter(|_| bears);
            name
        }
        _ => return None,
    };
    out.extend(net);
    Some((name, out))
}

/// Writes the quantities `of` as the set `name` of `element`.
pub(super) fn write_quantities(f: &mut Step<impl Write>, ids: &Guids, key: &str, (name, of): &(&str, Vec<Quantity>), element: u64) -> io::Result<()> {
    let mut members = Vec::new();
    for q in of {
        let (kind, name, v) = match q {
            Quantity::Length(name, v) => ("LENGTH", name, v),
            Quantity::Area(name, v) => ("AREA", name, v),
            Quantity::Volume(name, v) => ("VOLUME", name, v),
        };
        members.push(f.add(format!("IFCQUANTITY{kind}({},$,$,{},$)", text(name), real(*v)))?);
    }
    let set = f.add(format!("IFCELEMENTQUANTITY({},$,{},$,$,{})", text(&ids.get(&format!("quantities/{key}"))), text(name), refs(&members)))?;
    f.add(format!("IFCRELDEFINESBYPROPERTIES({},$,$,$,(#{element}),#{set})", text(&ids.get(&format!("defines/quantities/{key}")))))?;
    Ok(())
}
