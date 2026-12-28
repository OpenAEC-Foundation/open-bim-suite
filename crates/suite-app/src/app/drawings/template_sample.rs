//! A small sample building drawn as a view template says: a floor plan and a section through it,
//! beside the settings of the template in the Library. A change of a rule is seen at once.
//!
//! The building is made once, by the Modeller (see `hooks`). It is cut and hatched the way every
//! drawing is ([`CutJob`]), with the looks the template gives its elements.

use crate::app::precut::{CutJob, CutKind};
use crate::app::{App, Message};
use crate::document::{CutPlane, PlanKind};
use crate::drawing::Cut;
use crate::drawing2d::{self, Drawing2d, Rules};
use crate::explode::{ExplodeIndex, UnitOwner};
use crate::hatching::Whole;
use crate::model::Model;
use crate::ui::pen::{Line, Pen};
use bim_library::drawing::View;
use bim_library::template::ViewTemplate;
use iced::widget::canvas::{self, Frame};
use iced::{Color, Element, Fill, Point, Rectangle};
use std::sync::{Arc, OnceLock};

/// The sample building and which of its triangles are of which element.
fn building() -> &'static (Arc<Model>, Arc<ExplodeIndex>) {
    static BUILDING: OnceLock<(Arc<Model>, Arc<ExplodeIndex>)> = OnceLock::new();
    BUILDING.get_or_init(|| {
        let model = Arc::new(crate::app::hooks::sample_building(&bim_library::Library::starter()));
        let index = Arc::new(ExplodeIndex::new(&model));
        (model, index)
    })
}

/// A drawing of the sample building.
#[derive(Debug, Clone)]
pub struct Sample {
    pub view: View,
    pub cut: Arc<Cut>,
    pub rules: Rules,
    /// It is drawn as at 1 to this.
    pub scale: f64,
}

/// The samples drawn last, and what of: asked for at every look at the page. Of the view
/// templates, and of the drawing sets.
#[derive(Debug, Default)]
pub struct Drawn(std::sync::Mutex<Option<(String, Vec<Sample>)>>, std::sync::Mutex<Option<(String, Option<Arc<Drawing2d>>)>>);

impl App {
    /// The sample building drawn by the templates `pile`, the uppermost first: the view the
    /// template is for, or a floor plan and a section for one that is for every kind.
    pub fn template_samples(&self, pile: &[&ViewTemplate]) -> Vec<Sample> {
        let key = format!("{pile:?}{:?}", self.standard);
        let mut drawn = self.template_samples.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((of, samples)) = drawn.as_ref() {
            if *of == key {
                return samples.clone();
            }
        }
        let samples = self.draw_samples(pile);
        *drawn = Some((key, samples.clone()));
        samples
    }

