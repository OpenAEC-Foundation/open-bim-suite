//! The View section of the right pane's Properties tab: the view whose layers the pane shows (the
//! view in the viewport, or the view picked on a sheet), with its name, a floor plan's cut height
//! and view depth and a section's depth typed in. A height, a depth or a scale typed is used when
//! its field is done (Enter) or left (Tab, a click elsewhere): the view's drawing is cut again and
//! its tab's section box follows. What is not valid is not used, and Escape drops what was typed.
//! A name follows its letters.

use crate::app::layers::LayersOf;
use crate::app::{App, Message};
use crate::document::{parse_elevation, shown_mm, typed_mm};
use crate::theme::Palette;
use iced::Element;
use openaec_ui::design::widgets as w;

/// A property of a view typed in the right pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewField {
    Name,
    /// A floor plan's cut above its level.
    Cut,
    /// How far a floor plan looks below its level, a section or elevation beyond its line.
    Depth,
    /// The scale it is drawn at, 1 : this.
    Scale,
    /// A floor plan's colour scheme: what is typed is the parameter picked (empty: none).
    ColourScheme,
    /// What the scheme colours: `areas` or anything else for the rooms.
    ColourSchemeOf,
    /// Where its legend stands: `beside` the drawing, in a view of its `own`, or `none`.
    ColourLegend,
    /// How an element drawing shows its bars: `lines`, or `thick` as they are.
    BarLook,
    /// What it colours them by: `diameter`, `kind`, or nothing.
    BarColours,
    /// What a plan seen from below names: `piles` alone, or the caps and beams too (nothing).
    MemberNames,
    /// What a structural plan says of its floors: the marks of their planks, or how they span.
    FloorNames,
    /// Whether a structural plan says of its walls what they are and how thick (`size`), or nothing.
    WallNames,
    /// Whether a structural plan writes the same label everywhere (nothing), or `once` to an area.
    LabelRepeat,
    /// The view whose looks this one takes over (its path): nothing that stays, a thing to do.
    Like,
    /// How high a table may be (millimetres on paper); its other rows stand beside it (empty: all
    /// under each other).
    TableHigh,
}

impl ViewField {
    /// Whether what is typed in the field waits until it is done: every number does, or a scale
    /// of 100 would first be 1. A name follows its letters.
    pub fn waits(self) -> bool {
        matches!(self, ViewField::Cut | ViewField::Depth | ViewField::Scale | ViewField::TableHigh)
    }
}

impl App {
    /// The view of the document whose properties the right pane shows: the view in the viewport
    /// or the view picked on a sheet; `None` for the 3D view (and where the pane shows no view).
    pub fn properties_view(&self) -> Option<String> {
        match self.layers_of()? {
            LayersOf::Viewport => self.active_plan.clone(),
            LayersOf::Placed(path) => Some(path),
        }
    }

    /// What a field of the View section shows: what is being typed in it, else the value in use.
    pub fn view_field_text(&self, path: &str, field: ViewField) -> String {
        if let Some((p, f, typed)) = &self.view_typing {
            if p == path && *f == field {
                return typed.clone();
            }
        }
        match field {
            ViewField::Name => self.document.view_name(path).unwrap_or_default().to_string(),
            ViewField::Cut => {
                let cut = self.document.plan(path).map(|p| p.cut).or_else(|| self.document.section(path)?.level());
                cut.map_or(String::new(), |c| format!("{c:.3}"))
            }
            ViewField::Scale => self.document.view_scale(path).map_or(String::new(), |s| s.to_string()),
            ViewField::ColourScheme => self.document.colour_scheme(path).map_or(String::new(), |s| s.by),
            ViewField::ColourSchemeOf => if self.document.colour_scheme(path).is_some_and(|s| s.of == crate::drawing::colour_fill::Of::Areas) { "areas" } else { "rooms" }.to_string(),
            ViewField::ColourLegend => self.colour_legend_place(path).to_string(),
            ViewField::BarLook => if self.bars_as_lines(path) { "lines" } else { "thick" }.to_string(),
            ViewField::BarColours => self.document.view_presentation(path)["bar_colours"].as_str().unwrap_or_default().to_string(),
            ViewField::MemberNames => self.document.view_presentation(path)["member_names"].as_str().unwrap_or_default().to_string(),
            ViewField::FloorNames => self.document.view_presentation(path)["floor_names"].as_str().unwrap_or_default().to_string(),
            ViewField::WallNames => self.document.view_presentation(path)["wall_names"].as_str().unwrap_or_default().to_string(),
            ViewField::LabelRepeat => self.document.view_presentation(path)["label_repeat"].as_str().unwrap_or_default().to_string(),
            ViewField::Like => String::new(),
            ViewField::TableHigh => self.document.view_presentation(path)["table_high"].as_str().unwrap_or_default().to_string(),
            ViewField::Depth => {
                let depth = self.document.plan(path).map(|p| p.depth).or_else(|| self.document.section(path).map(|s| s.depth));
                depth.map_or(String::new(), |d| format!("{d:.3}"))
            }
        }
    }

