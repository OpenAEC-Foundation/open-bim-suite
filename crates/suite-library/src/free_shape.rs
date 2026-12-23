//! A profile of any shape in the profile editor: its corners drawn, and dragged on the drawing.
//!
//! A corner is dragged to its place, on whole millimetres; the mark halfway a side makes a corner
//! there. A click picks a corner, whose place is typed under the drawing. The profile changes when
//! the corner is let go, so one drag is one step.

use crate::app::kinds::library::profiles::ProfileMessage;
use crate::theme::Palette;
use bim_library::ProfileShape;
use glam::DVec2;
use iced::mouse;
use iced::widget::canvas::{self, Event, Frame, Path, Stroke};
use iced::{Color, Point, Rectangle, Renderer, Size};

/// How near a corner or a mark a click takes it (pixels).
const NEAR: f32 = 9.0;

/// The rings of a free shape: its outline, then its openings.
pub fn rings(shape: &ProfileShape) -> Vec<Vec<DVec2>> {
    let ProfileShape::Polygon { outer, holes } = shape else { return Vec::new() };
    std::iter::once(outer).chain(holes).map(|ring| ring.iter().map(|p| DVec2::from_array(*p)).collect()).collect()
}

/// The free shape of `rings`, about the middle of its bounding box.
pub fn of_rings(rings: Vec<Vec<DVec2>>) -> Option<ProfileShape> {
    let mut rings = rings.into_iter().map(|ring| ring.into_iter().map(|p| p.to_array()).collect::<Vec<_>>());
    Some(ProfileShape::Polygon { outer: rings.next()?, holes: rings.collect() }.centred())
}

/// The lower left corner of a shape's bounding box: where the places typed are measured from.
pub fn corner(shape: &ProfileShape) -> DVec2 {
    -shape.size() / 2.0
}

/// A corner of the shape, or a side to make one on.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Hit {
    Corner(usize, usize),
    /// The side from corner `.1` on.
    Side(usize, usize),
}

/// The drawing of a free shape whose corners are dragged.
pub struct ShapeEditor {
    pub rings: Vec<Vec<DVec2>>,
    pub size: DVec2,
    pub picked: Option<(usize, usize)>,
    pub fill: Color,
    pub palette: Palette,
}

/// What is dragged: the corner, whether it is new on its side, and where it is now.
#[derive(Debug, Default)]
pub struct Drag(Option<(usize, usize, bool, DVec2, bool)>);

impl ShapeEditor {
    fn scale(&self, bounds: Size) -> f32 {
        ((bounds.width - 32.0) / self.size.x.max(1e-6) as f32).min((bounds.height - 32.0) / self.size.y.max(1e-6) as f32)
    }

    fn on_paper(&self, q: DVec2, bounds: Size) -> Point {
        let scale = self.scale(bounds);
        Point::new(bounds.width / 2.0 + q.x as f32 * scale, bounds.height / 2.0 - q.y as f32 * scale)
    }

    /// The place of a point of the canvas, on a whole millimetre from the shape's lower left.
    fn in_shape(&self, at: Point, bounds: Size) -> DVec2 {
        let scale = f64::from(self.scale(bounds));
        let q = DVec2::new(f64::from(at.x - bounds.width / 2.0) / scale, f64::from(bounds.height / 2.0 - at.y) / scale);
        let from = -self.size / 2.0;
        ((q - from) * 1000.0).round() / 1000.0 + from
    }

    /// The corner under `at`, else the side whose middle lies under it.
    fn hit(&self, at: Point, bounds: Size) -> Option<Hit> {
        let far = |q: DVec2| self.on_paper(q, bounds).distance(at);
        let all = || self.rings.iter().enumerate().flat_map(|(r, ring)| ring.iter().enumerate().map(move |(k, q)| (r, k, *q, (*q + ring[(k + 1) % ring.len()]) / 2.0)));
        let nearest = |found: Vec<(f32, Hit)>| found.into_iter().filter(|(d, _)| *d <= NEAR).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, hit)| hit);
        nearest(all().map(|(r, k, q, _)| (far(q), Hit::Corner(r, k))).collect()).or_else(|| nearest(all().map(|(r, k, _, m)| (far(m), Hit::Side(r, k))).collect()))
    }

    /// The rings with what is dragged where it is now.
    fn dragged(&self, drag: &Drag) -> Vec<Vec<DVec2>> {
        let mut rings = self.rings.clone();
        if let Some((r, k, new, at, true)) = drag.0 {
            if new {
                rings[r].insert(k, at);
            } else {
                rings[r][k] = at;
            }
        }
        rings
    }
}

