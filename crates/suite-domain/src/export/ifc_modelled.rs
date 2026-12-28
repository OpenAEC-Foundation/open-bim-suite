//! What the IFC writer knows of the elements the Modeller made, from the definitions they keep
//! (`OpenAEC_definition` among their properties): the openings doors and windows make in walls,
//! and the plain extrusions some elements are.
//!
//! Each element is taken back into a model of the kernel, so a door finds the wall it stands in
//! as the kernel finds it. Coordinates are the project's (metres, world), as the elements are
//! shown; the writer checks them against the triangles it was given before it trusts them.

use crate::model::Model;
use bim_core::element::PlanarForm;
use bim_core::{Element, ElementId, Shape, TileGrid};
use glam::{DMat4, DVec2, DVec3};
use std::collections::HashMap;

/// The modelled elements of a model: the kernel's model of them, and which element of the model
/// shown each one is.
pub(super) struct Modelled {
    model: bim_core::Model,
    grid: TileGrid,
    /// The element of the model shown (its id there) of each modelled element.
    shown: HashMap<ElementId, u64>,
    /// The modelled element of each element of the model shown.
    of_shown: HashMap<u64, ElementId>,
}

/// An opening an element of the model shown has: in a wall (`host`), filled by a door or window
/// (`filler`) when one stands in it. `origin` is the middle of its bottom edge on the wall's
/// axis; it runs `width` along `along`, `depth` across the wall (through it, with some to
/// spare) and `height` up.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Void {
    pub host: u64,
    pub filler: Option<u64>,
    pub origin: DVec3,
    pub along: DVec2,
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    /// How much of the wall the opening takes out (m³).
    pub volume: f64,
    /// The element of the model shown that the opening is, when it is one of its own.
    pub by: Option<u64>,
    /// The opening is an element of its own: what it is called and what it is.
    pub own: Option<OwnVoid>,
}

/// An opening that is an element of its own.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct OwnVoid {
    pub name: String,
    pub properties: Vec<(String, String)>,
    /// Its body when it is no box across a wall: with a draft, round, or down through a floor (world).
    pub tapered: Option<bim_core::Solid>,
}

/// A body that is a profile extruded: the profile's outline and holes in the plane of `x` and
/// `y` of the frame at `origin`, extruded `depth` along that frame's `z`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Extrusion {
    pub origin: DVec3,
    pub x: DVec3,
    pub z: DVec3,
    pub outer: Vec<DVec2>,
    pub holes: Vec<Vec<DVec2>>,
    pub depth: f64,
}

impl Extrusion {
    /// Its volume.
    pub fn volume(&self) -> f64 {
        let area = |ring: &[DVec2]| {
            let n = ring.len();
            (0..n).map(|i| ring[i].perp_dot(ring[(i + 1) % n])).sum::<f64>().abs() / 2.0
        };
        (area(&self.outer) - self.holes.iter().map(|h| area(h)).sum::<f64>()) * self.depth
    }

    /// Its lowest and highest corner (world).
    pub fn bounds(&self) -> (DVec3, DVec3) {
        let y = self.z.cross(self.x);
        let mut lo = DVec3::splat(f64::MAX);
        let mut hi = DVec3::splat(f64::MIN);
        for p in &self.outer {
            for along in [0.0, self.depth] {
                let w = self.origin + self.x * p.x + y * p.y + self.z * along;
                lo = lo.min(w);
                hi = hi.max(w);
            }
        }
        (lo, hi)
    }
}

/// A part of a connection, an element of its own in the file: a plate, a bolt, a weld.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Piece {
    /// Its IFC class and its predefined type.
    pub class: &'static str,
    pub kind: &'static str,
    pub name: String,
    /// The key of its material in the project's library.
    pub material: Option<String>,
    /// How many corners its triangles have, and how far it reaches each way.
    pub count: u32,
    pub size: DVec3,
    /// The bolt or the anchor it is.
    pub bolt: Option<bim_library::bolt::Bolt>,
}

