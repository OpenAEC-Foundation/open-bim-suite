//! Surface types and profiles from triangulated files. Reading a type or
//! opening a sketch leaves the scene untouched until a change is confirmed.
use crate::file_types::{free, material_of, slug};
use crate::model::{Model, SourceLayer};
use bim_core::{element::PlanarForm, PlanarDef, SlabRole};
use bim_library::{BuildUp, Lang, Layer, Library};
use glam::DVec2;
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub(super) struct Floor {
    pub name: String,
    pub level: Option<String>,
    material: String,
    pub role: SlabRole,
}

impl Floor {
    pub fn read(model: &Model, id: u64) -> Option<Self> {
        let props = model.element_props(id);
        let value = |key: &str| {
            props
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v.trim())
                .filter(|v| !v.is_empty())
        };
        let category = value("category")
            .or_else(|| value("family"))
            .unwrap_or("")
            .to_ascii_lowercase();
        let class = value("Class")
            .or_else(|| value("IfcType"))
            .unwrap_or("")
            .to_ascii_lowercase();
        let subtype = value("PredefinedType").unwrap_or("").to_ascii_lowercase();
        let role = match category.as_str() {
            "floors" | "floor" | "vloeren" | "vloer" | "floor surfaces" | "floor surface" => {
                SlabRole::Floor
            }
            "ceilings" | "ceiling" | "plafonds" | "plafond" => SlabRole::Ceiling,
            "roofs" | "roof" | "daken" | "dak" | "ifcroof" => SlabRole::Roof,
            _ if class == "ifcroof" => SlabRole::Roof,
            _ if class == "ifccovering" || category == "ifccovering" => match subtype.as_str() {
                "ceiling" => SlabRole::Ceiling,
                "flooring" => SlabRole::Floor,
                "roofing" => SlabRole::Roof,
                _ => return None,
            },
            _ if class == "ifcslab" || category == "ifcslab" => match subtype.as_str() {
                "roof" => SlabRole::Roof,
                "ceiling" => SlabRole::Ceiling,
                _ => SlabRole::Floor,
            },
            _ => return None,
        };
        Some(Self {
            role,
            name: value("type")
                .or_else(|| value("ObjectType"))
                .or_else(|| value("Name"))
                .unwrap_or(crate::placement::slab_role(role).name())
                .into(),
            level: value("level").map(String::from),
            material: value("materials")
                .or_else(|| value("material"))
                .unwrap_or("")
                .into(),
        })
    }

    pub fn lookup(&self, library: &Library, thickness: f64) -> Option<String> {
        library
            .buildups_of(crate::placement::slab_role(self.role))
            .find(|b| {
                let [layer] = &b.layers[..] else { return false };
                b.name.as_deref() == Some(&self.name)
                    && (layer.thickness - thickness).abs() < 1e-5
                    && if self.material.is_empty() {
                        layer.material == "unknown"
                    } else {
                        library.material(&layer.material).is_some_and(|m| {
                            [Lang::Nl, Lang::En, Lang::De, Lang::Fr]
                                .iter()
                                .any(|&lang| m.name(lang).eq_ignore_ascii_case(&self.material))
                        })
                    }
            })
            .map(|b| b.id.clone())
    }
}

type Range = (usize, u32, u32);
type Definition = (PlanarDef, Option<Box<bim_core::surface::Surface>>);

/// Several controls ask about the same selection on each redraw. Keep at most
/// one recovered definition per UI thread. A replacement scene invalidates it,
/// and library lookup stays live when a type is changed.
pub(super) fn selected(
    scene: &std::sync::Arc<Model>,
    id: u64,
    role: SlabRole,
) -> Option<Definition> {
    use std::{
        cell::RefCell,
        sync::{Arc, Weak},
    };
    struct Last {
        scene: Weak<Model>,
        id: u64,
        definition: Option<Definition>,
    }
    thread_local! { static LAST: RefCell<Option<Last>> = const { RefCell::new(None) }; }
    LAST.with_borrow_mut(|last| {
        let key = Arc::downgrade(scene);
        if let Some(item) = last.as_ref().filter(|v| v.id == id && v.scene.ptr_eq(&key)) {
            return item.definition.clone();
        }
        let definition = slab(scene, &scene.element_ranges(id), role);
        *last = Some(Last {
            scene: key,
            id,
            definition: definition.clone(),
        });
        definition
    })
}

