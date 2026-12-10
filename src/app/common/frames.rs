//! Frames of the opened files: the Frames tab of the right pane, where the windows, doors and
//! curtain walls to take are filtered, counted and selected, and taking them over as a model of
//! their own beside the files they came from.

use crate::app::{App, Message as AppMessage, SideTab, Status, FONT_BOLD};
use crate::model::{ElementKey, Model};
use crate::selection::Pickable;
use crate::theme::Palette;
use iced::widget::text::Wrapping;
use iced::widget::{button, checkbox, column, row, text, text_input};
use iced::{Center, Element, Length};
use openaec_ui::Language;
use std::sync::Arc;
use suite_domain::scene::frame_candidate::{frames_model, FrameCandidate};
use suite_domain::scene::frame_filter::{said_of, FrameFilter, FrameKind};

/// The format of a model of frames taken over; its elements are not taken over again.
const FRAMES: &str = "frames";

/// A field of the Frames tab that is typed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Layer,
    Name,
    Level,
    Property,
    Value,
    WidthFrom,
    WidthTo,
    HeightFrom,
    HeightTo,
}

#[derive(Debug, Clone)]
pub enum Message {
    Kind(FrameKind, bool),
    Typed(Field, String),
    Select,
    TakeOver,
}

/// The Frames tab: the filter as typed (sizes in millimetres) and how many frames it finds.
#[derive(Debug, Clone)]
pub struct Panel {
    pub windows: bool,
    pub doors: bool,
    pub curtain_walls: bool,
    pub layer: String,
    pub name: String,
    pub level: String,
    pub property: String,
    pub value: String,
    pub width: (String, String),
    pub height: (String, String),
    /// The frames found when the filter or the files last changed; `None` before the first count.
    pub found: Option<usize>,
}

impl Default for Panel {
    fn default() -> Self {
        let empty = || (String::new(), String::new());
        Self { windows: true, doors: true, curtain_walls: true, layer: String::new(), name: String::new(), level: String::new(), property: String::new(), value: String::new(), width: empty(), height: empty(), found: None }
    }
}

impl Panel {
    fn typed(&mut self, field: Field) -> &mut String {
        match field {
            Field::Layer => &mut self.layer,
            Field::Name => &mut self.name,
            Field::Level => &mut self.level,
            Field::Property => &mut self.property,
            Field::Value => &mut self.value,
            Field::WidthFrom => &mut self.width.0,
            Field::WidthTo => &mut self.width.1,
            Field::HeightFrom => &mut self.height.0,
            Field::HeightTo => &mut self.height.1,
        }
    }

    /// The filter typed: millimetres as metres, a size that is no number as no limit.
    pub fn filter(&self) -> FrameFilter {
        let metres = |typed: &String| typed.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0).map(|v| v / 1000.0);
        FrameFilter {
            windows: self.windows,
            doors: self.doors,
            curtain_walls: self.curtain_walls,
            layer: self.layer.clone(),
            name: self.name.clone(),
            level: self.level.clone(),
            property: self.property.clone(),
            value: self.value.clone(),
            width: (metres(&self.width.0), metres(&self.width.1)),
            height: (metres(&self.height.0), metres(&self.height.1)),
        }
    }
}

impl App {
    /// The opened files with their place among the models, the frames model left out.
    fn frame_sources(&self) -> Vec<(u32, Arc<Model>)> {
        let files: Vec<(u32, Arc<Model>)> = if self.models.is_empty() {
            self.model.iter().map(|m| (0, m.clone())).collect()
        } else {
            self.models.iter().enumerate().map(|(i, entry)| (i as u32, entry.model.clone())).collect()
        };
        files.into_iter().filter(|(_, m)| m.format != FRAMES).collect()
    }

    /// The frames `filter` takes, as the scene numbers them, each with what to say of it and the
    /// frame it makes where it is shown.
    fn frames_found(&self, filter: &FrameFilter) -> Vec<(u64, FrameCandidate, Vec<(String, String)>)> {
        let Some(scene) = self.model.clone() else { return Vec::new() };
        let mut out = Vec::new();
        for (index, file) in self.frame_sources() {
            for found in filter.find(&file) {
                let Some(shown) = scene.element_with_key(ElementKey { model: index, source: found.id }) else { continue };
                // measured where it is shown: a file may have been moved or turned
                let Some(frame) = scene.frame_candidate(shown, None) else { continue };
                out.push((shown, frame, said_of(&found, &file, &file.file_name())));
            }
        }
        out
    }