impl Piece {
    fn of(part: &bim_core::Part, bolt: Option<bim_library::bolt::Bolt>) -> Option<Piece> {
        use bim_library::bolt::Kind;
        let mesh = bim_core::Mesh::of(&part.solid).ok()?;
        let (lo, hi) = mesh.positions.iter().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let steel = part.material.as_deref() == Some("steel");
        let (class, kind, name) = match (part.class, bolt) {
            (bim_core::bolt::CLASS, Some(b)) => ("IFCMECHANICALFASTENER", if b.kind == Kind::Anchor { "ANCHORBOLT" } else { "BOLT" }, format!("{}{} {}", if b.kind == Kind::Blind { "Blind bolt " } else { "" }, b.name(), b.grade.name())),
            // a peg or a bar in timber; of steel it may be a screw, a nail or a rod
            (bim_core::bolt::CLASS, None) if !steel => ("IFCMECHANICALFASTENER", "DOWEL", "Dowel".to_string()),
            (bim_core::bolt::CLASS, None) => ("IFCMECHANICALFASTENER", "NOTDEFINED", "Fastener".to_string()),
            ("IfcFastener", _) if steel => ("IFCFASTENER", "WELD", "Weld".to_string()),
            ("IfcFastener", _) => ("IFCFASTENER", "NOTDEFINED", "Fastener".to_string()),
            ("IfcPlate", _) => ("IFCPLATE", "NOTDEFINED", "Plate".to_string()),
            _ => ("IFCBUILDINGELEMENTPART", "NOTDEFINED", "Part".to_string()),
        };
        Some(Piece { class, kind, name, material: part.material.clone(), count: mesh.indices.len() as u32, size: hi - lo, bolt })
    }

    /// Its class as IFCX writes it.
    pub fn class_name(&self) -> &'static str {
        match self.class {
            "IFCMECHANICALFASTENER" => "IfcMechanicalFastener",
            "IFCFASTENER" => "IfcFastener",
            "IFCPLATE" => "IfcPlate",
            _ => "IfcBuildingElementPart",
        }
    }

    /// Its diameter and its length, of a bolt or an anchor.
    pub fn bolt_size(&self) -> Option<[f64; 2]> {
        self.bolt.map(|b| [b.d, b.length])
    }

    /// What it says of itself beside its name: of a bolt its class, its standard and what goes
    /// with it.
    pub fn properties(&self) -> Vec<(String, String)> {
        let Some(b) = self.bolt else { return Vec::new() };
        let with = |count: usize, standard: &str| if count == 0 || standard.is_empty() { String::new() } else { format!("{count} × {standard}") };
        [("Grade", b.grade.name().to_string()), ("Standard", b.standard().to_string()), ("Nuts", with(b.nuts(), b.nut_standard())), ("Washers", with(b.washer_count(), b.washer_standard())), ("Weight", format!("{:.3} kg", b.weight()))]
            .into_iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, v)| (k.to_string(), v))
            .collect()
    }
}

/// What the building services of a model are in IFC: the ports of its elements, which of them are
/// connected, and the systems. The elements are those of the model shown.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Services {
    pub ports: Vec<Port>,
    /// The connected ports, by their place in the list.
    pub pairs: Vec<(usize, usize)>,
    pub systems: Vec<DistributionSystem>,
}

/// A port of an element (world).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Port {
    pub of: u64,
    pub at: DVec3,
    /// Its predefined type and that of its system.
    pub kind: &'static str,
    pub system: &'static str,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct DistributionSystem {
    pub name: String,
    pub kind: &'static str,
    pub members: Vec<u64>,
}

/// What an element of the model shown is cut away for: an opening as the shared schema has it, a
/// block of `size` (along x, through what it is cut in along y, and along z) from the zero of
/// `place` (world).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Hole {
    pub host: u64,
    /// The doors and windows in it.
    pub fills: Vec<u64>,
    /// The opening element that it is, where it is one: that has its own shape.
    pub own: Option<u64>,
    pub place: DMat4,
    pub size: DVec3,
}

