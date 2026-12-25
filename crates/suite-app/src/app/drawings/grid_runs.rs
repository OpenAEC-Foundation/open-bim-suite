//! The grid lines of a view that says itself how they look (its `look`, see [`crate::signs`]).
//!
//! Such a view draws a grid line as far as it says and with its bubble where it says, not as the
//! model has it. So that is what is picked, lit and changed here: a grip on each end of the grid
//! lines picked makes them longer or shorter on this view, and the right pane says at which end
//! their bubble stands. The lines of the model stay as they are.

use super::marks::ViewMarks;
use crate::annotations::{Datum, DatumKind, PICKED};
use crate::app::{App, Message};
use crate::measure::hover::Screen;
use crate::signs::Run;
use crate::theme::Palette;
use glam::DVec2;
use iced::widget::canvas::{Frame, Path, Stroke};
use iced::widget::{column, text, Row};
use iced::{Color, Element, Point, Size};
use openaec_ui::design::a11y;
use openaec_ui::design::a11y::action::button;
use openaec_ui::Language;

/// Within how many pixels an end dragged goes to the height of the end of another line.
const BESIDE: f32 = 10.0;

/// What a view says itself of its grid lines and levels, for its marks.
#[derive(Debug, Clone)]
pub struct OwnLook {
    pub look: serde_json::Value,
    pub scale: f64,
    pub runs: Vec<Run>,
    /// Whether the ends can be dragged: in the Modeller.
    pub editable: bool,
}

impl App {
    /// The view shown, when it says itself how its grid lines and levels look.
    pub fn own_look(&self) -> Option<&str> {
        self.shown_view().filter(|view| crate::signs::has_look(&self.document, view))
    }

    /// The grid lines and levels of such a view in the model, each as far as the view draws it.
    pub(crate) fn run_datums(&self, view: &str) -> Vec<Datum> {
        let (Some(model), Some(frame)) = (self.model.as_ref(), self.drawing_frame(view)) else { return Vec::new() };
        crate::signs::runs(&self.document, view, &self.view_datums(view))
            .into_iter()
            .filter_map(|r| {
                let kind = match r.level {
                    Some(z) => DatumKind::Level(z),
                    None => DatumKind::Grid(model.project.grids.iter().position(|g| g.name == r.name)?),
                };
                let [a, b] = r.ends.map(|q| frame.world(q).to_array());
                Some(Datum { clipped: None, line: crate::model::GridLine { name: r.name, a, b, rise: 0.0, bare: r.heads.map(|head| !head && r.level.is_none()) }, kind })
            })
            .collect()
    }

    /// The bubbles of grid line `shown` as the view shown draws them, where it says itself how: at
    /// which end, the middle and the radius on a viewport of this size.
    pub fn run_bubbles(&self, shown: usize, width: f32, height: f32) -> Option<Vec<(usize, Point, f32)>> {
        self.own_look()?;
        let name = &self.model.as_ref()?.project.grids.get(shown)?.name;
        let marks = self.marks_layer(self.theme.palette(), crate::app::standalone_language())?;
        let screen = marks.screen(iced::Rectangle::new(Point::ORIGIN, Size::new(width, height)));
        let run = marks.own.as_ref()?.runs.iter().find(|r| r.level.is_none() && r.name == *name)?;
        Some(marks.run_heads(&screen, run))
    }

    /// The grid lines picked, as view `view` draws them.
    fn picked_runs(&self, view: &str) -> Vec<Run> {
        let picked = self.picked_grid_names();
        crate::signs::runs(&self.document, view, &self.view_datums(view)).into_iter().filter(|r| r.level.is_none() && picked.contains(&r.name)).collect()
    }

    /// The low end (0) or the high one (1) of the grid lines picked goes `by` further along them on
    /// view `view`. Those that are locked stay. One step to take back.
    pub fn move_grid_runs(&mut self, view: &str, end: usize, by: f64) {
        if !self.annotates || !self.modeller.in_modeller || end > 1 {
            return;
        }
        let locked = self.locked_grid_names();
        let runs: Vec<Run> = self.picked_runs(view).into_iter().filter(|r| !locked.contains(&r.name)).map(|r| r.moved(end, by)).collect();
        self.document.set_runs(view, &runs);
    }

    /// The grid lines picked have their bubble at these ends (low, high) on the view shown. One
    /// step to take back.
    pub fn set_grid_run_heads(&mut self, heads: [bool; 2]) {
        let Some(view) = self.own_look().map(str::to_string).filter(|_| self.annotates && self.modeller.in_modeller) else { return };
        let names: Vec<String> = self.picked_runs(&view).into_iter().map(|r| r.name).collect();
        self.document.set_run_heads(&view, &names, heads);
    }

