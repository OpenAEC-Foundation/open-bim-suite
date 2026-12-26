//! The right pane's tabs and its Layers tab: the layers of the view shown, switched for that view
//! alone. The 3D view keeps its own layer switches in the app; a floor plan, section or elevation
//! keeps those it shows otherwise than the model in the project document (saved in its IfcX
//! node), and is cut through them when it is placed on a sheet. On a sheet, the Layers tab shows
//! the layers of the placed view picked. Undo goes back through the switches of the view shown.

use crate::app::paper::SheetPick;
use crate::app::{format_count, layer_group, App, Message, FONT_BOLD};
use crate::document::LayerSwitches;
use crate::icons;
use crate::theme::Palette;
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::action::button;
use iced::widget::{column, container, row, rule, scrollable, svg, text, text_input, Column, Space};
use iced::{Center, Element, Fill, Padding};
use openaec_ui::Language;

/// The tabs of the right pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SideTab {
    /// The selection, the view shown and the model.
    #[default]
    Properties,
    /// The layers of the view shown.
    Layers,
    /// Where the project lies and what lies around it.
    Gis,
    /// The ground under the project as it was investigated.
    Geo,
    /// The frames of the opened files: filtering them and taking them over.
    Frames,
}

/// Whose layers the Layers tab shows and switches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayersOf {
    /// The view in the viewport: the 3D view or a view's tab (also under a sheet, when it is the
    /// view picked there).
    Viewport,
    /// A view placed on the sheet shown and picked there.
    Placed(String),
}

/// What a row of the Layers tab calls layer `name`: its own name (under its group), with what it
/// is in words for the parts of a system and the reinforcement.
pub fn layer_label(name: &str, l: Language) -> String {
    let (group, own) = layer_group(name);
    let word = match own {
        "IfcMember" if group.is_some() => l.text("Stijlen en regels", "Mullions"),
        "IfcPlate" if group.is_some() => l.text("Panelen", "Panels"),
        _ if holds_bars(own) => l.text("Wapening", "Reinforcement"),
        _ => return own.to_string(),
    };
    format!("{word} ({own})")
}

/// Whether layer `name` holds the bars of elements: also a part of such a layer, that is split
/// when there are very many.
pub fn holds_bars(name: &str) -> bool {
    crate::model::unsplit_layer(name).ends_with(bim_core::reinforcement::BAR_CLASS)
}

/// The smallest scale (1 : this) at which a section shows the bars in the concrete it cuts, and
/// the cores of a slab.
pub const BARS_TO: f64 = 50.0;

impl App {
    /// Whose layers the Layers tab shows: the viewport's, or on a sheet of the document the placed
    /// view picked; none on such a sheet without one, on a schedule or on a sheet of the model.
    pub fn layers_of(&self) -> Option<LayersOf> {
        if self.active_doc_sheet.is_some() {
            let Some(SheetPick::View(i)) = self.sheet_pick else { return None };
            let path = self.placed_plan(i)?;
            return Some(if self.active_plan.as_deref() == Some(path.as_str()) { LayersOf::Viewport } else { LayersOf::Placed(path) });
        }
        let schedule = self.active_plan.is_none() && self.active_schedule.is_some();
        (self.active_sheet.is_none() && self.active_draft.is_none() && !schedule).then_some(LayersOf::Viewport)
    }

    /// Whether the model of layer `layer` is switched on.
    pub fn model_on(&self, layer: usize) -> bool {
        self.models.iter().find(|e| e.layers.contains(&layer)).is_none_or(|e| e.visible)
    }

    pub fn discipline_default(&self, path: &str, name: &str, hidden: bool) -> bool {
        // its drawing template says it first
        if let Some(on) = self.template_shows(path, name) {
            return on;
        }
        if holds_bars(name) && self.bars_run_together(path) {
            return false;
        }
        use bim_library::drawing::Discipline;
        let discipline = self.document.view_discipline(path)
            .or_else(|| self.view_kind(path).map(|k| k.discipline))
            .unwrap_or(Discipline::General);
        // Combined models qualify each layer with its source filename.
        let name = name.rsplit(" / ").next().unwrap_or(name);
        let service = ["E-", "M-", "P-"].iter().any(|p| name.starts_with(*p));
        !hidden && match discipline {
            Discipline::Architecture => !service,
            Discipline::Structure => !service && !["I-", "A-GLAZ-", "A-DOOR-", "A-CLNG-"].iter().any(|p| name.starts_with(*p)),
            Discipline::Services | Discipline::General => true,
        }
    }

