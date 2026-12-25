//! Numbering: elements get a mark by a rule, in the order they stand in the building.
//!
//! A [`Rule`] says which elements it takes, in what order they are counted and what a mark is
//! made of. A model keeps its rules, so a numbering can be run again after a change.
//!
//! - **The order** goes by one axis after another. Elements whose place along an axis differs no
//!   more than its tolerance are on one row, and a row is ordered by the next axis: from top to
//!   bottom and in every row from left to right, as a drawing is read.
//! - **A mark** is its parts one after the other: fixed text, a value of the element (its class,
//!   its type, its level), and counters, each of which starts again for every class, type or
//!   level when it is asked to.
//!
//! - **Equal elements** can share one mark, as precast pieces do: those of one likeness (see
//!   [`crate::Model::alike`]) get the mark of the first of them, and count once.
//!
//! What the rule gives is only worked out here; whoever asked for it writes it down.

use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// An element as a numbering sees it, whatever file or model it comes from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Item {
    pub id: u64,
    /// Its IFC class, "IfcDoor".
    pub class: String,
    pub type_name: String,
    pub level: String,
    pub name: String,
    pub material: String,
    /// The mark of the group or assembly it is in, or that group's name.
    pub group: String,
    /// The mark it has now.
    pub mark: String,
    /// What it is alike to: equal pieces have the same. Empty: nothing is known to be equal to it.
    pub likeness: String,
    /// The corners of its box (metres).
    pub low: DVec3,
    pub high: DVec3,
}

/// A value of an element a mark can hold, and a counter can start again for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Field {
    #[default]
    Class,
    Type,
    Level,
    Name,
    Material,
    Group,
}

impl Field {
    pub const ALL: [Field; 6] = [Field::Class, Field::Type, Field::Level, Field::Name, Field::Material, Field::Group];

    /// Its name in Dutch and in English.
    pub fn names(self) -> (&'static str, &'static str) {
        match self {
            Field::Class => ("Klasse", "Class"),
            Field::Type => ("Type", "Type"),
            Field::Level => ("Niveau", "Level"),
            Field::Name => ("Naam", "Name"),
            Field::Material => ("Materiaal", "Material"),
            Field::Group => ("Groep", "Group"),
        }
    }

    /// What `item` has for it; a class without its prefix ("Door").
    pub fn of(self, item: &Item) -> &str {
        match self {
            Field::Class => item.class.strip_prefix("Ifc").unwrap_or(&item.class),
            Field::Type => &item.type_name,
            Field::Level => &item.level,
            Field::Name => &item.name,
            Field::Material => &item.material,
            Field::Group => &item.group,
        }
    }
}

/// How a counter is written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Digits {
    /// 1, 2, 3
    #[default]
    Number,
    /// A, B, ..., Z, AA
    Capitals,
    /// a, b, ..., z, aa
    Letters,
}

/// A piece of a mark.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Part {
    Text { text: String },
    /// A value of the element: whole, or its first `keep` characters.
    Value {
        field: Field,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        keep: Option<usize>,
    },
    Counter {
        #[serde(default = "one")]
        start: i64,
        #[serde(default = "one")]
        step: i64,
        /// At least this many digits, with zeros before them: 2 gives 01.
        #[serde(default = "one_digit")]
        width: usize,
        #[serde(default)]
        digits: Digits,
        /// Starts again for every other value of these; none: counts through.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        per: Vec<Field>,
    },
}

fn one() -> i64 {
    1
}

fn one_digit() -> usize {
    1
}

/// The order along one axis.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Along {
    /// 0, 1 or 2: x, y or z.
    pub axis: usize,
    /// From high to low.
    #[serde(default)]
    pub down: bool,
    /// What differs no more than this is on one row (metres).
    #[serde(default)]
    pub tolerance: f64,
}

/// The place of an element the order goes by.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Place {
    #[default]
    Middle,
    /// The low corner of its box, and the high one.
    Low,
    High,
}

/// What a mark is written to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Target {
    #[default]
    Mark,
    Name,
}

