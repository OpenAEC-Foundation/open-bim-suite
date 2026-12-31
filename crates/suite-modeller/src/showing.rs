//! What is selected of the modelled elements, connecting and deleting them, and showing the
//! model again after a change.

use super::*;

#[easy_ext::ext(ModellerShowExt)]
pub impl App {
    /// The modelled elements among the selection, in pick order.
    fn selected_modelled_impl(&self) -> Vec<ElementId> {
        let (Some(model), Some(shown)) = (&self.model, self.modeller.shown) else { return Vec::new() };
        let Some(entry) = self.models.iter().position(|e| e.model.id == shown) else { return Vec::new() };
        // a model shown alone keeps its own ids
        let entry = if self.models.len() == 1 { 0 } else { entry as u32 };
        self.sel
            .items()
            .iter()
            .filter_map(|item| match item {
                Pickable::Element(id) => {
                    let key = model.element_key(*id);
                    // a space is made from the walls: no element of the modelled project
                    (key.model == entry && key.source < spaces::SPACE_IDS).then_some(ElementId(key.source))
                }
                Pickable::Layer(_) => None,
            })
            .filter(|id| self.modeller.model.get(*id).is_some())
            .collect()
    }

    /// How many modelled linear elements are selected.
    fn selected_linear(&self) -> usize {
        self.selected_modelled().into_iter().filter(|id| self.modeller.model.get(*id).is_some_and(|e| e.base() == bim_core::BaseKind::Linear)).count()
    }

    /// The through member is picked first. End-to-end and planar tools keep
    /// their two-member rules.
    fn selected_node_kind(&self) -> Option<bim_core::LinearKind> {
        let picked = self.selected_modelled();
        if picked.len()<2 {return None}
        let first = self.modeller.model.get(picked[0])?.linear_kind()?;
        (picked.iter().all(|id|self.modeller.model.get(*id).and_then(|e|e.linear_kind()).is_some_and(|k|k.runs_with(first)))
            && (first.is_service() || (first.is_member() && picked.len()>2))).then_some(first)
    }

    /// Two linear members, two building systems or two walls can meet at a butt joint.
    fn selected_joinable(&self) -> bool {
        let picked = self.selected_modelled();
        let mut elements = picked.iter().filter_map(|id| self.modeller.model.get(*id))
            .filter(|e| e.base() != bim_core::BaseKind::Connection);
        let (Some(a), Some(b), None) = (elements.next(), elements.next(), elements.next()) else { return false };
        a.base() == b.base() && (matches!(a.base(), bim_core::BaseKind::Linear | bim_core::BaseKind::System)
            || (a.shape.is_wall() && b.shape.is_wall()))
    }

    /// How many modelled elements with a body (not connections) are selected.
    fn selected_bodies(&self) -> usize {
        self.selected_modelled().into_iter().filter(|id| self.modeller.model.get(*id).is_some_and(|e| e.base() != bim_core::BaseKind::Connection)).count()
    }

    /// Joins the steel frame of the model: every place two steel members meet without a
    /// connection gets the one that fits there, sized from their profiles, in one step. The
    /// status line says how many of each were made and how many the model refused.
    fn connect_frame(&mut self) {
        use bim_core::frame_joints::Meeting;
        let done = self.modeller.model.connect_frame();
        if done.made.is_empty() && done.refused.is_empty() {
            self.status = crate::app::Status::Loaded("No steel members meet without a connection: nothing to join".to_string());
            return;
        }
        self.modeller.refusal = done.refused.first().map(|(_, why)| *why);
        self.show_modelled();
        let count = |name: &str| done.made.iter().filter(|(_, m)| m.name() == name).count();
        let mut said: Vec<String> = [Meeting::OnFlange, Meeting::OnWeb, Meeting::InLine, Meeting::Foot, Meeting::Brace]
            .into_iter()
            .map(|m| (count(m.name()), m.name().to_lowercase()))
            .filter(|(n, _)| *n > 0)
            .map(|(n, name)| format!("{n} {name}{}", if n == 1 { "" } else { "s" }))
            .collect();
        if !done.refused.is_empty() {
            said.push(format!("{} could not be made", done.refused.len()));
        }
        self.status = crate::app::Status::Loaded(format!("Steel frame joined: {}", said.join(", ")));
    }

