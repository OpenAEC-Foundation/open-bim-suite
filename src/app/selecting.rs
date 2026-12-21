use super::*;

impl App {
    /// The right pane follows what is picked: a selection shows its properties, and a model picked
    /// in the explorer gives way to it.
    pub(in crate::app) fn follow_selection(&mut self) {
        let selected = self.selected.is_some() || !self.structural.selected.is_empty() || self.picked_grid.is_some();
        if selected && !self.had_selection {
            self.picked_model = None;
            self.side_tab = SideTab::Properties;
        }
        self.had_selection = selected;
    }

    pub(in crate::app) fn hover_scene(&self) -> HoverScene {
        (self.active_section(), self.plane, self.visible.clone(), self.hidden.clone())
    }

    pub(in crate::app) fn hover_scene_holds(&self) -> bool {
        self.hover_scene.as_ref().is_some_and(|(section, plane, visible, hidden)| {
            *section == self.active_section() && *plane == self.plane && *visible == self.visible && Arc::ptr_eq(hidden, &self.hidden)
        })
    }

    /// The section or the shown layers changed under the hover: look again where the cursor rests.
    pub(in crate::app) fn refresh_hover(&mut self) {
        if self.measure.hover.is_none() || self.hover_scene_holds() {
            return;
        }
        if let Some(h) = self.measure.hover.take() {
            self.hover_request = Some((h.cursor.x, h.cursor.y, h.screen.size.0, h.screen.size.1));
            self.hover_last = None;
            self.update_hover();
        }
    }

    /// Selects what is under the cursor: the nearest visible triangle, then its element (or the
    /// whole layer when the format has no elements); empty space clears the selection. While
    /// placing the section plane, puts it on the face under the cursor instead; while measuring,
    /// hands the click to the measure tool, with what is highlighted under the cursor.
    /// A right click (or a long press) at (x, y): what lies there is selected, unless it already
    /// is; empty space keeps the selection. The menu opens there.
    pub(in crate::app) fn context_click(&mut self, x: f32, y: f32, width: f32, height: f32) {
        let Some(model) = self.model.clone() else { return };
        if self.plane_picking {
            return;
        }
        let (width, height) = (width.max(1.0), height.max(1.0));
        let (origin, dir, hit) = self.cast(&model, x, y, width, height);
        let mm = self.model_matrix();
        let triangle = hit.and_then(|(l, t, s)| face_at(&model.layers[l], t, origin - s, dir).map(|(p, _)| mm.transform_point3(p + s)));
        if let Some(h) = self.pick_structural(x, y, width, height, triangle) {
            if !self.structural.selected.contains(&h.element) {
                self.click_structural(h.element, false);
            }
        } else if let Some(g) = self.grid_under(x, y, width, height, triangle) {
            // a grid line not picked yet is picked, so the menu's Delete takes it
            if !self.grids_picked().contains(&g) {
                self.pick_grid(Some(g));
            }
        } else if let Some(item) = hit.map(|(l, t, _)| pickable_at(&model, l, t)) {
            if !self.sel.contains(item) {
                self.click(Some(item), false);
            }
        }
        self.context_menu = Some(Vec2::new(x, y));
    }

    /// Something is selected: elements or layers, or structural objects picked by a click.
    pub(crate) fn has_selection(&self) -> bool {
        !self.sel.is_empty() || !self.structural.selected.is_empty()
    }

