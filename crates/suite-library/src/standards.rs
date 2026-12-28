//! The drawing standard in the Library product: the kinds of drawing and the settings under
//! them on the page, and the fields of the picked one in the right pane.
//!
//! The standard is the project's own ([`App::standard`]), the Dutch one until it is changed, and
//! goes into the project's IFCX file, one node per setting (`bim_library::drawing`). A change is
//! kept only when the standard still holds together; otherwise the pane says why not.

use crate::{tile, tile_more, Category, TILE};
use crate::app::{App, Message, FONT_BOLD};
use crate::theme::Palette;
use bim_library::drawing::{self, scale_text, Discipline, DrawingKind, Line, LinePattern, LineStyle, Origin, Pen, Standard, TextStyle, View};
use bim_library::{Lang, LibraryError, Names};
use iced::mouse;
use iced::widget::canvas::{self, Frame, LineDash, Path, Stroke};
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::menu::pick_list;
use iced::widget::{button, canvas as canvas_widget, checkbox, column, container, row, text, text_input, Column, Space};
use iced::{Center, Color, Element, Fill, Length, Point, Rectangle, Task};
use openaec_ui::Language;
use serde_json::Value;

pub use crate::app::kinds::library::standards::Setting;

pub use crate::app::kinds::library::standards::Part;

pub use crate::app::kinds::library::standards::Field;

pub use crate::app::kinds::library::standards::StandardMessage;

pub use crate::app::kinds::library::standards::StandardView;

pub use crate::document::typed_number as number;

/// Dashes and gaps as typed: numbers with spaces or semicolons between them; none for a
/// continuous line.
fn dashes(text: &str) -> Result<Vec<f64>, LibraryError> {
    text.split(|c: char| c.is_whitespace() || c == ';').filter(|part| !part.is_empty()).map(|part| number(part).ok_or(LibraryError::NotPositive)).collect()
}

/// A pen's widths at scales as typed: "100=0.35 200=0.25", with "1:" before a scale or not.
fn scaled(text: &str) -> Result<std::collections::BTreeMap<u32, f64>, LibraryError> {
    let unknown = || LibraryError::UnknownSetting(text.trim().to_string());
    text.split(|c: char| c.is_whitespace() || c == ';')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (scale, width) = part.split_once('=').ok_or_else(unknown)?;
            Ok((scale.trim().trim_start_matches("1:").parse().map_err(|_| unknown())?, number(width).ok_or(LibraryError::NotPositive)?))
        })
        .collect()
}

/// A pen's widths at scales as they are typed: "100=0.35 200=0.25".
pub fn scaled_text(at: &std::collections::BTreeMap<u32, f64>) -> String {
    at.iter().map(|(scale, width)| format!("{scale}={width}")).collect::<Vec<_>>().join(" ")
}

/// The patterns of a file of AutoCAD linetypes the standard does not have yet go into it; how
/// many did.
pub fn take_lin(standard: &mut Standard, text: &str) -> usize {
    let new: Vec<LinePattern> = drawing::from_lin(text, drawing::LIN_WIDTH).into_iter().filter(|p| standard.line_pattern(&p.key).is_none()).collect();
    let taken = new.len();
    standard.line_patterns.extend(new);
    taken
}

fn rename(names: &mut Names, lang: Lang, value: &str) -> Result<(), LibraryError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(LibraryError::NoKey);
    }
    match lang {
        Lang::Nl => names.nl = value.into(),
        Lang::En => names.en = value.into(),
        Lang::De => names.de = value.into(),
        Lang::Fr => names.fr = value.into(),
    }
    Ok(())
}

/// A view's key, as IFCX holds it.
fn view_key(view: View) -> &'static str {
    match view {
        View::Plan => "plan",
        View::CeilingPlan => "ceiling-plan",
        View::Section => "section",
        View::Elevation => "elevation",
        View::Model => "model",
    }
}

