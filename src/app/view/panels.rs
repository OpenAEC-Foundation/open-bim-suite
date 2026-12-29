use super::*;
use openaec_ui::design::a11y::{Node, Role};
use openaec_ui::design::widgets as w;
use super::column;
use crate::loaders::ifc_facts::Facet;

#[easy_ext::ext(PanelsExt)]
pub impl App {
    // ---- panels ---------------------------------------------------------------------------

    fn layers_panel(&self, p: Palette) -> Element<'_, Message> {
        let header = panel_header(p, "Explorer", None);
        panel(p, header, self.explorer_body(p, standalone_language()), 220)
    }

    /// The explorer's Model tab, organised as Revit's project browser: one search field, the
    /// models, then collapsible groups (views by kind, schedules, sheets, rooms by level) with
    /// their counts. The layers are in the right pane, per view.
    fn model_body(&self, p: Palette, l: Language) -> Element<'static, Message> {
        let Some(model) = &self.model else {
            return w::empty_note(p.look, l.text("Geen model geopend", "No model loaded"));
        };
        let look = p.look;
        let query = self.layer_filter.to_lowercase();
        let searching = !query.is_empty();
        let hit = |s: &str| !searching || s.to_lowercase().contains(&query);
        let indent = |content: Element<'static, Message>| -> Element<'static, Message> {
            container(content).padding(Padding { top: 0.0, right: 0.0, bottom: 0.0, left: 14.0 }).width(Fill).into()
        };
        let subheader = |label: &str| -> Element<'static, Message> {
            container(text(label.to_uppercase()).size(look.text.label).font(FONT_BOLD).color(p.group_label))
                .padding(Padding { top: 6.0, right: 0.0, bottom: 2.0, left: 20.0 })
                .into()
        };
        let mut body = column![].spacing(1);

        let add = w::icon_button(look, icons::ADD, 24.0, false, l.text("Model toevoegen", "Add model"), Some(Message::AddDialog));
        body = body.push(list_header(p, l.text("Modellen", "Models"), self.models.len(), None, Some(add)));
        // what a model holds lies under it: its views, schedules, sheets, legends and levels. The
        // scene is the models one after the other, so each has its run of them
        let (mut views_from, mut sheets_from, mut drafts_from, mut rooms_from) = (0, 0, 0, 0);
        // the schedules are those of the first Revit model
        let with_schedules = self.models.iter().position(|e| e.model.format.contains("Revit")).unwrap_or(0);
        for (i, entry) in self.models.iter().enumerate() {
            let (shown, picked) = (entry.visible, self.picked_model == Some(i));
            let open = !self.closed_models.contains(&i) || searching;
            let own = &entry.model;
            let views = views_from..(views_from + own.views.len()).min(model.views.len());
            let sheets = sheets_from..sheets_from + own.project.sheets.len();
            let drafts = drafts_from..drafts_from + own.project.drafts.len();
            let rooms = rooms_from..(rooms_from + own.project.rooms.len()).min(model.project.rooms.len());
            (views_from, sheets_from, drafts_from, rooms_from) = (views.end, sheets.end, drafts.end, rooms.end);

            let shows = Node::new(Role::ToggleButton, format!("{} {}", l.text("Zichtbaarheid", "Visibility"), own.file_name())).checked(shown);
            let eye = w::icon_button_with(look, if shown { icons::EYE } else { icons::EYE_OFF }, 24.0, false, shows, Some(Message::ModelVisible(i, !shown)));
            let mut label = column![
                text(own.file_name()).size(look.text.body).font(FONT_BOLD).color(if shown { p.text } else { look.color.text_disabled })
                    .wrapping(Wrapping::WordOrGlyph),
                text(own.format.clone()).size(look.text.label).color(p.text_secondary),
            ].spacing(0).width(Fill);
            // how far the model is moved and turned against its file: the correction lives here
            if let Some(offset) = crate::app::origin::offset_text(&entry.placed, l) {
                label = label.push(text(offset).size(look.text.label).color(p.accent).wrapping(Wrapping::WordOrGlyph));
            }
            let node = Node::new(Role::Button, own.file_name()).selected(picked).expanded(open);
            let name = w::content_row_with(look, node, row![w::fold_arrow(look, open), label].spacing(6).align_y(Center), Some(Message::PickModel(i)));
            body = body.push(row![eye, name].spacing(2).align_y(Center));
            // its file was written since: read it again
            if self.newer_file(i) {
                let said = text(l.text("Nieuwere versie op schijf", "Newer version on disk")).size(look.text.label).color(p.accent).width(Fill);
                let read = w::button(look, l.text("Bijwerken", "Update"), w::ButtonKind::Secondary, w::Density::Compact, None, Some(Message::RereadModel(i)));
                body = body.push(row![said, read].spacing(6).align_y(Center).padding(Padding { top: 0.0, right: 4.0, bottom: 2.0, left: 46.0 }));
            }
            if !open {
                continue;
            }
            let mut inner = column![].spacing(1);

            // views: in the folders of the file's browser when it has them, else by kind
            if !views.is_empty() {
                let kinds = [
                    (ViewKind::ThreeD, l.text("3D-aanzichten", "3D views")),
                    (ViewKind::Plan, l.text("Plattegronden", "Floor plans")),
                    (ViewKind::Section, l.text("Doorsneden", "Sections")),
                    (ViewKind::Elevation, l.text("Aanzichten", "Elevations")),
                    (ViewKind::Detail, l.text("Details", "Details")),
                ];
                // the folders of each view under the browser organization chosen (none: by kind),
                // or none where it leaves the view out
                let orders = &own.project.view_orders;
                let order = match self.view_order.as_deref() {
                    Some("") => None,
                    Some(name) => orders.iter().position(|o| o.name == name).or(own.project.view_order),
                    None => own.project.view_order,
                };
                let start = views.start;
                let folders: Vec<Option<Vec<String>>> = views.clone()
                    .map(|v| match order {
                        Some(k) => orders[k].folders.get(v - start).cloned().unwrap_or(Some(Vec::new())),
                        None => Some(Vec::new()),
                    })
                    .collect();
                let folder_of = |v: usize| -> &[String] { folders[v - start].as_deref().unwrap_or(&[]) };
                let listed: Vec<usize> = views.clone()
                    .filter(|&v| folders[v - start].is_some())
                    .filter(|&v| hit(&model.views[v].name) || model.views[v].level.as_deref().is_some_and(|lv| hit(lv)) || folder_of(v).iter().any(|f| hit(f)))
                    .collect();
                let unfolded = self.explorer_open[0] || searching;
                inner = inner.push(group_header(p, l.text("Weergaven", "Views"), Some("beta"), listed.len(), unfolded, Message::ToggleExplorer(0)));
                // which way to order them: each organization of the file's browser, or by kind
                if unfolded && !orders.is_empty() {
                    let by_kind = l.text("Op soort", "By kind");
                    let mut choices = vec![OrderChoice(by_kind.to_string(), String::new())];
                    for o in orders {
                        if !choices.iter().any(|c| c.1 == o.name) {
                            choices.push(OrderChoice(o.name.clone(), o.name.clone()));
                        }
                    }
                    let picked = match order {
                        Some(k) => choices.iter().find(|c| c.1 == orders[k].name).cloned(),
                        None => choices.first().cloned(),
                    };
                    let row = w::select_row(look, l.text("Ordenen", "Order"), choices, picked, |c: OrderChoice| Message::ViewOrder(Some(c.1)));
                    inner = inner.push(container(row).padding(Padding { top: 2.0, right: 4.0, bottom: 4.0, left: 14.0 }).width(Fill));
                }
                // a view's row, set in as deep as its folder lies
                let item = |v: usize, depth: usize| -> Element<'static, Message> {
                    let open = w::list_row(look, &model.views[v].name, self.active_view == Some(v), Some(Message::ApplyView(v)));
                    container(open).padding(Padding { top: 0.0, right: 0.0, bottom: 0.0, left: 14.0 + 10.0 * depth as f32 }).width(Fill).into()
                };
                if unfolded && listed.iter().any(|&v| !folder_of(v).is_empty()) {
                    let mut ordered = listed.clone();
                    ordered.sort_by(|&a, &b| (folder_of(a), &model.views[a].name).cmp(&(folder_of(b), &model.views[b].name)));
                    // a folder by its path; an outer folder starts open, those in it closed, and a
                    // search opens them all
                    let key = |folder: &[String]| folder.join("\u{1f}");
                    let unfolds = |folder: &[String]| searching || (folder.len() == 1) != self.folded.contains(&key(folder));
                    let mut last: &[String] = &[];
                    for v in ordered {
                        let folder = folder_of(v);
                        // how far down this view shows: as long as every folder above is open
                        let shown = (0..folder.len()).take_while(|&d| unfolds(&folder[..=d])).count();
                        // the folders this view opens: those it does not share with the one before
                        let shared = folder.iter().zip(last).take_while(|(a, b)| a == b).count();
                        for (depth, name) in folder.iter().enumerate().skip(shared).take_while(|(depth, _)| *depth <= shown) {
                            let open = unfolds(&folder[..=depth]);
                            let title = if depth == 0 { name.to_uppercase() } else { name.clone() };
                            let header = w::expander(look, &title, None, None, open, Message::ToggleFolder(key(&folder[..=depth])));
                            inner = inner.push(container(header).padding(Padding { top: if depth == 0 { 3.0 } else { 0.0 }, right: 0.0, bottom: 0.0, left: 10.0 + 10.0 * depth as f32 }).width(Fill));
                        }
                        last = folder;
                        if shown == folder.len() {
                            inner = inner.push(item(v, folder.len()));
                        }
                    }
                } else if unfolded {
                    for (kind, label) in kinds {
                        let items: Vec<usize> = listed.iter().copied().filter(|&v| model.views[v].kind == kind).collect();
                        if items.is_empty() {
                            continue;
                        }
                        inner = inner.push(subheader(label));
                        for v in items {
                            inner = inner.push(item(v, 0));
                        }
                    }
                }
            }

            if i == with_schedules {
                inner = self.schedules_group(p, l, &query, inner);
            }
            // (the sheets are listed at once; the header alone stands in for a file without any yet)
            if self.reads_drawings(own) && sheets.is_empty() {
                let tag = l.text("leest…", "reading…");
                inner = inner.push(group_header(p, l.text("Tekenbladen", "Sheets"), Some(tag), 0, false, Message::ToggleExplorer(4)));
            }
            inner = self.sheets_group(p, l, &query, sheets, inner);
            inner = self.drafts_groups(p, l, &query, drafts, inner);

            // the levels, low to high, each with its rooms; then the rooms without a level
            let levels = &own.project.levels;
            let own_rooms = &model.project.rooms[rooms];
            if !levels.is_empty() || !own_rooms.is_empty() {
                let listed: Vec<&crate::model::Room> = own_rooms
                    .iter()
                    .filter(|r| hit(&r.name) || hit(&r.number) || r.extra.iter().any(|(_, v)| hit(v)))
                    .collect();
                let unfolded = self.explorer_open[1] || searching;
                inner = inner.push(group_header(p, l.text("Niveaus", "Levels"), None, levels.len(), unfolded, Message::ToggleExplorer(1)));
                if unfolded {
                    let mut groups: Vec<Option<String>> = levels.iter().map(|(n, _)| Some(n.clone())).collect();
                    groups.push(None);
                    for level in groups {
                        let items: Vec<&&crate::model::Room> = listed.iter().filter(|r| r.level == level).collect();
                        // while searching only the levels with a room that is found
                        if items.is_empty() && (level.is_none() || searching) {
                            continue;
                        }
                        inner = inner.push(subheader(level.as_deref().unwrap_or(l.text("Zonder niveau", "No level"))));
                        for r in items {
                            let extra = r.extra.iter().map(|(_, v)| v.as_str()).collect::<Vec<_>>().join(" · ");
                            let item = row![
                                text(r.number.clone()).size(look.text.label).color(p.text_muted).width(30),
                                column![text(r.name.clone()).size(look.text.body).color(p.text).wrapping(Wrapping::WordOrGlyph)]
                                    .push((!extra.is_empty()).then(|| text(extra).size(look.text.label).color(p.text_muted).wrapping(Wrapping::WordOrGlyph)))
                                    .width(Fill),
                            ]
                            .spacing(4)
                            .padding([2, 6]);
                            inner = inner.push(indent(item.into()));
                        }
                    }
                }
            }
            // under its model, set in
            body = body.push(container(inner).padding(Padding { top: 0.0, right: 0.0, bottom: 4.0, left: 12.0 }).width(Fill));
        }

        let search = w::text_field(look, l.text("Zoeken in verkenner…", "Search explorer…"), &self.layer_filter, Some(Message::LayerFilter), w::Density::Regular, None);
        let id = iced::widget::Id::new("explorer");
        let list = scrollable(body.padding(Padding { top: 0.0, right: 4.0, bottom: 8.0, left: 0.0 })).id(id.clone()).height(Fill).spacing(4);
        // a finger drags the list, also where it starts on a row
        column![search, crate::swipe::swipe(id, false, list)]
            .spacing(8)
            .into()
    }

    fn properties_panel(&self, p: Palette) -> Element<'_, Message> {
        let header = panel_header(p, "Properties", None);
        panel(p, header, self.properties_body(p, standalone_language()), 290)
    }

    /// The right pane's Properties tab: the view shown, project data, the section box, the file,
    /// its geometry and its bounds when nothing is selected, else what is selected or placed alone.
    /// Labels and values share the width 2 : 3 and wrap, so long words never run into each other.
    /// `sketch_on_ribbon`: the ribbon has the tools of the open sketch, else they stand here.
    fn properties_tab(&self, p: Palette, l: Language, sketch_on_ribbon: bool) -> Element<'static, Message> {
        // Docs shown: the project folder and the picked document, also without a model
        if let Some(docs) = self.docs_properties(p, l) {
            return docs;
        }
        let look = p.look;
        // the sketch open: its tools where the ribbon does not show them, and the options of the
        // tool that is on; on top, as what is drawn with
        let tools = self.sketch_tools(p, l).filter(|_| !sketch_on_ribbon);
        let options = self.sketch_options(p, l);
        let sketch = (tools.is_some() || options.is_some()).then(|| column![w::section_title(look, l.text("Schets", "Sketch"))].push(tools).push(options).push(rule::horizontal(1)).spacing(5));
        let Some(model) = &self.model else {
            let none = w::empty_note(look, l.text("Open een model om de eigenschappen te zien", "Open a model to see its properties"));
            return sketch.map_or(none, Into::into);
        };
        let mut content = column![].spacing(5).padding(Padding { top: 0.0, right: 6.0, bottom: 8.0, left: 0.0 });
        let section = |title: &str| -> Element<'static, Message> {
            w::section_title(look, title)
        };
        let prop = |k: &str, v: String| prop_row(p, k.to_string(), v);
        // the Grid tool: a straight line or a curved one
        if let Some(rows) = self.grid_tool_options(p, l) {
            content = content.push(section(l.text("Stramienas", "Grid axis"))).push(rows).push(rule::horizontal(1));
        }
        // the spacings of a series of grid lines, asked for by the plus: on top, to type at once
        if let Some(rows) = self.grid_series_options(p, l) {
            content = content.push(section(l.text("Reeks stramienen", "Series of grid lines"))).push(rows).push(rule::horizontal(1));
        }

        content = content.push(sketch);
        // the mesh being edited: what of it is picked, and its sizes
        if let Some((edit, mesh)) = self.modeller.edit.as_ref().and_then(|e| Some((e, e.mesh.as_ref()?))) {
            content = content.push(section(l.text("Geometrie", "Geometry"))).push(self.mesh_tools(p, l))
                .push(prop(l.text("Punten", "Vertices"), mesh.points.len().to_string()))
                .push(prop(l.text("Randen", "Edges"), mesh.edges.len().to_string()))
                .push(prop(l.text("Driehoeken", "Triangles"), mesh.triangles().to_string()));
            if let [i] = edit.picked[..] {
                let at = mesh.points[i] + edit.grab.as_ref().map_or(glam::DVec3::ZERO, |g| g.delta);
                content = content.push(prop("X / Y / Z (m)", format!("{:.3} / {:.3} / {:.3}", at.x, at.y, at.z)));
            }
            content = content.push(rule::horizontal(1));
        }

        // the project data of the model picked in the explorer
        let picked = self.picked_model.and_then(|i| self.models.get(i));
        let pd = picked.map_or(&model.project, |e| &e.model.project);
        let picked_entry = picked;
        let picked = picked.is_some();
        let drawn = self.drawn_properties(p, l);
        if let Some((visibility, results)) = self.analysis_properties(p, l) {
            content = content.push(section(l.text("Zichtbaarheid", "Visibility"))).push(visibility).push(rule::horizontal(1));
            content = content.push(section(l.text("Resultaten", "Results"))).push(results).push(rule::horizontal(1));
        }
        if let Some(field) = self.field_properties(p, l) {
            content = content.push(section(l.text("Veld", "Field"))).push(field).push(rule::horizontal(1));
        }
        // the type of what is selected, or of what the tool on places: one selector for everything
        // (area reinforcement picked has none: that of its slab would be taken for its own)
        let own_type = self.picked_area().is_none();
        if let Some(rows) = self.sheet_type_selector(p, l).or_else(|| self.type_selector(p, l)).filter(|_| own_type) {
            content = content.push(section(l.text("Type", "Type"))).push(rows).push(rule::horizontal(1));
        }
        // a tool on: its sizes and settings, right under its type and before those of the view
        if let Some(rows) = self.placement_bar(p, l).filter(|_| self.modeller.rehosting.is_none() && self.modeller.draining.is_none()) {
            let name = self.modeller.tool.map_or("", |(t, _)| self.placed_name(t, t.label(l)));
            content = content.push(section(name)).push(rows).push(rule::horizontal(1));
        }
        if let Some(rows) = self.rebar_bar(l) { content = content.push(rows); }
        // something picked, or a tool on that places something: the pane is about that alone, and
        // what is of the view or the whole model stands there when nothing is
        let picks = self.selected.is_some() || !self.structural.selected.is_empty() || self.picked_grid.is_some() || drawn.is_some() || self.mark_pick.is_some();
        let places = self.modeller.tool.is_some() || self.modeller.grid_tool || self.modeller.sketch.is_some() || self.modeller.edit.is_some();
        if !picks {
            if let Some(view) = self.view_properties(p, l) {
                content = content.push(section(l.text("Weergave", "View"))).push(view).push(rule::horizontal(1));
            }
            // the design options and variants of the modelled project
            if let Some(rows) = self.options_panel(p, l) {
                content = content.push(section(if self.modeller.options_ui.shown { l.text("Project", "Project") } else { l.text("Ontwerpopties", "Design options") })).push(rows).push(rule::horizontal(1));
            }
            if let Some(entry) = picked_entry {
                content = content.push(section(l.text("Nulpunt", "Zero point")));
                if self.annotates {
                    content = content.push(self.origin_section(p, l, entry));
                } else {
                    content = content.push(w::note(look, l.text(
                        "Alleen-lezen. Bewerk de positie in Modeller.",
                        "Read-only. Edit model placement in Modeller.",
                    )))
                        .push(prop(l.text("Discipline", "Discipline"), entry.discipline.clone()))
                        .push(prop(l.text("Partij", "Party"), entry.party.clone()))
                        .push(prop(l.text("Model verplaatst (m)", "Model moved (m)"), format!("{:.3}", entry.placed.moved)))
                        .push(prop(l.text("Model gedraaid (°)", "Model turned (°)"), format!("{:.3}", entry.placed.turned)))
                        .push(prop(l.text("Nulpunt in model (m)", "Zero point in model (m)"), format!("{:.3}", entry.placed.zero)));
                    if let Some(report) = self.placement_section(look, l, self.picked_model) {
                        content = content.push(report);
                    }
                }
                content = content.push(rule::horizontal(1));
            }
            if picked && !pd.info.is_empty() {
                content = content.push(section(l.text("Project", "Project")));
                for (k, v) in &pd.info {
                    let label = match k.as_str() {
                        "number" => l.text("Projectnummer", "Project number"),
                        "name" => l.text("Projectnaam", "Project name"),
                        "client" => l.text("Opdrachtgever", "Client"),
                        "status" => l.text("Status", "Status"),
                        other => info_label(other, l),
                    };
                    content = content.push(prop(label, info_value(v, l)));
                }
                content = content.push(rule::horizontal(1));
            }
            // the levels are not listed here: they have their own tab in the explorer
            if picked && !pd.phases.is_empty() {
                content = content
                    .push(section(l.text("Fasen", "Phases")))
                    .push(text(pd.phases.join(" → ")).size(look.text.body).color(p.text).wrapping(Wrapping::WordOrGlyph))
                    .push(rule::horizontal(1));
            }
        }

        // what is picked in a legend or drafting view
        for (title, rows) in drawn.into_iter().flatten() {
            content = content.push(section(&title)).push(rows).push(rule::horizontal(1));
        }

        // the IFCX file shown: what it is, its views and its search
        if let Some(rows) = self.ifc_properties(p, l) {
            content = content.push(section("IFCX")).push(rows).push(rule::horizontal(1));
        }
        // the angle of a turn under way
        if let Some(rows) = self.turn_options(p, l) {
            content = content.push(section(l.text("Draaien", "Rotate"))).push(rows).push(rule::horizontal(1));
        }
        // the connectors to pick from
        if let Some(rows) = self.connector_list(p, l) {
            content = content.push(section(l.text("Verbinding kiezen", "Pick a connector"))).push(rows).push(rule::horizontal(1));
        }
        // the Cover tool on: the cover it gives the face that is clicked
        if let Some(rows) = self.cover_bar(p, l) {
            content = content.push(section(l.text("Dekking", "Cover"))).push(rows).push(rule::horizontal(1));
        }
        // a sheet of the file: its export
        if self.active_sheet.is_some() && self.active_doc_sheet.is_none() {
            content = content.push(section(l.text("Tekening", "Drawing"))).push(container(self.export_control(p, l)).padding([2, 8])).push(rule::horizontal(1));
        }
        // a schedule's table shows: the export of the schedules
        if self.schedule_export_shown() {
            content = content.push(section(l.text("Staten", "Schedules")));
            if let Some(own) = self.own_schedule_pane(p, l).filter(|_| self.annotates) {
                content = content.push(own);
            }
            content = content.push(self.schedule_export_control(p, l)).push(rule::horizontal(1));
        }
        // the view shown: how it shows, what a tool on waits for, or what is picked on it
        // a level picked in 3D
        if let Some(rows) = self.level_properties(p, l).filter(|_| self.shown_view().is_none() && self.modeller.in_modeller) {
            content = content.push(section(l.text("Niveau", "Level"))).push(iced::widget::container(rows).padding([2, 8])).push(rule::horizontal(1));
        }
        if let Some(rows) = self.view_mark_properties(p, l) {
            content = content.push(section(l.text("Tekening", "Drawing"))).push(rows).push(rule::horizontal(1));
        }

        // the sheet shown: its paper and views, or what is picked on it
        if let Some(rows) = self.sheet_properties(p, l) {
            let fit = w::button(look, l.text("Passend", "Fit sheet"), w::ButtonKind::Secondary, w::Density::Compact, Some(crate::b2::small("view.fit")), Some(Message::Fit));
            content = content.push(section(l.text("Blad", "Sheet"))).push(container(fit).padding([2, 8])).push(rows).push(rule::horizontal(1));
        }

        // a modelled element's definition, typed in
        if let Some(rows) = self.element_properties(p, l) {
            content = content.push(section(l.text("Definitie", "Definition"))).push(rows).push(rule::horizontal(1));
        }
        // what the project asks of their kind
        if let Some(rows) = self.asked_rows(p, l) {
            content = content.push(section(l.text("Gevraagd door het project", "Asked by the project"))).push(rows).push(rule::horizontal(1));
        }
        // the circuit that feeds them, or the circuits of a board
        if let Some(rows) = self.circuit_rows(p, l) {
            content = content.push(section(l.text("Elektra", "Electrical"))).push(rows).push(rule::horizontal(1));
        }
        // what the colours of the ducts and the pipes stand for
        if let Some(rows) = self.run_colour_rows(p, l) {
            content = content.push(section(l.text("Kleuren installatie", "Colours of the services"))).push(container(rows).padding([2, 8])).push(rule::horizontal(1));
        }
        // the phase they are made in and the one they go in
        if let Some(rows) = self.phase_rows(p, l) {
            content = content.push(section(l.text("Bouwfase", "Building phase"))).push(rows).push(rule::horizontal(1));
        }
        // the loads of the floors selected
        if let Some(rows) = self.floor_load_rows(p, l) {
            content = content.push(section(l.text("Belasting", "Load"))).push(rows).push(rule::horizontal(1));
        }
        // several connectors: their sizes together
        if let Some(rows) = self.connectors_together(p, l) {
            content = content.push(section(l.text("Definitie", "Definition"))).push(rows).push(rule::horizontal(1));
        }
        // the design option the selected elements belong to
        if let Some(rows) = self.option_of_selection(p, l) {
            content = content.push(section(l.text("Ontwerpoptie", "Design option"))).push(rows).push(rule::horizontal(1));
        }

        if let Some(rows) = self.space_properties(p, l) {
            content = content.push(section(l.text("Definitie", "Definition"))).push(container(rows).padding([2, 8])).push(rule::horizontal(1));
        }

        // what the project says of an object of a linked file
        if let Some((_, Some(id))) = self.selected {
            if let Some(rows) = self.metadata_panel(id, p, l) {
                content = content.push(section(l.text("Projectgegevens", "Project data"))).push(container(rows).padding([2, 8])).push(rule::horizontal(1));
            }
        }

        // the selection
        if let Some((li, element)) = self.selected {
            let mut props = element.map(|id| model.element_props(id)).unwrap_or_default();
            props.retain(|(key,_)| key != crate::scene::members::SWEEP && key != "SourceFrame");
            let sounding = props.iter().any(|(k, v)| k == "Objecttype" && v == "Sondering (CPT)");
            content = content.push(section(if sounding { l.text("Sondering", "Cone penetration test") } else { l.text("Selectie", "Selection") }));
            if self.sel.len() > 1 {
                let count = format!("{} {}", self.sel.len(), l.text("elementen geselecteerd", "elements selected"));
                content = content.push(container(w::secondary(look, count)).padding([2, 8]));
            }
            // a floor, roof or zone: its outline opens as a sketch (Tab does the same)
            if element.is_some() && self.modeller.sketch.is_none() && self.sel.len() <= 1 {
                if self.has_sketch_selection() {
                    let edit = w::button(look, l.text("Schets bewerken", "Edit sketch"), w::ButtonKind::Secondary, w::Density::Compact, None, Some(Message::SketchEdit));
                    content = content.push(container(edit).padding([2, 8]));
                }
            }
            // a modelled element's definition is kept for the file, not shown
            let source = |key: &str| props.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
            let parameters = source("SourceDocument").zip(source("SourceElementId")).and_then(|(key,id)| {
                let data = model.project.components.iter().find(|d| d["key"].as_str()==Some(&key))?;
                Some((data.as_ref(),id))
            });
            // (an element of an IFCX file has its class under both names)
            let class_twice = source("IfcType").is_some_and(|class| source("Class") == Some(class));
            props.retain(|(k, _)| !(class_twice && k == "Class") && !matches!(k.as_str(), crate::export::ifcx::DEFINITION | crate::export::ifcx::DERIVED |
                crate::scene::members::SWEEP | "SourceDocument" | "SourceFrame"));
            if props.is_empty() {
                props.push(("category".into(), model.layers[li].name.clone()));
                if let Some(id) = element {
                    props.push(("id".into(), id.to_string()));
                }
            }
            // the order Revit's properties palette uses, unknown keys after
            props.sort_by_key(|(k, _)| PROP_ORDER.iter().position(|o| o.0 == k).unwrap_or(PROP_ORDER.len()));
            // what its IFC file says besides: the attributes with these, the rest under headings
            let mut facts = element.map(|id| self.element_facts(id)).unwrap_or_default();
            facts.retain(|f| {
                if f.facet != Facet::Attributes {
                    return true;
                }
                let more: Vec<(String, String)> = f.rows.iter().filter(|(k, _)| k != "Class" && !props.iter().any(|(own, _)| own == k)).cloned().collect();
                props.extend(more);
                false
            });
            if sounding {
                const ORDER: &[&str] = &["Name", "RD X [m]", "RD Y [m]", "Maaiveld [m NAP]", "Einddiepte gecorrigeerd [m]", "Meetregels", "Bron"];
                props.retain(|(k, _)| !matches!(k.as_str(), "GEF (bronbestand)" | "SHA-256 GEF" | "Diepte-intervallen (NAP, qc, RGB)" | "Class" | "Path" | "Id" | "Objecttype" | "Laag"));
                props.sort_by_key(|(k, _)| ORDER.iter().position(|key| *key == k).unwrap_or(ORDER.len()));
            }
            for (k, v) in props {
                let label = property_label(&k, l);
                if element.is_none() || sounding {
                    content = content.push(prop_row(p, label, v));
                    continue;
                }
                // every element with this value, one click away
                let name = format!("{} {label}", l.text("Selecteer op", "Select by"));
                let pick = w::icon_button(look, crate::b2::small("view.fit-selection"), 20.0, false, &name, Some(Message::SelectWhere(k.clone(), v.clone())));
                let pick = w::with_tooltip(look, pick, l.text("Alles met deze waarde selecteren", "Select all with this value"), None);
                content = content.push(row![container(prop_row(p, label, v)).width(Fill), pick].spacing(2).align_y(Center));
            }
            content = content.push(rule::horizontal(1));
            for f in facts {
                let made = format!("{} · {}", l.text("Materiaal", "Material"), f.name);
                let title = match f.facet {
                    Facet::Attributes => l.text("Kenmerken", "Attributes"),
                    Facet::Type => l.text("Type", "Type"),
                    Facet::Classification => l.text("Classificatie", "Classification"),
                    Facet::Material if f.name.is_empty() => l.text("Materiaal", "Material"),
                    Facet::Material => made.as_str(),
                    Facet::PartOf => l.text("Onderdeel van", "Part of"),
                    Facet::PropertySet | Facet::Quantities => f.name.as_str(),
                };
                content = content.push(section(title));
                for (k, v) in f.rows {
                    let said = match v.as_str() {
                        "true" => l.text("Ja", "Yes").to_string(),
                        "false" => l.text("Nee", "No").to_string(),
                        _ => v,
                    };
                    content = content.push(prop_row(p, property_label(&k, l), said));
                }
                content = content.push(rule::horizontal(1));
            }
            if let Some((data, id)) = parameters.filter(|_| self.sel.len() == 1) {
                let record = &data["elements"][&id];
                let key = record["symbol"].as_u64().map(|n| n.to_string()).unwrap_or_default();
                let mut type_data = data["types"][&key].clone();
                let mut rows = type_data["parameters"].as_array().cloned().unwrap_or_default();
                if let Some(symbol) = record["symbol"].as_u64() {
                    for set in data["typeValues"].as_array().into_iter().flatten().filter(|v| v["type"].as_u64() == Some(symbol)) {
                        for r in set["rows"].as_array().into_iter().flatten() {
                            if rows.iter().any(|v| v["id"] == r["id"]) { continue; }
                            let id = r["id"].to_string();
                            if data["definitions"][&id]["name"].is_null() && data["parameterNames"][&id].is_null() { continue; }
                            let kind = if r["text"].as_str().is_some_and(|s| !s.is_empty()) { "text" }
                                else if r["element"].as_i64().is_some_and(|v| v > 0) { "element" }
                                else if r["integer"].as_i64().is_some_and(|v| v != 0) { "integer" }
                                else { "number" };
                            rows.push(serde_json::json!({"id": r["id"], "value": {(kind): r[kind]}}));
                        }
                    }
                }
                if !rows.is_empty() { type_data["parameters"] = rows.into(); }
                for (title, values) in [
                    (l.text("Bronwaarden exemplaar", "Source instance values"), record),
                    (l.text("Bronwaarden type", "Source type values"), &type_data),
                ] {
                    let Some(rows) = values["parameters"].as_array().filter(|v| !v.is_empty()) else {continue};
                    content = content.push(section(title));
                    for r in rows {
                        let id = r["id"].to_string();
                        let name = data["definitions"][&id]["name"].as_str()
                            .or_else(|| data["parameterNames"][&id].as_str()).map(str::to_string)
                            .unwrap_or_else(|| format!("#{id}"));
                        let Some((kind,value)) = r["value"].as_object().and_then(|m| m.iter().next()) else {continue};
                        let shown = match kind.as_str() {
                            "element" => format!("#{value}"),
                            "number" => {
                                let spec = data["definitions"][&id]["spec"].as_str().unwrap_or_default();
                                let n = value.as_f64().unwrap_or_default();
                                if spec.contains(":length-") && data["units"]["length"] == "ft" {format!("{} mm", crate::document::fixed_number(n * 304.8, 2))}
                                else if spec.contains(":angle-") && data["units"]["angle"] == "rad" {format!("{:.2}°",n.to_degrees())}
                                else { value.to_string() }
                            },
                            _ => value.as_str().map(str::to_string).unwrap_or_else(||value.to_string()),
                        };
                        content = content.push(prop_row(p, name, shown));
                    }
                }
            }
            // the documents of the project folder that are about this element (Docs)
            if let Some(documents) = element.and_then(|id| self.docs_of_element(p, l, id)) {
                content = content.push(section(l.text("Documenten", "Documents"))).push(documents).push(rule::horizontal(1));
            }
        }

        // the picked grid line
        if let Some(grid) = self.grid_properties(p, l) {
            content = content.push(section(l.text("Stramien", "Grid"))).push(grid).push(rule::horizontal(1));
        }

        // structural objects: properties built from the document
        if let Some(&id) = self.structural.selected.first() {
            content = content.push(section(l.text("Selectie", "Selection")));
            if self.structural.selected.len() > 1 {
                content = content.push(prop(l.text("Geselecteerd", "Selected"), self.structural.selected.len().to_string()));
            }
            for (k, v) in model.element_props(id) {
                content = content.push(prop_row(p, k, v));
            }
            content = content.push(rule::horizontal(1));
        }

        // the measurements
        if self.measure.tool.is_some() || !self.measure.results.is_empty() || self.scene_dimensions().next().is_some() {
            content = content.push(self.measurements_body(p, l)).push(rule::horizontal(1));
        }

        // the section box
        if let (Some(s), true, Some(world)) = (self.section, self.section_on && !picks && !places, self.world_bounds()) {
            let r = s.local_bounds(&world);
            content = content.push(section(l.text("Doorsnedebox", "Section box")));
            for (axis, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                let span = (r.max[axis] - r.min[axis]).max(1e-6);
                for is_min in [true, false] {
                    let v = if is_min { s.min[axis] } else { s.max[axis] };
                    let percent = ((v - r.min[axis]) / span * 100.0).clamp(0.0, 100.0);
                    let label = format!("{name} {}", if is_min { "min" } else { "max" });
                    content = content.push(w::slider_row(look, &label, 0.0..=100.0, 0.1, percent, move |v| Message::SectionSlider(axis, is_min, v), &crate::document::metres_text(v, 2)));
                }
            }
            let degrees = s.turn.to_degrees();
            content = content
                .push(w::slider_row(look, l.text("Draaiing", "Turn"), -180.0..=180.0, 0.5, degrees, Message::SectionTurn, &format!("{degrees:.1}°")))
                .push(rule::horizontal(1));
        }

        // the section plane
        if let (Some(plane), Some(world)) = (self.plane, self.world_bounds()) {
            let (lo, hi) = plane.range(&world);
            let percent = ((plane.offset - lo) / (hi - lo).max(1e-6) * 100.0).clamp(0.0, 100.0);
            let n = plane.normal;
            content = content
                .push(section(l.text("Doorsnedevlak", "Section plane")))
                .push(prop(l.text("Normaal", "Normal"), format!("{:.2}, {:.2}, {:.2}", n.x, n.y, n.z)))
                .push(w::slider_row(look, l.text("Positie", "Position"), 0.0..=100.0, 0.1, percent, Message::PlaneSlider, &crate::document::metres_text(plane.offset, 2)))
                .push(rule::horizontal(1));
        }

        // the exploded view: the mode (storeys only with levels), an amount per axis, reset
        if let (true, Some(index)) = (self.explode_on, &self.explode_index) {
            let mode = index.mode(self.explode_mode);
            let small = |label: &'static str, active: bool, msg: Option<Message>| {
                w::toggle_chip(look, label, active, msg)
            };
            let storeys = (index.storeys() > 0).then_some(Message::ExplodeMode(ExplodeMode::Storeys));
            content = content.push(section(l.text("Uit elkaar", "Explode"))).push(
                row![
                    small(l.text("Verdiepingen", "Storeys"), mode == ExplodeMode::Storeys, storeys),
                    small(l.text("Elementen", "Elements"), mode == ExplodeMode::Elements, Some(Message::ExplodeMode(ExplodeMode::Elements))),
                    Space::new().width(Fill),
                    w::button(look, l.text("Herstellen", "Reset"), w::ButtonKind::Quiet, w::Density::Compact, None, (self.explode != [0.0; 3]).then_some(Message::ResetExplode)),
                ]
                .spacing(4)
                .align_y(Center),
            );
            for (axis, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                let v = self.explode[axis];
                content = content.push(w::slider_row(look, name, 0.0..=100.0, 1.0, v, move |v| Message::Explode(axis, v), &format!("{v:.0}%")));
            }
            content = content.push(rule::horizontal(1));
        }

        // the file, its geometry and its bounds are the model's
        if !picks && !places {
            content = self.model_rows(p, l, model, content);
        }
        // the scrollbar gets its own strip next to the text
        let id = crate::app::drawings::view_looks::PANE;
        crate::swipe::swipe(id.clone(), false, scrollable(content).id(id).height(Fill).spacing(4))
    }

    /// The rows of the whole model under `content`: its file, its geometry and its bounds.
    fn model_rows<'a>(&self, p: Palette, l: Language, model: &crate::model::Model, content: iced::widget::Column<'a, Message>) -> iced::widget::Column<'a, Message> {
        let section = |title: &str| -> Element<'static, Message> { w::section_title(p.look, title) };
        let prop = |k: &str, v: String| prop_row(p, k.to_string(), v);
        let b = transform_bounds(&model.bounds, &self.model_matrix());
        let size = b.size();
        let visible_tris: usize = model
            .layers
            .iter()
            .zip(&self.visible)
            .filter(|(_, v)| **v)
            .map(|(l, _)| l.triangle_count())
            .sum();
        // point clouds count points: shown instead of triangles when the model has no triangles
        let (triangles, points) = (model.triangle_count(), model.point_count());
        let visible_points: usize = model.layers.iter().zip(&self.visible).filter(|(_, v)| **v).map(|(l, _)| l.point_count()).sum();
        // models put together have no file of their own
        let together = model.format == "Multiple models";
        let name = if together && l == Language::Dutch { model.file_name().replace(" models", " modellen") } else { model.file_name() };
        content
            .push(section(l.text("Bestand", "File")))
            .push(prop(l.text("Naam", "Name"), name))
            .push(prop(l.text("Formaat", "Format"), if together { l.text("Meerdere modellen", "Multiple models").to_string() } else { model.format.to_string() }))
            // the release of the shared schema the file says it was written by
            .push(model.project.info.iter().find(|(k, _)| k == "IFCX schema").map(|(_, v)| prop(l.text("IFCX-schema", "IFCX schema"), v.clone())))
            // (a project that has no file yet has neither a size nor a time)
            .push((model.file_size.get() > 0).then(|| prop(l.text("Grootte", "Size"), format_bytes(model.file_size.get()))))
            .push(prop(l.text("Map", "Folder"), model.path.parent().map(|d| d.display().to_string()).unwrap_or_default()))
            .push((!model.load_time.is_zero()).then(|| prop(l.text("Laadtijd", "Load time"), format!("{:.2} s", model.load_time.as_secs_f32()))))
            .push(rule::horizontal(1))
            .push(section(l.text("Geometrie", "Geometry")))
            .push(prop(l.text("Lagen", "Layers"), model.layers.len().to_string()))
            .push(prop(l.text("Hoekpunten", "Vertices"), format_count(model.vertex_count())))
            .push((triangles > 0 || points == 0).then(|| prop(l.text("Driehoeken", "Triangles"), format_count(triangles))))
            .push((points > 0).then(|| prop(l.text("Punten", "Points"), format_count(points))))
            .push(prop(l.text("Zichtbaar", "Visible"), format_count(if triangles == 0 { visible_points } else { visible_tris })))
            .push(rule::horizontal(1))
            .push(section(l.text("Grenzen (Z omhoog)", "Bounds (Z up)")))
            .push(prop("Min", format_vec(b.min)))
            .push(prop("Max", format_vec(b.max)))
            .push(prop(l.text("Afmeting", "Size"), format_vec(size)))
            .push(prop(
                l.text("Opwaartse as", "Up axis"),
                if model.source_y_up != self.flip_up { l.text("Y (omgezet)", "Y (converted)").into() } else { "Z".into() },
            ))
    }

    /// The measurements in the properties pane: each result with its details and a delete button,
    /// the totals, and the units with their decimals.
    fn measurements_body(&self, p: Palette, l: Language) -> Element<'static, Message> {
        let m = &self.measure;
        let units = &m.units;
        let look = p.look;
        let heading = |title: &str| -> Element<'static, Message> {
            w::section_title(look, title)
        };
        let mut body = column![heading(l.text("Metingen", "Measurements"))].spacing(5);
        // the remark tool: its text first, then a click in the model
        if m.tool == Some(Tool::Note) {
            body = body.push(w::text_field(look, l.text("Tekst van de opmerking", "Text of the note"), &m.note, Some(Message::MeasureNote), w::Density::Regular, None));
        }
        for (i, dim) in self.scene_dimensions() {
            let result = crate::measure::Measurement::from_dimension(dim);
            body = body.push(row![
                w::secondary(look, result.title(l)).width(Fill),
                text(result.label(units, l)).size(look.text.body).font(FONT_BOLD).color(p.text),
                remove_button(p, l, &result.title(l), self.annotates.then_some(Message::DeleteDimension3d(i))),
            ].spacing(6).align_y(Center));
        }
        if m.results.is_empty() && self.scene_dimensions().next().is_none() {
            body = body.push(w::empty_note(look, l.text("Nog geen metingen", "No measurements yet")));
        }
        for (i, result) in m.results.iter().enumerate() {
            let title = format!("{}. {}", i + 1, result.title(l));
            body = body.push(
                row![
                    w::secondary(look, title.clone()).width(Fill).wrapping(Wrapping::WordOrGlyph),
                    text(result.label(units, l)).size(look.text.body).font(FONT_BOLD).color(p.text),
                    remove_button(p, l, &title, Some(Message::MeasureDelete(i))),
                ]
                .spacing(6)
                .align_y(Center),
            );
            for (k, v) in result.details(units, l) {
                body = body.push(container(prop_row(p, k.to_string(), v)).padding(Padding { left: 14.0, ..Padding::ZERO }));
            }
        }
        for (category, total, count) in m.totals() {
            if count > 1 {
                body = body.push(prop_row(
                    p,
                    {
                        // German keeps its nouns capitalised
                        let name = category.label(l);
                        let name = if l == Language::German { name.to_string() } else { name.to_lowercase() };
                        format!("{} ({count})", l.text("Totaal {category}", "Total {category}").replace("{category}", &name))
                    },
                    units.format(l, category, total),
                ));
            }
        }
        if !m.results.is_empty() {
            body = body.push(w::button(look, l.text("Alles wissen", "Clear all"), w::ButtonKind::Quiet, w::Density::Compact, None, Some(Message::MeasureClear)));
        }

        // units and decimals
        body = body.push(heading(l.text("Eenheden", "Units")));
        let unit_row = |category: Category, choices: Element<'static, Message>, decimals: u8| -> Element<'static, Message> {
            let step = |label: &str, does: &str, to: Option<u8>| {
                let name = format!("{}: {does}", category.label(l));
                w::button_named(look, label, &name, w::ButtonKind::Quiet, w::Density::Compact, None, to.map(|n| Message::MeasureDecimals(category, n)))
            };
            row![
                w::secondary(look, category.label(l)).width(Fill),
                choices,
                step("−", l.text("minder decimalen", "fewer decimals"), decimals.checked_sub(1)),
                text(decimals.to_string()).size(look.text.label).color(p.text).width(12).align_x(Center),
                step("+", l.text("meer decimalen", "more decimals"), (decimals < MAX_DECIMALS).then_some(decimals + 1)),
            ]
            .spacing(3)
            .align_y(Center)
            .into()
        };
        body = body
            .push(unit_row(
                Category::Length,
                row(LengthUnit::ALL.map(|u| w::toggle_chip(look, u.label(), units.length == u, Some(Message::MeasureLength(u))))).spacing(2).into(),
                units.length_decimals,
            ))
            .push(unit_row(
                Category::Area,
                row(AreaUnit::ALL.map(|u| w::toggle_chip(look, u.label(), units.area == u, Some(Message::MeasureArea(u))))).spacing(2).into(),
                units.area_decimals,
            ))
            .push(unit_row(
                Category::Volume,
                row(VolumeUnit::ALL.map(|u| w::toggle_chip(look, u.label(), units.volume == u, Some(Message::MeasureVolume(u))))).spacing(2).into(),
                units.volume_decimals,
            ))
            .push(unit_row(Category::Angle, text("°").size(look.text.label).color(p.text_muted).into(), units.angle_decimals));
        body.into()
    }
}

