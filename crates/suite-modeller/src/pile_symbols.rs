//! Plan symbols measured from the pile head and its actual profile.
use crate::document::{Align, Note, PlanView, NOTE_HEIGHT};
use crate::model::ElementKey;
use crate::units::UnitKey;
use bim_core::{Model, Shape};
use bim_library::{Library, LinearRole};
pub(crate) use bim_library::PileSymbol as ShaftMark;
use glam::DVec2;

/// (A plan looking down shows the piles under its floor: not those whose heads are under
/// `below`, the elevation of the next lower level.) `out` are those the plan leaves out besides
/// the ones hidden in it.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    model: &Model,
    library: &Library,
    plan: &mut PlanView,
    elevation: f64,
    below: f64,
    source: u32,
    office_style: bool,
    out: &dyn Fn(bim_core::ElementId) -> bool,
    notes: &mut Vec<Note>,
    lines: &mut Vec<[[f64; 2]; 2]>,
) {
    let up = plan.kind.looks_up();
    let cut = elevation + plan.cut;
    plan.corner_labels = up && office_style;
    let marks = ShaftMarks::of(model, library);
    for e in model.iter() {
        let Some(number) = e.pile_number() else {
            continue;
        };
        if out(e.id) || plan.hidden.contains(&UnitKey::Element(ElementKey {
            model: source,
            source: e.id.0,
        })) {
            continue;
        }
        let Shape::Linear(l) = e.shape_in_project(&model.grid) else {
            continue;
        };
        let (head, toe) = if l.end.z >= l.start.z {
            (l.end, l.start)
        } else {
            (l.start, l.end)
        };
        if up && (head.z < cut || toe.z > cut + plan.depth) || !up && (head.z > cut || head.z <= below) {
            continue;
        }
        let centre = head.truncate();
        if plan.crop.is_some_and(|(lo, hi)| {
            centre.x < lo[0] || centre.y < lo[1] || centre.x > hi[0] || centre.y > hi[1]
        }) {
            continue;
        }
        let Some(symbol) = HeadSymbol::from_member(&l) else { continue };
        let outline = &symbol.rings[0];
        let radius = symbol.radius;
        let add = |lines: &mut Vec<_>, a: DVec2, b: DVec2| lines.push([a.to_array(), b.to_array()]);
        let first = lines.len();
        if up {
            symbol.draw(centre, 1.0, office_style && marks.own(&l.profile).is_none(), marks.mark(&l.profile), lines, &mut plan.symbol_fills);
            if office_style { plan.office_symbol_lines = lines.len(); }
            plan.symbol_hits.push(crate::document::SymbolHit {
                element: e.id.0, centre: centre.to_array(), radius, lines: first..lines.len(),
            });
        } else {
            let dot = (plan.scale * 0.0003).min(radius * 0.25);
            for ring in &symbol.rings {
                let mut phase = 0.0;
                for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    let length = a.distance(b);
                    if length <= 1e-10 || dot <= 0.0 { continue; }
                    let mut at = -phase;
                    while at < length {
                        if at + dot > 0.0 {
                            add(lines, centre + a.lerp(b, at.max(0.0) / length),
                                centre + a.lerp(b, (at + dot).min(length) / length));
                        }
                        at += 4.0 * dot;
                    }
                    phase = (phase + length) % (4.0 * dot);
                }
            }
            if e.level.as_deref() != Some(&plan.level) { continue; }
        }
        let offset = if plan.corner_labels {
            let hi = outline.iter().copied().fold(DVec2::ZERO, DVec2::max);
            let previous = plan.presentation.get("pile_label_offsets").and_then(|v| v.get(e.id.0.to_string()));
            previous.and_then(|v| serde_json::from_value::<[f64; 2]>(v.clone()).ok()).map(DVec2::from_array)
                .unwrap_or(hi + plan.scale * DVec2::new(0.00135, 0.00145))
        } else {
            plan.pile_offsets.get(&e.id.0).copied().map(DVec2::from_array)
                .unwrap_or_else(|| DVec2::splat(radius + plan.scale * 0.001))
        };
        if !plan.corner_labels && offset.length() > radius + plan.scale * 0.004 {
            let along = offset.normalize_or_zero();
            add(
                lines,
                centre + along * radius,
                centre + offset - along * plan.scale * 0.0008,
            );
        }
        plan.pile_tags
            .push((notes.len(), e.id.0, centre.to_array()));
        let text = if !up {
            number.to_string()
        } else {
            e.pile_mark()
                .filter(|s| !s.is_empty() && plan.pile_tag_marks)
                .map_or_else(
                    || format!("{number:02}"),
                    |mark| format!("{number:02} {mark}"),
                )
        };
        notes.push(Note {
            at: (centre + offset).to_array(),
            text,
            size: if plan.corner_labels { 7.0 * 0.0254 / 72.0 } else { NOTE_HEIGHT },
            align: if plan.corner_labels { Align::Left } else { Align::Center },
            angle: 0.0,
            level: false,
            ty: None, rule: None,
            face: if plan.corner_labels { crate::typeface::Face::of("Swis721 Cn BT") } else { Default::default() },
        });
    }
    draw_zones(model, plan, source, notes, lines);
}

