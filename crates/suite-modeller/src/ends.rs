//! The gizmo at an end of a selected element (a wall, a curtain wall, a beam, a duct): arrows from
//! that end, as the gizmo of a group has them, so an end goes more ways than along its element.
//!
//! - **Along** the element: it gets longer or shorter and keeps its direction.
//! - **Across** it, level: it turns about its other end.
//! - **Up**, for a linear element only: that end rises or falls. A wall has one foot, which its
//!   grip in the middle moves.
//! - **The square** at the end itself moves it freely, as before.
//! - **A click on an arrow** without a drag starts the move along it: the cursor says how far, or
//!   a distance is typed; a click or Enter puts it down and Esc drops it.
//!
//! An arrow has the colour of the axis it runs nearest to: x red, y green, z blue. With the arrows
//! of the gizmo switched off an end is one arrow that points along the element.

use crate::edit::{project, EditOverlay};
use crate::gizmo::{arrow_tips, draw_arrow, NEAR};
use bim_core::Shape;
use glam::{DVec3, Vec3};
use iced::widget::canvas::Frame;
use iced::{Point, Size};

/// One arrow at an end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Way {
    /// The point of the overlay it stands at.
    pub point: usize,
    /// The axis whose colour it has (0 to 2: x, y, z).
    pub axis: usize,
    pub way: Vec3,
    /// The end moves along it now.
    pub held: bool,
}

/// Which ways end `end` of `shape` goes, its axis from `points[0]` to `points[1]`: each with the
/// axis whose colour it takes.
pub fn ways_of(shape: &Shape, points: [DVec3; 2], end: usize) -> Vec<(usize, DVec3)> {
    let out = (points[end] - points[1 - end]).normalize_or_zero();
    if out == DVec3::ZERO {
        return Vec::new();
    }
    let linear = matches!(shape, Shape::Linear(_));
    // a column: along it is up
    if out.truncate().length() < 1e-6 {
        return if linear { vec![(0, DVec3::X), (1, DVec3::Y), (2, out)] } else { Vec::new() };
    }
    // the same way across at both ends
    let across = DVec3::new(-out.y, out.x, 0.0).normalize();
    let across = if across.y < -1e-9 || (across.y.abs() <= 1e-9 && across.x < 0.0) { -across } else { across };
    let along = if out.x.abs() >= out.y.abs() { 0 } else { 1 };
    let mut ways = vec![(along, out), (1 - along, across)];
    if linear {
        ways.push((2, DVec3::Z));
    }
    ways
}

/// The arrows at both ends of `shape`.
pub fn at_both(shape: &Shape, points: [DVec3; 2]) -> Vec<Way> {
    (0..2).flat_map(|point| ways_of(shape, points, point).into_iter().map(move |(axis, way)| Way { point, axis, way: way.as_vec3(), held: false })).collect()
}

impl EditOverlay {
    /// The arrows of point `point` on screen, each with its tip; none for one the view looks along.
    fn tips_at(&self, size: Size, point: usize) -> Option<(Point, Vec<(Way, Point)>)> {
        let ways: Vec<Way> = self.ways.iter().filter(|w| w.point == point).copied().collect();
        let at = *self.points.get(point)?;
        let along: Vec<Vec3> = ways.iter().map(|w| w.way).collect();
        let (middle, tips) = arrow_tips(at, &along, |p| project(&self.view_proj, size, p))?;
        Some((middle, ways.into_iter().zip(tips).filter_map(|(w, tip)| Some((w, tip?))).collect()))
    }

    /// The arrow under `at` (viewport pixels). The points themselves go first.
    pub(crate) fn way_at(&self, size: Size, at: Point) -> Option<Way> {
        let near = crate::app::drawings::marks::near;
        let mut best: Option<(Way, f32)> = None;
        for point in 0..self.points.len().min(2) {
            let Some((middle, tips)) = self.tips_at(size, point) else { continue };
            if middle.distance(at) <= NEAR {
                return None;
            }
            for (way, tip) in tips {
                let d = near(middle, tip, at);
                if d <= NEAR && best.is_none_or(|(_, b)| d < b) {
                    best = Some((way, d));
                }
            }
        }
        best.map(|(way, _)| way)
    }

