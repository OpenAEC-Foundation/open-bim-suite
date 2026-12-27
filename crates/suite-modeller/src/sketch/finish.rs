//! Finishing a sketch: the element or the change it becomes, for a surface, an outline, a
//! profile and a stair.

use super::*;

#[easy_ext::ext(SketchFinishExt)]
pub impl App {
    fn finish_surface(&mut self) {
        let Some(sketch) = self.modeller.sketch.as_mut() else { return };
        let Some(edit) = &sketch.surface else { return };
        let (form, surface) = match surfaces::resolve(sketch, edit) {
            Ok(value) => value,
            Err((index, error)) => {
                surfaces::apply(sketch, SurfaceAction::Select(index));
                sketch.error = error;
                if error.is_none() { self.modeller.refusal = Some(bim_core::Refusal::NotPositive); }
                return;
            }
        };
        if let Some(file) = &sketch.file {
            if !edit.changed && file.original == edit.pages[0].segments && sketch.segments == edit.pages[edit.active].segments {
                return self.leave_sketch();
            }
            // Bind to the original scene item even if selection changes while drawing.
            let (scene, shown) = (file.scene, file.shown);
            let Some((kind, mut source)) = self.model.as_ref().filter(|m| m.id == scene)
                .and_then(|_| self.file_floor_source(shown)) else {
                self.status = crate::app::Status::Error(crate::app::generated_language().text(
                    "Model gewijzigd. Open de profielschets opnieuw.", "Model changed. Reopen the profile sketch.").into());
                return;
            };
            let Shape::Planar(mut slab) = source.shape else { return };
            slab.form = form;
            source.surface = surface;
            let previous = kind.is_none().then(|| self.library.clone());
            let kind = kind.or_else(|| {
                crate::file_floor::Floor::read(self.model.as_ref()?, shown)?.register(&mut self.library, slab.thickness)
            });
            let build = kind.as_deref().and_then(|id| bim_core::BuildUpDef::from_library(&self.library, id));
            source.shape = Shape::Planar(slab.with_build_up(build));
            if self.take_over(source).is_some() {
                self.leave_sketch();
            } else if let Some(previous) = previous {
                self.library = previous;
            }
            return;
        }
        let Some(id) = sketch.element else { return };
        let grid = self.modeller.model.grid;
        let Some(old) = self.modeller.model.get(id) else { return };
        if !edit.changed && sketch.segments == edit.pages[edit.active].segments {
            return self.leave_sketch();
        }
        let Shape::Planar(mut slab) = old.shape_in_project(&grid) else { return };
        slab.form = form;
        let mut next = old.reshaped(&grid, Shape::Planar(slab));
        next.surface = surface;
        match self.modeller.model.replace(next) {
            Ok(()) => {
                self.modeller.sketch = None;
                self.modeller.refusal = None;
                self.show_modelled();
                self.select_modelled(id);
            }
            Err(reason) => self.modeller.refusal = Some(reason),
        }
    }

