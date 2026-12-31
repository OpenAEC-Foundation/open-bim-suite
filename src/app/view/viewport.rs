use super::*;
use openaec_ui::design::widgets as w;
use super::column;
use crate::viewport::render::Half;

/// The lines of grid lines and levels, as the scene draws them: a grid line runs on past its ends
/// to its bubbles; a level as it is.
fn datum_segments(datums: &[crate::annotations::Datum]) -> Arc<Vec<crate::viewport::render::DatumSegment>> {
    Arc::new(
        datums
            .iter()
            .flat_map(|d| {
                let line = d.drawn();
                if !line.is_curved() {
                    return vec![[line.a, line.b]];
                }
                // a curve in its own dashes: each is short enough to be drawn whole
                let points: Vec<glam::Vec3> = line.points().into_iter().map(glam::Vec3::from_array).collect();
                let mut dashes = Vec::new();
                crate::annotations::path_strokes(&points, |a, b| dashes.push([a.to_array(), b.to_array()]));
                dashes
            })
            .collect::<Vec<_>>(),
    )
}

#[easy_ext::ext(ViewportExt)]
pub impl App {
    // ---- viewport -------------------------------------------------------------------------

    /// The 3D viewport with its overlays; the shell's workspace.
    fn viewport_view(&self, p: Palette, l: Language) -> Element<'_, Message> {
        let _timing = crate::frame_log::canvas("viewport");
        let look = p.look;
        // a picture for a report or an issue: the model alone, without the cube, the grids, the
        // handles and the hints
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        let clean = self.collab.picturing();
        #[cfg(not(all(feature = "validator", not(target_arch = "wasm32"))))]
        let clean = false;
        // a film of the view: without its buttons and hints, its grid lines stay
        let filmed = self.crew.films_view();
        // the dimensions and texts of the view shown in its tab; on paper it covers the scene
        let showing = self.model.is_some() && !matches!(self.status, Status::Loading { .. });
        let marks = {
            let _timing = crate::frame_log::canvas("viewport marks");
            self.marks_layer(p, l).filter(|_| showing)
        };
        let settings = RenderSettings { covered: self.on_paper() && marks.is_some(), section: self.active_section(), ..self.scene_settings(p, clean) };
        // the grid lines and levels where the view shown draws them
        let paper_view = self.on_paper() && self.shown_view().is_some();
        // (a view that says itself how they look draws them with its marks)
        let mut datums = if clean || paper_view || self.own_look().is_some() { Vec::new() } else { self.datums() };
        // the grid lines the agents still have to draw
        let builds = self.crew.builds();
        if builds {
            datums.retain(|d| !matches!(d.kind, crate::annotations::DatumKind::Grid(i) if self.crew.grid_shown(i) < 1.0));
        }
        let segments = datum_segments(&datums);
        let profile_edit = self.editing_mesh() || self.modeller.sketch.is_some() || self.modeller.grid_edit.is_some();
        // of a file being read: the part that is in
        let part = self.preview_shown();
        let scene = shader(Viewport3D {
            model: part.map(|p| &p.model).or(self.model.as_ref()),
            visible: part.map_or(&self.visible, |p| &p.visible),
            camera: self.camera,
            settings,
            explode: self.explode_index.as_ref().filter(|_| part.is_none()),
            offsets: &self.units,
            looks: &self.unit_looks,
            drag_selects: self.drag_selects() || self.cloud_picking(),
            reaches: self.context_menu.is_none() && showing,
            cursor3d: self.has_cursor3d() && !filmed,
            buttons: self.mouse_buttons,
            hover: (self.model.is_some() || self.modeller.grid_edit.as_ref().is_some_and(|e| e.moving.is_some()) || self.measure.tool.is_some() || self.structural_hover_on() || self.edit_follows_cursor() || self.modeller.sketch.is_some() || self.modeller.grab.is_some() || self.modeller.tool.is_some() || self.modeller.grid_tool || self.copying() || self.modeller.rebar_edit.is_some() || self.modeller.rebar_on.is_some()) && !self.plane_picking,
            // a move, copy, rotation or mirror under way shows in the cursor over the view
            pointer: self.modeller.transform.as_ref().map(|t| t.kind.pointer()),
            crosshair: self.copying() || profile_edit || (self.measure.tool.is_some() && !self.plane_picking) || (self.shown_view().is_some() && (self.dimension_tool || self.note_tool)),
            structural_selected: &self.structural.selected_marks,
            structural_hovered: &self.structural.hovered_marks,
            structural_shown: self.structural.shown_marks.as_ref(),
            datum: Some(segments),
            overlay: self.overlay_lines.clone(),
            through: self.through_lines.clone(),
            patterns: self.surface_pattern_lines.clone(),
            finishes: self.finishes.clone(),
            faces: self.mesh_preview().unwrap_or_else(|| self.overlay_faces.clone()),
            caps: self.cut_faces.clone(),
            half: if self.beside.is_some() { Half::Worked } else { Half::Whole },
        })
            .width(Fill)
            .height(Fill);

