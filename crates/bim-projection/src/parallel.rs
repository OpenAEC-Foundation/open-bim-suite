//! Work spread over the cores, for what the window waits on. In the browser, where there are no
//! threads, and for little work it runs where it is.

/// How many threads take part: most of the cores, so the window keeps some.
fn threads() -> usize {
    if cfg!(target_arch = "wasm32") {
        return 1;
    }
    std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(2)).clamp(1, 12)
}

/// `work` on `items` in stretches, each at least `least` long: what it gave per stretch, in the
/// order of the items.
pub fn stretches<T: Sync, R: Send>(items: &[T], least: usize, work: impl Fn(&[T]) -> R + Sync) -> Vec<R> {
    let parts = (items.len() / least.max(1)).clamp(1, threads());
    if parts == 1 {
        return vec![work(items)];
    }
    let work = &work;
    std::thread::scope(|scope| {
        let running: Vec<_> = items.chunks(items.len().div_ceil(parts)).map(|part| scope.spawn(move || work(part))).collect();
        running.into_iter().map(|r| r.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    })
}

/// `work` on `items`, cut in stretches of a whole number of `unit`s to be changed in place: each
/// gets the place of its first item among all. Fewer than `least` items stay in one piece.
pub fn stretches_mut<T: Send>(items: &mut [T], unit: usize, least: usize, work: impl Fn(usize, &mut [T]) + Sync) {
    let parts = (items.len() / least.max(1)).clamp(1, threads());
    let size = items.len().div_ceil(parts).next_multiple_of(unit.max(1));
    if parts == 1 || size >= items.len() {
        return work(0, items);
    }
    let work = &work;
    std::thread::scope(|scope| {
        for (k, part) in items.chunks_mut(size).enumerate() {
            scope.spawn(move || work(k * size, part));
        }
    });
}

/// Two things at a time.
pub fn both<A: Send, B>(a: impl FnOnce() -> A + Send, b: impl FnOnce() -> B) -> (A, B) {
    if threads() == 1 {
        return (a(), b());
    }
    std::thread::scope(|scope| {
        let a = scope.spawn(a);
        let b = b();
        (a.join().unwrap_or_else(|e| std::panic::resume_unwind(e)), b)
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn stretches_keep_the_order_of_the_items() {
        let items: Vec<u32> = (0..1000).collect();
        for least in [1, 7, 400, 5000] {
            let got = super::stretches(&items, least, |part| part.iter().map(|v| v * 2).collect::<Vec<_>>()).concat();
            assert_eq!(got, items.iter().map(|v| v * 2).collect::<Vec<_>>(), "{least}");
        }
        assert_eq!(super::stretches(&[] as &[u32], 4, |part| part.len()), [0]);
        let mut places = vec![0; 1000];
        super::stretches_mut(&mut places, 30, 100, |first, part| {
            assert_eq!(first % 30, 0);
            part.iter_mut().enumerate().for_each(|(k, v)| *v = first + k);
        });
        assert_eq!(places, (0..1000).collect::<Vec<_>>());
        assert_eq!(super::both(|| 1, || 2), (1, 2));
    }
}
