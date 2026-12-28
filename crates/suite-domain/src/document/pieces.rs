//! What is drawn on a view taken as pieces: a line or a shape with its line type, lifted off one
//! view and laid on another (copy and paste), broken in two, or kept with others as one group.
//!
//! A group is a run of the view's lines, as a shape is; the shapes in it stay what they are. It is
//! written with the view (`line_groups`: first line, how many, and the id of the component of the
//! library it is, where it is one), so a program that knows no groups
//! still draws every line and shape.

use super::*;
use std::ops::Range;

/// The key of a view's presentation that holds its groups.
pub(super) const LINE_GROUPS: &str = "line_groups";

/// Lines drawn on a view that are one thing: a line alone, a shape, or a group with its shapes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Piece {
    pub lines: Vec<[[f64; 2]; 2]>,
    /// The shapes in it, counted from its own first line.
    pub shapes: Vec<Shape>,
    /// The line type of each line; empty when none holds one.
    pub types: Vec<Option<String>>,
    /// Whether it is a group.
    pub group: bool,
    /// The component of the library a group is (its id).
    pub of: Option<String>,
}

/// What was copied off a drawing, to lay on it again or on another.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DrawnClip {
    pub pieces: Vec<Piece>,
    pub notes: Vec<Note>,
    pub dimensions: Vec<Dimension>,
    pub signs: Vec<Value>,
    pub fills: Vec<Fill>,
}

/// Where what was laid on a view is now: the first line of each piece, and the places of the rest
/// among the view's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Laid {
    pub lines: Vec<usize>,
    pub notes: Vec<usize>,
    pub dimensions: Vec<usize>,
    pub signs: Vec<usize>,
    pub fills: Vec<usize>,
}

/// The component `id` of the library as it is laid on a drawing: its lines, arcs and hatches in
/// metres, its lower left corner at the origin, and the faces it fills as regions, as one group. None without
/// a drawing of it.
pub fn component_piece(id: &str) -> Option<Piece> {
    let mut piece = component_outline(id)?;
    for fill in &bim_library::component::drawing(id)?.fills {
        let first = piece.lines.len();
        let metres: Vec<[f64; 2]> = fill.iter().map(|q| q.map(|v| v / 1000.0)).collect();
        let side = |k: usize| [metres[k % metres.len()], metres[(k + 1) % metres.len()]];
        // (the seam to a hole runs there and back: it holds the outline together and is no line
        // to see, so it is drawn without length)
        let seam = |[a, b]: [[f64; 2]; 2]| (0..metres.len()).any(|k| side(k) == [b, a]);
        piece.lines.extend((0..metres.len()).map(side).map(|s| if seam(s) { [s[0], s[0]] } else { s }));
        piece.shapes.push(Shape { kind: ShapeKind::Region, first, count: metres.len() });
    }
    Some(piece)
}

/// A component as [`component_piece`], without the faces it fills: for what draws its lines alone.
pub fn component_outline(id: &str) -> Option<Piece> {
    let drawing = bim_library::component::drawing(id)?;
    let mut piece = Piece { group: true, of: Some(id.to_string()), ..Piece::default() };
    let mut put = |points: &[[f64; 2]], kind: ShapeKind| {
        let first = piece.lines.len();
        let metres = |q: [f64; 2]| q.map(|v| v / 1000.0);
        piece.lines.extend(points.windows(2).filter(|w| w[0] != w[1]).map(|w| [metres(w[0]), metres(w[1])]));
        let count = piece.lines.len() - first;
        if count > 1 {
            piece.shapes.push(Shape { kind, first, count });
        }
    };
    for run in &drawing.lines {
        put(run, ShapeKind::Polyline);
    }
    for arc in &drawing.arcs {
        // (as fine as a circle drawn by hand; the screen draws it round)
        let sweep = arc.sweep();
        put(&arc.points((sweep / 2.0).min(7.5)), if sweep >= 360.0 { ShapeKind::Circle } else { ShapeKind::Arc });
    }
    piece.lines.extend(drawing.hatch.iter().map(|l| l.map(|q| q.map(|v| v / 1000.0))));
    (!piece.lines.is_empty()).then_some(piece)
}

