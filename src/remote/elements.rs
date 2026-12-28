//! Elements for a remote client: finding them, what one is, clashes between them, hiding and
//! selecting them.

use super::*;
use crate::app::kinds::remote::base::{Asked, Found, Listed, Ranges};

/// The most questions whose answers are kept for their next page: a few clients at once.
const QUESTIONS: usize = 4;

/// The properties of a match, with the category it is found by.
fn match_props(model: &Model, id: u64, listed: Listed) -> Vec<(String, String)> {
    match listed {
        Listed::Layer(l) => {
            let mut props = model.element_props(id);
            if !props.iter().any(|(k, _)| k == "category") {
                props.push(("category".into(), model.layers[l as usize].name.clone()));
            }
            props
        }
        Listed::Structural(_) => model.structural_item(id).map(|item| structural_props(&item)).unwrap_or_default(),
    }
}

fn structural_props(item: &crate::structural::StructuralItem) -> Vec<(String, String)> {
    let mut props = item.props();
    props.push(("category".into(), crate::structural::class_name(item.kind()).into()));
    props
}

/// Gives `each` every element of `model` that fits `asked`, with its properties: elements with
/// triangles (listed under their first layer), then structural objects drawn from their document
/// (listed under their analysis model). How many it looked at.
fn matches(model: &Model, asked: &Asked, each: &mut dyn FnMut(u64, Listed, Vec<(String, String)>)) -> usize {
    let Asked { text, layer, conditions, sight } = asked;
    let on = |list: &[bool], k: usize| list.get(k).copied().unwrap_or(true);
    let drawn = element_layers(model);
    let structural: Vec<crate::structural::StructuralItem> = if model.structural.is_empty() {
        Vec::new()
    } else {
        model.structural_index.all(&model.structural).into_iter().filter(|item| !drawn.contains_key(&item.element)).collect()
    };
    let looked_at = drawn.len() + structural.len();
    let passes = |id: u64, props: &[(String, String)]| {
        let value = |key: &str| props.iter().find(|(k, _)| k.to_lowercase() == key).map(|(_, v)| v.to_lowercase());
        conditions.iter().all(|(k, v)| value(k).is_some_and(|x| x == *v || x.contains(v.as_str())))
            && (text.is_empty() || props.iter().any(|(_, v)| v.to_lowercase().contains(text)) || id.to_string() == *text)
    };
    for (id, layers) in drawn {
        if !layer.is_empty() && !layers.iter().any(|&l| model.layers[l].name.to_lowercase().contains(layer)) {
            continue;
        }
        if sight.as_ref().is_some_and(|(shown, _)| !layers.iter().any(|&l| on(shown, l))) {
            continue;
        }
        let listed = Listed::Layer(layers[0] as u32);
        let props = match_props(model, id, listed);
        if passes(id, &props) {
            each(id, listed, props);
        }
    }
    for item in structural {
        if !layer.is_empty() && !format!("structural: {}", item.doc().name.to_lowercase()).contains(layer) {
            continue;
        }
        // (of the analysis models, those that are switched on)
        if sight.as_ref().is_some_and(|(_, analysis)| !on(analysis, item.part.model as usize)) {
            continue;
        }
        // a structural object's category is its class: test it before building properties
        let class = crate::structural::class_name(item.kind());
        if conditions.iter().any(|(k, v)| (k == "category" || k == "class") && !class.to_lowercase().contains(v.as_str())) {
            continue;
        }
        let props = structural_props(&item);
        if passes(item.element, &props) {
            each(item.element, Listed::Structural(item.part_index), props);
        }
    }
    looked_at
}

#[easy_ext::ext(RemoteElementsExt)]
pub impl App {
    // ---- elements ----

