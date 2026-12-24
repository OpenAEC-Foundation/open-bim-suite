//! View templates in the Library product: what a drawing of a kind shows in a phase
//! (`bim_library::template`).
//!
//! The page shows the view templates of the source as tiles, each with its phase. The right
//! pane shows the picked one: its phase, its kind of drawing and its scale, whether dimensions
//! and levels are written, the drawing set that annotates it, its rules in the order they are
//! tried, and how a few sample elements are drawn by it.
//!
//! A view template of the project is changed here: its name, scale and phase, whether dimensions
//! and levels are written, the drawing set that annotates it, the detail and the hatching of
//! what no rule takes, and per rule whether its elements show, faint or not, in what detail, and
//! its place in the order. A small sample building is drawn as the template draws it, in plan, in
//! section or as the drawing it is for, so a change is seen at once. A template of another library is taken into the project as a copy.
//!
//! A rule is added (it is tried last, so it changes nothing until it is set and moved up) and
//! the IFC classes it takes are typed between commas, with a property they must have: so bars of
//! one diameter or kind get a colour of their own ("Diameter = 16", "Kind = stirrup").
//!
//! A pen and a colour are picked per rule, and a view of the Modeller follows a template.

use crate::ext::library::*;
use crate::app::{App, Message, FONT_BOLD};
use crate::theme::Palette;
use bim_library::annotate::Described;
use bim_library::template::{Detail, Look, Phase, ViewTemplate};
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::menu::pick_list;
use openaec_ui::design::a11y::action::button;
use iced::widget::{checkbox, column, container, row, text, text_input, Column};
use iced::{Center, Element, Fill};
use openaec_ui::Language;

pub use crate::app::kinds::library::view_templates::Field;

pub use crate::app::kinds::library::view_templates::Flag;

pub use crate::app::kinds::library::view_templates::PenSlot;

/// A choice in a list, with the text it shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice<T> {
    pub value: T,
    pub label: String,
}

impl<T> std::fmt::Display for Choice<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

pub use crate::app::kinds::library::view_templates::ViewTemplateMessage;

pub use crate::app::kinds::library::view_templates::ViewTemplateView;

/// A scale as it is typed: "100", "1:50".
pub fn scale_of(typed: &str) -> Option<u32> {
    let typed = typed.trim();
    typed.strip_prefix("1:").unwrap_or(typed).trim().parse::<u32>().ok().filter(|scale| *scale > 0)
}

fn own_of<'a>(app: &'a mut App, picked: Option<&str>) -> Option<&'a mut ViewTemplate> {
    let project = app.libraries.source == crate::Source::Project;
    picked.filter(|_| project).and_then(|key| app.library.view_template_mut(key))
}

/// The classes a pane shows the look of: what a Dutch plan has, and what a phase adds.
const SAMPLES: [&str; 8] = ["IfcWall", "IfcSlab", "IfcDoor", "IfcSpace", "IfcMember", "IfcFurniture", "IfcDuctSegment", "IfcGridAxis"];

/// The property a rule asks, as it is typed.
fn asked((key, value): &(String, String)) -> String {
    if value.is_empty() { key.clone() } else { format!("{key} = {value}") }
}

fn detail_name(detail: Detail, l: Language) -> &'static str {
    match detail {
        Detail::Outline => l.text("omtrek", "outline"),
        Detail::Coarse => l.text("één arcering", "one hatch"),
        Detail::Layers => l.text("lagen", "layers"),
        Detail::Full => l.text("volledig", "all of it"),
    }
}

/// A look in a line: hidden, or its detail, whether it is hatched, its pens and whether it is
/// faint; what it leaves open is not said.
pub fn look_line(look: &Look, l: Language) -> String {
    if look.hidden {
        return l.text("niet getoond", "not shown").to_string();
    }
    let mut parts: Vec<String> = look.detail.iter().map(|detail| detail_name(*detail, l).to_string()).collect();
    parts.extend(look.hatched.map(|hatched| if hatched { l.text("gearceerd", "hatched") } else { l.text("niet gearceerd", "not hatched") }.to_string()));
    parts.extend(look.cut.iter().map(|pen| format!("{} {pen}", l.text("pen gesneden", "cut pen"))));
    parts.extend(look.beyond.iter().map(|pen| format!("{} {pen}", l.text("pen aanzicht", "seen pen"))));
    if look.faint {
        parts.push(l.text("grijs", "faint").to_string());
    }
    if parts.is_empty() {
        l.text("zoals de tekeningsoort", "as the kind of drawing").to_string()
    } else {
        parts.join(" · ")
    }
}

