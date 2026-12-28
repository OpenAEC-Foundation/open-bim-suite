use super::*;
use bim_library::schema::without_nulls;

/// The IfcX class of a level.
pub const STOREY_CLASS: &str = "IfcBuildingStorey";
/// The buildingSMART identifier of [`STOREY_CLASS`] in IFC5.
pub const STOREY_URI: &str = "https://identifier.buildingsmart.org/uri/buildingsmart/ifc/5/class/IfcBuildingStorey";

/// A view's node with the kind of drawing it was given, when it was given one.
fn with_drawing(mut view: Value, drawing: &Option<String>) -> Value {
    if let Some(kind) = drawing {
        view["drawing"] = kind.clone().into();
    }
    view
}

/// What the nodes of the drawings say of the model they are drawn of, which the document itself
/// does not hold.
pub struct DrawingsWritten<'a> {
    /// What becomes of the elements a view hides: an attribute of its node (a key and its value),
    /// or nothing.
    pub hidden: &'a dyn Fn(&UnitKeySet) -> Option<(&'static str, Value)>,
    /// The names of the grid lines of the modelled project, in its order.
    pub grids: &'a [&'a str],
    /// The path of the node of an element that was read, by what a label keeps of it and its id
    /// in the models as they are shown.
    pub element: &'a dyn Fn(&ReadElement, u64) -> Option<String>,
}

/// The same the other way round, for the drawings of a file: [`DrawingsWritten`].
pub struct DrawingsRead<'a> {
    pub hidden: &'a dyn Fn(&Value) -> UnitKeySet,
    pub grids: &'a [&'a str],
    pub element: &'a dyn Fn(&str) -> Option<(ReadElement, u64)>,
}

impl Document {
    /// The plans, sections, elevations, 3D views and sheets as IfcX nodes in the `o3v::` namespace,
    /// under one root node; a plan names its level and the path of that, so it finds it again in the file's storeys.
    /// The elements a view hides are left out (see [`Self::ifcx_drawing_nodes_of`]).
    pub fn ifcx_drawing_nodes(&self) -> Vec<Value> {
        self.ifcx_drawing_nodes_of(&DrawingsWritten { hidden: &|_| None, grids: &[], element: &|_, _| None })
    }