/// A numbering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub name: String,
    /// The classes it takes ("IfcDoor"); none: every class.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<String>,
    /// The first axis first; an axis that is not named does not count.
    #[serde(default = "usual_order")]
    pub order: Vec<Along>,
    #[serde(default)]
    pub place: Place,
    #[serde(default = "usual_parts")]
    pub parts: Vec<Part>,
    #[serde(default)]
    pub target: Target,
    /// Also takes the marks off what the rule does not take. Off unless it is asked for.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clear_others: bool,
    /// Equal elements get one mark.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub equal: bool,
}

/// From the lowest up, then from top to bottom and from left to right on a plan.
fn usual_order() -> Vec<Along> {
    vec![Along { axis: 2, down: false, tolerance: 1.0 }, Along { axis: 1, down: true, tolerance: 1.0 }, Along { axis: 0, down: false, tolerance: 0.0 }]
}

/// "Door-1".
fn usual_parts() -> Vec<Part> {
    vec![Part::Value { field: Field::Class, keep: None }, Part::Text { text: "-".into() }, Part::counter()]
}

impl Part {
    /// 1, 2, 3, again for every class.
    pub fn counter() -> Self {
        Part::Counter { start: 1, step: 1, width: 1, digits: Digits::Number, per: vec![Field::Class] }
    }
}

impl Default for Rule {
    fn default() -> Self {
        Self { name: String::new(), classes: Vec::new(), order: usual_order(), place: Place::Middle, parts: usual_parts(), target: Target::Mark, clear_others: false, equal: false }
    }
}

impl crate::Model {
    /// The numberings kept with the project, in the order they were made.
    pub fn numberings(&self) -> &[Rule] {
        &self.numberings
    }

    /// The name of a new one: the first "Numbering n" that is free.
    pub fn next_numbering_name(&self) -> String {
        (1..).map(|n| format!("Numbering {n}")).find(|name| self.numberings.iter().all(|r| r.name != *name)).unwrap_or_default()
    }

    /// Keeps `rule`, in the place of the one called `was` or of one with its own name; answers
    /// with its name.
    pub fn keep_numbering(&mut self, mut rule: Rule, was: Option<&str>) -> String {
        rule.name = rule.name.trim().to_string();
        if rule.name.is_empty() {
            rule.name = self.next_numbering_name();
        }
        let name = rule.name.clone();
        let at = self.numberings.iter().position(|r| Some(r.name.as_str()) == was);
        match at.or_else(|| self.numberings.iter().position(|r| r.name == name)) {
            Some(at) => {
                self.numberings[at] = rule;
                // renamed to the name of another: it is that one now
                let mut k = 0;
                self.numberings.retain(|r| { k += 1; r.name != name || k == at + 1 });
            }
            None => self.numberings.push(rule),
        }
        name
    }

    /// Takes the numbering `name` away; the marks it gave stay. Answers whether it was there.
    pub fn remove_numbering(&mut self, name: &str) -> bool {
        let before = self.numberings.len();
        self.numberings.retain(|r| r.name != name);
        self.numberings.len() < before
    }
}

/// Pieces whose sizes are this near each other (metres) are one piece: what is drawn a millimetre
/// longer than its neighbour comes out of the same mould.
const ALIKE: f64 = 0.005;

/// What makes an element the piece it is, wherever and whichever way round it stands.
struct Piece {
    /// What has to be the same: its class, its grade and its reinforcement, but for where along
    /// it the extra bars and stirrups lie.
    key: String,
    /// Those, each by what it is and where it runs from and to; seen from its start and its end.
    extras: [Vec<(String, f64, f64)>; 2],
    /// Half its size along itself, across and up.
    half: DVec3,
    /// The corners of its solids, recesses and all, seen along itself from the middle of it.
    points: Vec<DVec3>,
    faces: Vec<Side>,
}

/// A face of a [`Piece`]: its rings (the outer one and its holes), what stands square to it and
/// the box it lies in.
struct Side {
    rings: Vec<Vec<DVec3>>,
    normal: DVec3,
    low: DVec3,
    high: DVec3,
}

