//! What a structural plan says by itself: the labels of its beams and columns and the numbers of
//! its piles, made again from the model after every change (see `App::tag_plans`).
//!
//! - **A beam**: its profile, its strength class and the top of the beam to the plan's level in
//!   millimetres (`HEA 200 S355 b.k. +2800`), along the beam, over its line. A sloping one the
//!   top at each of its ends, in the order it is read (`b.k. +2800 / +4300`).
//! - **A column**: its profile and its strength class, beside it.
//! - **A pile**: a registered member with an issued project-wide number. Legacy columns below
//!   their level receive numbers in row order the first time they are read.
//!
//! The pile schedule is a schedule of the project beside those a file brings: per pile its level,
//! number, place, profile, strength class, cut-off level, tip and length. It follows the model.

use crate::document::{Align, Note, NOTE_HEIGHT};
use bim_core::{ElementId, LinearDef, Model, Shape};
use crate::transform::TransformExt;
use glam::{DVec2, DVec3};
use suite_app::app::kinds::modeller::base::{PlankBox, Shown};

/// Piles as near in y as this (metres) stand in one row.
const ROW: f64 = 0.05;

/// A pile of a level: where it stands, the height of its head and its tip (metres, project
/// coordinates), and what it is made of.
#[derive(Debug, Clone, PartialEq)]
pub struct Pile {
    pub id: ElementId,
    pub number: u64,
    pub at: DVec2,
    pub head: f64,
    pub tip: f64,
    /// Its length along its axis (metres): more than from head to tip where it is driven at a rake.
    pub length: f64,
    pub profile: String,
    pub grade: Option<String>,
}

/// The lowest of the heights of the levels; nothing lies below it where there are none.
pub(crate) fn lowest(levels: impl Iterator<Item = f64>) -> f64 {
    levels.reduce(f64::min).unwrap_or(f64::NEG_INFINITY)
}

/// How far a profile reaches to its sides and up from its axis (metres); none for a profile the
/// kernel refuses.
fn reach(l: &LinearDef) -> (f64, f64) {
    l.profile.profile().map_or((0.0, 0.0), |p| p.outer().iter().fold((0.0, 0.0), |(x, y): (f64, f64), q| (x.max(q.x.abs()), y.max(q.y))))
}

/// How far the profile of `l`, as it lies (its roll and its slope with it), reaches from its axis
/// towards `way`, a unit direction (metres); none for a member the kernel refuses.
fn reach_towards(l: &LinearDef, way: DVec3) -> Option<f64> {
    let (axes, _) = bim_core::element::linear_axes(l).ok()?;
    Some(l.profile.profile().ok()?.support(DVec2::new(axes.x.dot(way), axes.y.dot(way))))
}

/// Whether a drawing names `e`, which runs along `l`, along its line: a beam, and a member that
/// slopes no steeper than 45 degrees (a rafter, a beam laid to a fall). What is steeper stands
/// more than it lies.
pub(crate) fn named_along(e: &bim_core::Element, l: &LinearDef) -> bool {
    let run = l.end - l.start;
    match e.linear_kind() {
        Some(bim_core::LinearKind::Beam) => true,
        Some(bim_core::LinearKind::Member) => run.truncate().length() > 1e-6 && run.z.abs() <= run.truncate().length() + 1e-9,
        _ => false,
    }
}

/// Where the head of a pile or a column is: its higher end.
fn head_of(l: &LinearDef) -> DVec3 {
    if l.end.z > l.start.z { l.end } else { l.start }
}

/// The top of steel of `e`: the highest its profile reaches at its higher end, in metres against
/// the project zero (its coordinates in its tile, whose origin lies at height zero). The profile
/// is the drawn one: what a connection cuts off or adds is left out. None for what is no steel
/// member: a steel member has a profile of the steel table, or a steel strength class.
pub fn top_of_steel(e: &bim_core::Element) -> Option<f64> {
    let Shape::Linear(l) = &e.shape else { return None };
    if !e.linear_kind()?.is_member() {
        return None;
    }
    let of_table = matches!(&l.profile, bim_core::ProfileDef::Catalogue { designation, .. } if bim_library::profile::steel(designation).is_some());
    // (S235, S355J2: a letter and a number, where concrete has C and timber C, D or GL)
    let of_grade = e.grade.as_deref().is_some_and(|g| g.strip_prefix('S').is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit())));
    if !of_table && !of_grade {
        return None;
    }
    Some(l.start.z.max(l.end.z) + reach_towards(l, DVec3::Z)?)
}

/// The linear elements of `level` (those on no level with them), in project coordinates.
fn members<'a>(model: &'a Model, level: &'a str) -> impl Iterator<Item = (&'a bim_core::Element, LinearDef)> + 'a {
    model.iter().filter(move |e| matches!(e.shape, Shape::Linear(_)) && e.level.as_deref().is_none_or(|l| l == level)).filter_map(|e| match e.shape_in_project(&model.grid) {
        Shape::Linear(l) => Some((e, l)),
        _ => None,
    })
}

/// A column under its level shorter than this (metres) is a post under a floor or a beam, not a
/// pile, unless it was made one.
const SHORTEST_PILE: f64 = 2.0;

/// Whether a column along `l` under its level at `elevation` is taken for a pile without being made
/// one: its head is not above that level, it is no short post, and it goes into the ground, below
/// `ground`, the lowest level there is. A column hung under a storey ends on the storey below it.
fn stands_as_pile(l: &LinearDef, elevation: f64, ground: f64) -> bool {
    l.start.z.max(l.end.z) <= elevation + 1e-6 && (l.end.z - l.start.z).abs() >= SHORTEST_PILE && l.start.z.min(l.end.z) < ground - 1e-6
}

/// The piles of `level`, which lies at `elevation`: its columns whose head is not above it and
/// whose tip is below `ground`, the lowest level of the project,
/// numbered row by row from the top of the drawing down, each row from left to right.
pub fn piles(model: &Model, level: &str, elevation: f64, ground: f64) -> Vec<Pile> {
    let mut piles: Vec<Pile> = members(model, level)
        .filter(|(e, l)| e.linear_kind().is_some_and(|k| k == bim_core::LinearKind::Pile || (k.is_pile_candidate() && stands_as_pile(l, elevation, ground))))
        .map(|(e, l)| Pile { id: e.id, number: e.pile_number().unwrap_or(0), at: head_of(&l).truncate(), head: l.start.z.max(l.end.z), tip: l.start.z.min(l.end.z), length: l.start.distance(l.end), profile: l.profile.name(), grade: e.grade.clone() })
        .collect();
    // rows by y, within a row by x
    piles.sort_by(|a, b| b.at.y.total_cmp(&a.at.y));
    let mut row_y = f64::MAX;
    let mut rows: Vec<Vec<Pile>> = Vec::new();
    for pile in piles {
        if (row_y - pile.at.y).abs() > ROW {
            row_y = pile.at.y;
            rows.push(Vec::new());
        }
        rows.last_mut().unwrap().push(pile);
    }
    let mut numbered = Vec::new();
    for mut row in rows {
        row.sort_by(|a, b| a.at.x.total_cmp(&b.at.x));
        numbered.extend(row);
    }
    for (k, pile) in numbered.iter_mut().enumerate() {
        if pile.number == 0 { pile.number = k as u64 + 1; }
    }
    numbered.sort_by_key(|pile| pile.number);
    numbered
}

/// A height to a level in millimetres, with its sign: `+2800`, `-430`, `+0`.
pub fn to_level(height: f64) -> String {
    let mm = (height * 1000.0).round() as i64;
    if mm < 0 {
        format!("{mm}")
    } else {
        format!("+{mm}")
    }
}

/// A precast plank of a floor laid as a system (a hollow-core slab, a wide slab), as the laying
/// plan marks it.
#[derive(Debug, Clone, PartialEq)]
pub struct Plank {
    /// The floor it is a plank of.
    pub floor: ElementId,
    /// Its mark: planks of one floor type with the same sizes (to [`ALIKE`]) share one, counted from 1.
    pub mark: usize,
    /// The middle of it on the plan.
    pub at: DVec2,
    /// Its length (the way it spans), its width and its thickness, in whole millimetres.
    pub sizes: [i64; 3],
    /// The way it spans, as a text along it is turned (radians).
    pub angle: f64,
}

/// The precast planks of the floors of `level`, marked: the panels of every lying system of a
/// concrete floor type there (what its type's panels are made of; not its joints or its topping), by their boxes along the way they span and square to it.
/// Marks go to the sizes in the order the planks lie, row by row from the top of the plan.
pub fn planks(model: &Model, library: &bim_library::Library, level: &str) -> Vec<Plank> {
    marked_planks(model, level, |e| made_planks(model, library, e))
}