impl DrawnClip {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl Document {
    /// Lays `clip` on a view, moved by `by` metres. A dimension measures what it measured and
    /// holds on to nothing; a level mark says the height it comes to stand at, and needs a view
    /// that has heights.
    pub fn lay_clip(&mut self, view: &str, clip: &DrawnClip, by: [f64; 2]) -> Laid {
        let mut laid = Laid::default();
        if self.view_notes(view).is_none() || !by.iter().all(|v| v.is_finite()) {
            return laid;
        }
        let map = |q: [f64; 2]| [q[0] + by[0], q[1] + by[1]];
        for piece in &clip.pieces {
            laid.lines.extend(self.put_piece(view, piece, &map).map(|run| run.start));
        }
        let heights = self.plan(view).is_none();
        for note in clip.notes.iter().filter(|n| heights || !n.level) {
            let Some(notes) = self.notes_mut(view) else { break };
            let k = notes.len();
            notes.push(Note { rule: None, ..note.clone() });
            self.move_note(view, k, map(note.at));
            laid.notes.push(k);
        }
        for dimension in &clip.dimensions {
            let mut copy = dimension.clone();
            copy.let_go();
            copy.shift(by);
            let Some((all, _)) = self.marks_mut(view) else { break };
            all.push(copy);
            laid.dimensions.push(all.len() - 1);
        }
        for sign in &clip.signs {
            laid.signs.extend(self.add_sign(view, crate::signs::edit::mapped(sign, &map)));
        }
        for fill in &clip.fills {
            let mut fill = fill.clone();
            fill.loops.iter_mut().flatten().for_each(|q| *q = map(*q));
            let fills = match self.plans.iter_mut().find(|p| p.path == view) {
                Some(plan) => &mut plan.fills,
                None => match self.sections.iter_mut().find(|s| s.path == view) {
                    Some(section) => &mut section.fills,
                    None => break,
                },
            };
            fills.push(fill);
            laid.fills.push(fills.len() - 1);
        }
        laid
    }

    /// The groups of a view's lines: the run of each, in no order.
    pub fn line_groups(&self, view: &str) -> Vec<Range<usize>> {
        self.groups_held(view).into_iter().map(|(run, _)| run).collect()
    }

    /// The groups of a view's lines, each with the component it is.
    fn groups_held(&self, view: &str) -> Vec<(Range<usize>, Option<String>)> {
        let total = self.view_lines(view).len() as u64;
        let read = |g: &Value| {
            let (first, count) = (g.get(0)?.as_u64()?, g.get(1)?.as_u64()?);
            let end = first.checked_add(count).filter(|end| count > 1 && *end <= total)?;
            Some((first as usize..end as usize, g.get(2).and_then(Value::as_str).map(str::to_string)))
        };
        self.view_presentation(view)[LINE_GROUPS].as_array().into_iter().flatten().filter_map(read).collect()
    }

    /// The component of the library line `index` of a view is part of: its id.
    pub fn component_of(&self, view: &str, index: usize) -> Option<String> {
        self.groups_held(view).into_iter().find(|(run, _)| run.contains(&index))?.1
    }

    fn set_line_groups(&mut self, view: &str, groups: &[(Range<usize>, Option<String>)]) {
        let mut all = self.view_presentation(view).clone();
        if !all.is_object() {
            all = json!({});
        }
        if groups.is_empty() {
            all.as_object_mut().map(|all| all.remove(LINE_GROUPS));
        } else {
            all[LINE_GROUPS] = groups.iter().map(|(g, of)| of.as_ref().map_or_else(|| json!([g.start, g.len()]), |of| json!([g.start, g.len(), of]))).collect();
        }
        self.set_view_presentation(view, all);
    }

    /// The groups after a change of the lines: each goes where `to` says, or away.
    pub(super) fn move_line_groups(&mut self, view: &str, to: impl Fn(Range<usize>) -> Option<Range<usize>>) {
        let before = self.groups_held(view);
        if before.is_empty() {
            return;
        }
        let after: Vec<_> = before.iter().cloned().filter_map(|(run, of)| Some((to(run)?, of))).collect();
        if after != before {
            self.set_line_groups(view, &after);
        }
    }