    fn find_elements(&self, a: &Value) -> Answer {
        let model = self.require_model()?;
        // shown: only what is in sight, without the layers and the models that are switched off
        let sight = flag(a, "shown").unwrap_or(false).then(|| (self.visible.clone(), self.structural_models_on(&model)));
        let text = a.get("text").and_then(Value::as_str).unwrap_or("").to_lowercase();
        let layer = a.get("layer").and_then(Value::as_str).unwrap_or("").to_lowercase();
        let conditions: Vec<(String, String)> = a
            .get("where")
            .and_then(Value::as_object)
            .map(|o| o.iter().map(|(k, v)| (k.to_lowercase(), value_text(v).to_lowercase())).collect())
            .unwrap_or_default();
        let group_by = a.get("group_by").and_then(Value::as_str);
        // with details every element comes with all its properties and its bounds, a thousand at
        // a time: a whole model is read in a few calls instead of one call per element
        let details = flag(a, "details").unwrap_or(false);
        let (offset, limit) = page(a, 50, if details { 1000 } else { 100 });
        let asked = Asked { text, layer, conditions, sight };
        if let Some(key) = group_by {
            let (mut total, mut groups) = (0, BTreeMap::<String, usize>::new());
            matches(&model, &asked, &mut |_, _, props| {
                let v = props.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map_or("(none)".to_string(), |(_, v)| v.clone());
                *groups.entry(v).or_default() += 1;
                total += 1;
            });
            return Ok(json!({ "total": total, "group_by": key, "groups": groups }));
        }
        let found = self.found_for(&model, asked);
        let ranges = details.then(|| self.ranges_in(&model));
        let total = found.len();
        let shown: Vec<Value> = found
            .iter()
            .skip(offset)
            .take(limit)
            .map(|&(id, listed)| {
                let props = match_props(&model, id, listed);
                let (layer, structural) = match listed {
                    Listed::Layer(l) => (model.layers[l as usize].name.clone(), false),
                    Listed::Structural(p) => (format!("Structural: {}", model.structural[p as usize].doc.name), true),
                };
                let keep = ["category", "family", "type", "name", "level", "class"];
                let keep_structural = ["Class", "Number", "Name", "Kind", "Section", "Support"];
                let all = if details { props.clone() } else { Vec::new() };
                let summary: Map<String, Value> = props
                    .into_iter()
                    .filter(|(k, _)| keep.contains(&k.as_str()) || (structural && keep_structural.contains(&k.as_str())))
                    .map(|(k, v)| (k, Value::String(v)))
                    .collect();
                if let Some(ranges) = ranges.as_ref().filter(|_| !structural) {
                    let mut b = Bounds::empty();
                    for t in self.triangles_in(&model, ranges.get(&id).map(Vec::as_slice).unwrap_or_default()) {
                        for p in t {
                            b.extend(p.to_array());
                        }
                    }
                    return json!({ "id": crate::structural::id_json(id), "layer": layer, "properties": props_json(all), "bounds": jbounds(&b) });
                }
                json!({ "id": crate::structural::id_json(id), "layer": layer, "properties": summary })
            })
            .collect();
        Ok(json!({ "total": total, "offset": offset, "returned": shown.len(), "truncated": offset.saturating_add(shown.len()) < total, "elements": shown }))
    }