    pub(crate) fn draw_ways(&self, frame: &mut Frame, size: Size, hover: Option<Way>) {
        for point in 0..self.points.len().min(2) {
            let Some((middle, tips)) = self.tips_at(size, point) else { continue };
            for (way, tip) in tips {
                let lit = way.held || hover.is_some_and(|h| (h.point, h.axis) == (way.point, way.axis));
                draw_arrow(frame, middle, tip, way.axis, lit);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::{EditEvent, EditState};
    use crate::app::Message;
    use glam::{DVec2, Mat4};
    use iced::widget::canvas::Program;
    use iced::{mouse, Color, Rectangle};

    fn wall(from: DVec2, to: DVec2) -> Shape {
        Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { start: from, end: to, base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })
    }

    #[test]
    fn an_end_goes_along_its_element_and_across_it_and_a_beams_end_goes_up_too() {
        let (a, b) = (DVec3::ZERO, DVec3::new(3.0, 4.0, 0.0));
        let ways = ways_of(&wall(a.truncate(), b.truncate()), [a, b], 1);
        // nearer to y than to x: along is green, across red
        assert_eq!(ways.iter().map(|w| w.0).collect::<Vec<_>>(), [1, 0]);
        assert!((ways[0].1 - DVec3::new(0.6, 0.8, 0.0)).length() < 1e-9 && (ways[1].1 - DVec3::new(-0.8, 0.6, 0.0)).length() < 1e-9, "{ways:?}");
        // the other end: away from the wall there, across the same way
        let start = ways_of(&wall(a.truncate(), b.truncate()), [a, b], 0);
        assert!((start[0].1 + ways[0].1).length() < 1e-9 && (start[1].1 - ways[1].1).length() < 1e-9);
        let linear = |start, end| Shape::Linear(bim_core::LinearDef { start, end, profile: bim_core::ProfileDef::Rectangle { width: 0.1, height: 0.2 }, roll: 0.0, role: bim_core::LinearRole::Member });
        assert_eq!(ways_of(&linear(a, b), [a, b], 1).len(), 3);
        let top = DVec3::new(0.0, 0.0, 3.0);
        assert_eq!(ways_of(&linear(a, top), [a, top], 1), [(0, DVec3::X), (1, DVec3::Y), (2, DVec3::Z)]);
        assert!(at_both(&wall(DVec2::ZERO, DVec2::ZERO), [a, a]).is_empty());
    }

    #[test]
    fn a_press_on_an_arrow_takes_that_way_and_one_on_the_end_itself_takes_the_point() {
        // 100 pixels a unit, the end in the middle of the view
        let points = [DVec3::new(-0.8, 0.0, 0.5), DVec3::new(0.0, 0.0, 0.5)];
        let overlay = EditOverlay {
            wall_edges: None, arc_grips: Vec::new(), arrows: Vec::new(), fading: Vec::new(), mesh: None, selected_sketch_line: None,
            ways: at_both(&wall(points[0].truncate(), points[1].truncate()), points),
            picked: vec![false; 2], points: points.map(|p| p.as_vec3()).to_vec(), closed: false, lines: None,
            view_proj: Mat4::IDENTITY, ink: Color::BLACK, fill: Color::WHITE,
        };
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(200.0, 200.0));
        let press = |x: f32, y: f32| {
            let event = iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
            overlay.update(&mut EditState::default(), &event, bounds, mouse::Cursor::Available(Point::new(x, y))).and_then(|a| a.into_inner().0)
        };
        let Some(Message::Edit(EditEvent::PressWay { index: 1, way })) = press(125.0, 102.0) else { panic!("the arrow along") };
        assert!((way - DVec3::X).length() < 1e-6, "{way}");
        let Some(Message::Edit(EditEvent::PressWay { index: 1, way })) = press(98.0, 75.0) else { panic!("the arrow across") };
        assert!((way - DVec3::Y).length() < 1e-6, "{way}");
        assert!(matches!(press(102.0, 101.0), Some(Message::Edit(EditEvent::Press { index: 1, add: false }))), "the square");
        assert!(press(125.0, 75.0).is_none(), "between the arrows there is nothing");
    }
}