    /// Joins the two selected members, walls or systems: the first is the
    /// primary.
    fn connect_selected(&mut self, kind: ConnectionKind, name: &str) {
        if let Some(base)=self.selected_node_kind().filter(|_| matches!(kind,ConnectionKind::Butt|ConnectionKind::ButtToProfile|ConnectionKind::EndPlate(_)|ConnectionKind::FinPlate(_))) {
            let ids=self.selected_modelled();
            let kind=if base.is_service() {
                if kind!=ConnectionKind::Butt {self.modeller.refusal=Some(Refusal::NotLinear);return}
                ConnectionKind::Tee(bim_core::join::Tee::of(base.service_role()))
            } else {kind};
            match self.modeller.model.connect_node(&ids,kind,name) {
                Ok(id)=>{self.modeller.refusal=None;self.show_modelled();self.select_modelled(id);}
                Err(reason)=>self.modeller.refusal=Some(reason),
            }
            return;
        }
        // a join takes two linear elements, butt or apart also two building systems (the kernel
        // refuses a mixed pair); a cut any two with a body, the first cutting the second
        let fits = |e: &Element| match kind {
            ConnectionKind::Cut => e.base() != bim_core::BaseKind::Connection,
            ConnectionKind::Butt | ConnectionKind::Apart => matches!(e.base(), bim_core::BaseKind::Linear | bim_core::BaseKind::System) || e.shape.is_wall(),
            ConnectionKind::Mitre | ConnectionKind::ButtToProfile | ConnectionKind::EndPlate(_) | ConnectionKind::FinPlate(_) | ConnectionKind::Gusset(_) | ConnectionKind::Bend(_) | ConnectionKind::Tee(_) | ConnectionKind::Transition(_) | ConnectionKind::Cap(_) | ConnectionKind::Coupling(_) | ConnectionKind::Splice(_) | ConnectionKind::BasePlate(_) | ConnectionKind::Steps | ConnectionKind::Joint(_) => e.base() == bim_core::BaseKind::Linear,
        };
        let picked: Vec<ElementId> = self.selected_modelled().into_iter().filter(|id| self.modeller.model.get(*id).is_some_and(fits)).collect();
        let [primary, secondary] = picked[..] else {
            self.modeller.refusal = Some(if kind == ConnectionKind::Cut { Refusal::NoBody } else { Refusal::NotLinear });
            return;
        };
        // two members joined already: their join takes the new kind (and this order)
        let pair = |c: &ConnectionDef| c.kind != ConnectionKind::Cut && ((c.primary, c.secondary) == (primary, secondary) || (c.primary, c.secondary) == (secondary, primary));
        let existing = self.modeller.model.connections_of(primary).find(|e| matches!(&e.shape, Shape::Connection(c) if pair(c))).cloned();
        if let Some(mut joined) = existing.filter(|_| kind != ConnectionKind::Cut) {
            joined.shape = Shape::Connection(ConnectionDef::new(kind, primary, secondary));
            match self.modeller.model.replace(joined) {
                Ok(()) => self.show_modelled(),
                Err(refusal) => self.modeller.refusal = Some(refusal),
            }
            return;
        }
        let level = self.modeller.model.get(primary).and_then(|e| e.level.clone());
        if let Err(refusal) = self.add_element(name, level, Shape::Connection(ConnectionDef::new(kind, primary, secondary))) {
            self.modeller.refusal = Some(refusal);
        }
    }

    /// The walls, floors, roofs and framed systems selected, which are joined along a line.
    fn selected_faces(&self) -> Vec<ElementId> {
        let face = |e: &Element| match &e.shape {
            Shape::Planar(p) => !matches!(p.form, bim_core::PlanarForm::Stair { .. }),
            shape => matches!(shape, Shape::System(_)),
        };
        self.selected_modelled().into_iter().filter(|id| self.modeller.model.get(*id).is_some_and(face)).collect()
    }

