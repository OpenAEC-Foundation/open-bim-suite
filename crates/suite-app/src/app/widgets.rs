use super::*;
use openaec_ui::design::a11y::action::button;
use super::column;

pub const FONT: Font = Font::with_name("Inter");
pub const FONT_BOLD: Font = Font { weight: iced::font::Weight::Semibold, ..FONT };

/// The choice of how the model is drawn under the view cube: its width, its top (under the
/// cube's lens button) and the distance of the cube's middle from the right edge
/// ([`crate::view_cube`]), in logical pixels.
pub const STYLE_WIDTH: f32 = 116.0;
pub const STYLE_TOP: f32 = 150.0;
pub const CUBE_RIGHT: f32 = 73.0;

/// A way of drawing the model, named in the interface language, as the view cube offers it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look(pub RenderMode, pub &'static str);

/// A way to order the views in the explorer: its label and the name of its browser organization
/// (empty: by kind).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderChoice(pub String, pub String);

impl std::fmt::Display for OrderChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::fmt::Display for Look {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}

/// Overall progress of a load: each step owns a share of the bar and fills it asymptotically
/// with its running time (the loaders report steps, not percentages).
pub fn load_fraction(phase: loaders::Phase, seconds: f32, slow: bool) -> f32 {
    use loaders::Phase;
    let tau = match phase {
        Phase::Read => if slow { 3.0 } else { 0.8 },
        Phase::Convert => if slow { 15.0 } else { 1.5 },
        Phase::Scene => 0.5,
    };
    step_fraction(phase, 1.0 - (-seconds / tau).exp())
}

/// As [`load_fraction`], for a reader that counts how much of its step is done (0 to 1).
pub fn step_fraction(phase: loaders::Phase, done: f32) -> f32 {
    use loaders::Phase;
    let (start, share) = match phase {
        Phase::Read => (0.0, 0.3),
        Phase::Convert => (0.3, 0.6),
        Phase::Scene => (0.9, 0.09),
    };
    start + share * done
}

// ---- small view helpers ---------------------------------------------------------------------