impl Side {
    /// `None` for a face without a surface.
    fn new(rings: Vec<Vec<DVec3>>) -> Option<Self> {
        let outer = rings.first()?;
        let normal = outer.iter().zip(outer.iter().cycle().skip(1)).map(|(a, b)| a.cross(*b)).sum::<DVec3>().try_normalize()?;
        let (low, high) = outer.iter().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(low, high), p| (low.min(*p), high.max(*p)));
        Some(Self { rings, normal, low, high })
    }

    /// Whether `p` lies on it.
    fn has(&self, p: DVec3) -> bool {
        if (self.low - p).max_element() > ALIKE || (p - self.high).max_element() > ALIKE || (p - self.rings[0][0]).dot(self.normal).abs() > ALIKE {
            return false;
        }
        let (u, v) = self.normal.any_orthonormal_pair();
        let mut within = false;
        for ring in &self.rings {
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let along = *b - *a;
                let t = ((p - *a).dot(along) / along.length_squared().max(1e-18)).clamp(0.0, 1.0);
                if p.distance(*a + along * t) <= ALIKE {
                    return true;
                }
                let ([ax, ay], [bx, by]) = ([(*a - p).dot(u), (*a - p).dot(v)], [(*b - p).dot(u), (*b - p).dot(v)]);
                within ^= (ay > 0.0) != (by > 0.0) && ax - ay * (bx - ax) / (by - ay) > 0.0;
            }
        }
        within
    }
}

/// `p` turned `quarters` quarters round about the middle.
fn quarters(p: DVec3, quarters: usize) -> DVec3 {
    match quarters % 4 {
        0 => p,
        1 => DVec3::new(-p.y, p.x, p.z),
        2 => DVec3::new(-p.x, -p.y, p.z),
        _ => DVec3::new(p.y, -p.x, p.z),
    }
}

impl Piece {
    /// Whether `p` lies on its surface.
    fn has(&self, p: DVec3) -> bool {
        self.faces.iter().any(|f| f.has(p))
    }

    /// Whether `other` is the same piece, whichever of the four ways round it is turned: every
    /// corner of the one lies on the surface of the other (not on a corner of it: a round recess
    /// has its corners elsewhere in every piece). A mirrored one is another.
    fn is(&self, other: &Self) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() <= ALIKE;
        self.key == other.key && (0..4).any(|turn| {
            let half = quarters(other.half, turn).abs();
            let extras = &other.extras[usize::from(turn == 2)];
            (self.half - half).abs().max_element() <= ALIKE / 2.0
                && self.extras[0].len() == extras.len()
                && self.extras[0].iter().zip(extras).all(|(a, b)| a.0 == b.0 && near(a.1, b.1) && near(a.2, b.2))
                && other.points.iter().all(|p| self.has(quarters(*p, turn)))
                && self.points.iter().all(|p| other.has(quarters(*p, 4 - turn)))
        })
    }
}

/// What of an element has to be the same for it to be the same piece, that is known before its
/// solids are made.
fn kind(e: &crate::Element) -> String {
    format!("{} {} {:?} {:?} {}", e.class(), e.grade.as_deref().unwrap_or("-"), e.reinforcement, e.nets, e.extras.len())
}

impl crate::Model {
    /// Which of the elements `ids` are the same piece: elements with the same word are, wherever
    /// and whichever way round they stand (see [`Piece`]). Left out are one without solids and one
    /// that is of no kind any of `of` is of: none of those can be equal to it.
    pub fn alike(&self, of: impl IntoIterator<Item = crate::ElementId>, ids: impl IntoIterator<Item = crate::ElementId>) -> std::collections::HashMap<crate::ElementId, String> {
        let kinds: HashSet<String> = of.into_iter().filter_map(|id| self.get(id)).map(kind).collect();
        let ids: Vec<crate::ElementId> = ids.into_iter().filter(|id| self.get(*id).is_some_and(|e| kinds.contains(&kind(e)))).collect();
        let mut found: Vec<(crate::ElementId, Piece)> = Vec::new();
        let mut said = std::collections::HashMap::new();
        for (id, piece) in self.pieces(&ids) {
            let same = found.iter().find(|(_, other)| other.is(&piece)).map(|(first, _)| *first);
            let first = match same {
                Some(first) => first,
                None => {
                    found.push((id, piece));
                    id
                }
            };
            said.insert(id, format!("as {}", first.0));
        }
        said
    }

