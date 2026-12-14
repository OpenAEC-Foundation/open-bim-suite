//! Plain buttons with custom content and styling. Collect reads their first
//! text fragment during traversal. Icon-only controls can set a label instead.
use super::{node, Element, Length, Node, Role, Theme};
use iced::widget::button::{Button, Status, Style};
use iced::Padding;

pub struct Action<'a, M> {
    inner: Button<'a, M>,
    info: Node,
}

pub fn button<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Action<'a, M> {
    Action {
        inner: Button::new(content),
        info: Node::new(Role::Button, "").disabled(true),
    }
}

impl<'a, M: 'a> Action<'a, M> {
    pub fn label(mut self, name: impl Into<String>) -> Self {
        self.info.name = name.into();
        self
    }
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.inner = self.inner.width(width);
        self
    }
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.inner = self.inner.height(height);
        self
    }
    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.inner = self.inner.padding(padding);
        self
    }
    pub fn style(mut self, style: impl Fn(&Theme, Status) -> Style + 'a) -> Self {
        self.inner = self.inner.style(style);
        self
    }
    pub fn on_press(self, message: M) -> Self {
        self.on_press_maybe(Some(message))
    }
    pub fn on_press_maybe(mut self, message: Option<M>) -> Self {
        self.info.state.disabled = message.is_none();
        self.inner = self.inner.on_press_maybe(message);
        self
    }
}

impl<'a, M: Clone + 'a> From<Action<'a, M>> for Element<'a, M> {
    fn from(action: Action<'a, M>) -> Self {
        node(action.inner, action.info)
    }
}
