//! The modelled elements as a model the viewer shows: a layer per class, each element's mesh,
//! colour and properties, kept between changes for what did not change.

use super::*;

/// The colour of what belongs to a service (sRGB): supply warm or fresh, return and waste dull.
pub(super) fn service_colour(service: bim_core::Service) -> [f32; 3] {
    use bim_core::Service as S;
    match service {
        S::SupplyAir => [0.30, 0.58, 0.90],
        S::ReturnAir => [0.80, 0.50, 0.72],
        S::ExhaustAir => [0.56, 0.70, 0.36],
        S::HeatingSupply => [0.86, 0.26, 0.22],
        S::HeatingReturn => [0.24, 0.36, 0.72],
        S::ColdWater => [0.30, 0.74, 0.86],
        S::HotWater => [0.94, 0.52, 0.20],
        S::Waste => [0.52, 0.42, 0.32],
        S::RainWater => [0.28, 0.62, 0.58],
        S::Gas => [0.92, 0.82, 0.24],
        S::FireWater => [0.80, 0.16, 0.14],
        S::Power => [0.88, 0.72, 0.28],
        S::Data => [0.58, 0.46, 0.80],
    }
}

/// How much of the way to white the colour of insulation is from that of what it is round.
const PALER: f32 = 0.55;

/// The colour of a layer of modelled elements, by IFC class (sRGB).
pub(super) fn class_colour(class: &str) -> [f32; 3] {
    match class {
        "IfcWall" => [0.86, 0.84, 0.80],
        "IfcSlab" => [0.70, 0.70, 0.72],
        "IfcRoof" => [0.66, 0.42, 0.36],
        "IfcCovering" => [0.93, 0.93, 0.90],
        "IfcColumn" | "IfcBeam" => [0.55, 0.62, 0.72],
        "IfcMember" => [0.45, 0.47, 0.52],
        "IfcPlate" => [0.62, 0.80, 0.92],
        "IfcCurtainWall" => [0.62, 0.80, 0.92],
        "IfcDoor" => [0.72, 0.55, 0.38],
        "IfcWindow" => [0.95, 0.95, 0.93],
        "IfcOpeningElement" => [0.90, 0.78, 0.45],
        "IfcVirtualElement" => [0.59, 0.71, 0.80],
        "IfcDuctSegment" | "IfcDuctFitting" => [0.45, 0.68, 0.86],
        "IfcPipeSegment" | "IfcPipeFitting" => [0.36, 0.66, 0.42],
        "IfcCableCarrierSegment" | "IfcCableCarrierFitting" => [0.88, 0.72, 0.28],
        // a stair as concrete is
        "IfcStair" => [0.74, 0.74, 0.72],
        "IfcSpaceHeater" | "IfcSanitaryTerminal" => [0.94, 0.94, 0.95],
        // steel cast into concrete
        "IfcDiscreteAccessory" => [0.52, 0.55, 0.60],
        "IfcBoiler" | "IfcPump" | "IfcFan" | "IfcUnitaryEquipment" | "IfcTank" | "IfcValve" | "IfcFlowMeter" | "IfcFireSuppressionTerminal" | "IfcDamper" | "IfcDuctSilencer" | "IfcElectricDistributionBoard" | "IfcEnergyConversionDevice" | "IfcWasteTerminal" => [0.72, 0.74, 0.78],
        "IfcAirTerminal" | "IfcOutlet" | "IfcSwitchingDevice" | "IfcUnitaryControlElement" | "IfcSensor" | "IfcController" | "IfcLightFixture" => [0.90, 0.90, 0.86],
        _ => [0.90, 0.60, 0.30],
    }
}

/// Between the class of an element and the class of the parts it shows on a layer of their own:
/// the Layers tab lists those under the class, which switches them together.
pub(super) const SUB_LAYER: &str = crate::app::LAYER_GROUP;

/// The viewer model of modelled elements: one layer per IFC class, every element's parts as its
/// triangles (each part in the colour of its own class: a curtain wall's members and panels), its
/// definition as its properties. A refused element shows nothing.
/// `levels` names the levels by path.
/// A part of a layered element has the colour of its layer's material in `library`.
pub fn viewer_model(model: &bim_core::Model, levels: &[(String, String)], library: &bim_library::Library) -> Model {
    let ViewerLayers { layers, props, parts, assemblies, bars, symbolised } = viewer_layers(model, levels, library);
    let mut built = Model::of_ready(PathBuf::from("model.ifcx"), "IFCX", layers, props);
    built.project.symbolised = symbolised;
    built.project.parts = parts;
    built.project.assemblies = assemblies;
    built.project.bars = bars;
    built.project.part_materials = crate::hatching::part_materials(library);
    built.project.cut_patterns = crate::hatching::library_patterns(library);
    built
}

/// The layers of the model shown: one per class, each element with its properties; and the
/// parts of the elements that are of several materials (see `ProjectData::parts`): the layer,
/// the first index and the index count of each part, and its material in the library's order.
/// And the assemblies of the framed systems (see `ProjectData::assemblies`): the parts of such
/// a system are drawn assembly by assembly. And the runs of reinforcing bars (see
/// `ProjectData::bars`).
#[derive(Default)]
pub struct ViewerLayers {
    pub layers: Vec<crate::model::Ready>,
    /// The properties of the elements.
    pub props: std::collections::HashMap<u64, String>,
    pub parts: Vec<(usize, u32, u32, u32)>,
    pub assemblies: Vec<crate::model::Assembly>,
    pub bars: Vec<(usize, u32, u32)>,
    pub symbolised: Vec<(usize, u32, u32)>,
}

pub(super) fn viewer_layers(model: &bim_core::Model, levels: &[(String, String)], library: &bim_library::Library) -> ViewerLayers {
    viewer_layers_kept(model, levels, library, &mut Kept::default())
}

pub use crate::app::kinds::modeller::base::Shown;

pub use crate::app::kinds::modeller::base::Kept;

/// How many elements must be made again before they are divided over threads: a change of one or
/// a few is made at once.
pub(super) const MANY: usize = 32;