/// The planks of `e` when its solids are `parts`: none for what is no precast floor.
pub(crate) fn floor_planks(model: &Model, library: &bim_library::Library, e: &bim_core::Element, parts: &[bim_core::Part]) -> Vec<PlankBox> {
    let Shape::System(system) = &e.shape else { return Vec::new() };
    if !system.lies() {
        return Vec::new();
    }
    let origin = model.grid.origin(e.tile);
    // the planks are the panels of its type: what they are made of tells them from the rest
    let Some(panel) = system.system_type.as_ref().and_then(|t| library.system_type(&t.id)).filter(|t| t.group == bim_library::SystemGroup::Floor).map(|t| t.panels.material.as_str()) else { return Vec::new() };
    // they lie beside each other along its line and span square to that, whichever way it lies
    let beside = (system.end - system.start).normalize_or(DVec2::X);
    let span = match beside.perp() {
        way if way.x < -1e-9 || (way.x.abs() <= 1e-9 && way.y < 0.0) => -way,
        way => way,
    };
    let boxed = |part: &bim_core::Part| {
        let (lo, hi) = part.solid.positions.iter().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
            let own = DVec3::new(p.truncate().dot(span), p.truncate().dot(beside), p.z);
            (lo.min(own), hi.max(own))
        });
        let mm = |v: f64| (v * 1000.0).round() as i64;
        let middle = (lo + hi) / 2.0;
        (span * middle.x + beside * middle.y + origin.truncate(), (hi - lo).to_array().map(mm), span.to_angle())
    };
    parts.iter().filter(|p| p.material.as_deref() == Some(panel)).map(boxed).collect()
}

/// What the elements of a model show, as it was last made.
type ShownElements = std::collections::HashMap<ElementId, Option<std::sync::Arc<Vec<Shown>>>>;

/// The planks of `e`: those it was last shown with, made only when it was not shown yet.
pub(crate) fn kept_planks(shown: &ShownElements, model: &Model, library: &bim_library::Library, e: &bim_core::Element) -> Vec<PlankBox> {
    match shown.get(&e.id) {
        Some(shown) => shown.as_ref().and_then(|s| s.first()).map(|s| s.planks.clone()).unwrap_or_default(),
        None => made_planks(model, library, e),
    }
}