impl canvas::Program<ProfileMessage> for ShapeEditor {
    type State = Drag;

    fn update(&self, state: &mut Drag, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<ProfileMessage>> {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let at = cursor.position_in(bounds)?;
                state.0 = Some(match self.hit(at, bounds.size())? {
                    Hit::Corner(r, k) => (r, k, false, self.rings[r][k], false),
                    Hit::Side(r, k) => (r, k + 1, true, self.in_shape(at, bounds.size()), true),
                });
                Some(canvas::Action::request_redraw().and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (.., at, moved) = state.0.as_mut()?;
                let p = cursor.position_from(bounds.position())?;
                let to = self.in_shape(p, bounds.size());
                *moved |= to.distance(*at) > 0.5e-3;
                *at = to;
                Some(canvas::Action::request_redraw().and_capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let (ring, at, new, to, moved) = state.0.take()?;
                let message = if moved { ProfileMessage::Corner { ring, at, new, to: to.to_array() } } else { ProfileMessage::PickCorner(ring, at) };
                Some(canvas::Action::publish(message).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, state: &Drag, renderer: &Renderer, _theme: &iced::Theme, bounds: Rectangle, cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("ShapeEditor");
        let mut frame = Frame::new(renderer, bounds.size());
        let rings = self.dragged(state);
        let at = |q: DVec2| self.on_paper(q, bounds.size());
        let path = Path::new(|b| {
            for ring in rings.iter().filter(|ring| ring.len() > 2) {
                b.move_to(at(ring[0]));
                ring[1..].iter().for_each(|q| b.line_to(at(*q)));
                b.close();
            }
        });
        frame.fill(&path, canvas::Fill { style: canvas::Style::Solid(self.fill), rule: canvas::fill::Rule::EvenOdd });
        frame.stroke(&path, Stroke::default().with_color(self.palette.text).with_width(1.0));
        let over = cursor.position_in(bounds).and_then(|p| self.hit(p, bounds.size()));
        let held = state.0.as_ref().map(|d| (d.0, d.1));
        for (r, ring) in rings.iter().enumerate() {
            for (k, q) in ring.iter().enumerate() {
                if held.is_none() {
                    let middle = at((*q + ring[(k + 1) % ring.len()]) / 2.0);
                    let size = if over == Some(Hit::Side(r, k)) { 4.0 } else { 2.5 };
                    let mark = Path::circle(middle, size);
                    frame.fill(&mark, self.palette.surface);
                    frame.stroke(&mark, Stroke::default().with_color(self.palette.accent).with_width(1.0));
                }
                let on = held == Some((r, k)) || (held.is_none() && (self.picked == Some((r, k)) || over == Some(Hit::Corner(r, k))));
                let half = if on { 5.0 } else { 3.5 };
                let p = at(*q);
                let square = Path::rectangle(Point::new(p.x - half, p.y - half), Size::new(2.0 * half, 2.0 * half));
                frame.fill(&square, if on { self.palette.accent } else { self.palette.surface });
                frame.stroke(&square, Stroke::default().with_color(self.palette.accent).with_width(1.5));
            }
        }
        // where it is dragged to, from the lower left corner
        if let Some((.., to, true)) = state.0 {
            let place = (to + self.size / 2.0) * 1000.0;
            frame.fill_text(canvas::Text { content: format!("{:.0} ; {:.0} mm", place.x, place.y), position: Point::new(4.0, 2.0), color: self.palette.text, size: 11.0.into(), ..canvas::Text::default() });
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &Drag, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if state.0.is_some() {
            return mouse::Interaction::Grabbing;
        }
        match cursor.position_in(bounds).and_then(|p| self.hit(p, bounds.size())) {
            Some(Hit::Corner(..)) => mouse::Interaction::Grab,
            Some(Hit::Side(..)) => mouse::Interaction::Copy,
            None => mouse::Interaction::default(),
        }
    }
}