/// Sets `field` of `picked` to `value`. The standard stays as it was when it would no longer
/// hold together, and the error says why.
pub fn set(standard: &mut Standard, picked: &Setting, field: Field, value: &str, lang: Lang) -> Result<(), LibraryError> {
    let unknown = || LibraryError::UnknownSetting(value.trim().to_string());
    let mut next = standard.clone();
    match picked {
        Setting::Kind(key) => {
            let kind = next.kinds.iter_mut().find(|k| &k.key == key).ok_or_else(unknown)?;
            match field {
                Field::Name => rename(&mut kind.names, lang, value)?,
                Field::Code => kind.code = value.trim().into(),
                Field::Number => kind.number = value.trim().into(),
                Field::Discipline => kind.discipline = Discipline::ALL.into_iter().find(|d| d.code() == value).ok_or_else(unknown)?,
                Field::View => kind.view = View::ALL.into_iter().find(|v| view_key(*v) == value).ok_or_else(unknown)?,
                Field::Scale => {
                    let scale: u32 = value.trim().trim_start_matches("1:").parse().map_err(|_| unknown())?;
                    kind.scales.retain(|s| *s != scale);
                    kind.scales.insert(0, scale);
                }
                Field::Cut => kind.cut = value.into(),
                Field::Beyond => kind.beyond = value.into(),
                Field::Hidden => kind.hidden = value.into(),
                Field::Text => kind.text = value.into(),
                Field::Line(line) => {
                    if value.is_empty() {
                        kind.lines.remove(&line);
                    } else {
                        kind.lines.insert(line, value.into());
                    }
                }
                Field::Width | Field::Height | Field::Dashes | Field::Scaled | Field::Pen | Field::Pattern | Field::Colour => return Err(unknown()),
            }
        }
        Setting::LinePattern(key) => {
            let style = next.line_patterns.iter_mut().find(|s| &s.key == key).ok_or_else(unknown)?;
            match field {
                Field::Name => rename(&mut style.names, lang, value)?,
                Field::Dashes => style.dashes = dashes(value)?,
                _ => return Err(unknown()),
            }
        }
        Setting::Pen(key) => {
            let pen = next.pens.iter_mut().find(|p| &p.key == key).ok_or_else(unknown)?;
            match field {
                Field::Width => {
                    pen.width = number(value).ok_or(LibraryError::NotPositive)?;
                    pen.names = Names::same(&format!("{} mm", pen.width));
                }
                Field::Scaled => pen.at = scaled(value)?,
                _ => return Err(unknown()),
            }
        }
        Setting::LineStyle(key) => {
            let style = next.line_styles.iter_mut().find(|s| &s.key == key).ok_or_else(unknown)?;
            match field {
                Field::Name => rename(&mut style.names, lang, value)?,
                Field::Pen => style.pen = value.into(),
                Field::Pattern => style.pattern = value.into(),
                // nothing typed is no colour of its own
                Field::Colour => style.colour = if value.trim().is_empty() { None } else { Some(crate::materials::colour_of(value).ok_or_else(unknown)?) },
                _ => return Err(unknown()),
            }
        }
        Setting::TextStyle(key) => {
            let style = next.text_styles.iter_mut().find(|t| &t.key == key).ok_or_else(unknown)?;
            let Field::Height = field else { return Err(unknown()) };
            style.height = number(value).ok_or(LibraryError::NotPositive)?;
            style.names = Names::same(&format!("{} mm", style.height));
        }
        // a scale is its number: there is nothing to set of it
        Setting::Scale(_) => return Err(unknown()),
    }
    next.check()?;
    *standard = next;
    Ok(())
}

/// Draws kind `key` at `scale` too, or no longer; its last scale stays.
pub fn toggle_scale(standard: &mut Standard, key: &str, scale: u32) -> Result<(), LibraryError> {
    let mut next = standard.clone();
    let kind = next.kinds.iter_mut().find(|k| k.key == key).ok_or_else(|| LibraryError::UnknownSetting(key.into()))?;
    if kind.scales.contains(&scale) {
        kind.scales.retain(|s| *s != scale);
    } else {
        kind.scales.push(scale);
    }
    next.check()?;
    *standard = next;
    Ok(())
}

/// Adds a scale typed as "1:25" or "25"; the scales stay in order.
pub fn add_scale(standard: &mut Standard, typed: &str) -> Result<u32, LibraryError> {
    let scale: u32 = typed.trim().trim_start_matches("1:").trim().parse().map_err(|_| LibraryError::UnknownSetting(typed.trim().to_string()))?;
    if scale == 0 {
        return Err(LibraryError::NotPositive);
    }
    if standard.scales.contains(&scale) {
        return Err(LibraryError::Duplicate(scale_text(scale)));
    }
    standard.scales.push(scale);
    standard.scales.sort_unstable();
    Ok(scale)
}

/// A line style, a pen or a text style more, with a first value to change; what it is now.
pub fn add(standard: &mut Standard, part: Part) -> Setting {
    let fresh = |prefix: &str, taken: &[&str]| bim_library::first_free(1, |n| format!("{prefix}-{n}"), |key| taken.contains(&key));
    match part {
        Part::LinePattern => {
            let key = fresh("pattern", &standard.line_patterns.iter().map(|s| s.key.as_str()).collect::<Vec<_>>());
            standard.line_patterns.push(LinePattern { key: key.clone(), names: Names::new("nieuw lijnpatroon", "new line pattern", "neues Linienmuster", "nouveau motif de ligne"), dashes: vec![12.0, 3.0], number: None });
            Setting::LinePattern(key)
        }
        Part::Pen => {
            let key = fresh("pen", &standard.pens.iter().map(|p| p.key.as_str()).collect::<Vec<_>>());
            standard.pens.push(Pen { names: Names::same("0.5 mm"), ..Pen::new(&key, 0.5) });
            Setting::Pen(key)
        }
        Part::LineStyle => {
            // drawn with the standard's first pen and pattern until they are picked
            let key = fresh("line", &standard.line_styles.iter().map(|s| s.key.as_str()).collect::<Vec<_>>());
            let (pen, pattern) = (standard.pens.first().map(|p| p.key.clone()).unwrap_or_default(), standard.line_patterns.first().map(|p| p.key.clone()).unwrap_or_default());
            standard.line_styles.push(LineStyle { key: key.clone(), names: Names::new("nieuwe lijnstijl", "new line style", "neuer Linienstil", "nouveau style de ligne"), pen, pattern, colour: None });
            Setting::LineStyle(key)
        }
        Part::TextStyle => {
            let key = fresh("text", &standard.text_styles.iter().map(|t| t.key.as_str()).collect::<Vec<_>>());
            standard.text_styles.push(TextStyle { key: key.clone(), names: Names::same("2.5 mm"), height: 2.5 });
            Setting::TextStyle(key)
        }
    }
}