    /// Whether `path` is a section through a building drawn so small that the bars in its concrete
    /// would run into one black (smaller than [`BARS_TO`]): it shows none, unless their layer is
    /// switched on in it.
    fn bars_run_together(&self, path: &str) -> bool {
        self.document.section(path).is_some_and(|s| !s.is_isometric() && s.scale > BARS_TO) && self.document.view_presentation(path)["bars"] != true
    }

    pub fn refresh_discipline(&mut self, path: &str) {
        if self.active_plan.as_deref() == Some(path) {
            let on = self.switches_of(path);
            self.set_viewport_switches(&on);
        }
        self.cut_again(path);
    }

    fn view_switch_changes(&self, path: &str, on: &[bool]) -> LayerSwitches {
        let Some(model) = &self.model else { return LayerSwitches::new() };
        model.layers.iter().zip(on)
            .filter(|(l, &on)| on != self.discipline_default(path, &l.name, l.hidden))
            .map(|(l, &on)| (l.name.clone(), on)).collect()
    }

    /// A view's own switch of every layer: its switches over the model's (the models' switches
    /// aside).
    pub(crate) fn switches_of(&self, path: &str) -> Vec<bool> {
        let Some(model) = &self.model else { return Vec::new() };
        let data = self.document.view_presentation(path);
        if data["legend"].is_object() || data["schedule"].is_object() { return vec![false;model.layers.len()]; }
        let own = self.document.view_layers(path);
        model.layers.iter().map(|l| {
            // a layer of parts without a switch of its own follows that of what they are parts of;
            // bars that of all reinforcement, so they still show with the concrete off
            let bars = bim_core::reinforcement::BAR_CLASS;
            let whole = layer_group(&l.name).0.map(|group| if holds_bars(&l.name) { bars } else { group });
            for name in std::iter::once(l.name.as_str()).chain(whole) {
                // A linked layer may acquire another filename prefix after Save As.
                let mut key = name;
                while let Some(switches) = own {
                    if let Some(&on) = switches.get(key) { return on; }
                    let Some((_, rest)) = key.split_once(" / ") else { break };
                    key = rest;
                }
            }
            self.discipline_default(path, &l.name, l.hidden)
        }).collect()
    }

    /// The layers a view shows: its own switches, where their model is on.
    pub fn view_visibility(&self, path: &str) -> Vec<bool> {
        self.switches_of(path).into_iter().enumerate().map(|(i, on)| on && self.model_on(i)).collect()
    }

    /// Every layer's own switch in the viewport (the models' switches aside).
    pub(crate) fn viewport_switches(&self) -> Vec<bool> {
        let mut on = self.visible.clone();
        for entry in &self.models {
            for (i, &v) in entry.layers.clone().zip(&entry.layer_visibility) {
                if let Some(o) = on.get_mut(i) {
                    *o = v;
                }
            }
        }
        on
    }

    /// Layer switches as a view keeps them: by name, those otherwise than the model has them.
    pub(crate) fn own_switches(&self, on: &[bool]) -> LayerSwitches {
        let Some(model) = &self.model else { return LayerSwitches::new() };
        model.layers.iter().zip(on).filter(|(l, &on)| on == l.hidden).map(|(l, &on)| (l.name.clone(), on)).collect()
    }

    /// Shows every layer as `on` says in the viewport, where its model is on.
    pub(crate) fn set_viewport_switches(&mut self, on: &[bool]) {
        for entry in &mut self.models {
            for (i, v) in entry.layers.clone().zip(entry.layer_visibility.iter_mut()) {
                if let Some(&o) = on.get(i) {
                    *v = o;
                }
            }
        }
        for (shown, &o) in self.visible.iter_mut().zip(on) {
            *shown = o;
        }
        self.refresh_visible();
    }

    /// Every layer shown where its model is on and its own switch is on.
    pub(crate) fn refresh_visible(&mut self) {
        for entry in &self.models {
            for (i, &v) in entry.layers.clone().zip(&entry.layer_visibility) {
                if let Some(shown) = self.visible.get_mut(i) {
                    *shown = entry.visible && v;
                }
            }
        }
        self.refresh_structural_visibility();
    }

