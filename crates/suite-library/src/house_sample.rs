//! The sample of a house style under its sample sheet: the lines of its drawing standard in
//! their pens, its text styles at their height, a dimension as it writes one, and what the
//! hatch standard gives the usual materials. As the project has them now: what is changed in the
//! drawing standard or in a material shows here at once.

use crate::app::{App, Message};
use crate::standards::LineSample;
use crate::theme::Palette;
use bim_library::house::{DimensionStyle, Terminator};
use bim_library::HatchKind;
use iced::mouse;
use iced::widget::canvas::{self, Frame, Path, Stroke, Text};
use iced::widget::text::Wrapping;
use iced::widget::{canvas as canvas_widget, column, row, text, Column, Row};
use iced::{Center, Color, Element, Fill, Length, Point, Rectangle, Vector};
use openaec_ui::Language;

/// Pixels per millimetre on paper: as large as the lines and the hatches beside it.
const SCALE: f32 = 4.0;
/// The scale the lines are drawn at: 1 to this.
const AT: u32 = 50;
/// The kinds of material whose hatch it shows.
const HATCHED: [HatchKind; 4] = [HatchKind::Concrete, HatchKind::Brick, HatchKind::Timber, HatchKind::Insulation];

#[easy_ext::ext(HouseSampleExt)]
pub(crate) impl App {
    fn house_sample(&self, p: Palette, l: Language) -> Element<'_, Message> {
        let lang = crate::explorer_tab::lang(l);
        let caption = |label: String| text(label).size(11).color(p.text_muted);
        let named = |name: String| text(name).size(11).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2));
        let mut shown = Column::new().spacing(4).push(caption(format!("{} · 1:{AT}", l.text("Lijnen", "Lines"))));
        for style in &self.standard.line_styles {
            let Some(drawn) = self.standard.drawn(&style.key, AT) else { continue };
            // (a sample has its dashes as multiples of its width)
            let dashes: Vec<f64> = drawn.dashes.iter().map(|d| d / drawn.width).collect();
            let ink = drawn.colour.map_or(p.text, |c| Color::from_rgb8(c[0], c[1], c[2]));
            let line = canvas_widget(LineSample::new(&dashes, drawn.width, ink)).width(Length::FillPortion(3)).height(12);
            shown = shown.push(row![named(format!("{} · {} mm", style.names.get(lang), drawn.width)), line].spacing(8).align_y(Center));
        }
        shown = shown.push(caption(l.text("Teksten", "Texts").to_string()));
        let sizes = self.standard.text_styles.iter().map(|style| text(style.names.get(lang).to_string()).size((style.height as f32 * SCALE).max(6.0)).color(p.text).into());
        shown = shown.push(Row::with_children(sizes).spacing(10).align_y(Center).wrap());
        shown = shown.push(caption(l.text("Maatlijn", "Dimension").to_string()));
        shown = shown.push(canvas_widget(DimensionSample { style: self.house.dimensions.clone(), ink: p.text }).width(Fill).height(DimensionSample::high(&self.house.dimensions)));
        let standard = self.library.hatch_standard();
        let about = standard.map_or(l.text("Arceringen", "Hatches").to_string(), |s| format!("{} · {}", l.text("Arceringen", "Hatches"), s.name(lang)));
        shown = shown.push(caption(about));
        let hatches = HATCHED.into_iter().filter_map(|kind| {
            let material = self.library.material(crate::materials::hatch_material(kind))?;
            let look = match self.library.material_hatch(&material.key).and_then(|own| own.cut_hatch()) {
                Some(hatch) => crate::tile_hatch_look(hatch, p, 40.0, crate::HATCH_LOOK_SCALE),
                None => crate::hatch_look(standard.and_then(|s| s.pattern(material)).unwrap_or_else(|| material.hatch.pattern(crate::hatching::by_kind(&self.library))), p, 40.0),
            };
            Some(column![look, text(material.name(lang).to_string()).size(10).color(p.text_muted).wrapping(Wrapping::WordOrGlyph)].spacing(2).width(Fill).into())
        });
        shown.push(Row::with_children(hatches).spacing(6)).into()
    }
}

/// A dimension as the house style writes it, larger than on paper: its line between two marks,
/// the extension lines from what is measured, and its value.
struct DimensionSample {
    style: DimensionStyle,
    ink: Color,
}

impl DimensionSample {
    /// How far what is measured lies under the dimension line, in millimetres on paper.
    const OFF: f64 = 6.0;

    /// The height of the whole, in pixels.
    fn high(style: &DimensionStyle) -> f32 {
        ((style.text_height + style.overshoot.max(style.terminator_size) + Self::OFF + 2.0) as f32 * SCALE).min(160.0)
    }
}

impl<M> canvas::Program<M> for DimensionSample {
    type State = ();

    fn draw(&self, _state: &(), renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("DimensionSample");
        let mut frame = Frame::new(renderer, bounds.size());
        let d = &self.style;
        let thin = Stroke::default().with_color(self.ink).with_width(1.0);
        let mm = |v: f64| v as f32 * SCALE;
        let foot = bounds.height - 1.0;
        let y = foot - mm(DimensionSample::OFF);
        let (from, to) = (bounds.width * 0.2, bounds.width * 0.8);
        // what is measured, and the line that says how long it is
        frame.stroke(&Path::line(Point::new(from, foot), Point::new(to, foot)), thin.with_width(2.0));
        frame.stroke(&Path::line(Point::new(from, y), Point::new(to, y)), thin);
        for (x, inward) in [(from, 1.0), (to, -1.0)] {
            frame.stroke(&Path::line(Point::new(x, foot - mm(d.gap.min(DimensionSample::OFF))), Point::new(x, y - mm(d.overshoot))), thin);
            let at = Point::new(x, y);
            let size = mm(d.terminator_size);
            match d.terminator {
                Terminator::Tick => {
                    let half = size / 2.0 * std::f32::consts::FRAC_1_SQRT_2;
                    frame.stroke(&Path::line(at + Vector::new(-half, half), at + Vector::new(half, -half)), thin.with_width(2.0));
                }
                Terminator::Arrow => {
                    let head = Path::new(|b| {
                        b.move_to(at);
                        b.line_to(at + Vector::new(inward * size, size / 4.0));
                        b.line_to(at + Vector::new(inward * size, -size / 4.0));
                        b.close();
                    });
                    frame.fill(&head, self.ink);
                }
                Terminator::Dot => frame.fill(&Path::circle(at, size / 2.0), self.ink),
            }
        }
        let value = Text { content: "2400".into(), position: Point::new((from + to) / 2.0, y - 2.0), color: self.ink, size: mm(d.text_height).into(), align_x: iced::alignment::Horizontal::Center.into(), align_y: iced::alignment::Vertical::Bottom, ..Text::default() };
        frame.fill_text(value);
        vec![frame.into_geometry()]
    }
}