    /// The group line `index` of a view is in.
    pub fn line_group_of(&self, view: &str, index: usize) -> Option<Range<usize>> {
        self.line_groups(view).into_iter().find(|g| g.contains(&index))
    }

    /// The shape line `index` of a view is part of, also within a group.
    pub fn inner_shape_of(&self, view: &str, index: usize) -> Option<Shape> {
        self.view_shapes(view).iter().find(|s| s.run().contains(&index)).copied()
    }

    /// What line `index` of a view is one thing with, to lay down elsewhere.
    pub fn view_piece(&self, view: &str, index: usize) -> Option<Piece> {
        let (run, kind) = self.shape_of(view, index);
        let lines = self.view_lines(view).get(run.clone())?.to_vec();
        let shapes = self.view_shapes(view).iter().filter(|s| s.first >= run.start && s.run().end <= run.end).map(|s| Shape { first: s.first - run.start, ..*s }).collect();
        let mut types: Vec<Option<String>> = run.clone().map(|k| self.held_line_type(view, k)).collect();
        if types.iter().all(Option::is_none) {
            types.clear();
        }
        let group = kind == Some(ShapeKind::Group);
        Some(Piece { lines, shapes, types, group, of: self.component_of(view, index).filter(|_| group) })
    }

    /// Lays `piece` on a view after its other lines, each point where `map` puts it. Gives the run
    /// of its lines; none when there is no such view or a point is nowhere.
    pub fn put_piece(&mut self, view: &str, piece: &Piece, map: &dyn Fn([f64; 2]) -> [f64; 2]) -> Option<Range<usize>> {
        let mapped: Vec<[[f64; 2]; 2]> = piece.lines.iter().map(|l| [map(l[0]), map(l[1])]).collect();
        if mapped.is_empty() || !mapped.iter().flatten().flatten().all(|v| v.is_finite()) {
            return None;
        }
        let (own, shapes) = self.drawn_mut(view)?;
        let run = own.len()..own.len() + mapped.len();
        own.extend(mapped);
        shapes.extend(piece.shapes.iter().map(|s| Shape { first: s.first + run.start, ..*s }));
        if !piece.types.is_empty() {
            if let Some(held) = self.line_types_mut(view) {
                held.resize(run.start, None);
                held.extend(piece.types.iter().cloned());
            }
        }
        if piece.group {
            let mut groups = self.groups_held(view);
            groups.push((run.clone(), piece.of.clone()));
            self.set_line_groups(view, &groups);
        }
        Some(run)
    }

    /// Makes one group of what the lines `picked` of a view are part of. A group picked goes up in
    /// the new one. Gives its first line; none (and nothing changes) for fewer than two things.
    pub fn group_view_lines(&mut self, view: &str, picked: &[usize]) -> Option<usize> {
        let mut runs: Vec<Range<usize>> = Vec::new();
        for k in picked.iter().copied().filter(|k| *k < self.view_lines(view).len()) {
            let run = self.shape_of(view, k).0;
            if !runs.contains(&run) {
                runs.push(run);
            }
        }
        if runs.len() < 2 {
            return None;
        }
        runs.sort_by_key(|run| run.start);
        let mut all = Piece { group: true, ..Piece::default() };
        for run in &runs {
            let piece = self.view_piece(view, run.start)?;
            let first = all.lines.len();
            all.shapes.extend(piece.shapes.iter().map(|s| Shape { first: s.first + first, ..*s }));
            all.types.resize(first, None);
            all.types.extend(piece.types);
            all.lines.extend(piece.lines);
        }
        all.types.resize(all.lines.len(), None);
        if all.types.iter().all(Option::is_none) {
            all.types.clear();
        }
        for run in runs.iter().rev() {
            self.remove_view_line(view, run.start);
        }
        self.put_piece(view, &all, &|q| q).map(|run| run.start)
    }

