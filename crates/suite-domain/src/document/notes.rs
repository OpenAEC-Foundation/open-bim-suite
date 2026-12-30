use super::*;

/// A text on a drawing, standing on a point of it (see [`Align`]; a floor plan's x, y, a
/// section's u, v; metres).
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub at: [f64; 2],
    pub text: String,
    /// The height of its letters on paper (metres): the view's scale makes it that much larger
    /// on the drawing.
    pub size: f64,
    pub align: Align,
    /// How its lines are turned about that point (radians, counter-clockwise).
    pub angle: f64,
    /// The typeface of its letters: the app's own unless its file names one.
    pub face: crate::typeface::Face,
    /// A level mark of a section or an elevation: its text is the height it stands at
    /// ([`level_text`]), kept so when it moves, and it is drawn with a triangle on that height.
    pub level: bool,
    /// The text type it holds, by name; none: it is of the type whose values it has, if any (see
    /// [`Document::text_type_of`]).
    pub ty: Option<String>,
    /// The rule of a drawing set that placed it (a level mark); none: the user did.
    pub rule: Option<super::RuleMark>,
}

impl Note {
    /// The user changed it: the rule that placed it leaves it as it is.
    fn touch(&mut self) {
        if let Some(mark) = &mut self.rule {
            mark.by_hand = true;
        }
    }

    /// Native paper text uses the authored em height, including notes without a named family.
    pub fn paper_face(&self) -> crate::typeface::Face {
        let mut face = self.face.clone();
        if face.family.is_empty() { face.family = "Segoe UI".into(); }
        face
    }
}

impl Note {
    /// The room each of its lines takes when its letters are `size` high: its corners about the
    /// point it stands at, with y up. (About as wide as it is: close enough to keep free.)
    pub fn rooms(&self, size: f64) -> Vec<[[f64; 2]; 4]> {
        // of the height of its letters: a letter's width, the space beside a line, how far it
        // reaches under its foot and over it, and from one line to the next
        const LETTER: f64 = 0.54;
        const BESIDE: f64 = 0.15;
        const LOW: f64 = 0.2;
        const HIGH: f64 = 0.8;
        const LINE: f64 = 1.3;
        let (sin, cos) = self.angle.sin_cos();
        self.text.lines().enumerate().filter(|(_, row)| !row.trim().is_empty()).map(|(k, row)| {
            let width = row.chars().count() as f64 * LETTER * size;
            let from = match self.align {
                Align::Left => 0.0,
                Align::Center => -width / 2.0,
                Align::Right => -width,
            };
            let (left, right) = (from - BESIDE * size, from + width + BESIDE * size);
            let foot = -(k as f64) * LINE * size;
            let (low, high) = (foot - LOW * size, foot + HIGH * size);
            [[left, low], [right, low], [right, high], [left, high]].map(|[x, y]| [x * cos - y * sin, x * sin + y * cos])
        }).collect()
    }
}

/// What a level mark says of height `z` (metres): "+2.700", and "+0.000" at zero.
pub fn level_text(z: f64) -> String {
    bim_core::nap::signed(z)
}

/// How a level mark says its height, read from what it says: `NAP +3.950` is on NAP, `+2.700 = NAP
/// +3.950` on both, `+2.700` relative to the project zero. (A level mark keeps its basis in its
/// own text; without a reference height there is nothing but the zero to say.)
pub fn level_text_basis(text: &str) -> bim_core::LevelBasis {
    use bim_core::LevelBasis;
    match (text.starts_with("NAP"), text.contains("= NAP")) {
        (_, true) => LevelBasis::Both,
        (true, false) => LevelBasis::Nap,
        _ => LevelBasis::Peil,
    }
}

/// The height of the letters of a new text on paper (metres).
pub const NOTE_HEIGHT: f64 = 0.0025;

impl Document {
    /// The texts of a view.
    pub fn view_notes(&self, path: &str) -> Option<&[Note]> {
        if let Some(p) = self.plan(path) {
            return Some(&p.notes);
        }
        self.section(path).map(|s| &s.notes[..])
    }