/// The loading card (as the OpenAEC dialogs: 12 px radius, amber accent): format badge, file name
/// and elapsed time; the three steps; a bar that eases within the current step with a moving
/// sheen; the step and percentage; for Revit after a few seconds a hint why it takes a while.
/// Under it the button that cancels, with how many files follow this one (`waiting`).
pub fn loading_card<'a>(
    p: Palette,
    l: Language,
    file: &'a str,
    since: Instant,
    progress: &loaders::Progress,
    waiting: usize,
) -> Element<'a, Message> {
    use openaec_ui::design::widgets::{self as w, ButtonKind as K, Density as D};
    let mono = openaec_ui::fonts::MONO;
    let (phase, in_phase) = progress.get();
    let elapsed = since.elapsed().as_secs_f32();
    let ext = std::path::Path::new(file).extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default();
    let slow = matches!(ext.as_str(), "RVT" | "RFA");
    let fraction = match progress.part() {
        Some(done) => step_fraction(phase, done),
        None => load_fraction(phase, in_phase.as_secs_f32(), slow),
    };

    let badge = container(text(ext).size(p.look.text.label).font(mono).color(p.accent)).padding([3, 6]).style(move |_| container::Style {
        background: Some(Background::Color(Color { a: 0.12, ..p.accent })),
        border: Border { color: Color { a: 0.35, ..p.accent }, width: 1.0, radius: 4.0.into() },
        ..Default::default()
    });
    let name = container(text(file).size(p.look.text.panel_heading).font(FONT_BOLD).color(p.text).wrapping(text::Wrapping::None))
        .width(Fill)
        .clip(true);
    let head = row![badge, name, text(format!("{elapsed:.1} s")).size(p.look.text.label).font(mono).color(p.text_muted)]
        .spacing(10)
        .align_y(Center);

    let labels = [
        l.text("Bestand lezen", "Read file"),
        l.text("Geometrie omzetten", "Convert geometry"),
        l.text("Scène opbouwen", "Build scene"),
    ];
    let current = phase as usize;
    let steps = row(labels.iter().enumerate().map(|(i, label)| {
        let (done, active) = (i < current, i == current);
        let number = text((i + 1).to_string()).size(p.look.text.label).font(mono).color(if done {
            p.accent_text
        } else if active {
            p.accent
        } else {
            p.text_muted
        });
        let dot = container(number).center(18).style(move |_| container::Style {
            background: done.then_some(Background::Color(p.accent)),
            border: Border {
                color: if done || active { p.accent } else { p.border },
                width: if active { 2.0 } else { 1.0 },
                radius: 8.0.into(),
            },
            ..Default::default()
        });
        let color = if active {
            p.text
        } else if done {
            p.text_secondary
        } else {
            p.text_muted
        };
        row![dot, text(*label).size(p.look.text.label).font(if active { FONT_BOLD } else { FONT }).color(color).wrapping(text::Wrapping::None)]
            .spacing(6)
            .align_y(Center)
            .width(Fill)
            .into()
    }))
    .spacing(6);

    // bar: the fill in thousandths, a sheen sweeping through it every 1.4 s
    let k = ((fraction * 1000.0).round() as u16).clamp(1, 999);
    let sweep = ((elapsed / 1.4).fract() * 1300.0) as u16;
    let sheen = row![
        Space::new().width(Length::FillPortion(sweep.max(1))),
        container(Space::new().height(6)).width(Length::FillPortion(300)).style(move |_| container::Style {
            background: Some(Background::Color(Color { a: 0.35, ..Color::WHITE })),
            ..Default::default()
        }),
        Space::new().width(Length::FillPortion(1300u16.saturating_sub(sweep).max(1))),
    ];
    let fill = container(sheen).width(Length::FillPortion(k)).height(6).clip(true).style(move |_| container::Style {
        background: Some(Background::Color(p.accent)),
        border: Border { radius: 3.0.into(), ..Default::default() },
        ..Default::default()
    });
    let bar = container(row![fill, Space::new().width(Length::FillPortion(1000 - k))])
        .height(6)
        .width(Fill)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color { a: 0.6, ..p.border })),
            border: Border { radius: 3.0.into(), ..Default::default() },
            ..Default::default()
        });
    let step = match phase {
        loaders::Phase::Read => l.text("Bestand lezen…", "Reading file…"),
        loaders::Phase::Convert => l.text("Geometrie omzetten…", "Converting geometry…"),
        loaders::Phase::Scene => l.text("Scène opbouwen…", "Building scene…"),
    };
    let foot = row![
        text(step).size(p.look.text.label).color(p.text_secondary).width(Fill),
        text(format!("{:.0}%", fraction * 100.0)).size(p.look.text.label).font(mono).color(p.text),
    ]
    .align_y(Center);

    let hint = (slow && elapsed > 4.0).then(|| {
        container(
            text(l.text(
                "Revit-modellen worden uit de opgeslagen graphics van het bestand opgebouwd; grote projecten duren tot een minuut.",
                "Revit models are built from the file's saved graphics; large projects take up to a minute.",
            ))
            .size(p.look.text.label)
            .color(p.text_secondary),
        )
        .padding([8, 10])
        .width(Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color { a: 0.08, ..p.text_muted })),
            border: Border { radius: 8.0.into(), ..Default::default() },
            ..Default::default()
        })
    });

    let follow = match waiting {
        0 => String::new(),
        1 => l.text("Hierna nog 1 bestand", "1 more file to follow").to_string(),
        n => l.text("Hierna nog {count} bestanden", "{count} more files to follow").replace("{count}", &n.to_string()),
    };
    let stop = row![
        text(follow).size(11).color(p.text_secondary).width(Fill),
        w::button(p.look, l.text("Annuleren", "Cancel"), K::Quiet, D::Compact, None, Some(Message::CancelLoad)),
    ]
    .align_y(Center);

    container(column![head, steps, bar, foot].push(hint).push(stop).spacing(12))
        .width(420)
        .padding([18, 20])
        .style(move |_| container::Style {
            text_color: Some(p.text),
            background: Some(Background::Color(p.surface)),
            border: Border { color: p.border, width: 1.0, radius: 12.0.into() },
            shadow: Shadow { color: Color { a: 0.18, ..Color::BLACK }, offset: iced::Vector::new(0.0, 8.0), blur_radius: 28.0 },
            ..Default::default()
        })
        .into()
}

