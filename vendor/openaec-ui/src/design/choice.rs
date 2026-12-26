//! A choice of a few words on one bar: the word chosen sits on a raised thumb that slides to the
//! next one chosen, so it is plain that one of them is on. More words than fit on one bar go on to a
//! bar under it. The tabs of a side panel and a choice among a few settings are both this bar.

use super::a11y::{self, Node, Role};
use super::widgets::with_tooltip;
use super::Look;
use crate::fonts;
use iced::advanced::layout;
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget};
use iced::widget::{button, column, container, row, text};
use iced::{mouse, window, Alignment, Background, Border, Color, Element, Event, Length, Rectangle, Renderer, Shadow, Size, Theme, Vector};

/// The room between the bar's edge and the thumb.
const INSET: f32 = 2.0;
/// How long the thumb takes to slide, in seconds.
const SLIDE: f32 = 0.18;
/// How much a bar says it matters: the functions of the panel stand out above its settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    /// A setting: a light thumb, 28 px high.
    Setting,
    /// The choice of what the panel does: the thumb in the accent colour, 1.2 times as high.
    Main,
}

impl Weight {
    fn height(self) -> f32 {
        match self {
            Weight::Setting => 28.0,
            Weight::Main => 34.0,
        }
    }
}

/// Bars of `choices`, at most `per_bar` on each, `chosen` on the thumb; a click on another word
/// chooses it. Each word takes the room its length asks, so short ones stay short. A choice with
/// a tip (`tips`, by place; empty for none) shows an ⓘ that tells what it does on hovering.
pub fn choice_bar<'a, T: Copy + PartialEq + 'a, M: Clone + 'a>(look: Look, weight: Weight, choices: &[(T, String)], tips: &[&'a str], per_bar: usize, chosen: T, on_choose: impl Fn(T) -> M + 'a) -> Element<'a, M> {
    let c = look.color;
    let per_bar = per_bar.max(1);
    let height = weight.height();
    let (thumb_fill, on_text) = match weight { Weight::Setting => (c.raised, c.text), Weight::Main => (c.accent, c.text_on_accent) };
    let mut bars = column![].spacing(4);
    for (b, bar) in choices.chunks(per_bar).enumerate() {
        let at = bar.iter().position(|(t, _)| *t == chosen);
        let tip = |k: usize| tips.get(b * per_bar + k).copied();
        // a word's share of the bar: its letters, the ⓘ and some room on either side
        let portions: Vec<u16> = bar.iter().enumerate().map(|(k, (_, label))| label.chars().count() as u16 + 4 + if tip(k).is_some() { 3 } else { 0 }).collect();
        let mut words = row![].height(height).padding([0.0, INSET]);
        for (k, (choice, label)) in bar.iter().enumerate() {
            let on = at == Some(k);
            let word = text(label.clone())
                .size(look.text.body)
                .font(if on { fonts::STRONG } else { fonts::BODY })
                .color(if on { on_text } else { c.text_secondary });
            let mut inside = row![word].spacing(4).align_y(Alignment::Center);
            if tip(k).is_some() {
                inside = inside.push(info(if on { on_text } else { c.text_secondary }));
            }
            let press = button(container(inside).center(Length::Fill))
                .padding([0, 2])
                .width(Length::FillPortion(portions[k]))
                .height(height)
                .style(|_, _| iced::widget::button::Style { background: None, ..Default::default() })
                .on_press(on_choose(*choice));
            let press = a11y::node(press, Node::new(Role::RadioButton, label.clone()).selected(on));
            words = words.push(match tip(k) {
                Some(tip) => with_tooltip(look, press, tip, None),
                None => press,
            });
        }
        let thumb = Thumb { portions, chosen: at, height, track: c.border_subtle, edge: c.border, thumb: thumb_fill };
        bars = bars.push(iced::widget::stack![Element::new(thumb), words].width(Length::Fill).height(height));
    }
    bars.into()
}

