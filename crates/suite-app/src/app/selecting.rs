use super::*;

/// The colour of hidden elements while they are revealed: magenta, as the reference modeller's.
pub const REVEALED: [u8; 3] = [230, 0, 190];

impl App {
    /// The modelled element the Definition section shows: the one selected, alone.
    pub fn defined(&self) -> Option<&bim_core::Element> {
        let [id] = self.selected_modelled()[..] else { return None };
        self.modeller.model.get(id)
    }

    /// The right pane follows what is picked: a selection shows its properties, and a model picked
    /// in the explorer gives way to it.
    pub fn follow_selection(&mut self) {
        let selected = self.selected.is_some() || !self.structural.selected.is_empty() || self.picked_grid.is_some();
        if selected && !self.had_selection {
            self.picked_model = None;
            // the Frames tab selects what its filter finds, and stays to take them over
            if self.side_tab != SideTab::Frames {
                self.side_tab = SideTab::Properties;
            }
        }
        self.had_selection = selected;
    }

    pub(crate) fn hover_scene(&self) -> HoverScene {
        (self.active_section(), self.plane, self.visible.clone(), self.hidden.clone())
    }

    pub fn hover_scene_holds(&self) -> bool {
        self.hover_scene.as_ref().is_some_and(|(section, plane, visible, hidden)| {
            *section == self.active_section() && *plane == self.plane && *visible == self.visible && Arc::ptr_eq(hidden, &self.hidden)
        })
    }