#[easy_ext::ext(ViewTemplatesExt)]
pub impl App {
    fn view_template_update(&mut self, message: ViewTemplateMessage) {
        let picked = self.view_template_view.picked.clone();
        let picked = picked.as_deref();
        let changes = !matches!(message, ViewTemplateMessage::Pick(_));
        match message {
            ViewTemplateMessage::On(on) => {
                // (one that builds on this one would go round)
                let fits = on.as_deref().is_none_or(|on| self.library.template_known(on).is_some() && self.library.template_pile(on).iter().all(|t| Some(t.key.as_str()) != picked));
                if let Some(template) = own_of(self, picked).filter(|_| fits) {
                    template.on = on;
                }
            }
            ViewTemplateMessage::Pick(key) => self.view_template_view = ViewTemplateView { picked: Some(key), ..ViewTemplateView::default() },
            ViewTemplateMessage::Copy(key) => {
                let from = self.shown_shelf().and_then(|shelf| self.shelf(shelf).view_template(&key).cloned());
                if let Some(from) = from {
                    let key = self.library.copy_view_template(&from);
                    self.view_template_view = ViewTemplateView { picked: Some(key), ..ViewTemplateView::default() };
                    self.show_in_project(crate::Category::ViewTemplates);
                }
            }
            ViewTemplateMessage::Remove => {
                if let Some(key) = own_of(self, picked).map(|t| t.key.clone()) {
                    self.library.remove_view_template(&key);
                    self.view_template_view = ViewTemplateView::default();
                }
            }
            ViewTemplateMessage::Typed(field, typed) => {
                if let Some(template) = own_of(self, picked) {
                    match field {
                        Field::Name => {
                            if !typed.trim().is_empty() {
                                template.names = bim_library::Names::same(typed.trim());
                            }
                        }
                        Field::Scale => {
                            if let Some(scale) = scale_of(&typed) {
                                template.scale = scale;
                            }
                        }
                        Field::Address => {
                            if let Some(sheet) = &mut template.sheet {
                                sheet.address = typed.trim().to_string();
                            }
                        }
                        // taken once every word is a part; until then it stays as typed
                        Field::Sheet if typed.trim().is_empty() => template.sheet = None,
                        Field::Sheet => {
                            if let Some(rows) = bim_library::template::SheetLayout::rows_of(&typed) {
                                let usual = bim_library::template::SheetLayout { chains: true, ..Default::default() };
                                template.sheet.get_or_insert(usual).rows = rows;
                            }
                        }
                    }
                    self.view_template_view.typing = Some((field, typed));
                }
            }
            ViewTemplateMessage::Phase(phase) => {
                if let Some(template) = own_of(self, picked) {
                    template.phase = phase;
                }
            }
            ViewTemplateMessage::Set(flag, on) => {
                if let Some(template) = own_of(self, picked) {
                    match flag {
                        Flag::Dimensions => template.dimensions = on,
                        Flag::Levels => template.levels = on,
                        Flag::ForNew => template.for_new = on,
                        Flag::Hatched => template.otherwise.hatched = Some(on),
                        Flag::Chains | Flag::LabelBars | Flag::LabelCastIn => {
                            if let Some(sheet) = &mut template.sheet {
                                match flag {
                                    Flag::Chains => sheet.chains = on,
                                    Flag::LabelBars => sheet.label_bars = on,
                                    _ => sheet.label_cast_in = on,
                                }
                            }
                        }
                        Flag::Shown(rule) => {
                            if let Some(rule) = template.rules.iter_mut().find(|r| r.key == rule) {
                                rule.look.hidden = !on;
                            }
                        }
                        Flag::Faint(rule) => {
                            if let Some(rule) = template.rules.iter_mut().find(|r| r.key == rule) {
                                rule.look.faint = on;
                            }
                        }
                    }
                }
            }
            ViewTemplateMessage::DrawingSet(set) => {
                // (a set the project does not have is not named)
                let has = set.as_deref().is_none_or(|key| self.library.drawing_set(key).is_some());
                if let Some(template) = own_of(self, picked).filter(|_| has) {
                    template.drawing_set = set;
                }
            }
            ViewTemplateMessage::Detail(rule, detail) => {
                if let Some(template) = own_of(self, picked) {
                    match rule {
                        None => template.otherwise.detail = detail,
                        Some(rule) => {
                            if let Some(rule) = template.rules.iter_mut().find(|r| r.key == rule) {
                                rule.look.detail = detail;
                            }
                        }
                    }
                }
            }
            ViewTemplateMessage::Move(rule, up) => {
                if let Some(template) = own_of(self, picked) {
                    template.move_rule(&rule, up);
                }
            }
            ViewTemplateMessage::RuleRemove(rule) => {
                if let Some(template) = own_of(self, picked) {
                    template.remove_rule(&rule);
                }
            }
            ViewTemplateMessage::RuleAdd => {
                let names = bim_library::Names::new("nieuwe regel", "new rule", "neue Regel", "nouvelle règle");
                if let Some(template) = own_of(self, picked) {
                    template.add_rule(names);
                    self.view_template_view.classes = None;
                }
            }
            ViewTemplateMessage::Pen(rule, slot, pen) => {
                // (a pen the drawing standard does not have is not named)
                let has = pen.as_deref().is_none_or(|key| self.standard.pens.iter().any(|p| p.key == key));
                if let Some(of) = own_of(self, picked).filter(|_| has).and_then(|template| template.rules.iter_mut().find(|r| r.key == rule)) {
                    match slot {
                        PenSlot::Cut => of.look.cut = pen,
                        PenSlot::Beyond => of.look.beyond = pen,
                    }
                }
            }
            ViewTemplateMessage::Colour(rule, typed) => {
                // taken once it is a colour (or empty: none); until then it stays as typed
                let colour = if typed.trim().is_empty() { Some(None) } else { crate::materials::colour_of(&typed).map(Some) };
                if let Some(of) = own_of(self, picked).and_then(|template| template.rules.iter_mut().find(|r| r.key == rule)) {
                    if let Some(colour) = colour {
                        of.look.colour = colour;
                    }
                    self.view_template_view.colour = Some((rule, typed));
                }
            }
            ViewTemplateMessage::Classes(rule, typed) => {
                if let Some(of) = own_of(self, picked).and_then(|template| template.rules.iter_mut().find(|r| r.key == rule)) {
                    of.filter.classes = bim_library::annotate::list(&typed);
                    self.view_template_view.classes = Some((rule, typed));
                }
            }
            ViewTemplateMessage::Property(rule, typed) => {
                if let Some(of) = own_of(self, picked).and_then(|template| template.rules.iter_mut().find(|r| r.key == rule)) {
                    let (key, value) = typed.split_once('=').unwrap_or((&typed, ""));
                    of.filter.property = Some((key.trim().to_string(), value.trim().to_string())).filter(|(key, _)| !key.is_empty());
                    self.view_template_view.property = Some((rule, typed));
                }
            }
        }
        // the views that follow a template are drawn by it as it is now
        if changes {
            self.templates_changed();
        }
    }