        let overlay: Option<Element<'_, Message>> = match (&self.model, &self.status) {
            (_, Status::Loading { file, since, progress }) => {
                let card = loading_card(p, l, file, *since, progress, self.add_queue.len());
                // beside the part that shows already, not over it
                Some(if part.is_some() { container(card).padding(16).align_right(Fill).align_bottom(Fill).into() } else { center(card).into() })
            }
            (None, _) => Some(center(self.welcome(p)).into()),
            _ => None,
        };
        // the gestures for whatever pressed last: fingers on a phone or tablet, else the mouse
        let hint = if self.fingers {
            l.text(
                "Tik: selecteren · Eén vinger: draaien · Twee vingers: zoomen en pannen · Lang drukken: menu, en slepen: pannen",
                "Tap: select · One finger: orbit · Two fingers: zoom and pan · Long press: menu, then drag: pan",
            )
        } else if let Some(gestures) = self.modeller_gestures(l) {
            gestures
        } else {
            l.text(
                "Klik: selecteren · Rechtsklik: menu · Esc: wissen · Middelste knop: pannen · Shift + middelste of links slepen: orbit · Wiel: zoomen · F: passend · W A S D: lopen",
                "Click: select · Right click: menu · Esc: clear · Middle drag: pan · Shift + middle or left drag: orbit · Wheel: zoom · F: fit · W A S D: walk",
            )
        };
        let hint = text(if clean || filmed { "" } else { hint }).size(look.text.label).color(p.text_muted);
        // under a drawing view, as the bar under a view of the reference modeller: its scale,
        // and its crop and the frame of that, a click each
        let view_bar = self.shown_view().filter(|_| overlay.is_none() && !clean && !filmed).map(|path| {
            let switch = |label, name, on, message| w::chip(look, label, name, on, Some(message));
            let cropped = self.shown_crop().is_some();
            let framed = self.crop_shown;
            let scale = self.document.view_scale(path).map(|scale| format!("1 : {scale}")).unwrap_or_default();
            row![
                text(scale).size(look.text.label).color(p.text),
                w::with_tooltip(look, switch(l.text("Uitsnede", "Crop view"), l.text("Uitsnede", "Crop view"), cropped, Message::CropView(!cropped)), l.text("Snijdt het aanzicht bij tot zijn kader, of toont alles weer; het kader blijft bewaard", "Crops the view to its frame, or shows all of it again; the frame is kept"), None),
                w::with_tooltip(look, switch(l.text("Kader", "Crop region"), l.text("Kader van de uitsnede", "Crop region"), framed, Message::CropRegionShown(!framed)), l.text("Toont of verbergt het kader van de uitsnede; sleep een greep om het te verzetten", "Shows or hides the frame of the crop; drag a grip to move a side"), None),
            ]
            .spacing(6)
            .align_y(Center)
        });
        let hint = container(iced::widget::Column::new().spacing(4).push(view_bar).push(hint))
            .padding(8)
            .align_bottom(Fill)
            .align_left(Fill);
        let cube = (self.model.is_some() && overlay.is_none() && !clean && !filmed && !self.fixed_view()).then(|| {
            canvas(CubeOverlay { yaw: self.camera.yaw, pitch: self.camera.pitch, ortho: self.camera.ortho })
                .width(Fill)
                .height(Fill)
        });
        // under the cube and its lens button: how the model is drawn
        let style = (self.model.is_some() && overlay.is_none() && !clean && !filmed).then(|| {
            let styles = [
                Look(RenderMode::Wireframe, l.text("Draadmodel", "Wireframe")),
                Look(RenderMode::HiddenLine, l.text("Verborgen lijnen", "Hidden line")),
                Look(RenderMode::Solid, l.text("Gearceerd", "Shaded")),
                Look(RenderMode::Rendered, l.text("Gerenderd", "Rendered")),
            ];
            // solid with its edges is shaded too
            let shown = if self.mode == RenderMode::SolidEdges { RenderMode::Solid } else { self.mode };
            let picked = styles.iter().find(|s| s.0 == shown).copied();
            let pick = container(w::select_of(look, "3D", None, styles.to_vec(), picked, |s: Look| Message::Mode(s.0), w::Density::Compact)).width(STYLE_WIDTH);
            let mut controls = iced::widget::column![pick].spacing(3).align_x(iced::Alignment::End);
            if cube.is_some() {
                use openaec_ui::design::a11y::{Node, Role};
                let active = self.section_on;
                let label = l.text("Doorsnedebox", "Section box");
                let state = if active { l.text("Aan", "On") } else { l.text("Uit", "Off") };
                let line = row![
                    text(label).size(look.text.label).width(Fill),
                    text(state).size(look.text.label).font(FONT_BOLD),
                ].align_y(Center);
                let toggle = w::content_row_with(look, Node::new(Role::ToggleButton, label).selected(active), line, Some(Message::ToggleSection));
                controls = controls.push(container(toggle).width(STYLE_WIDTH)
                    .style(move |_| container::Style { background: Some(Background::Color(p.surface)), ..container::Style::default() }));
            }
            if let Some(scale) = self.shown_view().and_then(|path| self.document.view_scale(path)) {
                controls = controls.push(text(format!("1:{scale}")).size(look.text.body).color(p.text));
            }
            // under the cube in 3D; a plan or a section has no cube, and there they stand in the
            // corner, not loose where the cube would be
            let (top, right) = if cube.is_some() { (STYLE_TOP, CUBE_RIGHT - STYLE_WIDTH / 2.0) } else { (8.0, 8.0) };
            container(controls)
                .padding(iced::Padding { top, right, ..iced::Padding::ZERO })
                .align_right(Fill)
                .align_top(Fill)
        });
        // a view's tab keeps its box without the handles: its crop is set on the sheet (the box
        // around a clash or a finding keeps them, to make it larger or smaller by hand)
        let section = self.active_section().filter(|_| overlay.is_none() && self.shown_view().is_none() && !clean).map(|section| {
            canvas(SectionOverlay { section, view_proj: self.camera.view_proj(self.aspect()) }).width(Fill).height(Fill)
        });
        let plane = self.plane.zip(self.world_bounds()).filter(|_| overlay.is_none() && !self.plane_picking).map(|(plane, world)| {
            canvas(PlaneOverlay { plane, world, view_proj: self.camera.view_proj(self.aspect()) }).width(Fill).height(Fill)
        });
        let editing = self.modeller.edit.as_ref().and_then(|e| Some((e, self.modeller.model.get(e.element)?)));
        let banner = if self.modeller.rebar_edit.is_some() {
            Some(l.text("Wapeningsgebied · sluit op het beginpunt · Tab: klaar · Esc: annuleren","Reinforcement area · close at first point · Tab: finish · Esc: cancel").to_string())
        } else if let Some(hint) = self.ceiling_room_hint(l) {
            Some(hint)
        } else if let Some(hint) = self.split_hint(l) {
            Some(hint)
        } else if let Some(hint) = self.match_hint(l) {
            Some(match self.modeller.refusal {
                Some(refusal) => format!("{} · {hint}", refusal_text(refusal, l)),
                None => hint,
            })
        } else if let Some(hint) = self.ramp_hint(l) {
            Some(hint)
        } else if let Some(hint) = self.path_hint(l) {
            Some(match self.modeller.refusal {
                Some(refusal) => format!("{} · {hint}", refusal_text(refusal, l)),
                None => hint,
            })
        } else if let Some(hint) = self.grab_hint(l) {
            Some(hint)
        } else if let Some(hint) = self.curtain_hint(l) {
            Some(hint)
        } else if let Some(hint) = self.sketch_hint(l) {
            Some(hint)
        } else if let Some(hint) = self.mesh_hint(l) {
            Some(hint)
        } else if let Some((edit, element)) = editing {
            let hint = match &edit.grab {
                Some(_) if self.base_asked() => l.text("Klik het basispunt · Esc: annuleren", "Click the base point · Esc: cancel"),
                Some(g) if g.by_key => l.text("Klik: neerzetten · X, Y, Z: as · Esc: annuleren", "Click: put down · X, Y, Z: axis · Esc: cancel"),
                Some(_) => l.text("Sleep naar de nieuwe plek · X, Y, Z: as", "Drag to the new place · X, Y, Z: axis"),
                None if edit.ends => l.text("Uiteinde gekozen: sleep een pijl (één richting) of het vierkant (vrij) · klik een pijl: afstand typen · G / MV: verplaatsen · klik ernaast: loslaten", "End picked: drag an arrow (one way) or the square (freely) · click an arrow: type a distance · G / MV: move · click beside it: let go"),
                None => l.text(
                    "Sleep een punt · klik: kiezen, Ctrl: erbij · G: verplaatsen · A: alles · Tab: klaar",
                    "Drag a point · click: pick, Ctrl: add · G: move · A: all · Tab: done",
                ),
            };
            let axis = edit.grab.as_ref().and_then(|g| g.axis).map(|a| match a {
                edit::Axis::X => " · X",
                edit::Axis::Y => " · Y",
                edit::Axis::Z => " · Z",
            });
            Some(match self.modeller.refusal {
                Some(refusal) => format!("{}: {} · {}", element.name, refusal_text(refusal, l), hint),
                None => {
                    // the distance typed for the move, where one is
                    let typed = self.typed_distance().map_or_else(String::new, |t| format!(" · {t} mm"));
                    format!("{} {}: {}{}{}", l.text("Bewerken", "Editing"), element.name, hint, axis.unwrap_or(""), typed)
                }
            })
        } else if self.plane_picking {
            Some(l.text("Klik op een vlak om door te snijden · Esc: annuleren", "Click a face to cut there · Esc: cancel").to_string())
        } else if let Some(t) = &self.modeller.transform {
            let hint = self.stretch_hint(l).unwrap_or_else(|| t.kind.hint(l, t.points.len()));
            Some(match self.modeller.refusal {
                Some(refusal) => format!("{}: {} · {}", t.kind.label(l), refusal_text(refusal, l), hint),
                None if self.turns_in_3d() => {
                    let axis = match t.upright.map(|a| a.x > 0.5) {
                        Some(true) => "X",
                        Some(false) => "Y",
                        None => "Z",
                    };
                    format!("{}: {hint} · {} {axis} (X, Y, Z)", t.kind.label(l), l.text("om de as", "about the axis"))
                }
                None => format!("{}: {}{}{}", t.kind.label(l), hint, self.copy_grids_hint(l), self.array_hint(l)),
            })
        } else if let Some(hint) = self.offset_hint(l).or_else(|| self.pair_hint(l)) {
            Some(hint)
        } else if let Some(hint) = self.grid_hint(l) {
            Some(hint)
        } else if let Some(tool) = self.modeller.rebar_tool {
            let (word, hint) = (tool.label(l), tool.hint(l, self.modeller.rebar_on.is_some()));
            Some(match self.modeller.refusal {
                Some(refusal) => format!("{word}: {} · {hint}", refusal_text(refusal, l)),
                None => format!("{word}: {hint}"),
            })
        } else if let Some((tool, _)) = self.modeller.tool {
            let hint = tool.hint(l, self.modeller.points.len());
            Some(match self.modeller.refusal {
                Some(refusal) => format!("{}: {} · {}", self.placed_name(tool, tool.label(l)), refusal_text(refusal, l), hint),
                None => format!("{}: {}{}", self.placed_name(tool, tool.label(l)), hint, self.unseen_note(tool, l)),
            })
        } else if let Some(refusal) = self.modeller.refusal {
            Some(refusal_text(refusal, l).to_string())
        } else {
            self.measure.tool.map(|tool| {
                format!("{}: {} · Esc: {}", tool.label(l), tool.hint(l, self.measure.picks.len()), l.text("stoppen", "stop"))
            }).or_else(|| self.unjoined_hint(l)).or_else(|| self.select_hint(l))
        }
        .filter(|_| !filmed);
        // what a click would take, found in this view (not one the camera left)
        let view_proj = self.camera.view_proj(self.aspect());
        let hover = self.measure.hover.as_ref().filter(|h| {
            self.measure.tool.is_some_and(|t| t != Tool::Volume) && h.screen.view_proj == view_proj && self.hover_scene_holds()
        });
        // the model's labels (Rhino's text dots) on the layers that show
        #[allow(unused_mut)]
        let mut dots: Vec<(Vec3, String, Color)> = self
            .model
            .as_ref()
            .map(|m| {
                m.project
                    .dots
                    .iter()
                    .filter(|d| m.layers.iter().position(|l| l.name == d.layer).is_none_or(|i| self.visible.get(i).copied().unwrap_or(true)))
                    .map(|d| (Vec3::from_array(d.at), d.text.clone(), Color::from_rgb8(d.color[0], d.color[1], d.color[2])))
                    .collect()
            })
            .unwrap_or_default();
        // the shortest distances of the clashes looked at, in the colour of their lines
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        dots.extend(self.collab_lengths().into_iter().map(|(at, words)| (at, words, Color::from_rgb8(200, 30, 200))));
        // hidden while the model is taken apart: they belong to the model as it is
        let measures = (overlay.is_none()
            && !self.explode_on
            && (self.scene_dimensions().next().is_some() || !self.measure.results.is_empty() || !self.measure.picks.is_empty() || hover.is_some() || !dots.is_empty()))
        .then(|| {
            canvas(crate::measure::overlay::MeasureOverlay {
                dimensions: self.scene_dimensions().map(|(_, dim)| crate::measure::Measurement::from_dimension(dim))
                    .chain(self.hover_request.and_then(|(x, y, w, h)| self.measure.dimension_at(view_proj, x, y, w, h))).collect(),
                results: &self.measure.results,
                picks: &self.measure.picks,
                hover,
                tool: self.measure.tool,
                units: self.measure.units,
                language: l,
                view_proj: self.camera.view_proj(self.aspect()),
                ink: p.accent,
                label_bg: p.surface,
                label_text: p.text,
                dots,
            })
            .width(Fill)
            .height(Fill)
        });
        // (in a narrow half the words of plain selecting would cover the drawing)
        let narrow = self.beside.is_some() && self.viewport_size.0 < 480.0 && self.selecting();
        let picking = banner.filter(|_| overlay.is_none() && !narrow).map(|banner| {
            let over = container(text(banner).size(look.text.body).color(Color::WHITE))
                .padding([6, 12])
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.6))),
                    border: Border { radius: 4.0.into(), ..Default::default() },
                    ..Default::default()
                });
            // clear of the view cube, and in a plan of the choice of display and the scale
            let right = 144.0;
            container(over).padding(iced::Padding { right, ..iced::Padding::from(12) }).align_top(Fill).center_x(Fill)
        });
        // Grid heads and dimensions follow the camera on every frame, including wheel zoom.
        let moving = (self.moving_camera.is_some() || self.anim.is_some() || self.walking.any())
            && self.active_doc_tab() == 0 && !profile_edit;
        let grids = (overlay.is_none() && !datums.is_empty()).then(|| {
                canvas(crate::annotations::GridOverlay {
                    datums,
                    view_proj: self.camera.view_proj(self.aspect()),
                    fill: p.surface,
                    ink: p.text_secondary,
                    picked: self.grids_picked(),
                    edit_ends: self.modeller.grid_edit.is_some(),
                    selected_ends: self.modeller.grid_edit.as_ref().map(|e| e.selected.clone()).unwrap_or_default(),
                    locked: self.locked_shown_grids(),
                    accent: p.accent,
                    seen: if self.shown_view().is_none() && !builds { self.heads_seen.1.clone() } else { Vec::new() },
                    areas: self.picked_level_areas(),
                    dims: if builds { Vec::new() } else { self.grid_dimensions() },
                    dims_seen: if self.shown_view().is_none() { self.marks_seen.0.clone() } else { Vec::new() },
                    levels_seen: if self.shown_view().is_none() { self.marks_seen.1.clone() } else { Vec::new() },
                })
                .width(Fill)
                .height(Fill)
            });
        // the zero point of each model, over everything it could hide behind
        let zero_points = (self.show_model_origins && overlay.is_none() && !clean && !filmed).then(|| self.zero_points().into_iter().chain(self.project_origin_mark(l)).collect::<Vec<_>>()).filter(|marks| !marks.is_empty()).map(|marks| {
            canvas(origin::ZeroPoints { marks, view_proj: self.camera.view_proj(self.aspect()), ink: p.text, fill: p.surface, accent: p.accent })
                .width(Fill)
                .height(Fill)
        });
        let view_labels = (overlay.is_none() && !self.views_3d_labels.is_empty()).then(|| {
            canvas(views_in_3d::ViewLabels { labels: self.views_3d_labels.clone(), view_proj: self.camera.view_proj(self.aspect()), ink: p.text })
                .width(Fill)
                .height(Fill)
        });
        let measurements = (!self.measurements.is_empty() && overlay.is_none()).then(|| {
            canvas(crate::annotations::MeasureOverlay {
                items: &self.measurements,
                view_proj: self.camera.view_proj(self.aspect()),
                ink: p.accent,
                fill: p.surface,
                text: p.text,
            })
            .width(Fill)
            .height(Fill)
        });
        let remarks = (!self.remarks.is_empty() && overlay.is_none()).then(|| {
            canvas(crate::annotations::RemarkOverlay { items: &self.remarks, view_proj: self.camera.view_proj(self.aspect()), ink: p.accent, fill: p.surface, text: p.text })
                .width(Fill)
                .height(Fill)
        });
        let boxed = self.box_select.map(|(from, to)| canvas(crate::viewport::box_select::BoxOverlay { from, to }).width(Fill).height(Fill));
        let marks = marks.filter(|_| overlay.is_none()).map(|m| m.widget());
        let menu = self.context_menu.filter(|_| overlay.is_none()).map(|at| self.context_menu_view(p, l, at));
        // edit mode's points, else the selected element's grips: one slot, so a drag that begins on
        // a grip keeps its overlay
        let editing = self.edit_overlay(p.accent, p.surface).or_else(|| self.grip_overlay(p.accent, p.surface)).map(|o| Element::from(canvas(o).width(Fill).height(Fill)))
            // the grid line or the member picked of a curtain wall
            .or_else(|| self.curtain_part_overlay(p.accent, p.surface).map(|o| canvas(o).width(Fill).height(Fill).into()))
            // of a group, or of several elements picked: the arrows that move them
            .or_else(|| self.gizmo_overlay(p.accent).filter(|_| overlay.is_none() && !filmed).map(|o| canvas(o).width(Fill).height(Fill).into()));
        let pin = self.pin_overlay(p.accent, p.surface).filter(|_| overlay.is_none()).map(|o| canvas(o).width(Fill).height(Fill));
        let placing = self.placing_overlay(p.accent).filter(|_| overlay.is_none()).map(|o| canvas(o).width(Fill).height(Fill));
        let joins = (self.modeller.in_modeller && !moving && !builds && overlay.is_none()).then(|| self.join_marks(p.accent, p.surface)).flatten().map(|m| canvas(m).width(Fill).height(Fill));
        // the temporary dimensions of the selected wall: their lines, and a field on each
        let temp_marks = self.temp_dim_marks(p.accent).filter(|_| overlay.is_none()).map(|m| canvas(m).width(Fill).height(Fill));
        let temp_fields = self.temp_dim_fields(p).filter(|_| overlay.is_none());
        // the spaces the walls close in: their names and areas
        let space_labels = self.space_labels(p.text_secondary).filter(|_| overlay.is_none()).map(|m| canvas(m).width(Fill).height(Fill));
        let cursor3d = self.cursor3d_overlay().filter(|_| overlay.is_none() && !filmed).map(|m| canvas(m).width(Fill).height(Fill));
        let pivot = self.pivot_overlay().filter(|_| overlay.is_none() && !filmed).map(|m| canvas(m).width(Fill).height(Fill));
        // the agents at work, over all that is drawn in the view
        let agents = self.crew_overlay().filter(|_| overlay.is_none()).map(|m| canvas(m).width(Fill).height(Fill));
        let crosshair = self.crosshair_overlay().map(|m| canvas(m).width(Fill).height(Fill));
        // The labels and join marks below the grips can disappear on press.
        // Keep them in a separate stack so the edit canvas retains its drag state.
        let under_grips = stack![scene, hint]
            .push(grids)
            .push(view_labels)
            .push(zero_points)
            .push(section)
            .push(plane)
            .push(measures)
            .push(measurements)
            .push(remarks)
            .push(marks)
            // what the Modeller works with lies over a view drawn as on a sheet too, so elements
            // are picked, gripped and moved there as in the 3D view
            .push(space_labels)
            .push(cursor3d)
            .push(pivot)
            .push(crosshair)
            .push(placing)
            .push(joins)
            .push(temp_marks)
            .width(Fill)
            .height(Fill);
        // hidden elements revealed: a frame about the view in their colour says so, with what to do
        let revealing = self.reveal_hidden.then(|| {
            let [r, g, b] = suite_app::app::selecting::REVEALED;
            let ink = iced::Color::from_rgb8(r, g, b);
            let words = text(l.text("Verborgen elementen getoond · selecteer er een en kies Zichtbaar maken", "Hidden elements revealed · select one and choose Unhide")).size(look.text.body).color(iced::Color::WHITE);
            let label = container(words).padding([2, 8]).style(move |_| container::Style { background: Some(ink.into()), ..Default::default() });
            container(label).width(Fill).height(Fill).style(move |_| container::Style { border: iced::Border { color: ink, width: 3.0, radius: 0.0.into() }, ..Default::default() })
        }).filter(|_| overlay.is_none());
        stack![under_grips]
            .push(editing)
            .push(pin)
            .push(temp_fields)
            .push(self.grid_name_field(l).filter(|_| overlay.is_none()))
            .push(self.note_edit_field(p, l).filter(|_| overlay.is_none()))
            .push(self.grid_series_overlay(p, l).filter(|_| overlay.is_none()))
            .push(agents)
            .push(revealing)
            .push(boxed)
            .push(picking)
            .push(cube)
            .push(style)
            .push(menu)
            .push(overlay)
            .width(Fill)
            .height(Fill)
            .into()
    }

    /// How the scene is drawn, whichever view it is of: its section and whether something covers
    /// it are the view's own.
    fn scene_settings(&self, p: Palette, clean: bool) -> RenderSettings {
        RenderSettings {
            covered: false,
            mode: self.mode,
            grid: self.grid && !clean,
            background: srgb3(p.viewport),
            grid_minor: srgb4(p.grid_minor),
            grid_major: srgb4(p.grid_major),
            model_matrix: self.model_matrix(),
            section: None,
            plane: self.plane.zip(self.world_bounds()).map(|(p, w)| p.uniform(&w)),
            caps: self.section_fill,
            grids: (self.grids_shown() || self.levels_3d || self.picked_level_now().is_some()) && !clean,
            ambient: self.ambient,
            sun: self.sun_towards(),
            point_size: self.point_size,
            cloud_depth: self.cloud_depth,
            cloud_color: self.cloud_color,
            bounds: self.world_bounds(),
        }
    }

    /// The view beside the one worked in: what it shows, and its name at the bottom. A click on
    /// it, or the wheel, makes it the one worked in.
    fn view_beside<'a>(&'a self, p: Palette, l: Language, beside: &'a crate::app::beside::Beside) -> Element<'a, Message> {
        use crate::app::beside::Seen;
        let _timing = crate::frame_log::canvas("view beside");
        let look = p.look;
        let shows: Element<'a, Message> = match &beside.seen {
            None => Space::new().width(Fill).height(Fill).into(),
            Some(Seen::Sheet(drawing)) => crate::app::beside::sheet_canvas(drawing.clone(), p),
            Some(Seen::Scene(seen)) => {
                let size = self.viewport_size;
                let view_proj = seen.camera.view_proj(size.0 / size.1.max(1.0));
                let settings = RenderSettings { covered: seen.on_paper && seen.marks.is_some(), section: seen.section, ..self.scene_settings(p, false) };
                let scene = shader(Viewport3D {
                    model: self.model.as_ref(),
                    visible: &seen.visible,
                    camera: seen.camera,
                    settings,
                    explode: self.explode_index.as_ref(),
                    offsets: &seen.units,
                    looks: &seen.looks,
                    drag_selects: false,
                    reaches: false,
                    cursor3d: false,
                    buttons: self.mouse_buttons,
                    hover: false,
                    pointer: None,
                    crosshair: false,
                    structural_selected: &self.structural.selected_marks,
                    structural_hovered: &self.structural.hovered_marks,
                    structural_shown: self.structural.shown_marks.as_ref(),
                    datum: Some(datum_segments(&seen.datums)),
                    overlay: seen.overlay.clone(),
                    through: self.through_lines.clone(),
                    patterns: self.surface_pattern_lines.clone(),
                    finishes: self.finishes.clone(),
                    faces: seen.faces.clone(),
                    caps: seen.caps.clone(),
                    half: Half::Beside,
                })
                .width(Fill)
                .height(Fill);
                let grids = (!seen.datums.is_empty()).then(|| {
                    canvas(crate::annotations::GridOverlay {
                        datums: seen.datums.clone(),
                        view_proj,
                        fill: p.surface,
                        ink: p.text_secondary,
                        picked: self.grids_picked(),
                        edit_ends: false,
                        selected_ends: Default::default(),
                        locked: self.locked_shown_grids(),
                        accent: p.accent,
                        seen: seen.heads.clone(),
                        areas: Vec::new(),
                        dims: Vec::new(),
                        dims_seen: Vec::new(),
                        levels_seen: Vec::new(),
                    })
                    .width(Fill)
                    .height(Fill)
                });
                let labels = (!seen.labels.is_empty()).then(|| canvas(views_in_3d::ViewLabels { labels: seen.labels.clone(), view_proj, ink: p.text }).width(Fill).height(Fill));
                let marks = seen.marks.clone().map(|marks| crate::app::marks::ViewMarks { palette: p, ..marks }.widget());
                stack![scene].push(grids).push(labels).push(marks).width(Fill).height(Fill).into()
            }
        };
        let name = self.side_name(&beside.side, "3D");
        let says = format!("{name} · {}", l.text("klik om hier te werken", "click to work here"));
        let says = container(text(says).size(look.text.label).color(p.text_muted)).padding(8).align_bottom(Fill).align_left(Fill);
        let over = iced::widget::mouse_area(Space::new().width(Fill).height(Fill))
            .on_press(Message::WorkBeside)
            .on_right_press(Message::WorkBeside)
            .on_middle_press(Message::WorkBeside)
            .on_scroll(|_| Message::WorkBeside)
            .interaction(iced::mouse::Interaction::Pointer);
        stack![shows, says, over].width(Fill).height(Fill).into()
    }

    /// The right-click menu at viewport point `at`, kept inside the viewport; a click beside it
    /// closes it.
    fn context_menu_view(&self, p: Palette, l: Language, at: Vec2) -> Element<'_, Message> {
        use openaec_ui::design::command::{Shortcut, ShortcutKey};
        let key = |c: char| Shortcut { key: ShortcutKey::Char(c), ctrl: false, shift: false, alt: false }.label();
        let selected = self.has_selection();
        let own = self.modeller.key_labels.clone();
        let item = |label: &'static str, keys: &'static str, item: MenuItem, on: bool| -> Element<'static, Message> {
            // the key the user gave the function, else the one it comes with
            let id = match item {
                MenuItem::Hide => "object.hide",
                MenuItem::Isolate => "object.isolate",
                MenuItem::ShowAll => "object.show-all",
                MenuItem::RevealHidden => "object.reveal-hidden",
                MenuItem::Unhide => "object.unhide",
                MenuItem::SelectInstances => "selection.instances",
                MenuItem::SelectInstancesInView => "selection.instances-view",
                MenuItem::CreateSimilar => "key.similar",
                MenuItem::SelectLayer => "selection.layer",
                MenuItem::Undo => "edit.undo",
                _ => "",
            };
            let keys = match &own {
                Some(own) if !id.is_empty() => own.get(id).cloned().unwrap_or_default(),
                _ => keys.to_string(),
            };
            let look = p.look;
            let color = if on { p.text } else { look.color.text_disabled };
            let line = row![text(label).size(look.text.body).color(color).width(Fill), text(keys).size(look.text.label).color(p.text_muted)].spacing(24);
            w::content_row(look, label, line, false, on.then_some(Message::ContextMenu(item)))
        };
        let items = column![
            item(l.text("Verbergen in aanzicht", "Hide in view"), key('h'), MenuItem::Hide, selected),
            item(l.text("Isoleren", "Isolate"), key('i'), MenuItem::Isolate, selected),
            item(l.text("Alles tonen", "Show all"), Shortcut::ctrl_shift('h').label(), MenuItem::ShowAll, !self.hidden.is_empty()),
            item(if self.reveal_hidden { l.text("Verborgen elementen niet meer tonen", "Stop revealing hidden elements") } else { l.text("Verborgen elementen tonen", "Reveal hidden elements") }, "", MenuItem::RevealHidden, true),
            item(l.text("Zichtbaar maken", "Unhide"), "", MenuItem::Unhide, self.selection_hidden()),
            rule::horizontal(1),
            item(l.text("Alle exemplaren selecteren: in het hele project", "Select all instances: in the entire project"), "SA", MenuItem::SelectInstances, self.instance_key().is_some()),
            item(l.text("Alle exemplaren selecteren: zichtbaar in aanzicht", "Select all instances: visible in view"), "", MenuItem::SelectInstancesInView, self.instance_key().is_some()),
            item(l.text("Vergelijkbaar maken", "Create Similar"), "CS", MenuItem::CreateSimilar, self.can_create_similar()),
            item(l.text("Laag selecteren", "Select layer"), "", MenuItem::SelectLayer, !self.sel.is_empty()),
            item(l.text("Selectie opheffen", "Clear selection"), "Esc", MenuItem::ClearSelection, selected),
            rule::horizontal(1),
            item(l.text("Verwijderen", "Delete"), "Del", MenuItem::Delete, self.modeller.in_modeller && (!self.selected_modelled().is_empty() || !self.picked_modelled_grids().is_empty() || self.mark_pick.is_some())),
            item(l.text("Draaipunt hier plaatsen", "Set pivot here"), l.text("dubbelklik", "double click"), MenuItem::PivotHere, self.model.is_some()),
            item(l.text("Draaipunt opheffen", "Clear pivot"), "", MenuItem::ClearPivot, self.has_marked_pivot()),
            rule::horizontal(1),
            item(l.text("Ongedaan maken", "Undo"), Shortcut::ctrl('z').label(), MenuItem::Undo, self.can_undo()),
        ]
        .width(MENU_WIDTH);
        let menu = container(items).padding(4).style(move |_| container::Style { background: Some(Background::Color(p.surface)), ..p.overlay() });
        // at the cursor, moved in where it would stick out of the viewport
        let (w, h) = self.viewport_size;
        let x = at.x.min(w - MENU_WIDTH - 12.0).max(0.0);
        let y = at.y.min(h - MENU_HEIGHT).max(0.0);
        let beside = iced::widget::mouse_area(Space::new().width(Fill).height(Fill))
            .on_press(Message::CloseContextMenu)
            .on_right_press(Message::CloseContextMenu);
        stack![beside, container(menu).padding(Padding { top: y, left: x, ..Padding::ZERO })].width(Fill).height(Fill).into()
    }

    fn welcome(&self, p: Palette) -> Element<'_, Message> {
        let mut exts: Vec<String> = loaders::supported_extensions().iter().map(|e| format!(".{e}")).collect();
        exts.sort();
        container(
            column![
                w::heading(p.look, "Open BIM Suite", p.look.text.page_heading),
                w::body(p.look, "Rust + iced edition").color(p.accent),
                Space::new().height(8),
                w::secondary(p.look, "Open a model or drop a file on the window."),
                w::note(p.look, &exts.join("  ")),
                Space::new().height(8),
                w::button(p.look, "Open file…", w::ButtonKind::Primary, w::Density::Regular, Some(icons::OPEN), Some(Message::OpenDialog)),
            ]
            .spacing(6)
            .align_x(Center),
        )
        .padding([28, 40])
        .style(move |_| p.overlay())
        .into()
    }
}
