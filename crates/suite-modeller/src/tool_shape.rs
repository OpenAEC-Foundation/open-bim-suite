//! The shape a tool places between two points, and the profiles and runs of building services.

use super::*;

/// What `tool` places from its first point `a` to its last `b` (scene coordinates), on a work
/// plane at height `z` with a storey of `storey` above it, with the type and sizes `s` (types
/// from `library`). A wall's `a` and `b` are its axis ends, already on its location line.
/// The profile of a run of a building service: a duct of 1 mm sheet `width` × `depth`, a round
/// duct (`round`) or a pipe of diameter `width` (a pipe's wall a twentieth of it, at least 1 mm),
/// a cable tray `width` wide with sides `depth` high, of 2 mm sheet, open above, and round a
/// conduit for cables, of a pipe's wall.
pub fn service_profile(kind: bim_core::LinearKind, round: bool, width: f64, depth: f64, wall: Option<f64>) -> ProfileDef {
    let mm = |v: f64| format!("{}", (v * 1000.0).round());
    match kind {
        _ if kind.is_round(round) => {
            let t = wall.unwrap_or_else(|| if kind == bim_core::LinearKind::Duct { 0.001 } else { (width / 20.0).max(0.001) });
            ProfileDef::Catalogue { designation: format!("Ø{}", mm(width)), shape: bim_library::ProfileShape::Chs { d: width, t } }
        }
        bim_core::LinearKind::CableTray => {
            let (w, h, t) = (width / 2.0, depth, wall.unwrap_or(0.002));
            let outer = vec![DVec2::new(-w, -h / 2.0), DVec2::new(w, -h / 2.0), DVec2::new(w, h / 2.0), DVec2::new(w - t, h / 2.0), DVec2::new(w - t, -h / 2.0 + t), DVec2::new(-w + t, -h / 2.0 + t), DVec2::new(-w + t, h / 2.0), DVec2::new(-w, h / 2.0)];
            ProfileDef::Polygon { outer, holes: Vec::new() }
        }
        _ => ProfileDef::Catalogue { designation: format!("{}×{}", mm(width), mm(depth)), shape: bim_library::ProfileShape::Rhs { h: depth, b: width, t: wall.unwrap_or(0.001), r_out: 0.0, r_in: 0.0 } },
    }
}

/// [`service_profile`] of a run of service type `series`: one whose section is a flat oval has its
/// round ends, which the kind and `round` do not say.
pub(crate) fn run_profile(series: Option<&bim_library::service::ServiceType>, kind: bim_core::LinearKind, round: bool, width: f64, depth: f64, wall: Option<f64>) -> ProfileDef {
    let mut profile = service_profile(kind, round, width, depth, wall);
    if let (Some(bim_library::service::Section::Oval), ProfileDef::Catalogue { shape: shape @ bim_library::ProfileShape::Rhs { .. }, .. }) = (series.map(|s| s.section), &mut profile) {
        *shape = bim_library::ProfileShape::flat_oval(width, depth, wall.unwrap_or(0.001));
    }
    profile
}

/// A run of `kind` and `profile` between two points, turned `roll` about its axis: what a riser
/// between two runs and a branch to a connector are, for any kind that has them
/// (`LinearKind::has_risers`).
/// The way (in plan) a level run of `kind` goes that has an end where upright run `run` starts or
/// ends; `but` is not looked at (the run itself, when it is in the model).
pub(crate) fn level_run_at(model: &bim_core::Model, kind: bim_core::LinearKind, run: &LinearDef, but: Option<ElementId>) -> Option<DVec2> {
    model.iter().filter(|e| e.linear_kind() == Some(kind) && Some(e.id) != but).find_map(|e| {
        let Shape::Linear(l) = e.shape_in_project(&model.grid) else { return None };
        let flat = (l.end - l.start).truncate().try_normalize()?;
        [l.start, l.end].into_iter().any(|end| end.distance(run.start) < 1e-3 || end.distance(run.end) < 1e-3).then_some(flat)
    })
}

/// The roll of an upright run of a service that meets a level one running along `flat` (in plan):
/// across that run lies the upright one's own x, by its roll (see `linear_axes`). `up`: its axis
/// points up.
pub(crate) fn upright_roll(flat: DVec2, up: bool) -> f64 {
    let across = DVec2::new(-flat.y, flat.x);
    if up { across.y.atan2(across.x) } else { (-across.y).atan2(across.x) }
}

pub(crate) fn vertical_run(kind: bim_core::LinearKind, from: DVec3, to: DVec3, profile: ProfileDef, roll: f64) -> Shape {
    Shape::Linear(LinearDef { start: from, end: to, profile, roll, role: kind.service_role() })
}

/// Where the top of a slab the Slab tool makes lies, on a work plane at height `z` with a storey of
/// `storey` above it: a floor lies at the level, a roof on top of the storey (the walls' top, up to
/// the next level), each raised by the height typed in the strip.
pub(crate) fn slab_top(z: f64, storey: f64, s: &Settings) -> f64 {
    z + s.offset + if s.role == bim_core::SlabRole::Roof { storey } else { 0.0 }
}

