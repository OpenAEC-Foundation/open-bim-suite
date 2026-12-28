use crate::app::selecting::pickable_at;
use super::*;
use crate::app::ext::*;

#[easy_ext::ext(DispatchExt)]
pub impl App {
    fn next_drawing_hit(&self, model: &crate::model::Model, origin: Vec3, dir: Vec3, front: (usize,usize), cursor: [f32;4]) -> Option<(usize,usize)> {
        let (_, Some(selected)) = self.selected? else { return None };
        let units = self.explode_index.as_ref()?;
        let index = self.pick_index.as_ref().and_then(|(_, i)| i.get());
        let hidden = self.hidden_test();
        let shown = self.shown();
        let matrix = self.model_matrix();
        let cast = |skip: &dyn Fn(u64) -> bool| {
            pick_triangle(model, &self.visible, origin, dir, &|_,_| Vec3::ZERO,
                &|p| shown(matrix.transform_point3(p)),
                &|l,v| hidden(l,v) || matches!(units.owner(units.unit(l,v)), Some(crate::explode::UnitOwner::Element(id)) if skip(id)),
                index)
        };
        // Most clicks are elsewhere. Avoid traversing an unrelated stack.
        if pickable_at(model, front.0, front.1) != Pickable::Element(selected) {
            cast(&|id| id != selected)?;
        }
        let mut skipped = std::collections::HashSet::new();
        let mut current = front;
        loop {
            let Pickable::Element(id) = pickable_at(model,current.0,current.1) else {return None};
            if !skipped.insert(id) { return None; }
            let next = cast(&|id| skipped.contains(&id));
            if id == selected {
                if next.is_some() { return next; }
                // Offset profiles can leave the projected reference axis outside
                // the solid. Offer it after the last face, as on blank paper.
                let [x,y,w,h] = cursor;
                let near = self.shown_modelled(self.element_near(x,y,w,h)?)?;
                if skipped.contains(&near) { return None; }
                let bounds = model.element_bounds(near)?;
                if !shown(matrix.transform_point3(Vec3::from(bounds.center()))) { return None; }
                return model.element_ranges(near).into_iter().find_map(|(layer, first, len)| {
                    let vertex = *model.layers[layer].indices.get(first as usize)?;
                    (len >= 3 && self.visible.get(layer).copied().unwrap_or(true) && !hidden(layer, vertex))
                        .then_some((layer, first as usize / 3))
                });
            }
            current = next?;
        }
    }

    /// Whether what lies under the cursor is marked as what a click would select: with no tool
    /// on that takes the click or follows the cursor itself.
    fn preselects(&self) -> bool {
        self.model.is_some() && self.measure.tool.is_none() && !self.plane_picking && !self.explode_on && (!self.modeller.in_modeller || self.selecting())
    }

    /// The element or layer a first click at (x, y) selects with no tool on, in the order of
    /// [`pick`](DispatchExt::pick): none where that takes a grid line, a level or a structural
    /// object, which are no elements.
    fn click_takes(&mut self, x: f32, y: f32, width: f32, height: f32) -> Option<Pickable> {
        let model = self.model.clone()?;
        let (width, height) = (width.max(1.0), height.max(1.0));
        if let Some(id) = self.plan_symbol_at(x, y, width, height) {
            return Some(Pickable::Element(id));
        }
        let (origin, dir, hit) = self.hit_under(&model, x, y, width, height);
        let mm = self.model_matrix();
        let triangle = hit.and_then(|(l, t, s)| face_at(&model.layers[l], t, origin - s, dir).map(|(p, _)| mm.transform_point3(p + s)));
        let through_grid = self.shown_view().is_some() && self.modeller.in_modeller && hit.is_some();
        if self.grid_under(x, y, width, height, triangle).is_some_and(|g| !(through_grid && self.picked_grid == Some(g)))
            || self.level_under(x, y, width, height, triangle).is_some()
            || self.pick_structural(x, y, width, height, triangle).is_some()
        {
            return None;
        }
        match hit {
            Some((l, t, _)) => Some(pickable_at(&model, l, t)),
            None if self.modeller.in_modeller => self.element_near(x, y, width, height).and_then(|id| self.shown_modelled(id)).map(Pickable::Element),
            None => None,
        }
    }

    /// The cursor is at (x, y): what a click there would select is marked. Looked up no sooner
    /// again than the last time took twice, so a large model does not hold the cursor up; what
    /// was passed over then is looked up on a next frame, so it is right where the cursor rests.
    fn preselect_at(&mut self, x: f32, y: f32, width: f32, height: f32) {
        if self.hovered_last.is_some_and(|(end, took)| end.elapsed() < 2 * took) {
            self.hover_due = Some((x, y, width, height));
            return;
        }
        self.hover_due = None;
        let start = Instant::now();
        let under = self.click_takes(x, y, width, height);
        self.mark_hovered(under);
        self.hovered_last = Some((Instant::now(), start.elapsed()));
    }