    /// Takes the part between `from` and `to` (points on or beside it) out of what line `index` of
    /// a view is part of: a line leaves two, a closed outline opens there. A group lets go of what
    /// is broken in it first. False, and nothing changes, for a round shape and where nothing
    /// would go or nothing would stay.
    pub fn break_view_line(&mut self, view: &str, index: usize, from: [f64; 2], to: [f64; 2]) -> bool {
        let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6;
        let shape = self.inner_shape_of(view, index);
        if shape.is_some_and(|s| !matches!(s.kind, ShapeKind::Polyline | ShapeKind::Rectangle)) {
            return false;
        }
        let run = shape.map_or(index..index + 1, |s| s.run());
        let Some(lines) = self.view_lines(view).get(run.clone()).map(<[_]>::to_vec) else { return false };
        // where on the run a point is: the line nearest to it, and how far along that
        let place = |p: [f64; 2]| {
            let on = |k: usize| {
                let [a, b] = lines[k];
                let t = bim_core::predicates::along_segment(p, a, b);
                let at = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                ((at[0] - p[0]).hypot(at[1] - p[1]), k, t, at)
            };
            (0..lines.len()).map(on).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, k, t, at)| (k, t, at))
        };
        let (Some(mut a), Some(mut b)) = (place(from), place(to)) else { return false };
        if (b.0, b.1) < (a.0, a.1) {
            std::mem::swap(&mut a, &mut b);
        }
        if near(a.2, b.2) {
            return false;
        }
        let mut before: Vec<[f64; 2]> = lines[..=a.0].iter().map(|l| l[0]).chain([a.2]).collect();
        let mut after: Vec<[f64; 2]> = std::iter::once(b.2).chain(lines[b.0..].iter().map(|l| l[1])).collect();
        before.dedup_by(|p, q| near(*p, *q));
        after.dedup_by(|p, q| near(*p, *q));
        let closed = lines.len() > 1 && near(lines[0][0], lines[lines.len() - 1][1]);
        let mut left: Vec<Vec<[f64; 2]>> = Vec::new();
        if closed && before.len() > 1 && after.len() > 1 {
            // round the back: from the end of the gap on to its start
            after.extend(before.drain(1..));
            left.push(after);
        } else {
            left.extend([before, after].into_iter().filter(|chain| chain.len() > 1));
        }
        if left.is_empty() {
            return false;
        }
        let ty = self.held_line_type(view, index);
        if let Some(group) = self.line_group_of(view, index) {
            self.move_line_groups(view, |g| (g != group).then_some(g));
        }
        self.remove_view_line(view, index);
        for chain in left {
            let lines: Vec<[[f64; 2]; 2]> = chain.windows(2).map(|w| [w[0], w[1]]).collect();
            let shapes = if lines.len() > 1 { vec![Shape { kind: ShapeKind::Polyline, first: 0, count: lines.len() }] } else { Vec::new() };
            let types = if ty.is_some() { vec![ty.clone(); lines.len()] } else { Vec::new() };
            self.put_piece(view, &Piece { lines, shapes, types, ..Piece::default() }, &|q| q);
        }
        true
    }

    /// The texts of a view that were typed on it (a level mark says its height, which is not
    /// typed) with `find` in them: how many. An empty view: those of every view.
    pub fn texts_with(&self, view: Option<&str>, find: &Find) -> usize {
        self.typed_texts(view).iter().map(|t| find.count(t)).sum()
    }

    fn typed_texts(&self, view: Option<&str>) -> Vec<String> {
        let paths = self.view_paths(view);
        let mut texts = Vec::new();
        for path in &paths {
            texts.extend(self.view_notes(path).into_iter().flatten().filter(|n| !n.level).map(|n| n.text.clone()));
            for sign in self.view_signs(path) {
                match &sign["text"] {
                    Value::String(t) => texts.push(t.clone()),
                    Value::Array(all) => texts.extend(all.iter().filter_map(Value::as_str).map(str::to_string)),
                    _ => {}
                }
            }
        }
        texts
    }

    fn view_paths(&self, view: Option<&str>) -> Vec<String> {
        match view {
            Some(view) => vec![view.to_string()],
            None => self.plans.iter().map(|p| p.path.clone()).chain(self.sections.iter().map(|s| s.path.clone())).collect(),
        }
    }

    /// Writes `by` for `find` in the texts typed on a view (none: on every view). A text of which
    /// nothing would be left stays as it is. How many times it did.
    pub fn replace_texts(&mut self, view: Option<&str>, find: &Find, by: &str) -> usize {
        let mut done = 0;
        for path in self.view_paths(view) {
            let notes: Vec<(usize, String)> = self.view_notes(&path).into_iter().flatten().enumerate().filter(|(_, n)| !n.level).map(|(k, n)| (k, n.text.clone())).collect();
            for (k, text) in notes {
                let (now, times) = find.replaced(&text, by);
                if times > 0 && self.set_note_text(&path, k, &now) {
                    done += times;
                }
            }
            for (k, mut sign) in self.view_signs(&path).to_vec().into_iter().enumerate() {
                let mut times = 0;
                let mut one = |v: &mut Value| {
                    if let Some(text) = v.as_str() {
                        let (now, n) = find.replaced(text, by);
                        if n > 0 && !now.trim().is_empty() {
                            *v = now.into();
                            times += n;
                        }
                    }
                };
                match &mut sign["text"] {
                    Value::Array(all) => all.iter_mut().for_each(&mut one),
                    text => one(text),
                }
                if times > 0 && self.set_sign(&path, k, sign) {
                    done += times;
                }
            }
        }
        done
    }
}