    /// Counts the frames the tab's filter finds.
    pub(in crate::app) fn count_frames(&mut self) {
        self.frames.found = Some(self.frames_found(&self.frames.filter()).len());
    }

    pub(in crate::app) fn update_frames(&mut self, message: Message) {
        match message {
            Message::Kind(kind, on) => {
                match kind {
                    FrameKind::Window => self.frames.windows = on,
                    FrameKind::Door => self.frames.doors = on,
                    FrameKind::CurtainWall => self.frames.curtain_walls = on,
                }
                self.count_frames();
            }
            Message::Typed(field, typed) => {
                *self.frames.typed(field) = typed;
                self.count_frames();
            }
            Message::Select => self.select_frames(),
            Message::TakeOver => self.take_frames_over(),
        }
    }

    /// Selects the frames the tab's filter finds, and shows the tab.
    pub(in crate::app) fn select_frames(&mut self) {
        let found = self.frames_found(&self.frames.filter());
        self.sel.clear();
        self.sel.extend(found.iter().map(|f| Pickable::Element(f.0)));
        self.selection_changed();
        self.frames.found = Some(found.len());
        self.side_tab = SideTab::Frames;
        self.status = Status::Loaded(format!("{} frames selected", found.len()));
    }

    /// Takes frames over as a model of their own: of those the tab's filter finds, the selected
    /// ones, or all of them with none selected. The new frames are left selected.
    pub(in crate::app) fn take_frames_over(&mut self) {
        let mut found = self.frames_found(&self.frames.filter());
        let picked: std::collections::HashSet<u64> = self.sel.items().iter().filter_map(|i| if let Pickable::Element(id) = i { Some(*id) } else { None }).collect();
        if found.iter().any(|f| picked.contains(&f.0)) {
            found.retain(|f| picked.contains(&f.0));
        }
        if found.is_empty() {
            self.status = Status::Error("No windows, doors or curtain walls to take over".into());
            return;
        }
        let ids: Vec<u64> = found.iter().map(|f| f.0).collect();
        self.add_model(Arc::new(frames_model("Frames", &found)));
        let (Some(scene), Some(index)) = (self.model.clone(), self.models.len().checked_sub(1)) else { return };
        self.sel.clear();
        self.sel.extend(ids.iter().filter_map(|id| scene.element_with_key(ElementKey { model: index as u32, source: *id })).map(Pickable::Element));
        self.selection_changed();
        self.count_frames();
        self.side_tab = SideTab::Frames;
        self.status = Status::Loaded(format!("{} frames taken over", ids.len()));
    }