/// The driving zones of the model as outlines with their names: a closed line along the edges
/// of the outline, and the name where its corners average. A zone the plan hides, the layer of
/// its class switches off or the crop leaves out is not drawn.
fn draw_zones(model: &Model, plan: &PlanView, source: u32, notes: &mut Vec<Note>, lines: &mut Vec<[[f64; 2]; 2]>) {
    if plan.layers.get("IfcSpatialZone") == Some(&false) {
        return;
    }
    for e in model.iter().filter(|e| e.is_zone()) {
        if e.level.as_deref().is_some_and(|l| l != plan.level) || plan.hidden.contains(&UnitKey::Element(ElementKey { model: source, source: e.id.0 })) {
            continue;
        }
        let Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Slab { outline, .. }, .. }) = e.shape_in_project(&model.grid) else { continue };
        if outline.len() < 3 {
            continue;
        }
        let (lo, hi) = outline.iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        if plan.crop.is_some_and(|(c_lo, c_hi)| hi.x < c_lo[0] || hi.y < c_lo[1] || lo.x > c_hi[0] || lo.y > c_hi[1]) {
            continue;
        }
        for (&a, &b) in outline.iter().zip(outline.iter().cycle().skip(1)) {
            lines.push([a.to_array(), b.to_array()]);
        }
        notes.push(Note {
            at: (outline.iter().sum::<DVec2>() / outline.len() as f64).to_array(),
            text: e.name.clone(),
            size: NOTE_HEIGHT,
            align: Align::Center,
            angle: 0.0,
            level: false,
            ty: None, rule: None,
            face: Default::default(),
        });
    }
}

/// What the piles of a model are marked with: the symbol their type has in the library, and for
/// the others a mark by their size. Of the square shafts without a symbol one size is marked with
/// a cross, of more each has a mark of its own, from slender to thick; no mark is given that a
/// type in the model has for its symbol, as long as there are others.
pub(crate) struct ShaftMarks {
    sizes: Vec<[i64; 2]>,
    /// The marks the sizes take in turn.
    free: Vec<ShaftMark>,
    /// The symbols of the types in the model, by the name their piles hold them by.
    own: Vec<(String, ShaftMark)>,
}

impl ShaftMarks {
    pub(crate) fn of(model: &Model, library: &Library) -> Self {
        use ShaftMark as M;
        let profiles: Vec<_> = model
            .iter()
            .filter(|e| e.pile_number().is_some())
            .filter_map(|e| match &e.shape { Shape::Linear(l) => Some(&l.profile), _ => None })
            .collect();
        let mut own: Vec<_> = library
            .linear_names(LinearRole::Pile, bim_library::Lang::En)
            .into_iter()
            .filter_map(|(id, name)| Some((name, library.linear_type(id)?.symbol?)))
            .collect();
        own.retain(|(name, _)| profiles.iter().any(|p| Self::is(p, name)));
        let mut sizes: Vec<_> = profiles.iter().filter(|p| !own.iter().any(|(name, _)| Self::is(p, name))).filter_map(|p| Self::size(p)).collect();
        sizes.sort_by_key(|s| (s[0] * s[1], *s));
        sizes.dedup();
        let all = if sizes.len() > 1 { vec![M::Hourglass, M::Open, M::Solid, M::Quarter, M::Half] } else { vec![M::Cross, M::Hourglass, M::Open, M::Solid, M::Quarter, M::Half] };
        let mut free: Vec<_> = all.iter().copied().filter(|m| own.iter().all(|(_, o)| o != m)).collect();
        if free.is_empty() {
            free = all;
        }
        Self { sizes, free, own }
    }

