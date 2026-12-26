//! A text field that says when it is left: by a click elsewhere, by Tab, or by Escape. iced's own
//! field tells what is typed and when Enter is pressed, and nothing when the focus goes.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{overlay, renderer, Clipboard, Shell, Widget};
use iced::keyboard::{self, key::Named, Key};
use iced::widget::text_input::{self, TextInput};
use iced::{mouse, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};

type FieldState = text_input::State<<Renderer as iced::advanced::text::Renderer>::Paragraph>;

/// `field`, which sends `left` when a click elsewhere takes the focus, `dropped` when Escape does,
/// and `tab` for Tab in it (`true`: with Shift, back): who gets that moves the focus on. The key is
/// the field's then, and does not also edit the element selected.
pub fn leaving<'a, M: Clone + 'a>(field: TextInput<'a, M>, left: M, dropped: M, tab: fn(bool) -> M) -> Element<'a, M> {
    Element::new(Leaving { field, left, dropped, tab })
}

struct Leaving<'a, M> {
    field: TextInput<'a, M>,
    left: M,
    dropped: M,
    tab: fn(bool) -> M,
}

impl<M: Clone> Leaving<'_, M> {
    fn inner(&self) -> &dyn Widget<M, Theme, Renderer> {
        &self.field
    }
    fn inner_mut(&mut self) -> &mut dyn Widget<M, Theme, Renderer> {
        &mut self.field
    }
}

impl<M: Clone> Widget<M, Theme, Renderer> for Leaving<'_, M> {
    fn tag(&self) -> tree::Tag {
        self.inner().tag()
    }
    fn state(&self) -> tree::State {
        self.inner().state()
    }
    fn children(&self) -> Vec<Tree> {
        self.inner().children()
    }
    fn diff(&self, tree: &mut Tree) {
        self.inner().diff(tree);
    }
    fn size(&self) -> Size<Length> {
        self.inner().size()
    }
    fn size_hint(&self) -> Size<Length> {
        self.inner().size_hint()
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.inner_mut().layout(tree, renderer, limits)
    }
    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.inner_mut().operate(tree, layout, renderer, operation);
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let before = tree.state.downcast_ref::<FieldState>().is_focused();
        if let (true, Event::Keyboard(keyboard::Event::KeyPressed { key: Key::Named(Named::Tab), modifiers, .. })) = (before, event) {
            if !modifiers.command() && !modifiers.alt() {
                shell.publish((self.tab)(modifiers.shift()));
                return shell.capture_event();
            }
        }
        self.inner_mut().update(tree, event, layout, cursor, renderer, clipboard, shell, viewport);
        if before && !tree.state.downcast_ref::<FieldState>().is_focused() {
            let escape = matches!(event, Event::Keyboard(keyboard::Event::KeyPressed { key: Key::Named(Named::Escape), .. }));
            shell.publish(if escape { self.dropped.clone() } else { self.left.clone() });
        }
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        self.inner().mouse_interaction(tree, layout, cursor, viewport, renderer)
    }
    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.inner().draw(tree, renderer, theme, style, layout, cursor, viewport);
    }
    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.inner_mut().overlay(tree, layout, renderer, viewport, translation)
    }
}