/// Takes `setting` out of the standard; refused while a kind of drawing or a line style still
/// uses it.
pub fn remove(standard: &mut Standard, setting: &Setting) -> Result<(), LibraryError> {
    let mut next = standard.clone();
    match setting {
        Setting::Kind(key) => next.kinds.retain(|k| &k.key != key),
        Setting::LinePattern(key) => next.line_patterns.retain(|s| &s.key != key),
        Setting::Pen(key) => next.pens.retain(|p| &p.key != key),
        Setting::LineStyle(key) => next.line_styles.retain(|s| &s.key != key),
        Setting::TextStyle(key) => next.text_styles.retain(|t| &t.key != key),
        Setting::Scale(scale) => next.scales.retain(|s| s != scale),
    }
    next.check()?;
    *standard = next;
    Ok(())
}

/// A kind of drawing of the office's own, drawn by the rules of the standard's first kind until
/// they are set; its key, or none when the standard has no kind to take the rules of.
pub fn add_kind(standard: &mut Standard) -> Option<String> {
    let like = standard.kinds.first()?.clone();
    let key = bim_library::first_free(1, |n| format!("own-{n}"), |key| standard.kind(key).is_some());
    let names = Names::new("nieuwe tekeningsoort", "new kind of drawing", "neue Zeichnungsart", "nouveau type de dessin");
    standard.kinds.push(DrawingKind { key: key.clone(), names, code: String::new(), number: String::new(), origin: Origin::Own, ..like });
    Some(key)
}

/// What a drawing draws a line for, as the pane names it.
fn line_name(line: Line, l: Language) -> &'static str {
    match line {
        Line::Cut => l.text("Doorgesneden", "Cut"),
        Line::Beyond => l.text("Daarachter", "Beyond"),
        Line::Hidden => l.text("Verborgen", "Hidden"),
        Line::Grid => l.text("Stramien en peil", "Grid and level"),
        Line::Section => l.text("Snedelijn", "Section line"),
    }
}

fn view_name(view: View, l: Language) -> &'static str {
    match view {
        View::Plan => l.text("bovenaanzicht", "plan"),
        View::CeilingPlan => l.text("plafond", "ceiling plan"),
        View::Section => l.text("doorsnede", "section"),
        View::Elevation => l.text("aanzicht", "elevation"),
        View::Model => "3D",
    }
}

fn discipline_name(discipline: Discipline, l: Language) -> &'static str {
    match discipline {
        Discipline::General => l.text("algemeen", "general"),
        Discipline::Architecture => l.text("bouwkundig", "architecture"),
        Discipline::Structure => l.text("constructief", "structure"),
        Discipline::Services => l.text("installaties", "services"),
    }
}

fn origin_name(origin: Origin, l: Language) -> &'static str {
    match origin {
        Origin::Template => l.text("uit de template", "from the template"),
        Origin::Practice => l.text("uit de praktijk", "from practice"),
        Origin::Own => l.text("eigen", "own"),
    }
}

/// A line style's dashes as they are typed: "24 3 0.5 3".
fn dashes_text(dashes: &[f64]) -> String {
    dashes.iter().map(f64::to_string).collect::<Vec<_>>().join(" ")
}