    /// Takes what is typed in a field of the View section: a number waits until the field is done
    /// or left; what does not wait is used as it is typed.
    pub fn hold_view_field(&mut self, field: ViewField, typed: String) {
        if !field.waits() {
            self.view_typing_waits = false;
            return self.type_view_field(field, typed);
        }
        let Some(path) = self.properties_view() else { return };
        self.view_typing = Some((path, field, typed));
        self.view_typing_waits = true;
    }

    /// Escape in a field of the View section: what is typed there is dropped.
    pub fn drop_view_field(&mut self) {
        self.view_typing_waits = false;
        self.view_typing = None;
    }

    /// Enter in a field of the View section, or it is left: what waits in it is used, as one step,
    /// on the view it was typed for, and the field shows the value in use.
    pub fn finish_view_field(&mut self) {
        if std::mem::take(&mut self.view_typing_waits) {
            if let Some((path, field, typed)) = self.view_typing.take() {
                self.use_view_field(path, field, typed);
            }
        }
        self.view_typing = None;
        self.end_typing();
    }

    /// Whether `message` comes from doing something else than typing on in the field of the View
    /// section whose value waits.
    pub fn leaves_view_field(&self, message: &Message) -> bool {
        match message {
            Message::ViewTyping(field, _) => !self.view_typing.as_ref().is_some_and(|(_, f, _)| f == field),
            Message::ViewFieldDone | Message::ViewFieldDrop | Message::ViewFieldTab(_) => false,
            _ => crate::app::common::leaving::leaves_a_field(message),
        }
    }

    /// Takes a value for a field of the View section, and uses it when it is valid.
    pub fn type_view_field(&mut self, field: ViewField, typed: String) {
        let Some(path) = self.properties_view() else { return };
        self.use_view_field(path, field, typed);
    }

    fn use_view_field(&mut self, path: String, field: ViewField, typed: String) {
        // picked from a list, not typed: used at once
        match field {
            ViewField::ColourScheme => return self.set_view_colour_by(&path, &typed),
            ViewField::ColourSchemeOf => return self.set_view_colour_of(&path, typed == "areas"),
            ViewField::ColourLegend => return self.set_colour_legend_place(&path, &typed),
            ViewField::BarLook => return self.set_bar_look(&path, "bar_look", &typed),
            ViewField::BarColours => return self.set_bar_look(&path, "bar_colours", &typed),
            ViewField::MemberNames => {
                if self.document.plan(&path).is_some_and(|p| p.kind.structural()) {
                    self.present(&path, "member_names", typed.into());
                    self.view_changed(&path);
                }
                return;
            }
            ViewField::FloorNames => {
                if self.document.plan(&path).is_some_and(|p| p.kind == crate::document::PlanKind::Structural) {
                    self.present(&path, "floor_names", typed.into());
                    self.view_changed(&path);
                }
                return;
            }
            ViewField::WallNames => {
                if self.document.plan(&path).is_some_and(|p| p.kind == crate::document::PlanKind::Structural) {
                    self.present(&path, "wall_names", typed.into());
                    self.view_changed(&path);
                }
                return;
            }
            ViewField::LabelRepeat => {
                if self.document.plan(&path).is_some_and(|p| p.kind == crate::document::PlanKind::Structural) {
                    self.present(&path, "label_repeat", typed.into());
                    self.view_changed(&path);
                }
                return;
            }
            ViewField::Like => return self.look_like(&path, &typed),
            ViewField::TableHigh => {
                self.present(&path, "table_high", typed.into());
                return self.tag_plans();
            }
            _ => {}
        }
        let drawn_again = match field {
            ViewField::Name => {
                self.document.set_view_name(&path, &typed);
                false
            }
            ViewField::Cut => parse_elevation(&typed).is_some_and(|cut| {
                if self.document.section(&path).is_some_and(|s| s.level().is_some()) {
                    self.document.set_section_level(&path, cut)
                } else {
                    self.document.plan(&path).is_some_and(|p| p.cut != cut) && self.document.set_cut(&path, cut)
                }
            }),
            ViewField::Depth => parse_elevation(&typed).is_some_and(|depth| self.document.set_view_depth(&path, depth)),
            ViewField::Scale => {
                // (what a view draws, and how it is hatched, may depend on its scale)
                let was = self.document.view_scale(&path);
                if let Some(scale) = crate::document::typed_number(typed.trim().trim_start_matches("1:")).filter(|s| (1.0..=100_000.0).contains(s)) {
                    self.document.set_view_scale(&path, scale);
                }
                self.document.view_scale(&path) != was
            }
            ViewField::ColourScheme | ViewField::ColourSchemeOf | ViewField::ColourLegend | ViewField::BarLook | ViewField::BarColours | ViewField::MemberNames | ViewField::FloorNames | ViewField::WallNames | ViewField::LabelRepeat | ViewField::Like | ViewField::TableHigh => false,
        };
        if drawn_again {
            self.view_changed(&path);
        }
        self.view_typing = Some((path, field, typed));
    }