    /// What a view says and draws by itself (see [`PlanView::tags`] and [`OwnMarks`]).
    pub fn view_tags(&self, path: &str) -> &[Note] {
        self.plan(path).map(|p| &p.tags[..]).or_else(|| self.section(path).map(|s| &s.own.tags[..])).unwrap_or(&[])
    }

    pub fn view_symbols(&self, path: &str) -> &[[[f64; 2]; 2]] {
        self.plan(path).map(|p| &p.symbols[..]).or_else(|| self.section(path).map(|s| &s.own.symbols[..])).unwrap_or(&[])
    }

    pub(super) fn notes_mut(&mut self, path: &str) -> Option<&mut Vec<Note>> {
        if let Some(p) = self.plans.iter_mut().find(|p| p.path == path) {
            return Some(&mut p.notes);
        }
        self.sections.iter_mut().find(|s| s.path == path).map(|s| &mut s.notes)
    }

    /// Adds a text to a view's drawing at a point of it; a text of only spaces, or a point that
    /// is not finite, adds nothing.
    pub fn add_note(&mut self, view: &str, at: [f64; 2], text: &str) -> bool {
        let text = text.trim();
        if text.is_empty() || !at.iter().all(|v| v.is_finite()) {
            return false;
        }
        let (size, face) = (self.view_note_height(view), self.text_types()[0].face.clone());
        let Some(notes) = self.notes_mut(view) else { return false };
        notes.push(Note { at, text: text.to_string(), size, align: Align::Left, angle: 0.0, face, level: false, ty: None, rule: None });
        true
    }

    /// Adds a level mark to a section or an elevation at a point of its drawing: it says the
    /// height of that point. A floor plan has no heights to mark, so it gets none.
    pub fn add_level_mark(&mut self, view: &str, at: [f64; 2]) -> bool {
        self.add_level_mark_as(view, at, None)
    }

    /// Adds a level mark (see [`Self::add_level_mark`]) that says its height on `basis` (`None`:
    /// on the basis the document shows heights on); it keeps that basis when it moves.
    pub fn add_level_mark_as(&mut self, view: &str, at: [f64; 2], basis: Option<bim_core::LevelBasis>) -> bool {
        if !at.iter().all(|v| v.is_finite()) {
            return false;
        }
        let text = bim_core::nap::level_label(at[1], self.reference_height, basis.unwrap_or(self.level_basis));
        let (size, face) = (self.text_types()[0].size, self.text_types()[0].face.clone());
        let Some(section) = self.sections.iter_mut().find(|s| s.path == view) else { return false };
        section.notes.push(Note { at, text, size, align: Align::Left, angle: 0.0, face, level: true, ty: None, rule: None });
        true
    }

    /// Makes the level mark `index` of a section say its height on `basis`. False when that is no
    /// level mark, or it says it so already.
    pub fn set_level_mark_basis(&mut self, view: &str, index: usize, basis: bim_core::LevelBasis) -> bool {
        let reference = self.reference_height;
        let Some(note) = self.notes_mut(view).and_then(|n| n.get_mut(index)).filter(|n| n.level) else { return false };
        let text = bim_core::nap::level_label(note.at[1], reference, basis);
        if note.text == text {
            return false;
        }
        note.text = text;
        note.touch();
        true
    }

    /// Gives section `view` the level mark a rule of a drawing set asks for (its key, the
    /// element and which of that element's it is) at `at`. One that is there is put where it
    /// belongs now, unless the user changed it; one the user took off stays off. Whether it was
    /// added.
    pub fn place_rule_level(&mut self, view: &str, (rule, element, place): (&str, u64, usize), at: [f64; 2]) -> bool {
        if self.section(view).is_none() || !at.iter().all(|v| v.is_finite()) {
            return false;
        }
        let of = |n: &Note| n.rule.as_ref().is_some_and(|m| m.rule == rule && m.element == element && m.place == place);
        if let Some(index) = self.view_notes(view).and_then(|notes| notes.iter().position(of)) {
            let old = &self.view_notes(view).unwrap_or(&[])[index];
            if old.rule.as_ref().is_some_and(|m| !m.by_hand) && old.at != at {
                self.put_note(view, index, at);
            }
            return false;
        }
        if self.view_annotation(view).dismissed.iter().any(|(e, what)| *e == element && *what == super::dimensions::dismissed(rule, place)) || !self.add_level_mark(view, at) {
            return false;
        }
        if let Some(note) = self.notes_mut(view).and_then(|n| n.last_mut()) {
            note.rule = Some(super::RuleMark { rule: rule.to_string(), element, place, by_hand: false });
        }
        true
    }

