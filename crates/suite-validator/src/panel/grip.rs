//! Edges and heads that are dragged: the edge between the list of models and the tabs under it, the
//! one under the part shown beside the panel, the one over the part under the 3D view,
//! the heads of the matrix columns and those of the panel's parts.

use super::*;
use crate::app::kinds::validator::layout::Place;
use iced::widget::canvas;
use iced::{mouse, Color, Point, Rectangle, Size};

/// The least height the part shown beside the panel can be dragged to (pixels), and what it leaves
/// the properties under it.
pub const LEAST_BESIDE: f32 = 160.0;
pub const LEAST_UNDER: f32 = 320.0;
/// The least height the part under the 3D view can be dragged to (pixels), what it leaves the 3D
/// view with the bars of the window over it, and the height a part needs: in a lower pane it
/// scrolls.
pub const LEAST_BELOW: f32 = 120.0;
pub const LEAST_OVER: f32 = 420.0;
pub const LEAST_WHOLE: f32 = 420.0;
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

    /// Whether what is held went far enough to be a drag.
    fn pulled(&self) -> bool {
        let by = self.now - self.start.unwrap_or(self.now);
        self.held && by.x.hypot(by.y) > PULLED
    }

    fn release(&mut self) -> Option<iced::Vector> {
        std::mem::take(&mut self.held).then(|| self.start.take().map_or(iced::Vector::ZERO, |start| self.now - start))
    }
}

/// The edge under a list: dragged it gives the list another height, a double click lets the list
/// have its own again. Or the edge over a pane at the bottom.
pub struct ListEdge {
    /// How high the list is now.
    pub height: f32,
    /// The edge lies over what it makes higher: that grows when it is dragged up.
    pub over: bool,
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
            iced::Event::Mouse(mouse::Event::CursorMoved { position }) if drag.held => {
                let down = drag.moved(*position).y;
                Some(canvas::Action::publish(heights(Some(*from + if self.over { -down } else { down }))).and_capture())
            }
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

/// How far the head of a part is pulled before it is a drag and no longer a click (pixels).
const PULLED: f32 = 14.0;

/// The heads of parts of the panel (its bar, or the title of a part shown elsewhere): dragged, a
/// part goes to where it is let go; a click goes through to what lies under it. A right click
/// gives the part a window of its own where the app can have one.
pub struct PartHead {
    /// Where these parts show.
    pub from: Place,
    /// Row by row, with how wide each is beside the others.
    pub rows: Vec<Vec<(Tab, u16)>>,
    pub windows: bool,
    pub mark: Color,
}

impl PartHead {
    /// The part whose head is at `at`, and where that head lies.
    fn at(&self, at: Point, size: Size) -> Option<(Tab, Rectangle)> {
        let high = size.height / self.rows.len().max(1) as f32;
        let r = (at.y / high.max(1.0)) as usize;
        let row = self.rows.get(r)?;
        let total = row.iter().map(|(_, w)| f32::from(*w)).sum::<f32>().max(1.0);
        let mut left = 0.0;
        row.iter().find_map(|(part, w)| {
            let wide = f32::from(*w) / total * size.width;
            let head = Rectangle { x: left, y: r as f32 * high, width: wide, height: high };
            left += wide;
            (at.x < left).then_some((*part, head))
        })
    }
}

impl canvas::Program<Message> for PartHead {
    /// The drag, and the part taken hold of.
    type State = (Drag, Option<(Tab, Rectangle)>);