    /// Whether a pile of `profile` is of the type named `name`.
    fn is(profile: &bim_core::ProfileDef, name: &str) -> bool {
        matches!(profile, bim_core::ProfileDef::Catalogue { designation, .. } if designation == name)
    }

    /// The symbol the type of a pile of `profile` has, if it has one.
    pub(crate) fn own(&self, profile: &bim_core::ProfileDef) -> Option<ShaftMark> {
        self.own.iter().find(|(name, _)| Self::is(profile, name)).map(|(_, mark)| *mark)
    }

    fn size(profile: &bim_core::ProfileDef) -> Option<[i64; 2]> {
        let profile = profile.profile().ok().filter(|p| p.outer().len() == 4 && p.holes().is_empty())?;
        let (lo, hi) = profile.outer().iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        Some((hi - lo).to_array().map(|x| (x * 1000.0).round() as i64))
    }

    pub(crate) fn mark(&self, profile: &bim_core::ProfileDef) -> ShaftMark {
        self.own(profile).unwrap_or_else(|| match Self::size(profile).and_then(|s| self.sizes.iter().position(|o| *o == s)) {
            Some(k) => self.free[k % self.free.len()],
            None => ShaftMark::Cross,
        })
    }
}

/// Projected profile rings relative to the head, shared by the plan and its legend.
pub(crate) struct HeadSymbol {
    rings: Vec<Vec<DVec2>>,
    pub radius: f64,
}

impl HeadSymbol {
    pub(crate) fn from_member(member: &bim_core::LinearDef) -> Option<Self> {
        let (axes, _) = bim_core::element::linear_axes(member).ok()?;
        let profile = member.profile.profile().ok()?;
        let rings: Vec<Vec<_>> = std::iter::once(profile.outer()).chain(profile.holes().iter().map(Vec::as_slice))
            .map(|ring| ring.iter().map(|p| (axes.x * p.x + axes.y * p.y).truncate()).collect()).collect();
        let radius = rings[0].iter().map(|p| p.length()).fold(0.0, f64::max);
        (radius > 0.0).then_some(Self { rings, radius })
    }

    /// The symbol of a pile that is not turned: how a legend shows it.
    pub(crate) fn upright(profile: &bim_core::ProfileDef) -> Option<Self> {
        let profile = profile.profile().ok()?;
        let rings: Vec<Vec<_>> = std::iter::once(profile.outer()).chain(profile.holes().iter().map(Vec::as_slice)).map(<[DVec2]>::to_vec).collect();
        let radius = rings[0].iter().map(|p| p.length()).fold(0.0, f64::max);
        (radius > 0.0).then_some(Self { rings, radius })
    }