    /// The pieces of `ids`, in their order; made on several threads where there are many (the
    /// browser has one).
    fn pieces(&self, ids: &[crate::ElementId]) -> Vec<(crate::ElementId, Piece)> {
        // (a core is left for the window and one for the rest of the computer)
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(2)).clamp(1, 16);
        if cfg!(target_arch = "wasm32") || ids.len() < 32 || threads < 2 {
            return ids.iter().filter_map(|id| Some((*id, self.piece(*id)?))).collect();
        }
        let next = std::sync::atomic::AtomicUsize::new(0);
        let mut made: Vec<(usize, Piece)> = std::thread::scope(|scope| {
            let work = || {
                let mut made = Vec::new();
                loop {
                    let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(id) = ids.get(k) else { return made };
                    made.extend(self.piece(*id).map(|piece| (k, piece)));
                }
            };
            let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
            workers.into_iter().flat_map(|w| w.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
        });
        made.sort_by_key(|(k, _)| *k);
        made.into_iter().map(|(k, piece)| (ids[k], piece)).collect()
    }

    fn piece(&self, id: crate::ElementId) -> Option<Piece> {
        use crate::element::{PlanarForm, Shape};
        use glam::DVec2;
        let e = self.get(id)?;
        let mut long = 0.0;
        let way = match e.shape_in_project(&self.grid) {
            Shape::Linear(l) => {
                long = l.start.distance(l.end);
                let flat = (l.end - l.start).truncate();
                if flat.length() > crate::LINEAR_TOLERANCE { flat } else { DVec2::from_angle(l.roll) }
            }
            Shape::System(s) => s.end - s.start,
            Shape::Planar(p) => match p.form {
                PlanarForm::Wall { start, end, .. } => end - start,
                // along its longest side
                PlanarForm::Slab { outline, .. } => outline.iter().zip(outline.iter().cycle().skip(1)).map(|(a, b)| *b - *a).max_by(|a, b| a.length().total_cmp(&b.length()))?,
                PlanarForm::Stair { .. } => DVec2::X,
            },
            _ => DVec2::X,
        }.try_normalize()?;
        let parts = self.evaluate(id).ok()?;
        let solids = || parts.iter().filter(|p| p.class != crate::reinforcement::BAR_CLASS);
        let seen = |part: &crate::model::Part, p: DVec3| {
            let p = p + self.grid.origin(part.tile);
            DVec3::new(p.truncate().dot(way), way.perp_dot(p.truncate()), p.z)
        };
        let mut points: Vec<DVec3> = solids().flat_map(|part| part.solid.positions.iter().map(move |p| seen(part, *p))).collect();
        if points.is_empty() {
            return None;
        }
        let (low, high) = points.iter().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(low, high), p| (low.min(*p), high.max(*p)));
        let middle = (low + high) / 2.0;
        points.iter_mut().for_each(|p| *p -= middle);
        // (a corner is there once for every face it is of)
        let fine = |p: &DVec3| (*p * 1e4).round().to_array().map(|v| v as i64);
        points.sort_by_key(fine);
        points.dedup_by_key(|p| fine(p));
        let faces = solids().flat_map(|part| part.solid.faces.iter().filter_map(move |f| {
            Side::new(f.rings.iter().map(|ring| ring.iter().map(|i| seen(part, part.solid.positions[*i as usize]) - middle).collect()).collect())
        })).collect();
        let said = |extras: Vec<crate::reinforcement::Extra>| -> Vec<(String, f64, f64)> {
            let mut own: Vec<(String, f64, f64)> = extras.iter().map(|x| {
                let mut value = serde_json::to_value(x).unwrap_or_default();
                let mut take = |key: &str| value.as_object_mut().and_then(|o| o.remove(key)).and_then(|v| v.as_f64()).unwrap_or(0.0);
                let (from, to) = (take("from"), take("to"));
                (value.to_string(), from, to)
            }).collect();
            own.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
            own
        };
        let round = e.extras.iter().map(|x| x.turned_end_for_end(long)).collect();
        Some(Piece {
            key: kind(e),
            extras: [said(e.extras.clone()), said(round)],
            half: (high - low) / 2.0,
            points,
            faces,
        })
    }
}

