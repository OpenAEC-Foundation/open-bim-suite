//! The 2D components of the library laid on a drawing: the tool that places one, with the list to
//! choose it from in the right pane. What is laid is a group of lines that keeps the name of the
//! component, so its source and its licence are still known.

use super::marks::DrawKind;
use crate::app::kinds::library::lang;
use crate::app::{App, Message, Palette};
use bim_library::component::{self, Drawing, Item};
use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::widget::{button, column, text, text_input, Column};
use iced::{mouse, Color, Element, Fill, Point, Rectangle, Size};
use openaec_ui::Language;

/// How many components the list shows at once: with more, a word more is typed.
const SHOWN: usize = 40;

/// The components with a drawing that have every word of `typed` in their name, their id or their
/// series.
pub(crate) fn found(typed: &str, l: Language) -> Vec<Item<'static>> {
    let words: Vec<String> = typed.split_whitespace().map(str::to_lowercase).collect();
    let has = |c: &Item<'static>| {
        let said = format!("{} {} {} {}", c.component.name, c.component.id, c.series.names.nl, c.series.title(lang(l))).to_lowercase();
        words.iter().all(|w| said.contains(w))
    };
    component::items().filter(|c| component::drawing(&c.component.id).is_some()).filter(has).collect()
}

impl App {
    /// The tool that places the component used last, or the first there is.
    pub fn component_tool(&self) -> Option<DrawKind> {
        self.component_last.or_else(|| component::items().find(|c| component::drawing(&c.component.id).is_some()).map(|c| c.component.id.as_str())).map(DrawKind::Component)
    }

    /// Lays the component of the tool `kind` on a view, its `lines` where they came to stand.
    pub fn lay_component(&mut self, view: &str, kind: DrawKind, lines: Vec<[[f64; 2]; 2]>) {
        let DrawKind::Component(id) = kind else { return };
        if let Some(piece) = crate::document::component_piece(id).filter(|piece| piece.lines.len() == lines.len()) {
            self.document.put_piece(view, &crate::document::Piece { lines, ..piece }, &|q| q);
        }
    }

    /// The rows of the right pane while component `id` is placed: how it looks, and the others.
    pub(crate) fn component_rows<'a>(&'a self, mut rows: Column<'a, Message>, id: &'static str, p: Palette, l: Language) -> Column<'a, Message> {
        if let (Some(c), Some(drawing)) = (component::item(id), component::drawing(id)) {
            let [w, h] = c.component.size;
            rows = rows.push(canvas::Canvas::new(ComponentLook::of(drawing, p.text)).width(Fill).height(120));
            rows = rows.push(text(c.component.name.clone()).size(12).color(p.text));
            rows = rows.push(text(format!("{} · {w:.0} × {h:.0} mm", c.series.title(lang(l)))).size(11).color(p.text_secondary));
        }
        rows = rows.push(text_input(l.text("Zoek een component", "Find a component"), &self.component_find).on_input(Message::ComponentFind).size(12).padding([4, 6]));
        let all = found(&self.component_find, l);
        rows = rows.push(text(match all.len() {
            0 => l.text("Geen component met deze woorden", "No component with these words").to_string(),
            n if n > SHOWN => format!("{SHOWN} / {}", crate::app::widgets::format_count(n as u64)),
            n => n.to_string(),
        }).size(11).color(p.text_secondary));
        for c in all.into_iter().take(SHOWN) {
            let of: &'static str = &c.component.id;
            let on = of == id;
            let said = column![text(c.component.name.as_str()).size(12).color(if on { p.accent } else { p.text }), text(c.series.title(lang(l)).to_string()).size(10).color(p.text_secondary)];
            rows = rows.push(button(said).width(Fill).padding([3, 6]).style(move |_, s| p.row_button(s)).on_press_maybe((!on).then_some(Message::DrawTool(Some(DrawKind::Component(of))))));
        }
        rows
    }
}

/// The drawing of a component, fitted in its canvas with its proportions kept, y up.
pub struct ComponentLook {
    pub runs: Vec<Vec<[f64; 2]>>,
    pub size: [f64; 2],
    pub line: Color,
}

impl ComponentLook {
    pub fn of(drawing: &Drawing, line: Color) -> Self {
        Self { runs: drawing.runs(12.0), size: drawing.size(), line }
    }

    /// The points of its runs on a canvas of `bounds`: fitted with a margin of 3, centred, y down.
    pub fn fitted(&self, bounds: Size) -> Vec<Vec<Point>> {
        let (w, h) = (self.size[0].max(1e-6) as f32, self.size[1].max(1e-6) as f32);
        let scale = ((bounds.width - 6.0) / w).min((bounds.height - 6.0) / h).max(0.0);
        let (left, bottom) = ((bounds.width - w * scale) / 2.0, (bounds.height + h * scale) / 2.0);
        self.runs.iter().map(|run| run.iter().map(|p| Point::new(left + p[0] as f32 * scale, bottom - p[1] as f32 * scale)).collect()).collect()
    }
}

impl<M> canvas::Program<M> for ComponentLook {
    type State = ();

    fn draw(&self, _state: &(), renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("ComponentLook");
        let mut frame = Frame::new(renderer, bounds.size());
        for run in self.fitted(bounds.size()) {
            let path = Path::new(|b| {
                for (k, point) in run.iter().enumerate() {
                    if k == 0 {
                        b.move_to(*point);
                    } else {
                        b.line_to(*point);
                    }
                }
            });
            frame.stroke(&path, Stroke::default().with_color(self.line).with_width(1.0));
        }
        vec![frame.into_geometry()]
    }
}