    /// A frame later: the look-up that was put off.
    fn preselect_due(&mut self) {
        let Some((x, y, width, height)) = self.hover_due else { return };
        if self.preselects() { self.preselect_at(x, y, width, height) } else { self.preselect_off() }
    }

    fn pick(&mut self, x: f32, y: f32, width: f32, height: f32, add: bool) {
        let Some(model) = self.model.clone() else { return };
        let (width, height) = (width.max(1.0), height.max(1.0));
        let (origin, dir) = self.screen(width, height).ray(Vec2::new(x, y));
        self.clicked = Some((self.clicked.map_or(1, |c| c.0 + 1), origin, dir));
        // what was picked before: a click on an element of a group picks the group, unless Tab went
        // into it (then that element alone)
        let was = (self.modeller.in_modeller && !self.modeller.model.groups().is_empty()).then(|| self.selected_modelled());
        // the one element selected before: a slab clicked again gives its area reinforcement
        let had = (self.modeller.in_modeller && !add).then(|| self.defined().map(|e| e.id)).flatten();
        // a click puts grabbed elements down
        if self.put_grab_down() || self.curtain_line_click(x, y, width, height) {
            return;
        }
        #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
        if self.cloud_registering() {
            return self.register_click(x, y, width, height);
        }
        if self.rebar_point_click(x,y,width,height) { return; }
        if self.ceiling_room_click(x, y, width, height) {
            return;
        }
        if self.split_click(x, y, width, height) {
            return;
        }
        if self.ramp_click(x, y, width, height) {
            return;
        }
        if self.path_click(x, y, width, height) {
            return;
        }
        if self.sketch_click(x, y, width, height, add) {
            return;
        }
        if self.modeller.transform.is_some() {
            return self.transform_click(x, y, width, height);
        }
        if self.modeller.offset.is_some() {
            if self.offset_run_click(x, y, width, height) {
                return;
            }
            return self.offset_click(x, y, width, height);
        }
        if self.modeller.pair_edit.is_some() {
            if self.trim_click(x, y, width, height) {
                return;
            }
            return self.pair_click(x, y, width, height);
        }
        if self.modeller.grid_tool {
            return self.grid_click(x, y, width, height);
        }
        if self.modeller.curtain.is_some() {
            return self.curtain_click(x, y, width, height, add);
        }
        if self.modeller.rebar_on.is_some() {
            return self.rebar_second(x, y, width, height);
        }
        if self.modeller.tool.is_some() {
            return self.model_click(x, y, width, height);
        }
        // (beside the ends of a wall picked by a click it lets them go, and selects)
        if self.modeller.edit.is_some() && !self.leave_ends() {
            if self.mesh_pick(x, y, width, height, add) { return; }
            return self.edit_click();
        }
        if let Some(tool) = self.measure.tool.filter(|_| !self.plane_picking) {
            if tool == Tool::Dimension && !(self.annotates && self.modeller.in_modeller && self.can_walk()) {
                return;
            }
            if self.measure.placing_dimension() {
                let vp = self.camera.view_proj(width / height.max(1.));
                if let Some(crate::measure::Measurement::Dimension { span, offset }) = self.measure.dimension_at(vp, x, y, width, height) {
                    let dim = crate::document::Dimension3d {
                        view: self.active_plan.as_deref().map(str::to_owned),
                        start: span.p1.to_array(),
                        end: span.p2.to_array(),
                        offset: offset.to_array(),
                        extensions: span.extensions.iter().map(|(a, b)| (a.to_array(), b.to_array())).collect(),
                    };
                    if !self.document.dimensions_3d.contains(&dim) {
                        std::sync::Arc::make_mut(&mut self.document.dimensions_3d).push(dim);
                    }
                    self.measure.picks.clear();
                    self.measure.hover = None;
                    self.hover_request = None;
                }
                return;
            }
            let screen = self.screen(width, height);
            let holds = self.hover_scene_holds() && self.measure.hover.as_ref().is_some_and(|h| h.holds_for(&screen, Vec2::new(x, y)));
            if !holds {
                self.measure.hover = self.measure_hover(&model, x, y, width, height);
            }
            let Some(hover) = self.measure.hover.clone() else { return };
            self.measure.click(&model, &hover, &self.model_matrix());
            if self.measure.placing_dimension() {
                self.measure.hover = None;
                self.hover_request = Some((x, y, width, height));
            }
            if self.moving_model.is_some() {
                self.move_model_by_line();
                return;
            }
            // the measured element is also selected (shows its properties)
            if tool == Tool::Volume {
                self.click(Some(pickable_at(&model, hover.layer, hover.triangle)), false);
            }
            return;
        }
        if !self.plane_picking && self.modeller.rebar_tool.is_none() {
            if let Some(id) = self.plan_symbol_at(x,y,width,height) {
                return self.click(Some(Pickable::Element(id)), add);
            }
        }
        let (origin, dir, hit) = self.hit_under(&model, x, y, width, height);
        if self.plane_picking {
            let mm = self.model_matrix();
            if let (Some((l, t, s)), Some(world)) = (hit, self.world_bounds()) {
                if let Some((point, normal)) = face_at(&model.layers[l], t, origin - s, dir) {
                    let (point, mut normal) = (mm.transform_point3(point + s), mm.transform_vector3(normal));
                    // the face as seen: its normal towards the viewer
                    if normal.dot(mm.transform_vector3(dir)) > 0.0 {
                        normal = -normal;
                    }
                    if let Some(p) = SectionPlane::on_face(point, normal, &world) {
                        self.plane = Some(p);
                        self.plane_placed = Some(p);
                        self.plane_picking = false;
                    }
                }
            }
            return;
        }
        // the curtain wall selected clicked again on a mullion or a transom: its grid line, and
        // then that member alone
        if self.modeller.rebar_tool.is_none() {
            let on = hit.map(|(l, t, _)| match pickable_at(&model, l, t) {
                Pickable::Element(id) => id,
                Pickable::Layer(_) => u64::MAX,
            });
            if self.curtain_part_click(had, on, x, y, width, height) {
                return;
            }
        }
        // the slab selected clicked again in area reinforcement of it: that first, and only then
        // what lies under the slab
        if let Some(id) = had.filter(|_| self.modeller.rebar_tool.is_none() && self.picked_area().is_none()) {
            if hit.is_some_and(|(l, t, _)| pickable_at(&model, l, t) == Pickable::Element(id.0)) {
                self.area_clicked(had, x, y, width, height);
                if self.picked_area().is_some() {
                    return;
                }
            }
        }
        // A second click where elements overlap advances to the next visible
        // owner. In 3D the usual front face remains the pick.
        let next = if !add && self.shown_view().is_some() && self.modeller.in_modeller
            && !self.explode_on && self.modeller.rebar_tool.is_none()
        {
            hit.and_then(|(l,t,_)| self.next_drawing_hit(&model, origin, dir, (l,t), [x,y,width,height]))
                .map(|(l,t)| (l,t,Vec3::ZERO))
        } else {None};
        let hit = next.or(hit);
        // a grid line, unless a triangle lies clearly in front of it (its bubbles always); then a
        // structural node or member, the same; Ctrl adds or removes it, keeping the rest of the
        // selection
        let mm = self.model_matrix();
        let triangle = hit.and_then(|(l, t, s)| face_at(&model.layers[l], t, origin - s, dir).map(|(p, _)| mm.transform_point3(p + s)));
        // (a reinforcement tool takes the element under the cursor, also where a grid line lies on it)
        let reinforcing = self.modeller.rebar_tool.is_some();
        // A grid drawn over a member remains selectable. Once picked, let the
        // next click through to the member and any further overlapping parts.
        let through_grid = !add && self.shown_view().is_some() && self.modeller.in_modeller
            && hit.is_some();
        if let Some(g) = self.grid_under(x, y, width, height, triangle).filter(|&g| {
            !reinforcing && !(through_grid && (self.picked_grid == Some(g) || next.is_some()))
        }) {
            // with Shift or Ctrl it joins the grid lines picked, or leaves them
            if add {
                let mut grids = self.grids_picked();
                match grids.iter().position(|&p| p == g) {
                    Some(k) => drop(grids.remove(k)),
                    None => grids.push(g),
                }
                return self.set_picked_grids(grids);
            }
            return self.pick_grid(Some(g));
        }
        // a level line of a section opens the level's form: its height is changed there
        if let Some(path) = self.level_under(x, y, width, height, triangle).filter(|_| !reinforcing && !add) {
            self.sel.clear();
            self.selection_changed();
            let _ = self.update(crate::app::Message::PickLevel(Some(path.as_str().into())));
            return;
        }
        if let Some(h) = self.pick_structural(x, y, width, height, triangle).filter(|_| !reinforcing) {
            self.click_structural(h.element, add);
            return;
        }
        // a click that hits no body takes the modelled element whose line it is beside: a curtain
        // wall or a beam seen from above is too thin to click on
        if hit.is_none() && self.modeller.in_modeller {
            if let Some(near) = self.element_near(x, y, width, height).and_then(|id| self.shown_modelled(id)) {
                self.click(Some(Pickable::Element(near)), add);
                if let Some(was) = &was {
                    crate::app::modeller::GroupsExt::pick_whole_group(self, was, add);
                }
                self.area_clicked(had, x, y, width, height);
                return;
            }
        }
        self.click(hit.map(|(l, t, _)| pickable_at(&model, l, t)), add);
        if let Some(was) = was.as_ref().filter(|_| self.modeller.rebar_tool.is_none()) {
            crate::app::modeller::GroupsExt::pick_whole_group(self, was, add);
        }
        if self.modeller.in_modeller && self.modeller.rebar_tool.is_none() {
            self.area_clicked(had, x, y, width, height);
        }
        // a reinforcement tool: what is clicked is reinforced, or its stretch or line starts there
        if let Some(tool) = self.modeller.rebar_tool {
            self.rebar_first(tool, x, y, width, height);
        }
    }
}