/// A row of the explorer that opens something: a sheet, a schedule, a drawing. `faint`: nothing of
/// it can be shown, so its name is grey, while it still opens to say so.
pub fn explorer_entry<'a>(p: Palette, name: &str, active: bool, faint: bool, msg: Message) -> Element<'a, Message> {
    use openaec_ui::design::widgets as w;
    let look = p.look;
    let color = if faint && !active { look.color.text_disabled } else { p.text };
    let words = text(name.to_string()).size(look.text.body).color(color).wrapping(text::Wrapping::WordOrGlyph).width(Fill);
    container(w::content_row(look, name, words, active, Some(msg))).padding(iced::Padding { left: 14.0, ..iced::Padding::ZERO }).width(Fill).into()
}

/// A property: label and value side by side (2 : 3), both wrapping, so long words never overlap;
/// a long label (a project parameter such as "opdrachtgever_projectmanager") gets its own line
/// with the value below it, instead of being broken mid-word.
pub fn prop_row(p: Palette, label: String, value: String) -> Element<'static, Message> {
    openaec_ui::design::widgets::value_row(p.look, &label, &value)
}

/// A picture of the window. A minimised window has no size, and no picture can be made of it: it
/// gives an empty one, 0 by 0.
pub fn window_picture() -> Task<iced::window::Screenshot> {
    use iced::window;
    window::latest().and_then(|id| {
        window::size(id).then(move |size| match size.width >= 1.0 && size.height >= 1.0 {
            true => window::screenshot(id),
            false => Task::done(window::Screenshot::new(Vec::new(), iced::Size::new(0, 0), 1.0)),
        })
    })
}

/// Separates a group from a layer in a layer name: "Panel Be1 › STUD".
pub const LAYER_GROUP: &str = " › ";

/// The group of a layer name and the layer's own name (the whole name without a group).
pub fn layer_group(name: &str) -> (Option<&str>, &str) {
    match name.split_once(LAYER_GROUP) {
        Some((group, rest)) if !group.trim().is_empty() && !rest.trim().is_empty() => (Some(group), rest),
        _ => (None, name),
    }
}

/// The header of an explorer group: open/closed arrow, title, optional tag, count.
pub fn group_header(p: Palette, title: &str, tag: Option<&'static str>, count: usize, open: bool, msg: Message) -> Element<'static, Message> {
    openaec_ui::design::widgets::expander(p.look, title, tag, Some(count.to_string()), open, msg)
}

/// The head of a list in the explorer and the layers: what it lists, how many there are, a remark
/// under it and a button at its end.
pub fn list_header(p: Palette, title: &str, count: usize, remark: Option<&str>, action: Option<Element<'static, Message>>) -> Element<'static, Message> {
    let look = p.look;
    let line = row![
        text(title.to_string()).size(look.text.body).font(FONT_BOLD).width(Fill).wrapping(Wrapping::WordOrGlyph),
        text(count.to_string()).size(look.text.label).color(p.text_secondary),
    ];
    let remark = remark.map(|r| openaec_ui::design::widgets::note(look, r));
    container(column![line.push(action).spacing(6).align_y(Center)].push(remark).spacing(2))
        .padding([4, 6])
        .width(Fill)
        .style(move |_| p.panel_header())
        .into()
}

/// A row that adds something to a list: a plus, what it adds, and a word at its end. `name` is
/// what a screen reader and a command read.
pub fn adding_row<'a>(p: Palette, label: &str, name: &str, end: Option<String>, msg: Message) -> Element<'a, Message> {
    use openaec_ui::design::widgets as w;
    let look = p.look;
    let line = row![w::glyph(icons::ADD, 14.0, p.accent, p.accent), text(label.to_string()).size(look.text.body).color(p.text).wrapping(Wrapping::WordOrGlyph).width(Fill)]
        .push(end.map(|end| text(end).size(look.text.label).color(p.text_secondary)))
        .spacing(6)
        .align_y(Center);
    w::content_row(look, name, line, false, Some(msg))
}

/// The small button at the end of a row that takes what the row shows away.
pub fn remove_button<'a>(p: Palette, l: Language, what: &str, msg: Option<Message>) -> Element<'a, Message> {
    openaec_ui::design::widgets::icon_button(p.look, crate::b2::small("ui.close"), 20.0, false, &format!("{} {what}", l.text("Verwijderen", "Remove")), msg)
}

pub fn big_button<'a>(p: Palette, icon: &'static str, label: &'static str, msg: Message, active: bool) -> Element<'a, Message> {
    let tint = if active { p.accent } else { p.text };
    button(
        column![
            svg(icons::handle(icon))
                .width(24)
                .height(24)
                .style(move |_, status| svg::Style {
                    color: Some(if matches!(status, svg::Status::Hovered) { p.accent } else { tint })
                }),
            text(label).size(p.look.text.label),
        ]
        .spacing(4)
        .align_x(Center),
    )
    .padding([6, 8])
    .width(Length::Shrink)
    .style(move |_, s| p.ribbon_button(active, s))
    .on_press(msg)
    .into()
}

pub fn group<'a>(p: Palette, label: &'static str, content: Element<'a, Message>) -> Element<'a, Message> {
    column![
        container(content).height(Fill).align_y(Center),
        text(label).size(p.look.text.label).color(p.group_label).font(FONT_BOLD),
    ]
    .spacing(2)
    .padding([0, 6])
    .align_x(Center)
    .into()
}

pub fn separator<'a>(p: Palette) -> Element<'a, Message> {
    container(rule::vertical(1).style(move |_| rule::Style {
        color: p.border,
        radius: 0.0.into(),
        fill_mode: rule::FillMode::Full,
        snap: true,
    }))
    .padding([6, 2])
    .height(Fill)
    .into()
}

pub fn panel_header<'a>(p: Palette, title: &'static str, badge: Option<String>) -> Element<'a, Message> {
    container(
        row![text(title).size(p.look.text.body).font(FONT_BOLD).color(p.text).width(Fill)]
            .push(badge.map(|b| text(b).size(p.look.text.label).color(p.text_muted)))
            .align_y(Center),
    )
    .padding([7, 10])
    .width(Fill)
    .style(move |_| p.panel_header())
    .into()
}