    /// Takes the level marks off `view` that a rule placed and none of `wanted` (rule, element,
    /// which of them) is, except those the user changed; how many.
    pub fn keep_rule_levels(&mut self, view: &str, wanted: &[(String, u64, usize)]) -> usize {
        let Some(notes) = self.notes_mut(view) else { return 0 };
        let before = notes.len();
        notes.retain(|n| n.rule.as_ref().is_none_or(|m| m.by_hand || wanted.iter().any(|(rule, element, place)| *rule == m.rule && *element == m.element && *place == m.place)));
        before - notes.len()
    }

    /// The basis the level mark `text` says its height on: its own where the project knows its
    /// height above NAP, else the document's.
    pub(super) fn level_mark_basis(&self, text: &str) -> bim_core::LevelBasis {
        if self.reference_height.is_some() { level_text_basis(text) } else { self.level_basis }
    }

    /// Reposition an associative tag without changing its host or label text.
    pub fn move_view_tag(&mut self, view: &str, index: usize, at: [f64; 2]) -> bool {
        if self.move_pile_tag(view, index, at) { return true; }
        if !at.iter().all(|x| x.is_finite()) { return false; }
        if let Some(k) = self.section(view).and_then(|_| self.label_of_text(view, index)) {
            let Some(s) = self.sections.iter_mut().find(|s| s.path == view) else { return false };
            let Some(from) = index.checked_sub(s.notes.len()).and_then(|i| s.own.tags.get(i)).map(|n| n.at) else { return false };
            let offset = &mut s.labels[k].offset;
            *offset = [offset[0] + at[0] - from[0], offset[1] + at[1] - from[1]];
            return true;
        }
        let Some(p) = self.plans.iter_mut().find(|p| p.path == view) else { return false };
        let Some(i) = index.checked_sub(p.notes.len()) else { return false };
        let Some(note) = p.tags.get(i) else { return false };
        let Some((_, target)) = p.tag_targets.iter().find(|(k, _)| *k == i) else { return false };
        let shifted = |offset: [f64; 2]| [offset[0]+at[0]-note.at[0], offset[1]+at[1]-note.at[1]];
        match target {
            TagTarget::Label(k) => {
                let Some(label) = p.labels.get_mut(*k) else { return false };
                label.offset = shifted(label.offset);
            }
            TagTarget::Offset(key) => {
                let prev = serde_json::from_value::<[f64; 2]>(p.presentation["tagOffsets"][key.as_str()].clone()).unwrap_or_default();
                p.presentation["tagOffsets"][key.as_str()] = json!(shifted(prev));
            }
        }
        true
    }

    /// What plan `view` keeps the place of its text `index` by, where it wrote that text itself.
    pub fn text_key(&self, view: &str, index: usize) -> Option<&str> {
        let p = self.plan(view)?;
        let i = index.checked_sub(p.notes.len())?;
        p.tag_targets.iter().find(|(k, _)| *k == i).and_then(|(_, target)| match target {
            TagTarget::Offset(key) => Some(key.as_str()),
            TagTarget::Label(_) => None,
        })
    }