    /// Tab in the sketch: its largest loop becomes the floor's outline and every other loop an
    /// opening, if the lines close and the kernel can make the floor; else the sketch stays open
    /// and says why.
    fn finish_sketch(&mut self) {
        // a spline under way is part of the sketch as far as it goes
        if let Some(sketch) = self.modeller.sketch.as_mut() {
            sketch.end_spline(false);
        }
        if self.confirm_profile_move() && self.profile_moving() { return; }
        if self.modeller.sketch.as_ref().is_some_and(|s| s.stair) {
            return self.finish_stair_sketch();
        }
        let Some(sketch) = self.modeller.sketch.as_mut() else { return };
        if sketch.surface.as_ref().is_some_and(|e| sketch.file.is_some() || e.custom || e.changed) {
            return self.finish_surface();
        }
        let mut rings = match loops(&sketch.segments) {
            Ok(rings) => rings,
            Err(error) => {
                sketch.error = Some(error);
                return;
            }
        };
        // area reinforcement: every loop an area, the largest first
        if let Some((id, k)) = sketch.bars {
            let mut rings: Vec<Vec<DVec2>> = rings.iter().map(|ring| { let (corners, bows) = apart(ring); bowed(&corners, &bows) }).collect();
            rings.sort_by(|a, b| area2(b).abs().total_cmp(&area2(a).abs()));
            return self.finish_area_sketch(id, k, rings);
        }
        let (element, new, top, zone) = (sketch.element, sketch.new.clone(), sketch.top, sketch.zone);
        let first = sketch.segments.first().map(|line| line.b - line.a);
        let grid = self.modeller.model.grid;
        // the largest loop is the outline, the others are openings in it
        let size = |ring: &Loop| {
            let (corners, bulges) = apart(ring);
            area2(&bowed(&corners, &bulges))
        };
        let Some(largest) = (0..rings.len()).max_by(|a, b| size(&rings[*a]).total_cmp(&size(&rings[*b]))) else { return };
        let (corners, bows) = apart(&rings.remove(largest));
        // a new floor: what the Slab tool makes over the outline's box, given the outline drawn
        let Some(id) = element else {
            let Some((name, level)) = new else { return };
            if self.modeller.sketch.as_ref().is_some_and(|s| s.body) {
                let holes = rings.iter().map(|ring| { let (corners, bows) = apart(ring); bowed(&corners, &bows) }).collect();
                return self.finish_body_sketch(bowed(&corners, &bows), holes, name, level);
            }
            if zone {
                return self.finish_zone_sketch(bowed(&corners, &bows), name, level);
            }
            let (lo, hi) = corners.iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), c| (lo.min(*c), hi.max(*c)));
            let _ = top;
            let (z, ..) = self.work_plane();
            let mut shape = self.shape_for(super::super::ModelTool::Slab, lo.extend(z), hi.extend(z));
            // a roof: a plane from every line of the outline that slopes, each a roof slab
            let settings = self.modeller.placement.of(super::super::ModelTool::Slab);
            if settings.role == bim_core::SlabRole::Roof {
                let ring = bowed(&corners, &bows);
                let own = self.modeller.sketch.as_ref().map(|s| s.slopes.clone()).unwrap_or_default();
                let angles: Vec<f64> = (0..ring.len())
                    .map(|k| {
                        let edge = Segment::line(ring[k], ring[(k + 1) % ring.len()]);
                        own.iter().find(|(a, b, _)| same_line(*a, *b, &edge)).map_or(settings.sill, |(_, _, degrees)| *degrees).to_radians()
                    })
                    .collect();
                if angles.iter().any(|a| *a > 1e-9) {
                    let planes = match bim_core::element::roof_planes(&ring, &angles) {
                        Ok(planes) => planes,
                        Err(refusal) => {
                            self.modeller.refusal = Some(refusal);
                            return;
                        }
                    };
                    let name = self.placed_name(super::super::ModelTool::Slab, name);
                    let before = self.modeller.model.clone();
                    let mut made = Vec::new();
                    for (plane, slope) in planes {
                        let mut part = shape.clone();
                        match &mut part {
                            Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, bulges, slope: rises, .. }, .. }) => {
                                (*outline, *rises) = (plane, slope);
                                holes.clear();
                                bulges.clear();
                            }
                            // a building system: its line is the plane's eave, the plane to its left
                            Shape::System(s) => {
                                let n = plane.len();
                                let edge = slope.map_or(0, |s| s.edge);
                                (s.start, s.end) = (plane[edge % n], plane[(edge + 1) % n]);
                                s.pitch = slope.map_or(0.0, |s| s.angle);
                                let up = (s.end - s.start).normalize_or_zero().perp();
                                s.height = plane.iter().map(|p| (*p - s.start).dot(up)).fold(0.0, f64::max);
                                s.outline = plane;
                            }
                            _ => return,
                        }
                        match self.add_element(name, level.clone(), part) {
                            Ok(id) => made.push(id),
                            // a plane the kernel cannot make: none of the roof is made
                            Err(refusal) => {
                                self.modeller.model = before;
                                self.show_modelled();
                                self.modeller.refusal = Some(refusal);
                                return;
                            }
                        }
                    }
                    self.mitre_roof(&made);
                    self.leave_sketch();
                    if let Some(first) = made.first() {
                        self.select_modelled(*first);
                    }
                    return;
                }
            }
            match &mut shape {
                // its slabs bear on the line drawn first
                Shape::System(s) => {
                    s.outline = bowed(&corners, &bows);
                    if let Some(laid) = first.and_then(|way| bim_core::system::turned(s, way)) {
                        *s = laid;
                    }
                    match laid_openings(s, &rings) {
                        Ok(openings) => s.openings = openings,
                        Err(error) => {
                            if let Some(sketch) = self.modeller.sketch.as_mut() {
                                sketch.error = Some(error);
                            }
                            return;
                        }
                    }
                }
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, bulges, .. }, .. }) => {
                    *outline = corners;
                    *bulges = if bows.iter().any(|b| *b != 0.0) { bows } else { Vec::new() };
                    *holes = rings
                        .iter()
                        .map(|ring| {
                            let (corners, bows) = apart(ring);
                            bowed(&corners, &bows)
                        })
                        .collect();
                }
                _ => return,
            }
            let name = self.placed_name(super::super::ModelTool::Slab, name);
            match self.add_element(name, level, shape) {
                Ok(made) => {
                    self.leave_sketch();
                    self.select_modelled(made);
                }
                Err(refusal) => self.modeller.refusal = Some(refusal),
            }
            return;
        };
        let Some(old) = self.modeller.model.get(id).cloned() else {
            self.modeller.sketch = None;
            self.update_units();
            return;
        };
        let mut shape = old.shape_in_project(&grid);
        // The contour belongs to the same host. Its placed windows and doors remain independent.
        if let Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, height }, openings, .. }) = &mut shape {
            let outer = bowed(&corners, &bows);
            let (lo, hi) = outer.iter().fold((DVec2::MAX, DVec2::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
            let size = hi - lo;
            let Some(dir) = (*end - *start).try_normalize() else { return };
            if size.min_element() <= MEET || !size.is_finite() {
                self.modeller.refusal = Some(bim_core::Refusal::Degenerate);
                return;
            }
            let top_changed = (hi.y - *height).abs() > MEET;
            *end = *start + dir * hi.x;
            *start += dir * lo.x;
            *base += lo.y;
            *height = size.y;
            // Keep rectangular openings editable as objects. Only freeform holes
            // belong to the normalized profile, so a cut is never applied twice.
            let mut made = Vec::new();
            let mut profile_holes = Vec::new();
            let mut curved = vec![(corners.clone(), bows.clone())];
            for ring in &rings {
                let (points, bulges) = apart(ring);
                let (a, b) = points.iter().fold((DVec2::MAX, DVec2::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
                let size = b - a;
                let corner = |p: &DVec2| {
                    ((p.x - a.x).abs() < MEET || (p.x - b.x).abs() < MEET)
                        && ((p.y - a.y).abs() < MEET || (p.y - b.y).abs() < MEET)
                };
                if points.len() == 4 && bulges.iter().all(|v| *v == 0.) && points.iter().all(corner)
                    && (area2(&points).abs() / 2. - size.x * size.y).abs() < MEET {
                    let previous = openings.iter().find(|o| {
                        (o.along - a.x).abs() < MEET && (o.sill - a.y).abs() < MEET
                            && (o.width - size.x).abs() < MEET && (o.height - size.y).abs() < MEET
                    });
                    made.push(bim_core::Opening {
                        along: a.x - lo.x, sill: a.y - lo.y, width: size.x, height: size.y,
                        framing: previous.and_then(|o| o.framing),
                    });
                } else {
                    profile_holes.push(bowed(&points, &bulges));
                    curved.push((points, bulges));
                }
            }
            made.sort_by(|a, b| a.along.total_cmp(&b.along));
            *openings = made;
            let mut wall = old.reshaped(&grid, shape);
            if top_changed { wall.top = None; }
            let normalize = |points: Vec<DVec2>| points.into_iter().map(|p| (p - lo) / size).collect::<Vec<_>>();
            let rectangular = outer.len() == 4 && profile_holes.is_empty() && outer.iter().all(|p| {
                (p.x == lo.x || p.x == hi.x) && (p.y == lo.y || p.y == hi.y)
            }) && (area2(&outer).abs() * 0.5 - size.x * size.y).abs() < 1e-9;
            wall.wall_profile.clear();
            wall.wall_curves.clear();
            if !rectangular {
                if curved.iter().any(|(_, bulges)| bulges.iter().any(|b| *b != 0.0)) {
                    wall.wall_curves = curved.iter().map(|(corners, bulges)| bim_core::element::WallCorner::ring(corners, bulges, |p| (p - lo) / size)).collect();
                }
                wall.wall_profile.push(normalize(outer));
                wall.wall_profile.extend(profile_holes.into_iter().map(normalize));
            }
            match self.modeller.model.replace(wall) {
                Ok(()) => {
                    self.leave_sketch();
                    self.show_modelled();
                    self.select_modelled(id);
                }
                Err(refusal) => self.modeller.refusal = Some(refusal),
            }
            return;
        }
        // a framed wall: as long and as high as the outline reaches, cut to it where it is not
        // that rectangle; every other loop an opening, framed as the wall's type frames them
        if let Shape::System(s) = &mut shape {
            if !s.lies() {
                let ring = bowed(&corners, &bows);
                let (lo, hi) = ring.iter().fold((DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
                let mut openings = Vec::with_capacity(rings.len());
                for hole in &rings {
                    let (hole, bows) = apart(hole);
                    let (a, b) = hole.iter().fold((DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)), |(a, b), p| (a.min(*p), b.max(*p)));
                    let square = bows.iter().all(|b| *b == 0.0) && hole.iter().all(|p| ((p.x - a.x).abs() < MEET || (p.x - b.x).abs() < MEET) && ((p.y - a.y).abs() < MEET || (p.y - b.y).abs() < MEET)) && (area2(&hole).abs() / 2.0 - (b.x - a.x) * (b.y - a.y)).abs() < MEET;
                    if !square {
                        if let Some(sketch) = self.modeller.sketch.as_mut() {
                            sketch.error = Some(SketchError::OpeningNotSquare);
                        }
                        return;
                    }
                    // an opening that was there keeps how it is framed
                    let was = s.openings.iter().find(|o| (o.along - a.x).abs() < MEET && (o.sill - a.y).abs() < MEET && (o.width - (b.x - a.x)).abs() < MEET && (o.height - (b.y - a.y)).abs() < MEET);
                    openings.push(bim_core::Opening { along: a.x - lo.x, sill: a.y - lo.y, width: b.x - a.x, height: b.y - a.y, framing: was.and_then(|o| o.framing) });
                }
                openings.sort_by(|a, b| a.along.total_cmp(&b.along));
                let Some(dir) = (s.end - s.start).try_normalize() else { return };
                let start = s.start;
                (s.start, s.end) = (start + dir * lo.x, start + dir * hi.x);
                s.base += lo.y;
                // a head drawn at another height is no longer the level's
                let head_moved = (hi.y - s.height).abs() > MEET;
                s.height = hi.y - lo.y;
                // the lines of its own grid stay where they stand
                let least = s.member.x + bim_core::LINEAR_TOLERANCE * 2.0;
                s.grid = s.grid.as_ref().map(|own| own.on_face(lo, hi - lo, least));
                s.breaks = s.breaks.iter().map(|b| b - lo.x).filter(|b| *b > 0.0 && *b < hi.x - lo.x).collect();
                // in brickwork an opening stands on a course and ends under one: its sill and
                // its head go to the nearest course, so no sliver of brick is left at them
                // (elements are cut to fit an opening: only courses of bricks hold one)
                if s.system_type.as_ref().is_some_and(|t| t.lintel.is_some()) && s.spacing.y > 0.0 && s.spacing.y <= 0.2 {
                    let rows = (s.height / s.spacing.y).round().max(1.0);
                    let course = s.height / rows;
                    for o in openings.iter_mut() {
                        let sill = (o.sill / course).round() * course;
                        let head = (((o.sill + o.height) / course).round() * course).max(sill + course);
                        (o.sill, o.height) = (sill, head - sill);
                    }
                }
                s.openings = openings;
                let (length, height) = (hi.x - lo.x, hi.y - lo.y);
                let corner = |p: &DVec2| ((p.x - lo.x).abs() < MEET || (p.x - lo.x - length).abs() < MEET) && ((p.y - lo.y).abs() < MEET || (p.y - lo.y - height).abs() < MEET);
                s.outline = if ring.len() == 4 && ring.iter().all(corner) { Vec::new() } else { ring.iter().map(|p| *p - lo).collect() };
                let mut wall = old.reshaped(&grid, shape);
                if head_moved {
                    wall.top = None;
                }
                match self.modeller.model.replace(wall) {
                    Ok(()) => {
                        self.modeller.sketch = None;
                        self.modeller.refusal = None;
                        self.show_modelled();
                        self.select_modelled(id);
                    }
                    Err(refusal) => self.modeller.refusal = Some(refusal),
                }
                return;
            }
        }
        // a lying system takes the outline, its bows as chords; every other loop is an opening in
        // it, a rectangle along its line, cut and trimmed as its type says. Its drilled openings
        // stay as they are.
        if let Shape::System(s) = &mut shape {
            match laid_openings(s, &rings) {
                Ok(openings) => s.openings = openings,
                Err(error) => {
                    if let Some(sketch) = self.modeller.sketch.as_mut() {
                        sketch.error = Some(error);
                    }
                    return;
                }
            }
            s.outline = bowed(&corners, &bows);
            match self.modeller.model.replace(old.reshaped(&grid, shape)) {
                Ok(()) => {
                    self.modeller.sketch = None;
                    self.modeller.refusal = None;
                    self.show_modelled();
                    self.select_modelled(id);
                }
                Err(refusal) => self.modeller.refusal = Some(refusal),
            }
            return;
        }
        let Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, bulges, .. }, .. }) = &mut shape else { return };
        *outline = corners;
        *bulges = if bows.iter().any(|b| *b != 0.0) { bows } else { Vec::new() };
        *holes = rings
            .iter()
            .map(|ring| {
                let (corners, bows) = apart(ring);
                bowed(&corners, &bows)
            })
            .collect();
        match self.modeller.model.replace(old.reshaped(&grid, shape)) {
            Ok(()) => {
                self.modeller.sketch = None;
                self.modeller.refusal = None;
                self.show_modelled();
                self.select_modelled(id);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// Tab in the sketch of a stair: with a line it climbs along and an outline, the stair is the
    /// outline cut into treads across the line from its first point to its last; with the line
    /// alone it runs along the line, as wide as the Stair tool's strip says, a landing on every
    /// corner. Its height and steps are the strip's.
    fn finish_stair_sketch(&mut self) {
        let Some(sketch) = self.modeller.sketch.as_mut() else { return };
        let (path, name, level) = match (&sketch.path[..], sketch.new.clone()) {
            ([_, _, ..], Some((name, level))) => (sketch.path.clone(), name, level),
            _ => {
                sketch.error = Some(SketchError::NoPath);
                return;
            }
        };
        let (foot, head) = (path[0], path[path.len() - 1]);
        let drawn = match loops(&sketch.segments) {
            Ok(rings) => {
                // the largest loop is its outline
                let size = |ring: &Loop| {
                    let (corners, bulges) = apart(ring);
                    area2(&bowed(&corners, &bulges)).abs()
                };
                let Some(largest) = rings.iter().max_by(|a, b| size(a).total_cmp(&size(b))) else { return };
                let (corners, bows) = apart(largest);
                Some(bim_core::StairShape::Outline { outline: bowed(&corners, &bows), foot, head })
            }
            Err(SketchError::Empty) => None,
            Err(error) => {
                sketch.error = Some(error);
                return;
            }
        };
        let (z, ..) = self.work_plane();
        let mut shape = self.shape_for(super::super::ModelTool::Stair, foot.extend(z), head.extend(z));
        let Shape::Planar(PlanarDef { form: PlanarForm::Stair { shape: lies, .. }, .. }) = &mut shape else { return };
        *lies = match drawn {
            Some(outline) => outline,
            None => {
                let s = self.modeller.placement.of(super::super::ModelTool::Stair);
                bim_core::StairShape::Run { path, width: s.width, winders: s.winders }
            }
        };
        let name = self.placed_name(super::super::ModelTool::Stair, name);
        match self.add_element(name, level, shape) {
            Ok(made) => {
                self.leave_sketch();
                self.select_modelled(made);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }
}