/// The title and the rows of the table of the precast planks of `level`, on its laying plan.
pub(crate) fn plank_table(shown: &ShownElements, model: &Model, library: &bim_library::Library, level: &str, words: &[&'static str; 8]) -> (&'static str, Vec<Vec<String>>) {
    let l = crate::app::widgets::standalone_language();
    let lang = crate::app::kinds::library::explorer_tab::lang(l);
    let planks = marked_planks(model, level, |e| kept_planks(shown, model, library, e));
    let name = |floor| model.get(floor).and_then(|e| match &e.shape {
        Shape::System(s) => s.system_type.as_ref().map(|t| library.system_name(&t.id, lang).unwrap_or_else(|| t.id.clone())),
        _ => None,
    }).unwrap_or_default();
    (words[0], tables::plank_rows(&planks, words, l, name))
}

/// The planks of `e`, made now.
fn made_planks(model: &Model, library: &bim_library::Library, e: &bim_core::Element) -> Vec<PlankBox> {
    match &e.shape {
        Shape::System(s) if s.lies() => model.evaluate(e.id).map(|parts| floor_planks(model, library, e, &parts)).unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// Planks whose sizes are this near each other (millimetres) are one: what is sawn a millimetre
/// longer than its neighbour gets no mark of its own.
const ALIKE: i64 = 5;

/// The planks `of` gives for every floor of `level`, marked as [`planks`] tells.
fn marked_planks(model: &Model, level: &str, of: impl Fn(&bim_core::Element) -> Vec<PlankBox>) -> Vec<Plank> {
    let mut found = Vec::new();
    for e in model.iter().filter(|e| e.level.as_deref() == Some(level)) {
        let Shape::System(system) = &e.shape else { continue };
        let type_id = system.system_type.as_ref().map(|t| t.id.clone()).unwrap_or_default();
        found.extend(of(e).into_iter().map(|(at, sizes, angle)| (type_id.clone(), Plank { floor: e.id, mark: 0, at, sizes, angle })));
    }
    found.sort_by(|a, b| b.1.at.y.total_cmp(&a.1.at.y).then(a.1.at.x.total_cmp(&b.1.at.x)));
    let mut marks: Vec<(String, [i64; 3])> = Vec::new();
    found
        .into_iter()
        .map(|(type_id, mut plank)| {
            let near = |sizes: &[i64; 3]| sizes.iter().zip(plank.sizes).all(|(a, b)| (a - b).abs() <= ALIKE);
            let known = marks.iter().position(|(ty, sizes)| *ty == type_id && near(sizes));
            plank.mark = 1 + known.unwrap_or_else(|| {
                marks.push((type_id, plank.sizes));
                marks.len() - 1
            });
            // (one mark, one size in the schedule and on the plan)
            plank.sizes = marks[plank.mark - 1].1;
            plank
        })
        .collect()
}

/// What a structural plan of `level` (at `elevation`, drawn at 1 : `scale`) says by itself;
/// `top_word` is what the top of a beam is called (`b.k.`).
pub fn tags(model: &Model, library: &bim_library::Library, level: &str, elevation: f64, scale: f64, top_word: &str) -> Vec<Note> {
    member_tags(model, |e| made_planks(model, library, e), level, [elevation, elevation], scale, top_word, true, None, |_| true, |_, _| {}).0
}

/// Those labels, and of which of them a line runs to the point they are about. With `sizes_only`
/// (the height the plan is cut at) a beam and a column say their size alone, the column's a little
/// off it on such a line, and so does a column of a storey below that runs on through the cut.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn member_tags(model: &Model, laid: impl Fn(&bim_core::Element) -> Vec<PlankBox>, level: &str, [elevation, ground]: [f64; 2], scale: f64, top_word: &str, include_piles: bool, sizes_only: Option<f64>, visible: impl Fn(&bim_core::Element) -> bool, mut bind: impl FnMut(usize, ElementId)) -> (Vec<Note>, Vec<(usize, DVec2)>) {
    // how far off its column a size stands (metres on paper)
    const OFF: f64 = 0.004;
    let mut leaders = Vec::new();
    // a millimetre on paper between a label and what it labels
    let gap = scale * 0.001;
    let note = |at: DVec2, text: String, align: Align, angle: f64| Note { at: at.to_array(), text, size: NOTE_HEIGHT, align, angle, level: false, face: crate::typeface::Face::default(), ty: None, rule: None };
    let piles = piles(model, level, elevation, ground);
    let mut notes = Vec::new();
    // a precast floor's planks: each its mark and its length, along the way it spans
    for plank in marked_planks(model, level, laid).into_iter().filter(|p| model.get(p.floor).is_some_and(&visible)) {
        notes.push(note(plank.at, format!("P{} {}", plank.mark, plank.sizes[0]), Align::Center, plank.angle));
    }
    let through = model.iter().filter(|e| e.level.as_deref().is_some_and(|l| l != level) && e.linear_kind() == Some(bim_core::LinearKind::Column)).filter_map(|e| match e.shape_in_project(&model.grid) {
        Shape::Linear(l) if sizes_only.is_some_and(|cut| l.start.z.min(l.end.z) < cut && cut < l.start.z.max(l.end.z)) => Some((e, l)),
        _ => None,
    });
    let sizes_only = sizes_only.is_some();
    for (e, l) in members(model, level).chain(through).filter(|(e, _)| visible(e)) {
        let before = notes.len();
        let (side, up) = reach(&l);
        let what = match &e.grade {
            Some(grade) if !sizes_only => format!("{} {grade}", l.profile.name()),
            _ if sizes_only => l.profile.size_text(),
            _ => l.profile.name(),
        };
        match e.linear_kind() {
            Some(kind) if named_along(e, &l) => {
                // read from the foot or from the right of the sheet: the text runs to the right, or up
                let mut along = (l.end - l.start).truncate().normalize_or_zero();
                let mut ends = [l.start.z, l.end.z];
                if along.x < -1e-9 || (along.x.abs() <= 1e-9 && along.y < 0.0) {
                    along = -along;
                    ends.reverse();
                }
                let middle = ((l.start + l.end) / 2.0).truncate();
                // its top and its side as it lies, turned about its axis or sloping
                let over = reach_towards(&l, DVec3::Z).unwrap_or(up) - elevation;
                let top = match kind {
                    // (it slopes: where the text starts and where it ends)
                    bim_core::LinearKind::Member => ends.map(|z| to_level(z + over)).join(" / "),
                    _ => to_level(ends[0].max(ends[1]) + over),
                };
                let beside = reach_towards(&l, along.perp().extend(0.0)).unwrap_or(side);
                let what = if sizes_only { what } else { format!("{what} {top_word} {top}") };
                notes.push(note(middle + along.perp() * (beside + gap), what, Align::Center, along.y.atan2(along.x)));
            }
            Some(bim_core::LinearKind::Column | bim_core::LinearKind::Pile) => {
                let at = l.start.truncate() + DVec2::splat(side + gap);
                match piles.iter().find(|p| p.id == e.id) {
                    // to its lower right, clear of the label of a beam that lies over it
                    Some(_) if !include_piles => {}
                    Some(pile) => notes.push(note(pile.at + DVec2::new(side + gap, -(side + gap) - scale * NOTE_HEIGHT), pile.number.to_string(), Align::Left, 0.0)),
                    None if sizes_only => {
                        // from its corner, whichever way the column is turned
                        let corner = l.start.truncate() + DVec2::splat(side.min(up.max(side)) * std::f64::consts::FRAC_1_SQRT_2);
                        leaders.push((notes.len(), corner));
                        notes.push(note(corner + DVec2::new(OFF, OFF) * scale, what, Align::Left, 0.0));
                    }
                    None => notes.push(note(at, what, Align::Left, 0.0)),
                }
            }
            // a member that stands more than it lies: by its foot
            Some(bim_core::LinearKind::Member) => {
                let foot = if l.start.z <= l.end.z { l.start } else { l.end };
                notes.push(note(foot.truncate() + DVec2::splat(side + gap), what, Align::Left, 0.0));
            }
            _ => {}
        }
        if notes.len() > before { bind(before, e.id); }
    }
    (notes, leaders)
}

/// The name of a type up to the first size in it: "Kanaalplaat" of "Kanaalplaat 200 + 70".
fn without_sizes(name: &str) -> String {
    let word = name.split_whitespace().take_while(|w| !w.starts_with(|c: char| c.is_ascii_digit())).collect::<Vec<_>>().join(" ");
    if word.is_empty() { name.to_string() } else { word }
}

/// What a structural plan of `level`, cut at `cut` (metres, as the walls stand), says of the walls
/// it cuts: what each is (`name` of its type without the sizes in it, `wall` where it has none) and
/// how thick, along it and beside it. A wall shorter than its text says nothing. `bind` gets the
/// place of each text with its wall.
#[allow(clippy::too_many_arguments)]
pub(crate) fn wall_names(model: &Model, level: &str, cut: f64, scale: f64, wall: &str, name: impl Fn(&str) -> Option<String>, visible: impl Fn(&bim_core::Element) -> bool, mut bind: impl FnMut(usize, ElementId)) -> Vec<Note> {
    // the width of a letter as a share of its height, about
    const LETTER: f64 = 0.55;
    let mut notes = Vec::new();
    for e in model.iter().filter(|e| e.level.as_deref().is_none_or(|l| l == level) && visible(e)) {
        let Shape::Planar(p) = e.shape_in_project(&model.grid) else { continue };
        let bim_core::element::PlanarForm::Wall { start, end, base, height } = p.form else { continue };
        if !(base < cut && cut < base + height) {
            continue;
        }
        // (one of a single material is called by it: "Betonwand", "Concrete wall")
        let word = p.build_up.as_ref().and_then(|b| Some((without_sizes(&name(&b.id)?), b.layers.len()))).map_or_else(|| wall.to_string(), |(word, layers)| {
            let own = wall.to_lowercase();
            match layers {
                1 if !word.to_lowercase().contains(&own) => format!("{word}{}{own}", if own == "wand" { "" } else { " " }),
                _ => word,
            }
        });
        let text = format!("{word} d={}", (p.total_thickness() * 1000.0).round() as i64);
        if (text.chars().count() as f64) * NOTE_HEIGHT * LETTER * scale > start.distance(end) {
            continue;
        }
        // read from the foot or from the right of the sheet
        let mut along = (end - start).normalize_or_zero();
        if along.x < -1e-9 || (along.x.abs() <= 1e-9 && along.y < 0.0) {
            along = -along;
        }
        let at = (start + end) / 2.0 + along.perp() * (p.total_thickness() / 2.0 + scale * 0.001);
        bind(notes.len(), e.id);
        notes.push(Note { at: at.to_array(), text, size: NOTE_HEIGHT, align: Align::Center, angle: along.y.atan2(along.x), level: false, face: crate::typeface::Face::default(), ty: None, rule: None });
    }
    notes
}

/// What a floor is called on a structural plan: the name of its type without the sizes in it, how
/// thick it is and, under that, the height of its top: "Kanaalplaat d=200" over "b.k. +3940".
/// Under those its loads, one to a line.
fn floor_name(e: &bim_core::Element, s: &bim_core::SystemDef, name: &str, top_word: &str) -> String {
    let word = without_sizes(name);
    let thick = s.lying_thickness().map_or(String::new(), |t| format!(" d={}", (t * 1000.0).round() as i64));
    let mut said = vec![format!("{word}{thick}"), format!("{top_word} {}", to_level(s.base))];
    said.extend(crate::floor_loads::lines(e, top_word == "b.k."));
    said.join("\n")
}

/// Moves the labels of one line among `notes` that fall on another of them a line up or down, till
/// they stand free; one for which there is no such place, or that is `held` (put there by hand),
/// stays. `scale`: the plan's (1 to this).
pub(crate) fn stand_free(notes: &mut [Note], held: &[bool], scale: f64) {
    // in lines from where it was, the nearest first
    const TRIES: [f64; 5] = [0.0, -1.0, 1.0, -2.0, 2.0];
    const LINE: f64 = 1.3;
    type Room = [DVec2; 4];
    let rooms = |note: &Note, at: DVec2| -> Vec<Room> { note.rooms(note.size * scale).into_iter().map(|c| c.map(|p| at + DVec2::from(p))).collect() };
    // two rooms lie clear of each other when a side of one of them parts them
    let parted = |a: &Room, b: &Room| [(a, b), (b, a)].into_iter().any(|(a, b)| (0..4).any(|k| {
        let (from, way) = (a[k], a[(k + 1) % 4] - a[k]);
        b.iter().all(|p| way.perp_dot(*p - from) <= 1e-9)
    }));
    let still = |k: usize, note: &Note| held.get(k).copied().unwrap_or(false) || note.text.lines().count() > 1;
    let mut taken: Vec<Room> = notes.iter().enumerate().filter(|(k, n)| still(*k, n)).flat_map(|(_, n)| rooms(n, n.at.into())).collect();
    for (k, note) in notes.iter_mut().enumerate() {
        if still(k, note) {
            continue;
        }
        let up = DVec2::from_angle(note.angle).perp() * LINE * note.size * scale;
        let at = DVec2::from(note.at);
        let free = TRIES.into_iter().map(|by| at + up * by).find(|at| rooms(note, *at).iter().all(|r| taken.iter().all(|t| parted(r, t))));
        note.at = free.unwrap_or(at).to_array();
        taken.extend(rooms(note, note.at.into()));
    }
}

#[cfg(test)]
mod free_tests {
    use super::*;

    #[test]
    fn labels_that_fall_on_one_another_stand_apart() {
        let label = |at: [f64; 2], text: &str| Note { at, text: text.into(), size: NOTE_HEIGHT, align: Align::Center, angle: 0.0, level: false, face: Default::default(), ty: None, rule: None };
        let made = |held: &[bool]| {
            let mut notes = vec![label([0.0, 0.0], "200×250"), label([0.3, 0.05], "500×1030"), label([0.2, 0.0], "200×200"), label([9.0, 0.0], "200×250")];
            stand_free(&mut notes, held, 100.0);
            notes.iter().map(|n| [(n.at[0] * 1000.0).round() as i64, (n.at[1] * 1000.0).round() as i64]).collect::<Vec<_>>()
        };
        // the first stays, the second goes a line down, the third a line up, the far one stays
        assert_eq!(made(&[]), [[0, 0], [300, -275], [200, 325], [9000, 0]]);
        // one put there by hand stays, and the others make room for it
        assert_eq!(made(&[false, true])[1], [300, 50]);
    }
}

/// Which of the labels `notes` of a plan stay when what is written the same is said once to an
/// area: of those with one text the one nearest their middle, and none of the others within its
/// `room` (metres; a label without one always stays), then the next.
pub(crate) fn said_once(notes: &[Note], room: &[Option<f64>]) -> Vec<bool> {
    let mut alike: std::collections::BTreeMap<&str, Vec<usize>> = Default::default();
    for (k, note) in notes.iter().enumerate().filter(|(k, _)| room.get(*k).copied().flatten().is_some()) {
        alike.entry(&note.text).or_default().push(k);
    }
    let mut stays = vec![true; notes.len()];
    let at = |k: usize| DVec2::from(notes[k].at);
    for mut group in alike.into_values() {
        let middle = group.iter().map(|k| at(*k)).sum::<DVec2>() / group.len() as f64;
        group.sort_by(|a, b| at(*a).distance(middle).total_cmp(&at(*b).distance(middle)));
        let mut said: Vec<usize> = Vec::new();
        for k in group {
            stays[k] = said.iter().all(|s| at(*s).distance(at(k)) > room[k].unwrap_or(0.0));
            if stays[k] { said.push(k); }
        }
    }
    stays
}

/// Where a line through `at` along `way` leaves the ring round it, back and on (metres from `at`).
fn across(ring: &[DVec2], at: DVec2, way: DVec2) -> Option<(f64, f64)> {
    let (mut back, mut on) = (f64::NEG_INFINITY, f64::INFINITY);
    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let side = |p: DVec2| way.perp_dot(p - at);
        let (sa, sb) = (side(a), side(b));
        if (sa > 0.0) == (sb > 0.0) {
            continue;
        }
        let t = (a.lerp(b, sa / (sa - sb)) - at).dot(way);
        if t > 0.0 { on = on.min(t) } else { back = back.max(t) }
    }
    (back.is_finite() && on.is_finite()).then_some((back, on))
}

/// What a structural plan of `level` at 1 : `scale` shows of its floors laid of planks, field by
/// field: its outline and its openings, an arrow the way it spans and, along that, what it is
/// (`name` of its type, see [`floor_name`]). `bind` gets the place of each text with its floor.
#[allow(clippy::too_many_arguments)]
pub(crate) fn floor_spans(model: &Model, library: &bim_library::Library, level: &str, scale: f64, top_word: &str, name: impl Fn(&str) -> String, visible: impl Fn(&bim_core::Element) -> bool, mut bind: impl FnMut(usize, ElementId)) -> (Vec<Note>, Vec<[[f64; 2]; 2]>) {
    // of the length across the field; on paper (metres): a barb, and the text over the arrow
    const SHARE: f64 = 0.7;
    const BARB: DVec2 = DVec2::new(0.004, 0.0015);
    const OVER: f64 = 0.001;
    let (mut notes, mut lines) = (Vec::new(), Vec::new());
    for e in model.iter().filter(|e| e.level.as_deref() == Some(level) && visible(e)) {
        let Shape::System(s) = e.shape_in_project(&model.grid) else { continue };
        let Some(t) = s.system_type.as_ref().filter(|_| s.lies()) else { continue };
        if library.system_type(&t.id).is_none_or(|t| t.group != bim_library::SystemGroup::Floor) {
            continue;
        }
        // its planks are laid beside each other along its line and span square to that
        let along = (s.end - s.start).normalize_or_zero();
        let way = along.perp();
        let box_of = |x: f64, y: f64, w: f64, h: f64| [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].map(|(x, y)| s.start + along * x + way * y).to_vec();
        let ring = if s.outline.len() > 2 { s.outline.clone() } else { box_of(0.0, 0.0, s.start.distance(s.end), s.height) };
        for ring in std::iter::once(ring.clone()).chain(s.openings.iter().map(|o| box_of(o.along, o.sill, o.width, o.height))) {
            lines.extend(ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| [a.to_array(), b.to_array()]));
        }
        // the middle of its face
        let (area, sum) = ring.iter().zip(ring.iter().cycle().skip(1)).fold((0.0, DVec2::ZERO), |(area, sum), (&a, &b)| {
            let c = (a - ring[0]).perp_dot(b - ring[0]);
            (area + c, sum + (a + b + ring[0]) / 3.0 * c)
        });
        if area.abs() < 1e-6 {
            continue;
        }
        let at = sum / area;
        let Some((back, on)) = across(&ring, at, way) else { continue };
        let (middle, half) = (at + way * (back + on) / 2.0, (on - back) * SHARE / 2.0);
        // read from the foot or from the right of the sheet
        let way = if way.x < -1e-9 || (way.x.abs() <= 1e-9 && way.y < 0.0) { -way } else { way };
        let (from, to) = (middle - way * half, middle + way * half);
        lines.push([from.to_array(), to.to_array()]);
        // half an arrow head at each end, on either side
        for (end, turn) in [(from, 1.0), (to, -1.0)] {
            lines.push([end.to_array(), (end + (way * BARB.x + way.perp() * BARB.y) * scale * turn).to_array()]);
        }
        bind(notes.len(), e.id);
        notes.push(Note { at: (middle + way.perp() * OVER * scale).to_array(), text: floor_name(e, &s, &name(&t.id), top_word), size: NOTE_HEIGHT, align: Align::Center, angle: way.y.atan2(way.x), level: false, face: crate::typeface::Face::default(), ty: None, rule: None });
    }
    (notes, lines)
}

