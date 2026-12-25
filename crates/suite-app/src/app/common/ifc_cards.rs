//! The Cards view of the IFC tab: the nodes of the file as cards in a node view (as a node
//! editor shows them), to read and walk through.
//!
//! A card holds a node's name and class at the top and its attributes and aspects as rows; a
//! row that links to another node ends in a dot, and a wire runs from that dot to the other
//! card, named after the IFC relation it stands for. The view opens at what is selected in the
//! model with its neighbours; a click on the dot of a row brings the card at its other end in,
//! so a large file is walked through and never laid out whole. Cards are moved by their top,
//! folded, pinned (a pinned card stays when the selection moves on) and closed; where they lie
//! is kept in the project file. The wheel zooms about the pointer, a drag on the empty view
//! moves it.

use crate::app::Message;
use crate::ifcx_cards::{Aspect, Card};
use crate::ifcx_structure::{Relation, Structure};
use crate::theme::Palette;
use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::{mouse, Color, Point, Rectangle, Size, Vector};
use openaec_ui::Language;
use serde::{Deserialize, Serialize};

/// The width of a card, the height of its top and of a row (board units: pixels at scale 1).
pub const WIDTH: f32 = 240.0;
pub const HEAD: f32 = 28.0;
pub const ROW: f32 = 18.0;
/// The gap between the columns of cards, and between cards in a column.
const GAP_X: f32 = 130.0;
const GAP_Y: f32 = 16.0;
/// Rows a card shows before it offers more, and rows that come with each offer.
pub const ROWS_SHOWN: usize = 14;
pub const ROWS_MORE: usize = 30;
/// Neighbours opened on each side of the picked node.
pub const NEIGHBOURS: usize = 6;
/// How near (board units) a pointer must be to the dot of a row, and the size of a button.
const DOT_NEAR: f32 = 8.0;
const BUTTON: f32 = 18.0;

/// A card as the project file keeps it: where it lies and how it is set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    /// The path of its node in the file.
    pub path: String,
    pub at: [f32; 2],
    #[serde(default, skip_serializing_if = "is_false")]
    pub folded: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub pinned: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// A card on the board.
#[derive(Debug, Clone, PartialEq)]
pub struct Open {
    pub path: String,
    /// Its place on the board (its upper left corner).
    pub at: [f32; 2],
    pub folded: bool,
    pub pinned: bool,
    /// Rows beyond the first it shows (asked for).
    pub more: usize,
    /// Its node and content, once the file it belongs to is read.
    pub card: Option<Card>,
}

impl Open {
    fn shown(&self) -> usize {
        self.card.as_ref().map_or(0, |c| c.rows.len().min(ROWS_SHOWN + self.more))
    }

    /// Whether rows are left out.
    fn left_out(&self) -> usize {
        self.card.as_ref().map_or(0, |c| c.rows.len() - self.shown())
    }

    /// Its height: the top alone while folded.
    pub fn height(&self) -> f32 {
        if self.folded {
            return HEAD;
        }
        HEAD + (self.shown() + usize::from(self.left_out() > 0)) as f32 * ROW + 6.0
    }

    fn rect(&self) -> [f32; 4] {
        [self.at[0], self.at[1], WIDTH, self.height()]
    }
}

/// What lies under a point of the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// The top of a card (a drag moves it, a click picks its node).
    Head(u32),
    Fold(u32),
    Pin(u32),
    Close(u32),
    /// The dot at the end of a row that links: the card at the other end comes in.
    Dot { from: u32, to: u32 },
    /// The line that says rows are left out.
    More(u32),
    /// A card's body.
    Body(u32),
}

/// What a card of the view asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum CardEvent {
    Move(u32, [f32; 2]),
    Fold(u32),
    Pin(u32),
    Close(u32),
    More(u32),
    /// Bring the card of `to` in, beside the card of `from`.
    Open { from: u32, to: u32 },
    /// Pick the node: its elements are selected in the model.
    Pick(u32),
}

/// The cards on the board.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Board {
    pub cards: Vec<Open>,
    /// How often the view was opened at a node: each time it shows all its cards again.
    shows: u32,
}

impl Board {
    fn at(&self, node: u32) -> Option<&Open> {
        self.cards.iter().find(|c| c.card.as_ref().is_some_and(|c| c.node == node))
    }