/// Makes what the elements of `model` show that `shown` does not have yet, on several threads
/// where there are many. The browser has one thread: there they are made as they are asked for.
pub(super) fn make_missing(model: &bim_core::Model, levels: &[(String, String)], library: &bim_library::Library, shown: &mut std::collections::HashMap<ElementId, Option<Arc<Vec<Shown>>>>) {
    if cfg!(target_arch = "wasm32") {
        return;
    }
    let missing: Vec<&Element> = model.iter().filter(|e| !shown.contains_key(&e.id)).collect();
    // (a core is left for the window and one for the rest of the computer)
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(2)).clamp(1, 16);
    if missing.len() < MANY || threads < 2 {
        return;
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let made: Vec<Vec<(ElementId, Option<Arc<Vec<Shown>>>)>> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut made = Vec::new();
                    while let Some(element) = missing.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        made.push((element.id, shown_element(model, element, levels, library).map(Arc::new)));
                    }
                    made
                })
            })
            .collect();
        workers.into_iter().map(|w| w.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    shown.extend(made.into_iter().flatten());
}

/// The members whose linear type has another code or says another thing for a delivery in `now`
/// than it had in `before`; `None` when
/// the libraries differ in more than their linear types.
pub(super) fn recoded_members(model: &bim_core::Model, before: &bim_library::Library, now: &bim_library::Library) -> Option<Vec<ElementId>> {
    let but_for = bim_library::Library { linear_types: now.linear_types.clone(), ..before.clone() };
    if but_for != *now {
        return None;
    }
    let mut same: std::collections::HashMap<String, bool> = Default::default();
    let changed = |e: &&Element| match &e.shape {
        Shape::Linear(l) => !*same.entry(l.profile.name()).or_insert_with(|| {
            let of = |library| linear_type_of(e, library).map(|t| (t.nlsfb(), t.material.clone(), t.delivery_properties()));
            of(before) == of(now)
        }),
        _ => false,
    };
    Some(model.iter().filter(changed).map(|e| e.id).collect())
}

/// As `viewer_layers`, making again only what changed since `kept` was made, and keeping what
/// is shown now in it.
#[allow(clippy::type_complexity)]
pub(super) fn viewer_layers_kept(model: &bim_core::Model, levels: &[(String, String)], library: &bim_library::Library, kept: &mut Kept) -> ViewerLayers {
    let same = kept.levels == levels && kept.library.as_ref() == Some(library);
    // of a linear type an element shows its code alone (its profile is the element's own): while
    // one is typed at, only the members whose code it changes are made again
    let recoded = kept.library.as_ref().filter(|_| !same && kept.levels == levels).and_then(|before| recoded_members(model, before, library));
    let (touched, mut said) = kept.model.as_ref().filter(|_| same || recoded.is_some()).and_then(|before| model.touched_and_said_since(before)).map_or((None, Default::default()), |(touched, said)| (Some(touched), said));
    // the prefab units of a framed system carry its name: that is made again
    let units = |id: &ElementId| kept.shown.get(id).and_then(|s| s.as_ref()).is_none_or(|pieces| pieces.iter().any(|p| !p.assemblies.is_empty()));
    let touched = touched.map(|mut touched| {
        touched.extend(said.iter().filter(|id| units(id)));
        touched
    });
    said.retain(|id| !units(id));
    match (&touched, &kept.model) {
        (Some(touched), Some(before)) => {
            for id in touched {
                kept.shown.remove(id);
            }
            // a zone's properties count its piles and a pile's name its zone: a zone goes with the
            // piles that came into it, left it or changed, and its piles go with a zone that changed
            let mut zones = std::collections::BTreeSet::new();
            for (now, was) in model.differing(before) {
                for e in now.into_iter().chain(was) {
                    if e.is_zone() {
                        zones.insert(e.id);
                        for (pile, _) in model.piles_of_zone(e.id) {
                            kept.shown.remove(&pile);
                        }
                    }
                    zones.extend(e.pile_data().and_then(|pile| pile.zone).map(|link| link.zone));
                    if now.is_none() {
                        kept.shown.remove(&e.id);
                    }
                }
            }
            for zone in zones {
                kept.shown.remove(&zone);
            }
        }
        _ => kept.shown.clear(),
    }
    for id in recoded.iter().flatten() {
        kept.shown.remove(id);
    }
    // what is of a system whose colour changed, or that came into one with a colour or left it
    if let Some(before) = kept.model.as_ref().filter(|before| before.named_systems() != model.named_systems()) {
        let colour = |model: &bim_core::Model, id: ElementId| model.named_system_of(id).and_then(|s| s.colour);
        kept.shown.retain(|id, _| colour(before, *id) == colour(model, *id));
    }
    // of what only something else is said, the solids stay as they are
    let Kept { shown, said: words, .. } = &mut *kept;
    words.retain(|id, _| shown.contains_key(id));
    for id in said {
        let (Some(e), Some(first)) = (model.get(id), shown.get(&id).and_then(|s| s.as_ref()?.first())) else { continue };
        let now = said_anew(model, e, words.get(&id).unwrap_or(&first.props));
        words.insert(id, now);
    }
    if !same {
        kept.levels = levels.to_vec();
        kept.library = Some(library.clone());
        kept.of_library = None;
    }
    kept.model = Some(model.clone());
    // those not kept are made on several threads at once; the order they come in below is that of
    // the model whichever was ready first
    // (what a connection does is asked for by each of its members: worked out once for them all)
    let joins = model.keep_joins();
    make_missing(model, levels, library, &mut kept.shown);
    // with all of them made it is of no more use, and gives its memory back
    let _joins = model.iter().any(|e| !kept.shown.contains_key(&e.id)).then_some(joins);
    let has_rebar_areas = model.iter().any(|e| !e.reinforcement_areas.is_empty());
    // what goes on each layer, in the order of the model. The bars elements carry in their
    // concrete are on a layer of their own for each kind of element, and loose bars on the last:
    // so the bars go on and off apart from the concrete, and a change to a beam's bars leaves
    // those of the piles and the walls as they are
    type Pieces = Vec<(ElementId, Arc<Vec<Shown>>, usize)>;
    let mut plan: Vec<(&'static str, Option<&'static str>, Pieces)> = Vec::new();
    let mut of_bars: Vec<(&'static str, Pieces)> = Vec::new();
    let mut loose: Pieces = Vec::new();
    let mut props: std::collections::HashMap<u64, String> = std::collections::HashMap::with_capacity(model.len());
    for element in model.iter() {
        let shown = kept.shown.entry(element.id).or_insert_with(|| shown_element(model, element, levels, library).map(Arc::new));
        let Some(pieces) = shown else { continue };
        for (i, piece) in pieces.iter().enumerate() {
            let on = if piece.class == bim_core::reinforcement::BAR_CLASS && element.class() == piece.class {
                &mut loose
            } else if piece.class == bim_core::reinforcement::BAR_CLASS {
                let k = of_bars.iter().position(|p| p.0 == element.class()).unwrap_or_else(|| {
                    of_bars.push((element.class(), Vec::new()));
                    of_bars.len() - 1
                });
                &mut of_bars[k].1
            } else {
                let k = plan.iter().position(|p| (p.0, p.1) == (piece.class, piece.part)).unwrap_or_else(|| {
                    plan.push((piece.class, piece.part, Vec::new()));
                    plan.len() - 1
                });
                &mut plan[k].2
            };
            on.push((element.id, pieces.clone(), i));
            if !piece.props.is_empty() {
                let own = kept.said.get(&element.id).unwrap_or(&piece.props);
                props.insert(element.id.0, kept.told.get(&element.id).map_or_else(|| own.clone(), |told| with_told(own, told)));
            }
        }
    }
    let carried = !of_bars.is_empty();
    plan.extend(of_bars.into_iter().map(|(class, of)| (class, Some(bim_core::reinforcement::BAR_CLASS), of)));
    if !loose.is_empty() {
        plan.push((bim_core::reinforcement::BAR_CLASS, None, loose));
    }
    let mut before = std::mem::take(&mut kept.layers);
    type Coming<'a> = Box<dyn FnOnce() -> crate::app::kinds::modeller::base::KeptLayer + Send + 'a>;
    let coming: Vec<Coming<'_>> = plan
        .into_iter()
        .map(|(class, part, of)| -> Coming<'_> {
            let name = part.map_or_else(|| class.to_string(), |part| format!("{class}{SUB_LAYER}{part}"));
            // loose bars alone start switched off, as before
            let hidden = class == bim_core::reinforcement::BAR_CLASS && !has_rebar_areas && !carried;
            match before.iter().position(|l| l.is_of(&name, hidden, &of)) {
                Some(same) => {
                    let same = before.swap_remove(same);
                    Box::new(move || same)
                }
                None => Box::new(move || layer_of(name, class_colour(part.unwrap_or(class)), hidden, of)),
            }
        })
        .collect();
    kept.layers = at_once(coming);
    let mut made = ViewerLayers { props, ..Default::default() };
    for (k, l) in kept.layers.iter().enumerate() {
        made.layers.push(l.ready.clone());
        made.parts.extend(l.parts.iter().map(|&(first, count, material)| (k, first, count, material)));
        made.assemblies.extend(l.assemblies.iter().map(|a| crate::model::Assembly { layer: k, ..a.clone() }));
        made.bars.extend(l.bars.iter().map(|&(first, count)| (k, first, count)));
        made.symbolised.extend(l.symbolised.iter().map(|&(first, count)| (k, first, count)));
    }
    made.parts.sort_unstable();
    made.assemblies.sort_by_key(|a| (a.layer, a.first));
    made.bars.sort_unstable();
    made.symbolised.sort_unstable();
    made
}

