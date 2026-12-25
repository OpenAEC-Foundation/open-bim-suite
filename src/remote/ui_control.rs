//! The window driven as a person drives it: what controls it shows, by role and name (the
//! accessible names every control has), and a click on one, text typed into a field, a key
//! pressed. A click goes through the same widget a mouse click reaches, on a headless copy of the
//! window at its own size, so it sends the message that widget sends, or nothing when the
//! control does not answer: that is how a remote client knows a button works.
//!
//! The remote commands `ui_controls`, `ui_press`, `ui_select`, `ui_type` and `ui_key` come here
//! ([`crate::shell::Studio::ui_command`]).

use openaec_ui::design::a11y::{Collect, Found, Role};
use openaec_ui::iced::advanced::layout::{self, Layout};
use openaec_ui::iced::advanced::overlay;
use openaec_ui::iced::advanced::widget::{Operation, Tree};
use openaec_ui::iced::{self, Element, Rectangle, Size};
use serde_json::{json, Value};

/// Use the same font metrics for discovery, dropdown selection and clicks.
/// Re-registering fonts between passes shifts controls in long panels.
pub(crate) fn renderer() -> iced::Renderer {
    iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(openaec_ui::fonts::BODY, iced::Pixels(12.0)))
}

thread_local! {
    static KEPT: std::cell::RefCell<Option<iced::Renderer>> = const { std::cell::RefCell::new(None) };
}

/// The renderer that lays out the window for a remote command, kept for the next one: a new one
/// reads every font of the computer again before it can measure an icon.
pub(crate) struct Kept(Option<iced::Renderer>);

pub(crate) fn kept_renderer() -> Kept {
    Kept(Some(KEPT.take().unwrap_or_else(renderer)))
}

impl std::ops::Deref for Kept {
    type Target = iced::Renderer;
    fn deref(&self) -> &iced::Renderer {
        self.0.as_ref().expect("there until it is dropped")
    }
}

impl std::ops::DerefMut for Kept {
    fn deref_mut(&mut self) -> &mut iced::Renderer {
        self.0.as_mut().expect("there until it is dropped")
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        let _ = KEPT.try_with(|kept| kept.replace(self.0.take()));
    }
}

/// Runs `operation` over a view laid out at `size`, and over what lies on top of it: an open menu.
fn walk<M>(mut element: Element<'_, M>, size: Size, operation: &mut dyn Operation) {
    let mut tree = Tree::new(&element);
    let kept = kept_renderer();
    let renderer: &iced::Renderer = &kept;
    let limits = layout::Limits::new(Size::ZERO, size);
    let node = element.as_widget_mut().layout(&mut tree, renderer, &limits);
    element.as_widget_mut().operate(&mut tree, Layout::new(&node), renderer, operation);
    let screen = Rectangle::with_size(size);
    let above = element.as_widget_mut().overlay(&mut tree, Layout::new(&node), renderer, &screen, iced::Vector::ZERO);
    if let Some(mut above) = above.map(overlay::Nested::new) {
        let node = above.layout(renderer, size);
        above.operate(Layout::new(&node), renderer, operation);
    };
}

/// The texts a view laid out at `size` shows, each with its place, in reading order: what a
/// person reads and clicks on, also where the control under it has no name of its own.
pub fn texts<M>(element: Element<'_, M>, size: Size) -> Vec<(String, Rectangle)> {
    struct Texts(Vec<(String, Rectangle)>);
    impl Operation for Texts {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn text(&mut self, _: Option<&iced::widget::Id>, bounds: Rectangle, text: &str) {
            if !text.trim().is_empty() {
                self.0.push((text.trim().to_owned(), bounds));
            }
        }
    }
    let mut found = Texts(Vec::new());
    walk(element, size, &mut found);
    found.0
}

/// The text a command names, when no control has that name: the `nth` of those that read exactly so.
pub fn find_text(texts: &[(String, Rectangle)], name: &str, nth: usize) -> Option<Rectangle> {
    let name = name.trim().to_lowercase();
    texts.iter().filter(|(t, _)| t.to_lowercase() == name).nth(nth).map(|(_, b)| *b)
}

/// The controls of a view laid out at `size`, in reading order; those of an open menu last.
pub fn controls<M>(element: Element<'_, M>, size: Size) -> Vec<Found> {
    let mut collect = Collect::default();
    walk(element, size, &mut collect);
    // Keep controls without visible text addressable, including the small
    // toggles in repeated rows and pick lists with no selected value.
    let mut previous: Option<(Role, Rectangle)> = None;
    collect.nodes.retain(|f| {
        if f.node.name.is_empty() && f.menu.is_none() && previous.is_some_and(|(role, bounds)| role == f.node.role && bounds.contains(f.bounds.center())) {
            return false;
        }
        previous = Some((f.node.role, f.bounds));
        true
    });
    for (i, item) in collect.nodes.iter_mut().enumerate() {
        if item.node.name.trim().is_empty() && !item.node.role.is_container() && item.node.role != Role::Label {
            item.node.name = item.node.value.clone().filter(|s| !s.trim().is_empty() && item.menu.is_some())
                .unwrap_or_else(|| format!("{:?} #{}", item.node.role, i));
        }
    }
    collect.nodes
}