    /// [`Self::ifcx_drawing_nodes`], with what they say of the model.
    pub fn ifcx_drawing_nodes_of(&self, said: &DrawingsWritten) -> Vec<Value> {
        let hidden = said.hidden;
        // a grid line by its name too: its place in the list is another once the file is read,
        // which has the lines in the order of their names
        let anchor = |a: Anchor| {
            let mut v = a.to_ifcx();
            if let (Some(name), Some(list)) = (said.grids.get(a.element as usize).filter(|_| a.grid), v.as_array_mut()) {
                list.push((*name).into());
            }
            v
        };
        // an element that was read by the path of its node too: its number is another in each file
        let labels = |all: &[Label]| -> Value {
            all.iter().map(|l| {
                let mut v = l.to_ifcx();
                if let Some(path) = l.read.as_ref().and_then(|read| (said.element)(read, l.element)) {
                    v["read"]["path"] = path.into();
                }
                v
            }).collect::<Vec<_>>().into()
        };
        let with_hidden = |mut view: Value, set: &UnitKeySet| {
            if let Some((key, value)) = (!set.is_empty()).then(|| hidden(set)).flatten() {
                view[key] = value;
            }
            view
        };
        let rect = |c: Option<([f64; 2], [f64; 2])>| c.map_or(Value::Null, |(lo, hi)| json!([lo, hi]));
        // from, to, then its style's name (when not the standard one), then what its ends hold on to
        let dims = |d: &[Dimension]| {
            let one = |d: &Dimension| {
                let style = if d.style == 0 { Value::Null } else { json!(self.dimension_style(d.style).name) };
                if let Some(chain) = &d.chain {
                    let refs: Vec<_> = d.references().map(|(at, held)| json!([at, held.map(anchor)])).collect();
                    let mut v = json!({"references":refs, "axis":chain.axis, "baseline":chain.baseline, "offset":chain.offset, "style":style});
                    if !chain.shifts.is_empty() { v["shifts"] = json!(chain.shifts); }
                    if let Some(keep) = &chain.keep { v["keep"] = keep.to_ifcx(); }
                    if let Some(rule) = &chain.rule { v["rule"] = json!(rule); }
                    return v;
                }
                match (d.style, d.anchors) {
                    (0, [None, None]) => json!([d.from, d.to]),
                    (_, [None, None]) => json!([d.from, d.to, style]),
                    (_, [a, b]) => json!([d.from, d.to, style, a.map(anchor), b.map(anchor)]),
                }
            };
            d.iter().map(one).collect::<Vec<_>>()
        };
        let notes = |n: &[Note]| {
            let note = |n: &Note| {
                let mut note = json!({"at": n.at, "text": n.text, "size": n.size});
                if n.align != Align::Left {
                    note["align"] = n.align.key().into();
                }
                if n.angle != 0.0 {
                    note["angle"] = n.angle.into();
                }
                if n.level {
                    note["level"] = true.into();
                }
                if let Some(font) = n.face.to_json() {
                    note["font"] = font;
                }
                if let Some(ty) = &n.ty {
                    note["type"] = ty.clone().into();
                }
                if let Some(rule) = &n.rule {
                    note["rule"] = json!(rule);
                }
                note
            };
            n.iter().map(note).collect::<Vec<_>>()
        };
        // the shapes of a view's lines, where it has any: kind, first line, how many
        let shaped = |mut view: Value, shapes: &[Shape], edges: &[[[f64;2];2]]| -> Value {
            if !shapes.is_empty() {
                view["shapes"] = shapes.iter().map(|s| {
                    let mut shape=json!([s.kind.key(),s.first,s.count]);
                    if matches!(s.kind,ShapeKind::Circle|ShapeKind::Arc) {
                        if let Some(c)=edges.get(s.run()).and_then(Circular::from_edges) {
                            shape.as_array_mut().unwrap().push(json!({"center":c.center,"radius":c.radius,"start":c.start,"sweep":c.sweep}));
                        }
                    }
                    shape
                }).collect::<Vec<_>>().into();
            }
            view
        };
        let mut nodes = Vec::new();
        let mut children = serde_json::Map::new();
        for (i, p) in self.plans.iter().enumerate() {
            let level = self.level(&p.level).map(|l| l.name.clone()).unwrap_or_default();
            children.insert(format!("plan {}", i + 1), p.path.clone().into());
            let fills = |all: &[Fill]| all.iter().map(Fill::to_ifcx).collect::<Vec<_>>();
            let view = json!({
                "name": p.name, "kind": p.kind.key(), "level": level, "levelPath": p.level, "cut": p.cut, "depth": p.depth, "scale": p.scale, "crop": rect(p.crop), "dimension_format": 2, "dimensions": dims(&p.dimensions), "notes": notes(&p.notes), "lines": p.lines, "fills": fills(&p.fills), "layers": p.layers, "discipline": p.discipline,
            });
            let mut view = shaped(view, &p.shapes, &p.lines);
            if p.line_types.iter().any(Option::is_some) { view["line_types"] = json!(p.line_types); }
            if !p.presentation.is_null() { view["presentation"] = p.presentation.clone(); }
            if !p.labels.is_empty() { view["labels"] = labels(&p.labels); }
            if p.pile_tag_marks { view["pile_tag_marks"] = true.into(); }
            if let Some(photo) = &p.orthophoto { photo.write(&mut view["presentation"]); }
            if !p.images.is_empty() { view["images"] = p.images.iter().map(|i| json!({"image": i.encoded(), "bounds": i.bounds})).collect::<Vec<_>>().into(); }
            if p.pile_symbols { view["pile_symbols"] = true.into(); }
            if !p.pile_offsets.is_empty() { view["pile_offsets"] = json!(p.pile_offsets); }
            nodes.push(json!({"path": p.path, "attributes": {"o3v::view::plan": without_nulls(with_hidden(with_drawing(view, &p.drawing), &p.hidden))}}));
        }
        for (i, s) in self.sections.iter().enumerate() {
            children.insert(format!("section {}", i + 1), s.path.clone().into());
            let fills = |all: &[Fill]| all.iter().map(Fill::to_ifcx).collect::<Vec<_>>();
            let view = json!({
                "name": s.name, "kind": s.kind.key(), "from": s.from, "to": s.to, "depth": s.depth, "scale": s.scale, "crop": rect(s.crop), "dimensions": dims(&s.dimensions), "notes": notes(&s.notes), "lines": s.lines, "fills": fills(&s.fills), "layers": s.layers, "discipline": s.discipline,
            });
            let mut view = shaped(view, &s.shapes, &s.lines);
            if s.line_types.iter().any(Option::is_some) { view["line_types"] = json!(s.line_types); }
            if !s.labels.is_empty() { view["labels"] = labels(&s.labels); }
            if let Some(ty) = &s.ty { view["type"] = ty.clone().into(); }
            if !s.presentation.is_null() { view["presentation"] = s.presentation.clone(); }
            nodes.push(json!({"path": s.path, "attributes": {"o3v::view::section": without_nulls(with_hidden(with_drawing(view, &s.drawing), &s.hidden))}}));
        }
        for (i, v) in self.views_3d.iter().enumerate() {
            children.insert(format!("3d view {}", i + 1), v.path.clone().into());
            let c = &v.camera;
            let section = v.section.map_or(Value::Null, |b| json!({"min": b.min, "max": b.max, "turn": b.turn, "pivot": b.pivot}));
            let mut view = json!({
                "name": v.name, "camera": {"eye": c.eye, "target": c.target, "perspective": c.perspective, "fov": c.fov}, "box": section, "layers": v.layers, "discipline": v.discipline,
            });
            if let Some(shown) = &v.analysis {
                view["analysis"] = shown.to_json();
            }
            nodes.push(json!({"path": v.path, "attributes": {"o3v::view::3d": without_nulls(with_hidden(view, &v.hidden))}}));
        }
        for (i, s) in self.sheets.iter().enumerate() {
            children.insert(format!("sheet {}", i + 1), s.path.clone().into());
            let views: Vec<Value> = s.views.iter().map(|v| {
                let mut placement = json!({"view": v.plan, "at": v.at, "scale": v.scale});
                if let Some(show) = v.show_title { placement["showTitle"] = show.into(); }
                if let Some(ty) = &v.title_type { placement["titleType"] = ty.as_str().into(); }
                if v.title_offset != [0.0; 2] { placement["titleOffset"] = json!(v.title_offset); }
                placement
            }).collect();
            let mut sheet = json!({"number": s.number, "name": s.name, "fields": s.fields, "revisions": s.revisions, "paper": s.paper, "views": views});
            if let Some(presentation) = &s.presentation { sheet["presentation"] = presentation.as_ref().clone(); }
            nodes.push(json!({"path": s.path, "attributes": {"o3v::sheet": without_nulls(sheet)}}));
        }
        if !nodes.is_empty() || !self.dimensions_3d.is_empty() || self.pile_high_water > 0 || !self.project_fields.is_empty() || !self.project_address.is_empty() || !self.annotation_types.is_plain() || self.level_basis != bim_core::LevelBasis::Peil || self.ground_height.is_some() || self.bar_rules != Default::default() || !self.phases.is_empty() || !self.parameters.is_empty() || !self.label_types.is_empty() || self.dimension_styles != Default::default() || self.levels.iter().any(|l| l.area.is_some()) {
            let mut root = json!({"version": 1, "dimensions_3d": self.dimensions_3d.as_slice(), "pile_high_water": self.pile_high_water, "project_fields": self.project_fields, "project_address": self.project_address, "dimension_styles": self.dimension_styles.0.iter().map(DimensionStyle::to_ifcx).collect::<Vec<_>>()});
            if !self.parameters.is_empty() {
                root["parameters"] = self.parameters_value();
            }
            if !self.phases.is_empty() {
                root["phases"] = self.phases.clone().into();
            }
            if !self.phase_work.is_empty() {
                root["phase_work"] = json!(self.phase_work);
            }
            if !self.phase_detail.is_empty() {
                root["phase_detail"] = json!(self.phase_detail);
            }
            if !self.label_types.is_empty() {
                root["label_types"] = self.label_types.iter().map(LabelType::to_ifcx).collect::<Vec<_>>().into();
            }
            if !self.annotation_types.is_plain() {
                root["annotation_types"] = self.annotation_types.to_ifcx();
            }
            let areas: serde_json::Map<String, Value> = self.levels.iter().filter_map(|l| Some((l.path.clone(), json!(l.area?)))).collect();
            if !areas.is_empty() {
                root["level_areas"] = areas.into();
            }
            if self.level_basis != bim_core::LevelBasis::Peil {
                root["level_basis"] = self.level_basis.key().into();
            }
            if let Some(ground) = self.ground_height {
                root["ground_height"] = ground.into();
            }
            if self.bar_rules != Default::default() {
                let r = self.bar_rules;
                root["bar_rules"] = json!({"fck": r.fck, "fyk": r.fyk, "stock": r.stock, "lapped": r.lapped});
                // (what is as usual is not said)
                if r.life != 50.0 {
                    root["bar_rules"]["life"] = r.life.into();
                }
                if r.plate {
                    root["bar_rules"]["plate"] = true.into();
                }
                if r.controlled {
                    root["bar_rules"]["controlled"] = true.into();
                }
            }
            nodes.push(json!({"path": uuid("o3v/drawings"), "children": children, "attributes": {"o3v::drawings": without_nulls(root)}}));
        }
        nodes
    }

