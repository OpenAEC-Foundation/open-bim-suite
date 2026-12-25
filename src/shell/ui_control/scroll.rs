use iced::advanced::widget::operation::{Outcome, Scrollable};
use iced::advanced::widget::Operation;
use iced::widget::scrollable::AbsoluteOffset;
use iced::{Point, Rectangle, Vector};

/// How far one step of the wheel scrolls a list, in pixels: as far as a turn of the mouse's.
const STEP: f32 = 60.0;

/// The wheel turned over a point of the window: the innermost list or panel under it that has
/// more than it shows scrolls. The first walk finds it, the second scrolls it.
pub(super) struct Under {
    at: Point,
    steps: f32,
    seen: usize,
    found: Option<usize>,
    scroll: Option<usize>,
}

impl Under {
    pub(super) fn new(at: Point, steps: f32) -> Under {
        Under { at, steps, seen: 0, found: None, scroll: None }
    }
}

impl Operation for Under {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn scrollable(&mut self, _: Option<&iced::widget::Id>, bounds: Rectangle, content: Rectangle, _: Vector, state: &mut dyn Scrollable) {
        let k = self.seen;
        self.seen += 1;
        match self.scroll {
            Some(wanted) if wanted == k => state.scroll_by(AbsoluteOffset { x: 0.0, y: -self.steps * STEP }, bounds, content),
            None if bounds.contains(self.at) && content.height > bounds.height + 0.5 => self.found = Some(k),
            _ => {}
        }
    }

    fn finish(&self) -> Outcome<()> {
        match (self.scroll, self.found) {
            (None, Some(k)) => Outcome::Chain(Box::new(Under { scroll: Some(k), ..Under::new(self.at, self.steps) })),
            _ => Outcome::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Panel(f32);

    impl Scrollable for Panel {
        fn snap_to(&mut self, _: iced::widget::scrollable::RelativeOffset<Option<f32>>) {}
        fn scroll_to(&mut self, _: AbsoluteOffset<Option<f32>>) {}
        fn scroll_by(&mut self, offset: AbsoluteOffset, _: Rectangle, _: Rectangle) {
            self.0 += offset.y;
        }
    }

    /// A page with a list in it and a list beside that one, walked until the operation is done.
    fn turn(at: Point, steps: f32) -> [f32; 3] {
        let area = |x: f32, width: f32, height: f32| Rectangle { x, y: 0.0, width, height };
        let mut panels = [Panel::default(), Panel::default(), Panel::default()];
        let mut next: Option<Box<dyn Operation>> = Some(Box::new(Under::new(at, steps)));
        while let Some(mut operation) = next.take() {
            let [page, left, right] = &mut panels;
            operation.scrollable(None, area(0.0, 300.0, 100.0), area(0.0, 300.0, 500.0), Vector::ZERO, page);
            operation.scrollable(None, area(0.0, 100.0, 80.0), area(0.0, 100.0, 400.0), Vector::ZERO, left);
            // (shows all it has: the wheel over it turns the page)
            operation.scrollable(None, area(100.0, 100.0, 80.0), area(100.0, 100.0, 60.0), Vector::ZERO, right);
            if let Outcome::Chain(then) = operation.finish() {
                next = Some(then);
            }
        }
        panels.map(|p| p.0)
    }

    #[test]
    fn the_wheel_scrolls_the_innermost_list_under_the_point() {
        assert_eq!(turn(Point::new(50.0, 40.0), -2.0), [0.0, 120.0, 0.0]);
        assert_eq!(turn(Point::new(150.0, 40.0), -1.0), [60.0, 0.0, 0.0]);
        assert_eq!(turn(Point::new(250.0, 40.0), 1.0), [-60.0, 0.0, 0.0]);
        assert_eq!(turn(Point::new(500.0, 40.0), 1.0), [0.0; 3]);
    }
}