    fn at_mut(&mut self, node: u32) -> Option<&mut Open> {
        self.cards.iter_mut().find(|c| c.card.as_ref().is_some_and(|c| c.node == node))
    }

    /// Whether the card of `node` is on the board.
    pub fn has(&self, node: u32) -> bool {
        self.at(node).is_some()
    }

    /// The cards as the project file keeps them.
    pub fn saved(&self) -> Vec<Saved> {
        self.cards.iter().map(|c| Saved { path: c.path.clone(), at: c.at, folded: c.folded, pinned: c.pinned }).collect()
    }

    /// Takes the cards of a project file; they are read from the file by [`Board::bind`].
    pub fn adopt(&mut self, saved: &[Saved]) {
        self.cards = saved.iter().map(|s| Open { path: s.path.clone(), at: s.at, folded: s.folded, pinned: s.pinned, more: 0, card: None }).collect();
    }

    /// Reads the cards from the file shown: a card whose node the file has is filled, one whose
    /// node is gone stays out of the view (it is kept for a file that has it again).
    pub fn bind(&mut self, s: &Structure) {
        for open in &mut self.cards {
            open.card = s.index.get(&open.path).and_then(|&k| s.card(k));
        }
    }

    /// Opens the card of `node` where `at` says, when it is not on the board; says whether it was.
    fn open(&mut self, s: &Structure, node: u32, at: [f32; 2]) -> bool {
        if self.has(node) {
            return false;
        }
        let Some(card) = s.card(node) else { return false };
        // a card of the file's path that is waiting for its node is that card
        match self.cards.iter_mut().find(|c| c.card.is_none() && c.path == s.nodes[node as usize].path) {
            Some(waiting) => waiting.card = Some(card),
            None => self.cards.push(Open { path: s.nodes[node as usize].path.clone(), at, folded: false, pinned: false, more: 0, card: Some(card) }),
        }
        true
    }

    /// The view opened at `node`: the pinned cards stay, the others make room; the card of
    /// `node` in the middle with its neighbours, what arrives at it on the left and what it
    /// leaves for on the right.
    pub fn show_around(&mut self, s: &Structure, node: u32) {
        self.shows = self.shows.wrapping_add(1);
        self.cards.retain(|c| c.pinned);
        self.bind(s);
        let free_x = self.cards.iter().filter(|c| c.card.is_some()).map(|c| c.at[0] + WIDTH + GAP_X).fold(0.0f32, f32::max);
        let centre = [free_x, 0.0];
        self.open(s, node, centre);
        let (mut coming, mut going) = (Vec::new(), Vec::new());
        if let Some(card) = s.card(node) {
            for row in &card.rows {
                let Some(wire) = row.wire else { continue };
                let list = if wire.outgoing { &mut going } else { &mut coming };
                if !list.contains(&wire.other) && wire.other != node {
                    list.push(wire.other);
                }
            }
        }
        for (list, x) in [(coming, centre[0] - WIDTH - GAP_X), (going, centre[0] + WIDTH + GAP_X)] {
            let mut y = centre[1];
            for other in list.into_iter().take(NEIGHBOURS) {
                if self.open(s, other, [x, y]) {
                    y += self.at(other).map_or(HEAD, Open::height) + GAP_Y;
                }
            }
        }
    }

    /// Brings the card of `to` in beside the card of `from` (right of it for a link that leaves
    /// it, left of it for one that arrives), below what already stands in that column. Says
    /// whether a card came in.
    pub fn open_beside(&mut self, s: &Structure, from: u32, to: u32) -> bool {
        let Some(origin) = self.at(from) else { return false };
        let outgoing = s.links.iter().any(|l| l.from == from && l.to == Some(to));
        let x = if outgoing { origin.at[0] + WIDTH + GAP_X } else { origin.at[0] - WIDTH - GAP_X };
        let y = self.cards.iter().filter(|c| (c.at[0] - x).abs() < WIDTH / 2.0).map(|c| c.at[1] + c.height() + GAP_Y).fold(origin.at[1], f32::max);
        self.open(s, to, [x, y])
    }