mod legend;
pub mod section_tags;
pub mod tables;
pub use legend::{is_pile_legend, schedule_table};
/// What the bar schedule, its columns and its kinds of bar are called when the interface has not
/// said.
pub const BAR_WORDS: [&str; 22] = ["Bar schedule", "Element", "Mark", "Bar", "Ø (mm)", "Number", "Shape", "a (mm)", "b (mm)", "Length (mm)", "Weight (kg)", "top", "bottom", "stirrup", "bottom net", "top net", "straight", "extra", "hairpin", "starter", "lying", "upright"];

/// What the precast schedule and its columns are called when the interface has not said.
pub const PLANK_WORDS: [&str; 8] = ["Precast schedule", "Level", "Mark", "Type", "Length (mm)", "Width (mm)", "Thickness (mm)", "Number"];

/// What the pile schedule and its columns are called when the interface has not said.
pub const PILE_WORDS: [&str; 10] = ["Pile schedule", "Level", "No.", "X (mm)", "Y (mm)", "Pile", "Grade", "Cut-off level", "Pile tip", "Length (mm)"];

#[easy_ext::ext(StructureExt)]
pub impl crate::app::App {
    fn new_pile_schedule_view(&mut self, level: &str, name: &str) {
        if let Some(path) = self.add_pile_legend(level, name) { self.open_plan(&path); }
    }

    fn add_pile_legend_impl(&mut self, level: &str, name: &str) -> Option<String> {
        let path = self.document.add_plan_of(level, crate::document::PlanKind::Structural, name)?;
        self.document.set_view_drawing(&path, Some("pile-schedule".into()));
        let layers = self.model.iter().flat_map(|model| model.layers.iter().map(|l| (l.name.clone(), false))).collect();
        self.document.set_view_layers(&path, layers);
        self.tag_plans();
        Some(path)
    }

    /// Issue numbers before rebuilding the native scene so the saved definitions contain them.
    fn issue_pile_numbers(&mut self) {
        let model = &mut self.modeller.model;
        let highest_member = model.iter().filter_map(|e| e.pile_number()).max().unwrap_or(0);
        let levels: Vec<_> = self.document.levels().iter().map(|l| (l.path.clone(), l.elevation)).collect();
        let mut high = self.document.pile_high_water.max(highest_member);
        // Older drawings register the piles in issue order on their native legend.
        // A pile can start on its level and finish above it, outside the column heuristic.
        for plan in self.document.plans().iter().filter(|p| legend::registered(&p.presentation) && p.drawing.as_deref() != Some("pile-schedule")) {
            for id in plan.presentation["legend"]["elementIds"].as_array().into_iter().flatten().filter_map(|v| v.as_u64()) {
                let Some(e) = model.get(ElementId(id)).filter(|e| matches!(e.shape, Shape::Linear(_))) else { continue };
                if e.pile_number().unwrap_or(0) > 0 { continue; }
                let Some(next) = high.checked_add(1) else { continue };
                let mut e = e.clone();
                e.kind_data.pile_mut().number = Some(next);
                model.insert(e);
                high = next;
            }
        }
        if self.document.plans().iter().any(|p| legend::registered(&p.presentation) && p.drawing.as_deref() != Some("pile-schedule")) {
            self.document.inherit_pile_visibility();
        }
        let ground = lowest(levels.iter().map(|(_, e)| *e));
        for (level, elevation) in levels {
            for pile in piles(model, &level, elevation, ground) {
                let Some(e) = model.get(pile.id) else { continue };
                if e.pile_number().unwrap_or(0) > 0 { continue; }
                let Some(next) = high.checked_add(1) else { continue };
                let mut e = e.clone();
                e.kind_data.pile_mut().number = Some(next);
                model.insert(e);
                high = next;
            }
        }
        self.document.pile_high_water = high;
    }

    fn designate_piles(&mut self) {
        let ids = self.selected_modelled();
        let model = &mut self.modeller.model;
        for &id in &ids {
            if let Some(e) = model.get(id).filter(|e| e.pile_number().is_none() && e.linear_kind().is_some_and(bim_core::LinearKind::may_register_as_pile)) {
                let mut e = e.clone();
                e.kind_data.pile_mut().number = Some(0);
                model.insert(e);
            }
        }
        self.show_modelled();
        self.select_modelled_all(&ids);
    }

