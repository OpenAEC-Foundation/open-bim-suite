//! Blocks: lines and shapes kept once under a name and placed as often as asked.
//!
//! What a block is made of stands on a view of its own that shows nothing of the model (as a
//! legend does), about its base point at (0, 0): it is changed there with the tools every view
//! has, and is saved, renamed and taken back as any view. Where the block is placed its lines
//! and shapes are those of that view, kept together as a group (see `pieces`) that knows which
//! block it is and how it stands ([`Placed`]): so they are drawn, snapped to, moved, turned,
//! mirrored, copied and exported as any group, and read by a program that knows no blocks.
//! [`Document::follow_blocks`] draws every placement again as its block is now.

use super::pieces::Held;
use super::*;
use std::ops::Range;

/// Where a view says that it is what a block is made of: the number of the block.
pub(super) const BLOCK: &str = "block";
/// So many blocks may lie in one another.
const DEEPEST: usize = 8;

/// A block of the project.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub number: u32,
    pub name: String,
    /// The view it is made on.
    pub view: String,
}

/// Which block a group of lines is, and how it stands: where its base point came, and the points
/// 1 along its x and its y from there. So it is known turned, mirrored and scaled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub number: u32,
    pub frame: [[f64; 2]; 3],
}

impl Placed {
    fn standing(number: u32) -> Self {
        Placed { number, frame: [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]] }
    }

    /// Point `q` of the block where it stands here.
    fn point(&self, q: [f64; 2]) -> [f64; 2] {
        let [o, x, y] = self.frame;
        [0, 1].map(|i| o[i] + (x[i] - o[i]) * q[0] + (y[i] - o[i]) * q[1])
    }

    pub(super) fn mapped(&self, map: &dyn Fn([f64; 2]) -> [f64; 2]) -> Self {
        Placed { frame: self.frame.map(map), ..*self }
    }

    pub(super) fn read(v: &Value) -> Option<Self> {
        let point = |v: &Value| Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?]);
        let f = v.get("frame")?;
        Some(Placed { number: u32::try_from(v.get(BLOCK)?.as_u64()?).ok()?, frame: [point(f.get(0)?)?, point(f.get(1)?)?, point(f.get(2)?)?] })
    }

    pub(super) fn value(&self) -> Value {
        json!({ BLOCK: self.number, "frame": self.frame })
    }
}