/// A small ⓘ in a ring, the sign that hovering tells more.
fn info<'a, M: 'a>(color: Color) -> Element<'a, M> {
    container(text("i").size(9).font(fonts::STRONG).color(color))
        .center(13)
        .style(move |_| container::Style { border: Border { color, width: 1.0, radius: 6.5.into() }, ..Default::default() })
        .into()
}

/// The bar and its thumb: the words are buttons laid over it, each as wide as its portion. No
/// thumb when the choice made is on another bar.
struct Thumb {
    portions: Vec<u16>,
    chosen: Option<usize>,
    height: f32,
    track: Color,
    edge: Color,
    thumb: Color,
}

impl Thumb {
    /// Where choice `k` lies along the bar and how wide it is, as parts of the bar.
    fn span(&self, k: usize) -> (f32, f32) {
        let total = self.portions.iter().map(|&p| f32::from(p)).sum::<f32>().max(1.0);
        let before = self.portions[..k.min(self.portions.len())].iter().map(|&p| f32::from(p)).sum::<f32>();
        (before / total, self.portions.get(k).map_or(0.0, |&p| f32::from(p)) / total)
    }
}

/// Where the thumb slides from, to which choice, and since when.
struct Slide {
    from: (f32, f32),
    to: Option<usize>,
    start: Option<iced::time::Instant>,
}

impl Slide {
    /// The thumb's place and width at `now`, as parts of the bar: easing out, fast and then slower.
    fn at(&self, thumb: &Thumb, now: iced::time::Instant) -> Option<(f32, f32)> {
        let (x, w) = thumb.span(self.to?);
        let Some(start) = self.start else { return Some((x, w)) };
        let t = (now.saturating_duration_since(start).as_secs_f32() / SLIDE).min(1.0);
        let e = 1.0 - (1.0 - t).powi(3);
        Some((self.from.0 + (x - self.from.0) * e, self.from.1 + (w - self.from.1) * e))
    }
}

impl<M> Widget<M, Theme, Renderer> for Thumb {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Slide>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Slide { from: self.span(self.chosen.unwrap_or(0)), to: self.chosen, start: None })
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(self.height))
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fixed(self.height), Size::ZERO))
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, _layout: Layout<'_>, _cursor: mouse::Cursor, _renderer: &Renderer, _clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, M>, _viewport: &Rectangle) {
        let Event::Window(window::Event::RedrawRequested(now)) = event else { return };
        let slide = tree.state.downcast_mut::<Slide>();
        if slide.to != self.chosen {
            match (slide.at(self, *now), self.chosen) {
                // another choice on this bar: from where the thumb is now, towards it
                (Some(here), Some(_)) => {
                    slide.from = here;
                    slide.start = Some(*now);
                }
                // come from another bar, or gone to one: there at once
                _ => slide.start = None,
            }
            slide.to = self.chosen;
        }
        match slide.start {
            Some(start) if now.saturating_duration_since(start).as_secs_f32() < SLIDE => shell.request_redraw(),
            _ => slide.start = None,
        }
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, _theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, _viewport: &Rectangle) {
        let bounds = layout.bounds();
        let slide = tree.state.downcast_ref::<Slide>();
        renderer.fill_quad(
            renderer::Quad { bounds, border: Border { color: self.edge, width: 1.0, radius: (bounds.height / 2.0).into() }, ..renderer::Quad::default() },
            Background::Color(self.track),
        );
        let Some((x, w)) = slide.at(self, iced::time::Instant::now()) else { return };
        let inner = bounds.width - 2.0 * INSET;
        let thumb = Rectangle { x: bounds.x + INSET + inner * x, y: bounds.y + INSET, width: inner * w, height: bounds.height - 2.0 * INSET };
        renderer.fill_quad(
            renderer::Quad {
                bounds: thumb,
                border: Border { color: self.edge, width: 1.0, radius: (thumb.height / 2.0).into() },
                shadow: Shadow { color: Color { a: 0.15, ..Color::BLACK }, offset: Vector::new(0.0, 1.0), blur_radius: 3.0 },
                ..renderer::Quad::default()
            },
            Background::Color(self.thumb),
        );
    }
}