/// The mark an element would get.
#[derive(Debug, Clone, PartialEq)]
pub struct Numbered {
    pub id: u64,
    pub before: String,
    pub after: String,
}

/// `n` in letters: 1 is A, 26 Z, 27 AA. Below 1 there are none: it stays a number.
fn letters(mut n: i64) -> String {
    if n < 1 {
        return n.to_string();
    }
    let mut out = Vec::new();
    while n > 0 {
        n -= 1;
        out.push(b'A' + (n % 26) as u8);
        n /= 26;
    }
    out.iter().rev().map(|b| *b as char).collect()
}

fn written(n: i64, width: usize, digits: Digits) -> String {
    match digits {
        Digits::Number if n < 0 => format!("-{:0width$}", n.unsigned_abs()),
        Digits::Number => format!("{n:0width$}"),
        Digits::Capitals => letters(n),
        Digits::Letters => letters(n).to_lowercase(),
    }
}

impl Rule {
    /// Whether the rule takes `item`.
    pub fn takes(&self, item: &Item) -> bool {
        self.classes.is_empty() || self.classes.iter().any(|c| c.eq_ignore_ascii_case(&item.class))
    }

    /// What `item` has now where the rule writes.
    pub fn current<'a>(&self, item: &'a Item) -> &'a str {
        match self.target {
            Target::Mark => &item.mark,
            Target::Name => &item.name,
        }
    }

    fn at(&self, item: &Item, axis: usize) -> f64 {
        let v = match self.place {
            Place::Middle => (item.low + item.high) / 2.0,
            Place::Low => item.low,
            Place::High => item.high,
        };
        let v = v.to_array()[axis.min(2)];
        if v.is_finite() { v } else { 0.0 }
    }

    /// Orders `items` along the axes from the first of `along` on.
    fn arrange(&self, items: &mut [&Item], along: &[Along]) {
        let Some((first, rest)) = along.split_first() else {
            items.sort_by_key(|i| i.id);
            return;
        };
        let place = |i: &Item| if first.down { -self.at(i, first.axis) } else { self.at(i, first.axis) };
        items.sort_by(|a, b| place(a).total_cmp(&place(b)).then(a.id.cmp(&b.id)));
        // rows: what lies within the tolerance of the first of a row is on it
        let within = first.tolerance.max(0.0) + crate::LINEAR_TOLERANCE;
        let mut from = 0;
        while from < items.len() {
            let start = place(items[from]);
            let to = from + items[from..].iter().take_while(|i| place(i) - start <= within).count();
            self.arrange(&mut items[from..to], rest);
            from = to;
        }
    }

    /// The marks the rule gives, in the order it counts. What it does not take is left out,
    /// unless the rule clears the others: then those with a mark come last, without one.
    pub fn number(&self, items: &[Item]) -> Vec<Numbered> {
        let (mut taken, others): (Vec<&Item>, Vec<&Item>) = items.iter().partition(|i| self.takes(i));
        self.arrange(&mut taken, &self.order);
        let mut counts: HashMap<(usize, Vec<&str>), i64> = HashMap::new();
        // the marks given to equal elements, by what the parts of a mark read of them
        let mut given: HashMap<Vec<&str>, String> = HashMap::new();
        let reads: Vec<Field> = self.parts.iter().flat_map(|p| match p {
            Part::Value { field, .. } => vec![*field],
            Part::Counter { per, .. } => per.clone(),
            Part::Text { .. } => Vec::new(),
        }).collect();
        let mut out: Vec<Numbered> = taken
            .into_iter()
            .map(|item| {
                let alike = (self.equal && !item.likeness.is_empty()).then(|| std::iter::once(item.likeness.as_str()).chain(reads.iter().map(|f| f.of(item))).collect::<Vec<_>>());
                if let Some(after) = alike.as_ref().and_then(|a| given.get(a)) {
                    return Numbered { id: item.id, before: self.current(item).to_string(), after: after.clone() };
                }
                let mut after = String::new();
                for (k, part) in self.parts.iter().enumerate() {
                    match part {
                        Part::Text { text } => after += text,
                        Part::Value { field, keep } => after.extend(field.of(item).chars().take(keep.unwrap_or(usize::MAX))),
                        Part::Counter { start, step, width, digits, per } => {
                            let count = counts.entry((k, per.iter().map(|f| f.of(item)).collect())).or_insert(0);
                            let n = start.saturating_add(step.saturating_mul(*count));
                            *count += 1;
                            after += &written(n, (*width).min(12), *digits);
                        }
                    }
                }
                let after = after.trim().to_string();
                if let Some(alike) = alike {
                    given.insert(alike, after.clone());
                }
                Numbered { id: item.id, before: self.current(item).to_string(), after }
            })
            .collect();
        // (a name is not cleared: an element without one is not found again)
        if self.clear_others && self.target == Target::Mark {
            out.extend(others.into_iter().filter(|i| !i.mark.is_empty()).map(|i| Numbered { id: i.id, before: i.mark.clone(), after: String::new() }));
        }
        out
    }
}