/// The modelled elements of `model`, or none when it has none.
pub(super) fn read(model: &Model) -> Option<Modelled> {
    let key = crate::export::ifcx::DEFINITION;
    let grid = TileGrid::default();
    let mut kernel = bim_core::Model::new(grid);
    let (mut shown, mut of_shown) = (HashMap::new(), HashMap::new());
    for (&id, props) in &model.props {
        if !props.contains(key) {
            continue;
        }
        let Some(definition) = model.element_props(id).into_iter().find(|(k, _)| k == key).map(|(_, v)| v) else { continue };
        let Ok(definitions) = serde_json::from_str::<Vec<Element>>(&definition) else { continue };
        // the element's own definition first, then the connections it is the primary member of
        let mut definitions = definitions.into_iter();
        let Some(element) = definitions.next() else { continue };
        shown.insert(element.id, id);
        of_shown.insert(id, element.id);
        kernel.insert(element);
        for joint in definitions {
            kernel.insert(joint);
        }
    }
    // what the user says of its systems: their names go with them
    let said = model.project.types.iter().find_map(|node| node["attributes"].get(crate::export::ifcx::SYSTEMS));
    if let Some(systems) = said.and_then(|said| serde_json::from_value(said.clone()).ok()) {
        kernel.keep_systems(systems);
    }
    (!shown.is_empty()).then_some(Modelled { model: kernel, grid, shown, of_shown })
}

impl Modelled {
    /// The openings of the walls: each opening a wall's definition gives and each one a door or
    /// window standing in it makes, the latter filled by it.
    pub fn voids(&self) -> Vec<Void> {
        let mut out = Vec::new();
        // (in a tilted wall and one along an arc they stand askew: it is written with its holes in it)
        for wall in self.model.iter().filter(|e| e.tilt.is_none() && e.arc().is_none()) {
            let Some(&host) = self.shown.get(&wall.id) else { continue };
            let Shape::Planar(p) = wall.shape_in_project(&self.grid) else { continue };
            let PlanarForm::Wall { start, end, base, .. } = p.form else { continue };
            let Some(along) = (end - start).try_normalize() else { continue };
            let thickness = p.total_thickness();
            // the doors and windows that could stand in it, where they stand
            let fillers: Vec<(u64, DVec2, f64)> = self
                .model
                .iter()
                .filter_map(|e| match e.shape_in_project(&self.grid) {
                    Shape::Point(d) if matches!(d.opening, Some(bim_core::OpeningKind::Door | bim_core::OpeningKind::Window)) => Some((*self.shown.get(&e.id)?, d.at.truncate(), d.size.x)),
                    _ => None,
                })
                .collect();
            let cut = self.model.cutting_openings(wall).into_iter().map(|(id, o)| (Some(id), o));
            for (by, opening) in p.openings.iter().map(|o| (None, *o)).chain(cut) {
                let void = by.filter(|id| self.model.is_void(*id)).and_then(|id| self.model.get(id));
                let middle = start + along * (opening.along + opening.width / 2.0);
                // the one standing in it: its middle on the wall's axis where the opening's is
                let filler = fillers.iter().find(|(_, at, width)| {
                    let from = *at - start;
                    let off = (from.dot(along) - (opening.along + opening.width / 2.0)).abs();
                    // (what stands in an opening of its own is smaller than it)
                    let fits = if void.is_some() { off + width / 2.0 <= opening.width / 2.0 + 1e-6 } else { off < 1e-6 && (width - opening.width).abs() < 1e-6 };
                    fits && from.perp_dot(along).abs() <= thickness / 2.0 + 0.1
                });
                let own = void.and_then(|e| self.own_void(e, wall, thickness));
                let volume = match void.and_then(|e| e.void_form().map(|f| (e, f))) {
                    Some((e, form)) if form.round => self.model.void_solid(e.id, wall, 0.0).map_or(0.0, |s| s.volume()),
                    // between its clear opening and its wide face, no lower than the wall
                    Some((e, form)) => match &e.shape {
                        Shape::Point(d) => {
                            let sill = opening.sill + if opening.sill > 0.0 { form.draft } else { 0.0 };
                            let area = |t: f64| (d.size.x + 2.0 * form.draft * t) * (d.size.z + form.draft * t + (form.draft * t).min(sill));
                            thickness / 6.0 * (area(0.0) + 4.0 * area(0.5) + area(1.0))
                        }
                        _ => 0.0,
                    },
                    None => opening.width * opening.height * thickness,
                };
                out.push(Void {
                    host,
                    filler: filler.map(|f| f.0),
                    origin: middle.extend(base + opening.sill),
                    along,
                    width: opening.width,
                    depth: thickness + 0.1,
                    height: opening.height,
                    volume,
                    by: void.and_then(|e| self.shown.get(&e.id).copied()),
                    own,
                });
            }
        }
        // those that go down through a level floor (a sloping one is written with its holes in it)
        let level = |e: &Element| !matches!(&e.shape, Shape::Planar(p) if matches!(&p.form, PlanarForm::Slab { slope: Some(s), .. } if s.angle.abs() > 1e-9));
        for slab in self.model.iter().filter(|e| e.tilt.is_none() && level(e)) {
            let Some(&host) = self.shown.get(&slab.id) else { continue };
            for id in self.model.floor_voids(slab) {
                let Some(e) = self.model.get(id) else { continue };
                let (Shape::Point(p), Some(solid)) = (e.shape_in_project(&self.grid), self.model.void_solid(id, slab, 0.0)) else { continue };
                // (a shaft goes on past this floor: here it is what it takes out of it)
                let (foot, deep) = match slab.shape_in_project(&self.grid) {
                    Shape::Planar(s) => match s.form {
                        PlanarForm::Slab { top, .. } => (top - s.total_thickness(), s.total_thickness()),
                        _ => (p.at.z, p.size.z),
                    },
                    _ => (p.at.z, p.size.z),
                };
                out.push(Void {
                    host,
                    filler: None,
                    origin: p.at.truncate().extend(foot),
                    along: DVec2::from_angle(p.rotation),
                    width: p.size.x,
                    depth: p.size.y,
                    height: deep,
                    volume: solid.volume(),
                    by: self.shown.get(&id).copied(),
                    own: self.own_void(e, slab, deep),
                });
            }
        }
        out.sort_by_key(|v| (v.host, v.filler));
        out
    }

