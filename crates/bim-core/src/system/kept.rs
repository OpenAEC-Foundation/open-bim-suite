//! The parts of lying systems, kept once they are made.
//!
//! A floor of hollow-core slabs takes milliseconds to make, and a change of any element of a model
//! asks for the parts of every floor several times over (its meshes, its slab list). What a system
//! is made of follows from its definition alone, so the same definition gives the same parts.

use super::{PartSolid, Refusal, SystemDef};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

type Made = (SystemDef, Arc<Result<Vec<PartSolid>, Refusal>>);

/// How many systems one age holds. When it is full it becomes the last age, and what is asked for
/// again moves on with it: what is in use stays, what is not goes after two ages.
const MOST: usize = 1024;

#[derive(Default)]
struct Ages {
    now: HashMap<u64, Vec<Made>>,
    held: usize,
    last: HashMap<u64, Vec<Made>>,
}

static KEPT: Mutex<Option<Ages>> = Mutex::new(None);

/// Where a system is looked for: by where it lies and how large it is. Two that share a place are
/// told apart by their whole definitions.
fn place(s: &SystemDef) -> u64 {
    let mut at = 0xcbf2_9ce4_8422_2325_u64;
    for v in [s.start.x, s.start.y, s.end.x, s.end.y, s.base, s.height, s.openings.len() as f64] {
        at = (at ^ v.to_bits()).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(23);
    }
    at
}

/// The parts of `s`, from `make` when they are not kept.
pub(super) fn parts(s: &SystemDef, make: impl FnOnce(&SystemDef) -> Result<Vec<PartSolid>, Refusal>) -> Result<Vec<PartSolid>, Refusal> {
    let at = place(s);
    let look = |list: &HashMap<u64, Vec<Made>>| list.get(&at)?.iter().find(|(of, _)| of == s).map(|(_, made)| made.clone());
    let (made, new) = {
        let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
        let ages = kept.get_or_insert_with(Ages::default);
        match look(&ages.now) {
            Some(made) => (Some(made), false),
            None => (look(&ages.last), true),
        }
    };
    // made without holding the lock: others are not kept waiting
    let made = made.unwrap_or_else(|| Arc::new(make(s)));
    if new {
        let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
        let ages = kept.get_or_insert_with(Ages::default);
        if ages.held >= MOST {
            ages.last = std::mem::take(&mut ages.now);
            ages.held = 0;
        }
        ages.now.entry(at).or_default().push((s.clone(), made.clone()));
        ages.held += 1;
    }
    (*made).clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec2;
    use std::cell::Cell;

    #[test]
    fn a_system_is_made_once_and_again_when_anything_of_it_changes() {
        let library = bim_library::Library::starter();
        let of = library.system_type("system.hollow-core-200").unwrap();
        let plain = SystemDef { start: DVec2::new(1234.5, 0.0), end: DVec2::new(1240.5, 0.0), base: 3.0, height: 7.0, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, grid: None, pitch: 0.0 };
        let mut s = plain.laid(of).unwrap();
        let made = Cell::new(0);
        let count = |s: &SystemDef| {
            let parts = parts(s, |s| {
                made.set(made.get() + 1);
                super::super::build(s, &Default::default())
            });
            (parts, made.get())
        };
        let (first, n) = count(&s);
        assert!(!first.as_ref().unwrap().is_empty() && n == 1);
        assert_eq!(count(&s), (first.clone(), 1), "kept");
        // the same place and size, another panel thickness
        s.panel += 0.01;
        assert_eq!(count(&s).1, 2);
        s.base += 0.1;
        assert_eq!(count(&s).1, 3);
    }
}
