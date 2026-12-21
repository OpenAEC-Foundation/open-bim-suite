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
}

impl Note {
    /// Native paper text uses the authored em height, including notes without a named family.
    pub fn paper_face(&self) -> crate::typeface::Face {
        let mut face = self.face.clone();
        if face.family.is_empty() { face.family = "Segoe UI".into(); }
        face
    }
}

/// What a level mark says of height `z` (metres): "+2.700", and "+0.000" at zero.
pub fn level_text(z: f64) -> String {
    bim_core::nap::signed(z)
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

    /// What a floor plan says and draws by itself (see [`PlanView::tags`]); nothing for a section.
    pub fn view_tags(&self, path: &str) -> &[Note] {
        self.plan(path).map_or(&[], |p| &p.tags[..])
    }

    pub fn view_symbols(&self, path: &str) -> &[[[f64; 2]; 2]] {
        self.plan(path).map_or(&[], |p| &p.symbols[..])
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
        let size = self.view_note_height(view);
        let Some(notes) = self.notes_mut(view) else { return false };
        notes.push(Note { at, text: text.to_string(), size, align: Align::Left, angle: 0.0, face: Default::default(), level: false, ty: None });
        true
    }

    /// Adds a level mark to a section or an elevation at a point of its drawing: it says the
    /// height of that point. A floor plan has no heights to mark, so it gets none.
    pub fn add_level_mark(&mut self, view: &str, at: [f64; 2]) -> bool {
        if !at.iter().all(|v| v.is_finite()) {
            return false;
        }
        let text = self.level_label(at[1]);
        let Some(section) = self.sections.iter_mut().find(|s| s.path == view) else { return false };
        section.notes.push(Note { at, text, size: NOTE_HEIGHT, align: Align::Left, angle: 0.0, face: Default::default(), level: true, ty: None });
        true
    }

    /// Reposition an associative tag without changing its host or label text.
    pub fn move_view_tag(&mut self, view: &str, index: usize, at: [f64; 2]) -> bool {
        if self.move_pile_tag(view, index, at) { return true; }
        if !at.iter().all(|x| x.is_finite()) { return false; }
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

    /// Moves a view's text to another point of its drawing.
    pub fn move_note(&mut self, view: &str, index: usize, at: [f64; 2]) -> bool {
        if !at.iter().all(|v| v.is_finite()) {
            return false;
        }
        let text = self.level_label(at[1]);
        let Some(note) = self.notes_mut(view).and_then(|n| n.get_mut(index)) else { return false };
        note.at = at;
        // a level mark says the height it stands at now
        if note.level {
            note.text = text;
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
        notes.remove(index);
        true
    }
}