    fn update(&self, (drag, taken): &mut Self::State, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                *taken = self.at(cursor.position_in(bounds)?, bounds.size());
                drag.press(false);
                None
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if self.windows && self.from != Place::Apart => {
                let (part, _) = self.at(cursor.position_in(bounds)?, bounds.size())?;
                Some(canvas::Action::publish(Message::Collab(Event::PartTo(part, Place::Apart))).and_capture())
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { position }) if drag.held => {
                drag.moved(*position);
                Some(canvas::Action::request_redraw())
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if drag.held => {
                let by = drag.release()?;
                let (part, _) = taken.take()?;
                (by.x.hypot(by.y) > PULLED).then(|| canvas::Action::publish(Message::Collab(Event::PartDropped(self.from, part, [drag.now.x, drag.now.y]))).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, (drag, taken): &Self::State, renderer: &iced::Renderer, _: &iced::Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        if let (Some((_, head)), true) = (taken, drag.pulled()) {
            // a line around the part that is on its way
            let head = canvas::Path::rounded_rectangle(Point::new(head.x + 1.0, head.y + 1.0), Size::new(head.width - 2.0, head.height - 2.0), 5.0.into());
            frame.stroke(&head, canvas::Stroke::default().with_color(self.mark).with_width(2.0));
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, (drag, _): &Self::State, _: Rectangle, _: mouse::Cursor) -> mouse::Interaction {
        if drag.pulled() { mouse::Interaction::Grabbing } else { mouse::Interaction::None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::Program;

    #[test]
    fn the_head_of_a_part_is_dragged_out_and_a_click_goes_through() {
        let rows = vec![vec![(Tab::Checks, 10), (Tab::Clashes, 10)], vec![(Tab::Colours, 10)]];
        let head = PartHead { from: Place::Panel, rows, windows: true, mark: Color::BLACK };
        let bounds = Rectangle { x: 100.0, y: 50.0, width: 200.0, height: 60.0 };
        let mut state = Default::default();
        let mut does = |event: mouse::Event, x: f32, y: f32| {
            let action = head.update(&mut state, &iced::Event::Mouse(event), bounds, mouse::Cursor::Available(Point::new(x, y)));
            action.and_then(|a| a.into_inner().0)
        };
        let moved = |x: f32, y: f32| mouse::Event::CursorMoved { position: Point::new(x, y) };
        let (press, release) = (mouse::Event::ButtonPressed(mouse::Button::Left), mouse::Event::ButtonReleased(mouse::Button::Left));
        // a click, with the hand not quite still
        assert!(does(press, 230.0, 60.0).is_none() && does(moved(231.0, 60.0), 231.0, 60.0).is_none() && does(moved(235.0, 61.0), 235.0, 61.0).is_none());
        assert!(does(release, 235.0, 61.0).is_none());
        // pulled away: the clashes, let go far to the right
        let _ = does(press, 230.0, 60.0);
        let _ = does(moved(232.0, 60.0), 232.0, 60.0);
        let _ = does(moved(900.0, 300.0), 900.0, 300.0);
        assert!(matches!(does(release, 900.0, 300.0), Some(Message::Collab(Event::PartDropped(Place::Panel, Tab::Clashes, [x, y]))) if (x, y) == (900.0, 300.0)));
        // the second row, with the other button
        let right = mouse::Event::ButtonPressed(mouse::Button::Right);
        assert!(matches!(does(right, 290.0, 100.0), Some(Message::Collab(Event::PartTo(Tab::Colours, Place::Apart)))));
        // a press beside it takes nothing
        assert!(does(press, 20.0, 60.0).is_none() && does(moved(400.0, 60.0), 400.0, 60.0).is_none() && does(release, 400.0, 60.0).is_none());
    }

    #[test]
    fn the_edge_over_a_pane_at_the_bottom_makes_it_higher_when_it_is_dragged_up() {
        let bounds = Rectangle { x: 0.0, y: 600.0, width: 800.0, height: 9.0 };
        let dragged = |over: bool, to: f32| {
            let edge = ListEdge { height: 300.0, over, line: Color::BLACK, to: Event::BelowHeight };
            let mut state = Default::default();
            let mut does = |event: mouse::Event, y: f32| edge.update(&mut state, &iced::Event::Mouse(event), bounds, mouse::Cursor::Available(Point::new(400.0, y))).and_then(|a| a.into_inner().0);
            let _ = does(mouse::Event::ButtonPressed(mouse::Button::Left), 604.0);
            let _ = does(mouse::Event::CursorMoved { position: Point::new(400.0, 604.0) }, 604.0);
            let said = does(mouse::Event::CursorMoved { position: Point::new(400.0, to) }, to);
            assert!(matches!(does(mouse::Event::ButtonReleased(mouse::Button::Left), to), Some(Message::Collab(Event::LayoutKept))));
            match said {
                Some(Message::Collab(Event::BelowHeight(height))) => height,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!((dragged(true, 554.0), dragged(true, 624.0)), (Some(350.0), Some(280.0)));
        assert_eq!(dragged(false, 554.0), Some(250.0), "an edge under a list the other way");
    }

    #[test]
    fn a_column_goes_past_the_neighbours_whose_middle_it_passes() {
        let head = |at: usize| ColumnHead { column: 9, at, widths: vec![32.0, 60.0, 32.0, 32.0] };
        assert_eq!((head(0).places(20.0), head(0).places(31.0), head(0).places(79.0), head(0).places(900.0)), (0, 1, 2, 3));
        assert_eq!((head(2).places(-20.0), head(2).places(-31.0), head(2).places(-900.0)), (0, -1, -2));
        assert_eq!((head(3).places(500.0), head(0).places(-500.0)), (0, 0), "at the end already");
    }
}