/// One of a list to pick from.
#[derive(Debug, Clone, PartialEq)]
struct Choice {
    pub key: String,
    pub label: String,
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

#[easy_ext::ext(StandardsExt)]
pub impl App {
    fn standard_update(&mut self, message: StandardMessage) -> Task<Message> {
        let (picked, lettered) = (self.standard_view.picked.clone(), self.lettering());
        let typing = matches!(message, StandardMessage::Typed(..));
        let outcome = match message {
            StandardMessage::Pick(setting) => {
                self.standard_view = StandardView { picked: Some(setting), ..StandardView::default() };
                return Task::none();
            }
            StandardMessage::Typed(field, typed, lang) => {
                self.standard_view.draft = Some((field, typed.clone(), lang));
                if !field.live() {
                    return Task::none();
                }
                picked.map(|picked| set(&mut self.standard, &picked, field, &typed, lang))
            }
            StandardMessage::Done => match (picked, self.standard_view.draft.clone()) {
                (Some(picked), Some((field, typed, lang))) => Some(set(&mut self.standard, &picked, field, &typed, lang)),
                _ => None,
            },
            StandardMessage::Set(field, value) => picked.map(|picked| set(&mut self.standard, &picked, field, &value, Lang::En)),
            StandardMessage::Scale(scale) => match picked {
                Some(Setting::Kind(key)) => Some(toggle_scale(&mut self.standard, &key, scale)),
                _ => None,
            },
            StandardMessage::Hatched(on) => {
                if let Some(Setting::Kind(key)) = &picked {
                    if let Some(kind) = self.standard.kinds.iter_mut().find(|k| &k.key == key) {
                        kind.hatched = on;
                    }
                }
                Some(Ok(()))
            }
            StandardMessage::AddKind => {
                if let Some(key) = add_kind(&mut self.standard) {
                    self.standard_view = StandardView { picked: Some(Setting::Kind(key)), ..StandardView::default() };
                }
                return Task::none();
            }
            StandardMessage::Add(part) => {
                let added = add(&mut self.standard, part);
                self.standard_view = StandardView { picked: Some(added), ..StandardView::default() };
                return Task::none();
            }
            StandardMessage::OpenLin => {
                let dialog = crate::app::dialog_titled("AutoCAD linetypes").add_filter("LIN", &["lin"]);
                return crate::app::ask(
                    dialog,
                    // (read through the handle, so it works in the browser too)
                    |dialog| async move {
                        let file = dialog.pick_file().await?;
                        Some(String::from_utf8(file.read().await).map_err(|why| why.to_string()))
                    },
                    |read| Message::Standard(StandardMessage::LinRead(read)),
                );
            }
            StandardMessage::LinRead(read) => {
                match read {
                    None => {}
                    Some(Err(why)) => self.standard_view.refused = Some(why),
                    Some(Ok(text)) => {
                        let taken = take_lin(&mut self.standard, &text);
                        (self.standard_view.refused, self.standard_view.lin) = (None, Some(format!("{taken}")));
                    }
                }
                return Task::none();
            }
            StandardMessage::SaveLin => {
                let text = drawing::lin(&self.standard.line_patterns, drawing::LIN_WIDTH);
                let dialog = crate::app::dialog_titled("AutoCAD linetypes").set_file_name("open-bim-suite.lin").add_filter("LIN", &["lin"]);
                return crate::app::ask(
                    dialog,
                    move |dialog| async move {
                        let file = dialog.save_file().await?;
                        Some(file.write(text.as_bytes()).await.map(|()| file.file_name()).map_err(|why| why.to_string()))
                    },
                    |saved| Message::Standard(StandardMessage::LinSaved(saved)),
                );
            }
            StandardMessage::LinSaved(saved) => {
                match saved {
                    None => {}
                    Some(Ok(name)) => (self.standard_view.refused, self.standard_view.lin) = (None, Some(name)),
                    Some(Err(why)) => self.standard_view.refused = Some(why),
                }
                return Task::none();
            }
            StandardMessage::ScaleTyped(typed) => {
                self.standard_view.scale = typed;
                return Task::none();
            }
            StandardMessage::AddScale => {
                let typed = self.standard_view.scale.clone();
                match add_scale(&mut self.standard, &typed) {
                    Ok(scale) => self.standard_view = StandardView { picked: Some(Setting::Scale(scale)), ..StandardView::default() },
                    Err(why) => self.standard_view.refused = Some(why.to_string()),
                }
                return Task::none();
            }
            StandardMessage::Remove => {
                if let Some(picked) = &picked {
                    match remove(&mut self.standard, picked) {
                        Ok(()) => self.standard_view = StandardView::default(),
                        Err(why) => self.standard_view.refused = Some(why.to_string()),
                    }
                }
                return Task::none();
            }
        };
        match outcome {
            // taken; a name or a code goes on being typed, as it was typed
            Some(Ok(())) => {
                if !typing {
                    self.standard_view.draft = None;
                }
                self.standard_view.refused = None;
            }
            // refused: what was typed stays in its field, with the reason under the fields
            Some(Err(why)) => self.standard_view.refused = Some(why.to_string()),
            None => {}
        }
        // the texts and the labels of the drawings have the height of their text style
        if self.follow_lettering(&lettered) {
            self.tag_plans();
        }
        Task::none()
    }

    /// Takes over the drawing standard an opened project's file holds: its nodes, as the reader
    /// gives them under [`crate::export::ifcx::STANDARDS`].
    fn adopt_standard_impl(&mut self, nodes: &Value) {
        if let Ok(mut standards) = drawing::read(&serde_json::json!({ "data": nodes })) {
            if !standards.is_empty() {
                self.standard = standards.remove(0).brought_up();
                self.standard_view = StandardView::default();
            }
        }
    }