    /// The texts a plan writes itself go by another name now, as pairs of the old and the new one
    /// that `renamed` gives of each plan: one that was dragged stays where it was put.
    pub fn rename_plan_tags(&mut self, renamed: impl Fn(&PlanView) -> Vec<(String, String)>) {
        for p in &mut self.plans {
            if !p.presentation["tagOffsets"].is_object() {
                continue;
            }
            let renamed: Vec<_> = renamed(p).into_iter().filter(|(old, new)| old != new).collect();
            let Some(offsets) = p.presentation["tagOffsets"].as_object_mut() else { continue };
            // (all of them out before any goes back: one may take the name another leaves)
            let moved: Vec<_> = renamed.into_iter().filter_map(|(old, new)| Some((new, offsets.remove(&old)?))).collect();
            offsets.extend(moved);
        }
    }

    pub fn move_pile_tag(&mut self, view: &str, index: usize, at: [f64; 2]) -> bool {
        if !at.iter().all(|x| x.is_finite()) { return false; }
        let Some(p) = self.plans.iter_mut().find(|p| p.path == view) else { return false };
        let Some(index) = index.checked_sub(p.notes.len()) else { return false };
        let Some(&(_, id, head)) = p.pile_tags.iter().find(|(k, _, _)| *k == index) else { return false };
        let offset = [at[0] - head[0], at[1] - head[1]];
        if p.corner_labels {
            p.presentation["pile_label_offsets"][id.to_string()] = json!(offset);
        } else {
            p.pile_offsets.insert(id, offset);
        }
        true
    }

    /// Moves a view's text to another point of its drawing; one a rule placed is the user's then.
    pub fn move_note(&mut self, view: &str, index: usize, at: [f64; 2]) -> bool {
        let moved = self.put_note(view, index, at);
        if let Some(note) = self.notes_mut(view).and_then(|n| n.get_mut(index)).filter(|_| moved) {
            note.touch();
        }
        moved
    }

    fn put_note(&mut self, view: &str, index: usize, at: [f64; 2]) -> bool {
        if !at.iter().all(|v| v.is_finite()) {
            return false;
        }
        let Some(old) = self.view_notes(view).and_then(|n| n.get(index)).map(|n| n.text.clone()) else { return false };
        let text = bim_core::nap::level_label(at[1], self.reference_height, self.level_mark_basis(&old));
        let Some(note) = self.notes_mut(view).and_then(|n| n.get_mut(index)) else { return false };
        note.at = at;
        // a level mark says the height it stands at now, on the basis it says it on
        if note.level {
            note.text = text;
        }
        true
    }

    /// Turns a view's text by `angle` (radians, anticlockwise), its place put through `onto`. A level
    /// mark stays level: only its place goes along.
    pub fn turn_note(&mut self, view: &str, index: usize, angle: f64, onto: &dyn Fn([f64; 2]) -> [f64; 2]) -> bool {
        let Some(at) = self.view_notes(view).and_then(|n| n.get(index)).map(|n| onto(n.at)) else { return false };
        if !self.move_note(view, index, at) {
            return false;
        }
        if let Some(note) = self.notes_mut(view).and_then(|n| n.get_mut(index)).filter(|n| !n.level) {
            note.angle = (note.angle + angle).rem_euclid(std::f64::consts::TAU);
        }
        true
    }

    /// Gives a view's text another wording; it keeps one. A level mark's text is its height, so
    /// it is not typed over.
    pub fn set_note_text(&mut self, view: &str, index: usize, text: &str) -> bool {
        if text.trim().is_empty() || self.view_notes(view).and_then(|n| n.get(index)).is_some_and(|n| n.level) {
            return false;
        }
        let Some(note) = self.notes_mut(view).and_then(|n| n.get_mut(index)) else { return false };
        note.text = text.to_string();
        true
    }

    /// Removes a view's text.
    pub fn remove_note(&mut self, view: &str, index: usize) -> bool {
        let Some(notes) = self.notes_mut(view) else { return false };
        if index >= notes.len() {
            return false;
        }
        let gone = notes.remove(index);
        // one a rule placed stays off: the next application does not bring it back
        if let Some(mark) = gone.rule {
            let mut annotation = self.view_annotation(view);
            annotation.dismissed.push((mark.element, super::dimensions::dismissed(&mark.rule, mark.place)));
            self.set_view_annotation(view, &annotation);
        }
        true
    }
}