pub(crate) fn tool_shape(tool: ModelTool, a: DVec3, b: DVec3, z: f64, storey: f64, s: &Settings, library: &bim_library::Library) -> Shape {
    // up to the next level, unless a height was typed
    let up_to = |base: f64| s.height.unwrap_or(z + storey - base);
    // a steel profile by its designation, else a linear type of the library, named as the library
    // names it and whole without it
    let typed = |id: &str| {
        let t = library.linear_type(id)?;
        let designation = library.linear_name(id, bim_library::Lang::En).unwrap_or_else(|| id.to_string());
        Some(ProfileDef::Catalogue { designation, shape: t.profile.clone() })
    };
    let profile = || s.kind.as_deref().and_then(|id| ProfileDef::steel(id).or_else(|| typed(id))).unwrap_or(ProfileDef::Rectangle { width: s.width, height: s.depth });
    // a type of one layer is as thick as was typed: the type of that material and thickness (the
    // library's own, else one added to it when the element is: see `add_element_served`)
    let build_up = |id: &Option<String>, role: bim_library::Role| {
        let of = library.buildup(id.as_deref()?)?;
        match &of.layers[..] {
            [layer] if (layer.thickness - s.width).abs() > 1e-6 && s.width > 0.0 => {
                let own = crate::app::common::own_buildups::one_layer(library, role, &layer.material, s.width);
                let cavity = library.material(&layer.material).is_some_and(|m| m.hatch == bim_library::HatchKind::Air);
                Some(bim_core::BuildUpDef { id: own.id, layers: vec![bim_core::LayerDef { material: layer.material.clone(), thickness: s.width, cavity }] })
            }
            _ => bim_core::BuildUpDef::from_library(library, &of.id),
        }
    };
    match tool {
        // an opening tool places none of its own (see `openings`): an object stands for it
        ModelTool::Appliance => Shape::Point(PointDef { at: a + DVec3::Z * s.offset, rotation: 0.0, size: DVec3::new(s.width, s.depth.max(0.01), s.height.unwrap_or(OBJECT.z)), opening: None, mirrored: false, role: s.appliance }),
        // (a cast-in item is placed on a face by its own tool, see `openings`; this is its size)
        ModelTool::CastIn | ModelTool::Recess => Shape::Point(PointDef { at: a, rotation: 0.0, size: DVec3::new(s.width, s.depth.max(0.01), s.height.unwrap_or(s.cast_in.usual().z)), opening: None, mirrored: false, role: bim_core::PointRole::CastIn }),
        ModelTool::Point | ModelTool::Door | ModelTool::Window | ModelTool::Void => {
            Shape::Point(PointDef { at: a + DVec3::Z * s.offset, rotation: 0.0, size: DVec3::new(s.width, s.depth.max(0.01), s.height.unwrap_or(OBJECT.z)), opening: None, mirrored: false, role: Default::default() })
        }
        // one linear element, whatever the kind: the kind says how the clicks become its axis
        // (`reference`) and what profile it has; nothing else differs between placing a column,
        // a beam and a run of a service
        ModelTool::Linear(kind) => {
            let profile = if kind.is_service() {
                let series = s.kind.as_deref().and_then(|id| library.service_type(id));
                let wall = series.and_then(|series| series.sizes.iter().find(|size| (size.width - s.width).abs() < 1e-6 && ((size.height - s.depth).abs() < 1e-6 || kind.is_round(s.round)))).map(|size| size.wall);
                run_profile(series, kind, s.round, s.width, s.depth, wall)
            } else {
                profile()
            };
            // what stands is placed turned about its axis, in degrees
            let roll = if reference(kind).plumb() { s.sill.to_radians() } else { 0.0 };
            let (start, end) = match reference(kind) {
                Reference::Stands => {
                    let base = z + s.offset;
                    (a.truncate().extend(base), a.truncate().extend(base + up_to(base)))
                }
                // (drawn from its tip up, as a column is)
                Reference::Hangs => {
                    let head = z + s.offset;
                    (a.truncate().extend(head - s.height.unwrap_or(crate::app::kinds::modeller::base::PILE.1)), a.truncate().extend(head))
                }
                // its top lies at the top of the storey, or at the height typed above its level;
                // its rise takes its end up from there (a rafter, a brace) or down
                Reference::Top => {
                    let half = profile.profile().map_or(s.depth / 2.0, |p| p.outer().iter().map(|q| q.y).fold(0.0, f64::max));
                    let up = DVec3::Z * (z + s.height.unwrap_or(storey) - half - a.z);
                    (a + up, b + up + DVec3::Z * s.offset)
                }
                // its rise takes its end up (a slope; a riser when both clicks are one point) and
                // a kind that falls drops as it runs: 1 in `sill`
                Reference::Centre => {
                    let up = DVec3::Z * (z + s.height.unwrap_or(SERVICE_HEIGHT) - s.level_on.above_axis(&profile) - a.z);
                    let fall = if kind.takes_fall() && s.sill > 0.0 { a.truncate().distance(b.truncate()) / s.sill } else { 0.0 };
                    (a + up, b + up + DVec3::Z * (s.offset - fall))
                }
            };
            Shape::Linear(LinearDef { start, end, profile, roll, role: kind.service_role() })
        }
        ModelTool::Wall => {
            let base = z + s.offset;
            let wall = PlanarDef { form: PlanarForm::Wall { start: a.truncate(), end: b.truncate(), base, height: up_to(base) }, thickness: s.width, openings: Vec::new(), build_up: None };
            Shape::Planar(wall.with_build_up(build_up(&s.kind, bim_library::Role::Wall)))
        }
        ModelTool::Stair => {
            let base = z + s.offset;
            let height = up_to(base);
            let risers = stair_risers(s, height);
            // with a going given the stair is as long as its treads make it, along the way clicked;
            // with none it runs from click to click
            let (from, to) = (a.truncate(), b.truncate());
            if s.spiral {
                // round the first point, its foot the way of the second: as far round as its
                // treads make it on the middle of their length, or once round with no going
                let way = (to - from).try_normalize().unwrap_or(DVec2::X);
                let walked = SPIRAL_EYE + s.width / 2.0;
                let turn = if s.depth > 0.0 { s.depth * (risers - 1) as f64 / walked } else { std::f64::consts::TAU };
                let shape = bim_core::StairShape::Spiral { centre: from, foot: from + way * (SPIRAL_EYE + s.width), width: s.width, turn: if s.mirrored { -turn } else { turn } };
                return Shape::Planar(PlanarDef { form: PlanarForm::Stair { base, height, risers, shape, railing: s.railing }, thickness: STAIR_WAIST, openings: Vec::new(), build_up: None });
            }
            let end = match (to - from).try_normalize() {
                Some(way) if s.depth > 0.0 => from + way * (s.depth * (risers - 1) as f64),
                _ => to,
            };
            let shape = bim_core::StairShape::Run { path: vec![from, end], width: s.width, winders: s.winders };
            Shape::Planar(PlanarDef { form: PlanarForm::Stair { base, height, risers, shape, railing: s.railing }, thickness: STAIR_WAIST, openings: Vec::new(), build_up: None })
        }
        ModelTool::Slab => {
            let (lo, hi) = (a.truncate().min(b.truncate()), a.truncate().max(b.truncate()));
            // a floor of slabs, its top as high as a slab's; a ceiling of tiles hangs as high as its type says
            if let Some(t) = s.kind.as_deref().and_then(|id| library.system_type(id)).filter(|t| t.lying.is_some()) {
                let rectangle = SystemDef { start: lo, end: DVec2::new(hi.x, lo.y), base: slab_top(z, storey, s) + t.lying.filter(|_| s.role == bim_core::SlabRole::Ceiling).unwrap_or(0.0), height: hi.y - lo.y, spacing: SYSTEM_SPACING, member: SYSTEM_MEMBER, panel: SYSTEM_PANEL, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
                if let Some(laid) = rectangle.laid(t) {
                    return Shape::System(laid);
                }
            }
            let outline = vec![lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)];
            // a roof of a building system: laid level here, its sketch gives its planes their pitch
            if let Some(t) = crate::placement::roof_system(library, s) {
                let level = SystemDef { start: lo, end: outline[1], base: slab_top(z, storey, s), height: hi.y - lo.y, spacing: SYSTEM_SPACING, member: SYSTEM_MEMBER, panel: SYSTEM_PANEL, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
                if let Some(laid) = level.laid(t) {
                    return Shape::System(laid);
                }
            }
            let slab = PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: slab_top(z, storey, s), bulges: Vec::new(), role: s.role, slope: None }, thickness: s.width, openings: Vec::new(), build_up: None };
            Shape::Planar(slab.with_build_up(build_up(&s.kind, crate::placement::slab_role(s.role))))
        }
        ModelTool::System => {
            let base = z + s.offset;
            let generic = SystemDef {
                start: a.truncate(),
                end: b.truncate(),
                base,
                height: up_to(base),
                spacing: SYSTEM_SPACING,
                member: SYSTEM_MEMBER,
                panel: SYSTEM_PANEL,
                system_type: None,
                openings: Vec::new(),
                breaks: Vec::new(),
                outline: Vec::new(), grid: None,
                division: None, pitch: 0.0,
            };
            // a lying type (a floor, a ceiling) is laid in the rectangle between the two clicks, as a
            // slab is: its line along the rectangle's near side, its width to the far one, its top
            // at the height its type lies above the level
            if let Some((t, above)) = s.kind.as_deref().and_then(|id| library.system_type(id)).and_then(|t| Some((t, t.lying?))) {
                let (lo, hi) = (a.truncate().min(b.truncate()), a.truncate().max(b.truncate()));
                let rectangle = SystemDef { start: lo, end: DVec2::new(hi.x, lo.y), base: base + above, height: hi.y - lo.y, pitch: t.pitch.unwrap_or(0.0).to_radians(), ..generic.clone() };
                if let Some(laid) = rectangle.laid(t) {
                    return Shape::System(laid);
                }
            }
            let typed = s.kind.as_deref().and_then(|id| generic.clone().typed_from(library, id));
            Shape::System(typed.unwrap_or(generic))
        }
    }
}