    /// The tiles of a category of the standard on the Library page: its kinds of drawing, its
    /// scales, its line patterns, its line weights, its line styles or its text styles, each with a look at it. A
    /// click picks one (its fields are in the right pane); the last tile makes one more.
    fn standard_tiles(&self, p: Palette, l: Language, category: Category) -> Vec<Element<'_, Message>> {
        let lang = crate::explorer_tab::lang(l);
        let standard = &self.standard;
        let picked = &self.standard_view.picked;
        let pick = |setting: Setting| Some(Message::Standard(StandardMessage::Pick(setting)));
        // a line as a pen and a line pattern draw it
        let sample = |dashes: &[f64], width: f64| -> Element<'_, Message> { canvas_widget(LineSample::new(dashes, width, p.text)).width(Fill).height(14).into() };
        // how many line styles use a setting
        let styled = |uses: &dyn Fn(&LineStyle) -> bool| format!("{}: {}", l.text("Lijnstijlen", "Line styles"), standard.line_styles.iter().filter(|style| uses(style)).count());
        // how many kinds of drawing use a setting
        let used = |uses: &dyn Fn(&DrawingKind) -> bool| format!("{}: {}", l.text("Tekeningsoorten", "Kinds of drawing"), standard.kinds.iter().filter(|kind| uses(kind)).count());
        let more = |label: &'static str, message: StandardMessage| tile_more(p, label, Message::Standard(message));
        match category {
            Category::Kinds => {
                let mut tiles: Vec<Element<'_, Message>> = standard
                    .kinds
                    .iter()
                    .map(|kind| {
                        let setting = Setting::Kind(kind.key.clone());
                        // what is cut, what is seen beyond it and what is hidden, as the kind
                        // draws them at its usual scale: in their line styles, or by its pens
                        let shown = |line: Line| -> Element<'_, Message> {
                            let drawn = standard.stroke(kind, line, kind.scales.first().copied().unwrap_or(100));
                            let (width, ink) = drawn.as_ref().map_or((0.25, p.text), |d| (d.width, d.colour.map_or(p.text, |c| Color::from_rgb8(c[0], c[1], c[2]))));
                            let dashes: Vec<f64> = drawn.map_or(Vec::new(), |d| d.dashes.iter().map(|mm| mm / d.width).collect());
                            canvas_widget(LineSample::new(&dashes, width, ink)).width(Fill).height(14).into()
                        };
                        let look = column![shown(Line::Cut), shown(Line::Beyond), shown(Line::Hidden)].spacing(8);
                        let scales = kind.scales.iter().map(|scale| scale_text(*scale)).collect::<Vec<_>>().join(", ");
                        let about = format!("{} · {} · {scales}", kind.code, kind.discipline.code());
                        tile(p, look.into(), kind.names.get(lang).to_string(), about, *picked == Some(setting.clone()), pick(setting))
                    })
                    .collect();
                tiles.push(more(l.text("+ Tekeningsoort", "+ Kind of drawing"), StandardMessage::AddKind));
                tiles
            }
            Category::Scales => {
                let mut tiles: Vec<Element<'_, Message>> = standard
                    .scales
                    .iter()
                    .map(|&scale| {
                        let setting = Setting::Scale(scale);
                        let look = container(text(scale_text(scale)).size(26).color(p.text)).width(Fill).align_x(Center);
                        let name = format!("{} {}", l.text("Schaal", "Scale"), scale_text(scale));
                        tile(p, look.into(), name, used(&|kind| kind.scales.contains(&scale)), *picked == Some(setting.clone()), pick(setting))
                    })
                    .collect();
                // a scale more is typed
                let name = l.text("Schaal erbij: 1:25", "A scale more: 1:25");
                let typed = text_input(name, &self.standard_view.scale).on_input(|typed| Message::Standard(StandardMessage::ScaleTyped(typed))).on_submit(Message::Standard(StandardMessage::AddScale)).size(12).padding([6, 8]).width(TILE);
                tiles.push(openaec_ui::design::a11y::named(typed, openaec_ui::design::a11y::Role::TextField, name));
                tiles
            }
            Category::LinePatterns => {
                let mut tiles: Vec<Element<'_, Message>> = standard
                    .line_patterns
                    .iter()
                    .map(|style| {
                        let setting = Setting::LinePattern(style.key.clone());
                        let about = format!("{} · {}", used(&|kind| kind.hidden == style.key), styled(&|line| line.pattern == style.key));
                        tile(p, sample(&style.dashes, 0.35), style.names.get(lang).to_string(), about, *picked == Some(setting.clone()), pick(setting))
                    })
                    .collect();
                tiles.push(more(l.text("+ Lijnpatroon", "+ Line pattern"), StandardMessage::Add(Part::LinePattern)));
                // AutoCAD's linetypes, in and out
                tiles.push(more(l.text("AutoCAD-lijntypen inlezen (.lin)", "Read AutoCAD linetypes (.lin)"), StandardMessage::OpenLin));
                tiles.push(more(l.text("Opslaan als AutoCAD-lijntypen (.lin)", "Save as AutoCAD linetypes (.lin)"), StandardMessage::SaveLin));
                tiles
            }
            Category::Pens => {
                let mut tiles: Vec<Element<'_, Message>> = standard
                    .pens
                    .iter()
                    .map(|pen| {
                        let setting = Setting::Pen(pen.key.clone());
                        let about = format!("{} · {}", used(&|kind| kind.cut == pen.key || kind.beyond == pen.key), styled(&|line| line.pen == pen.key));
                        tile(p, sample(&[], pen.width), pen.names.get(lang).to_string(), about, *picked == Some(setting.clone()), pick(setting))
                    })
                    .collect();
                tiles.push(more(l.text("+ Lijndikte", "+ Line weight"), StandardMessage::Add(Part::Pen)));
                tiles
            }
            Category::LineStyles => {
                let mut tiles: Vec<Element<'_, Message>> = standard
                    .line_styles
                    .iter()
                    .map(|style| {
                        let setting = Setting::LineStyle(style.key.clone());
                        // the line as it is drawn: its pen, its pattern and its colour
                        let (pen, pattern) = (standard.pen(&style.pen), standard.line_pattern(&style.pattern));
                        let ink = style.colour.map_or(p.text, |c| Color::from_rgb8(c[0], c[1], c[2]));
                        let look: Element<'_, Message> = canvas_widget(LineSample::new(pattern.map_or(&[][..], |pattern| pattern.dashes.as_slice()), pen.map_or(0.25, |pen| pen.width), ink)).width(Fill).height(14).into();
                        let about = format!("{} · {} · {}", pen.map_or("", |pen| pen.names.get(lang)), pattern.map_or("", |pattern| pattern.names.get(lang)), used(&|kind| kind.lines.values().any(|line| line == &style.key)));
                        tile(p, look, style.names.get(lang).to_string(), about, *picked == Some(setting.clone()), pick(setting))
                    })
                    .collect();
                tiles.push(more(l.text("+ Lijnstijl", "+ Line style"), StandardMessage::Add(Part::LineStyle)));
                tiles
            }
            Category::TextStyles => {
                let mut tiles: Vec<Element<'_, Message>> = standard
                    .text_styles
                    .iter()
                    .map(|style| {
                        let setting = Setting::TextStyle(style.key.clone());
                        // its capitals as high on screen as a line of that many millimetres is wide
                        let look = container(text("Abc 123").size((style.height as f32 * LineSample::SCALE).clamp(8.0, 40.0)).color(p.text)).width(Fill).align_x(Center);
                        tile(p, look.into(), style.names.get(lang).to_string(), used(&|kind| kind.text == style.key), *picked == Some(setting.clone()), pick(setting))
                    })
                    .collect();
                tiles.push(more(l.text("+ Tekststijl", "+ Text style"), StandardMessage::Add(Part::TextStyle)));
                tiles
            }
            _ => Vec::new(),
        }
    }

    /// The right pane of the Library product: the fields of what is picked of the standard.
    fn standard_pane(&self, p: Palette, l: Language) -> Element<'static, Message> {
        let lang = crate::explorer_tab::lang(l);
        let standard = &self.standard;
        let view = &self.standard_view;
        let refused = view.refused.as_ref().map(|why| {
            let refused = l.text("Niet overgenomen: de standaard zou dan niet meer kloppen.", "Not taken: the standard would no longer hold together.");
            text(format!("{refused} ({why})")).size(11).color(p.accent).wrapping(Wrapping::Word)
        });
        let Some(picked) = &view.picked else {
            let hint = l.text("Kies een tekeningsoort of een instelling op de pagina om haar in te stellen.", "Pick a kind of drawing or a setting on the page to set it up.");
            return container(column![text(hint).size(12).color(p.text_muted).wrapping(Wrapping::Word)].push(refused).spacing(8)).padding(8).into();
        };
        let typed = |field: Field, value: String| -> Element<'_, StandardMessage> {
            let shown = match &view.draft {
                Some((f, text, _)) if *f == field => text.clone(),
                _ => value,
            };
            text_input("", &shown).on_input(move |text| StandardMessage::Typed(field, text, lang)).on_submit(StandardMessage::Done).size(12).padding([2, 6]).into()
        };
        let pick = |field: Field, choices: Vec<Choice>, key: &str| -> Element<'_, StandardMessage> {
            let now = choices.iter().find(|c| c.key == key).cloned();
            pick_list(choices, now, move |c: Choice| StandardMessage::Set(field, c.key)).text_size(12).padding([2, 6]).width(Fill).into()
        };
        let pens = || standard.pens.iter().map(|pen| Choice { key: pen.key.clone(), label: pen.names.get(lang).to_string() }).collect::<Vec<_>>();
        let mut fields = Column::new().spacing(6);
        let title;
        match picked {
            Setting::Kind(key) => {
                let Some(kind) = standard.kind(key) else { return Space::new().into() };
                title = kind.names.get(lang).to_string();
                let disciplines = Discipline::ALL.map(|d| Choice { key: d.code().into(), label: format!("{} · {}", d.code(), discipline_name(d, l)) }).to_vec();
                let views = View::ALL.map(|v| Choice { key: view_key(v).into(), label: view_name(v, l).into() }).to_vec();
                let scales = kind.scales.iter().map(|s| Choice { key: s.to_string(), label: scale_text(*s) }).collect::<Vec<_>>();
                let styles = standard.line_patterns.iter().map(|s| Choice { key: s.key.clone(), label: s.names.get(lang).to_string() }).collect::<Vec<_>>();
                let texts = standard.text_styles.iter().map(|t| Choice { key: t.key.clone(), label: t.names.get(lang).to_string() }).collect::<Vec<_>>();
                // every scale of the standard: on when this kind is drawn at it
                let chips = row(standard.scales.iter().map(|&scale| {
                    let on = kind.scales.contains(&scale);
                    button(text(scale_text(scale)).size(11).color(if on { p.text } else { p.text_muted })).padding([2, 6]).style(move |_, s| p.ribbon_button(on, s)).on_press(StandardMessage::Scale(scale)).into()
                }))
                .spacing(3)
                .wrap();
                fields = fields
                    .push(labelled(p, l.text("Naam", "Name"), typed(Field::Name, kind.names.get(lang).to_string())))
                    .push(labelled(p, "Code", typed(Field::Code, kind.code.clone())))
                    .push(labelled(p, l.text("Nummer", "Number"), typed(Field::Number, kind.number.clone())))
                    .push(labelled(p, "Discipline", pick(Field::Discipline, disciplines, kind.discipline.code())))
                    .push(labelled(p, l.text("Aanzicht", "View"), pick(Field::View, views, view_key(kind.view))))
                    .push(labelled(p, l.text("Schaal", "Scale"), pick(Field::Scale, scales, &kind.scales.first().map(u32::to_string).unwrap_or_default())))
                    .push(labelled(p, l.text("Getekend op", "Drawn at"), chips.into()))
                    .push(labelled(p, l.text("Doorgesneden", "Cut"), pick(Field::Cut, pens(), &kind.cut)))
                    .push(labelled(p, l.text("Daarachter", "Beyond"), pick(Field::Beyond, pens(), &kind.beyond)))
                    .push(labelled(p, l.text("Verborgen", "Hidden"), pick(Field::Hidden, styles, &kind.hidden)))
                    .push(labelled(p, l.text("Tekst", "Text"), pick(Field::Text, texts, &kind.text)));
                // each line in a line style of its own, or left to the pens above
                fields = fields.push(text(l.text("Lijnstijl per lijn", "Line style per line")).size(11).color(p.text_muted));
                for line in Line::ALL {
                    let mut styles = vec![Choice { key: String::new(), label: l.text("volgens de pennen hierboven", "by the pens above").to_string() }];
                    styles.extend(standard.line_styles.iter().map(|s| Choice { key: s.key.clone(), label: s.names.get(lang).to_string() }));
                    fields = fields.push(labelled(p, line_name(line, l), pick(Field::Line(line), styles, kind.lines.get(&line).map_or("", String::as_str))));
                }
                fields = fields
                    .push(checkbox(kind.hatched).label(l.text("Doorgesneden materiaal arceren", "Hatch what is cut")).on_toggle(StandardMessage::Hatched).size(14).text_size(12))
                    .push(labelled(p, l.text("Herkomst", "Origin"), text(origin_name(kind.origin, l)).size(12).color(p.text_secondary).into()));
            }
            Setting::LinePattern(key) => {
                let Some(style) = standard.line_pattern(key) else { return Space::new().into() };
                title = style.names.get(lang).to_string();
                fields = fields
                    .push(labelled(p, l.text("Naam", "Name"), typed(Field::Name, style.names.get(lang).to_string())))
                    .push(labelled(p, l.text("Strepen en tussenruimtes", "Dashes and gaps"), typed(Field::Dashes, dashes_text(&style.dashes))))
                    .push(text(l.text("In lijndiktes: streep, ruimte, streep, ruimte. Leeg is een doorgetrokken lijn.", "In line widths: dash, gap, dash, gap. Empty is a continuous line.")).size(11).color(p.text_muted).wrapping(Wrapping::Word))
                    .push(canvas_widget(LineSample::new(&style.dashes, 0.5, p.text)).width(Fill).height(16));
            }
            Setting::Pen(key) => {
                let Some(pen) = standard.pen(key) else { return Space::new().into() };
                title = pen.names.get(lang).to_string();
                fields = fields
                    .push(labelled(p, l.text("Breedte (mm)", "Width (mm)"), typed(Field::Width, pen.width.to_string())))
                    .push(labelled(p, l.text("Per schaal", "At a scale"), typed(Field::Scaled, scaled_text(&pen.at))))
                    .push(text(l.text("Een andere breedte op een schaal: 100=0.35 200=0.25. Leeg is overal dezelfde breedte.", "Another width at a scale: 100=0.35 200=0.25. Empty is the same width at every scale.")).size(11).color(p.text_muted).wrapping(Wrapping::Word))
                    .push(canvas_widget(LineSample::new(&[], pen.width, p.text)).width(Fill).height(16));
            }
            Setting::LineStyle(key) => {
                let Some(style) = standard.line_style(key) else { return Space::new().into() };
                title = style.names.get(lang).to_string();
                let patterns = standard.line_patterns.iter().map(|s| Choice { key: s.key.clone(), label: s.names.get(lang).to_string() }).collect::<Vec<_>>();
                let dashes = standard.line_pattern(&style.pattern).map_or(&[][..], |pattern| pattern.dashes.as_slice());
                let ink = style.colour.map_or(p.text, |c| Color::from_rgb8(c[0], c[1], c[2]));
                fields = fields
                    .push(labelled(p, l.text("Naam", "Name"), typed(Field::Name, style.names.get(lang).to_string())))
                    .push(labelled(p, l.text("Lijndikte", "Line weight"), pick(Field::Pen, pens(), &style.pen)))
                    .push(labelled(p, l.text("Lijnpatroon", "Line pattern"), pick(Field::Pattern, patterns, &style.pattern)))
                    .push(labelled(p, l.text("Kleur", "Colour"), typed(Field::Colour, style.colour.map(crate::materials::hex).unwrap_or_default())))
                    .push(text(l.text("Een kleur als #rrggbb. Leeg is de kleur van wat getekend wordt.", "A colour as #rrggbb. Empty is the colour of what is drawn.")).size(11).color(p.text_muted).wrapping(Wrapping::Word))
                    .push(canvas_widget(LineSample::new(dashes, standard.pen(&style.pen).map_or(0.25, |pen| pen.width), ink)).width(Fill).height(16));
            }
            Setting::TextStyle(key) => {
                let Some(style) = standard.text_style(key) else { return Space::new().into() };
                title = style.names.get(lang).to_string();
                fields = fields.push(labelled(p, l.text("Hoogte (mm)", "Height (mm)"), typed(Field::Height, style.height.to_string())));
            }
            Setting::Scale(scale) => {
                title = scale_text(*scale);
                // the kinds of drawing made at it: while there are any, it stays
                let users: Vec<&str> = standard.kinds.iter().filter(|k| k.scales.contains(scale)).map(|k| k.names.get(lang)).collect();
                let users = if users.is_empty() { l.text("geen tekeningsoort", "no kind of drawing").to_string() } else { users.join(", ") };
                fields = fields.push(labelled(p, l.text("Gebruikt door", "Used by"), text(users).size(12).color(p.text_secondary).wrapping(Wrapping::Word).into()));
            }
        }
        // what came of a file of linetypes, under the fields of a line pattern
        if let (Setting::LinePattern(_), Some(lin)) = (picked, &view.lin) {
            fields = fields.push(text(format!("{}: {lin}", l.text("AutoCAD-lijntypen", "AutoCAD linetypes"))).size(11).color(p.text_muted).wrapping(Wrapping::Word));
        }
        fields = fields.push(button(text(l.text("Verwijderen", "Remove")).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(StandardMessage::Remove)).push(refused);
        let pane = column![text(title).size(14).font(FONT_BOLD).color(p.text), fields].spacing(10);
        Element::from(container(pane).padding(8)).map(Message::Standard)
    }
}