    /// The viewport goes from the view shown so far to `target` (a view's path; `None`: the 3D
    /// view): the layers, the hidden elements and the undo history of the one stay with it,
    /// those of the other come.
    pub(crate) fn swap_view_layers(&mut self, target: Option<&str>) {
        let from = self.active_plan.clone();
        if from.is_none() {
            self.parked_layers = Some((self.visible.clone(), self.models.iter().map(|e| e.layer_visibility.clone()).collect()));
            self.parked_hidden = Some(self.hidden.clone());
        }
        let history = std::mem::take(&mut self.history);
        self.parked_histories.insert(from.unwrap_or_default(), history);
        self.history = self.parked_histories.remove(target.unwrap_or_default()).unwrap_or_default();
        let hidden = match target {
            Some(path) => self.document.view_hidden(path).cloned(),
            None => self.parked_hidden.take(),
        };
        if let Some(hidden) = hidden.filter(|h| *h != self.hidden) {
            self.hidden = hidden;
            self.update_units();
        }
        match target {
            Some(path) => {
                let on = self.switches_of(path);
                self.set_viewport_switches(&on);
            }
            None => {
                let Some((visible, models)) = self.parked_layers.take() else { return };
                for (entry, layers) in self.models.iter_mut().zip(models) {
                    if entry.layer_visibility.len() == layers.len() {
                        entry.layer_visibility = layers;
                    }
                }
                for (shown, v) in self.visible.iter_mut().zip(visible) {
                    *shown = v;
                }
                self.refresh_visible();
            }
        }
    }

    /// Keeps the layer switches and the hidden elements of the view in the viewport in the
    /// document (the 3D view keeps its own in the app), and cuts it again when they changed.
    pub fn keep_view_layers(&mut self) {
        if !self.annotates { return; }
        let Some(path) = self.active_plan.clone() else { return };
        let own = self.view_switch_changes(&path, &self.viewport_switches());
        let layers = self.document.set_view_layers(&path, own);
        let hidden = self.document.set_view_hidden(&path, self.hidden.clone());
        if layers || hidden {
            self.cut_again(&path);
        }
    }

    /// Per unit of the shown model, whether `hidden` holds it (empty when it holds nothing).
    pub(crate) fn hidden_units(&self, hidden: &crate::units::UnitKeySet) -> Vec<bool> {
        let Some(index) = self.explode_index.as_deref().filter(|_| !hidden.is_empty()) else { return Vec::new() };
        (0..index.len()).map(|u| u > 0 && index.owner(u).is_some_and(|o| hidden.contains(&self.unit_key(o)))).collect()
    }

    /// Cuts a view again that was cut, through its layers as they are now.
    pub(crate) fn cut_again(&mut self, path: &str) {
        if self.document.plan(path).is_some_and(|p| p.kind.structural()) { self.tag_plans(); }
        // (what is being cut of the other views stays good)
        if self.cutting.contains(path) {
            self.cut_stale.insert(path.to_string());
        }
        if self.cuts.remove(path).is_some() {
            self.cut_view(path);
        }
    }

    /// Invalidate once, including outstanding jobs. The update loop cuts the
    /// active plan, document sheet and projections, other tabs wait until shown.
    pub fn model_switch_changed(&mut self) -> iced::Task<Message> {
        if self.surface_patterns_capped {
            self.refresh_surface_patterns();
        }
        if self.cuts.keys().any(|path| self.document.plan(path).is_some_and(|p| p.kind.structural())) {
            self.tag_plans();
        }
        self.cut_epoch += 1;
        self.cuts.clear();
        self.cut_queue.clear();
        if let Some(i) = self.active_sheet {
            return self.show_sheet(Some(i));
        }
        iced::Task::none()
    }

    /// Switches layers on or off in the view whose layers the Layers tab shows (the viewport's
    /// while it shows none).
    pub fn switch_layers(&mut self, layers: &[usize], on: bool) {
        match self.layers_of() {
            Some(LayersOf::Placed(path)) => {
                if !self.annotates { return; }
                let mut switches = self.switches_of(&path);
                for &i in layers {
                    if let Some(s) = switches.get_mut(i) {
                        *s = on;
                    }
                }
                let own = self.view_switch_changes(&path, &switches);
                if self.document.set_view_layers(&path, own) {
                    self.cut_again(&path);
                }
            }
            _ => {
                for &i in layers {
                    self.set_layer_visible(i, on);
                }
            }
        }
    }

