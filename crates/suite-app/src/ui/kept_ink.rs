//! What is written and drawn over a drawing (texts, dimensions, signs), kept from frame to frame
//! while the view is only moved or zoomed.
//!
//! A [`crate::kept_canvas::moved`] layer keeps the lines and faces of a drawing; this one keeps
//! what has letters in it. Letters are small pictures on the graphics card, one for each size they
//! are written in, so a layer that is scaled would have them all made anew at every step. While
//! it zooms its texts are shapes, which scale with the rest; once it stands still it is written in
//! letters again. Shapes take longer to make than letters, so both are kept side by side: turning
//! the wheel step by step, with a rest after each, makes the shapes only once.

use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::Widget;
use iced::time::{Duration, Instant};
use iced::widget::canvas::{Cache, Frame, Geometry};
use iced::{mouse, Element, Length, Rectangle, Renderer, Size, Theme, Transformation, Vector};
use std::cell::Cell;
use std::hash::Hasher;

/// A key of much that is written out, without keeping what is written.
#[derive(Default)]
pub struct KeyOf(std::collections::hash_map::DefaultHasher);

impl KeyOf {
    pub fn say(&mut self, what: std::fmt::Arguments<'_>) {
        let _ = std::fmt::Write::write_fmt(self, what);
    }

    pub fn bytes(&mut self, bytes: &[u8]) {
        self.0.write(bytes);
    }

    pub fn done(self) -> u64 {
        self.0.finish()
    }
}

impl std::fmt::Write for KeyOf {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.write(s.as_bytes());
        Ok(())
    }
}

/// What a [`kept`] layer shows.
pub trait Ink {
    /// The name of the layer in the frame log.
    fn name(&self) -> &'static str;
    /// Everything it follows from, but where it lies: its [`Ink::lie`].
    fn key(&self, size: Size) -> u64;
    /// Where it lies in a layer of `size`: the pixels of one unit of it, and the pixel of its
    /// origin.
    fn lie(&self, size: Size) -> [f32; 3];
    /// Draws it as it lies now, also a layer's size beyond the layer on every side.
    fn draw(&self, frame: &mut Frame, size: Size);
}

/// How far beyond the layer it is kept, in layers.
const MARGIN: f32 = 1.0;
/// How much larger or smaller than drawn its shapes may show.
const ZOOM: f32 = 4.0;
/// How long a view stands still before it is written in letters again: longer than the time
/// between two steps of a wheel that is turned, or each step would wait for a whole drawing.
const REST: Duration = Duration::from_millis(150);

/// What was drawn, and how it lay.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Drawn {
    key: u64,
    lie: [f32; 3],
    size: Size,
    /// Its texts are shapes.
    shapes: bool,
}

/// How what was `drawn` shows at `now`: its scale and shift, or `None` when it must be drawn
/// again. Letters are moved, never scaled.
fn shows(drawn: Drawn, key: u64, now: [f32; 3], size: Size) -> Option<(f32, Vector)> {
    let k = now[0] / drawn.lie[0];
    if drawn.key != key || drawn.size != size || !k.is_finite() || !(1.0 / ZOOM..=ZOOM).contains(&k) || (!drawn.shapes && !same_scale(drawn.lie, now)) {
        return None;
    }
    let shift = Vector::new(now[1] - k * drawn.lie[1], now[2] - k * drawn.lie[2]);
    // the part of it that shows, in the pixels it was drawn in
    let (left, top) = (-shift.x / k, -shift.y / k);
    let (right, bottom) = ((size.width - shift.x) / k, (size.height - shift.y) / k);
    let (mx, my) = (size.width * MARGIN, size.height * MARGIN);
    (left >= -mx && top >= -my && right <= size.width + mx && bottom <= size.height + my).then_some((k, shift))
}

fn same_scale(a: [f32; 3], b: [f32; 3]) -> bool {
    (a[0] / b[0] - 1.0).abs() <= 1e-4
}

/// One way it was drawn, as it is kept.
#[derive(Default)]
struct Slot {
    cache: Cache,
    drawn: Cell<Option<Drawn>>,
}

#[derive(Default)]
struct State {
    letters: Slot,
    shapes: Slot,
    /// The frame before showed the shapes.
    in_shapes: Cell<bool>,
    /// How it lay in the frame before, and when that last changed.
    last: Cell<Option<[f32; 3]>>,
    moved: Cell<Option<Instant>>,
}