/// A field of the right pane: its label, and what sets it.
fn labelled<'a>(p: Palette, label: &'static str, control: Element<'a, StandardMessage>) -> Element<'a, StandardMessage> {
    let field = row![text(label).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2)), container(control).width(Length::FillPortion(3))].spacing(8).align_y(Center);
    // the label names the field beside it
    openaec_ui::design::a11y::named(field, openaec_ui::design::a11y::Role::Label, label)
}

/// A line as a pen and a line style draw it: its width in millimetres on paper as pixels, its
/// dashes as multiples of that width.
pub(crate) struct LineSample {
    dashes: Vec<f32>,
    width: f32,
    ink: Color,
}

impl LineSample {
    /// Pixels per millimetre on paper, so the widths can be told apart on screen.
    const SCALE: f32 = 4.0;

    pub(crate) fn new(dashes: &[f64], width: f64, ink: Color) -> Self {
        let width = (width as f32 * Self::SCALE).max(1.0);
        Self { dashes: dashes.iter().map(|d| (*d as f32 * width).max(1.0)).collect(), width, ink }
    }
}

impl<M> canvas::Program<M> for LineSample {
    type State = ();

    fn draw(&self, _state: &(), renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("LineSample");
        let mut frame = Frame::new(renderer, bounds.size());
        let y = bounds.height / 2.0;
        let line = Path::line(Point::new(0.0, y), Point::new(bounds.width, y));
        frame.stroke(&line, Stroke { line_dash: LineDash { segments: &self.dashes, offset: 0 }, ..Stroke::default().with_color(self.ink).with_width(self.width) });
        vec![frame.into_geometry()]
    }
}