/// Index ranges once, even when thousands of slabs share a layer.
pub(super) fn register(model: &Model, library: &mut Library) {
    let mut floors = HashMap::new();
    for (&id, raw) in &model.props {
        // Avoid decoding the attributes of unrelated elements on every link.
        let lower = raw.to_ascii_lowercase();
        if ![
            "floor", "slab", "roof", "ceiling", "covering", "vloer", "dak", "plafond",
        ]
        .iter()
        .any(|key| lower.contains(key))
            && !lower.contains("\\u")
        {
            continue;
        }
        if let Some(floor) = Floor::read(model, id) {
            floors.insert(id, (floor, Vec::new()));
        }
    }
    if floors.is_empty() {
        return;
    }
    for (i, layer) in model.layers.iter().enumerate() {
        for &(id, start, count) in &layer.elements {
            if let Some((_, ranges)) = floors.get_mut(&id) {
                ranges.push((i, start, count));
            }
        }
    }
    let mut floors: Vec<_> = floors.into_iter().collect();
    floors.sort_by_key(|(id, _)| *id);
    for (_, (floor, ranges)) in floors {
        let Some((slab, _)) = slab(model, &ranges, floor.role) else {
            continue;
        };
        floor.register(library, slab.thickness);
    }
}

impl Floor {
    /// Linked files can supply a floor type on first use.
    pub(super) fn register(self, library: &mut Library, thickness: f64) -> Option<String> {
        if let Some(id) = self.lookup(library, thickness) {
            return Some(id);
        }
        let layer = SourceLayer {
            material: self.material,
            thickness,
            function: "Structure".into(),
            colour: None,
        };
        let key = material_of(library, &layer)?;
        let role = crate::placement::slab_role(self.role);
        let id = free(
            &format!("{}.{}", role.name().to_ascii_lowercase(), slug(&self.name)),
            |id| library.buildup(id).is_some(),
        );
        let mut build = BuildUp::new(&id, role, vec![Layer::new(&key, thickness)]);
        build.name = Some(self.name);
        library.add_buildup(build).ok()?;
        Some(id)
    }
}

// Weld duplicated triangle vertices on a 0.01 mm grid.
const SCALE: f64 = 100_000.;
type Pt = [i64; 2];
type Edge = (Pt, Pt);

/// Trace all boundaries. Compare the caps independently of the triangulation.
fn rings(edges: BTreeSet<Edge>) -> Option<Vec<Vec<Pt>>> {
    let mut links = BTreeMap::<Pt, Vec<Pt>>::new();
    for (a, b) in edges {
        links.entry(a).or_default().push(b);
        links.entry(b).or_default().push(a);
    }
    let mut rings = Vec::new();
    while let Some(&start) = links.keys().next() {
        rings.push(ring(&mut links, start)?);
    }
    rings.sort_unstable();
    Some(rings)
}

fn ring(links: &mut BTreeMap<Pt, Vec<Pt>>, start: Pt) -> Option<Vec<Pt>> {
    let mut at = start;
    let mut prev = start;
    let mut path = Vec::new();
    loop {
        path.push(at);
        let neighbours = links.remove(&at)?;
        let &[a, b] = neighbours.as_slice() else {
            return None;
        };
        (prev, at) = (at, if a == prev { b } else { a });
        if at == start {
            break;
        }
    }
    if path.len() < 3 {
        return None;
    }
    let n = path.len();
    let mut corners = Vec::new();
    for i in 0..n {
        let [a, b, c] = [path[(i + n - 1) % n], path[i], path[(i + 1) % n]]
            .map(|p| DVec2::new(p[0] as f64, p[1] as f64));
        if (b - a).perp_dot(c - a).abs() > (c - a).length() {
            corners.push(path[i]);
        }
    }
    if corners.len() < 3 {
        return None;
    }
    let area: f64 = corners
        .iter()
        .zip(corners.iter().cycle().skip(1))
        .map(|(a, b)| a[0] as f64 * b[1] as f64 - a[1] as f64 * b[0] as f64)
        .sum();
    if area == 0. {
        return None;
    }
    if area < 0. {
        corners[1..].reverse();
    }
    let first = corners.iter().enumerate().min_by_key(|(_, p)| **p)?.0;
    corners.rotate_left(first);
    Some(corners)
}