    /// The selection as unit keys, the structural objects picked by a click included.
    fn selection_keys(&self) -> impl Iterator<Item = UnitKey> + '_ {
        let structural = self.structural.selected.iter().map(|&id| Pickable::Element(id));
        self.sel.items().iter().copied().chain(structural).map(|i| self.item_key(i))
    }

    pub(crate) fn scene_dimensions(&self) -> impl Iterator<Item = (usize, &crate::document::Dimension3d)> {
        let scene = self.can_walk();
        self.document.dimensions_3d.iter().enumerate().filter(move |(_, d)| scene && d.view.as_deref() == self.active_plan.as_deref())
    }

    pub(crate) fn pick(&mut self, x: f32, y: f32, width: f32, height: f32, add: bool) {
        let Some(model) = self.model.clone() else { return };
        let (width, height) = (width.max(1.0), height.max(1.0));
        // a click puts grabbed elements down
        if self.put_grab_down() {
            return;
        }
        if self.rebar_point_click(x,y,width,height) { return; }
        if self.sketch_click(x, y, width, height) {
            return;
        }
        if self.modeller.transform.is_some() {
            return self.transform_click(x, y, width, height);
        }
        if self.modeller.offset.is_some() {
            return self.offset_click(x, y, width, height);
        }
        if self.modeller.pair_edit.is_some() {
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
        if self.modeller.edit.is_some() {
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
        let (origin, dir, hit) = self.cast(&model, x, y, width, height);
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
        // a grid line, unless a triangle lies clearly in front of it (its bubbles always); then a
        // structural node or member, the same; Ctrl adds or removes it, keeping the rest of the
        // selection
        let mm = self.model_matrix();
        let triangle = hit.and_then(|(l, t, s)| face_at(&model.layers[l], t, origin - s, dir).map(|(p, _)| mm.transform_point3(p + s)));
        // (a reinforcement tool takes the element under the cursor, also where a grid line lies on it)
        let reinforcing = self.modeller.rebar_tool.is_some();
        if let Some(g) = self.grid_under(x, y, width, height, triangle).filter(|_| !reinforcing) {
            // with Shift or Ctrl it joins the grid lines picked, or leaves them
            if add {
                let mut grids = self.grids_picked();
                match grids.iter().position(|&p| p == g) {
                    Some(k) => drop(grids.remove(k)),
                    None => grids.push(g),
                }
                self.modeller.grid_edit = None;
                return self.set_picked_grids(grids);
            }
            return self.pick_grid(Some(g));
        }
        if let Some(h) = self.pick_structural(x, y, width, height, triangle).filter(|_| !reinforcing) {
            self.click_structural(h.element, add);
            return;
        }
        // a click that hits no body takes the modelled element whose line it is beside: a curtain
        // wall or a beam seen from above is too thin to click on
        if hit.is_none() && self.modeller.in_modeller {
            if let Some(near) = self.element_near(x, y, width, height).and_then(|id| self.shown_modelled(id)) {
                return self.click(Some(Pickable::Element(near)), add);
            }
        }
        self.click(hit.map(|(l, t, _)| pickable_at(&model, l, t)), add);
        // a reinforcement tool: what is clicked is reinforced, or its stretch or line starts there
        if let Some(tool) = self.modeller.rebar_tool {
            self.rebar_first(tool, x, y, width, height);
        }
    }

    /// Selects the element of triangle `t` of layer `l` (the whole layer without elements), or
    /// nothing.
    /// A click on `hit` (None: empty space). Without `add` it selects only `hit`, so empty space
    /// clears; with `add` (Ctrl) it adds or removes `hit` and keeps the selection on empty space.
    pub(crate) fn click(&mut self, hit: Option<Pickable>, add: bool) {
        // structural objects are selected apart (`app::structural`); a plain click replaces them too
        if !add {
            self.set_structural_selection(Vec::new());
        }
        match (hit, add) {
            (Some(item), true) => self.sel.toggle(item),
            (None, true) => return,
            (hit, false) => self.sel.set(hit),
        }
        if !add { self.expand_rebar_pick(); }
        self.selection_changed();
    }

    /// After `sel` changed: the shown element (the first picked), the index ranges and the flags
    /// of the units.
    pub(crate) fn selection_changed(&mut self) {
        // a grid is picked alone
        self.modeller.grid_edit = None;
        self.modeller.grid_drag = None;
        self.picked_grid = None;
        // the Modeller's explorer shows what is selected
        self.explorer_follow_selection();
        let model = self.model.clone();
        self.selected = model.as_deref().and_then(|m| match self.sel.primary()? {
            Pickable::Element(id) => Some((m.layers.iter().position(|l| l.elements.iter().any(|e| e.0 == id))?, Some(id))),
            Pickable::Layer(l) => (l < m.layers.len()).then_some((l, None)),
        });
        self.selection = model.as_deref().map(|m| self.sel.ranges(m)).unwrap_or_default();
        self.update_units();
    }

    /// The stable key of a unit of the shown model.
    pub(crate) fn unit_key(&self, owner: UnitOwner) -> UnitKey {
        match owner {
            UnitOwner::Element(id) => UnitKey::Element(self.model.as_ref().map_or(crate::model::ElementKey { model: 0, source: id }, |m| m.element_key(id))),
            UnitOwner::LayerRest(l) => {
                let (model, entry) = self.models.iter().enumerate().find(|(_, e)| e.layers.contains(&l)).map_or((0, 0..0), |(m, e)| (m, e.layers.clone()));
                UnitKey::LayerRest { model: model as u32, layer: (l - entry.start) as u32 }
            }
        }
    }

    /// The unit of the shown model with `key`, if it is there.
    #[cfg(test)]
    pub(crate) fn unit_of_key(&self, key: UnitKey) -> Option<usize> {
        let index = self.explode_index.as_ref()?;
        match key {
            UnitKey::Element(k) => index.element_unit(self.model.as_ref()?.element_with_key(k)?),
            UnitKey::LayerRest { model, layer } => {
                let start = self.models.get(model as usize).map_or(0, |e| e.layers.start);
                index.layer_rest_unit(start + layer as usize)
            }
        }
    }

    /// The state the renderer gets per unit: the explode offsets and the selected flags.
    pub(in crate::app) fn update_units(&mut self) {
        let Some(index) = self.explode_index.clone() else {
            self.units = Arc::default();
            self.unit_looks = Arc::default();
            return;
        };
        let mut flags = vec![0u8; index.len()];
        for &item in self.sel.items() {
            let unit = match item {
                Pickable::Element(id) => index.element_unit(id),
                Pickable::Layer(l) => index.layer_rest_unit(l),
            };
            if let Some(f) = unit.and_then(|u| flags.get_mut(u)) {
                *f |= UNIT_SELECTED;
            }
        }
        if !self.hidden.is_empty() {
            for (u, f) in flags.iter_mut().enumerate().skip(1) {
                if index.owner(u).is_some_and(|o| self.hidden.contains(&self.unit_key(o))) {
                    *f |= UNIT_HIDDEN;
                }
            }
        }
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        for &id in &self.collab.packages.hidden {
            if let Some(flag) = index.element_unit(id).and_then(|unit| flags.get_mut(unit)) { *flag |= UNIT_HIDDEN; }
        }
        // a structural plan leaves out what carries nothing
        if self.is_structural_plan(self.active_plan.as_deref()) {
            let left_out = self.non_structural_units();
            for (f, _) in flags.iter_mut().zip(left_out.iter()).filter(|(_, out)| **out) {
                *f |= UNIT_HIDDEN;
            }
        }
        // the open view leaves out the elements whose family shows none of their solids as it
        // looks at them (a pile it draws as a symbol)
        if let Some(off) = self.active_plan.as_ref().zip(self.model.as_ref()).and_then(|(p, m)| m.project.switched_off.get(p)) {
            for (u, f) in flags.iter_mut().enumerate().skip(1) {
                if matches!(index.owner(u), Some(crate::explode::UnitOwner::Element(id)) if off.contains(&id)) {
                    *f |= UNIT_HIDDEN;
                }
            }
        }
        // the view of the file shown in the 3D view: what it leaves out (a Revit 3D view's
        // categories, filters, phase and discipline; a Tekla view's filter, plans too), and how it
        // draws the rest (colours, halftone, transparency)
        let mut looks = Vec::new();
        let shown_3d = self.active_view.filter(|_| self.active_plan.is_none()).zip(self.model.as_ref()).filter(|(i, m)| {
            let key = crate::model::view3d_key(*i);
            m.views.get(*i).is_some_and(|v| v.kind == ViewKind::ThreeD) || m.project.switched_off.contains_key(&key) || m.project.looks.contains_key(&key)
        });
        if let Some((i, model)) = shown_3d {
            let key = crate::model::view3d_key(i);
            let element = |u: usize| match index.owner(u) {
                Some(UnitOwner::Element(id)) => Some(id),
                _ => None,
            };
            if let Some(off) = model.project.switched_off.get(&key) {
                for (u, f) in flags.iter_mut().enumerate().skip(1) {
                    if element(u).is_some_and(|id| off.contains(&id)) {
                        *f |= UNIT_HIDDEN;
                    }
                }
            }
            if let Some(view) = model.project.looks.get(&key) {
                looks = (0..index.len()).map(|u| if u == 0 { [0.0; 4] } else { element(u).and_then(|id| view.get(&id)).map_or([0.0; 4], crate::units::unit_look) }).collect();
            }
        }
        // the Validator's colours (the web build leaves them out)
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        {
            // a view by rules: what it hides, and how it draws the rest
            if let Some((shown, hidden)) = self.rule_view_looks(index.len(), |u| index.owner(u)) {
                for (f, _) in flags.iter_mut().zip(&hidden).filter(|(_, h)| **h) {
                    *f |= UNIT_HIDDEN;
                }
                looks = shown;
            }
            // coloured by a property: each element in the colour of its value
            if let Some(painted) = self.painted_looks(index.len(), |u| index.owner(u)) {
                looks = painted;
            }
            // a picture of clashes: their elements red and blue, the rest see-through
            if let Some(shown) = self.clash_looks(index.len(), |u| index.owner(u)) {
                // what is far from them is left out (its look says so: wholly see-through)
                for (f, look) in flags.iter_mut().zip(&shown).skip(1) {
                    if look[2] >= 1.0 {
                        *f |= UNIT_HIDDEN;
                    }
                }
                looks = shown;
            }
        }
        // facility management: the elements with sensors in the colour of their latest value
        if let Some(fm) = self.fm_looks(index.len(), |u| index.owner(u)) {
            looks = fm;
        }
        self.unit_looks = Arc::new(looks);
        self.units = Arc::new(unit_state(&self.explode_offsets, &flags));
    }

    /// Select layer: adds every element (and every layer without elements) of the layers the
    /// selection touches.
    pub(in crate::app) fn select_layer_of_selection(&mut self) {
        let Some(model) = self.model.clone().filter(|_| !self.sel.is_empty()) else { return };
        let layers: std::collections::BTreeSet<usize> = self.selection.iter().map(|r| r.0).collect();
        let items: Vec<Pickable> = layers
            .into_iter()
            .filter_map(|l| model.layers.get(l).map(|layer| (l, layer)))
            .flat_map(|(l, layer)| {
                if layer.elements.is_empty() {
                    vec![Pickable::Layer(l)]
                } else {
                    layer.elements.iter().map(|e| Pickable::Element(e.0)).collect()
                }
            })
            .collect();
        self.sel.extend(items);
        self.selection_changed();
    }

    /// Selects what the box `rect` (viewport pixels of a viewport of width × height) holds:
    /// elements, and layers without elements; nothing hidden or switched off. With `add` beside
    /// the selection, else in its place.
    pub(in crate::app) fn select_box(&mut self, rect: (Vec2, Vec2), width: f32, height: f32, add: bool) {
        let (Some(model), Some(index)) = (self.model.clone(), self.explode_index.clone()) else { return };
        // the elements on layers that are switched on; with every layer on, all of them
        let all_on = self.visible.iter().all(|&v| v);
        let shown_elements: crate::units::FastHashSet<u64> = if all_on {
            Default::default()
        } else {
            model.layers.iter().enumerate().filter(|(l, _)| self.visible.get(*l).copied().unwrap_or(true)).flat_map(|(_, layer)| layer.elements.iter().map(|e| e.0)).collect()
        };
        let view_proj = self.camera.view_proj(width.max(1.0) / height.max(1.0)) * self.model_matrix();
        // what the section box or plane cuts away wholly is not boxed either
        let (section, plane, mm) = (self.active_section(), self.plane, self.model_matrix());
        let cut_away = |u: usize| {
            if section.is_none() && plane.is_none() {
                return false;
            }
            let Some(b) = index.unit_bounds(u as u32) else {
                return false;
            };
            let o = self.units.get(u).map_or(Vec3::ZERO, |s| Vec3::new(s[0], s[1], s[2]));
            let corners = [0, 1, 2, 3, 4, 5, 6, 7].map(|i| {
                let pick = |a: usize| if i >> a & 1 == 0 { b.min[a] } else { b.max[a] };
                mm.transform_point3(Vec3::new(pick(0), pick(1), pick(2))) + o
            });
            let mut world = Bounds::empty();
            corners.iter().for_each(|c| world.extend(c.to_array()));
            let outside_box = section.is_some_and(|s| {
                let local = s.local_bounds(&world);
                (0..3).any(|a| local.max[a] < s.min[a] || local.min[a] > s.max[a])
            });
            outside_box || plane.is_some_and(|p| corners.iter().all(|&c| p.cuts(c)))
        };
        let hidden = |u: usize| {
            let off = self.units.get(u).is_some_and(|s| s[3] as u8 & UNIT_HIDDEN != 0) || cut_away(u);
            off || match index.owner(u) {
                Some(UnitOwner::Element(id)) => !all_on && !shown_elements.contains(&id),
                Some(UnitOwner::LayerRest(l)) => !self.visible.get(l).copied().unwrap_or(true) || !model.layers[l].elements.is_empty(),
                None => true,
            }
        };
        let units = crate::viewport::box_select::units_in_box(&index, &self.units, view_proj, (width, height), rect, &hidden);
        let items: Vec<Pickable> = units
            .into_iter()
            .filter_map(|u| match index.owner(u)? {
                UnitOwner::Element(id) => Some(Pickable::Element(id)),
                UnitOwner::LayerRest(l) => Some(Pickable::Layer(l)),
            })
            .collect();
        // the grid lines the box takes go with them (a selection of elements alone lets them go)
        let mut grids = if add { self.grids_picked() } else { Vec::new() };
        for g in self.grids_in_box(rect, width, height) {
            if !grids.contains(&g) {
                grids.push(g);
            }
        }
        if !add {
            self.sel.clear();
            self.set_structural_selection(Vec::new());
        }
        self.sel.extend(items);
        self.selection_changed();
        self.set_picked_grids(grids);
        // and the lines and shapes drawn on the view shown
        let mut lines = if add { self.lines_picked() } else { Vec::new() };
        for k in self.lines_in_box(rect, width, height) {
            if !lines.contains(&k) {
                lines.push(k);
            }
        }
        if !lines.is_empty() || !add {
            self.set_lines_picked(lines);
        }
    }

    /// What is shown now, for undo.
    pub(in crate::app) fn view_state(&self) -> ViewState {
        ViewState {
            hidden: self.hidden.clone(),
            layers: self.visible.clone(),
            models: self.models.iter().map(|e| (e.visible, e.layer_visibility.clone())).collect(),
        }
    }

    /// Shows what `s` says. A state from before an Add has fewer layers and models: those it has
    /// are restored, the newer ones stay as they are.
    pub(in crate::app) fn restore_view_state(&mut self, s: ViewState) {
        self.hidden = s.hidden;
        for (shown, value) in self.visible.iter_mut().zip(s.layers) {
            *shown = value;
        }
        for (entry, (visible, layers)) in self.models.iter_mut().zip(s.models) {
            entry.visible = visible;
            for (shown, value) in entry.layer_visibility.iter_mut().zip(layers) {
                *shown = value;
            }
        }
        self.update_units();
    }

    /// The stable key of a selected item.
    fn item_key(&self, item: Pickable) -> UnitKey {
        self.unit_key(match item {
            Pickable::Element(id) => UnitOwner::Element(id),
            Pickable::Layer(l) => UnitOwner::LayerRest(l),
        })
    }

    /// Hide: the selection joins the hidden elements and empties.
    pub(in crate::app) fn hide_selection(&mut self) {
        if !self.has_selection() {
            return;
        }
        let mut hidden = (*self.hidden).clone();
        hidden.extend(self.selection_keys());
        self.hidden = Arc::new(hidden);
        self.sel.clear();
        self.selection_changed();
        self.set_structural_selection(Vec::new());
    }

    /// Isolate: every unit of the shown models is hidden but the selected ones.
    pub(in crate::app) fn isolate_selection(&mut self) {
        let Some(index) = self.explode_index.clone().filter(|_| self.has_selection()) else { return };
        let keep: UnitKeySet = self.selection_keys().collect();
        let hidden = (1..index.len()).filter_map(|u| index.owner(u)).map(|o| self.unit_key(o)).filter(|k| !keep.contains(k)).collect();
        self.hidden = Arc::new(hidden);
        self.update_units();
    }

    /// Show all: nothing stays hidden by Hide or Isolate; layer and model switches stay as they are.
    pub(in crate::app) fn show_all_elements(&mut self) {
        if !self.hidden.is_empty() {
            self.hidden = Arc::default();
            self.update_units();
        }
    }

    /// Whether vertex `v` of layer `l` belongs to a hidden unit, as drawn now.
    pub(crate) fn hidden_test(&self) -> impl Fn(usize, u32) -> bool + '_ {
        let index = self.explode_index.as_deref();
        move |l, v| index.is_some_and(|ix| self.units.get(ix.unit(l, v)).is_some_and(|s| s[3] as u8 & UNIT_HIDDEN != 0))
    }

    /// The camera's view of a viewport of width × height.
    pub(in crate::app) fn screen(&self, width: f32, height: f32) -> Screen {
        Screen { view_proj: self.camera.view_proj(width / height), size: (width, height) }
    }

    /// Whether a world point is shown: not cut away by the section box or plane.
    pub(in crate::app) fn shown(&self) -> impl Fn(Vec3) -> bool {
        let (section, plane) = (self.active_section(), self.plane);
        move |w: Vec3| section.is_none_or(|s| s.contains(w)) && plane.is_none_or(|pl| !pl.cuts(w))
    }

    /// The ray through viewport point (x, y) (model space) and the nearest visible triangle it
    /// hits: (layer, triangle, how far the exploded view moved it (model space)).
    pub(in crate::app) fn cast(&mut self, model: &Model, x: f32, y: f32, width: f32, height: f32) -> (Vec3, Vec3, Option<(usize, usize, Vec3)>) {
        let (nx, ny) = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
        self.cast_from_view(model, self.camera.view_proj(width / height), nx, ny)
    }

    pub(in crate::app) fn cast_from_view(&mut self, model: &Model, view_proj: glam::Mat4, nx: f32, ny: f32) -> (Vec3, Vec3, Option<(usize, usize, Vec3)>) {
        let mm = self.model_matrix();
        let inv = (view_proj * mm).inverse();
        let origin = inv.project_point3(Vec3::new(nx, ny, 0.0));
        let dir = inv.project_point3(Vec3::new(nx, ny, 1.0)) - origin;
        let shown = self.shown();
        let keep = |p: Vec3| shown(mm.transform_point3(p));
        // the blocks hold where the triangles are at rest, not pulled apart
        if !self.explode_on && self.pick_index.as_ref().is_none_or(|ix| ix.model != model.id) {
            self.pick_index = Some(PickIndex::new(model));
        }
        let index = self.pick_index.as_ref().filter(|_| !self.explode_on);
        // the exploded view moves the triangles: their offsets back in model space
        let back = mm.inverse();
        let shift = |l: usize, i: u32| back.transform_vector3(self.explode_offset(l, i));
        let hidden = self.hidden_test();
        let hit = pick_triangle(model, &self.visible, origin, dir, &shift, &keep, &hidden, index).map(|(l, t)| {
            let s = model.layers[l].indices.get(3 * t).map_or(Vec3::ZERO, |&i| shift(l, i));
            (l, t, s)
        });
        (origin, dir, hit)
    }

    /// What a measure click at (x, y) would take.
    fn measure_hover(&mut self, model: &Model, x: f32, y: f32, width: f32, height: f32) -> Option<Hover> {
        let mut ray = self.cast(model, x, y, width, height);
        let outside = ray.2.is_none();
        if outside && self.measure.tool == Some(Tool::Dimension) {
            // A corner or silhouette is often just outside the triangle. Find
            // a nearby visible surface, but snap against the actual cursor.
            let r = crate::measure::SNAP_PX * 0.7;
            for (dx, dy) in [(r, 0.), (-r, 0.), (0., r), (0., -r), (r, r), (-r, r), (r, -r), (-r, -r)] {
                ray = self.cast(model, x + dx, y + dy, width, height);
                if ray.2.is_some() { break; }
            }
        }
        let (origin, dir, hit) = ray;
        let (l, t, s) = hit?;
        // the point on the triangle as it is (the exploded view is off while measuring)
        let (point, _) = face_at(&model.layers[l], t, origin - s, dir)?;
        let shown = self.shown();
        let pointer = Pointer { screen: self.screen(width, height), cursor: Vec2::new(x, y), shown: &shown };
        self.hover_scene = Some(self.hover_scene());
        self.measure.hover_at(model, l, t, point, &self.model_matrix(), &pointer)
            .filter(|h| !outside || h.kind != crate::measure::hover::SnapKind::Face)
    }

    /// Looks up what the cursor rests on for the measure tool. The next lookup waits twice as long
    /// as the last one took, so a large model keeps responding (the frame ticks come back for it).
    pub(in crate::app) fn update_hover(&mut self) {
        // Positioning the offset only needs the cursor, never a mesh hit.
        if self.measure.placing_dimension() { return; }
        let Some((x, y, width, height)) = self.hover_request else { return };
        let Some(model) = self.model.clone().filter(|_| self.measure.tool.is_some() && !self.plane_picking) else {
            self.hover_request = None;
            self.measure.hover = None;
            return;
        };
        if self.hover_last.is_some_and(|(end, took)| end.elapsed() < 2 * took) {
            return;
        }
        let start = Instant::now();
        self.measure.hover = self.measure_hover(&model, x, y, width.max(1.0), height.max(1.0));
        self.hover_last = Some((Instant::now(), start.elapsed()));
        self.hover_request = None;
    }
}

/// What a click on triangle `t` of layer `l` selects: its element, or the layer when the format
/// has no elements.
fn pickable_at(model: &Model, l: usize, t: usize) -> Pickable {
    match model.layers[l].element_at(t) {
        Some(id) => Pickable::Element(id),
        None => Pickable::Layer(l),
    }
}