/// The marks that more than one element would have once `numbered` is written, among all `items`;
/// where equal elements share a mark, those that elements that are not equal would have.
pub fn doubles(rule: &Rule, items: &[Item], numbered: &[Numbered]) -> Vec<String> {
    let new: HashMap<u64, &str> = numbered.iter().map(|n| (n.id, n.after.as_str())).collect();
    let given: HashSet<&str> = new.values().copied().filter(|m| !m.is_empty()).collect();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    let mut alike: HashSet<(&str, &str)> = HashSet::new();
    for item in items {
        let mark = new.get(&item.id).copied().unwrap_or(rule.current(item));
        let another = !rule.equal || item.likeness.is_empty() || alike.insert((mark, &item.likeness));
        if given.contains(mark) && another {
            *seen.entry(mark).or_default() += 1;
        }
    }
    let mut out: Vec<String> = seen.into_iter().filter(|(_, n)| *n > 1).map(|(m, _)| m.to_string()).collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: u64, class: &str, level: &str, at: [f64; 3]) -> Item {
        let at = DVec3::from_array(at);
        Item { id, class: class.into(), level: level.into(), low: at - DVec3::splat(0.1), high: at + DVec3::splat(0.1), ..Item::default() }
    }

    fn marks(numbered: &[Numbered]) -> Vec<(u64, &str)> {
        numbered.iter().map(|n| (n.id, n.after.as_str())).collect()
    }

    #[test]
    fn elements_are_counted_as_a_plan_is_read_and_again_for_every_class() {
        let items = [
            item(1, "IfcDoor", "", [5.0, 0.0, 1.0]),
            item(2, "IfcDoor", "", [0.0, 0.2, 1.0]),
            item(3, "IfcDoor", "", [9.0, 8.0, 1.0]),
            item(4, "IfcWindow", "", [1.0, 0.0, 1.0]),
            item(5, "IfcDoor", "", [0.0, 0.0, 4.0]),
        ];
        // the lower storey first; on it the row at the top, then the other from left to right,
        // though its doors stand 20 cm apart
        assert_eq!(marks(&Rule::default().number(&items)), [(3, "Door-1"), (2, "Door-2"), (4, "Window-1"), (1, "Door-3"), (5, "Door-4")]);
        let doors = Rule { classes: vec!["IfcDoor".into()], ..Rule::default() };
        assert_eq!(doors.number(&items).len(), 4);
        assert!(Rule { parts: Vec::new(), ..Rule::default() }.number(&items).iter().all(|n| n.after.is_empty()));
    }

    #[test]
    fn a_mark_is_made_of_values_and_counters_in_several_ways_of_writing() {
        let items: Vec<Item> = (0..28).map(|i| item(i, "IfcColumn", if i < 27 { "Begane grond" } else { "Verdieping" }, [i as f64, 0.0, 0.0])).collect();
        let counter = |digits, width, per| Part::Counter { start: 1, step: 1, width, digits, per };
        let rule = Rule {
            parts: vec![Part::Value { field: Field::Level, keep: Some(1) }, counter(Digits::Number, 3, vec![Field::Level]), Part::Text { text: ".".into() }, counter(Digits::Capitals, 1, Vec::new())],
            ..Rule::default()
        };
        let made = rule.number(&items);
        assert_eq!((made[0].after.as_str(), made[25].after.as_str(), made[26].after.as_str(), made[27].after.as_str()), ("B001.A", "B026.Z", "B027.AA", "V001.AB"));
        let tens = Rule { parts: vec![Part::Counter { start: 10, step: 10, width: 1, digits: Digits::Number, per: Vec::new() }], ..Rule::default() };
        assert_eq!(tens.number(&items)[2].after, "30");
    }

    #[test]
    fn equal_elements_share_one_mark() {
        let mut items: Vec<Item> = (0..5).map(|i| item(i, "IfcBeam", if i < 4 { "1" } else { "2" }, [i as f64, 0.0, 0.0])).collect();
        for (item, like) in items.iter_mut().zip(["a", "b", "a", "", "a"]) {
            item.likeness = like.into();
        }
        let counter = |per| Part::Counter { start: 1, step: 1, width: 1, digits: Digits::Number, per };
        let mut rule = Rule { parts: vec![Part::Text { text: "B".into() }, counter(Vec::new())], equal: true, ..Rule::default() };
        let made = rule.number(&items);
        assert_eq!(marks(&made), [(0, "B1"), (1, "B2"), (2, "B1"), (3, "B3"), (4, "B1")]);
        assert!(doubles(&rule, &items, &made).is_empty(), "they are meant to be the same");
        // counted again for every level: equal ones of another level have a mark of their own
        rule.parts[1] = counter(vec![Field::Level]);
        assert_eq!(rule.number(&items)[4].after, "B1");
        assert_eq!(doubles(&rule, &items, &rule.number(&items)), Vec::<String>::new());
        rule.equal = false;
        assert_eq!(marks(&rule.number(&items))[2], (2, "B3"));
    }

    #[test]
    fn pieces_are_alike_wherever_and_whichever_way_they_lie() {
        use crate::{Element, LinearDef, Model, ProfileDef, Shape, TileGrid};
        let grid = TileGrid::default();
        let mut model = Model::new(grid);
        let mut beam = |at: DVec3, degrees: f64, long: f64, grade: &str| {
            let way = glam::DVec2::from_angle(degrees.to_radians()).extend(0.0);
            let mut e = Element::in_project(&grid, "Beam", None, Shape::Linear(LinearDef { start: at, end: at + way * long, profile: ProfileDef::Rectangle { width: 0.4, height: 0.6 }, roll: 0.0, role: Default::default() }));
            e.grade = Some(grade.into());
            model.add(e).unwrap()
        };
        let one = beam(DVec3::ZERO, 0.0, 5.0, "C45/55");
        let turned = beam(DVec3::new(20.0, 3.0, 4.0), 37.0, 5.0, "C45/55");
        let back = beam(DVec3::new(-20.0, 3.0, 0.0), 180.0, 5.0, "C45/55");
        let longer = beam(DVec3::new(0.0, 9.0, 0.0), 0.0, 5.01, "C45/55");
        let weaker = beam(DVec3::new(0.0, 19.0, 0.0), 0.0, 5.0, "C30/37");
        let about = beam(DVec3::new(0.0, 29.0, 0.0), 0.0, 5.002, "C45/55");
        // more stirrups at one end: the same piece turned end for end, another with them in the middle
        let mut denser = |y: f64, degrees: f64, from: f64| {
            let id = beam(DVec3::new(50.0, y, 0.0), degrees, 5.0, "C45/55");
            (id, crate::reinforcement::Extra::Stirrups { from, to: from + 1.0, diameter: 0.008, spacing: 0.1, sort: None })
        };
        let (near, far, middle) = (denser(0.0, 0.0, 0.1), denser(9.0, 180.0, 3.9), denser(18.0, 0.0, 2.0));
        for (id, extra) in [near, far, middle] {
            let mut e = model.get(id).unwrap().clone();
            e.extras = vec![extra];
            model.replace(e).unwrap();
        }
        let (near, far, middle) = (near.0, far.0, middle.0);
        let all = [one, turned, back, longer, weaker, about, near, far, middle];
        let words = model.alike(all, all);
        let like = |id| words[&id].as_str();
        let of_one = model.alike([one], all);
        assert_eq!(of_one.len(), 5, "what is of another grade or has other bars is not looked at: {of_one:?}");
        assert!(of_one.iter().all(|(id, word)| words[id] == *word), "and the words are the same");
        // many are made side by side: in the same order, so with the same words
        let many: Vec<_> = all.iter().copied().cycle().take(90).collect();
        assert_eq!(model.alike(all, many), words);
        assert!([turned, back, about].iter().all(|id| like(*id) == like(one)), "{words:?}");
        assert!([longer, weaker, near, middle].iter().all(|id| like(*id) != like(one)), "{words:?}");
        assert!(like(near) == like(far) && like(near) != like(middle), "{words:?}");
    }

    #[test]
    fn what_a_rule_does_not_take_keeps_its_mark_unless_it_is_asked() {
        let mut items = [item(1, "IfcDoor", "", [0.0; 3]), item(2, "IfcWall", "", [0.0; 3])];
        items[1].mark = "Door-1".into();
        let mut rule = Rule { classes: vec!["IfcDoor".into()], ..Rule::default() };
        let made = rule.number(&items);
        assert_eq!(marks(&made), [(1, "Door-1")]);
        assert_eq!(doubles(&rule, &items, &made), ["Door-1"], "the wall has it already");
        rule.clear_others = true;
        let made = rule.number(&items);
        assert_eq!(marks(&made), [(1, "Door-1"), (2, "")]);
        assert!(doubles(&rule, &items, &made).is_empty());
    }

    #[test]
    fn a_model_keeps_one_numbering_of_a_name() {
        let mut model = crate::Model::default();
        let named = |n: &str| Rule { name: n.into(), ..Rule::default() };
        assert_eq!(model.keep_numbering(named(" "), None), "Numbering 1");
        model.keep_numbering(named("Doors"), None);
        assert_eq!(model.next_numbering_name(), "Numbering 2");
        // the first is called as the second: one is left, in its place
        model.keep_numbering(named("Doors"), Some("Numbering 1"));
        assert_eq!(model.numberings().iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Doors"]);
        assert!(model.remove_numbering("Doors") && !model.remove_numbering("Doors"));
    }

    #[test]
    fn a_rule_is_read_with_what_it_leaves_out_as_usual() {
        let rule: Rule = serde_json::from_str(r#"{"name": "Doors", "parts": [{"kind": "text", "text": "D"}, {"kind": "counter", "width": 2}]}"#).unwrap();
        assert_eq!(rule.number(&[item(1, "IfcDoor", "", [0.0; 3])])[0].after, "D01");
        assert_eq!(rule.order, Rule::default().order);
        assert_eq!(serde_json::from_value::<Rule>(serde_json::to_value(&rule).unwrap()).unwrap(), rule);
    }
}
