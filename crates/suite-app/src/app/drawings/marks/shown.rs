//! What a view shows of its marks: the outlines of what is selected, the layer of marks over the
//! viewport and the properties of the mark picked.

use super::*;

impl App {
    /// The elements selected as `view` sees them from outside, those it shows by a symbol or
    /// that stand outside what it shows left out.
    pub fn selected_outlines(&self, view: &str) -> SelectedOutlines {
        let picked: Vec<u64> = self.sel.items().iter().filter_map(|item| if let crate::app::Pickable::Element(id) = item { Some(*id) } else { None }).collect();
        self.outlines_of(view, picked, &self.outlines_seen)
    }

    /// The element under the cursor that a click would select, when it is not selected yet.
    pub fn hovered_element(&self) -> Option<u64> {
        match self.hovered? {
            item @ crate::app::Pickable::Element(id) if !self.sel.contains(item) => Some(id),
            _ => None,
        }
    }

    /// The same of what lies under the cursor.
    pub fn hovered_outlines(&self, view: &str) -> SelectedOutlines {
        self.outlines_of(view, self.hovered_element().into_iter().collect(), &self.hover_outlines_seen)
    }

    /// The elements `picked` as `view` sees them from outside; `kept` holds the last answer.
    fn outlines_of(&self, view: &str, picked: Vec<u64>, kept: &OutlinesSeen) -> SelectedOutlines {
        let (Some(model), Some(frame)) = (self.model.as_ref().filter(|_| !picked.is_empty()), self.drawing_frame(view)) else { return Default::default() };
        // how far the view looks: along `way` from its origin
        let plan = self.document.plan(view);
        let top = plan.and_then(|plan| self.document.services_top(plan)).zip(self.drawing_frame(view)).map(|(top, frame)| top - f64::from(frame.origin.z));
        let (way, near, far) = match (plan, self.document.section(view)) {
            (Some(plan), _) => {
                let (low, high) = self.document.plan_range(plan).unwrap_or((f64::MIN, f64::MAX));
                (Vec3::Z, low - f64::from(frame.origin.z), high - f64::from(frame.origin.z))
            }
            (None, Some(s)) if s.level().is_none() && !s.is_isometric() => (Vec3::Z.cross(frame.u), 0.0, s.depth),
            _ => (Vec3::Z, f64::MIN, f64::MAX),
        };
        let [o, u, v] = [frame.origin, frame.u, frame.v].map(|p| p.to_array().map(f64::from));
        let key = (Arc::as_ptr(model) as usize, model.id, view.to_string(), [o[0], o[1], o[2], u[0], u[1], u[2], v[0], v[1], v[2], near, far, top.unwrap_or(far)], picked);
        let mut seen = kept.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, outlines)) = seen.as_ref().filter(|(of, _)| *of == key) {
            return outlines.clone();
        }
        let outline = |id: u64| {
            if plan.is_some_and(|p| p.symbol_hits.iter().any(|h| h.element == id)) {
                return None;
            }
            let (mut lo, mut hi) = (f64::MAX, f64::MIN);
            let mut triangles = Vec::new();
            let mut far = far;
            for (l, first, count) in model.element_ranges(id) {
                let layer = &model.layers[l];
                if let Some(top) = top.filter(|_| bim_core::element::is_service_class(crate::app::drawings::templates::class_of(&layer.name))) {
                    far = far.max(top);
                }
                for t in layer.indices.get(first as usize..(first + count) as usize).unwrap_or(&[]).chunks_exact(3) {
                    let corner = |i: u32| layer.positions.get(3 * i as usize..3 * i as usize + 3).map(|p| Vec3::new(p[0], p[1], p[2]) - frame.origin);
                    let (Some(a), Some(b), Some(c)) = (corner(t[0]), corner(t[1]), corner(t[2])) else { continue };
                    triangles.push([a, b, c].map(|p| {
                        let d = f64::from(p.dot(way));
                        (lo, hi) = (lo.min(d), hi.max(d));
                        glam::DVec2::new(p.dot(frame.u).into(), p.dot(frame.v).into())
                    }));
                }
            }
            if triangles.is_empty() || hi < near || lo > far {
                return None;
            }
            let loops = bim_core::silhouette::silhouette(&triangles);
            Some((id, loops.into_iter().map(|ring| ring.into_iter().map(|p| p.to_array()).collect()).collect()))
        };
        let outlines: SelectedOutlines = Arc::new(key.4.iter().filter_map(|id| outline(*id)).collect());
        *seen = Some((key, outlines.clone()));
        outlines
    }

    /// The drawing of a view in the model: a floor plan at its cut, x and y; a section along its
    /// line, u from its start and v up.
    pub fn drawing_frame(&self, path: &str) -> Option<DrawingFrame> {
        if let Some(plan) = self.document.plan(path) {
            let cut = self.document.cut_height(plan)?;
            return Some(DrawingFrame { origin: Vec3::new(0.0, 0.0, cut as f32), u: Vec3::X, v: Vec3::Y });
        }
        let [origin, u, v] = self.document.section(path)?.frame().map(|p| Vec3::from(p.map(|x| x as f32)));
        Some(DrawingFrame { origin, u, v })
    }

    /// Symbols can represent elements outside the 3D cut or on a deliberately
    /// suppressed solid layer. Resolve them before testing grids or triangles.
    pub fn plan_symbol_at(&self, x:f32, y:f32, width:f32, height:f32) -> Option<u64> {
        let path = self.shown_view()?;
        let plan = self.document.plan(path)?;
        let frame = self.drawing_frame(path)?;
        let screen = self.screen(width,height);
        let point = |x| frame.drawing(screen.ray(Vec2::new(x,y))).map(glam::DVec2::from);
        let q = point(x)?;
        let tolerance = q.distance(point(x+PICK)?);
        plan.symbol_hits.iter().filter(|h| h.contains(q.to_array(),tolerance))
            .min_by(|a,b|q.distance_squared(a.centre.into()).total_cmp(&q.distance_squared(b.centre.into())))
            .map(|hit|hit.element)
            .or_else(|| self.overhead_at(path, plan, q, tolerance))
    }

    /// The service that hangs over the cut of `plan` at `q` of its drawing, where the plan shows
    /// those (see [`Document::services_top`](crate::document::Document::services_top)): the
    /// smallest of those there, so that a terminal under a duct can be taken.
    fn overhead_at(&self, path: &str, plan: &crate::document::PlanView, q: glam::DVec2, tolerance: f64) -> Option<u64> {
        let (_, high) = self.document.plan_range(plan)?;
        let top = self.document.services_top(plan).filter(|top| *top > high)?;
        let (model, index) = (self.model.as_ref()?, self.explode_index.as_ref()?);
        let hidden = self.document.view_hidden(path);
        let near = |id: u64| {
            let b = index.unit_bounds(index.element_unit(id)? as u32)?;
            let within = (0..2).all(|k| f64::from(b.min[k]) - tolerance <= q[k] && q[k] <= f64::from(b.max[k]) + tolerance);
            // (what the cut goes through, or lies under it, is found as anything else)
            (within && f64::from(b.min[2]) >= high && f64::from(b.min[2]) < top).then(|| (b.max[0] - b.min[0]) * (b.max[1] - b.min[1]))
        };
        let services = model.layers.iter().enumerate().filter(|(i, layer)| {
            self.visible.get(*i).copied().unwrap_or(true) && bim_core::element::is_service_class(crate::app::drawings::templates::class_of(&layer.name))
        });
        let mut found: Vec<(u64, f32)> = services
            .flat_map(|(_, layer)| layer.elements.iter().map(|e| e.0))
            .filter(|id| hidden.is_none_or(|h| !h.contains(&crate::units::UnitKey::Element(model.element_key(*id)))))
            .filter_map(|id| Some((id, near(id)?)))
            .collect();
        found.sort_by(|a, b| a.1.total_cmp(&b.1));
        // (a run that lies askew does not fill its box)
        found.into_iter().map(|(id, _)| id).find(|id| {
            self.outlines_of(path, vec![*id], &OutlinesSeen::default()).iter().any(|(_, loops)| loops.iter().any(|ring| bim_core::predicates::point_in_ring(q, &ring.iter().map(|p| glam::DVec2::from(*p)).collect::<Vec<_>>()) != bim_core::predicates::Inside::Outside))
        })
    }

    /// The drawing view (a plan, section or elevation) whose tab shows in the workspace, no sheet
    /// over it; a 3D view's tab shows as the 3D view does.
    pub fn shown_view(&self) -> Option<&str> {
        (self.active_doc_sheet.is_none() && self.active_sheet.is_none() && self.active_draft.is_none()).then_some(())?;
        self.active_plan.as_deref().filter(|p| self.document.view_3d(p).is_none())
    }

    /// Whether a floor plan, section or sheet shows, to dimension and write on; and whether
    /// sections can be drawn there (a floor plan or a sheet).
    pub fn annotatable(&self) -> (bool, bool) {
        let sheet = self.active_doc_sheet.is_some();
        let view = self.shown_view();
        (sheet || view.is_some(), sheet || view.is_some_and(|v| self.document.plan(v).is_some()))
    }

    /// The drawing view (a plan, section or elevation) whose tab shows, no sheet over it.
    pub fn shown_drawing(&self) -> Option<Arc<str>> {
        self.shown_view().map(Arc::from)
    }

    /// The text a click of the text tool places: the one typed, else "Text".
    // (the coordinate tool writes [`coordinate_text`] instead)
    pub(crate) fn note_to_place(&self, l: Language) -> String {
        match self.note_text.trim() {
            "" => l.text("Tekst", "Text").to_string(),
            typed => typed.to_string(),
        }
    }

    /// The layer over the viewport with the dimensions and texts of the view shown.
    pub fn marks_layer(&self, p: Palette, l: Language) -> Option<ViewMarks> {
        let view = self.shown_view()?;
        let frame = self.drawing_frame(view)?;
        let (_, crop) = self.document.view_marks(view)?;
        let dimensions = self.document.view_dimensions(view);
        // sections are drawn on floor plans, and shown there
        let is_plan = self.document.plan(view).is_some();
        let rules = self.view_rules(view);
        let style = &self.document.view_presentation(view)["drawingStyle"];
        // a view that says itself how its grid lines and levels look draws them as signs, on paper
        // and over the model alike
        let own = self.own_look().map(|_| super::super::grid_runs::OwnLook {
            look: self.document.view_presentation(view)["look"].clone(),
            scale: self.document.view_scale(view).unwrap_or(crate::document::SHEET_SCALE),
            runs: crate::signs::runs(&self.document, view, &self.view_datums(view)),
            editable: self.annotates && self.modeller.in_modeller,
        });
        // (a grid line picked is drawn apart, over the others)
        let picked = self.picked_grid_names();
        let all: Vec<_> = self.view_datums(view).into_iter().filter(|d| d.level.is_some() || !picked.contains(&d.name)).collect();
        let (art, sign_parts) = crate::signs::art_by_sign(&self.document, view, self.document.view_scale(view).unwrap_or(crate::document::SHEET_SCALE), &all);
        Some(ViewMarks {
            view: Arc::from(view),
            frame,
            marks_crop: self.document.marks_crop(view),
            camera: self.camera,
            scale: self.document.view_scale(view).unwrap_or(crate::document::SHEET_SCALE),
            styles: self.document.dimension_styles().to_vec(),
            dimensions: dimensions.iter().enumerate().filter(|(i, _)| self.crew.dimension_shown(view, *i)).map(|(_, d)| d.clone()).collect(),
            // its own texts and lines, then what the model says and draws on it by itself
            notes: self.document.view_notes(view)?.iter().chain(self.document.view_tags(view)).cloned().collect(),
            lines: self.document.view_lines(view).iter().chain(self.document.view_symbols(view)).copied().collect(),
            images: self.document.view_images(view).to_vec(),
            image: self.document.plan(view).and_then(|p| p.orthophoto.as_ref()).and_then(|p| p.image.placed(self.document.view_marks(view).and_then(|(_, crop)| crop), |q| q))
                .or_else(|| self.cuts.get(view)?.shade.as_ref()?.placed(crop, |q| q)),
            fills: self.document.view_fills(view).cloned().collect(),
            cut: self.cuts.get(view).cloned(),
            crop,
            crop_region: self.document.crop_region(view),
            crop_frame: self.crop_shown || self.mark_pick == Some(MarkPick::Crop),
            splitting: self.modeller.split,
            measuring: self.dimension_tool,
            chain: self.modeller.dimension_chain.as_ref().filter(|(path, i)| path.as_ref() == view && self.dimension_tool && *i < dimensions.len()).map(|(_, i)| *i),
            reference_index: self.reference_target.as_ref().and_then(|(path, i)|
                (path.as_ref() == view && self.mark_pick == Some(MarkPick::Dimension(*i))).then_some(*i)),
            noting: self.note_tool.then(|| self.note_to_place(l)),
            levelling: self.note_tool && self.level_tool && !is_plan,
            coordinating: self.note_tool && self.coordinate_tool && is_plan,
            labelling: self.label_tool.filter(|_| self.document.takes_labels(view)),
            heights: (self.document.reference_height(), self.document.level_basis()),
            spot_basis: self.spot_basis,
            level_hits: if self.annotates && self.modeller.in_modeller { self.level_hits(view) } else { Vec::new() },
            picked_level: self.picked_level.as_ref().and_then(|p| self.document.level(p)).map(|l| l.name.clone()),
            level_copying: self.annotates && self.level_copy.is_some() && self.picked_level.as_ref().is_some_and(|p| self.document.level(p).is_some()),
            cutting: self.section_tool && is_plan,
            sections_move: is_plan,
            clears_texts: self.document.clears_texts(view),
            sections: crate::drawing2d::plan_sections(&self.document, view),
            section_marks: crate::drawing2d::plan_section_marks(&self.document, view).into_iter().map(|(k, ..)| k).collect(),
            open_sections: self.document.sections().iter().enumerate().filter(|(_, s)| self.open_plans.iter().any(|p| p.path == s.path)).map(|(k, _)| k).collect(),
            grid: rules.grid,
            note_height: self.document.view_note_height(view),
            level_height: self.document.text_types()[0].size,
            // as wide as on paper, as its grid lines and dimensions are; zoomed out no thinner than
            // can be seen, unless the view has weights of its own
            pens_of_cut: [
                (rules.cut.width, if style["cut_mm"].is_number() { 0.25 } else { LEAST_CUT }),
                (rules.beyond.width, if style["beyond_mm"].is_number() { 0.25 } else { LEAST_BEYOND }),
            ],
            // (in perspective the 3D view fills what is cut)
            hatch: self.camera.ortho && style["hatched"].as_bool().unwrap_or(true),
            word: l.text("Doorsnede", "Section"),
            pick: self.mark_pick,
            more: self.lines_picked(),
            also: self.marks_picked(),
            snaps: self.modeller.snaps,
            tracking: (self.modeller.in_modeller && is_plan).then_some(self.modeller.angles),
            shift: self.modifiers.shift(),
            // (a dimension lands on them in a section and an elevation too)
            snap_grids: if (is_plan && self.draw_tool.is_some() || self.dimension_tool || self.reference_target.is_some() || matches!(self.mark_pick, Some(MarkPick::Dimension(_)))) && self.modeller.snaps.grid {
                self.view_datums(view).into_iter().flat_map(|g| g.points().windows(2).map(|w| [w[0], w[1]]).collect::<Vec<_>>()).collect()
            } else { Vec::new() },
            palette: p,
            on_paper: self.on_paper(),
            // on paper the view draws its grid lines and levels itself; over the model the
            // viewport does
            art,
            sign_parts,
            picked_sign: match self.mark_pick {
                Some(MarkPick::Sign(k)) => self.document.view_signs(view).get(k).map(|s| crate::signs::edit::resolved(&self.document, s)),
                _ => None,
            },
            own_fills: self.document.own_fills(view).len(),
            edits: self.annotates,
            datums: match (&own, self.on_paper()) {
                (_, false) => Vec::new(),
                (None, true) => self.view_datums(view),
                (Some(own), true) => {
                    let level = self.picked_level_now().map(|l| l.name.clone());
                    own.runs.iter().filter(|r| r.level.is_some() && Some(&r.name) == level.as_ref()).map(|r| crate::drawing2d::Datum2 { name: r.name.clone(), a: r.ends[0], b: r.ends[1], level: r.level, via: Vec::new(), bare: [false; 2] }).collect()
                }
            },
            own,
            picked_grids: self.picked_grid_names(),
            locked_grids: self.locked_grid_names(),
            grid_grips: if is_plan && self.on_paper() { self.grid_end_grips() } else { Vec::new() },
            drawing: self.draw_tool.filter(|_| self.annotates && !self.dimension_tool && !self.section_tool && !self.note_tool),
            own_lines: self.document.view_lines(view).len(),
            sign_ready: self.sign_ready(view),
            symbol_hits: self.document.plan(view).map(|p| p.symbol_hits.clone()).unwrap_or_default(),
            pens: self.document.detail_pens(view),
            shapes: self.document.view_shapes(view).to_vec(),
            groups: self.document.line_groups(view),
            transforming: self.modeller.grab.is_some() || self.modeller.edit.is_some() || self.modeller.transform.is_some() || self.modeller.offset.is_some() || self.modeller.pair_edit.is_some(),
            turnable: match self.mark_pick {
                // a level mark stays level, and what the program writes itself stands as it does
                Some(MarkPick::Note(k)) if self.document.view_notes(view).and_then(|n| n.get(k)).map_or(self.document.label_of_text(view, k).is_some(), |n| !n.level) => Some(k),
                _ => None,
            },
            leads: match self.mark_pick {
                Some(MarkPick::Note(k)) => self.document.label_of_text(view, k).and_then(|index| {
                    let label = self.document.view_labels(view).get(index)?;
                    let [x, y] = label.stands.0?;
                    // (one of an element that was read has a leader too where it was moved clear)
                    let has = label.leader.unwrap_or_else(|| label.nudge != [0.0, 0.0] && label.read.is_some() || self.document.label_types().iter().any(|t| t.name == label.ty && t.leader));
                    let [dx, dy] = label.tip.unwrap_or_default();
                    Some(Leads { text: k, label: index, end: has.then_some([x + dx, y + dy]) })
                }),
                _ => None,
            },
            outlines: self.selected_outlines(view),
            hovered: self.hovered_element(),
            hover_outlines: self.hovered_outlines(view),
            selected: self.sel.items().iter().filter_map(|item| if let crate::app::Pickable::Element(id) = item { Some(*id) } else { None }).collect(),
        })
    }

    /// The Drawing section of the right pane while a view's tab is shown in the Modeller: how the
    /// view shows (as on a sheet, laid in 3D), its standard dimensions and its export; and, for a
    /// dimension or text picked on it, what can be done with that.
    pub fn view_mark_properties(&self, p: Palette, l: Language) -> Option<Element<'static, Message>> {
        let view = self.shown_view()?;
        let (on_paper, laid) = (self.on_paper(), self.projected.contains(view));
        let hint = |line: &'static str| text(line).size(12).color(p.text_secondary);
        let is_plan = self.document.plan(view).is_some();
        let tool = |label: &'static str, on: bool, message: Message| -> Element<'static, Message> {
            button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(on, s)).on_press(message).into()
        };
        let choices = |items: Vec<Element<'static, Message>>| -> Element<'static, Message> { Row::with_children(items).spacing(4).wrap().into() };
        let mut rows = iced::widget::Column::new().spacing(6);
        // a tool on: what it waits for, and the wording of a text to place
        if self.annotates && self.dimension_tool {
            let chaining = self.modeller.dimension_chain.as_ref().is_some_and(|(path, _)| path.as_ref() == view);
            rows = rows.push(hint(if chaining {
                l.text("Klik het volgende punt voor de ketting; Enter, Esc of de rechter muisknop sluit hem af.", "Click the next point of the chain; Enter, Esc or the right button ends it.")
            } else {
                l.text("Klik twee punten; ze springen naar de uiteinden van de lijnen. Daarna maakt elke klik de maat een schakel langer in een ketting. Esc breekt af.", "Click two points; they snap to the ends of the lines. Every click after that makes the dimension one link longer, a chain. Esc cancels.")
            }));
            // level or plumb as it starts, so a wall drawn a hair off true still reads its true
            // length; aligned measures along the line between the points
            rows = rows.push(hint(l.text("Soort maat", "Kind of dimension")));
            rows = rows.push(choices(vec![
                tool(l.text("Lineair (horizontaal of verticaal)", "Linear (level or plumb)"), !self.dimension_aligned, Message::DimensionAligned(false)),
                tool(l.text("Uitgelijnd (langs de lijn)", "Aligned (along the line)"), self.dimension_aligned, Message::DimensionAligned(true)),
            ]));
            if self.modeller.in_modeller && (is_plan || self.document.section(view).is_some_and(|s| s.is_upright())) {
                use crate::app::kinds::modeller::base::DimensionReference as R;
                let mine = self.modeller.dimension_reference;
                rows = rows.push(hint(l.text("Meet naar", "Measure to")));
                rows = rows.push(choices(vec![
                    tool(l.text("Waar geklikt", "As clicked"), mine == R::AsClicked, Message::DimensionReference(R::AsClicked)),
                    tool(l.text("Hartlijn muur", "Wall centre"), mine == R::Centre, Message::DimensionReference(R::Centre)),
                    tool(l.text("Muurvlakken", "Wall faces"), mine == R::Faces, Message::DimensionReference(R::Faces)),
                    tool(l.text("Stramienen", "Grid lines"), mine == R::Grids, Message::DimensionReference(R::Grids)),
                ]));
            }
        } else if self.annotates && self.section_tool && is_plan {
            rows = rows.push(hint(if self.camera_tool { l.text(
                "Klik waar de camera staat en waar hij naar kijkt.",
                "Click where the camera stands and what it looks at.",
            ) } else { l.text(
                "Klik het begin en eind van de doorsnede op een plattegrond; hij kijkt naar links.",
                "Click where the section starts and ends on a floor plan; it looks to the left.",
            ) }));
        } else if let Some(kind) = self.draw_tool.filter(|_| self.annotates) {
            rows = rows.push(hint(kind.hint(l)));
            if let DrawKind::Sign(sign) = kind {
                rows = self.sign_rows(rows, view, &self.sign_draft(sign), p, l);
            }
            if let DrawKind::Component(id) = kind {
                rows = self.component_rows(rows, id, p, l);
            }
        } else if let Some(all) = self.label_tool.filter(|_| self.annotates && self.document.takes_labels(view)) {
            let types: Vec<String> = self.document.label_types().into_iter().map(|t| t.name).collect();
            let chosen = if self.label_type.is_empty() { types.first().cloned().unwrap_or_default() } else { self.label_type.clone() };
            rows = rows.push(hint(l.text("Labeltype", "Label type")));
            rows = rows.push(openaec_ui::design::a11y::menu::pick_list(types, Some(chosen.clone()), Message::LabelType).text_size(12).padding([3, 6]));
            rows = rows.push(self.label_type_rows(&chosen, p, l));
            // (a plan labels its rooms too)
            rows = rows.push(hint(match (all, is_plan) {
                (true, true) => l.text("Klik een element of een ruimte: alles van die soort in deze weergave krijgt een label. Esc stopt.", "Click an element or a room: everything of its kind in this view gets a label. Esc stops."),
                (true, false) => l.text("Klik een element: alle elementen van die soort in deze weergave krijgen een label. Esc stopt.", "Click an element: every element of its kind in this view gets a label. Esc stops."),
                (false, true) => l.text("Klik het element of de ruimte die een label krijgt. Esc stopt.", "Click the element or the room to label. Esc stops."),
                (false, false) => l.text("Klik het element dat een label krijgt. Esc stopt.", "Click the element to label. Esc stops."),
            }));
        } else if self.annotates && self.note_tool && self.level_tool {
            rows = rows.push(hint(if is_plan {
                l.text("Een peilmaat staat in een doorsnede of een aanzicht: open er een.", "A level mark stands in a section or an elevation: open one.")
            } else {
                l.text("Klik het punt waarvan je de hoogte wilt tonen. Esc stopt.", "Click the point whose height it shows. Esc stops.")
            }));
            if !is_plan {
                rows = rows.push(hint(l.text("De maat zegt", "The mark says")));
                rows = rows.push(self.spot_basis_choice(p, l, self.spot_basis.unwrap_or(self.document.level_basis()), |b| Message::SpotBasis(Some(b))));
            }
        } else if self.annotates && self.note_tool {
            rows = rows.push(crate::app::view_props::said_field(text_input(l.text("Tekst", "Text"), &self.note_text).on_input(Message::NoteText).size(12).padding([3, 6]), l.text("Tekst", "Text"), &self.note_text));
            rows = rows.push(hint(l.text("Klik waar de tekst komt.", "Click where the text goes.")));
        }
        // a fillet's radius or a chamfer's distance, typed here
        if let Some(e) = self.modeller.pair_edit.as_ref().filter(|e| e.kind.sized()) {
            let name = if e.kind == crate::app::drawn_edit::PairKind::Fillet { l.text("Straal (mm)", "Radius (mm)") } else if e.kind == crate::app::drawn_edit::PairKind::Lengthen { l.text("Langer (mm)", "Longer (mm)") } else { l.text("Afstand (mm)", "Distance (mm)") };
            rows = rows.push(hint(name));
            rows = rows.push(crate::app::view_props::said_field(text_input("100", &e.size).on_input(Message::PairSize).size(12).padding([3, 6]), name, &e.size));
        }
        // Offset on: its distance, typed here
        if let Some(typed) = self.modeller.offset.as_ref().filter(|_| self.annotates) {
            rows = rows.push(hint(l.text("Afstand van de offset (mm)", "Offset distance (mm)")));
            rows = rows.push(crate::app::view_props::said_field(text_input("100", typed).on_input(Message::OffsetText).size(12).padding([3, 6]), l.text("Afstand van de offset (mm)", "Offset distance (mm)"), typed));
        }
        match self.mark_pick.filter(|_| self.annotates) {
            Some(MarkPick::Note(k)) if k >= self.document.view_notes(view).map_or(0, |n| n.len()) => {
                if let Some(index) = self.document.label_of_text(view, k) {
                    rows = rows.push(self.label_rows(view, index, p, l));
                }
            }
            Some(MarkPick::Image(_)) => {
                rows = rows.push(hint(l.text("Sleep de afbeelding op zijn plek; een hoek maakt hem groter of kleiner.", "Drag the image into place; a corner sizes it.")));
                rows = rows.push(tool(l.text("Afbeelding verwijderen", "Remove image"), false, Message::RemoveMark));
            }
            Some(MarkPick::Note(k)) if self.document.view_notes(view).and_then(|n| n.get(k)).is_some_and(|n| n.level) => {
                // a level mark says its height, on the basis chosen for it
                let basis = self.document.view_notes(view).and_then(|n| n.get(k)).map_or(self.document.level_basis(), |n| if self.document.reference_height().is_some() { crate::document::level_text_basis(&n.text) } else { self.document.level_basis() });
                rows = rows.push(hint(l.text("De maat zegt", "The mark says")));
                let view: Arc<str> = Arc::from(view);
                rows = rows.push(self.spot_basis_choice(p, l, basis, move |b| Message::LevelMarkBasis(view.clone(), k, b)));
                rows = rows.push(tool(l.text("Maat verwijderen", "Remove mark"), false, Message::RemoveMark));
            }
            Some(MarkPick::Note(k)) => {
                rows = rows.push(crate::app::view_props::said_field(text_input(l.text("Tekst", "Text"), &self.note_text).on_input(Message::NoteText).size(12).padding([3, 6]), l.text("Tekst", "Text"), &self.note_text));
                rows = rows.push(self.note_turn_row(view, k, p, l));
                rows = rows.push(tool(l.text("Tekst verwijderen", "Remove text"), false, Message::RemoveMark));
            }
            Some(pick @ (MarkPick::Sign(_) | MarkPick::Fill(_) | MarkPick::Crop)) => rows = rows.push(self.mark_fields(view, pick, p, l)),
            Some(MarkPick::Dimension(k)) => {
                rows = rows.push(self.dimension_value_field(view, k)).push(self.reference_controls(view, k, l));
                rows = rows.push(self.figure_rows(view, k, p, l));
                rows = rows.push(self.dimension_type_controls(view, k, p, l));
                rows = rows.push(choices(vec![tool(l.text("Andere kant", "Other side"), false, Message::FlipDimension), tool(l.text("Maat verwijderen", "Remove dimension"), false, Message::RemoveMark)]));
            }
            Some(MarkPick::Section(k)) => {
                if let Some(section) = self.document.sections().get(k) {
                    let depth = self.modeller.section_depth.clone().unwrap_or_else(|| section.depth.to_string());
                    rows = rows.push(text(section.name.clone()).size(12));
                    let (named, shown) = (l.text("Kijkdiepte (mm)", "View depth (mm)"), crate::document::shown_mm(&depth));
                    rows = rows.push(hint(named));
                    rows = rows.push(crate::app::view_props::said_field(text_input("", &shown).on_input(|s| Message::SectionDepth(crate::document::typed_mm(&s))).on_submit(Message::SectionDepthApply).size(12).padding([3, 6]), named, &shown));
                    rows = rows.push(choices(vec![
                        tool(l.text("Andere kijkrichting", "Flip direction"), false, Message::FlipSection(k)),
                        tool(l.text("Doorsnede openen", "Open section"), false, Message::OpenSection(k)),
                        tool(l.text("Doorsnede verwijderen", "Remove section"), false, Message::RemoveSection(Arc::from(section.path.as_str()))),
                    ]));
                    rows = rows.push(hint(l.text(
                        "Sleep een eind om de doorsnede te verplaatsen of te draaien; dubbelklik opent hem.",
                        "Drag an end to move or turn the section; a double click opens it.",
                    )));
                }
            }
            Some(MarkPick::Line(k)) => {
                // a line of a shape is picked with all of it, and says what it is
                use crate::document::ShapeKind;
                match self.document.shape_of(view, k).1 {
                    Some(kind) => {
                        let name = match kind {
                            ShapeKind::Polyline => DrawKind::Polyline.label(l),
                            ShapeKind::Rectangle => DrawKind::Rectangle.label(l),
                            ShapeKind::Circle => DrawKind::Circle.label(l),
                            ShapeKind::Arc => DrawKind::Arc.label(l),
                            ShapeKind::Ellipse => DrawKind::Ellipse.label(l),
                            ShapeKind::Spline if self.document.spline_at(view, k).is_some_and(|(_, s)| s.control) => DrawKind::SplineControl.label(l),
                            ShapeKind::Spline => DrawKind::Spline.label(l),
                            ShapeKind::Region | ShapeKind::Hatched(_) => DrawKind::Region.label(l),
                            ShapeKind::Mask => DrawKind::Mask.label(l),
                            ShapeKind::Group => l.text("Groep", "Group"),
                        };
                        rows = rows.push(hint(name));
                        if let Some(c) = self.document.component_of(view, k).and_then(|id| bim_library::component::item(&id)) {
                            rows = rows.push(openaec_ui::design::widgets::body(p.look, c.component.name.clone()));
                            rows = rows.push(openaec_ui::design::widgets::note(p.look, &format!("{} · {}", bim_library::component::LICENCE, c.source())));
                        }
                        if matches!(kind,ShapeKind::Circle|ShapeKind::Arc) {
                            let run=self.document.shape_of(view,k).0;
                            if let Some(c)=self.document.view_lines(view).get(run).and_then(crate::document::Circular::from_edges) {
                                rows = rows.push(text(format!("{}  {:.2} mm",l.text("Straal","Radius"),c.radius*1000.)).size(12));
                                rows = rows.push(text(format!("{}  {:.2}, {:.2} mm",l.text("Middelpunt","Center"),c.center[0]*1000.,c.center[1]*1000.)).size(12));
                            }
                        }
                        if kind == ShapeKind::Spline {
                            rows = rows.push(hint(l.text("Sleep een greep om een punt te verzetten. Dubbelklik op de kromme: een punt erbij. Dubbelklik op een greep: dat punt weg.", "Drag a grip to move a point. Double click on the curve: a point more. Double click on a grip: that point goes.")));
                        }
                        if kind.region() {
                            let fills: Vec<RegionFill> = std::iter::once(ShapeKind::Region).chain(crate::document::Hatch::ALL.map(ShapeKind::Hatched)).map(|kind| RegionFill(kind, l)).collect();
                            rows = rows.push(openaec_ui::design::widgets::select_row(p.look, l.text("Vulling", "Fill"), fills, Some(RegionFill(kind, l)), |fill| Message::ClipEdit(crate::app::drawings::clip_edit::ClipEdit::Fill(fill.0))));
                        }
                        let remove = if kind == ShapeKind::Group { l.text("Groep verwijderen", "Remove group") } else { l.text("Vorm verwijderen", "Remove shape") };
                        rows = rows.push(tool(remove, false, Message::RemoveMark));
                    }
                    None => rows = rows.push(tool(l.text("Lijn verwijderen", "Remove line"), false, Message::RemoveMark)),
                }
            }
            // a level picked: its properties come first
            None if self.picked_level_now().is_some() && self.annotates => {
                if let Some(level_rows) = self.level_properties(p, l) {
                    rows = rows.push(level_rows);
                }
            }
            None => {
                rows = rows.push(choices(vec![
                    tool(l.text("Als op blad", "As on sheet"), on_paper, Message::DrawingOnPaper(!on_paper)),
                    tool(l.text("In 3D", "In 3D"), laid, Message::ProjectView(Arc::from(view))),
                ]));
                // the Viewer only looks: how the view shows, and its export
                if self.annotates {
                    rows = rows.push(tool(l.text("Standaard maatvoering", "Standard dimensions"), false, Message::StandardDimensions(Arc::from(view))));
                }
                rows = rows.push(self.export_control(p, l));
            }
        }
        Some(container(rows).padding([2, 8]).into())
    }
}

/// How a region can be filled, by its name.
#[derive(Clone, PartialEq)]
struct RegionFill(crate::document::ShapeKind, Language);

impl std::fmt::Display for RegionFill {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use crate::document::{Hatch, ShapeKind::Hatched};
        let l = self.1;
        f.write_str(match self.0 {
            Hatched(Hatch::Diagonal) => l.text("Schuine lijnen", "Diagonal lines"),
            Hatched(Hatch::Wide) => l.text("Schuine lijnen, wijd", "Diagonal lines, wide"),
            Hatched(Hatch::Crossed) => l.text("Gekruiste lijnen", "Crossed lines"),
            Hatched(Hatch::Horizontal) => l.text("Horizontale lijnen", "Horizontal lines"),
            Hatched(Hatch::Vertical) => l.text("Verticale lijnen", "Vertical lines"),
            _ => l.text("Tint", "Shade"),
        })
    }
}