    /// Takes over the drawings an IFCX file holds (its `o3v::` nodes), except those it has
    /// already; a floor plan finds its level by its path, else by its name. The elements a view
    /// hides are not taken (see [`Self::adopt_ifcx_of`]).
    pub fn adopt_ifcx(&mut self, nodes: &[(String, Value)]) {
        self.adopt_ifcx_of(nodes, &DrawingsRead { hidden: &|_| UnitKeySet::default(), grids: &[], element: &|_| None });
    }

    /// [`Self::adopt_ifcx`], with what the nodes say of the model that was read with them.
    pub fn adopt_ifcx_of(&mut self, nodes: &[(String, Value)], read: &DrawingsRead) {
        let hidden = |v: &Value| Arc::new((read.hidden)(v));
        // (a file of before names a grid line by its place alone)
        let held = |v: &Value| {
            let mut anchor = Anchor::from_ifcx(v)?;
            if let Some(k) = v.get(6).and_then(Value::as_str).filter(|_| anchor.grid).and_then(|name| read.grids.iter().position(|g| *g == name)) {
                anchor.element = k as u64;
            }
            Some(anchor)
        };
        let label = |v: &Value| {
            let mut label = Label::from_ifcx(v)?;
            if let Some((of, id)) = v["read"]["path"].as_str().and_then(read.element) {
                (label.read, label.element) = (Some(of), id);
            }
            Some(label)
        };
        for high in nodes.iter().filter_map(|(_, a)| a.get("o3v::drawings")?.get("pile_high_water")?.as_u64()) {
            self.pile_high_water = self.pile_high_water.max(high);
        }
        if let Some(basis) = nodes.iter().find_map(|(_, a)| bim_core::LevelBasis::from_key(a.get("o3v::drawings")?.get("level_basis")?.as_str()?)) {
            self.level_basis = basis;
        }
        if let Some(ground) = nodes.iter().find_map(|(_, a)| a.get("o3v::drawings")?.get("ground_height")?.as_f64()) {
            self.ground_height = Some(ground);
        }
        if let Some(rules) = nodes.iter().find_map(|(_, a)| {
            let r = a.get("o3v::drawings")?.get("bar_rules")?;
            let of = |key: &str| r.get(key).and_then(Value::as_f64);
            let is = |key: &str| r.get(key).and_then(Value::as_bool).unwrap_or(false);
            Some(bim_core::reinforcement::detailing::Detailing { fck: of("fck")?, fyk: of("fyk")?, stock: of("stock")?, lapped: of("lapped")?, life: of("life").unwrap_or(50.0), plate: is("plate"), controlled: is("controlled") })
        }) {
            self.set_bar_rules(rules);
        }
        for root in nodes.iter().filter_map(|(_, a)| a.get("o3v::drawings")) {
            self.phases_from(root);
            self.parameters_from(root);
        }
        let corner = |v: &Value| -> Option<[f64; 2]> { Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?]) };
        for (path, area) in nodes.iter().filter_map(|(_, a)| a.get("o3v::drawings")?.get("level_areas")?.as_object()).flatten() {
            if let (Some(lo), Some(hi)) = (area.get(0).and_then(corner), area.get(1).and_then(corner)) {
                self.set_level_area(path, Some([lo, hi]));
            }
        }
        if self.project_address.is_empty() {
            if let Some(address) = nodes.iter().find_map(|(_, a)| a.get("o3v::drawings")?.get("project_address")?.as_str()) {
                self.project_address = address.to_owned();
            }
        }
        for fields in nodes.iter().filter_map(|(_, a)| a.get("o3v::drawings")?.get("project_fields")) {
            if let Ok(values) = serde_json::from_value::<TitleFields>(fields.clone()) {
                for (field, value) in values {
                    self.project_fields.entry(field).or_insert(value);
                }
            }
        }
        for list in nodes.iter().filter_map(|(_, a)| a.get("o3v::drawings")?.get("dimensions_3d")?.as_array()) {
            for item in list {
                if let Ok(dim) = serde_json::from_value::<Dimension3d>(item.clone()) {
                    if dim.start != dim.end && !self.dimensions_3d.contains(&dim) {
                        Arc::make_mut(&mut self.dimensions_3d).push(dim);
                    }
                }
            }
        }
        // the styles first: the dimensions name them
        for style in nodes.iter().filter_map(|(_, a)| a.get("o3v::drawings")?.get("dimension_styles")?.as_array()).flatten().filter_map(DimensionStyle::from_ifcx) {
            self.set_dimension_style(style);
        }
        for ty in nodes.iter().filter_map(|(_, a)| a.get("o3v::drawings")?.get("label_types")?.as_array()).flatten().filter_map(LabelType::from_ifcx) {
            self.set_label_type(ty);
        }
        for types in nodes.iter().filter_map(|(_, a)| a.get("o3v::drawings")?.get("annotation_types")) {
            self.annotation_types.adopt(types);
        }
        let styles: Vec<String> = self.dimension_styles.0.iter().map(|s| s.name.clone()).collect();
        let style = |v: Option<&Value>| v.and_then(Value::as_str).and_then(|name| styles.iter().position(|s| s == name)).unwrap_or(0);
        let pair = |v: &Value| -> Option<[f64; 2]> { Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?]) };
        let rect = |v: Option<&Value>| -> Option<([f64; 2], [f64; 2])> {
            let v = v?;
            Some((pair(v.get(0)?)?, pair(v.get(1)?)?))
        };
        let dims = |v: Option<&Value>| -> Vec<Dimension> {
            v.and_then(Value::as_array).into_iter().flatten().filter_map(|d| {
                if let Some(refs) = d.get("references").and_then(Value::as_array) {
                    let refs = refs.iter().map(|r| Some((pair(r.get(0)?)?, r.get(1).and_then(held)))).collect::<Option<Vec<_>>>()?;
                    if refs.len() < 2 { return None; }
                    let axis = pair(d.get("axis")?)?;
                    let length = axis[0].hypot(axis[1]);
                    if !length.is_finite() || length < 1e-12 { return None; }
                    let mut dimension = Dimension { from: refs[0].0, to: refs.last()?.0, style: style(d.get("style")), anchors: [None, None], chain: None };
                    let axis = axis.map(|x| x / length);
                    let offset = d.get("offset").and_then(Value::as_f64).filter(|x| x.is_finite()).unwrap_or(super::DIMENSION_OFFSET);
                    dimension.chain = Some(DimensionChain { axis, baseline: d.get("baseline").and_then(pair), offset, inner: Vec::new(), shifts: d.get("shifts").and_then(|s| serde_json::from_value::<Vec<f64>>(s.clone()).ok()).unwrap_or_default(), keep: d.get("keep").and_then(super::dimensions::Keep::from_ifcx), rule: d.get("rule").and_then(|r| serde_json::from_value(r.clone()).ok()) });
                    dimension.set_references(&refs, axis);
                    Some(dimension)
                } else {
                    Some(Dimension { from: pair(d.get(0)?)?, to: pair(d.get(1)?)?, style: style(d.get(2)), anchors: [d.get(3).and_then(held), d.get(4).and_then(held)], chain: None })
                }
            }).collect()
        };
        let notes = |v: Option<&Value>| -> Vec<Note> {
            let all = v.and_then(Value::as_array).into_iter().flatten();
            all.filter_map(|n| Some(Note { at: pair(n.get("at")?)?, text: n.get("text")?.as_str()?.to_string(), size: n.get("size").and_then(Value::as_f64).filter(|s| s.is_finite() && *s > 0.0).unwrap_or(NOTE_HEIGHT), align: n.get("align").and_then(Value::as_str).and_then(Align::from_key).unwrap_or_default(), angle: n.get("angle").and_then(Value::as_f64).filter(|a| a.is_finite()).unwrap_or(0.0), face: crate::typeface::Face::from_json(n.get("font")), level: n.get("level").and_then(Value::as_bool).unwrap_or(false), ty: n.get("type").and_then(Value::as_str).map(String::from), rule: n.get("rule").and_then(|r| serde_json::from_value(r.clone()).ok()) })).filter(|n| !n.text.trim().is_empty()).collect()
        };
        let lines = |v: Option<&Value>| -> Vec<[[f64; 2]; 2]> {
            let all = v.and_then(Value::as_array).into_iter().flatten();
            all.filter_map(|l| Some([pair(l.get(0)?)?, pair(l.get(1)?)?])).filter(|l| l.iter().flatten().all(|x| x.is_finite())).collect()
        };
        // The circular primitive is authoritative. Edges remain a fallback for
        // readers without curve support and a spatial index for drawing tools.
        let geometry = |v:&Value| {
            let mut edges = lines(v.get("lines"));
            if v["lines"].as_array().map_or(0,Vec::len)!=edges.len() { return edges; }
            for shape in v["shapes"].as_array().into_iter().flatten() {
                let Some(kind @ ("circle"|"arc")) = shape[0].as_str() else { continue };
                let (Some(first),Some(n))=(shape[1].as_u64(),shape[2].as_u64()) else {continue};
                let (first,n)=(first as usize,n as usize);
                if n<2 || n>edges.len().saturating_sub(first) { continue; }
                let c=&shape[3];
                let (Some(center),Some(radius),Some(start),Some(sweep))=(pair(&c["center"]),c["radius"].as_f64(),c["start"].as_f64(),c["sweep"].as_f64()) else { continue };
                if radius<=0. || !radius.is_finite() || !(1e-8..=std::f64::consts::TAU+1e-6).contains(&sweep.abs()) { continue; }
                if kind=="circle" && (sweep.abs()-std::f64::consts::TAU).abs()>1e-6 { continue; }
                let curve=Circular {center,radius,start,sweep};
                for (i,e) in edges[first..first+n].iter_mut().enumerate() {
                    *e=[curve.point(i as f64/n as f64),curve.point((i+1) as f64/n as f64)];
                }
            }
            edges
        };
        // the line type of each of a view's lines; none where a line of the file was left out
        let line_types = |view: &Value| -> Vec<Option<String>> {
            let written = view.get("lines").and_then(Value::as_array).map_or(0, Vec::len);
            let read: Vec<Option<String>> = view.get("line_types").and_then(Value::as_array).into_iter().flatten().map(|t| t.as_str().map(String::from)).collect();
            if lines(view.get("lines")).len() != written || read.len() > written { Vec::new() } else { read }
        };
        // the shapes of a view's lines: runs within them, one after the other; none where a line
        // of the file was left out, since the runs then count other lines
        let shapes = |view: &Value| -> Vec<Shape> {
            let written = view.get("lines").and_then(Value::as_array).map_or(0, Vec::len);
            if lines(view.get("lines")).len() != written {
                return Vec::new();
            }
            let all = view.get("shapes").and_then(Value::as_array).into_iter().flatten();
            let mut read: Vec<Shape> = all.filter_map(|s| Some(Shape { kind: ShapeKind::from_key(s.get(0)?.as_str()?)?, first: s.get(1)?.as_u64()? as usize, count: s.get(2)?.as_u64()? as usize })).collect();
            read.sort_by_key(|s| s.first);
            let mut end = 0;
            read.retain(|s| {
                let fits = s.count >= 1 && s.first >= end && s.count <= written.saturating_sub(s.first);
                if fits {
                    end = s.first + s.count;
                }
                fits
            });
            read
        };
        let layers = |v: Option<&Value>| -> LayerSwitches {
            let all = v.and_then(Value::as_object).into_iter().flatten();
            all.filter_map(|(name, on)| Some((name.clone(), on.as_bool()?))).collect()
        };
        let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        let number = |v: &Value, key: &str, or: f64| v.get(key).and_then(Value::as_f64).filter(|x| x.is_finite()).unwrap_or(or);
        let scale = |v: &Value| Some(number(v, "scale", SHEET_SCALE)).filter(|s| *s >= 1.0).unwrap_or(SHEET_SCALE);
        let triple = |v: Option<&Value>| -> Option<[f64; 3]> {
            let v = v?;
            let xyz = [v.get(0)?.as_f64()?, v.get(1)?.as_f64()?, v.get(2)?.as_f64()?];
            xyz.iter().all(|x| x.is_finite()).then_some(xyz)
        };
        let known = |doc: &Document, path: &str| doc.view_name(path).is_some() || doc.sheet(path).is_some();
        for (path, attributes) in nodes {
            if known(self, path) {
                continue;
            }
            if let Some(p) = attributes.get("o3v::view::plan") {
                // two buildings may have a storey of the same name
                let by_path = p.get("levelPath").and_then(Value::as_str).and_then(|path| self.level(path));
                let Some(level) = by_path.or_else(|| self.levels.iter().find(|l| same_name(&l.name, &text(p, "level")))).map(|l| l.path.clone()) else { continue };
                let kind = PlanKind::from_key(&text(p, "kind"));
                let (cut, depth) = self.plan_defaults(&level, kind);
                let mut plan = PlanView {
                    orthophoto: p.get("presentation").and_then(crate::raster::OrthoPhoto::read),
                    images: crate::raster::PlacedImage::read_all(p.get("images")),
                    path: path.clone(),
                    name: text(p, "name"),
                    level,
                    kind,
                    cut: number(p, "cut", cut),
                    depth: number(p, "depth", depth),
                    scale: scale(p),
                    presentation: p["presentation"].clone(),
                    drawing: p.get("drawing").and_then(Value::as_str).map(String::from),
                    tags: Vec::new(),
                    pile_tag_marks: p.get("pile_tag_marks").and_then(Value::as_bool).unwrap_or(false),
                    pile_symbols: p.get("pile_symbols").and_then(Value::as_bool).unwrap_or(false),
                    pile_offsets: p.get("pile_offsets").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default(),
                    pile_tags: Vec::new(), tag_targets: Vec::new(), symbol_hits: Vec::new(), symbol_pens: Vec::new(), corner_labels: false, office_symbol_lines: 0, symbol_fills: Vec::new(), scheme_fills: Vec::new(), scheme_notes: Vec::new(),
                    symbols: Vec::new(),
                    dimensions: dims(p.get("dimensions")),
                    notes: notes(p.get("notes")),
                    labels: p.get("labels").and_then(Value::as_array).into_iter().flatten().filter_map(label).collect(),
                    lines: geometry(p),
                    line_types: line_types(p),
                    shapes: shapes(p),
                    fills: Fill::from_ifcx(p.get("fills")),
                    crop: rect(p.get("crop")),
                    layers: layers(p.get("layers")),
                    discipline: p.get("discipline").and_then(|d| serde_json::from_value(d.clone()).ok()),
                    hidden: hidden(p),
                };
                if p.get("dimension_format").is_none() {
                    if plan.presentation["dimensionChains"].is_array() {
                        plan.adopt_dimension_chains();
                    } else if plan.drawing.as_deref() == Some("pile-plan") {
                        plan.dimensions = join_legacy_dimensions(plan.dimensions);
                    }
                }
                plan.append_sounding_marks();
                self.plans.push(plan);
            } else if let Some(s) = attributes.get("o3v::view::section") {
                let (Some(from), Some(to)) = (s.get("from").and_then(pair), s.get("to").and_then(pair)) else { continue };
                self.sections.push(SectionView {
                    path: path.clone(),
                    name: text(s, "name"),
                    kind: SectionKind::from_key(&text(s, "kind")),
                    from,
                    to,
                    depth: number(s, "depth", 100.0),
                    scale: scale(s),
                    presentation: s["presentation"].clone(),
                    drawing: s.get("drawing").and_then(Value::as_str).map(String::from),
                    dimensions: dims(s.get("dimensions")),
                    notes: notes(s.get("notes")),
                    lines: geometry(s),
                    line_types: line_types(s),
                    labels: s.get("labels").and_then(Value::as_array).into_iter().flatten().filter_map(label).collect(),
                    ty: s.get("type").and_then(Value::as_str).map(String::from),
                    shapes: shapes(s),
                    fills: Fill::from_ifcx(s.get("fills")),
                    crop: rect(s.get("crop")),
                    layers: layers(s.get("layers")),
                    discipline: s.get("discipline").and_then(|d| serde_json::from_value(d.clone()).ok()),
                    hidden: hidden(s),
                    own: Default::default(),
                });
            } else if let Some(v) = attributes.get("o3v::view::3d") {
                let c = v.get("camera");
                let (Some(eye), Some(target)) = (triple(c.and_then(|c| c.get("eye"))), triple(c.and_then(|c| c.get("target")))) else { continue };
                let perspective = c.and_then(|c| c.get("perspective")).and_then(Value::as_bool).unwrap_or(true);
                let fov = c.map_or(VIEW_3D_FOV, |c| number(c, "fov", VIEW_3D_FOV)).clamp(1.0, 179.0);
                let section = v.get("box").and_then(|b| {
                    let (min, max, pivot) = (triple(b.get("min"))?, triple(b.get("max"))?, triple(b.get("pivot"))?);
                    (0..3).all(|i| min[i] < max[i]).then_some(ViewBox { min, max, turn: number(b, "turn", 0.0), pivot })
                });
                self.views_3d.push(View3d {
                    path: path.clone(),
                    name: text(v, "name"),
                    camera: Camera3d { eye, target, perspective, fov },
                    section,
                    layers: layers(v.get("layers")),
                    discipline: v.get("discipline").and_then(|d| serde_json::from_value(d.clone()).ok()),
                    hidden: hidden(v),
                    analysis: v.get("analysis").and_then(crate::structural::diagrams::Shown::from_json),
                });
            }
        }
        // sheets last: their views are known by then
        for (path, attributes) in nodes {
            let Some(s) = attributes.get("o3v::sheet") else { continue };
            if known(self, path) {
                continue;
            }
            let views = s.get("views").and_then(Value::as_array).into_iter().flatten().filter_map(|v| {
                let view = v.get("view")?.as_str()?.to_string();
                self.view_name(&view)?;
                Some(PlacedView { show_title: v.get("showTitle").or_else(|| v.get("show_title")).and_then(Value::as_bool), title_type: v.get("titleType").and_then(Value::as_str).map(str::to_string), title_offset: v.get("titleOffset").and_then(pair).unwrap_or_default(), plan: view, at: pair(v.get("at")?)?, scale: v.get("scale").and_then(Value::as_f64).filter(|s| s.is_finite() && *s > 0.0).unwrap_or(SHEET_SCALE) })
            });
            let views: Vec<PlacedView> = views.collect();
            let (number, name) = (text(s, "number"), text(s, "name"));
            let paper = s.get("paper").and_then(pair).unwrap_or(A3_LANDSCAPE);
            let background = crate::raster::PlacedImage::sheet_background(&s["presentation"], paper);
            self.sheets.push(Sheet { background, presentation: s.get("presentation").cloned().map(Arc::new), path: path.clone(), title: format!("{number} {name}"), number, name, revisions: s.get("revisions").and_then(Value::as_array).map(|rows| std::array::from_fn(|i| rows.get(i).and_then(|r| serde_json::from_value(r.clone()).ok()).unwrap_or_default())).unwrap_or_default(), fields: s.get("fields").and_then(|f| serde_json::from_value(f.clone()).ok()).unwrap_or_default(), paper, views });
        }
    }

    /// The levels as IfcX nodes: class, name, elevation and the matching placement.
    pub fn ifcx_nodes(&self) -> Vec<Value> {
        self.levels
            .iter()
            .map(|l| {
                json!({
                    "path": l.path,
                    "attributes": {
                        "bsi::ifc::class": {"code": STOREY_CLASS, "uri": STOREY_URI},
                        "bsi::ifc::prop::Name": l.name,
                        "bsi::ifc::prop::Elevation": l.elevation,
                        "usd::xformop": {"transform": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, l.elevation, 1.0]]},
                    }
                })
            })
            .collect()
    }
}