/// The language of the stand-alone layout (`--screenshot`): English, or the language of
/// `O3V_LANG` (`nl`, `de`, `fr`).
pub fn standalone_language() -> Language {
    ui_language().unwrap_or_else(|| std::env::var("O3V_LANG").ok().and_then(|code| Language::from_code(&code)).unwrap_or(Language::English))
}

thread_local! {
    /// The language the window shows, as the shell last said (per thread: the interface runs on one).
    static UI_LANGUAGE: std::cell::Cell<Option<Language>> = const { std::cell::Cell::new(None) };
}

/// The shell says the language the window shows, for what the app makes by itself: the names
/// and the messages it generates at that moment.
pub fn set_ui_language(language: Language) {
    UI_LANGUAGE.with(|l| l.set(Some(language)));
}

/// The language the window shows, when the shell has said (not in a bare `App`).
pub fn ui_language() -> Option<Language> {
    UI_LANGUAGE.with(std::cell::Cell::get)
}

/// The language for what the app generates: the window's, else English.
pub fn generated_language() -> Language {
    ui_language().unwrap_or(Language::English)
}

/// A duration in seconds to two decimals, with the decimal sign of the window's language.
pub fn seconds_text(secs: f32) -> String {
    let text = format!("{secs:.2}");
    if generated_language().decimal_comma() { text.replace('.', ",") } else { text }
}

/// A side panel of the stand-alone layout, as wide as the shell's pane (explorer 220, properties
/// 290), so `--screenshot` shows what the window shows.
pub fn panel<'a>(p: Palette, header: Element<'a, Message>, content: Element<'a, Message>, width: u32) -> Element<'a, Message> {
    container(column![header, container(content).padding(10).height(Fill)])
        .width(width)
        .height(Fill)
        .style(move |_| p.panel())
        .into()
}

pub fn format_count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

pub fn format_bytes(n: u64) -> String {
    match n {
        0..1024 => format!("{n} B"),
        1024..1_048_576 => format!("{:.1} KB", n as f64 / 1024.0),
        _ => format!("{:.1} MB", n as f64 / 1_048_576.0),
    }
}

pub fn format_vec(v: [f32; 3]) -> String {
    format!("{:.2}, {:.2}, {:.2}", v[0], v[1], v[2])
}

impl Palette {
    pub fn dim(c: iced::Color) -> iced::Color {
        iced::Color { a: c.a * 0.7, ..c }
    }
}