    /// The sample building as drawing set `set` annotates it: the drawing of its kind, with the
    /// labels, dimensions and level marks a view that follows it would get.
    pub fn annotated_sample(&self, set: &bim_library::annotate::DrawingSet) -> Option<Arc<Drawing2d>> {
        let key = format!("{set:?}{:?}{:?}", self.standard, crate::app::generated_language());
        let mut drawn = self.template_samples.1.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, sample)) = drawn.as_ref().filter(|(of, _)| *of == key) {
            return sample.clone();
        }
        let sample = crate::app::hooks::annotated_sample(&self.standard, set).map(Arc::new);
        *drawn = Some((key, sample.clone()));
        sample
    }

    fn draw_samples(&self, pile: &[&ViewTemplate]) -> Vec<Sample> {
        let (model, index) = building();
        let scale = pile.iter().find(|t| t.scale > 0).map_or(100.0, |t| f64::from(t.scale));
        let kind = pile.iter().find(|t| !t.kind.is_empty()).and_then(|t| self.standard.kind(&t.kind));
        let views = match kind.map(|kind| kind.view) {
            None | Some(View::Model) => vec![View::Plan, View::Section],
            Some(view) => vec![view],
        };
        let shows: Vec<bool> = model.layers.iter().map(|layer| Self::pile_shows(pile, &layer.name).unwrap_or(true)).collect();
        views
            .into_iter()
            .map(|view| {
                let usual = match view {
                    View::Section => "section",
                    _ => "floor-plan",
                };
                let mut rules = kind.or_else(|| self.standard.kind(usual)).map_or_else(Rules::default, |kind| Rules::of(&self.standard, kind, scale));
                self.pile_rules(pile, scale, &mut rules);
                let whole: Whole = pile.iter().find_map(|t| t.otherwise.detail).map_or_else(Default::default, Into::into);
                let (looks, out) = self.pile_looks(pile, model, scale, rules.hatched, None, whole);
                let units = |of: &dyn Fn(u64) -> bool| (0..index.len()).map(|unit| matches!(index.owner(unit), Some(UnitOwner::Element(id)) if of(id))).collect::<Vec<bool>>();
                let structural = kind.is_some_and(|kind| kind.key.contains("structural"));
                let kind = match view {
                    View::CeilingPlan => CutKind::Plan { kind: PlanKind::Ceiling, low: 1.2, high: 3.0 },
                    // (looking the way its left points: at the back wall)
                    View::Section => CutKind::Section(CutPlane { from: [-1.0, 2.0], to: [9.0, 2.0], depth: 10.0, level: None }),
                    View::Elevation => CutKind::Section(CutPlane { from: [-1.0, -2.0], to: [9.0, -2.0], depth: 10.0, level: None }),
                    View::Plan | View::Model => CutKind::Plan { kind: if structural { PlanKind::Structural } else { PlanKind::Floor }, low: -0.5, high: 1.2 },
                };
                let job = CutJob {
                    model: model.clone(),
                    layers: shows.clone(),
                    units: units(&|id| out.contains(&id)),
                    halftone: units(&|id| looks.get(&id).is_some_and(|look| look.halftone)),
                    laid: Vec::new(),
                    index: Some(index.clone()),
                    kind,
                    axes: Vec::new(),
                    members: Vec::new(),
                    as_built: Vec::new(),
                    scale,
                    standard: crate::hatching::by_kind(&self.library),
                    joints: true,
                    solid: None,
                    dots: false,
                    one_piece: false,
                    whole,
                    looks: (!looks.is_empty()).then(|| Arc::new(looks)),
                    signs: Default::default(),
                    bars: Default::default(),
                    overhead: None,
                    faced: Vec::new(),
                };
                Sample { view, cut: Arc::new(job.run()), rules, scale }
            })
            .collect()
    }
}

/// How narrow a line of a sample is drawn at least (pixels): what is cut, and what is seen.
const LEAST: (f32, f32) = (0.9, 0.5);

/// A sample on the page, as wide as its place and drawn in `ink`.
pub fn sample_canvas(sample: Sample, ink: Color, height: f32) -> Element<'static, Message> {
    canvas::Canvas::new(OnPage { sample, ink }).width(Fill).height(height).into()
}

struct OnPage {
    sample: Sample,
    ink: Color,
}

/// A whole drawing on the page, on white as it is printed, as large as its place lets it be.
pub fn drawing_canvas(drawing: Arc<Drawing2d>, height: f32) -> Element<'static, Message> {
    canvas::Canvas::new(OnPaper(drawing)).width(Fill).height(height).into()
}

struct OnPaper(Arc<Drawing2d>);

/// The height of a capital as a part of the size of its letters, and how far under the top of
/// its line a text of size 1 stands.
const CAPITALS: f32 = 0.72;
const STANDS: f32 = 0.865;

impl canvas::Program<Message> for OnPaper {
    type State = ();