    /// The floor plans that view `path` can take its looks from: the others of its kind that show
    /// a floor.
    pub fn plans_like(&self, path: &str) -> Vec<&crate::document::PlanView> {
        let Some(plan) = self.document.plan(path) else { return Vec::new() };
        let table = |p: &crate::document::PlanView| p.presentation["schedule"].is_object() || p.presentation["legend"].is_object();
        self.document.plans().iter().filter(|p| p.path != path && p.kind == plan.kind && !table(p)).collect()
    }

    /// Has floor plan `path` look as plan `from` does: its scale, the height it is cut at and how
    /// deep it looks, and what it says of floors, members and walls. What stands on it stays.
    fn look_like(&mut self, path: &str, from: &str) {
        const KEYS: [&str; 11] = [crate::drawing::view_look::CLASSES, "member_names", "floor_names", "wall_names", "label_repeat", "bar_look", "bar_colours", "drawingStyle", "grids", "section_marks", "sheet_frame"];
        let Some((cut, depth, scale, all)) = self.plans_like(path).into_iter().find(|p| p.path == from).map(|p| (p.cut, p.depth, p.scale, p.presentation.clone())) else { return };
        for key in KEYS {
            if self.document.view_presentation(path)[key] != all[key] {
                self.present(path, key, all[key].clone());
            }
        }
        self.document.set_cut(path, cut);
        self.document.set_view_depth(path, depth);
        self.document.set_view_scale(path, scale);
        self.view_typing = None;
        self.view_changed(path);
        self.tag_plans();
    }

    /// A view's heights or depth changed: its drawing is cut again where it was cut, its tab's
    /// section box follows, and the sheet bar shows its cut height.
    pub(crate) fn view_changed(&mut self, path: &str) {
        self.cut_again(path);
        self.fit_plan_section(path);
        if let Some((plan, typed)) = &mut self.cut_edit {
            if let Some(view) = self.document.plan(path).filter(|_| plan.as_str() == path) {
                *typed = format!("{:.3}", view.cut);
            }
        }
    }
}

/// One of a list to pick from: what it stands for, and how it is named.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub key: String,
    pub label: String,
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// A property to pick: its label, and the list it is picked from.
pub fn pick_row<'a>(p: Palette, label: &str, pick: Element<'a, Message>) -> Element<'a, Message> {
    w::control_row(p.look, label, pick)
}

/// A field to type in, known by `label` to what reads the screen or drives the app.
pub fn said_field<'a>(input: iced::widget::TextInput<'a, Message>, label: &str, value: &str) -> Element<'a, Message> {
    use openaec_ui::design::a11y::{node, Node, Role};
    node(input, Node::new(Role::TextField, label).value(value.to_string()))
}

/// A property to type in: its label, and a field that sends what is typed.
pub fn field_row(p: Palette, label: &str, value: String, field: ViewField) -> Element<'static, Message> {
    // a length the label gives in metres is shown and typed in millimetres
    let metres = label.contains("(m)");
    let label = &*label.replace("(m)", "(mm)");
    let value = if metres { shown_mm(&value) } else { value };
    let typed = move |typed: String| Message::ViewTyping(field, if metres { typed_mm(&typed) } else { typed });
    let input = w::text_field_named(p.look, label, "", &value, Some(typed), Some(Message::ViewFieldDone), w::Density::Compact, None);
    w::control_row(p.look, label, crate::app::common::leaving::leaving(input, Message::ViewFieldDone, Message::ViewFieldDrop, Message::ViewFieldTab))
}