impl Document {
    /// The blocks, by name.
    pub fn blocks(&self) -> Vec<Block> {
        let mut all: Vec<Block> = Vec::new();
        for p in self.plans() {
            // (a view copied from that of a block is no other block)
            if let Some(number) = self.block_of_view(&p.path).filter(|n| all.iter().all(|b| b.number != *n)) {
                all.push(Block { number, name: p.name.clone(), view: p.path.clone() });
            }
        }
        all.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.number.cmp(&b.number)));
        all
    }

    pub fn block(&self, number: u32) -> Option<Block> {
        self.blocks().into_iter().find(|b| b.number == number)
    }

    /// The block that is made on view `path`, when it is such a view.
    pub fn block_of_view(&self, path: &str) -> Option<u32> {
        u32::try_from(self.view_presentation(path)[BLOCK].as_u64()?).ok()
    }

    /// The placed blocks of a view: the run of the lines of each, and which it is.
    pub fn blocks_on(&self, view: &str) -> Vec<(Range<usize>, u32)> {
        self.groups_held(view).into_iter().filter_map(|g| Some((g.run, g.block?.number))).collect()
    }

    /// The placed block line `index` of a view is of.
    pub fn block_at(&self, view: &str, index: usize) -> Option<u32> {
        self.blocks_on(view).into_iter().find(|(run, _)| run.contains(&index)).map(|(_, n)| n)
    }

    fn drawing_views(&self) -> Vec<String> {
        self.plans().iter().map(|p| p.path.clone()).chain(self.sections().iter().map(|s| s.path.clone())).collect()
    }

    /// How often block `number` stands on the views.
    pub fn block_places(&self, number: u32) -> usize {
        self.drawing_views().iter().flat_map(|v| self.blocks_on(v)).filter(|(_, n)| *n == number).count()
    }

    /// The lines block `number` is made of, about its base point.
    pub fn block_lines(&self, number: u32) -> &[[[f64; 2]; 2]] {
        let view = self.plans().iter().find(|p| self.block_of_view(&p.path) == Some(number));
        view.map_or(&[], |p| self.view_lines(&p.path))
    }

    /// Block `number` as it is laid on a drawing, its base point at the origin.
    fn block_piece(&self, block: &Block) -> Piece {
        let lines = self.view_lines(&block.view).to_vec();
        let mut types: Vec<Option<String>> = (0..lines.len()).map(|k| self.held_line_type(&block.view, k)).collect();
        if types.iter().all(Option::is_none) {
            types.clear();
        }
        let mut shapes = self.view_shapes(&block.view).to_vec();
        shapes.sort_by_key(|s| s.first);
        Piece { lines, shapes, types, group: true, of: None, block: Some(Placed::standing(block.number)) }
    }

    /// Whether block `inner` stands in block `outer`, itself or in one that does.
    fn block_holds(&self, outer: u32, inner: u32, deep: usize) -> bool {
        outer == inner || deep == 0 || self.block(outer).is_some_and(|b| self.blocks_on(&b.view).into_iter().any(|(_, k)| self.block_holds(k, inner, deep - 1)))
    }

    /// Whether block `number` may stand on a view: not on what it is made of itself, nor on what
    /// a block in it is made of.
    pub fn block_fits(&self, view: &str, number: u32) -> bool {
        self.block_of_view(view).is_none_or(|own| !self.block_holds(number, own, DEEPEST))
    }

    /// Makes a block called `name` of the lines and shapes `picked` of a view, about `base`,
    /// and puts it there in their place. Its number and the place of its first line on the view;
    /// none when nothing was picked.
    pub fn make_block(&mut self, view: &str, picked: &[usize], base: [f64; 2], name: &str) -> Option<(u32, usize)> {
        let count = self.view_lines(view).len();
        let mut runs: Vec<Range<usize>> = picked.iter().filter(|k| **k < count).map(|k| self.shape_of(view, *k).0).collect();
        runs.sort_by_key(|r| r.start);
        runs.dedup();
        if runs.is_empty() || !base.iter().all(|v| v.is_finite()) {
            return None;
        }
        let pieces: Vec<Piece> = runs.iter().filter_map(|run| self.view_piece(view, run.start)).collect();
        let number = self.plans().iter().filter_map(|p| self.block_of_view(&p.path)).max().unwrap_or(0) + 1;
        let level = self.plan(view).map(|p| p.level.clone()).or_else(|| self.levels().first().map(|l| l.path.clone()))?;
        let scale = self.view_scale(view).unwrap_or(SHEET_SCALE);
        let made = self.add_empty_view(&level, name)?;
        self.set_view_scale(&made, scale);
        let mut shown = self.view_presentation(&made).clone();
        shown[BLOCK] = number.into();
        self.set_view_presentation(&made, shown);
        // (a group or a block picked is one in the new block too)
        for piece in &pieces {
            self.put_piece(&made, piece, &|q| [q[0] - base[0], q[1] - base[1]]);
        }
        self.fit_block(&made);
        for run in runs.iter().rev() {
            self.remove_view_line(view, run.start);
        }
        Some((number, self.place_block(view, number, base)?))
    }

    /// Puts block `number` on a view with its base point at `at`: the place of its first line.
    /// None when there is no such block, it is empty, or it does not fit there (see
    /// [`block_fits`](Self::block_fits)).
    pub fn place_block(&mut self, view: &str, number: u32, at: [f64; 2]) -> Option<usize> {
        if !self.block_fits(view, number) {
            return None;
        }
        let piece = self.block_piece(&self.block(number)?);
        self.put_piece(view, &piece, &|q| [q[0] + at[0], q[1] + at[1]]).map(|run| run.start)
    }

    /// Draws every placement again as its block is now, also those within other blocks. Whether
    /// any changed.
    pub fn follow_blocks(&mut self) -> bool {
        let blocks = self.blocks();
        if blocks.is_empty() {
            return false;
        }
        let views = self.drawing_views();
        let mut any = false;
        // (a block in a block has changed one round later)
        for _ in 0..=DEEPEST {
            let mut changed = false;
            for view in &views {
                for k in 0..self.groups_held(view).len() {
                    let Some(Held { run, block: Some(placed), .. }) = self.groups_held(view).into_iter().nth(k) else { continue };
                    let Some(block) = blocks.iter().find(|b| b.number == placed.number) else { continue };
                    // (one that was pasted on what it is made of stays as it is: it would never end)
                    if !self.block_fits(view, placed.number) {
                        continue;
                    }
                    let mut now = self.block_piece(block);
                    now.lines.iter_mut().flatten().for_each(|q| *q = placed.point(*q));
                    // (what is emptied to be drawn anew leaves its placements for the time being)
                    if now.lines.is_empty() || !now.lines.iter().flatten().flatten().all(|v| v.is_finite()) {
                        continue;
                    }
                    let there = self.view_piece(view, run.start).unwrap_or_default();
                    if there.lines != now.lines || there.shapes != now.shapes || there.types != now.types {
                        self.swap_group(view, run, now);
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
            any = true;
        }
        for block in blocks {
            self.fit_block(&block.view);
        }
        any
    }

    /// Puts the lines, shapes and line types of `piece` in place of those of the group `run` of a
    /// view, which stays the group it was; what comes after it keeps its lines.
    fn swap_group(&mut self, view: &str, run: Range<usize>, piece: Piece) {
        let (was, now) = (run.len(), piece.lines.len());
        // (read while the lines they count are there, written when the new ones are)
        let mut groups = self.groups_held(view);
        for g in &mut groups {
            if g.run == run {
                g.run.end = run.start + now;
            } else if g.run.start >= run.end {
                g.run = g.run.start + now - was..g.run.end + now - was;
            }
        }
        let Some((own, shapes)) = self.drawn_mut(view) else { return };
        let total = own.len();
        own.splice(run.clone(), piece.lines);
        shapes.retain(|s| s.first < run.start || s.first >= run.end);
        shapes.iter_mut().filter(|s| s.first >= run.end).for_each(|s| s.first = s.first + now - was);
        shapes.extend(piece.shapes.iter().map(|s| Shape { first: s.first + run.start, ..*s }));
        shapes.sort_by_key(|s| s.first);
        if let Some(held) = self.line_types_mut(view).filter(|held| !piece.types.is_empty() || held.len() > run.start) {
            held.resize(total, None);
            let mut types = piece.types;
            types.resize(now, None);
            held.splice(run.clone(), types);
        }
        self.set_line_groups(view, &groups);
    }

    /// Room on the view of a block to draw beside what it has: its own size about it, half a
    /// metre at least. What reaches further takes the room along.
    fn fit_block(&mut self, view: &str) {
        let (mut lo, mut hi) = ([0.0f64; 2], [0.0f64; 2]);
        for q in self.view_lines(view).iter().flatten() {
            for i in 0..2 {
                (lo[i], hi[i]) = (lo[i].min(q[i]), hi[i].max(q[i]));
            }
        }
        let room = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(0.5);
        let enough = |crop: ([f64; 2], [f64; 2])| (0..2).all(|i| crop.0[i] <= lo[i] - room * 0.25 && crop.1[i] >= hi[i] + room * 0.25);
        if !self.view_marks(view).and_then(|m| m.1).is_some_and(enough) {
            self.set_crop(view, Some((lo.map(|v| v - room), hi.map(|v| v + room))));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: [f64; 2], b: [f64; 2]) -> bool {
        (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9
    }

    /// A plan with a square of loose lines and a circle in it from (2, 1), and a line apart.
    fn drawn() -> (Document, String) {
        let mut doc = Document::default();
        doc.add_level("Ground", 0.0).unwrap();
        let level = doc.levels()[0].path.clone();
        let plan = doc.add_plan(&level).unwrap();
        doc.add_view_lines(&plan, &[[[2.0, 1.0], [3.0, 1.0]], [[3.0, 1.0], [3.0, 2.0]], [[9.0, 9.0], [9.0, 8.0]]]);
        let ring: Vec<[[f64; 2]; 2]> = (0..8).map(|k| [k, k + 1].map(|k| { let t = f64::from(k) * std::f64::consts::FRAC_PI_4; [2.5 + 0.2 * t.cos(), 1.5 + 0.2 * t.sin()] })).collect();
        doc.add_view_shape(&plan, ShapeKind::Circle, &ring);
        (doc, plan)
    }

    #[test]
    fn a_block_is_made_of_what_is_picked_and_stands_in_its_place() {
        let (mut doc, plan) = drawn();
        // by any line of the circle, and by the lines of the corner
        let (number, first) = doc.make_block(&plan, &[0, 1, 6], [2.0, 1.0], "Table").expect("a block");
        assert_eq!((number, doc.block(number).unwrap().name.as_str(), doc.block_places(number)), (1, "Table", 1));
        // the line apart keeps its place before it; the block is one thing of ten lines
        assert_eq!(doc.view_lines(&plan)[0], [[9.0, 9.0], [9.0, 8.0]]);
        assert_eq!((doc.shape_of(&plan, first + 4), doc.block_at(&plan, first + 4)), ((1..11, Some(ShapeKind::Group)), Some(1)));
        let there = doc.view_lines(&plan);
        assert!(near(there[1][0], [2.0, 1.0]) && near(there[2][1], [3.0, 2.0]) && near(there[3][0], [2.7, 1.5]));
        // on its own view about its base point; the circle is a circle there and here
        let view = doc.block(1).unwrap().view;
        assert_eq!(doc.view_lines(&view)[0], [[0.0, 0.0], [1.0, 0.0]]);
        assert_eq!(doc.view_shapes(&view), [Shape { kind: ShapeKind::Circle, first: 2, count: 8 }]);
        assert_eq!(doc.view_shapes(&plan), [Shape { kind: ShapeKind::Circle, first: 3, count: 8 }]);
        assert!(doc.make_block(&plan, &[], [0.0; 2], "None").is_none());
        // exploded it is what it was made of
        assert!(doc.explode_view_shape(&plan, first));
        assert_eq!(doc.shape_of(&plan, 4), (3..11, Some(ShapeKind::Circle)));
        assert_eq!((doc.shape_of(&plan, 1), doc.block_places(1)), ((1..2, None), 0));
    }

    #[test]
    fn every_placement_follows_its_block_however_it_was_turned_and_mirrored() {
        let (mut doc, plan) = drawn();
        doc.make_block(&plan, &[0, 1, 6], [2.0, 1.0], "Table").unwrap();
        let second = doc.place_block(&plan, 1, [20.0, 0.0]).expect("a second");
        // the second a quarter turn about its base point, then a copy of it mirrored in x = 30;
        // a line drawn after them all
        let run = doc.shape_of(&plan, second).0;
        doc.map_view_lines(&plan, run.clone(), false, &|q| [20.0 - q[1], q[0] - 20.0]).unwrap();
        doc.map_view_lines(&plan, run, true, &|q| [60.0 - q[0], q[1]]).unwrap();
        doc.add_view_lines(&plan, &[[[7.0, 7.0], [8.0, 7.0]]]);
        assert_eq!(doc.block_places(1), 3);
        let before = doc.drawn();
        doc.follow_blocks();
        assert!(doc.view_lines(&plan).iter().flatten().zip(before[0].1.iter().flatten()).all(|(a, b)| near(*a, *b)) && !doc.follow_blocks(), "nothing changed");
        // the block gets a line from (0, 0) to (2, 0) and loses its circle
        let view = doc.block(1).unwrap().view;
        assert!(doc.remove_view_line(&view, 5));
        doc.add_view_lines(&view, &[[[0.0, 0.0], [2.0, 0.0]]]);
        assert!(doc.follow_blocks() && !doc.follow_blocks());
        let ends = [[[2.0, 1.0], [4.0, 1.0]], [[20.0, 0.0], [20.0, 2.0]], [[40.0, 0.0], [40.0, 2.0]]];
        let runs = doc.blocks_on(&plan);
        assert_eq!(runs.iter().map(|(run, _)| run.clone()).collect::<Vec<_>>(), [1..4, 4..7, 7..10]);
        for ((run, _), end) in runs.into_iter().zip(ends) {
            let got = doc.view_lines(&plan)[run.end - 1];
            assert!(near(got[0], end[0]) && near(got[1], end[1]), "{got:?}");
        }
        assert_eq!((doc.view_lines(&plan)[10], doc.view_shapes(&plan).len()), ([[7.0, 7.0], [8.0, 7.0]], 0));
        // drawn far out, its view has room there too
        doc.add_view_lines(&view, &[[[0.0, 0.0], [50.0, 0.0]]]);
        doc.follow_blocks();
        assert!(doc.view_marks(&view).unwrap().1.unwrap().1[0] > 50.0);
    }

    #[test]
    fn a_block_in_a_block_follows_and_never_holds_itself() {
        let (mut doc, plan) = drawn();
        let (inner, first) = doc.make_block(&plan, &[0, 1], [2.0, 1.0], "Leg").unwrap();
        let (outer, _) = doc.make_block(&plan, &[first, 1], [0.0, 0.0], "Table").unwrap();
        let views = [inner, outer].map(|n| doc.block(n).unwrap().view);
        assert_eq!(doc.blocks_on(&views[1]).len(), 1);
        assert!(doc.place_block(&views[0], outer, [0.0; 2]).is_none() && doc.place_block(&views[0], inner, [0.0; 2]).is_none());
        let long = |doc: &Document| doc.blocks_on(&plan)[0].0.len();
        let before = long(&doc);
        doc.add_view_lines(&views[0], &[[[0.0, 0.0], [0.0, 3.0]]]);
        doc.follow_blocks();
        assert_eq!(long(&doc), before + 1);
        // pasted on what it is made of all the same, it is left as it is and nothing runs away
        let piece = doc.view_piece(&plan, doc.blocks_on(&plan)[0].0.start).unwrap();
        doc.put_piece(&views[1], &piece, &|q| q);
        doc.follow_blocks();
        assert!(long(&doc) < 60, "{}", long(&doc));
    }

    #[test]
    fn a_block_of_one_line_is_a_block_and_blocks_are_kept_in_the_file() {
        let (mut doc, plan) = drawn();
        doc.make_block(&plan, &[2], [9.0, 9.0], "Stick").unwrap();
        doc.make_block(&plan, &[0, 1, 6], [2.0, 1.0], "Table").unwrap();
        assert_eq!(doc.blocks_on(&plan).iter().map(|(run, n)| (run.len(), *n)).collect::<Vec<_>>(), [(1, 1), (10, 2)]);
        let mut bytes = Vec::new();
        crate::export::ifcx::write(&crate::model::Model::new("blocks.ifcx".into(), "IFCX", Vec::new()), &doc, "blocks.ifcx", &mut bytes).unwrap();
        let source = crate::loaders::Source::Bytes { name: "blocks.ifcx".into(), data: std::sync::Arc::new(bytes) };
        let mut back = Document::from_model(&crate::loaders::load_with(&source, &Default::default()).expect("IFCX"));
        assert_eq!((back.blocks(), back.blocks_on(&plan)), (doc.blocks(), doc.blocks_on(&plan)));
        let view = back.block(2).unwrap().view;
        back.add_view_lines(&view, &[[[0.0, 0.0], [2.0, 0.0]]]);
        assert!(back.follow_blocks());
        assert_eq!(back.blocks_on(&plan)[1].0.len(), 11);
    }
}