/// What is looked for in the texts of a drawing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Find {
    pub text: String,
    /// Whether capitals and small letters differ.
    pub case: bool,
}

impl Find {
    /// Where it is in `text`, one after the other: the bytes of each.
    fn places(&self, text: &str) -> Vec<Range<usize>> {
        let same = |a: char, b: char| a == b || !self.case && a.to_lowercase().eq(b.to_lowercase());
        let mut out = Vec::new();
        let mut at = 0;
        while at < text.len() && !self.text.is_empty() {
            let mut there = text[at..].char_indices();
            let mut end = at;
            let hit = self.text.chars().all(|want| {
                there.next().is_some_and(|(k, c)| {
                    end = at + k + c.len_utf8();
                    same(c, want)
                })
            });
            if hit {
                out.push(at..end);
                at = end;
            } else {
                at += text[at..].chars().next().map_or(1, char::len_utf8);
            }
        }
        out
    }

    pub fn count(&self, text: &str) -> usize {
        self.places(text).len()
    }

    /// `text` with `by` for each, and how many there were.
    pub fn replaced(&self, text: &str, by: &str) -> (String, usize) {
        let places = self.places(text);
        let mut out = String::with_capacity(text.len());
        let mut from = 0;
        for run in &places {
            out.push_str(&text[from..run.start]);
            out.push_str(by);
            from = run.end;
        }
        out.push_str(&text[from..]);
        (out, places.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn() -> (Document, String) {
        let mut d = Document::default();
        d.add_level("Ground", 0.0).unwrap();
        let level = d.levels()[0].path.clone();
        let view = d.add_plan(&level).expect("a plan");
        (d, view)
    }

    /// The same project, as it comes back from its file.
    fn again(d: &Document) -> Document {
        let nodes: Vec<(String, Value)> = d.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
        // (with its level alone: a view there already is not read again)
        let mut back = Document::default();
        back.add_level("Ground", 0.0).unwrap();
        back.adopt_ifcx(&nodes);
        back
    }

    #[test]
    fn a_component_of_the_library_is_laid_as_one_thing_that_knows_what_it_is() {
        let id = "gen-betonanker-m10";
        let piece = component_piece(id).expect("the anchor");
        let (mut d, view) = drawn();
        let run = d.put_piece(&view, &piece, &|q| [q[0] + 1.0, q[1] + 2.0]).unwrap();
        // 145 by 10 mm, from where it was put
        let points: Vec<[f64; 2]> = d.view_lines(&view).iter().flatten().copied().collect();
        let most = points.iter().fold([f64::MIN; 2], |m, q| [m[0].max(q[0]), m[1].max(q[1])]);
        assert!((most[0] - 1.145).abs() < 1e-9 && (most[1] - 2.01).abs() < 1e-9, "{most:?}");
        assert_eq!((d.shape_of(&view, run.end - 1), d.component_of(&view, 0).as_deref()), ((run.clone(), Some(ShapeKind::Group)), Some(id)));
        // copied, and read back from its file, it is still that component; made loose it is lines
        let copy = d.view_piece(&view, 0).unwrap();
        let second = d.put_piece(&view, &copy, &|q| [q[0], q[1] + 1.0]).unwrap();
        assert_eq!(again(&d).component_of(&view, second.start).as_deref(), Some(id));
        d.explode_view_shape(&view, 0);
        assert_eq!((d.component_of(&view, 0), d.component_of(&view, second.start).as_deref()), (None, Some(id)));
        // a face it fills lies in the group as a region, closed, and stays one in the file
        let angle = bim_library::component::items().find(|c| bim_library::component::drawing(&c.component.id).is_some_and(|d| !d.fills.is_empty())).unwrap();
        let (filled, bare) = (component_piece(&angle.component.id).unwrap(), component_outline(&angle.component.id).unwrap());
        let regions = |p: &Piece| p.shapes.iter().filter(|s| s.kind == ShapeKind::Region).cloned().collect::<Vec<_>>();
        assert!(!regions(&filled).is_empty() && regions(&bare).is_empty() && filled.lines.starts_with(&bare.lines));
        let run = &filled.lines[regions(&filled)[0].run()];
        assert_eq!(run[0][0], run[run.len() - 1][1]);
        let third = d.put_piece(&view, &filled, &|q| [q[0], q[1] + 3.0]).unwrap();
        let back = again(&d).view_piece(&view, third.start).unwrap();
        assert_eq!((back.lines.len(), &back.shapes, regions(&back)), (filled.lines.len(), &filled.shapes, regions(&filled)));
        // (a file keeps a point to less than a millionth of a millimetre)
        let there = d.view_piece(&view, third.start).unwrap();
        assert!(back.lines.iter().flatten().flatten().zip(there.lines.iter().flatten().flatten()).all(|(a, b)| (a - b).abs() < 1e-9));
        // the seam that joins the hole of a tube to its outline is not drawn
        let tube = component_piece("gen-kokerprofiel-80x80x5").unwrap();
        let wall = &tube.lines[regions(&tube)[0].run()];
        assert_eq!(wall.iter().filter(|l| l[0] == l[1]).count(), 2, "there and back");
        assert!(wall.iter().all(|l| !wall.contains(&[l[1], l[0]]) || l[0] == l[1]));
        // every drawing of the library lies as it says: its arcs are arcs
        for c in bim_library::component::items() {
            let Some(piece) = component_piece(&c.component.id) else { continue };
            assert!(piece.lines.iter().flatten().flatten().all(|v| v.is_finite()), "{}", c.component.id);
            for s in piece.shapes.iter().filter(|s| matches!(s.kind, ShapeKind::Arc | ShapeKind::Circle)) {
                assert!(Circular::from_edges(&piece.lines[s.run()]).is_some(), "{}", c.component.id);
            }
        }
    }

    fn square(at: f64) -> Vec<[[f64; 2]; 2]> {
        let c = [[at, 0.0], [at + 1.0, 0.0], [at + 1.0, 1.0], [at, 1.0]];
        (0..4).map(|k| [c[k], c[(k + 1) % 4]]).collect()
    }

    #[test]
    fn a_group_is_picked_copied_and_removed_as_one_and_keeps_its_shapes() {
        let (mut d, v) = drawn();
        d.add_view_lines(&v, &[[[9.0, 9.0], [9.0, 8.0]], [[5.0, 0.0], [6.0, 0.0]]]);
        d.add_view_shape(&v, ShapeKind::Rectangle, &square(0.0));
        assert_eq!(d.group_view_lines(&v, &[1]), None, "one thing is no group");
        let first = d.group_view_lines(&v, &[3, 1]).unwrap();
        assert_eq!((first, d.shape_of(&v, 4)), (1, (1..6, Some(ShapeKind::Group))));
        assert_eq!(d.view_shapes(&v), [Shape { kind: ShapeKind::Rectangle, first: 2, count: 4 }]);
        // a copy is a group with a rectangle of its own
        let copy = d.map_view_lines(&v, 1..6, true, &|q| [q[0] + 10.0, q[1]]).unwrap();
        assert_eq!((copy.clone(), d.shape_of(&v, 8)), (6..11, (6..11, Some(ShapeKind::Group))));
        assert_eq!(d.view_shapes(&v).len(), 2);
        // the file has it, and what was before it goes without it
        let mut back = again(&d);
        assert_eq!(back.shape_of(&v, 7), (6..11, Some(ShapeKind::Group)));
        assert!(back.remove_view_line(&v, 0));
        assert_eq!((back.shape_of(&v, 0).0, back.shape_of(&v, 9).0), (0..5, 5..10));
        // removed whole; made loose, the rectangle is still one
        assert!(d.remove_view_line(&v, 7));
        assert_eq!((d.view_lines(&v).len(), d.view_shapes(&v).len()), (6, 1));
        assert!(d.explode_view_shape(&v, 1));
        assert_eq!((d.shape_of(&v, 1), d.shape_of(&v, 3)), ((1..2, None), (2..6, Some(ShapeKind::Rectangle))));
    }

    #[test]
    fn a_group_goes_along_when_a_shape_before_it_gets_more_lines() {
        let (mut d, v) = drawn();
        d.add_view_lines(&v, &[[[9.0, 9.0], [9.0, 8.0]], [[5.0, 0.0], [6.0, 0.0]]]);
        d.add_view_shape(&v, ShapeKind::Rectangle, &square(0.0));
        d.group_view_lines(&v, &[3, 1]).unwrap();
        assert!(d.set_shape_lines(&v, 0, vec![[[9.0, 9.0], [9.0, 8.5]], [[9.0, 8.5], [9.0, 8.0]]]));
        assert_eq!((d.shape_of(&v, 2), d.view_shapes(&v)[0].first), ((2..7, Some(ShapeKind::Group)), 3));
        // what is in a group is not changed through one of its lines
        let before = d.view_lines(&v).to_vec();
        assert!(!d.set_shape_lines(&v, 4, vec![[[0.0, 0.0], [1.0, 0.0]]]));
        assert_eq!(d.view_lines(&v), before);
    }

    #[test]
    fn a_line_and_an_outline_break_between_two_points() {
        let (mut d, v) = drawn();
        d.add_view_lines(&v, &[[[0.0, 5.0], [10.0, 5.0]]]);
        assert!(!d.break_view_line(&v, 0, [4.0, 5.0], [4.0, 5.2]), "nothing between them");
        assert!(d.break_view_line(&v, 0, [6.0, 5.1], [4.0, 5.0]));
        assert_eq!(d.view_lines(&v), [[[0.0, 5.0], [4.0, 5.0]], [[6.0, 5.0], [10.0, 5.0]]]);
        // past its end: that part goes
        assert!(d.break_view_line(&v, 1, [8.0, 5.0], [12.0, 5.0]));
        assert_eq!(d.view_lines(&v)[1], [[6.0, 5.0], [8.0, 5.0]]);
        // a rectangle opens into one polyline round the gap
        let (mut d, v) = drawn();
        d.add_view_shape(&v, ShapeKind::Rectangle, &square(0.0));
        assert!(d.break_view_line(&v, 1, [1.0, 0.25], [1.0, 0.75]));
        assert_eq!(d.shape_of(&v, 0), (0..5, Some(ShapeKind::Polyline)));
        assert_eq!((d.view_lines(&v)[0][0], d.view_lines(&v)[4][1]), ([1.0, 0.75], [1.0, 0.25]));
        // a circle does not
        let at = |k: usize| {
            let turn = std::f64::consts::TAU * (k % 24) as f64 / 24.0;
            [turn.cos(), turn.sin()]
        };
        let round: Vec<[[f64; 2]; 2]> = (0..24).map(|k| [at(k), at(k + 1)]).collect();
        let first = d.view_lines(&v).len();
        d.add_view_shape(&v, ShapeKind::Circle, &round);
        assert!(!d.break_view_line(&v, first, [1.0, 0.0], [0.0, 1.0]));
    }

    #[test]
    fn a_clip_is_laid_beside_what_it_is_of_and_on_another_view() {
        let (mut d, v) = drawn();
        d.add_level("First", 3.0).unwrap();
        let above = d.levels()[1].path.clone();
        let other = d.add_plan(&above).expect("a plan");
        d.add_view_shape(&v, ShapeKind::Rectangle, &square(0.0));
        d.add_note(&v, [0.5, 0.5], "room");
        d.add_dimension(&v, [0.0, 0.0], [1.0, 0.0]);
        let mut clip = DrawnClip { pieces: vec![d.view_piece(&v, 2).unwrap()], notes: d.view_notes(&v).unwrap().to_vec(), dimensions: d.view_marks(&v).unwrap().0.to_vec(), ..DrawnClip::default() };
        assert!(!clip.is_empty() && DrawnClip::default().is_empty());
        clip.notes.push(Note { level: true, ..clip.notes[0].clone() });
        let laid = d.lay_clip(&v, &clip, [2.0, 0.0]);
        // (a floor plan has no heights: the level mark stays out)
        assert_eq!(laid, Laid { lines: vec![4], notes: vec![1], dimensions: vec![1], ..Laid::default() });
        assert_eq!((d.shape_of(&v, 5), d.view_lines(&v)[4][0]), ((4..8, Some(ShapeKind::Rectangle)), [2.0, 0.0]));
        assert_eq!((d.view_notes(&v).unwrap()[1].at, d.view_marks(&v).unwrap().0[1].from), ([2.5, 0.5], [2.0, 0.0]));
        let there = d.lay_clip(&other, &clip, [0.0, 0.0]);
        assert_eq!((there.lines, d.view_lines(&other)), (vec![0], &square(0.0)[..]));
        assert_eq!(d.lay_clip("nowhere", &clip, [0.0, 0.0]), Laid::default());
    }

    #[test]
    fn texts_are_found_and_replaced_on_one_view_or_on_all() {
        let find = Find { text: "wall".into(), case: false };
        assert_eq!(find.replaced("Wall and wall, WALLS", "beam"), ("beam and beam, beamS".into(), 3));
        assert_eq!(Find { case: true, ..find.clone() }.count("Wall and wall"), 1);
        assert_eq!(Find::default().count("anything"), 0);
        // letters of more than one byte, before it and in it
        assert_eq!(Find { text: "É".into(), case: false }.replaced("café é", "e"), ("cafe e".into(), 2));
        let (mut d, v) = drawn();
        d.add_level("First", 3.0).unwrap();
        let above = d.levels()[1].path.clone();
        let other = d.add_plan(&above).expect("a plan");
        assert!(d.add_note(&v, [0.0, 0.0], "Wall 100") && d.add_note(&v, [0.0, 1.0], "wall") && d.add_note(&other, [0.0, 0.0], "a wall"));
        assert_eq!((d.texts_with(Some(&v), &find), d.texts_with(None, &find)), (2, 3));
        assert_eq!(d.replace_texts(Some(&v), &find, "Floor"), 2);
        assert_eq!((d.view_notes(&v).unwrap()[0].text.as_str(), d.view_notes(&other).unwrap()[0].text.as_str()), ("Floor 100", "a wall"));
        // a text of which nothing would be left stays
        assert_eq!(d.replace_texts(None, &Find { text: "Floor".into(), case: true }, ""), 1);
        assert_eq!((d.view_notes(&v).unwrap()[0].text.as_str(), d.view_notes(&v).unwrap()[1].text.as_str()), (" 100", "Floor"));
    }
}