    /// The Frames tab of the right pane.
    pub(in crate::app) fn frames_tab(&self, p: Palette, l: Language) -> Element<'_, AppMessage> {
        let section = |title: &str| text(title.to_uppercase()).size(11).font(FONT_BOLD).color(p.group_label);
        let note = |words: String| text(words).size(11).color(p.text_muted).wrapping(Wrapping::WordOrGlyph);
        let panel = &self.frames;
        let send = |m: Message| AppMessage::Frames(m);
        let kind = |label: &'static str, kind: FrameKind, on: bool| checkbox(on).label(label).size(14).text_size(12).on_toggle(move |on| AppMessage::Frames(Message::Kind(kind, on)));
        let input = |hint: &str, value: &str, field: Field| text_input(hint, value).on_input(move |typed| AppMessage::Frames(Message::Typed(field, typed))).size(12).padding([3, 6]);
        let labelled = |label: &'static str, value: &str, field: Field| {
            row![text(label).size(12).color(p.text_secondary).width(Length::Fixed(96.0)), openaec_ui::design::a11y::named(input("", value, field), openaec_ui::design::a11y::Role::Label, label)].spacing(4).align_y(Center)
        };
        let range = |label: &'static str, from: &str, to: &str, fields: (Field, Field)| {
            row![text(label).size(12).color(p.text_secondary).width(Length::Fixed(96.0)), input("min", from, fields.0), input("max", to, fields.1)].spacing(4).align_y(Center)
        };
        let mut rows = column![section(l.text("Kozijnen", "Frames"))].spacing(6);
        rows = rows
            .push(kind(l.text("Ramen", "Windows"), FrameKind::Window, panel.windows))
            .push(kind(l.text("Deuren", "Doors"), FrameKind::Door, panel.doors))
            .push(kind(l.text("Vliesgevels", "Curtain walls"), FrameKind::CurtainWall, panel.curtain_walls))
            .push(labelled(l.text("Laag", "Layer"), &panel.layer, Field::Layer))
            .push(labelled(l.text("Naam", "Name"), &panel.name, Field::Name))
            .push(labelled(l.text("Niveau", "Level"), &panel.level, Field::Level))
            .push(labelled(l.text("Eigenschap", "Property"), &panel.property, Field::Property))
            .push(labelled(l.text("Waarde", "Value"), &panel.value, Field::Value))
            .push(range(l.text("Breedte (mm)", "Width (mm)"), &panel.width.0, &panel.width.1, (Field::WidthFrom, Field::WidthTo)))
            .push(range(l.text("Hoogte (mm)", "Height (mm)"), &panel.height.0, &panel.height.1, (Field::HeightFrom, Field::HeightTo)))
            .push(note(l.text("Jokertekens: * en ?, | voor of", "Wildcards: * and ?, | for or").to_string()));
        let ready = self.model.is_some();
        let found = panel.found.filter(|_| ready);
        if let Some(found) = found {
            rows = rows.push(text(format!("{found} {}", l.text("kozijnen gevonden", "frames found"))).size(12).color(p.text));
        }
        let some = found.is_none_or(|n| n > 0) && ready;
        rows = rows.push(
            row![
                button(text(l.text("Selecteren", "Select")).size(12)).padding([4, 12]).style(move |_, s| p.primary_button(s)).on_press_maybe(some.then(|| send(Message::Select))),
                button(text(l.text("Kozijnen overnemen", "Take frames over")).size(12)).padding([4, 12]).style(move |_, s| p.primary_button(s)).on_press_maybe(some.then(|| send(Message::TakeOver))),
            ]
            .spacing(4),
        );
        rows.into()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Layer;

    /// A box along x of `size` (width, depth, height) with its lower corner at `at`.
    fn boxed(layer: &mut Layer, id: u64, at: [f32; 3], size: [f32; 3], class: &str) {
        let base = layer.vertex_count() as u32;
        let first = layer.indices.len() as u32;
        for i in 0..8u32 {
            layer.positions.extend([at[0] + size[0] * (i & 1) as f32, at[1] + size[1] * ((i >> 1) & 1) as f32, at[2] + size[2] * ((i >> 2) & 1) as f32]);
        }
        const QUADS: [[u32; 4]; 6] = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        for q in QUADS {
            layer.indices.extend([q[0], q[1], q[2], q[0], q[2], q[3]].map(|i| base + i));
        }
        layer.elements.push((id, first, 36));
        layer.props.push((id, serde_json::json!({"IfcType": class, "Name": format!("{class} {id}")}).to_string()));
    }

    fn building() -> Arc<Model> {
        let mut layer = Layer { name: "Building".into(), ..Layer::default() };
        boxed(&mut layer, 1, [1.0, 0.0, 0.9], [1.2, 0.1, 1.5], "IfcWindow");
        boxed(&mut layer, 2, [4.0, 0.0, 0.9], [2.4, 0.1, 1.5], "IfcWindow");
        boxed(&mut layer, 3, [8.0, 0.0, 0.0], [0.93, 0.1, 2.315], "IfcDoor");
        boxed(&mut layer, 4, [0.0, 0.1, 0.0], [10.0, 0.3, 3.0], "IfcWall");
        Arc::new(Model::new("building.ifc".into(), "IFC", vec![layer]))
    }

    fn selected(app: &App) -> Vec<u64> {
        app.sel.items().iter().filter_map(|i| if let Pickable::Element(id) = i { Some(*id) } else { None }).collect()
    }

    #[test]
    fn selects_the_frames_and_leaves_the_wall() {
        let mut app = App::default();
        app.set_model(building());
        app.select_frames();
        assert_eq!(selected(&app), [1, 2, 3]);
    }

    #[test]
    fn takes_every_frame_over_as_a_model_of_its_own_and_not_twice() {
        let mut app = App::default();
        app.set_model(building());
        app.take_frames_over();
        assert_eq!(app.models.len(), 2);
        let frames = app.models[1].model.clone();
        assert_eq!(frames.format, FRAMES);
        assert_eq!(frames.layers[0].elements.len(), 3);
        let window = frames.frame_candidate(1, None).unwrap();
        assert!((window.width - 1.2).abs() < 1e-4 && (window.height - 1.5).abs() < 1e-4, "{window:?}");
        assert_eq!(selected(&app).len(), 3, "the new frames are selected");
        // the frames model is not a source of frames itself
        app.sel.clear();
        app.select_frames();
        assert_eq!(selected(&app).len(), 3);
    }

    #[test]
    fn takes_only_the_selected_frames_over() {
        let mut app = App::default();
        app.set_model(building());
        app.sel.extend([Pickable::Element(3), Pickable::Element(4)]);
        app.take_frames_over();
        let frames = app.models[1].model.clone();
        assert_eq!(frames.layers[0].elements.len(), 1, "the door; a wall is no frame");
        let door = frames.frame_candidate(3, None).unwrap();
        assert!((door.width - 0.93).abs() < 1e-4, "{door:?}");
    }

    #[test]
    fn the_tab_counts_what_its_filter_finds_as_it_is_typed() {
        let mut app = App::default();
        app.set_model(building());
        let _ = app.update(AppMessage::SideTab(SideTab::Frames));
        assert_eq!(app.frames.found, Some(3));
        let _ = app.update(AppMessage::Frames(Message::Kind(FrameKind::Door, false)));
        assert_eq!(app.frames.found, Some(2));
        // sizes are typed in millimetres, with a comma or a point
        let _ = app.update(AppMessage::Frames(Message::Typed(Field::WidthFrom, "2000,5".into())));
        assert_eq!(app.frames.found, Some(1));
        let _ = app.update(AppMessage::Frames(Message::Typed(Field::Name, "*window 1".into())));
        assert_eq!(app.frames.found, Some(0));
        let _ = app.update(AppMessage::Frames(Message::Typed(Field::WidthFrom, "wide".into())));
        assert_eq!(app.frames.found, Some(1), "a size that is no number asks nothing");
    }

    #[test]
    fn the_tab_selects_and_takes_over_what_its_filter_finds() {
        let mut app = App::default();
        app.set_model(building());
        let _ = app.update(AppMessage::Frames(Message::Kind(FrameKind::Door, false)));
        let _ = app.update(AppMessage::Frames(Message::Select));
        assert_eq!(selected(&app), [1, 2]);
        assert_eq!(app.side_tab, SideTab::Frames);
        // the wall alone is selected: no frame of the filter, so all the filter finds are taken
        app.sel.clear();
        app.sel.extend([Pickable::Element(4)]);
        let _ = app.update(AppMessage::Frames(Message::TakeOver));
        assert_eq!(app.models[1].model.layers[0].elements.len(), 2);
        assert_eq!(app.frames.found, Some(2), "the frames taken over are not counted as frames to take");
    }

    #[test]
    fn says_so_when_there_is_nothing_to_take_over() {
        let mut app = App::default();
        let mut layer = Layer { name: "Walls".into(), ..Layer::default() };
        boxed(&mut layer, 4, [0.0, 0.0, 0.0], [10.0, 0.3, 3.0], "IfcWall");
        app.set_model(Arc::new(Model::new("walls.ifc".into(), "IFC", vec![layer])));
        app.take_frames_over();
        assert!(app.models.len() <= 1);
        assert!(matches!(app.status, Status::Error(_)));
    }
}
