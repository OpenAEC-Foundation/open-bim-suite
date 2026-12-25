//! A field that opens into a list lying over the panel, as wide as the field: as the popover of
//! the shared interface, but the list takes the field's width and no more of the window's height
//! than there is room for under (or over) it. A press outside the list closes it.

use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::Tree;
use iced::advanced::{layout, mouse, overlay, Clipboard, Layout, Shell, Widget};
use iced::{Element, Event, Length, Point, Rectangle, Size, Vector};

/// `field`, and while `open` the `list` under it; `on_close` when a press falls outside the list.
pub(crate) fn dropdown<'a, M: Clone + 'a>(field: Element<'a, M>, list: Element<'a, M>, open: bool, on_close: M) -> Element<'a, M> {
    Element::new(Dropdown { field, list, open, on_close })
}

struct Dropdown<'a, M> {
    field: Element<'a, M>,
    list: Element<'a, M>,
    open: bool,
    on_close: M,
}

impl<M: Clone> Widget<M, iced::Theme, iced::Renderer> for Dropdown<'_, M> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.field), Tree::new(&self.list)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[self.field.as_widget(), self.list.as_widget()]);
    }

    fn size(&self) -> Size<Length> {
        self.field.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        self.field.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, M>, viewport: &Rectangle) {
        self.field.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport)
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        self.field.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn iced::advanced::widget::Operation) {
        self.field.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &iced::Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.field.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &iced::Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, M, iced::Theme, iced::Renderer>> {
        let mut children = tree.children.iter_mut();
        let field_tree = children.next().expect("dropdown field tree");
        let list_tree = children.next().expect("dropdown list tree");
        if !self.open {
            return self.field.as_widget_mut().overlay(field_tree, layout, renderer, viewport, translation);
        }
        Some(overlay::Element::new(Box::new(List { field: layout.bounds(), translation, list: &mut self.list, tree: list_tree, on_close: self.on_close.clone() })))
    }
}

struct List<'a, 'b, M> {
    field: Rectangle,
    translation: Vector,
    list: &'b mut Element<'a, M>,
    tree: &'b mut Tree,
    on_close: M,
}

impl<M: Clone> overlay::Overlay<M, iced::Theme, iced::Renderer> for List<'_, '_, M> {
    fn layout(&mut self, renderer: &iced::Renderer, bounds: Size) -> layout::Node {
        let at = self.field.position() + self.translation;
        let below = at.y + self.field.height + 2.0;
        // under the field when there is room, over it when there is more room there
        let room_below = (bounds.height - below - 8.0).max(0.0);
        let room_above = (at.y - 10.0).max(0.0);
        let room = room_below.max(room_above);
        let limits = layout::Limits::new(Size::new(self.field.width, 0.0), Size::new(self.field.width, room));
        let node = self.list.as_widget_mut().layout(self.tree, renderer, &limits);
        let height = node.size().height;
        let y = if height <= room_below || room_below >= room_above { below } else { (at.y - 2.0 - height).max(0.0) };
        node.move_to(Point::new(at.x, y))
    }

    fn draw(&self, renderer: &mut iced::Renderer, theme: &iced::Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor) {
        renderer.with_layer(layout.bounds(), |renderer| {
            self.list.as_widget().draw(self.tree, renderer, theme, style, layout, cursor, &layout.bounds());
        });
    }

    fn update(&mut self, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, M>) {
        if matches!(event, Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)) | Event::Touch(iced::touch::Event::FingerPressed { .. }))
            && cursor.position().is_some_and(|point| !layout.bounds().contains(point))
        {
            shell.publish(self.on_close.clone());
            shell.capture_event();
            return;
        }
        self.list.as_widget_mut().update(self.tree, event, layout, cursor, renderer, clipboard, shell, &layout.bounds());
        // nothing under the list takes a press or a turn of the wheel meant for it
        if cursor.position().is_some_and(|point| layout.bounds().contains(point)) && matches!(event, Event::Mouse(_) | Event::Touch(_)) {
            shell.capture_event();
        }
    }

    fn mouse_interaction(&self, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer) -> mouse::Interaction {
        self.list.as_widget().mouse_interaction(self.tree, layout, cursor, &layout.bounds(), renderer)
    }

    // a field in the list can be given the keys (a search, focused as the list opens)
    fn operate(&mut self, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn iced::advanced::widget::Operation) {
        self.list.as_widget_mut().operate(self.tree, layout, renderer, operation);
    }

    fn overlay<'c>(&'c mut self, layout: Layout<'c>, renderer: &iced::Renderer) -> Option<overlay::Element<'c, M, iced::Theme, iced::Renderer>> {
        self.list.as_widget_mut().overlay(self.tree, layout, renderer, &layout.bounds(), Vector::ZERO)
    }
}