    /// The layers the search of the Layers tab finds (all without a search).
    pub fn layers_found(&self) -> Vec<usize> {
        let Some(model) = &self.model else { return Vec::new() };
        let query = self.layers_query.trim().to_lowercase();
        let found = |name: &str| name.to_lowercase().contains(&query) || [Language::Dutch, Language::English].iter().any(|&l| layer_label(name, l).to_lowercase().contains(&query));
        (0..model.layers.len()).filter(|&i| query.is_empty() || found(&model.layers[i].name)).collect()
    }

    /// The name of the view whose layers the Layers tab shows.
    pub fn layers_view_name(&self, of: &LayersOf, l: Language) -> String {
        let path = match of {
            LayersOf::Viewport => self.active_plan.as_deref(),
            LayersOf::Placed(path) => Some(path.as_str()),
        };
        let name = path.and_then(|p| self.document.view_name(p)).map(str::to_string);
        name.unwrap_or_else(|| l.text("3D-weergave", "3D view").to_string())
    }

    /// The Layers tab: the view it applies to, a search field, Show all and Hide all, then the
    /// layers (those named "Group › Layer" under their group).
    pub fn layers_tab(&self, p: Palette, l: Language) -> Element<'static, Message> {
        let Some(model) = &self.model else {
            return text(l.text("Geen model geopend", "No model loaded")).size(12).color(p.text_muted).into();
        };
        let Some(of) = self.layers_of() else {
            let hint = if self.active_doc_sheet.is_some() {
                l.text("Kies een weergave op het blad om zijn lagen te schakelen", "Pick a view on the sheet to switch its layers")
            } else {
                l.text("Deze tab heeft geen lagen", "This tab has no layers")
            };
            return container(text(hint).size(12).color(p.text_muted).wrapping(Wrapping::WordOrGlyph)).padding([4, 8]).into();
        };
        let shown = match &of {
            LayersOf::Viewport => self.visible.clone(),
            LayersOf::Placed(path) => self.view_visibility(path),
        };
        let is_shown = move |i: usize| shown.get(i).copied().unwrap_or(true);
        let searching = !self.layers_query.trim().is_empty();
        let indent = |content: Element<'static, Message>| -> Element<'static, Message> {
            container(content).padding(Padding { top: 0.0, right: 0.0, bottom: 0.0, left: 14.0 }).width(Fill).into()
        };
        let mut body = Column::new().spacing(1);
        let mut order = self.layers_found();
        order.sort_by(|&a, &b| model.layers[a].name.to_lowercase().cmp(&model.layers[b].name.to_lowercase()));
        body = body.push(
            container(
                column![
                    row![
                        text(self.layers_view_name(&of, l)).size(12).font(FONT_BOLD).width(Fill).wrapping(Wrapping::WordOrGlyph),
                        text(order.len().to_string()).size(11).color(p.text_secondary),
                    ]
                    .spacing(6)
                    .align_y(Center),
                    text(l.text("Deze lagen gelden alleen voor deze weergave", "These layers apply to this view only")).size(10).color(p.text_secondary),
                ]
                .spacing(2),
            )
            .padding([4, 6])
            .width(Fill)
            .style(move |_| p.panel_header()),
        );
        let small = |label: &'static str, msg: Message| {
            button(text(label).size(11)).padding([2, 8]).style(move |_, s| p.ribbon_button(false, s)).on_press(msg)
        };
        body = body.push(
            row![small(l.text("Alles tonen", "Show all"), Message::AllLayers(true)), small(l.text("Alles verbergen", "Hide all"), Message::AllLayers(false))]
                .spacing(4)
                .padding([4, 0]),
        );
        let eye_icon = move |visible: bool, partly: bool| {
            svg(icons::handle(if visible || partly { icons::EYE } else { icons::EYE_OFF }))
                .width(14)
                .height(14)
                .style(move |_, _| svg::Style { color: Some(if visible { p.text_secondary } else { p.text_muted }) })
        };
        if matches!(of, LayersOf::Viewport) && self.shown_view().is_none() {
            use openaec_ui::design::a11y::{node, Node, Role};
            let query = self.layers_query.trim().to_lowercase();
            let controls = [
                (l.text("Stramienen", "Grids"), self.show_grids, Message::ToggleGrids),
                (l.text("Stramienmaten", "Grid dimensions"), self.grid_dims, Message::ToggleGridDims),
                (l.text("Niveaus", "Levels"), self.levels_3d, Message::ToggleLevels3d),
                (l.text("Werkrooster", "Work grid"), self.grid, Message::ToggleGrid),
            ];
            let mut first = true;
            for (title,active,msg) in controls {
                if !title.to_lowercase().contains(&query) { continue; }
                if first {
                    body = body.push(rule::horizontal(1));
                    first = false;
                }
                let state = if active { l.text("Aan", "On") } else { l.text("Uit", "Off") };
                let action = button(row![
                    eye_icon(active,false),
                    text(title).size(12).color(if active {p.text} else {p.text_muted}).width(Fill),
                    text(state).size(11).color(p.text_secondary),
                ].spacing(6).align_y(Center))
                    .width(Fill).padding([4,6]).style(move |_,s| p.row_button(s)).on_press(msg);
                body = body.push(node(action,Node::new(Role::ToggleButton, title).selected(active)));
            }
            if !first { body = body.push(rule::horizontal(1)); }
        }
        let layer_row = |i: usize, label: String| -> Element<'static, Message> {
            let layer = &model.layers[i];
            let visible = is_shown(i);
            let [r, g, b] = layer.color;
            let swatch = container(Space::new().width(10).height(10)).style(move |_| Palette::swatch(iced::Color::from_rgb(r, g, b)));
            button(
                row![
                    eye_icon(visible, false),
                    swatch,
                    text(label).size(12).color(if visible { p.text } else { p.text_muted }).wrapping(Wrapping::WordOrGlyph).width(Fill),
                    text(format_count(if layer.points { layer.point_count() } else { layer.triangle_count() })).size(10).color(p.text_muted),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([3, 6])
            .width(Fill)
            .style(move |_, s| p.row_button(s))
            .on_press(Message::Layer(i, !visible))
            .into()
        };
        // Layers named "Group › Layer" (a BTL panel and its member types) sit under their group,
        // which shows or hides them together; the others follow on their own.
        let mut groups: Vec<(&str, Vec<usize>)> = Vec::new();
        for &i in &order {
            if let (Some(group), _) = layer_group(&model.layers[i].name) {
                match groups.iter_mut().find(|(g, _)| *g == group) {
                    Some((_, members)) => members.push(i),
                    None => groups.push((group, vec![i])),
                }
            }
        }
        for (group, members) in &groups {
            let on = members.iter().filter(|&&i| is_shown(i)).count();
            let (all, some) = (on == members.len(), on > 0);
            let open = searching || self.open_layer_groups.contains(*group);
            use openaec_ui::icons::Icon;
            let arrow = svg(svg::Handle::from_memory(if open { Icon::DisclosureExpanded } else { Icon::DisclosureCollapsed }.bytes()))
                .width(12)
                .height(12)
                .style(move |_, _| svg::Style { color: Some(p.text_secondary) });
            let triangles: usize = members.iter().map(|&i| model.layers[i].triangle_count()).sum();
            let eye = button(eye_icon(some, some && !all)).padding([3, 4]).style(move |_, s| p.row_button(s)).on_press(Message::LayerGroup(group.to_string(), !all));
            let title = button(
                row![
                    arrow,
                    text(group.to_string()).size(12).font(FONT_BOLD).color(if some { p.text } else { p.text_muted }).wrapping(Wrapping::WordOrGlyph).width(Fill),
                    text(format_count(triangles)).size(10).color(p.text_muted),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([3, 6])
            .width(Fill)
            .style(move |_, s| p.row_button(s))
            .on_press(Message::ToggleLayerGroup(group.to_string()));
            body = body.push(row![eye, title].spacing(0).align_y(Center));
            if open {
                for &i in members {
                    body = body.push(indent(layer_row(i, layer_label(&model.layers[i].name, l))));
                }
            }
        }
        for &i in order.iter().filter(|&&i| layer_group(&model.layers[i].name).0.is_none()) {
            body = body.push(layer_row(i, layer_label(&model.layers[i].name, l)));
        }
        let search = text_input(l.text("Zoeken in lagen…", "Search layers…"), &self.layers_query).on_input(Message::LayersQuery).size(12).padding([5, 8]);
        let id = iced::widget::Id::new("layers");
        let list = scrollable(body.padding(Padding { top: 0.0, right: 4.0, bottom: 8.0, left: 0.0 })).id(id.clone()).height(Fill).spacing(4);
        // a finger drags the list, also where it starts on a row
        column![search, crate::swipe::swipe(id, false, list)].spacing(8).into()
    }
}