/// Element property keys (from the loaders) and their labels, in display order.
const PROP_ORDER: [(&str, &str, &str); 7] = [
    ("category", "Categorie", "Category"),
    ("family", "Familie", "Family"),
    ("type", "Type", "Type"),
    ("level", "Niveau", "Level"),
    ("materials", "Materialen", "Materials"),
    ("id", "Element-id", "Element id"),
    ("class", "Klasse", "Class"),
];

/// The name of a line of a model's information as the loader gives it (English), in Dutch where
/// the window is Dutch.
pub(crate) fn info_label(key: &str, l: Language) -> &str {
    if l != Language::Dutch {
        return key;
    }
    match key {
        "IFC schema" => "IFC-schema",
        "IFC length unit (metres)" => "IFC-lengte-eenheid (meter)",
        "IFC world origin (metres)" => "IFC-wereldnulpunt (meter)",
        "IFC space/zone elements" => "IFC-ruimten en zones",
        "IFC hidden space/zone elements" => "IFC-ruimten en zones, verborgen",
        "IFC space visibility" => "Zichtbaarheid van ruimten",
        "IFC opening/virtual elements" => "IFC-openingen en virtuele elementen",
        "IFC hidden opening/virtual elements" => "IFC-openingen en virtuele elementen, verborgen",
        "IFC site placement (metres)" => "Plaatsing van het terrein (meter)",
        "IFC true north (degrees)" => "Ware noorden (graden)",
        "Georeference coordinate system" => "Georeferentie: coördinatenstelsel",
        "Georeference eastings, northings (m)" => "Georeferentie: oost, noord (m)",
        "Georeference height (m)" => "Georeferentie: hoogte (m)",
        "Georeference rotation (degrees)" => "Georeferentie: rotatie (graden)",
        "Georeference latitude, longitude" => "Georeferentie: breedte, lengte",
        crate::loaders::IFCX_NOTE => "IFCX anders gelezen dan geschreven",
        crate::loaders::IFCX_CONTENTS => "IFCX-inhoud",
        other => other,
    }
}

