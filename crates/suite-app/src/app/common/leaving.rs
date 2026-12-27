//! A text field that says when it is left: by a click elsewhere, by Tab, or by Escape. iced's own
//! field tells what is typed and when Enter is pressed, and nothing when the focus goes. And which
//! messages come while one types, without the field being left.

use crate::app::Message;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{operation::Focusable, tree, Id, Operation, Tree};
use iced::advanced::{overlay, renderer, Clipboard, Shell, Widget};
use iced::keyboard::{self, key::Named, Key};
use iced::{mouse, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};

/// Whether `message` comes from doing something else than typing on in a field whose value waits.
/// The view turned or the cursor moved over it, the time and what a task gives back are not: they
/// come while one types. (The messages of the field itself are for who holds it to tell.)
pub fn leaves_a_field(message: &Message) -> bool {
    use crate::viewport::Navigate as N;
    use Message as M;
    match message {
        M::Navigate(n) => matches!(n, N::Pick { .. } | N::Box { .. } | N::Context { .. } | N::Cursor3d { .. } | N::Pivot { .. }),
        M::Escape | M::TitleTyped(_) | M::Pressed(_) | M::Modifiers(_) | M::Tick | M::WalkStop | M::NavigateSheet { .. } => false,
        M::Loaded(_) | M::Saved(_) | M::SheetsExported(_) | M::Exported(_) | M::BuildFilmDone(_) | M::BlenderRendered(_) | M::Shot(_) | M::RemoteShot(_) | M::TakeShot | M::LookAtFiles => false,
        M::Schedules(..) | M::Drawings(..) | M::CutAhead(..) | M::CutFaces(..) | M::MeasureEdges(_) | M::StructuralGrid(_) | M::ScheduleScroll(_) | M::IfcScroll(..) => false,
        M::Gis(_) | M::Docs(_) | M::Fm(_) | M::Online(_) => false,
        _ => true,
    }
}

/// `field` (a text field, or what holds one), which sends `left` when a click elsewhere takes the
/// focus, `dropped` when Escape does, and `tab` for Tab in it (`true`: with Shift, back): who gets
/// that moves the focus on. The key is the field's then, and does not also edit the element
/// selected.
pub fn leaving<'a, M: Clone + 'a>(field: impl Into<Element<'a, M>>, left: M, dropped: M, tab: fn(bool) -> M) -> Element<'a, M> {
    Element::new(Leaving { field: field.into(), left, dropped, tab })
}

struct Leaving<'a, M> {
    field: Element<'a, M>,
    left: M,
    dropped: M,
    tab: fn(bool) -> M,
}

/// Whether what it goes through has the focus.
struct Focus(bool);

impl Operation for Focus {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }
    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        self.0 |= state.is_focused();
    }
}

impl<M> Leaving<'_, M> {
    fn focused(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer) -> bool {
        let mut focus = Focus(false);
        self.field.as_widget_mut().operate(tree, layout, renderer, &mut focus);
        focus.0
    }
}

impl<M: Clone> Widget<M, Theme, Renderer> for Leaving<'_, M> {
    fn tag(&self) -> tree::Tag {
        self.field.as_widget().tag()
    }
    fn state(&self) -> tree::State {
        self.field.as_widget().state()
    }
    fn children(&self) -> Vec<Tree> {
        self.field.as_widget().children()
    }
    fn diff(&self, tree: &mut Tree) {
        self.field.as_widget().diff(tree);
    }
    fn size(&self) -> Size<Length> {
        self.field.as_widget().size()
    }
    fn size_hint(&self) -> Size<Length> {
        self.field.as_widget().size_hint()
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.field.as_widget_mut().layout(tree, renderer, limits)
    }
    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.field.as_widget_mut().operate(tree, layout, renderer, operation);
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
        // (nothing else takes the focus away; the cursor moving is not looked at)
        let takes_focus = matches!(event, Event::Keyboard(keyboard::Event::KeyPressed { .. }) | Event::Mouse(mouse::Event::ButtonPressed(_)) | Event::Touch(_));
        let before = takes_focus && self.focused(tree, layout, renderer);
        if let (true, Event::Keyboard(keyboard::Event::KeyPressed { key: Key::Named(Named::Tab), modifiers, .. })) = (before, event) {
            if !modifiers.command() && !modifiers.alt() {
                shell.publish((self.tab)(modifiers.shift()));
                return shell.capture_event();
            }
        }
        self.field.as_widget_mut().update(tree, event, layout, cursor, renderer, clipboard, shell, viewport);
        if before && !self.focused(tree, layout, renderer) {
            let escape = matches!(event, Event::Keyboard(keyboard::Event::KeyPressed { key: Key::Named(Named::Escape), .. }));
            shell.publish(if escape { self.dropped.clone() } else { self.left.clone() });
        }
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        self.field.as_widget().mouse_interaction(tree, layout, cursor, viewport, renderer)
    }
    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.field.as_widget().draw(tree, renderer, theme, style, layout, cursor, viewport);
    }
    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.field.as_widget_mut().overlay(tree, layout, renderer, viewport, translation)
    }
}