    /// The openings of its walls, framed walls and floors, by what they are cut in. An opening
    /// element is told of once, with the first it is cut in, unless it is a plain block, which is
    /// one in each. In what is tilted they are tilted with it; in a wall along an arc each is square
    /// to the arc where it is, and in a sloping floor it reaches from the lowest of the underside to
    /// the highest of the top there.
    pub fn holes(&self) -> Vec<Hole> {
        let mut out: Vec<Hole> = Vec::new();
        let mut told = std::collections::HashSet::new();
        let mut hosts: Vec<(u64, &Element)> = self.model.iter().filter_map(|e| Some((*self.shown.get(&e.id)?, e))).collect();
        hosts.sort_by_key(|host| host.0);
        for (host, element) in hosts {
            let tilted = |place: DMat4| element.tilt.map_or(place, |t| DMat4::from_rotation_translation(t.turn, t.shift) * place);
            let arc = element.arc();
            // whether what is cut by `id` is said by a block of its own, by its element, or not
            let mut said = |id: ElementId| -> Option<Option<u64>> {
                let Some(form) = self.model.get(id).and_then(|e| e.void_form()) else { return Some(None) };
                if told.insert(id) {
                    return self.shown.get(&id).map(|own| Some(*own));
                }
                (!form.round && form.draft == 0.0).then_some(None)
            };
            let (start, end, base, thickness, given) = match element.shape_in_project(&self.grid) {
                Shape::Planar(p) => {
                    let thickness = p.total_thickness();
                    match p.form {
                        PlanarForm::Wall { start, end, base, .. } => (start, end, base, thickness, p.openings),
                        PlanarForm::Slab { .. } => {
                            for id in self.model.floor_voids(element) {
                                let Some(void) = self.model.get(id) else { continue };
                                let (Shape::Point(p), Some((top, thickness))) = (void.shape_in_project(&self.grid), self.model.slab_through(element, void)) else { continue };
                                let top = top + self.grid.origin(element.tile).z;
                                let Some(own) = said(id) else { continue };
                                let (x, y) = (DVec2::from_angle(p.rotation).extend(0.0), DVec3::Z);
                                let z = x.cross(y);
                                let at = p.at.truncate().extend(top - thickness) - x * p.size.x / 2.0 - z * p.size.y / 2.0;
                                out.push(Hole { host, fills: Vec::new(), own, place: tilted(DMat4::from_cols(x.extend(0.0), y.extend(0.0), z.extend(0.0), at.extend(1.0))), size: DVec3::new(p.size.x, thickness, p.size.y) });
                            }
                            continue;
                        }
                        _ => continue,
                    }
                }
                Shape::System(s) if !s.lies() => (s.start, s.end, s.base, s.member.max_element(), s.openings),
                _ => continue,
            };
            let Some(along) = (end - start).try_normalize() else { continue };
            // what stands in it, but the opening elements themselves
            let standing: Vec<_> = self.model.hosted_openings(element).into_iter().filter(|(id, _)| !self.model.is_void(*id)).collect();
            let cut = self.model.cutting_openings(element).into_iter().map(|(id, o)| (Some(id), o));
            for (by, o) in given.into_iter().map(|o| (None, o)).chain(cut) {
                let Some(own) = by.map_or(Some(None), &mut said) else { continue };
                let within = |f: &bim_core::element::Opening| f.along > o.along - 1e-6 && f.along + f.width < o.along + o.width + 1e-6 && f.sill > o.sill - 1e-6 && f.sill + f.height < o.sill + o.height + 1e-6;
                let mut fills: Vec<u64> = standing.iter().filter(|(_, f)| within(f)).filter_map(|(id, _)| self.shown.get(id).copied()).collect();
                fills.sort_unstable();
                // (along an arc: in the straight wall that runs there as it does)
                let (start, along) = arc.map_or((start, along), |arc| {
                    let (start, along) = arc.line_at(o.along + o.width / 2.0);
                    (start + self.grid.origin(element.tile).truncate(), along)
                });
                let at = (start + along * o.along - along.perp() * thickness / 2.0).extend(base + o.sill);
                let place = DMat4::from_cols(along.extend(0.0).extend(0.0), along.perp().extend(0.0).extend(0.0), glam::DVec4::Z, at.extend(1.0));
                out.push(Hole { host, fills, own, place: tilted(place), size: DVec3::new(o.width, thickness, o.height) });
            }
        }
        out
    }