/// What a client is told of a control.
pub fn describe(k: usize, f: &Found) -> Value {
    let s = f.node.state;
    let mut v = json!({
        "index": k,
        "role": format!("{:?}", f.node.role),
        "name": f.node.name,
        "bounds": [f.bounds.x.round(), f.bounds.y.round(), f.bounds.width.round(), f.bounds.height.round()],
    });
    if let Some(value) = &f.node.value {
        v["value"] = json!(value);
    }
    if let Some(info) = f.menu {
        v["option_count"] = json!(info.len);
        v["selected_index"] = json!(info.selected);
    }
    if let Some(d) = &f.node.description {
        v["description"] = json!(d);
    }
    if s.disabled {
        v["disabled"] = json!(true);
    }
    if let Some(c) = s.checked {
        v["checked"] = json!(c);
    }
    if s.selected {
        v["selected"] = json!(true);
    }
    if let Some(e) = s.expanded {
        v["expanded"] = json!(e);
    }
    v
}

/// Whether a control is one a person can act on (not an area or a message).
pub fn is_control(f: &Found) -> bool {
    !f.node.role.is_container() && !matches!(f.node.role, Role::Label) && !f.node.name.trim().is_empty()
}

/// The control a command names: by `index` from `ui_controls`, or by `name` (exact, else the one
/// whose name holds it, in any case), with `role` and the `nth` of those that match (from 0).
pub fn find<'a>(found: &'a [Found], args: &Value) -> Result<(usize, &'a Found), String> {
    if let Some(i) = args.get("index").and_then(Value::as_u64) {
        let i = i as usize;
        let f = found.get(i).ok_or_else(|| format!("no control {i}; ui_controls lists {}", found.len()))?;
        // Never apply a stale index to a different button after the layout changes.
        if args["name"].as_str().is_some_and(|s| s.trim().to_lowercase() != f.node.name.trim().to_lowercase())
            || args["role"].as_str().is_some_and(|r| !r.eq_ignore_ascii_case(&format!("{:?}", f.node.role)))
        {
            return Err("control changed; refresh ui_controls".into());
        }
        return Ok((i, f));
    }
    let name = args.get("name").and_then(Value::as_str).ok_or("give the control's name or index")?.trim().to_lowercase();
    let role = args.get("role").and_then(Value::as_str).map(str::to_lowercase);
    let nth = args.get("nth").and_then(Value::as_u64).unwrap_or(0) as usize;
    let fits_role = |f: &Found| role.as_deref().is_none_or(|r| format!("{:?}", f.node.role).to_lowercase() == r);
    let candidates = |exact: bool| -> Vec<(usize, &'a Found)> {
        found
            .iter()
            .enumerate()
            .filter(|(_, f)| is_control(f) && fits_role(f))
            .filter(|(_, f)| {
                let n = f.node.name.trim().to_lowercase();
                if exact { n == name } else { n.contains(&name) }
            })
            .collect()
    };
    let exact = candidates(true);
    let list = if exact.is_empty() { candidates(false) } else { exact };
    if list.is_empty() {
        let near: Vec<String> = found.iter().filter(|f| is_control(f)).map(|f| f.node.name.clone()).filter(|n| n.to_lowercase().chars().take(3).any(|c| name.contains(c))).take(12).collect();
        return Err(format!("no control named '{name}'; some there are: {near:?}"));
    }
    list.get(nth).copied().ok_or_else(|| format!("{} controls are named '{name}', not {}", list.len(), nth + 1))
}

/// Whether another control drawn after control `k` lies where a click on it would land, and is no
/// part of it: a list goes on under the bar below it, out of view.
pub fn covered(found: &[Found], k: usize, f: &Found, size: Size) -> bool {
    let Some(at) = aim(f.bounds, size) else { return false };
    let part = |b: Rectangle| b.x >= f.bounds.x - 0.5 && b.y >= f.bounds.y - 0.5 && b.x + b.width <= f.bounds.x + f.bounds.width + 0.5 && b.y + b.height <= f.bounds.y + f.bounds.height + 0.5;
    found[k + 1..].iter().any(|g| is_control(g) && g.bounds.contains(at) && !part(g.bounds))
}

/// Where a click on a control lands: the middle of its part that is on screen.
pub fn aim(bounds: Rectangle, size: Size) -> Option<iced::Point> {
    let screen = Rectangle::new(iced::Point::ORIGIN, size);
    let seen = bounds.intersection(&screen)?;
    (seen.width >= 1.0 && seen.height >= 1.0).then(|| seen.center())
}