    /// Joins the walls, floors, roofs and systems `ids` with each they stand into and are not
    /// joined to. What cannot be joined is left as it is.
    fn join_faces(&mut self, ids: &[ElementId]) {
        let word = if self.modeller.join_word.is_empty() { "Connection" } else { self.modeller.join_word };
        let (grid, made) = (self.modeller.model.grid, self.phase_drawn_in());
        for c in self.modeller.model.line_joins_wanted(ids) {
            let level = self.modeller.model.get(c.primary).and_then(|e| e.level.clone());
            let mut join = Element::in_project(&grid, word, level, Shape::Connection(c));
            join.phase.made = made.clone();
            if let Err(refusal) = self.modeller.model.add(join) {
                self.modeller.refusal = Some(refusal);
            }
        }
    }

    /// Joins the selected members with all they meet, as when they are drawn now: also where a
    /// join was taken away, and a pile cap that a beam sawed off is whole again. A wall, a floor or
    /// a roof is joined with those it stands into.
    fn join_again(&mut self) {
        let ids: Vec<ElementId> = self.selected_modelled().into_iter().filter(|id| self.modeller.model.get(*id).is_some_and(|e| e.base() == bim_core::BaseKind::Linear)).collect();
        let faces = self.selected_faces();
        if ids.is_empty() && faces.is_empty() {
            self.modeller.refusal = Some(Refusal::NotLinear);
            return;
        }
        let block = |id: ElementId| self.modeller.model.get(id).is_some_and(|e| matches!(&e.shape, Shape::Linear(l) if bim_core::is_block(l)));
        let sawed: Vec<ElementId> = ids
            .iter()
            .flat_map(|id| self.modeller.model.connections_of(*id))
            .filter(|e| matches!(&e.shape, Shape::Connection(c) if c.kind == ConnectionKind::Butt && block(c.secondary) && !block(c.primary)))
            .map(|e| e.id)
            .collect();
        self.modeller.model.remove_all(&sawed);
        self.modeller.refusal = None;
        self.joins_follow(&ids);
        self.join_faces(&faces);
        self.show_modelled();
    }

    /// Removes the modelled elements selected (and the connections that join them). False when
    /// none was selected.
    fn delete_modelled(&mut self) -> bool {
        let picked = self.selected_modelled();
        if picked.is_empty() {
            return false;
        }
        self.modeller.model.remove_all(&picked);
        if self.modeller.edit.as_ref().is_some_and(|e| self.modeller.model.get(e.element).is_none()) {
            self.modeller.edit = None;
        }
        self.show_modelled();
        true
    }