    /// Its building services. Where a service has several systems that are not connected, they
    /// are numbered. A connection between two ports is left out when an element of it is not shown.
    pub fn services(&self) -> Services {
        let found = self.model.service_ports();
        let mut services = Services::default();
        let mut place = vec![None; found.ports.len()];
        for (k, port) in found.ports.iter().enumerate() {
            let Some(&of) = self.shown.get(&port.element) else { continue };
            let kind = match port.role {
                bim_core::LinearRole::Duct => "DUCT",
                bim_core::LinearRole::Pipe => "PIPE",
                bim_core::LinearRole::CableTray => "CABLECARRIER",
                _ => "NOTDEFINED",
            };
            place[k] = Some(services.ports.len());
            services.ports.push(Port { of, at: port.at, kind, system: port.service.map_or("NOTDEFINED", |s| s.ifc_system()) });
        }
        services.pairs = found.pairs.iter().filter_map(|(a, b)| Some((place[*a]?, place[*b]?))).collect();
        let systems = self.model.service_systems();
        for (k, (service, members)) in systems.iter().enumerate() {
            let same = |all: &[(bim_core::Service, Vec<ElementId>)]| all.iter().filter(|(s, _)| s == service).count();
            let name = if same(&systems) > 1 { format!("{} {}", service.name(), same(&systems[..=k])) } else { service.name().to_string() };
            let own = self.model.named_system(*service, members).map(|s| s.name.trim()).filter(|name| !name.is_empty());
            let name = own.map_or(name, str::to_string);
            let members = members.iter().filter_map(|id| self.shown.get(id).copied()).collect();
            services.systems.push(DistributionSystem { name, kind: service.ifc_system(), members });
        }
        services
    }

