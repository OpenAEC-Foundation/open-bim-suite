//! What the mouse and the keys do in a sketch: a click, a selection box, hovering, the tools and
//! their keys, Enter, Delete and Escape.

use super::*;

#[easy_ext::ext(SketchClicksExt)]
pub impl App {
    /// A click in the viewport while the sketch is open. False when none is.
    fn sketch_click(&mut self, x: f32, y: f32, width: f32, height: f32, add: bool) -> bool {
        if self.confirm_profile_move() { return true; }
        let Some(tool) = self.modeller.sketch.as_ref().map(|s| s.tool) else { return false };
        self.modeller.refusal = None;
        match tool {
            SketchTool::Copy if self.modeller.sketch.as_ref().is_some_and(|s| s.picked.is_none()) => {
                let under = self.sketch_line_under(x, y, width, height).map(|(index, _)| index);
                self.modeller.sketch.as_mut().unwrap().choose(under.into_iter().collect());
            }
            SketchTool::Copy | SketchTool::Line | SketchTool::Rectangle | SketchTool::Circle | SketchTool::Arc | SketchTool::Ellipse | SketchTool::Spline | SketchTool::Path => {
                let p = self.sketch_point(x, y, width, height, None);
                // F3 switched every snap off for this click only
                self.modeller.snaps_off_once = false;
                if let (Some(p), Some(sketch)) = (p, self.modeller.sketch.as_mut()) {
                    sketch.place(p);
                }
            }
            SketchTool::Trace => {
                let line = self.traceable_under(x, y, width, height);
                if let (Some(line), Some(sketch)) = (line, self.modeller.sketch.as_mut()) {
                    sketch.take_over(line);
                }
            }
            SketchTool::Trim => {
                let under = self.sketch_line_under(x, y, width, height);
                if let (Some((index, at)), Some(sketch)) = (under, self.modeller.sketch.as_mut()) {
                    sketch.segments = trimmed(&sketch.segments, index, at);
                    sketch.picked = None;
                    sketch.error = None;
                }
            }
            SketchTool::Pick => {
                let under = self.sketch_line_under(x, y, width, height).map(|(index, _)| index);
                if let Some(sketch) = self.modeller.sketch.as_mut() {
                    sketch.vertex = None;
                    if !add {
                        sketch.corners.clear();
                    }
                    // a click on a line selects it; with Shift it joins the selection, or leaves
                    // it when it was in it; a click on nothing lets the selection go
                    let mut chosen = sketch.chosen();
                    match (under, add) {
                        (Some(i), true) if chosen.contains(&i) => chosen.retain(|k| *k != i),
                        (Some(i), true) => chosen.push(i),
                        (Some(i), false) => chosen = vec![i],
                        (None, true) => {}
                        (None, false) => chosen.clear(),
                    }
                    sketch.choose(chosen);
                }
            }
        }
        true
    }