    /// Applies what a card asked for; the node to pick, if any.
    pub fn apply(&mut self, s: &Structure, event: &CardEvent) -> Option<u32> {
        match *event {
            CardEvent::Move(node, at) => {
                if let Some(c) = self.at_mut(node) {
                    c.at = at;
                }
            }
            CardEvent::Fold(node) => {
                if let Some(c) = self.at_mut(node) {
                    c.folded = !c.folded;
                }
            }
            CardEvent::Pin(node) => {
                if let Some(c) = self.at_mut(node) {
                    c.pinned = !c.pinned;
                }
            }
            CardEvent::Close(node) => self.cards.retain(|c| c.card.as_ref().is_none_or(|c| c.node != node)),
            CardEvent::More(node) => {
                if let Some(c) = self.at_mut(node) {
                    c.more += ROWS_MORE;
                }
            }
            CardEvent::Open { from, to } => {
                self.open_beside(s, from, to);
            }
            CardEvent::Pick(node) => return Some(node),
        }
        None
    }

    /// Where the dot of row `row` of the card at `open` lies: on its right edge for a link that
    /// leaves, its left edge for one that arrives; a folded card has them at its top.
    fn dot(open: &Open, row: usize, outgoing: bool) -> [f32; 2] {
        let x = if outgoing { open.at[0] + WIDTH } else { open.at[0] };
        let y = if open.folded { open.at[1] + HEAD / 2.0 } else { open.at[1] + HEAD + (row as f32 + 0.5) * ROW };
        [x, y]
    }

    /// What lies under `p` (board units), the topmost card first (the last of the list).
    pub fn hit(&self, p: [f32; 2]) -> Option<Hit> {
        for open in self.cards.iter().rev() {
            let Some(card) = &open.card else { continue };
            let node = card.node;
            // the dots stand on the edges, a little outside the card
            if !open.folded {
                for (k, row) in card.rows.iter().take(open.shown()).enumerate() {
                    let Some(wire) = row.wire else { continue };
                    let d = Self::dot(open, k, wire.outgoing);
                    if (p[0] - d[0]).hypot(p[1] - d[1]) <= DOT_NEAR {
                        return Some(Hit::Dot { from: node, to: wire.other });
                    }
                }
            }
            let [x, y, w, h] = open.rect();
            if p[0] < x || p[0] > x + w || p[1] < y || p[1] > y + h {
                continue;
            }
            if p[1] < y + HEAD {
                let from_right = x + w - p[0];
                return Some(match (from_right / BUTTON) as u32 {
                    0 => Hit::Close(node),
                    1 => Hit::Pin(node),
                    2 => Hit::Fold(node),
                    _ => Hit::Head(node),
                });
            }
            if open.left_out() > 0 && p[1] >= y + HEAD + open.shown() as f32 * ROW && p[1] < y + HEAD + (open.shown() + 1) as f32 * ROW {
                return Some(Hit::More(node));
            }
            return Some(Hit::Body(node));
        }
        None
    }

    /// The wires to draw: from the dot of a row that leaves, to the top of the card it leaves
    /// for, with the relation; both cards on the board.
    pub fn wires(&self) -> Vec<([f32; 2], [f32; 2], Relation)> {
        let mut out = Vec::new();
        for open in &self.cards {
            let Some(card) = &open.card else { continue };
            for (k, row) in card.rows.iter().take(open.shown()).enumerate() {
                let Some(wire) = row.wire.filter(|w| w.outgoing) else { continue };
                let Some(target) = self.at(wire.other) else { continue };
                // it ends at the side of the other card that faces this one
                let to = if target.at[0] >= open.at[0] { [target.at[0], target.at[1] + HEAD / 2.0] } else { [target.at[0] + WIDTH, target.at[1] + HEAD / 2.0] };
                let from = if target.at[0] >= open.at[0] { Self::dot(open, k, true) } else { [open.at[0], Self::dot(open, k, true)[1]] };
                out.push((from, to, wire.relation));
            }
        }
        out
    }

    /// The width and height the cards cover (board units), or none while there are none.
    pub fn extent(&self) -> Option<[f32; 4]> {
        self.cards.iter().filter(|c| c.card.is_some()).map(|c| c.rect()).map(|[x, y, w, h]| [x, y, x + w, y + h]).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
    }
}

