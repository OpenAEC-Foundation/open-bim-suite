//! For the tests: how many elements were looked at and how many were evaluated, on this thread.
//! A test that asks this of a small and of a large model says what an edit goes by: what it
//! touches, or all there is.

use std::cell::Cell;

thread_local! {
    static LOOKED: Cell<usize> = const { Cell::new(0) };
    static EVALUATED: Cell<usize> = const { Cell::new(0) };
}

pub(crate) fn look(n: usize) {
    LOOKED.with(|c| c.set(c.get() + n));
}

pub(crate) fn evaluate() {
    EVALUATED.with(|c| c.set(c.get() + 1));
}

/// What `work` gives, with how many elements it looked at and how many it evaluated.
pub(crate) fn during<T>(work: impl FnOnce() -> T) -> (T, usize, usize) {
    let before = (LOOKED.with(Cell::get), EVALUATED.with(Cell::get));
    let made = work();
    (made, LOOKED.with(Cell::get) - before.0, EVALUATED.with(Cell::get) - before.1)
}