    /// The section or the shown layers changed under the hover: look again where the cursor rests.
    pub fn refresh_hover(&mut self) {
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
    pub fn context_click(&mut self, x: f32, y: f32, width: f32, height: f32) {
        let Some(model) = self.model.clone() else { return };
        if self.plane_picking {
            return;
        }
        let (width, height) = (width.max(1.0), height.max(1.0));
        if let Some(id) = self.plan_symbol_at(x,y,width,height) {
            let item = Pickable::Element(id);
            if !self.sel.contains(item) { self.click(Some(item), false); }
            self.context_menu = Some(Vec2::new(x,y));
            return;
        }
        let (origin, dir, hit) = self.cast(&model, x, y, width, height);
        let hit = self.cut_under(&model, origin, dir).or(hit);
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
    pub fn has_selection(&self) -> bool {
        !self.sel.is_empty() || !self.structural.selected.is_empty()
    }

    /// The selection as unit keys, the structural objects picked by a click included.
    fn selection_keys(&self) -> impl Iterator<Item = UnitKey> + '_ {
        let structural = self.structural.selected.iter().map(|&id| Pickable::Element(id));
        self.sel.items().iter().copied().chain(structural).map(|i| self.item_key(i))
    }

    pub fn scene_dimensions(&self) -> impl Iterator<Item = (usize, &crate::document::Dimension3d)> {
        let scene = self.can_walk();
        self.document.dimensions_3d.iter().enumerate().filter(move |(_, d)| scene && d.view.as_deref() == self.active_plan.as_deref())
    }



    /// Selects the element of triangle `t` of layer `l` (the whole layer without elements), or
    /// nothing.
    /// A click on `hit` (None: empty space). Without `add` it selects only `hit`, so empty space
    /// clears; with `add` (Ctrl) it adds or removes `hit` and keeps the selection on empty space.
    pub fn click(&mut self, hit: Option<Pickable>, add: bool) {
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

    /// Selects `items` and nothing else, as clicks on each of them do, in one go.
    pub fn select_all(&mut self, items: impl IntoIterator<Item = Pickable>) {
        let mut items = items.into_iter();
        let Some(first) = items.next() else { return };
        self.set_structural_selection(Vec::new());
        self.sel.set(Some(first));
        self.expand_rebar_pick();
        self.sel.extend(items);
        self.selection_changed();
    }

    /// After `sel` changed: the shown element (the first picked), the index ranges and the flags
    /// of the units.
    pub fn selection_changed(&mut self) {
        crate::testing::note_selection();
        // an element selected is no level picked
        if !self.sel.items().is_empty() {
            self.let_go_level();
        }
        // a grid is picked alone
        self.modeller.grid_edit = None;
        self.modeller.grid_drag = None;
        self.picked_grid = None;
        // area reinforcement is picked only as long as its slab is what is selected
        if self.modeller.area_on.is_some_and(|(id, _)| self.selected_modelled() != [id]) {
            self.modeller.area_on = None;
        }
        // a line or a member of a curtain wall as long as that wall is
        if self.modeller.curtain_part.is_some_and(|p| self.selected_modelled() != [p.element]) {
            self.modeller.curtain_part = None;
        }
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
    pub fn unit_key(&self, owner: UnitOwner) -> UnitKey {
        match owner {
            UnitOwner::Element(id) => UnitKey::Element(self.model.as_ref().map_or(crate::model::ElementKey { model: 0, source: id }, |m| m.element_key(id))),
            UnitOwner::LayerRest(l) => {
                let (model, entry) = self.models.iter().enumerate().find(|(_, e)| e.layers.contains(&l)).map_or((0, 0..0), |(m, e)| (m, e.layers.clone()));
                UnitKey::LayerRest { model: model as u32, layer: (l - entry.start) as u32 }
            }
        }
    }

    /// The unit of the shown model with `key`, if it is there.
    pub fn unit_of_key(&self, key: UnitKey) -> Option<usize> {
        let index = self.explode_index.as_ref()?;
        match key {
            UnitKey::Element(k) => index.element_unit(self.model.as_ref()?.element_with_key(k)?),
            UnitKey::LayerRest { model, layer } => {
                let start = self.models.get(model as usize).map_or(0, |e| e.layers.start);
                index.layer_rest_unit(start + layer as usize)
            }
        }
    }

    /// The unit of the element whose sketch is open, if one is.
    fn sketched_unit(&self, index: &crate::explode::ExplodeIndex) -> Option<usize> {
        let sketch = self.modeller.sketch.as_ref()?;
        let scene = self.model.as_ref()?;
        if let Some(file) = &sketch.file {
            return if file.scene == scene.id { index.element_unit(file.shown) } else { None };
        }
        let id = sketch.element?;
        let entry = if self.models.len() == 1 { 0 } else { self.models.iter().position(|e| Some(e.model.id) == self.modeller.shown).unwrap_or(0) as u32 };
        index.element_unit(scene.element_with_key(crate::model::ElementKey { model: entry, source: id.0 })?)
    }

    /// The elements of the clash or the finding picked, while they are what is selected.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    fn pointed_now(&self) -> &[(u64, bool)] {
        let (pointed, picked) = (&self.collab.pointed, self.sel.items());
        let same = pointed.len() == picked.len() && pointed.iter().all(|(id, _)| picked.contains(&Pickable::Element(*id)));
        if same { pointed } else { &[] }
    }

    /// Their edges (world), red and of the second of a clash blue: also of an element that is
    /// not drawn itself, as an opening.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    fn pointed_edges(&self) -> Vec<crate::views3d::Colored> {
        let Some(model) = self.model.as_ref() else { return Vec::new() };
        let matrix = self.model_matrix();
        let mut lines = Vec::new();
        for &(id, second) in self.pointed_now() {
            let color = if second { [30, 100, 220, 255] } else { [214, 40, 40, 255] };
            for (l, first, count) in model.element_ranges(id) {
                let layer = &model.layers[l];
                let mut points: Vec<f32> = Vec::with_capacity(3 * count as usize);
                for &i in layer.indices.get(first as usize..(first + count) as usize).unwrap_or(&[]) {
                    points.extend(layer.positions.get(3 * i as usize..3 * i as usize + 3).unwrap_or(&[0.0; 3]));
                }
                // (each corner of its own: the edges are found by where the corners lie)
                let corners: Vec<u32> = (0..points.len() as u32 / 3).collect();
                let of = &layer.indices[first as usize..];
                let at = |k: u32| (matrix.transform_point3(Vec3::from_slice(&points[3 * k as usize..])) + self.explode_offset(l, of[k as usize])).to_array();
                lines.extend(crate::viewport::render::feature_edges(&points, &corners, 25.0).chunks_exact(2).map(|e| ([at(e[0]), at(e[1])], color)));
            }
        }
        lines
    }

    /// The state the renderer gets per unit: the explode offsets and the selected flags.
    pub fn update_units(&mut self) {
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        {
            let edges = self.pointed_edges();
            if !(edges.is_empty() && self.through_lines.is_empty()) {
                self.through_lines = Arc::new(edges);
            }
        }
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
        // what lies under the cursor, unless it is selected already
        if let Some(item) = self.hovered {
            let unit = match item {
                Pickable::Element(id) => index.element_unit(id),
                Pickable::Layer(l) => index.layer_rest_unit(l),
            };
            if let Some(f) = unit.and_then(|u| flags.get_mut(u)).filter(|f| **f & UNIT_SELECTED == 0) {
                *f |= crate::units::UNIT_HOVERED;
            }
        }
        // what Hide and Isolate left out; revealed, it is drawn all the same, in a colour of its own
        let mut revealed = vec![false; if self.reveal_hidden { index.len() } else { 0 }];
        if !self.hidden.is_empty() {
            for (u, f) in flags.iter_mut().enumerate().skip(1) {
                if index.owner(u).is_some_and(|o| self.hidden.contains(&self.unit_key(o))) {
                    match revealed.get_mut(u) {
                        Some(shown) => *shown = true,
                        None => *f |= UNIT_HIDDEN,
                    }
                }
            }
        }
        // the element whose sketch is open is left out, so its lines are not hidden behind it
        if let Some(flag) = self.sketched_unit(&index).and_then(|unit| flags.get_mut(unit)) {
            *flag |= UNIT_HIDDEN;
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
        // and those of a type it leaves out
        for id in self.active_plan.as_deref().map(|path| self.types_out(path)).unwrap_or_default() {
            if let Some(flag) = index.element_unit(id).and_then(|unit| flags.get_mut(unit)) {
                *flag |= UNIT_HIDDEN;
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
            // the clash or the finding picked: its elements wholly in a soft red and blue, in
            // place of the colour of a selection
            let pointed = self.pointed_now();
            if !pointed.is_empty() {
                looks.resize(index.len(), [0.0; 4]);
                for &(id, second) in pointed {
                    if let Some(unit) = index.element_unit(id).filter(|&unit| unit < index.len()) {
                        let [r, g, b] = if second { [0x8B, 0xAE, 0xE8] } else { [0xE6, 0x8E, 0x88] };
                        looks[unit] = [((r << 16 | g << 8 | b) + 1) as f32, 0.0, 0.0, 0.0];
                        flags[unit] &= !UNIT_SELECTED;
                    }
                }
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
        // the ducts and the pipes by what flows through them, all else faint
        if self.modeller.run_colours.by.is_some() {
            looks = self.run_looks(&index);
        }
        // hidden elements revealed: they in the colour that says so, all else faint
        if self.reveal_hidden {
            looks.resize(index.len(), [0.0; 4]);
            // (a look's colours are 0xRRGGBB + 1: its surfaces and its lines both)
            let [r, g, b] = REVEALED;
            let colour = ((u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)) + 1) as f32;
            let hidden = [colour, colour, 0.0, 0.0];
            for (u, look) in looks.iter_mut().enumerate().skip(1) {
                if revealed[u] {
                    *look = hidden;
                } else {
                    look[3] = 1.0;
                }
            }
        }
        self.unit_looks = Arc::new(looks);
        self.units = Arc::new(unit_state(&self.explode_offsets, &flags));
        self.crew_units(true);
    }

    /// The look of each unit while the runs of the building services are coloured by what flows
    /// through them.
    fn run_looks(&self, index: &ExplodeIndex) -> Vec<[f32; 4]> {
        let modelled = if self.models.len() == 1 { 0 } else { self.models.iter().position(|e| Some(e.model.id) == self.modeller.shown).unwrap_or(0) as u32 };
        let colour = |u: usize| match self.unit_key(index.owner(u)?) {
            UnitKey::Element(key) if key.model == modelled => self.modeller.run_colours.of.get(&bim_core::ElementId(key.source)).copied(),
            _ => None,
        };
        (0..index.len())
            .map(|u| match colour(u).filter(|_| u > 0) {
                Some([r, g, b]) => [((u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)) + 1) as f32, 0.0, 0.0, 0.0],
                None => [0.0, 0.0, 0.0, if u > 0 { 1.0 } else { 0.0 }],
            })
            .collect()
    }

    /// Select layer: adds every element (and every layer without elements) of the layers the
    /// selection touches.
    pub fn select_layer_of_selection(&mut self) {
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
    pub fn select_box(&mut self, rect: (Vec2, Vec2), width: f32, height: f32, add: bool) {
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
        // and the lines, shapes, dimensions and texts drawn on the view shown
        let (mut lines, mut marks) = if add { (self.lines_picked(), self.marks_picked()) } else { Default::default() };
        let (more_lines, more_marks) = self.marks_in_box(rect, width, height);
        for k in more_lines {
            if !lines.contains(&k) {
                lines.push(k);
            }
        }
        for mark in more_marks {
            if !marks.contains(&mark) {
                marks.push(mark);
            }
        }
        if !lines.is_empty() || !marks.is_empty() || !add {
            self.set_marks_picked(lines, marks);
        }
    }

    /// What is shown now, for undo.
    pub fn view_state(&self) -> ViewState {
        ViewState {
            hidden: self.hidden.clone(),
            layers: self.visible.clone(),
            models: self.models.iter().map(|e| (e.visible, e.layer_visibility.clone())).collect(),
            cloud: self.cloud_steps(),
        }
    }

    /// Shows what `s` says. A state from before an Add has fewer layers and models: those it has
    /// are restored, the newer ones stay as they are.
    pub(in crate::app) fn restore_view_state(&mut self, s: ViewState) {
        self.cloud_goto(s.cloud);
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
    pub fn hide_selection(&mut self) {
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
    pub fn isolate_selection(&mut self) {
        let Some(index) = self.explode_index.clone().filter(|_| self.has_selection()) else { return };
        let keep: UnitKeySet = self.selection_keys().collect();
        let hidden = (1..index.len()).filter_map(|u| index.owner(u)).map(|o| self.unit_key(o)).filter(|k| !keep.contains(k)).collect();
        self.hidden = Arc::new(hidden);
        self.update_units();
    }

    /// Show all: nothing stays hidden by Hide or Isolate; layer and model switches stay as they are.
    pub fn show_all_elements(&mut self) {
        if !self.hidden.is_empty() {
            self.hidden = Arc::default();
            self.update_units();
        }
    }

    /// Reveal hidden elements on, or off again: on, what Hide and Isolate left out is drawn in
    /// one colour and the rest faint, and can be picked to make it show again.
    pub fn toggle_reveal_hidden(&mut self) {
        self.reveal_hidden = !self.reveal_hidden;
        self.sel.clear();
        self.selection_changed();
        self.update_units();
    }

    /// Whether something selected is hidden: it can be made to show again.
    pub fn selection_hidden(&self) -> bool {
        !self.hidden.is_empty() && self.selection_keys().any(|k| self.hidden.contains(&k))
    }

    /// Unhide: the selected elements show in the view again. They stay selected.
    pub fn unhide_selection(&mut self) {
        if !self.selection_hidden() {
            return;
        }
        let back: UnitKeySet = self.selection_keys().collect();
        let hidden: UnitKeySet = self.hidden.iter().filter(|k| !back.contains(*k)).cloned().collect();
        self.hidden = Arc::new(hidden);
        self.update_units();
    }

    /// Whether vertex `v` of layer `l` belongs to a hidden unit, as drawn now.
    pub fn hidden_test(&self) -> impl Fn(usize, u32) -> bool + '_ {
        let index = self.explode_index.as_deref();
        move |l, v| index.is_some_and(|ix| self.units.get(ix.unit(l, v)).is_some_and(|s| s[3] as u8 & UNIT_HIDDEN != 0))
    }

    /// The camera's view of a viewport of width × height.
    pub fn screen(&self, width: f32, height: f32) -> Screen {
        Screen { view_proj: self.camera.view_proj(width / height), size: (width, height) }
    }

    /// Whether a world point is shown: not cut away by the section box or plane.
    pub fn shown(&self) -> impl Fn(Vec3) -> bool {
        let (section, plane) = (self.active_section(), self.plane);
        move |w: Vec3| section.is_none_or(|s| s.contains(w)) && plane.is_none_or(|pl| !pl.cuts(w))
    }

    /// The ray through viewport point (x, y) (model space) and the nearest visible triangle it
    /// hits: (layer, triangle, how far the exploded view moved it (model space)).
    pub fn cast(&mut self, model: &Model, x: f32, y: f32, width: f32, height: f32) -> (Vec3, Vec3, Option<(usize, usize, Vec3)>) {
        let (nx, ny) = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
        self.cast_from_view(model, self.camera.view_proj(width / height), nx, ny)
    }

    pub fn cast_from_view(&mut self, model: &Model, view_proj: glam::Mat4, nx: f32, ny: f32) -> (Vec3, Vec3, Option<(usize, usize, Vec3)>) {
        self.cast_until(model, view_proj, nx, ny, None)
    }

    /// Whether something of the model stands before the place `world` as the camera looks, more
    /// than `margin` nearer; seen at (`nx`, `ny`) of the view.
    pub fn stands_before(&mut self, model: &Model, view_proj: glam::Mat4, nx: f32, ny: f32, world: Vec3, margin: f32) -> bool {
        let (mm, eye) = (self.model_matrix(), self.camera.eye());
        let forward = (self.camera.target - eye).normalize_or_zero();
        let depth = (world - eye).dot(forward) - margin;
        let until = |origin: Vec3, dir: Vec3| (depth - (mm.transform_point3(origin) - eye).dot(forward)) / mm.transform_vector3(dir).dot(forward);
        self.cast_until(model, view_proj, nx, ny, Some(&until)).2.is_some()
    }

    /// The nearest hit along the ray; with `until` (of the ray's origin and direction) any hit
    /// before that part of it.
    fn cast_until(&mut self, model: &Model, view_proj: glam::Mat4, nx: f32, ny: f32, until: Option<&dyn Fn(Vec3, Vec3) -> f32>) -> (Vec3, Vec3, Option<(usize, usize, Vec3)>) {
        let mm = self.model_matrix();
        let inv = (view_proj * mm).inverse();
        let origin = inv.project_point3(Vec3::new(nx, ny, 0.0));
        let dir = inv.project_point3(Vec3::new(nx, ny, 1.0)) - origin;
        let shown = self.shown();
        let keep = |p: Vec3| shown(mm.transform_point3(p));
        // the blocks hold where the triangles are at rest, not pulled apart
        if !self.explode_on && self.pick_index.as_ref().is_none_or(|(id, _)| *id != model.id) {
            self.pick_index = Some((model.id, Arc::default()));
        }
        let index = self.pick_index.as_ref().filter(|_| !self.explode_on)
            .map(|(_, slot)| slot.get_or_init(|| PickIndex::new(model)));
        // the exploded view moves the triangles: their offsets back in model space
        let back = mm.inverse();
        let shift = |l: usize, i: u32| back.transform_vector3(self.explode_offset(l, i));
        let hidden = self.hidden_test();
        let hit = match until {
            None => pick_triangle(model, &self.visible, origin, dir, &shift, &keep, &hidden, index),
            Some(until) => blocks_ray(model, &self.visible, origin, dir, &shift, &keep, &hidden, index, until(origin, dir)),
        };
        let hit = hit.map(|(l, t)| {
            let s = model.layers[l].indices.get(3 * t).map_or(Vec3::ZERO, |&i| shift(l, i));
            (l, t, s)
        });
        (origin, dir, hit)
    }

    /// In a drawing view, the element the view cuts through under the cursor: the ray `origin`,
    /// `dir` (model space) goes into it where the view has cut it away and out of it where it
    /// shows. Its nearest face that shows, as (layer, triangle, no shift). A wall of an imported
    /// model often goes on under the top of the floor, and the floor under the wall: the nearest
    /// face that shows there is the floor's, yet the plan draws the cut of the wall.
    pub fn cut_under(&self, model: &Model, origin: Vec3, dir: Vec3) -> Option<(usize, usize, Vec3)> {
        self.shown_view()?;
        if self.explode_on || (self.active_section().is_none() && self.plane.is_none()) {
            return None;
        }
        let mm = self.model_matrix();
        let shown = self.shown();
        let hidden = self.hidden_test();
        let index = self.pick_index.as_ref().and_then(|(_, slot)| slot.get());
        let hits = suite_domain::scene::pick::hits_along(model, &self.visible, origin, dir, &hidden, index);
        let at = |d: f32| mm.transform_point3(origin + dir * d);
        // where the ray comes into what the view shows: before the first hit that shows, or in
        // a gap between two hits that do not
        let mut before = 0.0f32;
        let mut split = None;
        'hits: for (k, &(d, ..)) in hits.iter().enumerate() {
            for step in 1..=8 {
                let between = before + (d - before) * step as f32 / 8.0;
                if shown(at(between)) {
                    split = Some((k, before + (d - before) * (step - 1) as f32 / 8.0, between));
                    break 'hits;
                }
            }
            before = d;
        }
        let (k, mut out, mut within) = split?;
        for _ in 0..24 {
            let middle = (out + within) / 2.0;
            if shown(at(middle)) { within = middle } else { out = middle }
        }
        // an element the ray went into and not out of before that is cut there: its faces
        // crossed an odd number of times (two triangles that share the edge the ray goes
        // through are one crossing)
        let reach = dir.length().max(f32::MIN_POSITIVE);
        let mut crossed: Vec<(u64, usize, f32, (usize, usize))> = Vec::new();
        for &(d, l, t) in &hits[..k] {
            let Pickable::Element(id) = pickable_at(model, l, t) else { continue };
            match crossed.iter_mut().find(|c| c.0 == id) {
                Some(c) if (d - c.2) * reach < 1e-4 => {}
                Some(c) => *c = (id, c.1 + 1, d, (l, t)),
                None => crossed.push((id, 1, d, (l, t))),
            }
        }
        // (a face that is no solid, a sheet above the cut, is crossed once too: only what
        // reaches the cut itself counts)
        let entry = origin + dir * within;
        let reaches = |id: u64| model.element_bounds(id).is_some_and(|b| {
            (0..3).all(|a| { let pad = 1e-3 * (1.0 + entry[a].abs()); entry[a] >= b.min[a] - pad && entry[a] <= b.max[a] + pad })
        });
        let (id, _, _, near) = crossed.into_iter().filter(|c| c.1 % 2 == 1 && reaches(c.0)).max_by(|a, b| a.2.total_cmp(&b.2))?;
        // its nearest face that shows, else the one the ray went in by
        let (l, t) = hits[k..].iter().find(|&&(d, l, t)| pickable_at(model, l, t) == Pickable::Element(id) && shown(at(d))).map_or(near, |&(_, l, t)| (l, t));
        Some((l, t, Vec3::ZERO))
    }

    /// What a click at (x, y) with no tool on would select: the element a plan's symbol stands
    /// for, the one a drawing view cuts there, else the nearest that shows.
    pub fn pickable_under(&mut self, x: f32, y: f32, width: f32, height: f32) -> Option<Pickable> {
        let model = self.model.clone()?;
        let (width, height) = (width.max(1.0), height.max(1.0));
        if let Some(id) = self.plan_symbol_at(x, y, width, height) {
            return Some(Pickable::Element(id));
        }
        let (origin, dir, hit) = self.cast(&model, x, y, width, height);
        let (l, t, _) = self.cut_under(&model, origin, dir).or(hit)?;
        Some(pickable_at(&model, l, t))
    }

    /// The cursor rests at (x, y) with no tool on: what a click there would select is drawn in
    /// the colour of that, so it is seen before the click. Looked up no sooner again than the
    /// last time took twice, so a model of many elements does not hold the cursor up.
    pub fn preselect_at(&mut self, x: f32, y: f32, width: f32, height: f32) {
        if self.hovered_last.is_some_and(|(end, took)| end.elapsed() < 2 * took) {
            return;
        }
        let start = Instant::now();
        let under = self.pickable_under(x, y, width, height);
        if under != self.hovered {
            self.hovered = under;
            self.update_units();
        }
        self.hovered_last = Some((Instant::now(), start.elapsed()));
    }

    /// The cursor left the view, or something else follows it now: nothing is marked.
    pub fn preselect_off(&mut self) {
        if self.hovered.take().is_some() {
            self.update_units();
        }
    }

    /// What a measure click at (x, y) would take.
    pub fn measure_hover(&mut self, model: &Model, x: f32, y: f32, width: f32, height: f32) -> Option<Hover> {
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
    pub fn update_hover(&mut self) {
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
pub fn pickable_at(model: &Model, l: usize, t: usize) -> Pickable {
    match model.layers[l].element_at(t) {
        Some(id) => Pickable::Element(id),
        None => Pickable::Layer(l),
    }
}