/// The name of a relation as a wire carries it.
pub fn wire_word(relation: Relation, l: Language) -> &'static str {
    match relation {
        Relation::Aggregates => l.text("bestaat uit", "aggregates"),
        Relation::Contains => l.text("bevat", "contains"),
        Relation::Voids => l.text("sparing in", "voids"),
        Relation::Fills => l.text("vult", "fills"),
        Relation::Groups => l.text("groepeert", "groups"),
        Relation::Part => l.text("onderdeel", "has part"),
        Relation::Type => l.text("is van type", "is typed by"),
        Relation::Material => l.text("heeft materiaal", "has material"),
        Relation::Inherits => l.text("erft van", "inherits"),
    }
}

/// The name of an aspect, for the rows' grouping.
fn aspect_word(aspect: Aspect, l: Language) -> &'static str {
    match aspect {
        Aspect::Properties => l.text("Eigenschappen", "Properties"),
        Aspect::Material => l.text("Materiaal", "Material"),
        Aspect::Type => l.text("Type", "Type"),
        Aspect::Geometry => l.text("Geometrie", "Geometry"),
        Aspect::Planning => l.text("Planning", "Planning"),
        Aspect::Costs => l.text("Kosten", "Costs"),
        Aspect::Other => l.text("Overig", "Other"),
        Aspect::Relation => l.text("Relaties", "Relations"),
    }
}

/// The view as its canvas draws it.
pub struct IfcCards<'a> {
    pub board: &'a Board,
    pub pick: Option<u32>,
    pub palette: Palette,
    pub language: Language,
}

/// How the view is looked at, and what a drag moves.
#[derive(Debug, Clone, Copy)]
pub struct CardsState {
    /// Where the view was put by hand; until then it shows all cards, and does so again when it
    /// is opened at another node (`Board::shows`).
    held: Option<(u32, Vector, f32)>,
    drag: Option<Drag>,
}

#[derive(Debug, Clone, Copy)]
enum Drag {
    /// The view, from where the pointer was.
    View(Point),
    /// A card by its top: the node, where the pointer holds it (board units, from the card's
    /// corner), and whether it moved.
    Card(u32, [f32; 2], bool),
}

impl Default for CardsState {
    fn default() -> Self {
        Self { held: None, drag: None }
    }
}

impl Board {
    /// How far the board is moved and enlarged on a view of this size, in which all its cards
    /// show: no larger than they are, and not so small that they cannot be read.
    fn fitted(&self, size: Size) -> (Vector, f32) {
        const EDGE: f32 = 24.0;
        let Some([x0, y0, x1, y1]) = self.extent() else { return (Vector::new(300.0, 40.0), 1.0) };
        let room = [(size.width - 2.0 * EDGE).max(1.0), (size.height - 2.0 * EDGE).max(1.0)];
        let scale = (room[0] / (x1 - x0)).min(room[1] / (y1 - y0)).clamp(0.5, 1.0);
        // in the middle from left to right, and from the top down
        (Vector::new(size.width / 2.0 - (x0 + x1) / 2.0 * scale, EDGE - y0 * scale), scale)
    }
}

impl CardsState {
    fn view(&self, board: &Board, size: Size) -> (Vector, f32) {
        match self.held {
            Some((shows, offset, scale)) if shows == board.shows => (offset, scale),
            _ => board.fitted(size),
        }
    }
}

/// The place on the board under a point of the view.
fn on_board((offset, scale): (Vector, f32), p: Point) -> [f32; 2] {
    [(p.x - offset.x) / scale, (p.y - offset.y) / scale]
}