    /// Makes the selected piles columns again and takes them out of the pile schedule and of the
    /// legends that list them; a pile that goes into the ground stays one ([`Self::may_release_pile`]).
    fn release_piles(&mut self) {
        let selected = self.selected_modelled();
        let ids: Vec<ElementId> = selected.iter().copied().filter(|id| self.modeller.model.get(*id).is_some_and(|e| self.may_release_pile(e))).collect();
        if ids.is_empty() {
            return;
        }
        for id in &ids {
            if let Some(mut e) = self.modeller.model.get(*id).cloned() {
                e.kind_data = Default::default();
                self.modeller.model.insert(e);
            }
        }
        self.document.leave_out_of_legends(&ids.iter().map(|id| id.0).collect::<Vec<_>>());
        self.show_modelled();
        self.select_modelled_all(&selected);
    }

    /// Whether `e` is a pile only because it was registered as one: standing, and not in the
    /// ground, where a column is a pile by itself.
    fn may_release_pile(&self, e: &bim_core::Element) -> bool {
        let Shape::Linear(l) = &e.shape else { return false };
        let ground = lowest(self.document.levels().iter().map(|l| l.elevation));
        let run = l.end - l.start;
        e.is_pile() && run.z.abs() > run.truncate().length()
            && !self.document.levels().iter().filter(|level| e.level.as_deref().is_none_or(|own| own == &*level.path)).any(|level| stands_as_pile(l, level.elevation, ground))
    }

    /// The pile schedule, made again from the model: a row per pile of every level, a click on
    /// which selects the pile. It comes when the first pile is drawn and stays, empty, when the
    /// last one goes, so the schedules keep their places.
    fn list_piles(&mut self) {
        let words = if self.modeller.pile_words[0].is_empty() { PILE_WORDS } else { self.modeller.pile_words };
        let mm = |v: f64| format!("{}", (v * 1000.0).round() as i64);
        // a row selects its pile where the modelled project is shown alone
        let alone = self.models.len() <= 1;
        let mut rows = Vec::new();
        let mut listed = std::collections::HashSet::new();
        let ground = lowest(self.document.levels().iter().map(|l| l.elevation));
        // the driving zone of each pile, in a last column where any has one
        let zone_of = |id: ElementId| self.modeller.model.get(self.modeller.model.pile_values(id)?.zone?.zone).map(|z| z.name.clone());
        let zoned = self.modeller.model.iter().any(|e| e.pile_data().is_some_and(|d| d.zone.is_some()));
        for level in self.document.levels() {
            for pile in piles(&self.modeller.model, &level.path, level.elevation, ground) {
                if !listed.insert(pile.id) { continue; }
                let mut cells = vec![
                    level.name.clone(),
                    pile.number.to_string(),
                    mm(pile.at.x),
                    mm(pile.at.y),
                    pile.profile.clone(),
                    pile.grade.clone().unwrap_or_default(),
                    to_level(pile.head - level.elevation),
                    to_level(pile.tip - level.elevation),
                    mm(pile.length),
                ];
                if zoned {
                    cells.push(zone_of(pile.id).unwrap_or_default());
                }
                rows.push(crate::model::ScheduleRow { cells: cells.into_iter().map(Some).collect(), elements: if alone { vec![pile.id.0] } else { Vec::new() }, ..Default::default() });
            }
        }
        let mut columns: Vec<String> = words[1..].iter().map(|w| w.to_string()).collect();
        if zoned {
            columns.push(crate::app::widgets::standalone_language().text("Heizone", "Driving zone").to_string());
        }
        let named = std::mem::replace(&mut self.modeller.pile_schedule, words[0].to_string());
        let schedule = crate::model::Schedule { name: words[0].to_string(), title: words[0].to_string(), columns, rows, computed: true };
        match self.schedules.iter_mut().find(|s| !named.is_empty() && s.name == named) {
            Some(listed) => *listed = schedule,
            None if !schedule.rows.is_empty() => self.schedules.push(schedule),
            None => self.modeller.pile_schedule = named,
        }
    }
}

#[easy_ext::ext(StructureExt2)]
pub impl crate::app::App {
    /// The precast schedule, made again from the model: a row per mark of the planks of every
    /// level's floors, with how many there are of it. A click on a row selects the floors they
    /// lie in. It comes with the first precast floor and stays, empty, when the last one goes.
    fn list_planks(&mut self) {
        let words = self.plank_words();
        let alone = self.models.len() <= 1;
        let mut rows = Vec::new();
        // (a type is numbered among all of its group: named once, not for every mark)
        let mut names: std::collections::HashMap<&str, String> = Default::default();
        for level in self.document.levels() {
            let planks = marked_planks(&self.modeller.model, &level.path, |e| kept_planks(&self.modeller.kept.shown, &self.modeller.model, &self.library, e));
            // what was kept is what making them now gives
            if suite_app::testing::compares() {
                assert!(planks == self::planks(&self.modeller.model, &self.library, &level.path), "the planks listed are not those of the model");
            }
            let mut by_mark: std::collections::BTreeMap<_, Vec<&Plank>> = Default::default();
            for p in &planks {
                by_mark.entry(p.mark).or_default().push(p);
            }
            for (mark, same) in by_mark {
                let Some(first) = same.first() else { continue };
                let kind = self.modeller.model.get(first.floor).and_then(|e| match &e.shape {
                    Shape::System(s) => s.system_type.as_ref().map(|t| names.entry(&t.id).or_insert_with(|| self.library.system_name(&t.id, bim_library::Lang::En).unwrap_or_else(|| t.id.clone())).clone()),
                    _ => None,
                });
                let cells = [level.name.clone(), format!("P{mark}"), kind.unwrap_or_default(), first.sizes[0].to_string(), first.sizes[1].to_string(), first.sizes[2].to_string(), same.len().to_string()];
                let mut floors: Vec<u64> = same.iter().map(|p| p.floor.0).collect();
                floors.dedup();
                rows.push(crate::model::ScheduleRow { cells: cells.into_iter().map(Some).collect(), elements: if alone { floors } else { Vec::new() }, ..Default::default() });
            }
        }
        let named = std::mem::replace(&mut self.modeller.plank_schedule, words[0].to_string());
        let schedule = crate::model::Schedule { name: words[0].to_string(), title: words[0].to_string(), columns: words[1..].iter().map(|w| w.to_string()).collect(), rows, computed: true };
        match self.schedules.iter_mut().find(|s| !named.is_empty() && s.name == named) {
            Some(listed) => *listed = schedule,
            None if !schedule.rows.is_empty() => self.schedules.push(schedule),
            None => self.modeller.plank_schedule = named,
        }
    }

    /// What the precast schedule and its columns are called.
    fn plank_words(&self) -> [&'static str; 8] {
        if self.modeller.plank_words[0].is_empty() { PLANK_WORDS } else { self.modeller.plank_words }
    }

    /// The bars of the whole model as a bending shop orders them: every bar as it is bent and
    /// cut (see `bim_core::reinforcement::detailing`), equal bars of all elements under one
    /// mark. Empty when nothing is reinforced.
    fn bending_marks(&self) -> Vec<bim_core::reinforcement::detailing::Mark> {
        let rules = self.document.bar_rules();
        let bars: Vec<_> = tables::counted_bars(&self.modeller.model, &self.modeller.kept)
            .flat_map(|(e, rows)| {
                let rules = rules.in_concrete(e.grade.as_deref());
                rows.iter().flat_map(|row| row.pieces(&rules)).collect::<Vec<_>>()
            })
            .collect();
        bim_core::reinforcement::detailing::marks(&bars)
    }