    /// The parts of element `id` of the model shown in the order it is drawn, when it is a
    /// connection made of several (an assembly of plates, bolts and welds); none for any other.
    /// The bars it puts in the concrete are drawn apart, and are not among them.
    pub fn pieces(&self, id: u64) -> Vec<Piece> {
        let Some(element) = self.of_shown.get(&id).and_then(|id| self.model.get(*id)) else { return Vec::new() };
        if !matches!(element.shape, Shape::Connection(_)) || element.class() != "IfcElementAssembly" {
            return Vec::new();
        }
        let mut parts = self.model.evaluate(element.id).unwrap_or_default();
        parts.retain(|p| p.class != bim_core::reinforcement::BAR_CLASS);
        let fasteners: Vec<&bim_core::Solid> = parts.iter().filter(|p| p.class == bim_core::bolt::CLASS).map(|p| &p.solid).collect();
        let mut bolts = bim_core::bolt::matched(&fasteners, &self.model.bolts(element.id)).into_iter();
        let pieces: Vec<Piece> = parts.iter().filter_map(|p| Piece::of(p, if p.class == bim_core::bolt::CLASS { bolts.next().flatten() } else { None })).collect();
        if pieces.len() > 1 { pieces } else { Vec::new() }
    }

    /// [`Self::pieces`] of element `id`, drawn as `count` corners from `first` on in `layer`: each
    /// with its own first corner and how many it has. None when its definition is not what is shown.
    pub fn pieces_drawn(&self, layer: &crate::model::Layer, id: u64, first: u32, count: u32) -> Vec<(Piece, u32, u32)> {
        // in a file it is a millimetre or so off, by the single precision of what is drawn
        const NEAR: f64 = 0.002;
        let pieces = self.pieces(id);
        if pieces.iter().map(|p| p.count).sum::<u32>() != count {
            return Vec::new();
        }
        let mut at = first;
        let mut out = Vec::with_capacity(pieces.len());
        for piece in pieces {
            let corners = layer.indices.get(at as usize..(at + piece.count) as usize).unwrap_or_default().iter().filter_map(|i| layer.positions.get(3 * *i as usize..3 * *i as usize + 3));
            let (lo, hi) = corners.map(|p| DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64)).fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)));
            if !(hi - lo).abs_diff_eq(piece.size, NEAR) {
                return Vec::new();
            }
            let count = piece.count;
            out.push((piece, at, count));
            at += count;
        }
        out
    }

    /// The driving zones that have piles, each with those: elements of the model shown.
    pub fn zones(&self) -> Vec<(u64, Vec<u64>)> {
        let shown = |id: ElementId| self.shown.get(&id).copied();
        let mut all: Vec<(u64, Vec<u64>)> = self
            .model
            .iter()
            .filter(|e| e.is_zone())
            .filter_map(|e| Some((shown(e.id)?, self.model.piles_of_zone(e.id).into_iter().filter_map(|(pile, _)| shown(pile)).collect())))
            .filter(|(_, piles): &(u64, Vec<u64>)| !piles.is_empty())
            .collect();
        all.sort_unstable();
        all
    }

    /// What opening element `e` in `wall` is besides a hole.
    fn own_void(&self, e: &Element, wall: &Element, thickness: f64) -> Option<OwnVoid> {
        let form = e.void_form()?;
        let Shape::Point(p) = &e.shape else { return None };
        let origin = self.grid.origin(wall.tile);
        let tapered = (form.draft > 0.0 || form.round || form.lying).then(|| self.model.void_solid(e.id, wall, 0.05)).flatten().map(|s| s.translated(origin));
        let mm = |v: f64| crate::document::millimetres_text(v, 1);
        // (across a floor its other size lies in plan)
        let mut properties = if form.round { vec![("Diameter".to_string(), mm(p.size.x))] } else { vec![("Width".to_string(), mm(p.size.x)), ("Height".to_string(), mm(if form.lying { p.size.y } else { p.size.z }))] };
        properties.extend([("Length".to_string(), mm(thickness)), ("Draft".to_string(), mm(form.draft))]);
        if form.draft > 0.0 {
            properties.push(("WideSide".to_string(), match (form.lying, form.left) { (false, true) => "interior", (false, false) => "exterior", (true, true) => "underside", (true, false) => "top" }.to_string()));
        }
        if let Some(frame) = form.around.and_then(|id| self.model.get(id)) {
            properties.extend([("Clearance".to_string(), mm(form.clearance)), ("Follows".to_string(), frame.name.clone())]);
        }
        Some(OwnVoid { name: e.name.clone(), properties, tapered })
    }

    /// How long run `id` is along the way it goes (see [`bim_core::Model::run_length`]).
    pub fn run_length(&self, id: bim_core::ElementId) -> Option<f64> {
        self.model.run_length(id)
    }

    /// The extrusion element `id` of the model shown is, when its definition is one before any
    /// joint, cut or opening: a straight wall, a level slab with straight edges, or a member
    /// (column, beam, brace) of one profile. The writer uses it only when it is what is shown.
    pub fn extrusion(&self, id: u64) -> Option<Extrusion> {
        let element = self.model.get(*self.of_shown.get(&id)?).filter(|e| e.tilt.is_none() && e.arc().is_none())?;
        match element.shape_in_project(&self.grid) {
            Shape::Planar(p) => match &p.form {
                PlanarForm::Wall { start, end, base, height } => {
                    let length = start.distance(*end);
                    let along = (*end - *start).try_normalize()?;
                    let t = p.total_thickness();
                    let rect = vec![DVec2::new(0.0, -t / 2.0), DVec2::new(length, -t / 2.0), DVec2::new(length, t / 2.0), DVec2::new(0.0, t / 2.0)];
                    Some(Extrusion { origin: start.extend(*base), x: along.extend(0.0), z: DVec3::Z, outer: rect, holes: Vec::new(), depth: *height })
                }
                PlanarForm::Slab { outline, holes, top, bulges, slope, .. } => {
                    if slope.is_some() || bulges.iter().any(|b| b.abs() > 1e-12) || outline.len() < 3 {
                        return None;
                    }
                    let t = p.total_thickness();
                    Some(Extrusion { origin: DVec3::new(0.0, 0.0, top - t), x: DVec3::X, z: DVec3::Z, outer: outline.clone(), holes: holes.clone(), depth: t })
                }
                _ => None,
            },
            Shape::Linear(l) if element.hairpin_leg().is_none() => {
                let (axes, length) = bim_core::element::linear_axes(&l).ok()?;
                let profile = l.profile.profile().ok()?;
                Some(Extrusion { origin: axes.origin, x: axes.x, z: axes.z, outer: profile.outer().to_vec(), holes: profile.holes().to_vec(), depth: length })
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rectangle_extruded_knows_its_volume_and_where_it_reaches() {
        let e = Extrusion {
            origin: DVec3::new(1.0, 2.0, 0.0),
            x: DVec3::Y,
            z: DVec3::Z,
            outer: vec![DVec2::new(0.0, -0.1), DVec2::new(4.0, -0.1), DVec2::new(4.0, 0.1), DVec2::new(0.0, 0.1)],
            holes: Vec::new(),
            depth: 3.0,
        };
        assert!((e.volume() - 4.0 * 0.2 * 3.0).abs() < 1e-12);
        // along y from (1, 2): x is across, from 0.9 to 1.1
        let (lo, hi) = e.bounds();
        assert!(lo.abs_diff_eq(DVec3::new(0.9, 2.0, 0.0), 1e-12) && hi.abs_diff_eq(DVec3::new(1.1, 6.0, 3.0), 1e-12), "{lo} {hi}");
    }
}