    /// The choice in the right pane at which end the grid lines picked have their bubble on the
    /// view shown; none where the view does not say that itself.
    pub(crate) fn run_heads_choice(&self, p: Palette, l: Language) -> Option<Element<'static, Message>> {
        let view = self.own_look().filter(|_| self.annotates && self.modeller.in_modeller)?;
        let runs = self.picked_runs(view);
        let along = runs.first()?.along();
        let sides = if along[1].abs() >= along[0].abs() { [l.text("Onder", "Below"), l.text("Boven", "Above")] } else { [l.text("Links", "Left"), l.text("Rechts", "Right")] };
        let one = |label: &'static str, heads: [bool; 2]| -> Element<'static, Message> {
            let on = runs.iter().all(|r| r.heads == heads);
            let choice = button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(on, s)).on_press(Message::GridRunHeads(heads));
            a11y::node(choice, a11y::Node::new(a11y::Role::ToggleButton, label).selected(on))
        };
        let choices = Row::with_children(vec![one(sides[0], [true, false]), one(sides[1], [false, true]), one(l.text("Beide", "Both"), [true, true])]).spacing(4).wrap();
        Some(column![text(l.text("Bol in deze weergave", "Bubble in this view")).size(12).color(p.text_secondary), choices].spacing(4).into())
    }
}

impl ViewMarks {
    /// The bubbles of a line on screen: at which end, the middle and the radius.
    pub(crate) fn run_heads(&self, screen: &Screen, run: &Run) -> Vec<(usize, Point, f32)> {
        let Some(own) = &self.own else { return Vec::new() };
        let radius = run.bubble * own.scale / 1000.0;
        [0, 1].into_iter().filter_map(|end| {
            let c = run.bubble_at(end, own.scale)?;
            let at = self.px(screen, c)?;
            Some((end, at, at.distance(self.px(screen, [c[0], c[1] + radius])?)))
        }).collect()
    }

    /// The grid lines picked, on a view with a look of its own.
    fn picked_runs(&self) -> impl Iterator<Item = &Run> {
        self.own.iter().flat_map(|own| &own.runs).filter(|r| r.level.is_none() && self.picked_grids.contains(&r.name))
    }

    /// The grips of the grid lines picked: the line, its low end (0) or its high one (1), and where
    /// it is on screen. Locked grid lines have none.
    pub fn run_grips(&self, screen: &Screen) -> Vec<(String, usize, Point)> {
        if self.busy() || self.transforming || !self.own.as_ref().is_some_and(|own| own.editable) {
            return Vec::new();
        }
        self.picked_runs()
            .filter(|r| !self.locked_grids.contains(&r.name))
            .flat_map(|r| [0, 1].map(|end| self.px(screen, r.ends[end]).map(|at| (r.name.clone(), end, at))))
            .flatten()
            .collect()
    }

    /// How far along grid line `name` its end goes that is dragged to `p`: beside the end of
    /// another line that runs its way when it is near that, else onto whole centimetres.
    pub(crate) fn run_moved_by(&self, screen: &Screen, name: &str, end: usize, p: Point) -> Option<f64> {
        let run = self.picked_runs().find(|r| r.name == name)?;
        let (along, at) = (DVec2::from(run.along()), DVec2::from(run.ends[end]));
        let by = (DVec2::from(self.at(screen, p)?) - at).dot(along);
        let place = |by: f64| self.px(screen, (at + along * by).to_array());
        let here = place(by)?;
        let others = self.own.iter().flat_map(|own| &own.runs)
            .filter(|r| r.level.is_none() && !self.picked_grids.contains(&r.name) && DVec2::from(r.along()).perp_dot(along).abs() < 1e-6)
            .flat_map(|r| r.ends);
        let near = others
            .map(|q| (DVec2::from(q) - at).dot(along))
            .filter_map(|by| Some((by, place(by)?.distance(here))))
            .filter(|(_, d)| *d <= BESIDE)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let from = at.dot(along);
        Some(near.map_or_else(|| ((from + by) * 100.0).round() / 100.0 - from, |(by, _)| by))
    }

    /// The grid lines picked as the view has them, lit, with their grips; `drag` is the end being
    /// dragged and how far it went.
    pub(crate) fn draw_picked_runs(&self, frame: &mut Frame, screen: &Screen, drag: Option<(usize, f64)>) {
        let Some(own) = &self.own else { return };
        let grips = self.run_grips(screen);
        let paper = if self.palette.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE };
        let ink = [PICKED.r, PICKED.g, PICKED.b].map(|v| (v * 255.0).round() as u8);
        for run in self.picked_runs() {
            let free = grips.iter().any(|(name, ..)| *name == run.name);
            let run = drag.filter(|_| free).map_or_else(|| run.clone(), |(end, by)| run.moved(end, by));
            let behind = if self.on_paper { paper } else { self.palette.viewport };
            super::marks::draw_art(frame, &crate::signs::picked_art(&own.look, own.scale, &run, ink), PICKED, behind, &|q| self.px(screen, q), self.paper(screen, [0.0, 0.0]) / 1000.0);
            for at in run.ends.iter().filter(|_| free).filter_map(|q| self.px(screen, *q)) {
                let grip = Path::rectangle(Point::new(at.x - 5.0, at.y - 5.0), Size::new(10.0, 10.0));
                frame.fill(&grip, paper);
                frame.stroke(&grip, Stroke::default().with_color(self.palette.accent).with_width(2.0));
            }
        }
    }
}