    /// The bending schedule as a file a bending machine reads (the BVBS exchange format), named
    /// after the project; none when nothing is reinforced.
    fn bar_exchange_impl(&self) -> Option<String> {
        let schedule = self.bending_marks();
        if schedule.is_empty() {
            return None;
        }
        let project = self.model.as_ref().and_then(|m| m.path.file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_else(|| "project".into());
        Some(bim_core::reinforcement::detailing::bvbs(&project, "1", "", &self.document.bar_rules().steel(), &schedule))
    }

    /// The mark of the first row `id` has in the bar schedule: its rows are marked on from it.
    fn first_mark_impl(&self, id: bim_core::ElementId) -> usize {
        1 + tables::counted_bars(&self.modeller.model, &self.modeller.kept).take_while(|(e, _)| e.id < id).map(|(_, rows)| rows.len()).sum::<usize>()
    }

    /// What the bar schedule and its columns are called.
    fn bar_words(&self) -> [&'static str; 22] {
        if self.modeller.bar_words[0].is_empty() { BAR_WORDS } else { self.modeller.bar_words }
    }

    /// The pile cap schedule, made again from the model: a row for the equal caps under their mark.
    /// A click on a row selects them. It comes with the first cap that has its basket and stays,
    /// empty, when the last one goes.
    fn list_caps(&mut self) {
        let l = crate::app::widgets::standalone_language();
        let alone = self.models.len() <= 1;
        let (zero, basis) = (self.document.reference_height(), self.document.level_basis());
        let rows: Vec<_> = tables::cap_rows(&self.modeller.model, |v| bim_core::nap::level_label(v, zero, basis), l)
            .into_iter()
            .map(|(cells, elements)| crate::model::ScheduleRow { cells: cells.into_iter().map(Some).collect(), elements: if alone { elements } else { Vec::new() }, ..Default::default() })
            .collect();
        let name = l.text("Poerenstaat", "Pile cap schedule").to_string();
        let named = std::mem::replace(&mut self.modeller.cap_schedule, name.clone());
        let schedule = crate::model::Schedule { name: name.clone(), title: name, columns: tables::cap_columns(l).map(str::to_string).to_vec(), rows, computed: true };
        match self.schedules.iter_mut().find(|s| !named.is_empty() && s.name == named) {
            Some(listed) => *listed = schedule,
            None if !schedule.rows.is_empty() => self.schedules.push(schedule),
            None => self.modeller.cap_schedule = named,
        }
    }

    /// The bolt schedule, made again from the model: a row for the equal bolts of all its
    /// connections, with their nuts, washers and weight. A click on a row selects the connections
    /// they are in. It comes with the first bolt and stays, empty, when the last one goes.
    fn list_bolts(&mut self) {
        let l = crate::app::widgets::standalone_language();
        let alone = self.models.len() <= 1;
        let kept = &self.modeller.kept.shown;
        let of = self.modeller.model.iter().filter_map(|e| Some((e.id.0, kept.get(&e.id)?.as_ref()?.first()?.bolts.as_slice())));
        let rows: Vec<_> = tables::bolt_rows(of, l)
            .into_iter()
            .map(|(cells, elements)| crate::model::ScheduleRow { cells: cells.into_iter().map(Some).collect(), elements: if alone { elements } else { Vec::new() }, ..Default::default() })
            .collect();
        self.list_made(l.text("Boutenstaat", "Bolt schedule"), &tables::bolt_columns(l), rows, |m| &mut m.bolt_schedule);
    }

    /// The schedule of plates and welds, made again from the model: a row for the equal plates of
    /// all its connections, and one per throat for the welds, with their length together. It
    /// comes and goes as the bolt schedule does.
    fn list_plates(&mut self) {
        let l = crate::app::widgets::standalone_language();
        let alone = self.models.len() <= 1;
        let kept = &self.modeller.kept.shown;
        let of = self.modeller.model.iter().filter_map(|e| Some((e.id.0, kept.get(&e.id)?.as_ref()?.first()?.made.as_slice())));
        let rows: Vec<_> = tables::plate_rows(of, l)
            .into_iter()
            .map(|(cells, elements)| crate::model::ScheduleRow { cells: cells.into_iter().map(|c| Some(c).filter(|c| !c.is_empty())).collect(), elements: if alone { elements } else { Vec::new() }, ..Default::default() })
            .collect();
        self.list_made(l.text("Platen- en lassenstaat", "Plate and weld schedule"), &tables::plate_columns(l), rows, |m| &mut m.plate_schedule);
    }

    /// Puts a schedule made of the model in the list as `name`: in the place of the one it was
    /// (its name is kept where `held` says), or after the others once there is something in it.
    fn list_made(&mut self, name: &str, columns: &[&str], rows: Vec<crate::model::ScheduleRow>, held: fn(&mut crate::app::kinds::modeller::base::Modeller) -> &mut String) {
        let name = name.to_string();
        let named = std::mem::replace(held(&mut self.modeller), name.clone());
        let schedule = crate::model::Schedule { name: name.clone(), title: name, columns: columns.iter().map(|c| c.to_string()).collect(), rows, computed: true };
        match self.schedules.iter_mut().find(|s| !named.is_empty() && s.name == named) {
            Some(listed) => *listed = schedule,
            None if !schedule.rows.is_empty() => self.schedules.push(schedule),
            None => *held(&mut self.modeller) = named,
        }
    }

    /// The bar schedule (the bending schedule), made again from the model: a row for the top
    /// bars, the bottom bars and the stirrups of every reinforced member and for the equal bars
    /// of every net of a slab or a wall, marked 1, 2, 3 … through the project, with their shape
    /// (straight, or a stirrup with its two sizes) and what they weigh. A click on a row
    /// selects its element. It comes with the first reinforced element and stays, empty, when
    /// the last one loses its reinforcement.
    fn list_bars(&mut self) {
        let words = self.bar_words();
        let alone = self.models.len() <= 1;
        // the bars of what stayed as it was are counted already
        let rows = tables::kept_bar_rows(&self.modeller.model, &self.modeller.kept, &self.document.bar_rules(), &words);
        let rows: Vec<_> = rows.into_iter()
            .map(|(id, cells, _)| crate::model::ScheduleRow { cells: cells.into_iter().map(|c| Some(c).filter(|c| !c.is_empty())).collect(), elements: if alone { vec![id.0] } else { Vec::new() }, ..Default::default() })
            .collect();
        let named = std::mem::replace(&mut self.modeller.bar_schedule, words[0].to_string());
        let schedule = crate::model::Schedule { name: words[0].to_string(), title: words[0].to_string(), columns: words[1..11].iter().map(|w| w.to_string()).collect(), rows, computed: true };
        match self.schedules.iter_mut().find(|s| !named.is_empty() && s.name == named) {
            Some(listed) => *listed = schedule,
            None if !schedule.rows.is_empty() => self.schedules.push(schedule),
            None => self.modeller.bar_schedule = named,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bim_core::{Element, ProfileDef, TileGrid};
    use glam::DVec3;

    fn model() -> Model {
        let grid = TileGrid::default();
        let mut model = Model::new(grid);
        let mut add = |name: &str, grade: Option<&str>, start: DVec3, end: DVec3, profile: ProfileDef| {
            let mut e = Element::in_project(&grid, name, Some("ground".into()), Shape::Linear(LinearDef { start, end, profile, roll: 0.0, role: Default::default() }));
            e.grade = grade.map(str::to_string);
            model.add(e).unwrap()
        };
        let pile = |x: f64, y: f64| (DVec3::new(x, y, -18.93), DVec3::new(x, y, -0.93));
        let round = || ProfileDef::Circle { diameter: 0.3 };
        // two rows of piles, given out of order
        for (x, y) in [(6.0, 0.0), (0.0, 5.0), (0.0, 0.0), (6.0, 5.02)] {
            let (a, b) = pile(x, y);
            add("Pile", Some("C35/45"), a, b, round());
        }
        // a foundation beam over the lower row, its top 430 under the level, drawn from right to left
        add("Beam", Some("C30/37"), DVec3::new(6.0, 0.0, -0.68), DVec3::new(0.0, 0.0, -0.68), ProfileDef::Rectangle { width: 0.4, height: 0.5 });
        // a beam running up the sheet and a column standing on the level
        add("Beam", None, DVec3::new(3.0, 0.0, 2.6), DVec3::new(3.0, 5.0, 2.6), ProfileDef::Rectangle { width: 0.2, height: 0.4 });
        add("Column", Some("S355"), DVec3::new(3.0, 2.0, 0.0), DVec3::new(3.0, 2.0, 3.0), ProfileDef::steel("HEA 200").unwrap());
        model
    }

    #[test]
    fn the_top_of_steel_is_the_top_of_the_profile_as_it_lies() {
        let grid = TileGrid::default();
        // far from the project's origin, so in another tile
        let member = |start: DVec3, end: DVec3, profile: ProfileDef, roll: f64| {
            let far = DVec3::new(5000.0, 3000.0, 0.0);
            Element::in_project(&grid, "Beam", None, Shape::Linear(LinearDef { start: start + far, end: end + far, profile, roll, role: Default::default() }))
        };
        let hea = || ProfileDef::steel("HEA 200").unwrap();
        let near = |e: &Element, wanted: f64| assert!((top_of_steel(e).unwrap() - wanted).abs() < 1e-9, "{:?}", top_of_steel(e));
        let (a, b) = (DVec3::new(0.0, 0.0, 3.0), DVec3::new(6.0, 0.0, 3.0));
        // 190 high, 200 wide: half of that over its axis, upright and on its side
        near(&member(a, b, hea(), 0.0), 3.095);
        near(&member(a, b, hea(), std::f64::consts::FRAC_PI_2), 3.1);
        // a column: its head; a sloping one: over its higher end
        near(&member(DVec3::ZERO, DVec3::Z * 3.2, hea(), 0.0), 3.2);
        let slope = member(a, b + DVec3::Z * 6.0, hea(), 0.0);
        near(&slope, 9.0 + 0.095 * std::f64::consts::FRAC_1_SQRT_2);
        // a rectangle is steel when its strength class says so; concrete has no top of steel
        let mut beam = member(a, b, ProfileDef::Rectangle { width: 0.2, height: 0.4 }, 0.0);
        assert_eq!(top_of_steel(&beam), None);
        beam.grade = Some("C30/37".into());
        assert_eq!(top_of_steel(&beam), None);
        beam.grade = Some("S355".into());
        near(&beam, 3.2);
        // a steel pipe is no steel member
        let mut pipe = member(a, b, hea(), 0.0);
        if let Shape::Linear(l) = &mut pipe.shape { l.role = bim_core::LinearRole::Pipe; }
        assert_eq!(top_of_steel(&pipe), None);
    }

    #[test]
    fn the_label_of_a_turned_beam_says_the_top_it_has() {
        let grid = TileGrid::default();
        let label = |end: DVec3, roll: f64| {
            let mut model = Model::new(grid);
            let l = LinearDef { start: DVec3::new(0.0, 0.0, 2.8), end, profile: ProfileDef::steel("IPE 300").unwrap(), roll, role: Default::default() };
            let id = model.add(Element::in_project(&grid, "Beam", Some("ground".into()), Shape::Linear(l))).unwrap();
            let library = bim_library::Library::starter();
            let note = tags(&model, &library, "ground", 0.0, 50.0, "b.k.").remove(0);
            // the plan and the label of the element say the same top
            assert!(note.text.ends_with(&to_level(top_of_steel(model.get(id).unwrap()).unwrap())), "{}", note.text);
            note
        };
        let level = DVec3::new(6.0, 0.0, 2.8);
        let upright = label(level, 0.0);
        assert!(upright.text.ends_with("+2950") && (upright.at[1] - (0.075 + 0.05)).abs() < 1e-9, "{upright:?}");
        // on its side it is 150 high and 300 wide
        let lying = label(level, std::f64::consts::FRAC_PI_2);
        assert!(lying.text.ends_with("+2875") && (lying.at[1] - (0.15 + 0.05)).abs() < 1e-9, "{lying:?}");
        // laid to a slight fall: over its higher end
        assert!(label(DVec3::new(6.0, 0.0, 2.86), 0.0).text.ends_with("+3010"));
    }

    #[test]
    fn a_sloping_beam_says_the_top_at_both_its_ends_as_it_is_read() {
        let grid = TileGrid::default();
        let said = |start: DVec3, end: DVec3, size_only: bool| {
            let mut model = Model::new(grid);
            let l = LinearDef { start, end, profile: ProfileDef::steel("IPE 300").unwrap(), roll: 0.0, role: Default::default() };
            let mut e = Element::in_project(&grid, "Rafter", Some("ground".into()), Shape::Linear(l));
            e.grade = Some("S235".into());
            model.add(e).unwrap();
            member_tags(&model, |_| Vec::new(), "ground", [0.0, 0.0], 50.0, "b.k.", true, size_only.then_some(1.2), |_| true, |_, _| {}).0
        };
        // three up over four along: its profile reaches 150 x 4/5 up from its axis
        let (low, high) = (DVec3::new(0.0, 0.0, 3.0), DVec3::new(4.0, 0.0, 6.0));
        let up = said(low, high, false).remove(0);
        assert_eq!(up.text, "IPE 300 S235 b.k. +3120 / +6120");
        // over the middle of its line, clear of its flange of 150
        assert!((up.at[0] - 2.0).abs() < 1e-9 && (up.at[1] - 0.125).abs() < 1e-9 && up.angle == 0.0, "{up:?}");
        // drawn from its head down it is the same beam and says the same
        let down = said(high, low, false).remove(0);
        assert!(down.text == up.text && down.angle == 0.0 && (DVec2::from(down.at) - DVec2::from(up.at)).length() < 1e-9, "{down:?}");
        // falling the way it is read
        assert!(said(DVec3::new(0.0, 0.0, 6.0), DVec3::new(4.0, 0.0, 3.0), false)[0].text.ends_with("+6120 / +3120"));
        // two degrees is a slope too, and a plan of sizes says its size alone
        assert_eq!(said(low, DVec3::new(6.0, 0.0, 3.2), false).len(), 1);
        assert_eq!(said(low, high, true)[0].text, ProfileDef::steel("IPE 300").unwrap().size_text());
        // a brace that stands more than it lies is not named along its line: by its foot, whichever
        // way it is drawn, clear of half its flange
        let steep = DVec3::new(3.0, 0.0, 6.1);
        for notes in [said(low, steep, false), said(steep, low, false)] {
            assert_eq!((notes.len(), notes[0].text.as_str(), notes[0].angle), (1, "IPE 300 S235", 0.0));
            assert!((DVec2::from(notes[0].at) - DVec2::splat(0.075 + 0.05)).length() < 1e-9, "{notes:?}");
        }
    }

    #[test]
    fn a_raked_pile_is_placed_by_its_head_whichever_way_it_is_drawn() {
        let grid = TileGrid::default();
        let (head, tip) = (DVec3::new(1.0, 2.0, -1.0), DVec3::new(4.0, 2.0, -16.0));
        for (start, end) in [(head, tip), (tip, head)] {
            let mut model = Model::new(grid);
            // (at a rake it is no column by itself: a pile because it was made one)
            let mut e = Element::in_project(&grid, "Pile", Some("ground".into()), Shape::Linear(LinearDef { start, end, profile: ProfileDef::Circle { diameter: 0.3 }, roll: 0.0, role: Default::default() }));
            e.kind_data.pile_mut().number = Some(1);
            model.add(e).unwrap();
            let found = piles(&model, "ground", 0.0, 0.0);
            assert_eq!((found[0].at, found[0].head, found[0].tip), (head.truncate(), -1.0, -16.0));
            // three aside over fifteen down
            assert!((found[0].length - 234f64.sqrt()).abs() < 1e-9);
        }
    }

    #[test]
    fn piles_are_the_columns_under_their_level_numbered_row_by_row() {
        let piles = piles(&model(), "ground", 0.0, 0.0);
        let found: Vec<(u64, f64, f64)> = piles.iter().map(|p| (p.number, p.at.x, p.at.y)).collect();
        assert_eq!(found, [(1, 0.0, 5.0), (2, 6.0, 5.02), (3, 0.0, 0.0), (4, 6.0, 0.0)]);
        assert_eq!((piles[0].head, piles[0].tip, piles[0].profile.as_str(), piles[0].grade.as_deref()), (-0.93, -18.93, "Ø300", Some("C35/45")));
        // of another level: none
        assert!(super::piles(&model(), "first", 3.0, 0.0).is_empty());
        // a short post between a floor and the beam under it is a column
        let grid = TileGrid::default();
        let mut posts = Model::new(grid);
        posts.add(Element::in_project(&grid, "Column", Some("first".into()), Shape::Linear(LinearDef { start: DVec3::new(0.0, 0.0, 2.4), end: DVec3::new(0.0, 0.0, 2.98), profile: ProfileDef::steel("HEM 180").unwrap(), roll: 0.0, role: Default::default() }))).unwrap();
        assert!(super::piles(&posts, "first", 3.0, 0.0).is_empty());
        // nor is a column of a whole storey that hangs under its level and stands on the one below
        posts.add(Element::in_project(&grid, "Column", Some("first".into()), Shape::Linear(LinearDef { start: DVec3::new(4.0, 0.0, -0.3), end: DVec3::new(4.0, 0.0, 2.7), profile: ProfileDef::Rectangle { width: 0.4, height: 0.4 }, roll: 0.0, role: Default::default() }))).unwrap();
        assert!(super::piles(&posts, "first", 3.0, -0.3).is_empty());
        assert_eq!(super::piles(&posts, "first", 3.0, 0.0).len(), 1);
    }

    #[test]
    fn a_pile_with_a_type_is_a_pile_before_it_has_a_number() {
        let grid = TileGrid::default();
        let mut model = Model::new(grid);
        // two piles given a type and a zone, none a number: 18 m and 14.5 m, the second lower in the drawing
        for (x, y, head, tip) in [(0.0, 5.0, -0.93, -18.93), (6.0, 0.0, -0.5, -15.0)] {
            let mut e = Element::in_project(&grid, "Pile", Some("ground".into()), Shape::Linear(LinearDef { start: DVec3::new(x, y, tip), end: DVec3::new(x, y, head), profile: ProfileDef::Circle { diameter: 0.3 }, roll: 0.0, role: Default::default() }));
            *e.kind_data.pile_data_mut() = bim_core::pile::PileData { kind: Some("precast-concrete".into()), ..Default::default() };
            model.add(e).unwrap();
        }
        let found = piles(&model, "ground", 0.0, 0.0);
        assert_eq!(found.iter().map(|p| (p.at.x, p.at.y, p.head, p.tip)).collect::<Vec<_>>(), [(0.0, 5.0, -0.93, -18.93), (6.0, 0.0, -0.5, -15.0)]);
    }

    #[test]
    fn a_structural_plan_labels_its_beams_and_columns_and_numbers_its_piles() {
        let notes = tags(&model(), &bim_library::Library::starter(), "ground", 0.0, 100.0, "b.k.");
        let text = |t: &str| notes.iter().find(|n| n.text == t).unwrap_or_else(|| panic!("{t}: {:?}", notes.iter().map(|n| &n.text).collect::<Vec<_>>()));
        // the foundation beam: over its line (0.2 to its side and a millimetre on paper), read from the foot
        let beam = text("400×500 C30/37 b.k. -430");
        assert!((beam.at[0] - 3.0).abs() < 1e-9 && (beam.at[1] - 0.3).abs() < 1e-9 && beam.angle == 0.0 && beam.align == Align::Center, "{beam:?}");
        // the beam running up: read from the right, its text on its left
        let up = text("200×400 b.k. +2800");
        assert!((up.at[0] - 2.8).abs() < 1e-9 && (up.at[1] - 2.5).abs() < 1e-9 && (up.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9, "{up:?}");
        let column = text("HEA 200 S355");
        assert!((column.at[0] - 3.2).abs() < 1e-6 && column.align == Align::Left, "{column:?}");
        // the piles say their numbers, not what they are
        for number in ["1", "2", "3", "4"] {
            text(number);
        }
        // to the lower right of the pile, under its foot by the height of its letters
        let first = text("1");
        assert!((first.at[0] - 0.25).abs() < 1e-9 && (first.at[1] - (5.0 - 0.25 - 0.25)).abs() < 1e-9, "{first:?}");
        assert_eq!(notes.len(), 7);
        assert_eq!((to_level(0.0), to_level(-0.0004), to_level(2.8)), ("+0".to_string(), "+0".to_string(), "+2800".to_string()));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "requires a local issued IFCX fixture and an empty output folder"]
    fn issued_piles_survive_project_revision() {
        use crate::app::App;
        use crate::loaders::{load_with, Progress, Source};
        use std::{path::PathBuf, sync::Arc};
        let source = PathBuf::from(std::env::var_os("PILE_TEST_IFCX").unwrap());
        let out = PathBuf::from(std::env::var_os("PILE_TEST_OUTPUT").unwrap());
        std::fs::create_dir(&out).expect("fresh output folder");
        let open = |path| {
            let mut app = App::default();
            app.set_model(Arc::new(load_with(&Source::File(path), &Progress::default()).unwrap()));
            app
        };
        let save = |app: &App, name: &str| {
            let bytes = crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document_now(), name).unwrap();
            let path = out.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let mut app = open(source);
        let issued = |app: &App| -> std::collections::BTreeMap<u64, ElementId> {
            app.modeller.model.iter().filter_map(|e| Some((e.pile_number()?, e.id))).collect()
        };
        let before = issued(&app);
        let (&highest, _) = before.last_key_value().unwrap();
        let (&first_number, &first_id) = before.first_key_value().unwrap();
        let placements = |app: &App, id: ElementId| -> Vec<[f64; 2]> {
            let mut positions = Vec::new();
            for p in app.document.plans() {
                for &(i, owner, _) in &p.pile_tags {
                    if owner == id.0 { positions.push(p.tags[i].at); }
                }
                for d in &p.dimensions {
                    for (anchor, point) in d.anchors.iter().zip([d.from, d.to]) {
                        if anchor.is_some_and(|a| a.element == id.0) { positions.push(point); }
                    }
                }
            }
            positions
        };
        let placed = placements(&app, first_id);
        assert!(placed.len() >= 3, "linked plan label, detail label and dimension endpoint");
        let model = &mut app.modeller.model;
        let mut moved = model.get(first_id).unwrap().clone();
        moved.translate(&model.grid, DVec3::new(0.125, -0.25, 0.0));
        model.replace(moved.clone()).unwrap();
        let added = model.add(moved.clone()).unwrap();
        app.show_modelled();
        let after = placements(&app, first_id);
        assert_eq!(after.len(), placed.len());
        for (before, after) in placed.iter().zip(&after) {
            assert!((after[0] - before[0] - 0.125).abs() < 1e-6);
            assert!((after[1] - before[1] + 0.25).abs() < 1e-6);
        }
        assert_eq!(issued(&app)[&first_number], first_id);
        assert_eq!(issued(&app)[&(highest + 1)], added);
        app.modeller.model.remove(added);
        app.show_modelled();
        let mut back = open(save(&app, "reopened.ifcx"));
        assert_eq!(issued(&back), before);
        assert_eq!(placements(&back, first_id), after);
        assert_eq!(back.modeller.model.get(first_id).unwrap(), &moved);
        let inserted = back.modeller.model.add(moved).unwrap();
        back.show_modelled();
        assert_eq!(issued(&back)[&(highest + 2)], inserted);
        let count = before.len() + 1;
        let schedule = back.schedules.iter().find(|s| s.name == back.modeller.pile_schedule).unwrap();
        assert_eq!(schedule.rows.len(), count);
        let sheet_table = back.document.plans().iter().find(|p| p.drawing.as_deref() == Some("pile-schedule")).unwrap();
        let rows = sheet_table.presentation["legend"]["rows"].as_array().unwrap();
        assert_eq!(rows.iter().filter_map(|row| row["count"].as_u64()).sum::<u64>(), count as u64);
        assert!(!sheet_table.tags.iter().any(|n| n.text == "X (m)"));
        let baseline = open(save(&open(std::env::var_os("PILE_TEST_IFCX").unwrap().into()), "issued.ifcx"));
        assert_eq!(issued(&baseline), before);
        let mut baseline = baseline;
        let sheets: Vec<_> = baseline.document.sheets().iter().map(|s| (s.path.clone(), s.number.clone())).collect();
        for (index, (path, number)) in sheets.iter().enumerate() {
            baseline.open_doc_sheet(path);
            baseline.export_shown_to(&out.join(format!("sheet-{}.pdf", index + 1))).unwrap();
            eprintln!("exported {}: {}", index + 1, number);
        }
        eprintln!("{} issued piles; retained {}, deleted {}, next {}", before.len(), first_number, highest + 1, highest + 2);
    }

    #[test]
    #[ignore = "requires a local copy of a registered pile project with an office renvooi"]
    fn issued_pile_legend_renvooi_is_native_and_uses_its_authored_levels() {
        use crate::app::App;
        use crate::loaders::{Source, load_with, Progress};
        use std::sync::Arc;
        let source=Source::File(std::env::var_os("PILE_RENVOOI_IFCX").unwrap().into());
        let mut app=App::default();
        app.set_model(Arc::new(load_with(&source,&Progress::default()).unwrap()));
        let plan=app.document.plans().iter().find(|p| p.presentation["legend"]["layout"]=="pile-renvooi").unwrap();
        assert!(plan.lines.is_empty() && plan.fills.is_empty());
        assert!(plan.symbols.len()<200 && plan.symbol_fills.len()==3);
        let text:Vec<_>=plan.notes.iter().chain(&plan.tags).map(|n|n.text.as_str()).collect();
        assert_eq!(text.iter().filter(|&&s|s=="Renvooi prefab betonpalen").count(),1);
        for phrase in ["+3,80 m","paalkop +1,70 m NAP","puntniveau -2,30 m NAP","Schacht","403 *","−2100"] {
            assert!(text.iter().any(|s|s.eq_ignore_ascii_case(phrase)), "{phrase}");
        }
        assert!(text.iter().any(|s|s.starts_with("Sondeerrapport:") && s.contains("DKM19")));
        assert!(text.iter().any(|s|s.starts_with("Funderingsadvies:") && s.contains("VK290")));
        assert!(plan.notes.iter().any(|n|n.text.contains("vóór") && n.face.color.is_some()));
        let view=plan.path.clone();
        let saved=crate::export::to_bytes(app.model.as_ref().unwrap(),&app.document_now(),"renvooi.ifcx").unwrap();
        let mut back=App::default();
        back.set_model(Arc::new(load_with(&Source::Bytes{name:"renvooi.ifcx".into(),data:Arc::new(saved)},&Progress::default()).unwrap()));
        let reopened=back.document.plan(&view).unwrap();
        assert_eq!(reopened.presentation["legend"],plan.presentation["legend"]);
        assert_eq!(reopened.tags,plan.tags);
        let sheet=back.document.sheets().iter().find(|s|s.views.iter().any(|v|v.plan==view)).unwrap().path.clone();
        back.open_doc_sheet(&sheet);
        let drawing=back.drawing_to_export().unwrap();
        assert!(drawing.texts.iter().any(|t|t.text=="403 *"));
    }

}