    /// What is kept of `model`: nothing yet when it is another one than before.
    fn kept_of(&self, model: &Arc<Model>) -> std::sync::MutexGuard<'_, Found> {
        let mut kept = self.remote.found.lock().unwrap_or_else(|e| e.into_inner());
        let this = Arc::downgrade(model);
        if !kept.model.ptr_eq(&this) {
            *kept = Found { model: this, looked_at: kept.looked_at, ..Found::default() };
        }
        kept
    }

    /// All that fits `asked`, in order: found once for all its pages.
    fn found_for(&self, model: &Arc<Model>, asked: Asked) -> Arc<Vec<(u64, Listed)>> {
        let mut kept = self.kept_of(model);
        if let Some(k) = kept.lists.iter().position(|(before, _)| *before == asked) {
            let again = kept.lists.remove(k);
            kept.lists.push(again);
        } else {
            let mut all = Vec::new();
            kept.looked_at += matches(model, &asked, &mut |id, listed, _| all.push((id, listed)));
            if kept.lists.len() == QUESTIONS {
                kept.lists.remove(0);
            }
            kept.lists.push((asked, Arc::new(all)));
        }
        kept.lists.last().expect("just put there").1.clone()
    }

    /// Where every element of `model` is drawn, looked up once for all of them.
    fn ranges_in(&self, model: &Arc<Model>) -> Arc<Ranges> {
        let mut kept = self.kept_of(model);
        if let Some(ranges) = &kept.ranges {
            return ranges.clone();
        }
        let mut ranges = Ranges::new();
        for (l, layer) in model.layers.iter().enumerate() {
            kept.looked_at += layer.elements.len();
            for &(id, first, count) in &layer.elements {
                ranges.entry(id).or_default().push((l, first, count));
            }
        }
        kept.ranges.insert(Arc::new(ranges)).clone()
    }

    /// Whether the elements of each pair really run through each other, from their triangles.
    fn clash_pairs(&self, a: &Value) -> Answer {
        let model = self.require_model()?;
        let pairs = a.get("pairs").and_then(Value::as_array).ok_or("pairs: a list of [id, id]")?;
        if pairs.len() > 2000 {
            return Err("at most 2000 pairs at a time".into());
        }
        let ranges = self.ranges_in(&model);
        let mut meshes: std::collections::HashMap<u64, Vec<clash::Triangle>> = std::collections::HashMap::new();
        let mut out = Vec::with_capacity(pairs.len());
        for pair in pairs {
            let ids = pair.as_array().filter(|p| p.len() == 2).and_then(|p| Some((id_of(&p[0])?, id_of(&p[1])?)));
            let Some((one, other)) = ids else { return Err(format!("not a pair of elements: {pair}")) };
            for id in [one, other] {
                meshes.entry(id).or_insert_with(|| self.triangles_in(&model, ranges.get(&id).map(Vec::as_slice).unwrap_or_default()));
            }
            let met = clash::meeting(&meshes[&one], &meshes[&other]);
            out.push(clash::answer(crate::structural::id_json(one), crate::structural::id_json(other), met));
        }
        Ok(json!({ "pairs": out }))
    }

    /// The triangles of an element in world space.
    fn element_triangles(&self, model: &Model, id: u64) -> Vec<[Vec3; 3]> {
        self.triangles_in(model, &model.element_ranges(id))
    }

    /// The triangles of `ranges` in world space.
    fn triangles_in(&self, model: &Model, ranges: &[(usize, u32, u32)]) -> Vec<[Vec3; 3]> {
        let mm = self.model_matrix();
        let mut out = Vec::new();
        for &(l, first, count) in ranges {
            let layer = &model.layers[l];
            let Some(tris) = layer.indices.get(first as usize..(first + count) as usize) else { continue };
            for t in tris.chunks_exact(3) {
                let at = |i: u32| layer.positions.get(3 * i as usize..3 * i as usize + 3).map(|p| mm.transform_point3(Vec3::new(p[0], p[1], p[2])));
                if let (Some(a), Some(b), Some(c)) = (at(t[0]), at(t[1]), at(t[2])) {
                    out.push([a, b, c]);
                }
            }
        }
        out
    }

    fn element_json(&self, id: u64) -> Answer {
        let model = self.require_model()?;
        let ranges = model.element_ranges(id);
        if ranges.is_empty() {
            // a structural object: drawn from its document, not from triangles
            return crate::remote::structural::as_element(&model, id, &self.model_matrix()).ok_or_else(|| format!("no element {id}"));
        }
        let tris = self.element_triangles(&model, id);
        let mut b = Bounds::empty();
        let mut area = 0.0f64;
        for t in &tris {
            for p in t {
                b.extend(p.to_array());
            }
            area += 0.5 * (t[1] - t[0]).cross(t[2] - t[0]).length() as f64;
        }
        // volume only for closed meshes (divergence theorem); the model matrix only turns
        let closed = ranges.iter().all(|&(l, first, count)| {
            let layer = &model.layers[l];
            layer.indices.get(first as usize..(first + count) as usize).is_some_and(|t| crate::model::encloses_volume(&layer.positions, t))
        });
        let volume = closed.then(|| tris.iter().map(|t| t[0].dot(t[1].cross(t[2])) as f64).sum::<f64>().abs() / 6.0);
        let mut layers: Vec<&str> = ranges.iter().map(|r| model.layers[r.0].name.as_str()).collect();
        layers.dedup();
        Ok(json!({
            "id": crate::structural::id_json(id),
            "layers": layers,
            "properties": props_json(model.element_props(id)),
            "project_data": self.project_metadata(id),
            "facts": facts_json(self.element_facts(id)),
            "triangles": tris.len(),
            "bounds": jbounds(&b),
            "surface_area_m2": (area * 1e4).round() / 1e4,
            "closed": closed,
            "volume_m3": volume.map(|v| (v * 1e6).round() / 1e6),
        }))
    }

    /// The triangles of an element, a page at a time, with the points these have: every page can be
    /// read by itself.
    fn element_mesh(&self, a: &Value) -> Answer {
        let id = a.get("id").and_then(id_of).ok_or("id is required")?;
        let model = self.require_model()?;
        let ranges = self.ranges_in(&model);
        let ranges = ranges.get(&id).ok_or_else(|| not_drawn(&model, id, "the mesh of"))?;
        let all = self.triangles_in(&model, ranges);
        let (offset, limit) = page(a, 200, 5000);
        let (mut points, mut triangles) = (Vec::new(), Vec::new());
        // points that lie on each other to the micrometre are one
        let mut known: std::collections::HashMap<[i64; 3], usize> = std::collections::HashMap::new();
        for t in all.iter().skip(offset).take(limit) {
            triangles.push(json!(t.map(|p| {
                let at = p.to_array().map(|v| (v as f64 * 1e6).round() as i64);
                *known.entry(at).or_insert_with(|| {
                    points.push(json!(at.map(|v| v as f64 / 1e6)));
                    points.len() - 1
                })
            })));
        }
        Ok(json!({
            "id": crate::structural::id_json(id),
            "total": all.len(),
            "offset": offset,
            "returned": triangles.len(),
            "truncated": offset.saturating_add(triangles.len()) < all.len(),
            "points": points,
            "triangles": triangles,
        }))
    }

    /// Bounds of "model", "selection", an element id or a list of element ids (world).
    fn target_bounds(&self, target: &Value) -> Result<Bounds, String> {
        let model = self.require_model()?;
        let ids: Vec<u64> = match target {
            // the model as it is in sight: with layers or models switched off, what is left of it
            Value::Null => return self.shown_layer_bounds().or_else(|| self.world_bounds()).ok_or("no model".into()),
            Value::String(s) if s == "model" => return self.shown_layer_bounds().or_else(|| self.world_bounds()).ok_or("no model".into()),
            Value::String(s) if s == "selection" => return self.selection_bounds().ok_or("nothing is selected".into()),
            // what is in sight: the model without the layers and models that are switched off
            Value::String(s) if s == "shown" => return self.framing_bounds().ok_or("no model".into()),
            Value::Array(a) => a.iter().filter_map(id_of).collect(),
            v => vec![id_of(v).ok_or("target: \"model\", \"selection\", an element id or a list of ids")?],
        };
        let mut b = Bounds::empty();
        let mm = self.model_matrix();
        for id in ids {
            let tris = self.element_triangles(&model, id);
            for t in &tris {
                t.iter().for_each(|p| b.extend(p.to_array()));
            }
            // a structural object: its point, segment or target box
            if let Some(s) = model.structural_item(id).filter(|_| tris.is_empty()).and_then(|item| item.bounds(&model.origins)) {
                let w = transform_bounds(&s, &mm);
                b.extend(w.min);
                b.extend(w.max);
            }
        }
        if b.is_valid() { Ok(b) } else { Err("no such elements".into()) }
    }

    /// `hide_elements` and `isolate_elements`: the elements in `ids`, or else the selection, as
    /// Hide (which clears the selection) and Isolate (which keeps it) do.
    fn remote_hide(&mut self, a: &Value, message: Message) -> Answer {
        let model = self.require_model()?;
        if let Some(Value::Array(list)) = a.get("ids") {
            let ids: Vec<u64> = list.iter().filter_map(id_of).collect();
            hideable(&model, self.explode_index.as_deref(), &ids)?;
            self.sel.clear();
            self.sel.extend(ids.into_iter().map(Pickable::Element));
            self.selection_changed();
        }
        if self.sel.is_empty() {
            return Err("ids (list of element ids) is required when nothing is selected".into());
        }
        let _ = self.update(message);
        Ok(self.visibility_json())
    }

    /// What is hidden and what undo can do, after a visibility command.
    fn visibility_json(&self) -> Value {
        json!({
            "hidden_count": self.hidden.len(),
            "selection_count": self.sel.len(),
            "can_undo": self.can_undo(),
            "can_redo": self.can_redo(),
        })
    }

    fn remote_select(&mut self, a: &Value) -> Answer {
        let model = self.require_model()?;
        if flag(a, "clear").unwrap_or(false) {
            self.sel.clear();
            self.selection_changed();
            self.set_structural_selection(Vec::new());
            return Ok(Value::Null);
        }
        let ids: Vec<u64> = match (a.get("ids"), a.get("id")) {
            (Some(Value::Array(list)), _) => list.iter().filter_map(id_of).collect(),
            (_, Some(v)) => vec![id_of(v).ok_or("id must be an element id")?],
            _ => return Err("ids (list of element ids), id or clear is required".into()),
        };
        if ids.is_empty() {
            return Err("no elements given".into());
        }
        let drawn: std::collections::HashSet<u64> = model.layers.iter().flat_map(|l| l.elements.iter().map(|e| e.0)).collect();
        // a structural object is drawn from its document: a node or member itself, a load or line
        // support through the item it sits on
        let mut structural = Vec::new();
        for &id in ids.iter().filter(|id| !drawn.contains(id)) {
            match model.structural_item(id) {
                Some(item) if item.unit_key().is_some() => structural.push(id),
                Some(item) => {
                    return Err(format!(
                        "{id} is a structural {} without a place in the model (nothing to select); get_element and get_structural_element take its id",
                        crate::structural::kind_name(item.kind())
                    ))
                }
                None => return Err(not_drawn(&model, id, "selecting")),
            }
        }
        let add = flag(a, "add").unwrap_or(false);
        if !add {
            self.sel.clear();
        }
        self.sel.extend(ids.iter().filter(|id| drawn.contains(id)).map(|&id| Pickable::Element(id)));
        self.selection_changed();
        let mut chosen = if add { self.structural.selected.clone() } else { Vec::new() };
        let mut seen: std::collections::HashSet<u64> = chosen.iter().copied().collect();
        chosen.extend(structural.into_iter().filter(|id| seen.insert(*id)));
        self.set_structural_selection(chosen);
        if flag(a, "zoom").unwrap_or(false) {
            if let Some(b) = self.selection_bounds() {
                self.frame(&b);
            }
        }
        Ok(self.selection_json())
    }
}
