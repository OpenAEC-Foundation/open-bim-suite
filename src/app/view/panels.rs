use super::*;
use openaec_ui::design::a11y::action::button;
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
            return text(l.text("Geen model geopend", "No model loaded")).size(12).color(p.text_muted).into();
        };
        let query = self.layer_filter.to_lowercase();
        let searching = !query.is_empty();
        let hit = |s: &str| !searching || s.to_lowercase().contains(&query);
        let indent = |content: Element<'static, Message>| -> Element<'static, Message> {
            container(content).padding(Padding { top: 0.0, right: 0.0, bottom: 0.0, left: 14.0 }).width(Fill).into()
        };
        let subheader = |label: &str| -> Element<'static, Message> {
            container(text(label.to_uppercase()).size(10).font(FONT_BOLD).color(p.group_label))
                .padding(Padding { top: 6.0, right: 0.0, bottom: 2.0, left: 20.0 })
                .into()
        };
        let mut body = column![].spacing(1);

        let plus = svg(icons::handle(icons::ADD)).width(16).height(16).style(move |_, _| svg::Style { color: Some(p.text_secondary) });
        let add = button(container(plus).center(26)).label(l.text("Model toevoegen", "Add model")).width(26).height(26).padding(0)
            .style(move |_, status| p.ribbon_button(false, status)).on_press(Message::AddDialog);
        body = body.push(container(row![
            text(l.text("Modellen", "Models")).size(12).font(FONT_BOLD).width(Fill),
            text(self.models.len().to_string()).size(11).color(p.text_secondary), add,
        ].spacing(6).align_y(Center)).padding([2, 6]).style(move |_| p.panel_header()));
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

            let eye = svg(icons::handle(if shown { icons::EYE } else { icons::EYE_OFF })).width(16).height(16)
                .style(move |_, _| svg::Style { color: Some(if shown { p.text_secondary } else { p.text_muted }) });
            let eye = button(container(eye).center(22)).label(format!("{} {}", l.text("Zichtbaarheid", "Visibility"), own.file_name())).width(22).height(22).padding(0)
                .style(move |_, status| p.row_button(status)).on_press(Message::ModelVisible(i, !shown));
            let arrow = {
                use openaec_ui::icons::Icon;
                svg(svg::Handle::from_memory(if open { Icon::DisclosureExpanded } else { Icon::DisclosureCollapsed }.bytes()))
                    .width(12).height(12).style(move |_, _| svg::Style { color: Some(p.text_secondary) })
            };
            let mut label = column![
                text(own.file_name()).size(12).font(FONT_BOLD).color(if picked { p.accent } else if shown { p.text } else { p.text_muted })
                    .wrapping(Wrapping::WordOrGlyph),
                text(own.format.clone()).size(10).color(p.text_secondary),
            ].spacing(0).width(Fill);
            // how far the model is moved and turned against its file: the correction lives here
            if let Some(offset) = crate::app::origin::offset_text(&entry.placed, l) {
                label = label.push(text(offset).size(10).color(p.accent).wrapping(Wrapping::WordOrGlyph));
            }
            let name = button(row![arrow, label].spacing(6).align_y(Center)).padding([2, 4]).width(Fill)
                .style(move |_, status| if picked { p.ribbon_button(true, status) } else { p.row_button(status) })
                .on_press(Message::PickModel(i));
            body = body.push(row![eye, name].spacing(2).align_y(Center));
            // its file was written since: read it again
            if self.newer_file(i) {
                let said = text(l.text("Nieuwere versie op schijf", "Newer version on disk")).size(11).color(p.accent).width(Fill);
                let read = button(text(l.text("Bijwerken", "Update")).size(11)).padding([2, 8]).style(move |_, status| p.ribbon_button(false, status)).on_press(Message::RereadModel(i));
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
                    let pick = openaec_ui::design::a11y::menu::pick_list(choices, picked, |c: OrderChoice| Message::ViewOrder(Some(c.1))).text_size(11).padding([2, 6]).width(Fill);
                    let row = row![text(l.text("Ordenen", "Order")).size(11).color(p.text_secondary), pick].spacing(6).align_y(Center);
                    inner = inner.push(container(row).padding(Padding { top: 2.0, right: 4.0, bottom: 4.0, left: 14.0 }).width(Fill));
                }
                // a view's row, set in as deep as its folder lies
                let item = |v: usize, depth: usize| -> Element<'static, Message> {
                    let active = self.active_view == Some(v);
                    let open = button(
                        text(model.views[v].name.clone())
                            .size(12)
                            .color(if active { p.accent } else { p.text })
                            .wrapping(Wrapping::WordOrGlyph)
                            .width(Fill),
                    )
                    .padding([3, 6])
                    .width(Fill)
                    .style(move |_, s| if active { p.ribbon_button(true, s) } else { p.row_button(s) })
                    .on_press(Message::ApplyView(v));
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
                            let arrow = {
                                use openaec_ui::icons::Icon;
                                svg(svg::Handle::from_memory(if open { Icon::DisclosureExpanded } else { Icon::DisclosureCollapsed }.bytes()))
                                    .width(10).height(10).style(move |_, _| svg::Style { color: Some(p.text_secondary) })
                            };
                            let label = text(if depth == 0 { name.to_uppercase() } else { name.clone() }).size(if depth == 0 { 10 } else { 11 }).font(FONT_BOLD).color(p.group_label);
                            let header = button(row![arrow, label].spacing(5).align_y(Center))
                                .padding([3, 4])
                                .width(Fill)
                                .style(move |_, s| p.row_button(s))
                                .on_press(Message::ToggleFolder(key(&folder[..=depth])));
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
                                text(r.number.clone()).size(11).color(p.text_muted).width(30),
                                column![text(r.name.clone()).size(12).color(p.text).wrapping(Wrapping::WordOrGlyph)]
                                    .push((!extra.is_empty()).then(|| text(extra).size(10).color(p.text_muted).wrapping(Wrapping::WordOrGlyph)))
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

        let search = text_input(l.text("Zoeken in verkenner…", "Search explorer…"), &self.layer_filter)
            .on_input(Message::LayerFilter)
            .size(12)
            .padding([5, 8]);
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

    /// The right pane's Properties tab: the view shown and project data (nothing selected) or the
    /// selection, the section box, then file, geometry and bounds. Labels and values share the
    /// width 2 : 3 and wrap, so long words never run into each other.
    fn properties_tab(&self, p: Palette, l: Language) -> Element<'static, Message> {
        // Docs shown: the project folder and the picked document, also without a model
        if let Some(docs) = self.docs_properties(p, l) {
            return docs;
        }
        let Some(model) = &self.model else {
            return text(l.text("Open een model om de eigenschappen te zien", "Open a model to see its properties"))
                .size(12)
                .color(p.text_muted)
                .into();
        };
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
        let mut content = column![].spacing(5).padding(Padding { top: 0.0, right: 6.0, bottom: 8.0, left: 0.0 });
        let section = |title: &str| -> Element<'static, Message> {
            openaec_ui::design::widgets::section_title(p.look, title)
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

        // project data while nothing is selected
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
        if self.selected.is_none() && self.structural.selected.is_empty() && self.picked_grid.is_none() && drawn.is_none() && self.mark_pick.is_none() {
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
                    content = content.push(text(l.text(
                        "Alleen-lezen. Bewerk de positie in Modeller.",
                        "Read-only. Edit model placement in Modeller.",
                    )).size(12).color(p.text_muted))
                        .push(prop(l.text("Discipline", "Discipline"), entry.discipline.clone()))
                        .push(prop(l.text("Partij", "Party"), entry.party.clone()))
                        .push(prop(l.text("Model verplaatst (m)", "Model moved (m)"), format!("{:.3}", entry.placed.moved)))
                        .push(prop(l.text("Model gedraaid (°)", "Model turned (°)"), format!("{:.3}", entry.placed.turned)))
                        .push(prop(l.text("Nulpunt in model (m)", "Zero point in model (m)"), format!("{:.3}", entry.placed.zero)));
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
                    .push(text(pd.phases.join(" → ")).size(12).color(p.text).wrapping(Wrapping::WordOrGlyph))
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
        // the sketch of a floor: the options of its tool (its tools are on the ribbon)
        if let Some(rows) = self.sketch_options(p, l) {
            content = content.push(section(l.text("Schets", "Sketch"))).push(rows).push(rule::horizontal(1));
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
            content = content.push(section(l.text("Blad", "Sheet"))).push(rows).push(rule::horizontal(1));
        }

        if let Some(edit) = self.modeller.edit.as_ref().filter(|e| e.mesh.is_some()) {
            if let Some(mesh) = &edit.mesh {
                content = content.push(section(l.text("Geometrie", "Geometry")))
                    .push(prop(l.text("Punten", "Vertices"), mesh.points.len().to_string()))
                    .push(prop(l.text("Randen", "Edges"), mesh.edges.len().to_string()))
                    .push(prop(l.text("Driehoeken", "Triangles"), mesh.triangles().to_string()));
                if let [i] = edit.picked[..] {
                    let at = mesh.points[i] + edit.grab.as_ref().map_or(glam::DVec3::ZERO, |g| g.delta);
                    content = content.push(prop("X / Y / Z (m)", format!("{:.3} / {:.3} / {:.3}", at.x, at.y, at.z)));
                }
                content = content.push(rule::horizontal(1));
            }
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
                content = content.push(container(text(count).size(12).color(p.text_secondary)).padding([2, 8]));
            }
            // a floor, roof or zone: its outline opens as a sketch (Tab does the same)
            if element.is_some() && self.modeller.sketch.is_none() && self.sel.len() <= 1 {
                if self.has_sketch_selection() {
                    let label = l.text("Schets bewerken", "Edit sketch");
                    let edit = openaec_ui::design::a11y::node(
                        button(text(label).size(12)).padding([3, 10]).style(move |_, st| p.ribbon_button(false, st)).on_press(Message::SketchEdit),
                        openaec_ui::design::a11y::Node::new(openaec_ui::design::a11y::Role::Button, label),
                    );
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
                let pick = button(svg(icons::handle(crate::b2::small("view.fit-selection"))).width(12).height(12))
                    .padding(2)
                    .style(move |_, s| p.row_button(s))
                    .label(format!("{} {label}", l.text("Selecteer op", "Select by")))
                    .on_press(Message::SelectWhere(k.clone(), v.clone()));
                let pick = iced::widget::tooltip(
                    pick,
                    container(text(l.text("Alles met deze waarde selecteren", "Select all with this value")).size(11)).padding(4).style(move |_| container::Style { background: Some(Background::Color(p.surface)), border: Border { color: p.text_muted, width: 1.0, radius: 3.0.into() }, text_color: Some(p.text), ..container::Style::default() }),
                    iced::widget::tooltip::Position::Left,
                );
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
                                if spec.contains(":length-") && data["units"]["length"] == "ft" {format!("{:.2} mm", n * 304.8)}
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
        if let (Some(s), true, Some(world)) = (self.section, self.section_on, self.world_bounds()) {
            let r = s.local_bounds(&world);
            content = content.push(section(l.text("Doorsnedebox", "Section box")));
            let slider_row = |label: String, control: Element<'static, Message>, value: String| -> Element<'static, Message> {
                column![
                    row![
                        text(label).size(12).color(p.text_secondary).width(Fill),
                        text(value).size(11).color(p.text_muted),
                    ]
                    .spacing(6),
                    control,
                ]
                .spacing(2)
                .into()
            };
            for (axis, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                let span = (r.max[axis] - r.min[axis]).max(1e-6);
                for is_min in [true, false] {
                    let v = if is_min { s.min[axis] } else { s.max[axis] };
                    let percent = ((v - r.min[axis]) / span * 100.0).clamp(0.0, 100.0);
                    content = content.push(slider_row(
                        format!("{name} {}", if is_min { "min" } else { "max" }),
                        slider(0.0..=100.0, percent, move |v| Message::SectionSlider(axis, is_min, v)).step(0.1_f32).width(Fill).into(),
                        format!("{v:.2} m"),
                    ));
                }
            }
            let degrees = s.turn.to_degrees();
            content = content
                .push(slider_row(
                    l.text("Draaiing", "Turn").to_string(),
                    slider(-180.0..=180.0, degrees, Message::SectionTurn).step(0.5_f32).width(Fill).into(),
                    format!("{degrees:.1}°"),
                ))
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
                .push(
                    column![
                        row![
                            text(l.text("Positie", "Position")).size(12).color(p.text_secondary).width(Fill),
                            text(format!("{:.2} m", plane.offset)).size(11).color(p.text_muted),
                        ]
                        .spacing(6),
                        slider(0.0..=100.0, percent, Message::PlaneSlider).step(0.1_f32).width(Fill),
                    ]
                    .spacing(2),
                )
                .push(rule::horizontal(1));
        }

        // the exploded view: the mode (storeys only with levels), an amount per axis, reset
        if let (true, Some(index)) = (self.explode_on, &self.explode_index) {
            let mode = index.mode(self.explode_mode);
            let small = |label: &'static str, active: bool, msg: Option<Message>| {
                button(text(label).size(11)).padding([3, 8]).style(move |_, s| p.ribbon_button(active, s)).on_press_maybe(msg)
            };
            let storeys = (index.storeys() > 0).then_some(Message::ExplodeMode(ExplodeMode::Storeys));
            content = content.push(section("Explode")).push(
                row![
                    small(l.text("Verdiepingen", "Storeys"), mode == ExplodeMode::Storeys, storeys),
                    small(l.text("Elementen", "Elements"), mode == ExplodeMode::Elements, Some(Message::ExplodeMode(ExplodeMode::Elements))),
                    Space::new().width(Fill),
                    small(l.text("Herstellen", "Reset"), false, (self.explode != [0.0; 3]).then_some(Message::ResetExplode)),
                ]
                .spacing(4)
                .align_y(Center),
            );
            for (axis, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                let v = self.explode[axis];
                content = content.push(
                    row![
                        text(name).size(12).font(FONT_BOLD).color(AXIS_COLORS[axis]).width(14),
                        slider(0.0..=100.0, v, move |v| Message::Explode(axis, v)).step(1.0_f32).width(Fill),
                        text(format!("{v:.0}%")).size(11).color(p.text_muted).width(34).align_x(iced::alignment::Horizontal::Right),
                    ]
                    .spacing(8)
                    .align_y(Center),
                );
            }
            content = content.push(rule::horizontal(1));
        }

        // models put together have no file of their own
        let together = model.format == "Multiple models";
        let name = if together && l == Language::Dutch { model.file_name().replace(" models", " modellen") } else { model.file_name() };
        content = content
            .push(section(l.text("Bestand", "File")))
            .push(prop(l.text("Naam", "Name"), name))
            .push(prop(l.text("Formaat", "Format"), if together { l.text("Meerdere modellen", "Multiple models").to_string() } else { model.format.to_string() }))
            // the release of the shared schema the file says it was written by
            .push(model.project.info.iter().find(|(k, _)| k == "IFCX schema").map(|(_, v)| prop(l.text("IFCX-schema", "IFCX schema"), v.clone())))
            .push(prop(l.text("Grootte", "Size"), format_bytes(model.file_size)))
            .push(prop(l.text("Map", "Folder"), model.path.parent().map(|d| d.display().to_string()).unwrap_or_default()))
            .push(prop(l.text("Laadtijd", "Load time"), format!("{:.2} s", model.load_time.as_secs_f32())))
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
            ));
        // the scrollbar gets its own strip next to the text
        let id = crate::app::drawings::view_looks::PANE;
        crate::swipe::swipe(id.clone(), false, scrollable(content).id(id).height(Fill).spacing(4))
    }

    /// The measurements in the properties pane: each result with its details and a delete button,
    /// the totals, and the units with their decimals.
    fn measurements_body(&self, p: Palette, l: Language) -> Element<'static, Message> {
        let m = &self.measure;
        let units = &m.units;
        let heading = |title: &str| -> Element<'static, Message> {
            openaec_ui::design::widgets::section_title(p.look, title)
        };
        let chip = |label: String, active: bool, msg: Option<Message>| {
            button(text(label).size(11)).padding([2, 6]).style(move |_, s| p.ribbon_button(active, s)).on_press_maybe(msg)
        };
        let mut body = column![heading(l.text("Metingen", "Measurements"))].spacing(5);
        // the remark tool: its text first, then a click in the model
        if m.tool == Some(Tool::Note) {
            body = body.push(text_input(l.text("Tekst van de opmerking", "Text of the note"), &m.note).on_input(Message::MeasureNote).size(12).padding(5));
        }
        for (i, dim) in self.scene_dimensions() {
            let result = crate::measure::Measurement::from_dimension(dim);
            body = body.push(row![
                text(result.title(l)).size(12).color(p.text_secondary).width(Fill),
                text(result.label(units, l)).size(12).font(FONT_BOLD).color(p.text),
                chip("×".into(), false, self.annotates.then_some(Message::DeleteDimension3d(i))),
            ].spacing(6).align_y(Center));
        }
        if m.results.is_empty() && self.scene_dimensions().next().is_none() {
            body = body.push(
                text(l.text("Nog geen metingen", "No measurements yet")).size(12).color(p.text_muted),
            );
        }
        for (i, result) in m.results.iter().enumerate() {
            body = body.push(
                row![
                    text(format!("{}. {}", i + 1, result.title(l)))
                        .size(12)
                        .color(p.text_secondary)
                        .width(Fill)
                        .wrapping(Wrapping::WordOrGlyph),
                    text(result.label(units, l)).size(12).font(FONT_BOLD).color(p.text),
                    chip("×".into(), false, Some(Message::MeasureDelete(i))),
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
            body = body.push(chip(l.text("Alles wissen", "Clear all").into(), false, Some(Message::MeasureClear)));
        }

        // units and decimals
        body = body.push(heading(l.text("Eenheden", "Units")));
        let unit_row = |category: Category, choices: Element<'static, Message>, decimals: u8| -> Element<'static, Message> {
            let step = |label: &str, to: Option<u8>| chip(label.into(), false, to.map(|n| Message::MeasureDecimals(category, n)));
            row![
                text(category.label(l)).size(12).color(p.text_secondary).width(Fill),
                choices,
                step("−", decimals.checked_sub(1)),
                text(decimals.to_string()).size(11).color(p.text).width(12).align_x(Center),
                step("+", (decimals < MAX_DECIMALS).then_some(decimals + 1)),
            ]
            .spacing(3)
            .align_y(Center)
            .into()
        };
        body = body
            .push(unit_row(
                Category::Length,
                row(LengthUnit::ALL.map(|u| chip(u.label().into(), units.length == u, Some(Message::MeasureLength(u))).into())).spacing(2).into(),
                units.length_decimals,
            ))
            .push(unit_row(
                Category::Area,
                row(AreaUnit::ALL.map(|u| chip(u.label().into(), units.area == u, Some(Message::MeasureArea(u))).into())).spacing(2).into(),
                units.area_decimals,
            ))
            .push(unit_row(
                Category::Volume,
                row(VolumeUnit::ALL.map(|u| chip(u.label().into(), units.volume == u, Some(Message::MeasureVolume(u))).into())).spacing(2).into(),
                units.volume_decimals,
            ))
            .push(unit_row(Category::Angle, text("°").size(11).color(p.text_muted).into(), units.angle_decimals));
        body.into()
    }
}

/// The axes on the exploded view's sliders: X and Y as the axis lines of the ground grid (red,
/// green), Z blue.
const AXIS_COLORS: [Color; 3] = [Color::from_rgb8(217, 70, 60), Color::from_rgb8(80, 170, 80), Color::from_rgb8(60, 120, 216)];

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
        "Reinforcement" => "Wapening",
        "Cover" => "Dekking",
        "Area reinforcement" => "Vlakwapening",
        "Service" => "Systeem",
        "Service type" => "Soort systeem",
        "Insulation" => "Isolatie",
        "InsulationVolume" => "Isolatievolume",
        "System type" => "Systeemtype",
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