    /// Shows the modelled elements again after a change: their viewer model takes the place of
    /// the one shown before, and the scene is put together again without moving the camera.
    fn show_modelled_impl(&mut self) {
        let mut steps = crate::frame_log::steps("a change of the model");
        self.follow_change();
        self.remote.unshown = None;
        self.remote.shown_anew += 1;
        steps.done("before");
        let levels: Vec<(String, String)> = self.document.levels().iter().map(|l| (l.path.clone(), l.name.clone())).collect();
        let made = viewer_layers_kept(&self.modeller.model, &levels, &self.library, &mut self.modeller.kept);
        steps.done("layers");
        // what is kept of the unchanged elements is what making them all again gives
        if suite_app::testing::compares() {
            let told = self.modeller.kept.told.clone();
            let whole = viewer_layers_kept(&self.modeller.model, &levels, &self.library, &mut Kept { told, ..Default::default() });
            let same = |a: &Layer, b: &Layer| a.name == b.name && a.hidden == b.hidden && a.color == b.color && a.positions == b.positions && a.normals == b.normals && a.colors == b.colors && a.indices == b.indices && a.elements == b.elements;
            let layers = |of: &ViewerLayers| of.layers.iter().flat_map(|l| l.layers().cloned()).collect::<Vec<_>>();
            let (a, b) = (layers(&whole), layers(&made));
            assert!(a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| same(a, b)) && whole.props == made.props && whole.parts == made.parts && whole.assemblies == made.assemblies && whole.bars == made.bars && whole.symbolised == made.symbolised, "the model shown after a change is not the model made anew");
        }
        // the rooms its walls close in, which the project below asks for
        drop(self.closed_in());
        steps.done("rooms");
        let built = self.built_project(made, &levels);
        steps.done("project");
        let built = Arc::new(built);
        self.modeller.join_geometry = Default::default();
        let before = self.modeller.shown.replace(built.id);
        if self.models.is_empty() {
            if let Some(m) = self.model.clone().filter(|m| Some(m.id) != before) {
                self.models.push(ModelEntry::new(m, 0));
            }
        }
        match before.and_then(|id| self.models.iter().position(|e| e.model.id == id)) {
            Some(k) => {
                let old = std::mem::replace(&mut self.models[k], ModelEntry::new(built, 0));
                // its layers keep their switches by name; new ones show
                let switched: std::collections::HashMap<&str, bool> = old.model.layers.iter().map(|l| l.name.as_str()).zip(old.layer_visibility.iter().copied()).collect();
                let entry = &mut self.models[k];
                entry.visible = old.visible;
                // where it stands, who made it and what the project says of its objects are its own still
                (entry.placed, entry.discipline, entry.party, entry.metadata) = (old.placed, old.discipline, old.party, old.metadata);
                for (layer, shown) in entry.model.layers.iter().zip(entry.layer_visibility.iter_mut()) {
                    if let Some(&s) = switched.get(layer.name.as_str()) {
                        *shown = s;
                    }
                }
            }
            None => self.models.push(ModelEntry::new(built, 0)),
        }
        self.recompose_modelled();
        steps.done("scene");
        self.follow_dimensions();
        steps.done("dimensions");
        self.list_piles();
        self.list_caps();
        steps.done("piles");
        self.list_bars();
        steps.done("bars");
        self.list_bolts();
        steps.done("bolts");
        self.list_plates();
        steps.done("plates");
        self.list_planks();
        steps.done("planks");
        self.list_own_schedules();
        steps.done("own schedules");
        // (after the schedules: a table on a sheet says what they list)
        self.tag_plans();
        steps.done("tags");
    }

    /// What follows in the model itself after a change of it, before any of it is shown.
    fn follow_change(&mut self) {
        // an element added while an option is edited goes into it
        self.options_take_new();
        self.modeller.touched = true;
        self.issue_pile_numbers();
        // the openings made for a door or a window go with it
        self.modeller.model.fit_voids();
        // and the names of the systems with those as they are now
        self.find_systems();
    }

    /// The model is changed as [`App::show_modelled`] leaves it, and shown with what the next
    /// commands change: showing it costs as much for one element as for a hundred.
    fn show_modelled_later(&mut self) {
        self.follow_change();
        self.sel.clear();
        self.selected = None;
        self.selection.clear();
        let now = web_time::Instant::now();
        self.remote.unshown = Some((self.remote.unshown.map_or(now, |(first, _)| first), now));
    }

    /// Whether elements move along when others do (tied faces, dimensions that are kept): their
    /// change is part of the same step, so it does not wait.
    fn others_follow(&self) -> bool {
        let views = self.document.plans().iter().map(|p| &p.path).chain(self.document.sections().iter().map(|s| &s.path));
        self.modeller.model.iter().any(|e| !e.ties.is_empty()) || views.filter_map(|v| self.document.view_marks(v)).any(|(d, _)| d.iter().any(|d| d.keep().is_some()))
    }

    /// Reuse authored meshes when only the geometry in an imported layer changed.
    fn recompose_modelled(&mut self) {
        let mut first = 0;
        for entry in &mut self.models {
            entry.layers = first..first + entry.model.layers.len();
            first = entry.layers.end;
        }
        let scene = if self.models.len() == 1 {
            self.models[0].model.clone()
        } else {
            let sources: Vec<Arc<Model>> = self.models.iter().map(|e| e.model.clone()).collect();
            let moves: Vec<_> = self.models.iter().map(|e| e.placed.moved).collect();
            let turns: Vec<_> = self.models.iter().map(|e| e.placed.turned).collect();
            let mut combined = Model::combine_edited(&sources, &moves, &turns, &self.model_labels(), &mut self.modeller.kept.properties);
            // a project that took over an opened file's walls is an IFCX document of its own
            if let Some(named) = self.scene_named() {
                (combined.path, combined.format) = named;
            }
            Arc::new(combined)
        };
        self.replace_scene(scene);
    }

    /// Puts `model` in the place of the scene shown, keeping the camera, the views and the
    /// document: what follows the scene's layers and ids is built again.
    fn replace_scene(&mut self, model: Arc<Model>) {
        let previous = self.model.replace(model.clone());
        self.visible = model.layers.iter().map(|l| !l.hidden).collect();
        self.restore_model_visibility();
        self.sel.clear();
        self.selected = None;
        self.selection.clear();
        // (made at the first look, not again for every ray)
        self.pick_index = Some((model.id, Arc::default()));
        self.hover_scene = None;
        self.measure.forget_edges();
        self.cuts.clear();
        self.cut_epoch += 1;
        let reuse = previous.as_deref().zip(self.explode_index.as_deref());
        self.hovered = None;
        self.explode_index = Some(Arc::new(crate::explode::ExplodeIndex::rebuild(&model, reuse)));
        self.refresh_surface_patterns();
        self.refresh_finishes();
        self.update_explode();
        if let Some(b) = self.world_bounds() {
            self.camera.scene_radius = self.camera.scene_radius.max(b.radius());
        }
        // a view without a crop shows all of the model: also what came beside what there was
        // when its tab was opened (unless its box was switched off)
        let boxed = |open: &crate::app::OpenPlan| if self.active_plan.as_deref() == Some(open.path.as_str()) { self.section_on } else { open.slot.section_on };
        let views: Vec<String> = self.open_plans.iter().filter(|open| boxed(open)).map(|open| open.path.clone()).collect();
        views.iter().for_each(|view| self.fit_plan_section(view));
    }

    /// The viewer model of the modelled project, its elements' layers being `made`: with its
    /// spaces, grid lines, library, drawing standard, house style, names of spaces and design
    /// options, as its file holds them.
    fn built_project(&mut self, made: ViewerLayers, levels: &[(String, String)]) -> Model {
        let ViewerLayers { mut layers, mut props, parts, assemblies, bars, symbolised } = made;
        // the spaces its walls close in stand beside its elements, on a layer of their own
        // (kept while they stay as they are, so what is made of the layer stays too)
        let (air, sides) = (self.air_of_spaces(), self.sides_of_spaces());
        let same = self.modeller.kept.spaces.as_ref().is_some_and(|kept| kept.of == *self.closed_in() && kept.free == self.modeller.closed_in.borrow().free && kept.rooms == self.modeller.rooms && kept.air == air && kept.sides == sides && kept.word == self.modeller.space_word && kept.levels == levels);
        if !same {
            let mut said = Default::default();
            let ready = spaces::space_layer(&self.spaces(), &sides, levels).map(|l| Model::ready(l, &mut said)).unwrap_or_default();
            let of = self.closed_in().to_vec();
            let free = self.modeller.closed_in.borrow().free.clone();
            self.modeller.kept.spaces = Some(crate::app::kinds::modeller::base::KeptSpaces { of, free, rooms: self.modeller.rooms.clone(), air, model: self.modeller.model.clone(), sides, ground: self.document.ground_height(), word: self.modeller.space_word, levels: levels.to_vec(), ready, props: said });
        } else if let Some(kept) = &mut self.modeller.kept.spaces {
            kept.model = self.modeller.model.clone();
            kept.ground = self.document.ground_height();
        }
        if let Some(kept) = self.modeller.kept.spaces.as_ref().filter(|kept| !kept.props.is_empty()) {
            layers.push(kept.ready.clone());
            props.extend(kept.props.iter().map(|(id, said)| (*id, said.clone())));
        }
        let mut built = Model::of_ready(PathBuf::from("model.ifcx"), "IFCX", layers, props);
        // the phases, for a film of the building
        if !self.document.phases().is_empty() {
            built.project.phases = self.document.phases().to_vec();
            built.project.phasing.elements = self.modeller.model.iter().map(|e| (e.id.0, self.document.phase_of(&e.phase))).collect();
        }
        for &id in built.props.keys().filter(|&&id| self.modeller.model.get(ElementId(id)).is_some()) {
            let path = self.modeller.authored_paths.entry(id).or_insert_with(|| {
                use std::hash::{BuildHasher, RandomState};
                crate::document::uuid(&format!("element/{id}/{}", RandomState::new().hash_one(id)))
            });
            built.project.authored_paths.insert(id, path.clone());
        }
        // one that shows nothing now is still an element of the project
        for e in self.modeller.model.iter().filter(|e| !built.props.contains_key(&e.id.0) && !matches!(e.shape, bim_core::Shape::Connection(_))) {
            let path = self.modeller.authored_paths.get(&e.id.0).cloned().unwrap_or_else(|| crate::document::uuid(&format!("element/{}", e.id.0)));
            let definition = to_viewer::definitions(&self.modeller.model, e);
            built.project.undrawn.push(crate::model::Undrawn { id: e.id.0, path, name: e.name.clone(), class: e.class(), level: e.level.clone(), definition });
        }
        if self.models.iter().all(|m| Some(m.model.id)==self.modeller.shown || m.model.project.components.is_empty()) {
            built.project.components = self.modeller.components.clone();
        }
        for e in self.modeller.model.iter() {
            if let Some(local) = e.source.as_ref().and_then(|s| s.get("localId")).and_then(|id|id.parse().ok()) {
                built.project.source_ids.insert(e.id.0, local);
            }
        }
        built.project.grids = self.modelled_grid_lines();
        built.project.modelled_grids = self.modeller.model.grids().to_vec();
        // the project's library goes into its file: materials and types, those taken from a file too;
        // a material with a hatch of its own in the hatch catalogue is cut with it. Made again
        // when the library changed, not with every change of the model
        let (types, cut_patterns, part_materials) = self.modeller.kept.of_library.get_or_insert_with(|| (bim_library::ifcx::nodes(&self.library), crate::hatching::library_patterns(&self.library), crate::hatching::part_materials(&self.library))).clone();
        built.project.types = types;
        built.project.cut_patterns = cut_patterns;
        // an element of several materials is cut a face per part, each hatched as its material
        built.project.parts = parts;
        // a framed system is an assembly per prefab unit
        built.project.assemblies = assemblies;
        built.project.bars = bars;
        built.project.symbolised = symbolised;
        built.project.part_materials = part_materials;
        // and its drawing standard: the kinds of drawing and their settings, a node each
        built.project.types.extend(bim_library::drawing::nodes(&self.standard));
        // and the house style it follows
        built.project.types.push(bim_library::house::node(&self.house));
        // and the names given to its spaces
        if !self.modeller.rooms.is_empty() {
            built.project.types.push(serde_json::json!({ "path": "openaec-rooms", "attributes": { crate::export::ifcx::ROOMS: self.modeller.rooms } }));
        }
        // and the numberings kept with it
        if !self.modeller.model.numberings().is_empty() {
            built.project.types.push(serde_json::json!({ "path": "openaec-numberings", "attributes": { crate::export::ifcx::NUMBERINGS: self.modeller.model.numberings() } }));
        }
        // and what is said of its systems of building services
        if !self.modeller.model.named_systems().is_empty() {
            built.project.types.push(serde_json::json!({ "path": "openaec-systems", "attributes": { crate::export::ifcx::SYSTEMS: self.modeller.model.named_systems() } }));
        }
        // and its groups and assemblies
        if !self.modeller.model.groups().is_empty() {
            built.project.types.push(serde_json::json!({ "path": "openaec-groups", "attributes": { crate::export::ifcx::GROUPS: self.modeller.model.groups() } }));
        }
        // and its design options and variants
        built.project.types.extend(self.options_node_of_file());
        // a variant's own file is what its tab is named after
        if let Some(file) = self.modeller.file.as_ref().or(self.modeller.options_ui.viewed.as_ref()) {
            built.path = file.clone();
        }
        // how large its file is and how long it took to read, as the model made before it says
        if let Some(before) = self.models.iter().map(|m| &m.model).find(|m| m.path == built.path) {
            (built.file_size, built.load_time) = (before.file_size.clone(), before.load_time);
        }
        built
    }
}