    /// The view templates of the source shown as tiles: the phase as its look, the name, and
    /// its scale with how many rules it has.
    fn view_template_tiles(&self, p: Palette, l: Language, library: &bim_library::Library) -> Vec<Element<'_, Message>> {
        let lang = crate::explorer_tab::lang(l);
        library
            .view_templates
            .iter()
            .map(|template| {
                let look = container(text(template.phase.code()).size(26).color(p.text)).width(iced::Fill).align_x(iced::Center);
                let on = template.on.as_deref().and_then(|on| library.template_known(on)).map(|t| t.name(lang));
                let (look, about) = if template.kind.is_empty() || !template.key.contains(&template.phase.code().to_lowercase()) {
                    // a layer, or a drawing of a discipline: what it builds on
                    let sign = if template.scale > 0 { format!("1:{}", template.scale) } else { "≡".to_string() };
                    let about = on.map_or_else(|| l.text("de onderste laag", "the lowest layer").to_string(), |on| format!("{} {on}", l.text("op", "on")));
                    (container(text(sign).size(22).color(p.text)).width(iced::Fill).align_x(iced::Center), about)
                } else {
                    (look, format!("{} · 1:{}", template.phase.name(lang), template.scale))
                };
                let on = self.view_template_view.picked.as_deref() == Some(template.key.as_str());
                crate::tile(p, look.into(), template.name(lang).to_string(), about, on, Some(Message::ViewTemplate(ViewTemplateMessage::Pick(template.key.clone()))))
            })
            .collect()
    }

    /// The right pane for the view templates: the picked one.
    fn view_template_pane<'a>(&'a self, p: Palette, l: Language, library: &'a bim_library::Library) -> Element<'a, Message> {
        let lang = crate::explorer_tab::lang(l);
        let Some(template) = self.view_template_view.picked.as_deref().and_then(|key| library.view_template(key)) else {
            let hint = l.text("Klik een tekeningtemplate om te zien wat het toont.", "Click a drawing template to see what it shows.");
            return container(text(hint).size(12).color(p.text_muted).wrapping(Wrapping::Word)).padding(8).into();
        };
        let caption = |label: &'static str| text(label).size(11).color(p.text_muted);
        let line = |content: String| text(content).size(11).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph);
        let named = |content: String| text(content).size(12).color(p.text).wrapping(Wrapping::WordOrGlyph);
        let yes_no = |yes: bool| if yes { l.text("ja", "yes") } else { l.text("nee", "no") };
        let kind = self.standard.kinds.iter().find(|k| k.key == template.kind).map_or(template.kind.clone(), |k| k.names.get(lang).to_string());
        let mut pane: Column<'_, Message> = column![
            text(template.name(lang).to_string()).size(14).font(FONT_BOLD).color(p.text).wrapping(Wrapping::Word),
            line(format!("{}: {} ({})", l.text("Fase", "Phase"), template.phase.name(lang), template.phase.code())),
            line(if template.kind.is_empty() { l.text("Voor elke tekeningsoort, op de schaal van de weergave", "For every kind of drawing, at the scale of the view").to_string() } else { format!("{}: {kind} · 1:{}", l.text("Tekeningsoort", "Kind of drawing"), template.scale) }),
            line(format!("{}: {}", l.text("Lagen, van boven naar onder", "Layers, from the top down"), library.template_pile(&template.key).iter().map(|t| t.name(lang)).collect::<Vec<_>>().join(" › "))),
            line(format!("{}: {} · {}: {}", l.text("Maten", "Dimensions"), yes_no(template.dimensions), l.text("Peilen", "Levels"), yes_no(template.levels))),
        ]
        .spacing(4);
        if let Some(set) = template.drawing_set.as_deref() {
            let name = library.drawing_set(set).map_or(set, |of| of.name(lang));
            pane = pane.push(line(format!("{}: {name}", l.text("Tekeningset", "Drawing set"))));
        }
        let project = self.libraries.source == crate::Source::Project;
        let message = |m: ViewTemplateMessage| Message::ViewTemplate(m);
        let small_button = |label: &'static str, m: ViewTemplateMessage| button(text(label).size(11).color(p.text_secondary)).padding([2, 6]).style(move |_, s| p.row_button(s)).on_press(message(m));
        let tick = |label: &'static str, on: bool, flag: Flag| checkbox(on).label(label).on_toggle(move |on| Message::ViewTemplate(ViewTemplateMessage::Set(flag.clone(), on))).size(14).text_size(12);
        // the details to pick from: as the scale gives, then each
        let details = |by_scale: &'static str| -> Vec<Choice<Option<Detail>>> { std::iter::once(Choice { value: None, label: by_scale.to_string() }).chain(Detail::ALL.map(|d| Choice { value: Some(d), label: detail_name(d, l).to_string() })).collect() };
        // a small building as the template draws it: seen at once when a setting changes
        let mut pile = library.template_pile(&template.key);
        if pile.is_empty() {
            pile.push(template);
        }
        let samples = self.template_samples(&pile);
        if !samples.is_empty() {
            pane = pane.push(caption(l.text("Voorbeeldgebouw, zoals deze template het tekent", "Sample building, as this template draws it")));
        }
        for sample in samples {
            use bim_library::drawing::View;
            let (name, height) = match sample.view {
                View::CeilingPlan => (l.text("Plafondplattegrond", "Ceiling plan"), 190.0),
                View::Section => (l.text("Doorsnede", "Section"), 130.0),
                View::Elevation => (l.text("Aanzicht", "Elevation"), 130.0),
                View::Plan | View::Model => (l.text("Plattegrond", "Floor plan"), 190.0),
            };
            let about = format!("{name} · 1:{}", sample.scale);
            pane = pane.push(crate::app::drawings::template_sample::sample_canvas(sample, p.text, height)).push(line(about));
        }
        if project {
            let view = &self.view_template_view;
            let shown = |field: Field, value: String| view.typing.as_ref().filter(|(typed, _)| *typed == field).map_or(value, |(_, typed)| typed.clone());
            let input = |field: Field, value: String| text_input("", &shown(field, value)).on_input(move |typed| Message::ViewTemplate(ViewTemplateMessage::Typed(field, typed))).size(12).padding([2, 6]);
            pane = pane.push(caption(l.text("Naam", "Name"))).push(input(Field::Name, template.name(lang).to_string()));
            // the template it builds on: any but itself and those that build on it
            let mut lower: Vec<Choice<Option<String>>> = vec![Choice { value: None, label: l.text("geen", "none").to_string() }];
            lower.extend(self.template_choices(lang).into_iter().filter(|(key, _)| self.library.template_pile(key).iter().all(|t| t.key != template.key)).map(|(key, label)| Choice { value: Some(key), label }));
            let now = lower.iter().find(|c| c.value == template.on).cloned();
            pane = pane.push(caption(l.text("Bouwt voort op", "Builds on"))).push(pick_list(lower, now, |c: Choice<Option<String>>| Message::ViewTemplate(ViewTemplateMessage::On(c.value))).text_size(12).padding([2, 6]).width(Fill));
            pane = pane.push(caption(l.text("Schaal", "Scale"))).push(input(Field::Scale, format!("1:{}", template.scale)));
            let phases: Vec<Choice<Phase>> = Phase::ALL.map(|phase| Choice { value: phase, label: format!("{} ({})", phase.name(lang), phase.code()) }).to_vec();
            let now = phases.iter().find(|c| c.value == template.phase).cloned();
            pane = pane.push(caption(l.text("Fase", "Phase"))).push(pick_list(phases, now, |c: Choice<Phase>| Message::ViewTemplate(ViewTemplateMessage::Phase(c.value))).text_size(12).padding([2, 6]).width(Fill));
            pane = pane.push(row![tick(l.text("Maten", "Dimensions"), template.dimensions, Flag::Dimensions), tick(l.text("Peilen", "Levels"), template.levels, Flag::Levels)].spacing(12));
            if !template.kind.is_empty() {
                pane = pane.push(tick(l.text("Voor nieuwe weergaven van deze soort", "For new views of this kind"), template.for_new, Flag::ForNew));
            }
            let sets: Vec<Choice<Option<String>>> = std::iter::once(Choice { value: None, label: l.text("geen", "none").to_string() }).chain(library.drawing_sets.iter().map(|set| Choice { value: Some(set.key.clone()), label: set.name(lang).to_string() })).collect();
            let now = sets.iter().find(|c| c.value == template.drawing_set).cloned();
            pane = pane.push(caption(l.text("Tekeningset", "Drawing set"))).push(pick_list(sets, now, |c: Choice<Option<String>>| Message::ViewTemplate(ViewTemplateMessage::DrawingSet(c.value))).text_size(12).padding([2, 6]).width(Fill));
        } else {
            let copy = l.text("Kopieer naar het project", "Copy to the project");
            pane = pane.push(button(text(copy).size(12)).padding([5, 10]).style(move |_, s| p.primary_button(s)).on_press(message(ViewTemplateMessage::Copy(template.key.clone()))));
        }
        // the sheet of a piece drawn by it: what stands on it, in rows from the top down
        let words = template.sheet.as_ref().map(|s| s.text(lang)).unwrap_or_default();
        if project {
            pane = pane.push(caption(l.text("Blad van een element (rijen met /)", "Sheet of a piece (rows with /)")));
            let typed = self.view_template_view.typing.as_ref().filter(|(f, _)| *f == Field::Sheet).map_or(words, |(_, typed)| typed.clone());
            pane = pane.push(text_input(l.text("plattegrond, isometrie / langsdoorsnede", "plan, isometric view / long section"), &typed).on_input(|typed| Message::ViewTemplate(ViewTemplateMessage::Typed(Field::Sheet, typed))).size(12).padding([3, 6]));
            if let Some(sheet) = &template.sheet {
                if sheet.rows.iter().flatten().any(|p| *p == bim_library::template::SheetPart::Code) {
                    pane = pane.push(caption(l.text("QR-code opent (leeg: de gegevens zelf)", "QR code opens (empty: the data itself)")));
                    pane = pane.push(text_input("https://…/{project}/{element}", &sheet.address).on_input(|typed| Message::ViewTemplate(ViewTemplateMessage::Typed(Field::Address, typed))).size(12).padding([3, 6]));
                }
                pane = pane.push(tick(l.text("maatketens", "chains of dimensions"), sheet.chains, Flag::Chains));
                pane = pane.push(tick(l.text("wapening labelen", "label the reinforcement"), sheet.label_bars, Flag::LabelBars));
                pane = pane.push(tick(l.text("instortvoorzieningen labelen", "label what is cast in"), sheet.label_cast_in, Flag::LabelCastIn));
            }
        } else if template.sheet.is_some() {
            pane = pane.push(line(format!("{}: {words}", l.text("Blad van een element", "Sheet of a piece"))));
        }
        pane = pane.push(caption(l.text("Regels, in volgorde", "Rules, in order")));
        for (k, rule) in template.rules.iter().enumerate() {
            pane = pane.push(named(format!("{}. {}", k + 1, rule.names.get(lang)))).push(line(format!("{} → {}", rule.filter.classes.iter().cloned().chain(rule.filter.property.as_ref().map(asked)).collect::<Vec<_>>().join(", "), look_line(&rule.look, l))));
            if project {
                let key = rule.key.clone();
                let choices = details(l.text("detail volgens schaal", "detail by the scale"));
                let now = choices.iter().find(|c| c.value == rule.look.detail).cloned();
                let detail_key = key.clone();
                let detail = pick_list(choices, now, move |c: Choice<Option<Detail>>| Message::ViewTemplate(ViewTemplateMessage::Detail(Some(detail_key.clone()), c.value))).text_size(11).padding([2, 6]).width(Fill);
                let typed = self.view_template_view.classes.as_ref().filter(|(of, _)| *of == key).map_or_else(|| rule.filter.classes.join(", "), |(_, typed)| typed.clone());
                let classes_key = key.clone();
                pane = pane.push(text_input("IfcWall, IfcSlab", &typed).on_input(move |typed| Message::ViewTemplate(ViewTemplateMessage::Classes(classes_key.clone(), typed))).size(12).padding([2, 6]));
                let typed = self.view_template_view.property.as_ref().filter(|(of, _)| *of == key).map_or_else(|| rule.filter.property.as_ref().map(asked).unwrap_or_default(), |(_, typed)| typed.clone());
                let property_key = key.clone();
                pane = pane.push(caption(l.text("Met eigenschap", "With property"))).push(text_input(l.text("Diameter = 16, of Soort = beugel", "Diameter = 16, or Kind = stirrup"), &typed).on_input(move |typed| Message::ViewTemplate(ViewTemplateMessage::Property(property_key.clone(), typed))).size(12).padding([2, 6]));
                // the pens of the drawing standard for what is cut and what is seen, and a colour of its own
                let pens = |slot: PenSlot, now: &Option<String>, label: &'static str| {
                    let choices: Vec<Choice<Option<String>>> = std::iter::once(Choice { value: None, label: l.text("pen van de tekeningsoort", "pen of the kind of drawing").to_string() }).chain(self.standard.pens.iter().map(|pen| Choice { value: Some(pen.key.clone()), label: format!("{} · {} mm", pen.names.get(lang), pen.width) })).collect();
                    let at = choices.iter().find(|c| c.value == *now).cloned();
                    let rule_key = key.clone();
                    let pick = pick_list(choices, at, move |c: Choice<Option<String>>| Message::ViewTemplate(ViewTemplateMessage::Pen(rule_key.clone(), slot, c.value))).text_size(11).padding([2, 6]).width(Fill);
                    column![caption(label), pick].spacing(2)
                };
                pane = pane.push(pens(PenSlot::Cut, &rule.look.cut, l.text("Pen gesneden", "Pen when cut"))).push(pens(PenSlot::Beyond, &rule.look.beyond, l.text("Pen aanzicht", "Pen when seen")));
                let colour = self.view_template_view.colour.as_ref().filter(|(of, _)| *of == key).map_or_else(|| rule.look.colour.map(crate::materials::hex).unwrap_or_default(), |(_, typed)| typed.clone());
                let colour_key = key.clone();
                pane = pane.push(caption(l.text("Kleur", "Colour"))).push(text_input("#b9b9b9", &colour).on_input(move |typed| Message::ViewTemplate(ViewTemplateMessage::Colour(colour_key.clone(), typed))).size(12).padding([2, 6]));
                pane = pane.push(row![tick(l.text("toon", "show"), !rule.look.hidden, Flag::Shown(key.clone())), tick(l.text("grijs", "faint"), rule.look.faint, Flag::Faint(key.clone()))].spacing(12));
                pane = pane.push(row![detail, small_button("↑", ViewTemplateMessage::Move(key.clone(), true)), small_button("↓", ViewTemplateMessage::Move(key.clone(), false)), small_button("×", ViewTemplateMessage::RuleRemove(key))].spacing(2).align_y(Center));
            }
        }
        if project {
            pane = pane.push(row![iced::widget::Space::new().width(Fill), small_button(l.text("+ Regel", "+ Rule"), ViewTemplateMessage::RuleAdd)]);
        }
        pane = pane.push(named(l.text("Al het andere", "Everything else").to_string())).push(line(look_line(&template.otherwise, l)));
        if project {
            let choices = details(l.text("detail volgens schaal", "detail by the scale"));
            let now = choices.iter().find(|c| c.value == template.otherwise.detail).cloned();
            pane = pane.push(pick_list(choices, now, |c: Choice<Option<Detail>>| Message::ViewTemplate(ViewTemplateMessage::Detail(None, c.value))).text_size(11).padding([2, 6]).width(Fill));
            pane = pane.push(tick(l.text("gearceerd waar gesneden", "hatched where cut"), template.otherwise.hatched.unwrap_or(false), Flag::Hatched));
        }
        pane = pane.push(caption(l.text("Voorbeeld: hoe elementen getekend worden", "Preview: how elements are drawn")));
        for class in SAMPLES {
            let look = bim_library::template::layered_look(&library.template_pile(&template.key), &Described { class: class.into(), ..Described::default() });
            pane = pane.push(line(format!("{class}: {}", look_line(&look, l))));
        }
        if project {
            let remove = l.text("Verwijder de tekeningtemplate", "Remove the drawing template");
            let give = l.text("Teruggeven aan een bibliotheek…", "Give back to a library…");
            pane = pane.push(button(text(give).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(Message::Library(crate::explorer_tab::LibraryMessage::ExportPart(crate::explorer_tab::Part::ViewTemplate(template.key.clone())))));
            pane = pane.push(button(text(remove).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(message(ViewTemplateMessage::Remove)));
        }
        container(pane).padding(8).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_is_read_in_a_line() {
        let l = Language::English;
        let library = bim_library::Library::starter();
        let of = |key: &str, class: &str| look_line(&library.view_template(key).expect(key).look(&Described { class: class.into(), ..Described::default() }), l);
        assert_eq!(of("floor-plan-so-200", "IfcWall"), "outline · not hatched");
        assert_eq!(of("floor-plan-do-100", "IfcWall"), "one hatch · hatched");
        assert_eq!(of("floor-plan-uo-50", "IfcWall"), "layers · hatched");
        assert_eq!((of("floor-plan-vo-200", "IfcFurniture"), of("floor-plan-do-100", "IfcFurniture")), ("not shown".to_string(), "one hatch · hatched · faint".to_string()));
        assert_eq!(of("floor-plan-uo-50", "IfcDoor"), "all of it · not hatched");
        assert_eq!(look_line(&Look::default(), l), "as the kind of drawing");
        assert_eq!(look_line(&Look { cut: Some("0.7".into()), ..Look::default() }, Language::Dutch), "pen gesneden 0.7");
    }

}