impl canvas::Program<Message> for IfcCards<'_> {
    type State = CardsState;

    fn update(&self, state: &mut CardsState, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        match event {
            iced::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let at = cursor.position_in(bounds)?;
                let steps = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 50.0,
                };
                let (offset, was) = state.view(self.board, bounds.size());
                let scale = (was * 1.15f32.powf(steps)).clamp(0.15, 3.0);
                let k = scale / was;
                state.held = Some((self.board.shows, Vector::new(at.x - (at.x - offset.x) * k, at.y - (at.y - offset.y) * k), scale));
                Some(canvas::Action::request_redraw().and_capture())
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left | mouse::Button::Middle)) => {
                let at = cursor.position_in(bounds)?;
                // from here on it stays where it is: a card that moves does not move the view
                let view = state.view(self.board, bounds.size());
                state.held = Some((self.board.shows, view.0, view.1));
                let p = on_board(view, at);
                state.drag = Some(match self.board.hit(p) {
                    Some(Hit::Head(node)) => {
                        let corner = self.board.at(node).map_or([0.0; 2], |c| c.at);
                        Drag::Card(node, [p[0] - corner[0], p[1] - corner[1]], false)
                    }
                    Some(Hit::Fold(n)) => return Some(canvas::Action::publish(Message::IfcCards(CardEvent::Fold(n))).and_capture()),
                    Some(Hit::Pin(n)) => return Some(canvas::Action::publish(Message::IfcCards(CardEvent::Pin(n))).and_capture()),
                    Some(Hit::Close(n)) => return Some(canvas::Action::publish(Message::IfcCards(CardEvent::Close(n))).and_capture()),
                    Some(Hit::More(n)) => return Some(canvas::Action::publish(Message::IfcCards(CardEvent::More(n))).and_capture()),
                    Some(Hit::Dot { from, to }) => return Some(canvas::Action::publish(Message::IfcCards(CardEvent::Open { from, to })).and_capture()),
                    Some(Hit::Body(node)) => return Some(canvas::Action::publish(Message::IfcCards(CardEvent::Pick(node))).and_capture()),
                    None => Drag::View(at),
                });
                Some(canvas::Action::capture())
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let at = cursor.position_in(bounds)?;
                match state.drag? {
                    Drag::View(from) => {
                        let (offset, scale) = state.view(self.board, bounds.size());
                        state.held = Some((self.board.shows, offset + (at - from), scale));
                        state.drag = Some(Drag::View(at));
                        Some(canvas::Action::request_redraw().and_capture())
                    }
                    Drag::Card(node, held, _) => {
                        let p = on_board(state.view(self.board, bounds.size()), at);
                        state.drag = Some(Drag::Card(node, held, true));
                        Some(canvas::Action::publish(Message::IfcCards(CardEvent::Move(node, [p[0] - held[0], p[1] - held[1]]))).and_capture())
                    }
                }
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left | mouse::Button::Middle)) => {
                match state.drag.take()? {
                    Drag::Card(node, _, false) => Some(canvas::Action::publish(Message::IfcCards(CardEvent::Pick(node))).and_capture()),
                    _ => Some(canvas::Action::capture()),
                }
            }
            _ => None,
        }
    }

    fn draw(&self, state: &CardsState, renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("IfcCards");
        let mut frame = Frame::new(renderer, bounds.size());
        let (p, l) = (self.palette, self.language);
        let (offset, scale) = state.view(self.board, bounds.size());
        let screen = |q: [f32; 2]| Point::new(q[0] * scale + offset.x, q[1] * scale + offset.y);
        // the wires under the cards, each with the relation it stands for at its middle
        for (from, to, relation) in self.board.wires() {
            let (a, b) = (screen(from), screen(to));
            let mid = (a.x + b.x) / 2.0;
            let path = Path::new(|path| {
                path.move_to(a);
                path.bezier_curve_to(Point::new(mid, a.y), Point::new(mid, b.y), b);
            });
            frame.stroke(&path, Stroke::default().with_color(Color { a: 0.8, ..p.accent }).with_width(1.5));
            if scale >= 0.5 {
                frame.fill_text(canvas::Text { content: wire_word(relation, l).to_string(), position: Point::new(mid - 30.0 * scale, (a.y + b.y) / 2.0 - 12.0), size: (10.0 * scale.sqrt()).into(), color: p.text_muted, ..canvas::Text::default() });
            }
        }
        for open in &self.board.cards {
            let Some(card) = &open.card else { continue };
            let [x, y, w, h] = open.rect();
            let (top_left, size) = (screen([x, y]), Size::new(w * scale, h * scale));
            if top_left.x > bounds.width || top_left.y > bounds.height || top_left.x + size.width < 0.0 || top_left.y + size.height < 0.0 {
                continue;
            }
            let picked = self.pick == Some(card.node);
            frame.fill_rectangle(top_left, size, p.surface);
            frame.fill_rectangle(top_left, Size::new(size.width, HEAD * scale), p.docbar);
            frame.stroke(&Path::rectangle(top_left, size), Stroke::default().with_color(if picked { p.accent } else { p.border }).with_width(if picked { 2.0 } else { 1.0 }));
            let text = |frame: &mut Frame, content: String, at: [f32; 2], size: f32, color: Color| {
                frame.fill_text(canvas::Text { content, position: screen(at), size: (size * scale).into(), color, ..canvas::Text::default() });
            };
            let cut = |s: &str, n: usize| -> String { if s.chars().count() > n { s.chars().take(n - 1).chain(['…']).collect() } else { s.to_string() } };
            text(&mut frame, cut(&card.title, 24), [x + 8.0, y + 3.0], 12.0, p.text);
            if let Some(class) = &card.class {
                text(&mut frame, cut(class, 30), [x + 8.0, y + 15.0], 9.0, p.text_muted);
            }
            // the buttons at the top right: fold, pin, close
            let (fold, pin) = (if open.folded { "▸" } else { "▾" }, if open.pinned { "●" } else { "○" });
            for (k, glyph) in [(2.0, fold), (1.0, pin), (0.0, "✕")] {
                text(&mut frame, glyph.to_string(), [x + w - (k + 1.0) * BUTTON + 4.0, y + 6.0], 12.0, if open.pinned && k == 1.0 { p.accent } else { p.text_secondary });
            }
            if open.folded {
                continue;
            }
            let mut last = None;
            for (k, row) in card.rows.iter().take(open.shown()).enumerate() {
                let ry = y + HEAD + k as f32 * ROW;
                if last != Some(row.aspect) && scale >= 0.4 {
                    // the aspect a run of rows belongs to, faintly at the right
                    text(&mut frame, aspect_word(row.aspect, l).to_string(), [x + w - 78.0, ry + 3.0], 8.0, Color { a: 0.5, ..p.text_muted });
                }
                last = Some(row.aspect);
                text(&mut frame, cut(&row.key, 16), [x + 8.0, ry + 3.0], 10.5, p.text_secondary);
                text(&mut frame, cut(&row.value, 22), [x + 100.0, ry + 3.0], 10.5, p.text);
                if let Some(wire) = row.wire {
                    let d = screen(Board::dot(open, k, wire.outgoing));
                    let there = self.board.has(wire.other);
                    let r = (4.0 * scale.sqrt()).max(2.5);
                    if there {
                        frame.fill(&Path::circle(d, r), p.accent);
                    } else {
                        frame.stroke(&Path::circle(d, r), Stroke::default().with_color(p.accent).with_width(1.5));
                    }
                }
            }
            if open.left_out() > 0 {
                let ry = y + HEAD + open.shown() as f32 * ROW;
                text(&mut frame, format!("… {} {}", open.left_out(), l.text("meer", "more")), [x + 8.0, ry + 3.0], 10.5, p.accent);
            }
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &CardsState, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        match (state.drag, cursor.position_in(bounds)) {
            (Some(_), _) => mouse::Interaction::Grabbing,
            (None, Some(at)) => match self.board.hit(on_board(state.view(self.board, bounds.size()), at)) {
                Some(Hit::Head(_)) => mouse::Interaction::Grab,
                Some(_) => mouse::Interaction::Pointer,
                None => mouse::Interaction::default(),
            },
            _ => mouse::Interaction::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small() -> Structure {
        let ifc = "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4X3_ADD2'));\nENDSEC;\nDATA;\n\
            #1=IFCPROJECT('0aaaaaaaaaaaaaaaaaaaa1',$,'Project',$,$,$,$,$,$);\n\
            #2=IFCBUILDING('0aaaaaaaaaaaaaaaaaaaa2',$,'Building',$,$,$,$,$,$,$,$,$);\n\
            #3=IFCBUILDINGSTOREY('0aaaaaaaaaaaaaaaaaaaa3',$,'Ground floor',$,$,$,$,$,$,0.);\n\
            #4=IFCWALL('0aaaaaaaaaaaaaaaaaaaa4',$,'Wall A','outer',$,$,$,'W1',$);\n\
            #5=IFCWALLTYPE('0aaaaaaaaaaaaaaaaaaaa5',$,'Brick 100',$,$,$,$,$,$,.STANDARD.);\n\
            #6=IFCMATERIAL('Brick',$,$);\n\
            #10=IFCRELAGGREGATES('0aaaaaaaaaaaaaaaaaaa10',$,$,$,#1,(#2));\n\
            #11=IFCRELAGGREGATES('0aaaaaaaaaaaaaaaaaaa11',$,$,$,#2,(#3));\n\
            #12=IFCRELCONTAINEDINSPATIALSTRUCTURE('0aaaaaaaaaaaaaaaaaaa12',$,$,$,(#4),#3);\n\
            #13=IFCRELDEFINESBYTYPE('0aaaaaaaaaaaaaaaaaaa13',$,$,$,(#4),#5);\n\
            #14=IFCRELASSOCIATESMATERIAL('0aaaaaaaaaaaaaaaaaaa14',$,$,$,(#4),#6);\n\
            ENDSEC;\nEND-ISO-10303-21;\n";
        Structure::read_step("small.ifc", ifc.as_bytes()).expect("an IFC file")
    }

    #[test]
    fn the_view_opens_at_a_node_with_its_neighbours_and_a_click_on_a_dot_brings_the_next_card_in() {
        let s = small();
        let wall = s.index["#4"];
        let mut board = Board::default();
        board.show_around(&s, wall);
        // the wall, with what it arrives from (the storey) on its left and what it leaves for on its right
        let paths: Vec<&str> = board.cards.iter().map(|c| c.path.as_str()).collect();
        assert_eq!(paths.len(), 4, "{paths:?}");
        let x = |board: &Board, path: &str| board.cards.iter().find(|c| c.path == path).unwrap().at[0];
        assert!(x(&board, "#3") < x(&board, "#4") && x(&board, "#4") < x(&board, "#5") && x(&board, "#5") == x(&board, "#6"), "{paths:?}");
        // the storey's card is not wired to its building: the building is not on the board yet
        assert!(!board.has(s.index["#2"]));
        let wires = board.wires();
        assert_eq!(wires.iter().map(|w| w.2).filter(|r| *r == Relation::Type).count(), 1);
        // the dot of the storey's row to the building is a dot: a click on it brings the building in
        let storey = board.cards.iter().find(|c| c.path == "#3").unwrap().clone();
        let card = storey.card.as_ref().unwrap();
        let row = card.rows.iter().position(|r| r.wire.is_some_and(|w| w.other == s.index["#2"])).expect("its row to the building");
        let dot = Board::dot(&storey, row, card.rows[row].wire.unwrap().outgoing);
        let hit = board.hit(dot).expect("a dot");
        assert_eq!(hit, Hit::Dot { from: s.index["#3"], to: s.index["#2"] });
        let Hit::Dot { from, to } = hit else { unreachable!() };
        assert_eq!(board.apply(&s, &CardEvent::Open { from, to }), None);
        assert!(board.has(s.index["#2"]));
        assert!(x(&board, "#2") < x(&board, "#3"), "it arrives at the storey: on its left");
        // a second click does not open it twice
        board.apply(&s, &CardEvent::Open { from, to });
        assert_eq!(board.cards.len(), 5);
    }

    #[test]
    fn the_view_opens_with_all_its_cards_in_it_and_stays_where_it_is_put() {
        let s = small();
        let mut board = Board::default();
        board.show_around(&s, s.index["#4"]);
        assert!(board.cards.len() > 1);
        for size in [Size::new(900.0, 700.0), Size::new(1600.0, 900.0)] {
            let (offset, scale) = CardsState::default().view(&board, size);
            let [x0, y0, x1, _] = board.extent().unwrap();
            let at = |x: f32, y: f32| (x * scale + offset.x, y * scale + offset.y);
            assert!(at(x0, y0).0 >= 0.0 && at(x0, y0).1 >= 0.0 && at(x1, y0).0 <= size.width, "{:?} {:?}", at(x0, y0), at(x1, y0));
        }
        // put by hand it stays, until it is opened at another node
        let size = Size::new(900.0, 700.0);
        let held = CardsState { held: Some((board.shows, Vector::new(-50.0, 7.0), 2.0)), drag: None };
        assert_eq!(held.view(&board, size), (Vector::new(-50.0, 7.0), 2.0));
        board.show_around(&s, s.index["#3"]);
        assert_eq!(held.view(&board, size), board.fitted(size));
    }

    #[test]
    fn a_card_is_moved_folded_pinned_and_closed_and_a_pinned_one_stays_when_the_view_moves_on() {
        let s = small();
        let (wall, project) = (s.index["#4"], s.index["#1"]);
        let mut board = Board::default();
        board.show_around(&s, wall);
        let head = |board: &Board, path: &str| {
            let c = board.cards.iter().find(|c| c.path == path).unwrap();
            [c.at[0] + 10.0, c.at[1] + 5.0]
        };
        assert_eq!(board.hit(head(&board, "#4")), Some(Hit::Head(wall)));
        // the buttons at the right of the top
        let c = board.cards.iter().find(|c| c.path == "#4").unwrap().clone();
        assert_eq!(board.hit([c.at[0] + WIDTH - 5.0, c.at[1] + 5.0]), Some(Hit::Close(wall)));
        assert_eq!(board.hit([c.at[0] + WIDTH - BUTTON - 5.0, c.at[1] + 5.0]), Some(Hit::Pin(wall)));
        assert_eq!(board.hit([c.at[0] + WIDTH - 2.0 * BUTTON - 5.0, c.at[1] + 5.0]), Some(Hit::Fold(wall)));
        let tall = c.height();
        board.apply(&s, &CardEvent::Fold(wall));
        assert_eq!(board.cards.iter().find(|c| c.path == "#4").unwrap().height(), HEAD);
        assert!(tall > HEAD);
        board.apply(&s, &CardEvent::Move(wall, [500.0, 300.0]));
        assert_eq!(board.cards.iter().find(|c| c.path == "#4").unwrap().at, [500.0, 300.0]);
        board.apply(&s, &CardEvent::Pin(wall));
        // the view moves on to the project: the pinned wall stays where it was put, folded, the rest make room
        board.show_around(&s, project);
        let wall_card = board.cards.iter().find(|c| c.path == "#4").expect("the pinned card stays");
        assert_eq!((wall_card.at, wall_card.folded, wall_card.pinned), ([500.0, 300.0], true, true));
        assert!(board.has(project) && board.has(s.index["#2"]) && !board.has(s.index["#5"]));
        // kept in the project file and read back by path
        let saved = board.saved();
        let mut again = Board::default();
        again.adopt(&saved);
        again.bind(&s);
        assert_eq!(again.cards.iter().map(|c| (c.path.clone(), c.at, c.folded, c.pinned)).collect::<Vec<_>>(), board.cards.iter().map(|c| (c.path.clone(), c.at, c.folded, c.pinned)).collect::<Vec<_>>());
        assert!(again.cards.iter().all(|c| c.card.is_some()));
        board.apply(&s, &CardEvent::Close(wall));
        assert!(!board.has(wall));
    }

    #[test]
    fn a_card_with_many_rows_shows_a_few_and_offers_the_rest() {
        let mut board = Board::default();
        let rows: Vec<crate::ifcx_cards::Row> = (0..50).map(|k| crate::ifcx_cards::Row { aspect: Aspect::Properties, key: format!("k{k}"), value: String::new(), wire: None }).collect();
        board.cards.push(Open { path: "a".into(), at: [0.0, 0.0], folded: false, pinned: false, more: 0, card: Some(Card { node: 0, title: "a".into(), class: None, rows }) });
        let open = board.cards[0].clone();
        assert_eq!((open.shown(), open.left_out()), (ROWS_SHOWN, 50 - ROWS_SHOWN));
        let line = [10.0, open.at[1] + HEAD + ROWS_SHOWN as f32 * ROW + 2.0];
        assert_eq!(board.hit(line), Some(Hit::More(0)));
        let s = Structure::default();
        board.apply(&s, &CardEvent::More(0));
        assert_eq!(board.cards[0].shown(), ROWS_SHOWN + ROWS_MORE);
    }
    #[test]
    fn a_wire_is_named_after_its_relation_in_the_language_of_the_interface() {
        assert_eq!(Relation::ALL.map(|r| wire_word(r, Language::English)), ["aggregates", "contains", "voids", "fills", "groups", "has part", "is typed by", "has material", "inherits"]);
        assert_eq!(wire_word(Relation::Material, Language::Dutch), "heeft materiaal");
    }
}