    pub fn draw(&self, centre: DVec2, scale: f64, office: bool, mark: ShaftMark, lines: &mut Vec<[[f64; 2]; 2]>, fills: &mut Vec<crate::document::Fill>) {
        let outer: Vec<_> = self.rings[0].iter().map(|p| centre + *p * scale).collect();
        if office && outer.len() == 4 && self.rings.len() == 1 {
            office_symbol(centre, &outer, lines, fills);
            return;
        }
        for ring in &self.rings {
            for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                lines.push([(centre + a * scale).to_array(), (centre + b * scale).to_array()]);
            }
        }
        let mut fill = |ring: &[DVec2]| fills.push(crate::document::Fill { loops: vec![ring.iter().map(|p| p.to_array()).collect()], color: [41, 49, 51] });
        if outer.len() == 4 {
            match mark {
                ShaftMark::Open => {}
                ShaftMark::Solid => fill(&outer),
                ShaftMark::Half => fill(&outer[..3]),
                ShaftMark::Quarter => fill(&[centre, (outer[0] + outer[1]) / 2.0, outer[1], (outer[1] + outer[2]) / 2.0]),
                ShaftMark::Cross | ShaftMark::Hourglass => {
                    lines.push([outer[0].to_array(), outer[2].to_array()]);
                    lines.push([outer[1].to_array(), outer[3].to_array()]);
                    if mark == ShaftMark::Hourglass {
                        fill(&[outer[0], outer[1], centre]);
                        fill(&[outer[2], outer[3], centre]);
                    }
                }
            }
        } else {
            // a round shaft: the same marks, in the circle round it
            let radius = self.radius * scale;
            // (the sector of so many quarters of a turn from quarter `from` on)
            let sector = |from: usize, quarters: usize| {
                let arc = (0..=8 * quarters).map(|k| centre + radius * DVec2::from_angle((from as f64 + k as f64 / 8.0) * std::f64::consts::FRAC_PI_2));
                if quarters < 2 { std::iter::once(centre).chain(arc).collect::<Vec<_>>() } else { arc.collect() }
            };
            match mark {
                ShaftMark::Open => {}
                ShaftMark::Solid => fill(&outer),
                ShaftMark::Half => fill(&sector(3, 2)),
                ShaftMark::Quarter => fill(&sector(0, 1)),
                ShaftMark::Cross | ShaftMark::Hourglass => {
                    for axis in [DVec2::X, DVec2::Y] {
                        let reach = axis * radius;
                        lines.push([(centre - reach).to_array(), (centre + reach).to_array()]);
                    }
                    if mark == ShaftMark::Hourglass {
                        fill(&sector(0, 1));
                        fill(&sector(2, 1));
                    }
                }
            }
        }
    }
}

mod imported;
pub(crate) use imported::{bind_offset, from_scene, project_symbols, member_labels};
mod migrate;
pub use migrate::adopt_registered_symbols;

