//! Undo and redo: the states before each change, and the states undone since.

/// Snapshots to go back to, without a limit.
#[derive(Debug, Clone)]
pub struct History<T> {
    undo: Vec<T>,
    redo: Vec<T>,
}

impl<T> Default for History<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> History<T> {
    pub fn new() -> Self {
        Self { undo: Vec::new(), redo: Vec::new() }
    }

    /// The state before a change; clears redo.
    pub fn record(&mut self, before: T) {
        self.undo.push(before);
        self.redo.clear();
    }

    /// The state to restore, given the current one (which goes to redo).
    pub fn undo(&mut self, current: T) -> Option<T> {
        let state = self.undo.pop()?;
        self.redo.push(current);
        Some(state)
    }

    /// The state undone last, given the current one (which goes back to undo).
    pub fn redo(&mut self, current: T) -> Option<T> {
        let state = self.redo.pop()?;
        self.undo.push(current);
        Some(state)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    /// How many states there are to go back to.
    pub fn steps(&self) -> usize {
        self.undo.len()
    }

    /// Keeps the first `kept` states, and gives the one after them: how it was before all that
    /// was recorded since.
    pub fn cut(&mut self, kept: usize) -> Option<T> {
        (self.undo.len() > kept).then(|| self.undo.split_off(kept).swap_remove(0))
    }

    /// Every state kept, those to go back to and those undone: for what belongs in all of them.
    pub fn each_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.undo.iter_mut().chain(self.redo.iter_mut())
    }

    /// Forgets what was undone: after a change elsewhere it can no longer be made again.
    pub fn clear_redo(&mut self) {
        self.redo.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_then_redo_round_trips() {
        let mut h = History::new();
        h.record(1);
        assert_eq!(h.undo(2), Some(1));
        assert_eq!(h.redo(1), Some(2));
        assert!(h.can_undo());
        assert!(!h.can_redo());
    }

    #[test]
    fn a_cut_gives_how_it_was_before_the_steps_it_takes_away() {
        let mut h = History::new();
        for state in 1..=4 {
            h.record(state);
        }
        assert_eq!((h.steps(), h.cut(4), h.cut(1), h.steps()), (4, None, Some(2), 1));
        assert_eq!(h.undo(9), Some(1));
    }

    #[test]
    fn record_clears_redo() {
        let mut h = History::new();
        h.record(1);
        assert_eq!(h.undo(2), Some(1));
        h.record(1);
        assert!(!h.can_redo());
        assert_eq!(h.redo(3), None);
    }
}