    fn draw(&self, _state: &(), renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: iced::mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("annotated sample");
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), Color::WHITE);
        let drawing = &*self.0;
        let Some((low, high)) = drawing.extent() else { return vec![frame.into_geometry()] };
        let (on, per_unit) = fitted(low.map(|v| v as f32), high.map(|v| v as f32), bounds.size());
        // (a millimetre of its paper, in pixels)
        let per_mm = per_unit / (drawing.paper_per_unit() * 1000.0) as f32;
        let colour = |[r, g, b]: [u8; 3]| Color::from_rgb8(r, g, b);
        for face in &drawing.polygons {
            Pen::area(&mut frame, &[face.points.iter().map(|q| on(*q)).collect()], colour(face.color));
        }
        for pen in drawing2d::Pen::ALL {
            for (width, rgb, lines) in drawing.strokes(pen) {
                Pen::lines(&mut frame, &mut lines.iter().map(|[a, b]| (on(*a), on(*b))), Line::plain(colour(rgb), (width as f32 * per_mm).max(LEAST.1)));
            }
        }
        let figures: Vec<drawing2d::Text2d> = drawing.dimensions.iter().map(|d| d.label()).collect();
        for text in drawing.texts.iter().chain(&figures) {
            let size = text.height as f32 * per_unit / if text.family.is_some() { 1.0 } else { CAPITALS };
            let align_x = match text.align {
                drawing2d::Align::Left => iced::alignment::Horizontal::Left,
                drawing2d::Align::Center => iced::alignment::Horizontal::Center,
                drawing2d::Align::Right => iced::alignment::Horizontal::Right,
            };
            let foot = on(text.at);
            frame.with_save(|frame| {
                frame.translate(iced::Vector::new(foot.x, foot.y));
                frame.rotate(-text.angle as f32);
                frame.fill_text(canvas::Text {
                    content: text.text.clone(),
                    position: Point::new(0.0, -STANDS * size),
                    color: colour(text.color.unwrap_or_default()),
                    size: size.into(),
                    line_height: iced::widget::text::LineHeight::Relative(1.0),
                    align_x: align_x.into(),
                    align_y: iced::alignment::Vertical::Top,
                    ..canvas::Text::default()
                });
            });
        }
        vec![frame.into_geometry()]
    }
}

/// Where the points of a drawing that reaches from `low` to `high` come in `size` (pixels), and
/// how many pixels a metre is.
fn fitted(low: [f32; 2], high: [f32; 2], size: iced::Size) -> (impl Fn([f64; 2]) -> Point, f32) {
    let margin = 4.0;
    let (wide, tall) = ((high[0] - low[0]).max(0.01), (high[1] - low[1]).max(0.01));
    let scale = ((size.width - 2.0 * margin) / wide).min((size.height - 2.0 * margin) / tall).max(0.01);
    let middle = [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0];
    (move |q: [f64; 2]| Point::new(size.width / 2.0 + (q[0] as f32 - middle[0]) * scale, size.height / 2.0 - (q[1] as f32 - middle[1]) * scale), scale)
}

impl canvas::Program<Message> for OnPage {
    type State = ();

    fn draw(&self, _state: &(), renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: iced::mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("template sample");
        let mut frame = Frame::new(renderer, bounds.size());
        let Sample { cut, rules, scale, .. } = &self.sample;
        let Some((low, high)) = cut.extent else { return vec![frame.into_geometry()] };
        let (on, per_metre) = fitted(low, high, bounds.size());
        // (a millimetre of its paper, in pixels: a pen is as wide against the building as on paper)
        let per_mm = per_metre * *scale as f32 / 1000.0;
        let pen: &mut dyn Pen = &mut frame;
        if rules.hatched {
            crate::app::hatch::draw_fills(pen, cut, None, &|q| Some(on(q)), per_metre, 0.0, None);
        }
        let shade = |colour: Option<[u8; 3]>, alpha: f32| Color { a: alpha, ..colour.map_or(self.ink, |[r, g, b]| Color::from_rgb8(r, g, b)) };
        let (wide_cut, wide_seen) = ((rules.cut.width as f32 * per_mm).max(LEAST.0), (rules.beyond.width as f32 * per_mm).max(LEAST.1));
        let mut draw = |segments: &[crate::drawing::Segment], line: Line| {
            pen.lines(&mut segments.iter().map(|[a, b]| (on(a.map(f64::from)), on(b.map(f64::from)))), line);
        };
        draw(&cut.below, Line::plain(shade(rules.beyond.colour, 0.55), wide_seen));
        draw(&cut.segments, Line::plain(shade(rules.cut.colour, 1.0), wide_cut));
        for inked in &cut.inked {
            let (plain, width) = if inked.cut { (shade(rules.cut.colour, 1.0), wide_cut) } else { (shade(rules.beyond.colour, 0.55), wide_seen) };
            let colour = inked.ink.color.map_or(plain, |[r, g, b]| Color::from_rgb8(r, g, b));
            let least = if inked.cut { LEAST.0 } else { LEAST.1 };
            draw(&inked.lines, Line::plain(colour, inked.ink.width.map_or(width, |mm| (mm * per_mm).max(least))));
        }
        vec![frame.into_geometry()]
    }
}