/// The properties `own` with those `told` before them: one the element has itself goes over one that
/// was worked out.
fn with_told(own: &str, told: &[(&'static str, String)]) -> String {
    let Some(rest) = own.strip_prefix('{') else { return own.to_string() };
    let quoted = |text: &str| serde_json::Value::from(text).to_string();
    told.iter().map(|(key, value)| format!("{}:{},", quoted(key), quoted(value))).fold(String::from("{"), |all, one| all + &one) + rest
}

/// What each of `work` gives, in its order: each on a thread of its own where there are several
/// (the browser has one).
pub(super) fn at_once<T: Send>(work: Vec<Box<dyn FnOnce() -> T + Send + '_>>) -> Vec<T> {
    if cfg!(target_arch = "wasm32") || work.len() < 2 {
        return work.into_iter().map(|w| w()).collect();
    }
    std::thread::scope(|scope| {
        let under_way: Vec<_> = work.into_iter().map(|w| scope.spawn(w)).collect();
        under_way.into_iter().map(|w| w.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    })
}

/// The pieces `of` put together in one layer.
pub(super) fn layer_of(name: String, color: [f32; 3], hidden: bool, of: Vec<(ElementId, Arc<Vec<Shown>>, usize)>) -> crate::app::kinds::modeller::base::KeptLayer {
    let mut layer = Layer { name: name.clone(), color, hidden, ..Layer::default() };
    let sum = |n: fn(&Shown) -> usize| of.iter().map(|(_, pieces, i)| n(&pieces[*i])).sum::<usize>();
    layer.positions.reserve_exact(sum(|s| s.positions.len()));
    layer.normals.reserve_exact(sum(|s| s.normals.len()));
    layer.indices.reserve_exact(sum(|s| s.indices.len()));
    let mut colours = Vec::with_capacity(sum(|s| s.colours.len()));
    let (mut parts, mut assemblies, mut bars, mut symbolised) = (Vec::new(), Vec::new(), Vec::<(u32, u32)>::new(), Vec::new());
    for (id, pieces, i) in &of {
        let shown = &pieces[*i];
        let first = layer.indices.len() as u32;
        let base = (layer.positions.len() / 3) as u32;
        layer.positions.extend_from_slice(&shown.positions);
        layer.normals.extend_from_slice(&shown.normals);
        colours.extend_from_slice(&shown.colours);
        layer.indices.extend(shown.indices.iter().map(|i| i + base));
        parts.extend(shown.parts.iter().map(|&(part_first, count, material)| (first + part_first, count, material)));
        for &(bar_first, count) in &shown.bars {
            match bars.last_mut() {
                Some(run) if run.0 + run.1 == base + bar_first => run.1 += count,
                _ => bars.push((base + bar_first, count)),
            }
        }
        for &(from, count) in &shown.inside {
            match layer.inside.last_mut() {
                Some(run) if run.0 + run.1 == first + from => run.1 += count,
                _ => layer.inside.push((first + from, count)),
            }
        }
        symbolised.extend(shown.symbol.map(|(symbol_first, count)| (base + symbol_first, count)));
        assemblies.extend(shown.assemblies.iter().map(|a| crate::model::Assembly { first: first + a.first, ..a.clone() }));
        layer.elements.push((id.0, first, shown.indices.len() as u32));
    }
    layer.colors = Some(colours);
    let ready = Model::ready(layer, &mut Default::default());
    crate::app::kinds::modeller::base::KeptLayer { name, hidden, of, ready, parts, assemblies, bars, symbolised }
}

/// How a straight round bar shows: six sides that take the light as a round one does, a third of
/// the vertices its solid has or less, as a building has bars by the hundred thousand. `None`
/// for a solid that is no such bar.
pub(super) fn bar_mesh(solid: &bim_core::Solid) -> Option<Mesh> {
    let n = solid.positions.len() / 2;
    if n < 12 || solid.positions.len() % 2 != 0 || solid.faces.len() != n + 2 || solid.faces.iter().any(|f| f.rings.len() != 1) {
        return None;
    }
    // a prism has the corners of its start and its end by turns
    let corners = |end: usize| solid.positions.iter().skip(end).step_by(2);
    let middles = [0, 1].map(|end| corners(end).sum::<DVec3>() / n as f64);
    let along = (middles[1] - middles[0]).try_normalize()?;
    let out = solid.positions[0] - middles[0];
    let radius = out.length();
    let round = (0..2).all(|end| corners(end).all(|p| {
        let out = *p - middles[end];
        (out.length() - radius).abs() < 1e-3 * radius && out.dot(along).abs() < 1e-3 * radius
    }));
    if !round {
        return None;
    }
    let ends = middles.map(|m| (0..6).map(|i| m + glam::DQuat::from_axis_angle(along, f64::from(i) * std::f64::consts::FRAC_PI_3) * out).collect::<Vec<_>>());
    let mut mesh = Mesh::default();
    for end in 0..2 {
        mesh.positions.extend(&ends[end]);
        mesh.normals.extend(ends[end].iter().map(|p| (*p - middles[end]) / radius));
    }
    for i in 0..6u32 {
        let j = (i + 1) % 6;
        mesh.indices.extend([i, j, j + 6, i, j + 6, i + 6]);
    }
    for (end, normal) in [(0, -along), (1, along)] {
        let first = mesh.positions.len() as u32;
        mesh.positions.extend(&ends[end]);
        mesh.normals.extend([normal; 6]);
        for i in 1..5 {
            mesh.indices.extend(if end == 0 { [first, first + i + 1, first + i] } else { [first, first + i, first + i + 1] });
        }
    }
    Some(mesh)
}

#[cfg(test)]
mod bar_tests;

/// What `element` shows; `None` for one without a body (a connection without parts, one that
/// cannot be made).
pub(super) fn shown_element(model: &bim_core::Model, element: &Element, levels: &[(String, String)], library: &bim_library::Library) -> Option<Vec<Shown>> {
    // the colour the user gave the system of building services it is of
    let of_system = model.named_system_of(element.id).and_then(|s| s.colour).map(|c| c.map(|v| f32::from(v) / 255.0));
    let grid = model.grid;
    let mut parts = model.evaluate(element.id).ok()?;
    if parts.is_empty() {
        return None;
    }
    let planks = structure::floor_planks(model, library, element, &parts);
    // a framed system: its parts in the order of its prefab units, and where each unit ends
    let units = bim_core::system::assemblies(model, element, &parts).unwrap_or_default();
    let mut ends: Vec<usize> = Vec::with_capacity(units.len());
    if !units.is_empty() && units.iter().map(|u| u.parts.len()).sum::<usize>() == parts.len() {
        let mut taken: Vec<Option<bim_core::Part>> = parts.into_iter().map(Some).collect();
        parts = Vec::with_capacity(taken.len());
        for u in &units {
            parts.extend(u.parts.iter().filter_map(|&i| taken[i].take()));
            ends.push(parts.len());
        }
    }
    let empty = |class: &'static str, part: Option<&'static str>| Shown { class, part, positions: Vec::new(), normals: Vec::new(), colours: Vec::new(), indices: Vec::new(), parts: Vec::new(), bars: Vec::new(), inside: Vec::new(), symbol: None, assemblies: Vec::new(), planks: Vec::new(), bolts: Vec::new(), made: Vec::new(), rows: Vec::new(), props: String::new(), volume: 0.0 };
    // (a frame's studs and boards are one wall: only a curtain wall has mullions and panels)
    let system = matches!(&element.shape, Shape::System(s) if s.group() == bim_library::SystemGroup::CurtainWall && s.system_type.as_ref().is_none_or(|t| {
        t.framing.is_none() && t.layers.is_empty() && t.pattern == bim_library::system::Pattern::Stack
    }));
    let mut pieces: Vec<Shown> = Vec::new();
    // of each piece, where the prefab unit under way begins in it
    let mut unit_firsts: Vec<u32> = Vec::new();
    let mut unit = 0;
    let mut from = 0;
    // of several materials: each part is told from the others where it is cut
    // (its reinforcing bars are no part of that: no drawing cuts them)
    let bar = |p: &bim_core::Part| p.class == bim_core::reinforcement::BAR_CLASS;
    let several = parts.iter().filter(|p| !bar(p)).filter_map(|p| p.material.as_deref()).collect::<std::collections::HashSet<_>>().len() > 1;
    let filling = match &element.shape {
        Shape::Point(p) if p.opening.is_some_and(|k| k != bim_core::OpeningKind::Void) && parts.len() > 1 => Some(parts.len() - 1),
        _ => None,
    };
    // a column or a beam of a type: of what the type is made of
    let linear = linear_type_of(element, library);
    // (one with bars in it is of concrete, whatever its profile is called; a pile keeps the
    // colour piles are told by)
    let own = linear.map(|t| t.material.as_str()).or((element.reinforcement.is_some() && element.class() != "IfcPile").then_some("concrete")).and_then(|key| library.material(key));
    let finishes = bim_core::paint::Finishes::of(element, &parts);
    for (n, part) in parts.iter().enumerate() {
        let Some(mesh) = bar(part).then(|| bar_mesh(&part.solid)).flatten().or_else(|| Mesh::of(&part.solid).ok()) else { continue };
        let on = if bar(part) { (bim_core::reinforcement::BAR_CLASS, None) } else { (element.class(), (system || element.is_stop(part)).then_some(part.class)) };
        let at = pieces.iter().position(|s| (s.class, s.part) == on).unwrap_or_else(|| {
            pieces.push(empty(on.0, on.1));
            unit_firsts.push(0);
            pieces.len() - 1
        });
        let shown = &mut pieces[at];
        let part_first = shown.indices.len() as u32;
        // tile-local f64 to the scene's f32, through the tile origin in f64
        let origin = grid.origin(part.tile);
        let base = (shown.positions.len() / 3) as u32;
        if part.class == bim_core::reinforcement::BAR_CLASS && element.class() != bim_core::reinforcement::BAR_CLASS {
            shown.bars.push((base, mesh.positions.len() as u32));
        }
        // what fills a door or a window (the last of its solids, see `opening_solids`)
        if filling == Some(n) {
            shown.symbol = Some((base, mesh.positions.len() as u32));
        }
        let material = match part.material.as_deref() {
            Some(key) => library.material(key),
            None => own.filter(|_| part.class == element.class()),
        };
        // of a service: in its colour, so the systems are told apart
        let plain = of_system.unwrap_or_else(|| element.service.map_or_else(|| class_colour(part.class), service_colour));
        // (insulation too, only paler: what it is of says less than what it is round)
        let round = element.is_insulation(part);
        let plain = if round { plain.map(|c| c + (1.0 - c) * PALER) } else { plain };
        let colour = material.filter(|_| !round).map_or_else(|| plain.map(|c| (c * 255.0).round() as u8), |m| m.colour);
        let bare = [colour[0], colour[1], colour[2], 255];
        match &finishes {
            None => shown.colours.extend(std::iter::repeat_n(bare, mesh.positions.len())),
            Some(finishes) => {
                // a face at a time: its corners follow each other
                let mut last: Option<(DVec3, f64, [u8; 4])> = None;
                for (p, n) in mesh.positions.iter().zip(&mesh.normals) {
                    let away = p.dot(*n);
                    let colour = match last {
                        Some((normal, at, colour)) if normal == *n && (at - away).abs() < 1e-6 => colour,
                        _ => finishes.at(*p, *n).and_then(|(_, key)| library.material(key)).map_or(bare, |m| [m.colour[0], m.colour[1], m.colour[2], 255]),
                    };
                    last = Some((*n, away, colour));
                    shown.colours.push(colour);
                }
            }
        }
        for (p, n) in mesh.positions.iter().zip(&mesh.normals) {
            shown.positions.extend((origin + *p).as_vec3().to_array());
            shown.normals.extend(n.as_vec3().to_array());
        }
        shown.indices.extend(mesh.indices.iter().map(|i| i + base));
        if let Some(material) = part.material.as_deref().filter(|_| several && !bar(part)).and_then(|key| library.materials.iter().position(|m| m.key == key)) {
            shown.parts.push((part_first, shown.indices.len() as u32 - part_first, material as u32));
        }
        // the last part of a prefab unit: what each piece has of it
        while ends.get(unit).is_some_and(|&to| to <= n + 1) {
            let (u, to) = (&units[unit], ends[unit]);
            for (shown, first) in pieces.iter_mut().zip(&mut unit_firsts) {
                let end = shown.indices.len() as u32;
                if end > *first {
                    shown.assemblies.push(crate::model::Assembly { layer: 0, first: *first, count: end - *first, element: element.id.0, number: u.number as u32, of: units.len() as u32, mark: u.mark(element), length: u.length(), parts: (to - from) as u32 });
                }
                *first = end;
            }
            (from, unit) = (to, unit + 1);
        }
    }
    let level = element.level.as_deref().and_then(|path| levels.iter().find(|(p, _)| p == path)).map(|(_, name)| name.as_str());
    // the element's own layer first: its properties are told there
    pieces.sort_by_key(|s| s.class == bim_core::reinforcement::BAR_CLASS);
    let (concrete, bars): (Vec<_>, Vec<_>) = pieces.iter_mut().partition(|s| s.class != bim_core::reinforcement::BAR_CLASS);
    if !concrete.is_empty() {
        let around: Vec<embedded::Body> = concrete.iter().map(|s| (&s.positions[..], &s.indices[..])).collect();
        for piece in bars {
            piece.inside = embedded::inside(&piece.positions, &piece.indices, &piece.bars, &around);
        }
    }
    crate::plan_components::mark(element, library, &mut pieces);
    let first = pieces.first_mut()?;
    let bolts = model.bolts(element.id);
    (first.planks, first.props) = (planks, properties(model, element, &parts, &bolts, level, linear, library));
    first.bolts = bolts;
    // (a hanger or an angle bracket for timber is bought, not made)
    let bought = |k: &bim_core::ConnectionKind| matches!(k, bim_core::ConnectionKind::Joint(j) if matches!(j.form, bim_library::joint::Form::Hanger | bim_library::joint::Form::Angles | bim_library::joint::Form::Bracket));
    if matches!(&element.shape, Shape::Connection(c) if !bought(&c.kind)) {
        first.made = bim_core::fabricated::of(&parts);
    }
    if bim_core::model::Volumed::of(element).is_some() {
        first.volume = parts.iter().map(|p| p.solid.volume()).sum();
    }
    first.rows = crate::element_props::bars_of(model, element).and_then(Result::ok).unwrap_or_default();
    Some(pieces)
}

/// A member's type in the library, found by the name its profile has; none for what is no member
/// or of no such type.
pub(super) fn linear_type_of<'a>(e: &Element, library: &'a bim_library::Library) -> Option<&'a bim_library::LinearType> {
    let Shape::Linear(l) = &e.shape else { return None };
    let name = l.profile.name();
    library.linear_types.iter().find(|t| library.linear_name(&t.id, bim_library::Lang::En).as_deref() == Some(name.as_str()))
}

/// The NL-SfB code of an element: of its build-up, its linear type (found by the name its
/// profile has) or its system type as the library has it; of a type the library lacks, the
/// rule's for its layers. None for what has no type.
pub(super) fn nlsfb_of(e: &Element, linear: Option<&bim_library::LinearType>, library: &bim_library::Library) -> Option<String> {
    match &e.shape {
        Shape::Planar(p) => {
            let b = p.build_up.as_ref()?;
            let role = match p.form {
                PlanarForm::Wall { .. } => bim_library::Role::Wall,
                _ => library.buildup(&b.id).map_or(bim_library::Role::Floor, |of| of.role),
            };
            let of = library.buildup(&b.id).cloned().unwrap_or_else(|| bim_library::BuildUp::new(&b.id, role, b.layers.iter().map(|l| bim_library::Layer::new(&l.material, l.thickness)).collect()));
            Some(of.nlsfb(&library.materials))
        }
        Shape::Linear(_) => linear.map(|t| t.nlsfb()),
        Shape::System(s) => library.system_type(&s.system_type.as_ref()?.id).map(|t| t.nlsfb()),
        _ => None,
    }
}

/// The strength class of an element: its own, else those of the materials its type is made of,
/// each once, in the order of its layers. None where no material names one.
pub(crate) fn grade_of(e: &Element, linear: Option<&bim_library::LinearType>, library: &bim_library::Library) -> Option<String> {
    if let Some(grade) = e.grade.as_ref().filter(|grade| !grade.trim().is_empty()) {
        return Some(grade.clone());
    }
    let materials: Vec<&str> = match &e.shape {
        Shape::Planar(p) => p.build_up.as_ref()?.layers.iter().map(|l| l.material.as_str()).collect(),
        Shape::Linear(_) => vec![linear?.material.as_str()],
        _ => return None,
    };
    let mut grades: Vec<&str> = Vec::new();
    for grade in materials.into_iter().filter_map(|key| library.material(key)?.grade.as_deref()).map(str::trim) {
        if !grade.is_empty() && !grades.contains(&grade) {
            grades.push(grade);
        }
    }
    (!grades.is_empty()).then(|| grades.join(", "))
}

/// Whether an element is external, whether it bears, its fire rating and the mark of its type
/// (`Reference`), by the names IFC has for them, as its type in the library says; nothing for an
/// element without a type of the library, or of a kind IFC has no such property for (a pile, a run
/// of the services). A fire rating nobody filled in is left out. Whether it bears says also what a
/// structural plan draws; of a system it is told apart ([`bears`]).
pub(super) fn delivery_of(e: &Element, linear: Option<&bim_library::LinearType>, library: &bim_library::Library) -> Vec<(&'static str, String)> {
    use bim_library::link::LinkKind;
    use bim_library::profile::LinearRole as Role;
    let (asked, item) = match &e.shape {
        Shape::Planar(p) => (p.build_up.as_ref().and_then(|b| library.buildup(&b.id)).map(|b| b.delivery_properties(&library.materials)), p.build_up.as_ref().map(|b| (LinkKind::BuildUp, b.id.as_str()))),
        Shape::Linear(_) => {
            let t = linear.filter(|t| matches!(t.role, Role::Column | Role::Beam | Role::Member | Role::Mullion));
            (t.map(|t| t.delivery_properties()), t.map(|t| (LinkKind::Linear, t.id.as_str())))
        }
        Shape::System(s) => {
            let t = s.system_type.as_ref().and_then(|t| library.system_type(&t.id));
            let mut asked = t.map(|t| t.delivery_properties());
            asked.iter_mut().for_each(|asked| asked.retain(|(key, _)| *key != "LoadBearing"));
            (asked, t.map(|t| (LinkKind::System, t.id.as_str())))
        }
        Shape::Point(_) => {
            let o = e.object_type.as_deref().and_then(|id| library.object_type(id));
            (o.map(|o| o.delivery_properties()), o.map(|o| (LinkKind::Object, o.id.as_str())))
        }
        _ => (None, None),
    };
    let mut told: Vec<(&'static str, String)> = asked.unwrap_or_default().into_iter().map(|(key, value)| (key, crate::model::value_text(&value))).collect();
    // (the path of a type takes some working out: only where a type has a mark at all)
    if let Some((kind, id)) = item.filter(|_| !told.is_empty() && !library.aspects.is_empty()) {
        told.extend(library.mark(&kind.path(id)).map(|mark| ("Reference", mark.trim().to_string())));
    }
    told
}

/// Whether the wall, floor or roof of a building system bears: what its type says itself, else
/// what its group is for.
pub(super) fn bears(s: &bim_core::SystemDef, library: &bim_library::Library) -> bool {
    s.system_type.as_ref().and_then(|t| library.system_type(&t.id)).and_then(|t| t.delivery.load_bearing).unwrap_or(s.group().carries())
}

/// The properties of the sets of their own that the types of an element have in the library: its
/// service's, and its build-up's, linear type's, system type's or object type's.
fn own_sets_of(e: &Element, linear: Option<&bim_library::LinearType>, library: &bim_library::Library) -> Vec<(String, String)> {
    use bim_library::link::LinkKind;
    let made = match &e.shape {
        Shape::Planar(p) => p.build_up.as_ref().map(|b| LinkKind::BuildUp.path(&b.id)),
        Shape::Linear(_) => linear.map(|t| LinkKind::Linear.path(&t.id)),
        Shape::System(s) => s.system_type.as_ref().map(|t| LinkKind::System.path(&t.id)),
        Shape::Point(_) => e.object_type.as_deref().map(|id| LinkKind::Object.path(id)),
        Shape::Connection(c) => c.type_id.as_deref().map(|id| LinkKind::Connection.path(id)),
    };
    let service = e.service_type.as_deref().map(|id| LinkKind::Service.path(id));
    service.into_iter().chain(made).flat_map(|item| library.own_properties(&item)).collect()
}

/// The properties of an element as its pane shows them, from the model as it is now.
pub(crate) fn told(model: &bim_core::Model, e: &Element, level: Option<&str>, library: &bim_library::Library) -> Vec<(String, String)> {
    let parts = model.evaluate(e.id).unwrap_or_default();
    let json = properties(model, e, &parts, &[], level, linear_type_of(e, library), library);
    let props: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&json).unwrap_or_default();
    props.into_iter().filter_map(|(k, v)| Some((k, v.as_str()?.to_string()))).collect()
}

/// What an IFCX file keeps of element `e` and gives back: its definition, and those of the
/// connections it is the primary member of (a connection has no body, so no node of its own).
pub(super) fn definitions(model: &bim_core::Model, e: &Element) -> String {
    let joints = model.connections_of(e.id).filter(|c| matches!(&c.shape, Shape::Connection(j) if j.primary == e.id));
    let definitions: Vec<&Element> = std::iter::once(e).chain(joints).collect();
    serde_json::to_string(&definitions).unwrap_or_default()
}

/// The properties `was` of element `e` with its name, its mark and its definition as they are now.
pub(super) fn said_anew(model: &bim_core::Model, e: &Element, was: &str) -> String {
    let mut props: serde_json::Map<String, serde_json::Value> = serde_json::from_str(was).unwrap_or_default();
    props.insert("Name".into(), e.name.clone().into());
    props.insert(crate::export::ifcx::DEFINITION.into(), definitions(model, e).into());
    match &e.mark {
        Some(mark) => { props.insert("Mark".into(), mark.clone().into()); }
        None => { props.remove("Mark"); }
    }
    serde_json::Value::Object(props).to_string()
}

/// An element's properties as a flat JSON object.
pub(super) fn properties(model: &bim_core::Model, e: &Element, parts: &[bim_core::Part], bolts: &[bim_library::bolt::Bolt], level: Option<&str>, linear: Option<&bim_library::LinearType>, library: &bim_library::Library) -> String {
    let grid = model.grid;
    let m = |v: f64| crate::document::metres_text(v, 3);
    let mut props = serde_json::Map::new();
    let mut put = |k: &str, v: String| {
        props.insert(k.into(), serde_json::Value::String(v));
    };
    put("Name", e.name.clone());
    put("class", e.class().into());
    put("Base element", e.base().name().into());
    put("Tile", format!("{}, {}", e.tile.x, e.tile.y));
    let linked = matches!(e.studio.as_deref(),Some(bim_core::studio::StudioDesign::Assembly{..}));
    if linked {
        put("Editor",if matches!(e.shape, Shape::Point(_)) { "Open Frame Studio" } else { "Open Stair Studio" }.into());
        put("Parts",parts.len().to_string());
    }
    put("id", e.id.0.to_string());
    if let Some(source) = &e.source {
        for k in ["SourceDocument","SourceElementId","SourceTypeId","SourceFrame","family","category","materials"] {
            if let Some(v) = source.get(k) { put(k, v.clone()); }
        }
        if let Some(v) = source.get("type") { put("SourceType", v.clone()); }
        if let Shape::Linear(axis) = &e.shape { put("type", axis.profile.name()); }
    }
    if let Some(level) = level {
        put("level", level.into());
    }
    // the service it is of, and the kind of system that is in IFC
    if let Some(key) = &e.service_type { put("Service type", key.clone()); }
    // (one class in IFC is a tray, a ladder and a conduit: the type says which)
    if let Some(series) = e.service_type.as_deref().and_then(|id| library.service_type(id)).filter(|_| e.class() == "IfcCableCarrierSegment") { put("PredefinedType", series.carrier.ifc().1.into()); }
    if let Shape::Point(PointDef { opening: None, role, .. }) = &e.shape {
        if let Some(kind) = role.predefined() { put("PredefinedType", kind.into()); }
    }
    if e.linear_kind() == Some(bim_core::LinearKind::Skirting) { put("PredefinedType", "SKIRTINGBOARD".into()); }
    if !e.laid_as().is_rigid() { put("Laid", e.laid_as().name().into()); }
    if let (bim_core::Laid::Flexible, "IfcDuctSegment" | "IfcPipeSegment") = (e.laid_as(), e.class()) { put("PredefinedType", "FLEXIBLESEGMENT".into()); }
    // a coupling is a connector in IFC; not every version has that among the fittings of cable trays
    if let (Shape::Connection(ConnectionDef { kind: ConnectionKind::Coupling(_), .. }), "IfcDuctFitting" | "IfcPipeFitting") = (&e.shape, e.class()) { put("PredefinedType", "CONNECTOR".into()); }
    if let Some(key) = &e.object_type { put("Object type", key.clone()); }
    if let Some(service) = e.service {
        put("Service", service.name().into());
        put("System type", service.ifc_system().into());
    }
    if let Some(flow) = e.flow { put("Flow", format!("{flow} m³/h")); }
    // (what is not said of a fitting itself, its type may say)
    let (said, of_type) = (e.fitting.as_deref(), crate::app::joined::type_of_fitting(library, model, e));
    if let Some(factor) = said.and_then(|f| f.factor).or_else(|| of_type?.loss_factor) { put("Loss factor", factor.to_string()); }
    if let Some(pascals) = said.and_then(|f| f.pressure) { put("Pressure loss", format!("{pascals} Pa")); }
    let article = said.map(|f| f.article.clone()).filter(|own| !own.is_empty());
    if let Some(article) = article.or_else(|| of_type?.article.clone()) { put("Article number", article); }
    put(crate::export::ifcx::DEFINITION, definitions(model, e));
    for (key, value) in bim_core::pile::properties(model, e) { put(key, value); }
    if let Some(mark) = &e.mark { put("Mark", mark.clone()); }
    for (key, value) in circuits::properties(model, e).into_iter().chain(falls::properties(e)).chain(massing::properties(model, e)).chain(paint::properties(e, parts, library)) { put(key, value); }
    if let Some(phase) = &e.phase.made { put("PhaseMade", phase.clone()); }
    if let Some(phase) = &e.phase.gone { put("PhaseDemolished", phase.clone()); }
    // what the office says of its type, by the set and the name
    for (key, value) in own_sets_of(e, linear, library) { put(&key, value); }
    // (first: what the element says by itself goes over a property of that name)
    for (key, value) in e.facts.iter().filter(|(key, value)| !key.trim().is_empty() && !value.trim().is_empty()) { put(key.trim(), value.clone()); }
    if !bolts.is_empty() {
        let (rows, l) = (structure::tables::bolt_rows(std::iter::once((e.id.0, bolts)), openaec_ui::Language::English), ";");
        let told = |k: usize| rows.iter().filter(|r| !r.1.is_empty()).map(|r| r.0[k].as_str()).collect::<Vec<_>>().join(l);
        put("Bolts", rows.iter().filter(|r| !r.1.is_empty()).map(|(c, _)| format!("{} × {} {}", c[0], c[1], c[2])).collect::<Vec<_>>().join("; "));
        for (key, k) in [("BoltStandard", 3), ("Nuts", 4), ("Washers", 5)] {
            put(key, told(k));
        }
    }
    match e.shape_in_project(&grid) {
        Shape::Point(p) => {
            put("Size", format!("{} × {} × {}", m(p.size.x), m(p.size.y), m(p.size.z)));
        }
        Shape::Linear(l) => {
            put("Profile", l.profile.name());
            // (a flexible run along its curve)
            let span = model.run_length(e.id).unwrap_or(l.end.distance(l.start));
            put("Length", m(e.hairpin_leg().map_or(span, |leg| 2.0 * leg + std::f64::consts::PI * span / 2.0)));
            if let Some(r) = &e.reinforcement {
                put("Reinforcement", crate::element_props::bars_text(r));
            }
        }
        Shape::Planar(p) => {
            put("Thickness", m(p.total_thickness()));
            for area in &e.bar_areas {
                put("Area reinforcement", format!("{}: {}", area.name, crate::bar_areas::area_text(area, "bottom", "top")));
            }
            if let Some(n) = &e.nets {
                put("Reinforcement", crate::element_props::nets_text(n, !model.openings_of(e.id).is_empty(), "bottom", "top"));
                let cover = n.covers(&e.covers());
                put("Cover", crate::element_props::cover_text(&cover, ["top", "bottom", "sides"]));
            }
            if let Some(b) = &p.build_up {
                // property values are data, in English as an IFC file's
                put("Type", library.name(&b.id, bim_library::Lang::En).unwrap_or_else(|| b.id.clone()));
                let layer = |l: &bim_core::LayerDef| format!("{} {}", library.material(&l.material).map_or(l.material.as_str(), |m| m.name(bim_library::Lang::En)), bim_library::millimetres(l.thickness, bim_library::Lang::En));
                put("Layers", b.layers.iter().map(layer).collect::<Vec<_>>().join(", "));
            }
            if let PlanarForm::Wall { start, end, height, .. } = p.form {
                put("Length", m(e.arc().map_or((end - start).length(), |arc| arc.length())));
                put("Height", m(height));
            }
            // a stair: its steps, how high each is and, where they are all one depth, its going
            if let PlanarForm::Stair { height, risers, shape, .. } = &p.form {
                if !linked {
                    put("Height", m(*height));
                    put("Risers", risers.to_string());
                    put("Riser height", format!("{} mm", bim_library::millimetres(height / *risers as f64, bim_library::Lang::En)));
                    if let bim_core::StairShape::Spiral { centre, foot, width, turn } = shape {
                        put("PredefinedType", "SPIRAL_STAIR".into());
                        put("Width", m(*width));
                        put("Turn", format!("{}°", (turn.abs().to_degrees() * 10.0).round() / 10.0));
                        let walked = turn.abs() * (centre.distance(*foot) - width / 2.0);
                        put("Going", format!("{} mm", bim_library::millimetres(walked / (*risers).max(2).saturating_sub(1) as f64, bim_library::Lang::En)));
                    }
                    if let bim_core::StairShape::Run { path, width, .. } = shape {
                        put("Width", m(*width));
                        if let ([a, b], true) = (&path[..], *risers > 1) {
                            put("Going", format!("{} mm", bim_library::millimetres(a.distance(*b) / (*risers - 1) as f64, bim_library::Lang::En)));
                        }
                    }
                }
            }
        }
        Shape::System(s) => {
            put("Length", m((s.end - s.start).length()));
            put("Height", m(s.height));
            put("Thickness", m(s.thickness()));
            put("Parts", parts.len().to_string());
            put("Building system", s.group().name(bim_library::Lang::En).into());
            let predefined = s.group().ifc_type().1;
            if predefined != "NOTDEFINED" {
                put("PredefinedType", predefined.into());
            }
            // the prefab units it is made of, by their marks
            let units = bim_core::system::assemblies(model, e, parts).unwrap_or_default();
            if !units.is_empty() {
                put("Assemblies", units.iter().map(|u| u.mark(e)).collect::<Vec<_>>().join(", "));
            }
            if let Some(t) = &s.system_type {
                put("Type", library.system_name(&t.id, bim_library::Lang::En).unwrap_or_else(|| t.id.clone()));
                // (which says whether a structural plan draws it)
                put("LoadBearing", bears(&s, library).to_string());
            }
        }
        Shape::Connection(c) => {
            // how it joins its members has one vocabulary (a butt, a mitre, a fitting); the plates
            // and the rest are named here
            let kind = c.kind.meeting().map(|m| m.english()).unwrap_or(match c.kind {
                ConnectionKind::Cut => "Cut",
                ConnectionKind::EndPlate(_) => "End plate",
                ConnectionKind::FinPlate(_) => "Fin plate",
                ConnectionKind::Splice(_) => "Splice",
                ConnectionKind::BasePlate(_) => "Base plate",
                ConnectionKind::Gusset(_) => "Gusset plate",
                ConnectionKind::Steps => "Made of steps",
                ConnectionKind::Joint(j) => j.form.names().1,
                _ => "Apart",
            });
            put("Kind", kind.into());
            match c.fixity() {
                Some(bim_core::Fixity::Pinned) => put("Fixity", "Pinned".into()),
                Some(bim_core::Fixity::Rigid) => put("Fixity", "Rigid".into()),
                Some(bim_core::Fixity::SemiRigid) => put("Fixity", "SemiRigid".into()),
                None => {}
            }
            if let Some(k) = c.stiffness.filter(|_| c.fixity().is_some()) {
                put("RotationalStiffness", format!("{k} kNm/rad"));
            }
            put("Primary", c.primary.0.to_string());
            put("Secondary", c.secondary.0.to_string());
        }
    }
    if let Some(grade) = grade_of(e, linear, library) {
        put("Grade", grade);
    }
    // what a delivery asks of it, as its type in the library says
    for (key, value) in delivery_of(e, linear, library) {
        put(key, value);
    }
    // its NL-SfB code: that of its type in the library, else the rule's for what it is
    if let Some(code) = nlsfb_of(e, linear, library) {
        put(crate::export::ifc::NLSFB, code);
    }
    // what it is made of, when it is of one material: the cut of it takes that material's hatch
    // (the bars in it apart: concrete with bars is concrete)
    let body = || parts.iter().filter(|p| p.class != bim_core::reinforcement::BAR_CLASS && !e.is_apart(p));
    if let Some(key) = body().next().and_then(|p| p.material.as_deref()).filter(|key| body().all(|p| p.material.as_deref() == Some(key))) {
        put("Material", library.material(key).map_or(key, |m| m.name(bim_library::Lang::En)).to_string());
    } else if e.reinforcement.is_some() || e.nets.is_some() {
        // of no material told, with bars in it: reinforced concrete, and cut as concrete
        put("Material", "Reinforced concrete".into());
    } else if let Some(m) = linear.and_then(|t| library.material(&t.material)) {
        put("Material", m.name(bim_library::Lang::En).to_string());
    }
    // what is round in it (a round column, a bowed slab edge) measured on its true curves, not
    // on the chords it is drawn in
    let volume = bim_core::exact::volume_of(e, parts);
    if volume > 0.0 {
        put("Volume", format!("{volume:.3} m³"));
    }
    // what lies round a run or a fitting is counted apart, by its own volume
    let inside = e.lining_in(parts);
    let round = || parts.iter().filter(|p| e.is_insulation(p) && inside.is_none_or(|own| !std::ptr::eq(own, *p)));
    if let Some(key) = round().next().and_then(|p| p.material.as_deref()) {
        put("Insulation", match e.insulated() {
            Some(own) => services::insulation_text(own, library, bim_library::Lang::En),
            None => library.material(key).map_or(key, |m| m.name(bim_library::Lang::En)).to_string(),
        });
        put("InsulationVolume", format!("{:.4} m³", round().map(|p| p.solid.volume()).sum::<f64>()));
    }
    // the fire stop in a hole too
    if let Some(stop) = e.fire_stop.as_deref().filter(|_| e.takes_stop()) {
        put("FireStop", library.material(&stop.material).map_or(stop.material.as_str(), |m| m.name(bim_library::Lang::En)).to_string());
        if let Some(rating) = &stop.rating {
            put("FireRating", rating.clone());
        }
        put("FireStopVolume", format!("{:.4} m³", parts.iter().filter(|p| e.is_stop(p)).map(|p| p.solid.volume()).sum::<f64>()));
    }
    if let (Some(part), Some(own)) = (inside, e.lined()) {
        put("Lining", services::insulation_text(own, library, bim_library::Lang::En));
        put("LiningVolume", format!("{:.4} m³", part.solid.volume()));
    }
    serde_json::Value::Object(props).to_string()
}
