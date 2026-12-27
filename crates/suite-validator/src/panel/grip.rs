//! Edges and heads that are dragged: the edge between the list of models and the tabs under it, the
//! one under the part shown beside the panel, and the heads of the matrix columns.

use super::*;
use iced::widget::canvas;
use iced::{mouse, Color, Point, Rectangle, Size};

/// The least height the part shown beside the panel can be dragged to (pixels), and what it leaves
/// the properties under it.
pub const LEAST_BESIDE: f32 = 160.0;
pub const LEAST_UNDER: f32 = 320.0;
/// The least height the list of models can be dragged to (pixels).
pub const LEAST_HEIGHT: f32 = 48.0;
/// How near the right edge of a column's head a press takes the edge instead of the head.
const EDGE: f32 = 6.0;
/// The space between two columns of the matrix.
pub const COLUMN_GAP: f32 = 2.0;

/// A drag in progress: where the pointer was at its first move, once there was one, and where it is.
#[derive(Debug, Default)]
pub struct Drag {
    held: bool,
    start: Option<Point>,
    now: Point,
    /// The edge of a column is held, not its head.
    edge: bool,
    pressed: Option<std::time::Instant>,
}

impl Drag {
    fn press(&mut self, edge: bool) {
        (self.held, self.start, self.edge) = (true, None, edge);
    }

    /// How far the pointer went since the press. The first move is where it counts from: a press
    /// has its place in the scrolled panel, a move in the window.
    fn moved(&mut self, to: Point) -> iced::Vector {
        self.now = to;
        to - *self.start.get_or_insert(to)
    }

    fn release(&mut self) -> Option<iced::Vector> {
        std::mem::take(&mut self.held).then(|| self.start.take().map_or(iced::Vector::ZERO, |start| self.now - start))
    }
}

/// The edge under a list: dragged it gives the list another height, a double click lets the list
/// have its own again.
pub struct ListEdge {
    /// How high the list is now.
    pub height: f32,
    pub line: Color,
    /// What says its height, none for its own.
    pub to: fn(Option<f32>) -> Event,
}

impl canvas::Program<Message> for ListEdge {
    /// The drag, and the height it started from.
    type State = (Drag, f32);

    fn update(&self, (drag, from): &mut (Drag, f32), event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        let heights = |height: Option<f32>| Message::Collab((self.to)(height));
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if cursor.is_over(bounds) => {
                let twice = drag.pressed.replace(std::time::Instant::now()).is_some_and(|t| t.elapsed().as_millis() < 400);
                if twice {
                    drag.held = false;
                    return Some(canvas::Action::publish(heights(None)).and_capture());
                }
                drag.press(true);
                *from = self.height;
                Some(canvas::Action::capture())
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { position }) if drag.held => Some(canvas::Action::publish(heights(Some(*from + drag.moved(*position).y))).and_capture()),
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if drag.held => {
                drag.release();
                Some(canvas::Action::publish(Message::Collab(Event::LayoutKept)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, _: &(Drag, f32), renderer: &iced::Renderer, _: &iced::Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let y = (bounds.height / 2.0).floor();
        frame.fill_rectangle(Point::new(0.0, y), Size::new(bounds.width, 1.0), self.line);
        // a short thick part in the middle says it can be taken hold of
        frame.fill_rectangle(Point::new(bounds.width / 2.0 - 14.0, y - 1.0), Size::new(28.0, 3.0), self.line);
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, (drag, _): &(Drag, f32), bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if drag.held || cursor.is_over(bounds) { mouse::Interaction::ResizingVertically } else { mouse::Interaction::None }
    }
}

/// Over the head of a matrix column: dragged to the side the column goes there, its right edge
/// dragged makes it wider or narrower. A click goes through to the button under it.
pub struct ColumnHead {
    /// The discipline of the column, and the place it has now.
    pub column: usize,
    pub at: usize,
    /// The widths of the columns, in the order they stand.
    pub widths: Vec<f32>,
}

impl ColumnHead {
    /// How many places the column goes when its head is dragged `dx`: past every neighbour of
    /// which it passes the middle.
    pub fn places(&self, dx: f32) -> i32 {
        let mut gone = 0.0;
        let mut places = 0;
        let ahead: Vec<f32> = if dx > 0.0 { self.widths.iter().skip(self.at + 1).copied().collect() } else { self.widths[..self.at.min(self.widths.len())].iter().rev().copied().collect() };
        for width in ahead {
            if dx.abs() < gone + (width + COLUMN_GAP) / 2.0 {
                break;
            }
            gone += width + COLUMN_GAP;
            places += 1;
        }
        if dx > 0.0 { places } else { -places }
    }
}

impl canvas::Program<Message> for ColumnHead {
    /// The drag, and the width it started from.
    type State = (Drag, f32);

    fn update(&self, (drag, from): &mut (Drag, f32), event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let edge = cursor.position_in(bounds)?.x > bounds.width - EDGE;
                drag.press(edge);
                *from = self.widths.get(self.at).copied().unwrap_or(bounds.width);
                edge.then(canvas::Action::capture)
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { position }) if drag.held => {
                let by = drag.moved(*position);
                Some(if drag.edge { canvas::Action::publish(Message::Collab(Event::MatrixColumnSize(self.column, *from + by.x))).and_capture() } else { canvas::Action::request_redraw() })
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if drag.held => {
                let edge = drag.edge;
                let places = self.places(drag.release()?.x);
                match (edge, places) {
                    (true, _) => Some(canvas::Action::capture()),
                    // not past a neighbour: a click on the head
                    (false, 0) => None,
                    (false, by) => Some(canvas::Action::publish(Message::Collab(Event::MatrixColumnDrop(self.column, by))).and_capture()),
                }
            }
            _ => None,
        }
    }

    fn draw(&self, (drag, _): &(Drag, f32), renderer: &iced::Renderer, theme: &iced::Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        if drag.held && !drag.edge && drag.start.is_some() {
            // on which side of the head the column would come
            let places = self.places((drag.now - drag.start.unwrap_or(drag.now)).x);
            if places != 0 {
                let x = if places > 0 { bounds.width - 3.0 } else { 0.0 };
                frame.fill_rectangle(Point::new(x, 0.0), Size::new(3.0, bounds.height), theme.extended_palette().primary.base.color);
            }
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, (drag, _): &(Drag, f32), bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        let on_edge = cursor.position_in(bounds).is_some_and(|at| at.x > bounds.width - EDGE);
        match (drag.held, drag.edge) {
            (true, true) => mouse::Interaction::ResizingHorizontally,
            (true, false) if drag.start.is_some() => mouse::Interaction::Grabbing,
            (false, _) if on_edge => mouse::Interaction::ResizingHorizontally,
            _ => mouse::Interaction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_goes_past_the_neighbours_whose_middle_it_passes() {
        let head = |at: usize| ColumnHead { column: 9, at, widths: vec![32.0, 60.0, 32.0, 32.0] };
        assert_eq!((head(0).places(20.0), head(0).places(31.0), head(0).places(79.0), head(0).places(900.0)), (0, 1, 2, 3));
        assert_eq!((head(2).places(-20.0), head(2).places(-31.0), head(2).places(-900.0)), (0, -1, -2));
        assert_eq!((head(3).places(500.0), head(0).places(-500.0)), (0, 0), "at the end already");
    }
}