    /// A drag over the viewport while the sketch is open: with the Pick tool, the points inside the
    /// box are selected when it is done, with the lines that lie between them, so a move takes
    /// those points and no others (Shift adds to the selection). Over no point it takes lines: the box is read as the
    /// box selection of the model is in the Modeller: drawn from left to right it takes the lines it
    /// touches, drawn from right to left only those wholly inside (the other way round in a fixed
    /// view). False when no sketch is open.
    fn sketch_box(&mut self, from: Vec2, to: Vec2, width: f32, height: f32, done: bool, add: bool) -> bool {
        let Some(sketch) = self.modeller.sketch.as_ref() else { return false };
        self.box_select = None;
        if !done || sketch.tool != SketchTool::Pick || sketch.moving.is_some() {
            return true;
        }
        let (lo, hi) = (from.min(to), from.max(to));
        let crossing = !self.fixed_view() && from.x < to.x || self.fixed_view() && to.x < from.x;
        let inside = |p: Vec2| p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y;
        let corners = [lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y)];
        let crosses = |a: Vec2, b: Vec2, c: Vec2, d: Vec2| {
            let side = |p: Vec2, q: Vec2, r: Vec2| (q - p).perp_dot(r - p);
            side(a, b, c) * side(a, b, d) <= 0.0 && side(c, d, a) * side(c, d, b) <= 0.0
        };
        // (the points, before the lines: a line with one end in the box does not come with it)
        let points: Vec<DVec2> = sketch.points().into_iter().filter(|p| self.on_screen(sketch.lift(*p), width, height).is_some_and(|(x, y)| inside(Vec2::new(x, y)))).collect();
        let crossing = crossing && points.is_empty();
        let inner: Vec<usize> = sketch.segments.iter().enumerate().filter(|(_, s)| {
            // the points of the line on the screen: a line with a point out of sight is not taken
            let shown: Option<Vec<Vec2>> = s.chords().into_iter().map(|p| self.on_screen(sketch.lift(p), width, height).map(|(x, y)| Vec2::new(x, y))).collect();
            let Some(shown) = shown else { return false };
            if !crossing {
                return shown.iter().all(|p| inside(*p));
            }
            shown.iter().any(|p| inside(*p)) || shown.windows(2).any(|w| (0..4).any(|k| crosses(w[0], w[1], corners[k], corners[(k + 1) % 4])))
        }).map(|(i, _)| i).collect();
        let (mut chosen, mut corners) = if add { (sketch.chosen(), sketch.vertex.into_iter().chain(sketch.corners.iter().copied()).collect::<Vec<_>>()) } else { Default::default() };
        corners.extend(points);
        for i in inner {
            if !chosen.contains(&i) {
                chosen.push(i);
            }
        }
        if let Some(sketch) = self.modeller.sketch.as_mut() {
            sketch.vertex = None;
            sketch.corners = corners;
            sketch.choose(chosen);
        }
        true
    }

    /// The cursor rests at (x, y) over the sketch: the line under way runs to it. False when no
    /// sketch is open.
    fn sketch_hover(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        if self.modeller.sketch.is_none() {
            return false;
        }
        // In pick mode only the cursor's position on the plane is needed.
        // Avoid rebuilding every snap candidate in the project on each mouse move.
        if self.modeller.sketch.as_ref().is_some_and(|s| s.tool == SketchTool::Pick) {
            let at = self.sketch_plane_point(x,y,width,height);
            let snapped = at.and_then(|p| self.snapped_move(p, width, height));
            let sketch = self.modeller.sketch.as_mut().unwrap();
            sketch.cursor = at;
            if let (Some(m),Some(p)) = (&mut sketch.moving,at) {
                let origin = *m.motion.origin.get_or_insert(p);
                let d = snapped.unwrap_or(((p-origin)/ROUND).round()*ROUND);
                m.motion.cursor = sketch.face.map_or(d.extend(0.), |f| f.along*d.x + DVec3::Z*d.y);
                sketch.preview_move();
            }
            return true;
        }
        // a new floor lies where the strip of the Slab tool says now
        let (z, storey, _) = self.work_plane();
        let (floor, stair) = (super::super::slab_top(z, storey, &self.modeller.placement.of(super::super::ModelTool::Slab)), z + self.modeller.placement.of(super::super::ModelTool::Stair).offset);
        if let Some(sketch) = self.modeller.sketch.as_mut().filter(|s| s.new.is_some()) {
            sketch.top = if sketch.stair { stair } else { floor };
        }
        let p = self.sketch_point(x, y, width, height, None);
        let tracing = self.modeller.sketch.as_ref().filter(|s| s.tool == SketchTool::Trace).and_then(|_| self.traceable_under(x, y, width, height));
        if let Some(sketch) = self.modeller.sketch.as_mut() {
            sketch.cursor = p;
            sketch.tracing = tracing;
        }
        true
    }

    /// The two letters of the sketch's commands: as they come, or as the user set them.
    fn sketch_pairs(&self) -> Vec<(String, SketchKey)> {
        match &self.modeller.sketch_pairs {
            Some(own) => own.iter().filter_map(|(letters, k)| Some((letters.clone(), KEY_PAIRS.get(*k)?.1))).collect(),
            None => KEY_PAIRS.iter().map(|(letters, k)| (letters.to_string(), *k)).collect(),
        }
    }

    /// A key in the sketch. The tools take two letters, as elsewhere in the Modeller: LI line, RC
    /// rectangle, CI circle, AR arc, EL ellipse, SP spline, PK pick lines, TR trim, CO copy and
    /// LP a stair's climb line (the same pair again lets the tool go); CL closes a chain of lines
    /// under way. The first letter waits in `Sketch::pending` for its pair, whatever the time;
    /// Esc lets it go. H, alone, takes the slope of the picked line of a roof's outline away or
    /// gives it back.
    fn sketch_key(&mut self, key: char) {
        let pairs = self.sketch_pairs();
        let Some(sketch) = self.modeller.sketch.as_mut() else { return };
        if let Some(m) = &mut sketch.moving {
            m.motion.key(key);
            sketch.preview_move();
            return;
        }
        sketch.held = None;
        if key.eq_ignore_ascii_case(&'g') { return sketch.begin_point_move(); }
        let key = key.to_ascii_lowercase();
        if key == 'h' {
            sketch.pending = None;
            if let Some(line) = sketch.picked.and_then(|k| sketch.segments.get(k)).copied() {
                match sketch.slopes.iter().position(|(a, b, _)| same_line(*a, *b, &line)) {
                    Some(k) if sketch.slopes[k].2 == 0.0 => drop(sketch.slopes.remove(k)),
                    Some(k) => sketch.slopes[k].2 = 0.0,
                    None => sketch.slopes.push((line.a, line.b, 0.0)),
                }
            }
            return;
        }
        let Some(first) = sketch.pending.take() else {
            sketch.pending = pairs.iter().any(|(pair, _)| pair.starts_with(key)).then_some(key);
            return;
        };
        let pair: String = [first, key].iter().collect();
        match pairs.iter().find(|(p, _)| *p == pair) {
            Some((_, SketchKey::Close)) => {
                sketch.close_chain();
            }
            Some((_, SketchKey::Tool(tool))) => self.sketch_set_tool(*tool),
            // no such pair: the second letter may start one of its own
            None => sketch.pending = pairs.iter().any(|(p, _)| p.starts_with(key)).then_some(key),
        }
    }

    /// Takes `tool` (the same tool again lets it go): from its two letters or the ribbon. A line
    /// or arc under way carries on into the other; the Copy tool keeps the line picked; the
    /// climb line is a stair's only.
    fn sketch_set_tool(&mut self, tool: SketchTool) {
        let Some(sketch) = self.modeller.sketch.as_mut() else { return };
        sketch.pending = None;
        if tool == SketchTool::Path && !sketch.stair {
            return;
        }
        // a spline under way is done with when another tool is taken
        if tool != SketchTool::Spline {
            sketch.end_spline(false);
        }
        sketch.held = None;
        if tool == SketchTool::Copy {
            sketch.tool = SketchTool::Copy;
            (sketch.first, sketch.second) = (None, None);
            return;
        }
        let continues = matches!((sketch.tool, tool), (SketchTool::Line, SketchTool::Arc) | (SketchTool::Arc, SketchTool::Line));
        sketch.tool = if sketch.tool == tool { SketchTool::Pick } else { tool };
        if !continues {
            sketch.first = None;
        }
        sketch.second = None;
        sketch.vertex = None;
        sketch.corners.clear();
        sketch.picked = None;
    }

    /// The right button in the sketch, which has no menu: a spline under way ends; an outline that
    /// closes becomes the element, as Enter makes it; else the line under way stops, then the tool
    /// lets go, as Esc does, but the sketch stays. False when no sketch is open.
    fn sketch_right_click(&mut self) -> bool {
        let Some(sketch) = self.modeller.sketch.as_mut() else { return false };
        if sketch.end_spline(false) {
            return true;
        }
        let closes = !sketch.stair && loops(&sketch.segments).is_ok();
        if closes {
            self.finish_sketch();
            return true;
        }
        if let Some(sketch) = self.modeller.sketch.as_mut() {
            sketch.pending = None;
            if sketch.first.is_some() {
                (sketch.first, sketch.second) = (None, None);
            } else if sketch.tool != SketchTool::Pick {
                sketch.tool = SketchTool::Pick;
            }
        }
        true
    }

    /// Enter in the sketch: a spline under way ends; else the sketch finishes, as Tab does.
    fn sketch_enter(&mut self) {
        if self.modeller.sketch.as_mut().is_some_and(|s| s.end_spline(false)) {
            return;
        }
        self.finish_sketch();
    }

    /// Delete in the sketch: the lines selected go. False when no sketch is open.
    fn sketch_delete(&mut self) -> bool {
        let Some(sketch) = self.modeller.sketch.as_mut() else { return false };
        if let Some(m) = &mut sketch.moving {
            m.motion.typed.pop();
            sketch.preview_move();
            return true;
        }
        sketch.held = None;
        sketch.corners.clear();
        // every line selected goes, from the last, so the places of the others hold
        let chosen = sketch.chosen();
        sketch.picked = None;
        sketch.selection.clear();
        for index in chosen.into_iter().rev() {
            sketch.segments.remove(index);
            sketch.error = None;
        }
        true
    }

    /// Esc in the sketch: a letter waiting for its pair goes, a spline under way is dropped, a line under way stops, then the tool goes, then the sketch leaves with
    /// the floor unchanged. False when no sketch is open.
    fn sketch_escape(&mut self) -> bool {
        let Some(sketch) = self.modeller.sketch.as_mut() else { return false };
        if let Some(drag) = sketch.held.take().or_else(|| sketch.moving.take().map(|m| m.drag)) {
            sketch.segments = drag.before;
            if sketch.vertex.is_some() { sketch.vertex = Some(drag.targets[0]); }
            sketch.corners = drag.corners;
            return true;
        }
        if sketch.pending.take().is_some() {
            // a letter waiting for its pair goes, and nothing else
        } else if sketch.tool == SketchTool::Pick && sketch.first.is_none() && (sketch.picked.is_some() || sketch.vertex.is_some() || !sketch.corners.is_empty()) {
            // the lines and corners selected are let go; the sketch stays
            sketch.vertex = None;
            sketch.corners.clear();
            sketch.picked = None;
            sketch.selection.clear();
        } else if !sketch.spline.is_empty() {
            sketch.spline.clear();
        } else if sketch.first.is_some() {
            (sketch.first, sketch.second) = (None, None);
        } else if sketch.tool == SketchTool::Path && !sketch.path.is_empty() {
            // the line as far as it is drawn stays; the tool lets go
            sketch.tool = SketchTool::Pick;
        } else if sketch.tool != SketchTool::Pick {
            sketch.tool = SketchTool::Pick;
        } else {
            self.leave_sketch();
        }
        true
    }

    fn surface_edit(&mut self, action: SurfaceAction) {
        if let Some(sketch) = &mut self.modeller.sketch {
            self.modeller.refusal = None;
            surfaces::apply(sketch, action);
        }
    }
}