/// Square shaft, solid upper-right quarter and two axes extending half a shaft beyond each face.
fn office_symbol(centre: DVec2, outline: &[DVec2], lines: &mut Vec<[[f64; 2]; 2]>, fills: &mut Vec<crate::document::Fill>) {
    for (&a, &b) in outline.iter().zip(outline.iter().cycle().skip(1)) {
        lines.push([a.to_array(), b.to_array()]);
    }
    let axis = |i: usize| (outline[i] + outline[(i+1) % 4]) * 0.5 - centre;
    for i in 0..2 {
        let reach = axis(i) * 2.0;
        lines.push([(centre - reach).to_array(), (centre + reach).to_array()]);
    }
    let k = (0..4).max_by(|&a, &b| outline[a].element_sum().total_cmp(&outline[b].element_sum())).unwrap();
    let ring = [centre, centre + axis((k+3)%4), outline[k], centre + axis(k)];
    fills.push(crate::document::Fill { loops: vec![ring.map(|p| p.to_array()).to_vec()], color: [41,49,51] });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Document, PlanKind};
    use bim_core::{Element, LinearDef, ProfileDef, TileGrid};
    use glam::DVec3;

    #[test]
    fn pile_view_symbols_follow_the_head_and_remember_the_dragged_label() {
        let grid = TileGrid::default();
        let mut model = Model::new(grid);
        let mut doc = Document::default();
        doc.add_level("Foundation", 0.0).unwrap();
        let level = doc.levels()[0].path.clone();
        let shape = Shape::Linear(LinearDef { role: Default::default(),
            start: DVec3::new(1.0, 2.0, -12.0),
            end: DVec3::new(1.0, 2.0, -0.5),
            profile: ProfileDef::Rectangle {
                width: 0.3,
                height: 0.3,
            },
            roll: 0.0,
        });
        let mut pile = Element::in_project(&grid, "Pile", Some(level.clone()), shape);
        pile.kind_data.pile_mut().number = Some(7);
        pile.kind_data.pile_mut().mark = Some("A".into());
        let id = bim_core::ElementId(1);
        pile.id = id;
        model.insert(pile);
        let plan = doc
            .add_plan_of(&level, PlanKind::StructuralUp, "Piles")
            .unwrap();
        // a driving zone of 11 m by 5 m is drawn as its outline with its name
        let outline = vec![DVec2::new(-1.0, -1.0), DVec2::new(10.0, -1.0), DVec2::new(10.0, 4.0), DVec2::new(-1.0, 4.0)];
        let mut zone = bim_core::pile::DrivingZone { driving_level: Some(-0.5), tip_level: Some(-12.0), cone_resistance: None }
            .element(&grid, "Zone A", Some(level.clone()), outline, 0.1);
        zone.id = bim_core::ElementId(2);
        model.insert(zone);
        let regenerate = |doc: &mut Document| {
            doc.set_plan_tags(|p| {
                p.pile_tag_marks = true;
                let (mut notes, mut lines) = (Vec::new(), Vec::new());
                draw(&model, &Library::starter(), p, 0.0, f64::NEG_INFINITY, 0, false, &|_| false, &mut notes, &mut lines);
                (notes, lines)
            });
        };
        regenerate(&mut doc);
        assert_eq!(doc.view_tags(&plan)[0].text, "07 A");
        // the zone: its name where its corners average (4.5, 1.5), its four edges as lines
        let tags = doc.view_tags(&plan);
        assert_eq!(tags.len(), 2);
        assert_eq!((tags[1].text.as_str(), tags[1].at), ("Zone A", [4.5, 1.5]));
        let edges = doc.view_symbols(&plan);
        assert_eq!(edges.len(), 6 + 4); // the profile, its cross, the zone
        assert!(edges.contains(&[[-1.0, -1.0], [10.0, -1.0]]) && edges.contains(&[[-1.0, 4.0], [-1.0, -1.0]]));
        assert!(doc.move_pile_tag(&plan, 0, [4.0, 5.0]));
        regenerate(&mut doc);
        assert_eq!(doc.view_tags(&plan)[0].at, [4.0, 5.0]);
        assert_eq!(doc.plan(&plan).unwrap().pile_offsets[&id.0], [3.0, 3.0]);
        assert_eq!(doc.view_symbols(&plan).len(), 7 + 4); // profile, cross and leader, and the zone
        let office = |doc: &mut Document| doc.set_plan_tags(|p| {
            let (mut notes, mut lines) = (Vec::new(), Vec::new());
            draw(&model, &Library::starter(), p, 0.0, f64::NEG_INFINITY, 0, true, &|_| false, &mut notes, &mut lines);
            (notes, lines)
        });
        office(&mut doc);
        let tag = &doc.view_tags(&plan)[0];
        assert!(tag.at[0] > 1.15 && tag.at[1] > 2.15);
        assert_eq!(tag.align, Align::Left);
        assert!((tag.size * 72.0 / 0.0254 - 7.0).abs() < 1e-10);
        let lines = doc.view_symbols(&plan);
        assert_eq!(lines.len(), 6 + 4); // four shaft edges and two centre lines, and the zone
        assert_eq!(doc.view_fills(&plan).count(), 1);
        assert!(doc.move_pile_tag(&plan, 0, [4.0, 5.0]));
        office(&mut doc);
        assert_eq!(doc.view_symbols(&plan).len(), 6 + 4);
        assert_eq!(doc.view_tags(&plan)[0].at, [4.0, 5.0]);
    }

    #[test]
    fn piles_of_different_sizes_have_marks_of_their_own() {
        let grid = TileGrid::default();
        let mut model = Model::new(grid);
        let square = |side: f64| ProfileDef::Rectangle { width: side, height: side };
        for (k, side) in [0.45, 0.35, 0.4, 0.35].into_iter().enumerate() {
            let at = |z: f64| DVec3::new(k as f64, 0.0, z);
            let shape = Shape::Linear(LinearDef { role: Default::default(), start: at(-12.0), end: at(-0.5), profile: square(side), roll: 0.0 });
            let mut pile = Element::in_project(&grid, "Pile", None, shape);
            pile.kind_data.pile_mut().number = Some(k as u64 + 1);
            model.add(pile).unwrap();
            if k == 0 {
                assert_eq!(ShaftMarks::of(&model, &Library::starter()).mark(&square(side)), ShaftMark::Cross, "one size needs no telling apart");
            }
        }
        let marks = ShaftMarks::of(&model, &Library::starter());
        assert_eq!([0.35, 0.4, 0.45].map(|s| marks.mark(&square(s))), [ShaftMark::Hourglass, ShaftMark::Open, ShaftMark::Solid]);
        assert_eq!(marks.mark(&ProfileDef::Circle { diameter: 0.4 }), ShaftMark::Cross);
        // what each fills, and that it stays within the shaft
        for (mark, filled) in [(ShaftMark::Cross, 0.0), (ShaftMark::Open, 0.0), (ShaftMark::Hourglass, 0.5), (ShaftMark::Solid, 1.0), (ShaftMark::Quarter, 0.25), (ShaftMark::Half, 0.5)] {
            let (mut lines, mut fills) = (Vec::new(), Vec::new());
            HeadSymbol::upright(&square(0.4)).unwrap().draw(DVec2::ZERO, 1.0, false, mark, &mut lines, &mut fills);
            let area = |r: &Vec<[f64; 2]>| r.iter().zip(r.iter().cycle().skip(1)).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>().abs() / 2.0;
            let total: f64 = fills.iter().flat_map(|f| &f.loops).map(area).sum();
            assert!((total - filled * 0.16).abs() < 1e-9, "{mark:?} {total}");
            assert!(lines.len() >= 4);
            // a round shaft fills as much of itself
            let (mut lines, mut fills) = (Vec::new(), Vec::new());
            HeadSymbol::upright(&ProfileDef::Circle { diameter: 0.4 }).unwrap().draw(DVec2::ZERO, 1.0, false, mark, &mut lines, &mut fills);
            let total: f64 = fills.iter().flat_map(|f| &f.loops).map(area).sum();
            assert!((total - filled * std::f64::consts::PI * 0.04).abs() < 0.002, "{mark:?} {total}");
        }
    }

    #[test]
    fn a_pile_has_the_symbol_of_its_type_and_the_others_take_another_mark() {
        let grid = TileGrid::default();
        let mut library = Library::starter();
        for (id, symbol) in [("pile.precast-250x250", ShaftMark::Hourglass), ("pile.in-situ-round-400", ShaftMark::Half), ("pile.precast-450x450", ShaftMark::Open)] {
            library.linear_types.iter_mut().find(|t| t.id == id).unwrap().symbol = Some(symbol);
        }
        let typed = |id: &str| crate::app::type_follow::linear_profile(&library, id).unwrap();
        let profiles = [typed("pile.precast-250x250"), typed("pile.in-situ-round-400"), typed("pile.precast-320x320"), typed("pile.precast-350x350")];
        let mut model = Model::new(grid);
        for (k, profile) in profiles.iter().enumerate() {
            let at = |z: f64| DVec3::new(k as f64, 0.0, z);
            let mut pile = Element::in_project(&grid, "Pile", None, Shape::Linear(LinearDef { role: Default::default(), start: at(-12.0), end: at(-0.5), profile: profile.clone(), roll: 0.0 }));
            pile.kind_data.pile_mut().number = Some(k as u64 + 1);
            model.add(pile).unwrap();
        }
        let marks = ShaftMarks::of(&model, &library);
        // the symbol of the type that is not in the model stays free for a size
        assert_eq!(profiles.each_ref().map(|p| marks.mark(p)), [ShaftMark::Hourglass, ShaftMark::Half, ShaftMark::Open, ShaftMark::Solid]);
        assert_eq!(profiles.each_ref().map(|p| marks.own(p).is_some()), [true, true, false, false]);
    }
}
