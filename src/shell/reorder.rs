//! Dragging the tabs and the groups of the ribbon into another order.
//!
//! The wrapper watches the pointer before its content does. A press that moves further than a few
//! pixels sideways drags the item it went down on: the button under it lets go, a line shows where
//! the item will land, and the release says so. A press that stays put is the content's own.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad, Renderer as _};
use iced::advanced::widget::operation::Operation;
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::{overlay, Clipboard, Shell, Widget};
use iced::{mouse, touch, Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};
use openaec_ui::iced;

/// How far the pointer moves sideways before it drags instead of pressing (layout units).
const SLOP: f32 = 8.0;

/// Which children of the content's row are its items: the first, and how many further the next is.
#[derive(Debug, Clone, Copy)]
pub struct Items {
    pub count: usize,
    pub first: usize,
    pub step: usize,
}

/// Wraps `content`, a row (in any containers) with `items` to drag. `moved` gets the item dragged
/// and the place it is put before (`count`: after the last).
pub fn reorder<'a, M: 'a>(content: impl Into<Element<'a, M>>, items: Items, accent: Color, moved: impl Fn(usize, usize) -> M + 'a) -> Element<'a, M> {
    Element::new(Reorder { content: content.into(), items, accent, moved: Box::new(moved) })
}

struct Reorder<'a, M> {
    content: Element<'a, M>,
    items: Items,
    accent: Color,
    moved: Box<dyn Fn(usize, usize) -> M + 'a>,
}

#[derive(Default)]
struct State {
    /// The item pressed and where; whether it is dragged by now, and where the pointer is.
    pressed: Option<(usize, Point)>,
    dragging: Option<Point>,
}

/// Where item `from` lands when it is let go at `x`: the place it is put before, or none when that
/// is where it is already.
pub fn slot(bounds: &[(f32, f32)], from: usize, x: f32) -> Option<usize> {
    let to = bounds.iter().filter(|(left, width)| left + width / 2.0 < x).count();
    (to != from && to != from + 1).then_some(to)
}

impl<M> Reorder<'_, M> {
    /// The bounds of the items: the row is the first node with more than one child.
    fn bounds(&self, layout: Layout<'_>) -> Vec<Rectangle> {
        let Items { count, first, step } = self.items;
        let mut node = layout;
        while node.children().len() == 1 {
            let Some(inner) = node.children().next() else { break };
            node = inner;
        }
        let children: Vec<Rectangle> = node.children().map(|c| c.bounds()).collect();
        if count < 2 || children.len() != first + (count - 1) * step + 1 {
            return Vec::new();
        }
        (0..count).map(|i| children[first + i * step]).collect()
    }
}

fn spans(bounds: &[Rectangle]) -> Vec<(f32, f32)> {
    bounds.iter().map(|b| (b.x, b.width)).collect()
}

impl<M> Widget<M, Theme, Renderer> for Reorder<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }
    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }
    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, M>, viewport: &Rectangle) {
        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                state.dragging = None;
                state.pressed = cursor.position_over(layout.bounds()).and_then(|p| Some((self.bounds(layout).iter().position(|b| b.contains(p))?, p)));
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some((_, from)) = state.pressed {
                    let begins = state.dragging.is_none() && (position.x - from.x).abs() > SLOP;
                    if begins {
                        // the button under the pointer lets go
                        let lost = Event::Touch(touch::Event::FingerLost { id: touch::Finger(0), position: *position });
                        self.content.as_widget_mut().update(&mut tree.children[0], &lost, layout, cursor, renderer, clipboard, shell, viewport);
                    }
                    let state = tree.state.downcast_mut::<State>();
                    if begins || state.dragging.is_some() {
                        state.dragging = Some(*position);
                        shell.request_redraw();
                        shell.capture_event();
                        return;
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let pressed = state.pressed.take();
                if let (Some((item, _)), Some(at)) = (pressed, state.dragging.take()) {
                    // let go well above or below the ribbon: nothing moves
                    let near = layout.bounds().expand(40.0).contains(at);
                    if let Some(to) = slot(&spans(&self.bounds(layout)), item, at.x).filter(|_| near) {
                        shell.publish((self.moved)(item, to));
                    }
                    shell.request_redraw();
                    shell.capture_event();
                    return;
                }
            }
            _ => {}
        }
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        if tree.state.downcast_ref::<State>().dragging.is_some() {
            return mouse::Interaction::Grabbing;
        }
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }
    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
        let state = tree.state.downcast_ref::<State>();
        let (Some((item, _)), Some(at)) = (state.pressed, state.dragging) else { return };
        let bounds = self.bounds(layout);
        let Some(held) = bounds.get(item).copied() else { return };
        renderer.with_layer(layout.bounds(), |renderer| {
            renderer.fill_quad(Quad { bounds: held, ..Quad::default() }, Color { a: 0.14, ..self.accent });
            if let Some(to) = slot(&spans(&bounds), item, at.x) {
                let x = bounds.get(to).map_or_else(|| bounds.last().map_or(0.0, |b| b.x + b.width), |b| b.x);
                renderer.fill_quad(Quad { bounds: Rectangle { x: x - 1.5, width: 3.0, ..held }, ..Quad::default() }, self.accent);
            }
        });
    }
    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}