pub(super) fn slab(
    model: &Model,
    ranges: &[Range],
    role: SlabRole,
) -> Option<(PlanarDef, Option<Box<bim_core::surface::Surface>>)> {
    if let Some(flat) = horizontal(model, ranges, role) {
        return Some((flat, None));
    }
    let mut triangles = Vec::new();
    for &(k, start, count) in ranges {
        let layer = model.layers.get(k)?;
        if count % 3 != 0 {
            return None;
        }
        for tri in layer
            .indices
            .get(start as usize..start as usize + count as usize)?
            .chunks_exact(3)
        {
            let mut xyz = [glam::DVec3::ZERO; 3];
            for (p, &i) in xyz.iter_mut().zip(tri) {
                let j = 3 * i as usize;
                *p = glam::Vec3::from_slice(layer.positions.get(j..j + 3)?).as_dvec3();
            }
            triangles.push(xyz);
        }
    }
    let (slab, surface) = bim_core::surface::recover(&triangles, role)?;
    Some((slab, Some(Box::new(surface))))
}

fn horizontal(model: &Model, ranges: &[Range], role: SlabRole) -> Option<PlanarDef> {
    let mut caps = BTreeMap::<i64, BTreeSet<Edge>>::new();
    for &(k, start, count) in ranges {
        let layer = model.layers.get(k)?;
        if count % 3 != 0 {
            return None;
        }
        for triangle in layer
            .indices
            .get(start as usize..start as usize + count as usize)?
            .chunks_exact(3)
        {
            let mut points = [[0; 2]; 3];
            let mut heights = [0; 3];
            for (j, &i) in triangle.iter().enumerate() {
                let first = 3 * i as usize;
                let p = layer.positions.get(first..first + 3)?;
                if !p.iter().all(|v| v.is_finite()) {
                    return None;
                }
                let [x, y, z] = [p[0], p[1], p[2]].map(|v| (v as f64 * SCALE).round() as i64);
                heights[j] = z;
                points[j] = [x, y];
                caps.entry(z).or_default();
                if caps.len() > 2 {
                    return None;
                }
            }
            if heights != [heights[0]; 3] {
                continue;
            }
            let edges = caps.get_mut(&heights[0])?;
            for j in 0..3 {
                let (a, b) = (points[j], points[(j + 1) % 3]);
                let edge = (a.min(b), a.max(b));
                if !edges.insert(edge) {
                    edges.remove(&edge);
                }
            }
        }
    }
    let (bottom, lower) = caps.pop_first()?;
    let (top, upper) = caps.pop_first()?;
    let loops = rings(upper)?;
    if rings(lower)? != loops {
        return None;
    }
    // The leftmost vertex belongs to the outer ring. Reject disconnected
    // islands, touching boundaries and nested holes before offering a sketch.
    let points = |ring: Vec<Pt>| {
        ring.into_iter()
            .map(|[x, y]| DVec2::new(x as f64, y as f64) / SCALE)
            .collect::<Vec<_>>()
    };
    let mut loops = loops.into_iter().map(points);
    let outline = loops.next()?;
    let holes: Vec<_> = loops.collect();
    if !holes.is_empty() {
        bim_core::Profile::new(outline.clone(), holes.clone()).ok()?;
    }
    Some(PlanarDef {
        form: PlanarForm::Slab {
            outline,
            holes,
            top: top as f64 / SCALE,
            bulges: vec![],
            role,
            slope: None,
        },
        thickness: (top as f64 - bottom as f64) / SCALE,
        openings: Vec::new(),
        build_up: None,
    })
}
