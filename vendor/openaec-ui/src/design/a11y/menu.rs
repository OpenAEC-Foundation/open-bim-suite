//! Accessible menus. A widget operation can ask a single menu for its options
//! and queue a choice. The next update publishes it through the usual message
//! mapping, including any parent component's Element::map.
use super::{Accessible, Element, Node, Operation, Rectangle, Role};
use iced::{Length, Padding, Pixels};
use std::{borrow::Borrow, rc::Rc};

#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Info {
    pub len: usize,
    pub selected: Option<usize>,
    pub inspect: bool,
}

pub struct Options {
    pub labels: Vec<String>,
    pub choose: Option<usize>,
}

pub(super) type Handler<'a, M> = Box<dyn Fn(Rectangle, &mut dyn Operation) -> Option<M> + 'a>;

pub(crate) fn attach<'a, T, M, L>(
    content: impl Into<Element<'a, M>>,
    label: String,
    hint: Option<String>,
    options: L,
    selected: Option<T>,
    on_select: Rc<dyn Fn(T) -> M + 'a>,
) -> Element<'a, M>
where
    M: 'a,
    T: ToString + PartialEq + Clone + 'a,
    L: Borrow<[T]> + 'a,
{
    let mut node = Node::new(Role::ComboBox, label);
    if let Some(v) = &selected {
        node = node.value(v.to_string());
    } else if let Some(hint) = hint {
        // what an empty list says: it names the list where nothing else does
        node = node.value(hint);
    }
    let menu: Handler<'a, M> = Box::new(move |bounds, operation| {
        let items: &[T] = options.borrow();
        let mut info = Info {
            len: items.len(),
            selected: selected
                .as_ref()
                .and_then(|v| items.iter().position(|t| t == v)),
            inspect: false,
        };
        operation.custom(None, bounds, &mut info);
        if !info.inspect {
            return None;
        }
        let mut choices = Options {
            labels: items.iter().map(ToString::to_string).collect(),
            choose: None,
        };
        operation.custom(None, bounds, &mut choices);
        Some(on_select(items.get(choices.choose?)?.clone()))
    });
    Element::new(Accessible {
        node,
        content: content.into(),
        menu: Some(menu),
        pending: None,
    })
}

/// Unstyled pick lists use the same accessible selection operation as the
/// themed select. Both the widget and the operation share the option storage.
pub struct Pick<'a, T: ToString + PartialEq + Clone + 'a, M> {
    widget: iced::widget::PickList<'a, T, Rc<[T]>, T, M>,
    options: Rc<[T]>,
    selected: Option<T>,
    on_select: Rc<dyn Fn(T) -> M + 'a>,
    name: String,
    hint: Option<String>,
}

pub fn pick_list<'a, T: ToString + PartialEq + Clone + 'a, M: Clone + 'a>(
    options: impl Into<Vec<T>>,
    selected: Option<T>,
    on_select: impl Fn(T) -> M + 'a,
) -> Pick<'a, T, M> {
    let options: Rc<[T]> = options.into().into();
    let on_select: Rc<dyn Fn(T) -> M> = Rc::new(on_select);
    let send = on_select.clone();
    let widget = iced::widget::pick_list(options.clone(), selected.clone(), move |t| send(t));
    Pick {
        widget,
        options,
        selected,
        on_select,
        name: String::new(),
        hint: None,
    }
}

impl<'a, T: ToString + PartialEq + Clone + 'a, M: Clone + 'a> Pick<'a, T, M> {
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.widget = self.widget.width(width);
        self
    }
    pub fn text_size(mut self, size: impl Into<Pixels>) -> Self {
        self.widget = self.widget.text_size(size);
        self
    }
    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.widget = self.widget.padding(padding);
        self
    }
    pub fn placeholder(mut self, label: impl Into<String>) -> Self {
        let hint = label.into();
        self.widget = self.widget.placeholder(hint.clone());
        self.hint = Some(hint);
        self
    }
    pub fn label(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }
}

impl<'a, T: ToString + PartialEq + Clone + 'a, M: Clone + 'a> From<Pick<'a, T, M>>
    for Element<'a, M>
{
    fn from(pick: Pick<'a, T, M>) -> Self {
        attach(
            pick.widget,
            pick.name,
            pick.hint,
            pick.options,
            pick.selected,
            pick.on_select,
        )
    }
}