/// A layer that shows `ink` and takes no part in what the pointer does.
pub fn kept<'a, M: 'a>(ink: impl Ink + 'a) -> Element<'a, M> {
    Element::new(Kept(ink))
}

struct Kept<I>(I);

impl<M, I: Ink> Widget<M, Theme, Renderer> for Kept<I> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
    }
    /// A view that moved gets one more frame once it stands still: there it is written in letters.
    #[allow(clippy::too_many_arguments)]
    fn update(&mut self, tree: &mut Tree, event: &iced::Event, layout: Layout<'_>, _cursor: mouse::Cursor, _renderer: &Renderer, _clipboard: &mut dyn iced::advanced::Clipboard, shell: &mut iced::advanced::Shell<'_, M>, _viewport: &Rectangle) {
        let iced::Event::Window(iced::window::Event::RedrawRequested(now)) = event else { return };
        let state = tree.state.downcast_ref::<State>();
        let after = REST + Duration::from_millis(20);
        if state.last.get().is_some_and(|last| last != self.0.lie(layout.bounds().size())) {
            shell.request_redraw_at(*now + after);
        } else if let Some(at) = state.moved.get().filter(|_| state.in_shapes.get()) {
            shell.request_redraw_at((at + after).max(*now));
        }
    }
    fn draw(&self, tree: &Tree, renderer: &mut Renderer, _theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, viewport: &Rectangle) {
        let _timed = crate::frame_log::canvas(self.0.name());
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else { return };
        let size = bounds.size();
        let state = tree.state.downcast_ref::<State>();
        let (key, lie) = (self.0.key(size), self.0.lie(size));
        if state.last.replace(Some(lie)).is_some_and(|last| last != lie) {
            state.moved.set(Some(Instant::now()));
        }
        let rests = state.moved.get().is_none_or(|at| at.elapsed() >= REST);
        // shapes only while it zooms: what is drawn first, or panned, is written in letters
        let shapes = !rests && state.letters.drawn.get().is_some_and(|d| d.size == size && !same_scale(d.lie, lie));
        state.in_shapes.set(shapes);
        let slot = if shapes { &state.shapes } else { &state.letters };
        let (k, shift) = slot.drawn.get().and_then(|drawn| shows(drawn, key, lie, size)).unwrap_or_else(|| {
            slot.cache.clear();
            slot.drawn.set(Some(Drawn { key, lie, size, shapes }));
            (1.0, Vector::ZERO)
        });
        let margin = Vector::new(size.width * MARGIN, size.height * MARGIN);
        let geometry: Geometry = slot.cache.draw(renderer, Size::new(size.width + 2.0 * margin.x, size.height + 2.0 * margin.y), |frame| {
            frame.translate(margin);
            crate::typeface::outlined(shapes, || self.0.draw(frame, size));
        });
        renderer.with_layer(clip, |renderer| {
            let place = Transformation::translate(bounds.x + shift.x - k * margin.x, bounds.y + shift.y - k * margin.y) * Transformation::scale(k);
            renderer.with_transformation(place, |renderer| renderer.draw_geometry(geometry));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_are_scaled_with_the_view_and_letters_only_moved() {
        let size = Size::new(800.0, 600.0);
        let lie = [10.0, 400.0, 300.0];
        let letters = Drawn { key: 1, lie, size, shapes: false };
        let shapes = Drawn { shapes: true, ..letters };
        // letters stay as they are, and move along
        assert_eq!(shows(letters, 1, lie, size), Some((1.0, Vector::ZERO)));
        assert_eq!(shows(letters, 1, [10.0, 460.0, 280.0], size), Some((1.0, Vector::new(60.0, -20.0))));
        // but are not scaled
        assert_eq!(shows(letters, 1, [11.0, 400.0, 300.0], size), None);
        // shapes are, about the middle here
        let (k, shift) = shows(shapes, 1, [12.0, 400.0, 300.0], size).unwrap();
        assert!((k - 1.2).abs() < 1e-6 && (shift.x + 80.0).abs() < 1e-3 && (shift.y + 60.0).abs() < 1e-3, "{k} {shift:?}");
        assert!(shows(shapes, 1, [38.0, 400.0, 300.0], size).is_some() && shows(shapes, 1, [4.0, 400.0, 300.0], size).is_some());
        // too far in or out, panned beyond what was drawn, or something else to show: again
        assert_eq!(shows(shapes, 1, [41.0, 400.0, 300.0], size), None);
        assert_eq!(shows(shapes, 1, [3.0, 400.0, 300.0], size), None);
        assert_eq!(shows(letters, 1, [10.0, 1201.0, 300.0], size), None);
        assert_eq!(shows(letters, 2, lie, size), None);
    }

    #[test]
    fn a_key_follows_what_is_said() {
        let of = |v: f64, b: &[u8]| {
            let mut key = KeyOf::default();
            key.say(format_args!("{v:?}"));
            key.bytes(b);
            key.done()
        };
        assert_eq!(of(1.0, b"a"), of(1.0, b"a"));
        assert_ne!(of(1.0, b"a"), of(1.5, b"a"));
        assert_ne!(of(1.0, b"a"), of(1.0, b"b"));
    }
}