/// The value of such a line: the sentences the loader writes, in Dutch where the window is Dutch.
pub(crate) fn info_value(value: &str, l: Language) -> String {
    if l == Language::Dutch {
        match value {
            "Spaces and spatial zones start hidden; enable their layers to inspect them." => return "Ruimten en zones staan standaard verborgen; zet hun lagen aan om ze te bekijken.".into(),
            "Only spatial volumes found; their layers start visible." => return "Alleen ruimtevolumes gevonden; hun lagen staan zichtbaar.".into(),
            _ => {}
        }
        if let Some(said) = crate::loaders::ifcx_note_in_dutch(value) {
            return said;
        }
    }
    value.to_string()
}

/// The label of a property of a modelled element: its key is data (English, as an IFC file's),
/// so in the Dutch window the keys the model writes are named in Dutch; the others show as they are.
pub(crate) fn property_label(key: &str, l: Language) -> String {
    if let Some(known) = PROP_ORDER.iter().find(|o| o.0 == key) {
        return l.text(known.1, known.2).to_string();
    }
    if l != Language::Dutch {
        return key.to_string();
    }
    for (said, own) in [("Layer ", "Laag"), ("Material ", "Materiaal")] {
        if let Some(n) = key.strip_prefix(said).filter(|n| n.parse::<u32>().is_ok()) {
            return format!("{own} {n}");
        }
    }
    match key {
        "Name" => "Naam",
        "Base element" => "Basiselement",
        "Tile" => "Tegel",
        "Thickness" => "Dikte",
        "Volume" => "Volume",
        "Length" => "Lengte",
        "Height" => "Hoogte",
        "Width" => "Breedte",
        "Size" => "Afmetingen",
        "Profile" => "Profiel",
        "Grade" => "Sterkteklasse",
        "Layers" => "Lagen",
        "IsExternal" => "Buiten",
        "LoadBearing" => "Dragend",
        "FireRating" => "Brandwerendheid",
        "Reference" => "Verwijzing",
        "Reinforcement" => "Wapening",
        "Cover" => "Dekking",
        "Area reinforcement" => "Vlakwapening",
        "Service" => "Systeem",
        "Service type" => "Soort systeem",
        "Insulation" => "Isolatie",
        "InsulationVolume" => "Isolatievolume",
        "Lining" => "Binnenbekleding",
        "LiningVolume" => "Volume binnenbekleding",
        "FireStop" => "Brandwerende afdichting",
        "FireStopVolume" => "Volume brandwerende afdichting",
        "Laid" => "Uitvoering",
        "System type" => "Systeemtype",
        "Flow" => "Volumestroom",
        "Speed" => "Snelheid",
        "Friction" => "Wrijving",
        "Run type" => "Leidingtype",
        "Cut length" => "Zaaglengte",
        "Whole lengths" => "Hele lengtes",
        "Rest length" => "Reststuk",
        "Loss factor" => "Weerstandsgetal",
        "Pressure loss" => "Drukverlies",
        "Route loss" => "Verlies route",
        "To throttle" => "Af te regelen",
        "Without figures" => "Zonder gegevens",
        "To check" => "Te controleren",
        "Supply air" => "Toevoerlucht",
        "Supply air needed" => "Toevoer nodig",
        "Air needed by" => "Lucht nodig volgens",
        "Supply air short" => "Toevoer te kort",
        "Occupancy" => "Personen",
        "Walls to outside" => "Wanden naar buiten",
        "Openings to outside" => "Openingen naar buiten",
        "Walls to the ground" => "Wanden tegen de grond",
        "Openings to the ground" => "Openingen tegen de grond",
        "Walls to other spaces" => "Wanden naar andere ruimtes",
        "Openings to other spaces" => "Openingen naar andere ruimtes",
        "Ceiling to outside" => "Plafond naar buiten",
        "Ceiling to other spaces" => "Plafond naar andere ruimtes",
        "Floor to the ground or outside" => "Vloer naar de grond of buiten",
        "Floor to the ground" => "Vloer op de grond",
        "Floor to outside" => "Vloer naar buiten",
        "Floor to other spaces" => "Vloer naar andere ruimtes",
        "Zone area" => "Oppervlakte van de zone",
        "Zone occupancy" => "Personen in de zone",
        "Zone supply air" => "Toevoer in de zone",
        "Zone extract air" => "Afvoer uit de zone",
        "Zone air balance" => "Luchtbalans van de zone",
        "Extract air needed" => "Afvoer nodig",
        "Extract air short" => "Afvoer te kort",
        "Extract air" => "Afvoerlucht",
        "Air balance" => "Luchtbalans",
        "Air by area" => "Lucht per oppervlak",
        "Article number" => "Artikelnummer",
        "Material" => "Materiaal",
        "Parts" => "Delen",
        "Risers" => "Optreden",
        "Riser height" => "Optredehoogte",
        "Going" => "Aantrede",
        "Description" => "Omschrijving",
        "ObjectType" => "Objecttype",
        "PredefinedType" => "Vast type",
        "LongName" => "Lange naam",
        "Class" => "Klasse",
        "IfcProject" => "Project",
        "IfcSite" => "Terrein",
        "IfcBuilding" => "Gebouw",
        "IfcBuildingStorey" => "Bouwlaag",
        "IfcSpace" => "Ruimte",
        "IfcVirtualElement" => "Ruimtescheiding",
        "IfcZone" | "IfcSpatialZone" => "Zone",
        "IfcSystem" | "IfcDistributionSystem" => "Installatiesysteem",
        "IfcGroup" | "Group" => "Groep",
        "IfcElementAssembly" | "Assembly" => "Samenstel",
        "Pile type" => "Paaltype",
        "Head level" => "Paalkopniveau",
        "Tip level" => "Paalpuntniveau",
        "Cone resistance" => "Conusweerstand",
        "Driving zone" => "Heizone",
        "Zone locked" => "Vergrendeld aan zone",
        "Zone type" => "Zonetype",
        "Driving level" => "Heiniveau",
        "Piles" => "Palen",
        "Piles locked" => "Vergrendelde palen",
        other => other,
    }
    .to_string()
}

#[cfg(test)]
mod property_label_tests {
    use super::*;

    #[test]
    fn the_keys_of_a_modelled_elements_properties_are_named_in_the_language_of_the_window() {
        assert_eq!(property_label("Base element", Language::Dutch), "Basiselement");
        assert_eq!((property_label("Layer 2", Language::Dutch), property_label("Layer thickness", Language::Dutch)), ("Laag 2".into(), "Layer thickness".into()));
        assert_eq!(property_label("Thickness", Language::Dutch), "Dikte");
        assert_eq!(property_label("class", Language::Dutch), "Klasse");
        assert_eq!(property_label("Thickness", Language::English), "Thickness");
        // a key from a file stays as it is written
        assert_eq!(property_label("Fire rating", Language::Dutch), "Fire rating");
    }
}
