//! Work spread over the cores, for what the window waits on. In the browser, where there are no
//! threads, and for little work it runs where it is.

thread_local! {
    static ALONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `work` with everything in this module on the thread that calls it: to measure what the other
/// threads bring, and to test that they change nothing.
pub fn on_one_thread<R>(work: impl FnOnce() -> R) -> R {
    struct Back(bool);
    impl Drop for Back {
        fn drop(&mut self) {
            ALONE.set(self.0);
        }
    }
    let _back = Back(ALONE.replace(true));
    work()
}

/// How many threads take part: most of the cores, so the window keeps some.
fn threads() -> usize {
    if cfg!(target_arch = "wasm32") || ALONE.get() {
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

/// `work` on every item, for items that differ much in size: a thread that is done takes the next
/// one. As many threads as there is `least` in the `size` of all together; what it gave, in the
/// order of the items.
pub fn each<T: Send, R: Send>(items: Vec<T>, size: impl Fn(&T) -> usize, least: usize, work: impl Fn(T) -> R + Sync) -> Vec<R> {
    let parts = (items.iter().map(size).sum::<usize>() / least.max(1)).clamp(1, threads()).min(items.len());
    if parts <= 1 {
        return items.into_iter().map(work).collect();
    }
    let next = std::sync::Mutex::new(items.into_iter().enumerate());
    let (next, work) = (&next, &work);
    let mut done: Vec<(usize, R)> = std::thread::scope(|scope| {
        let running: Vec<_> = (0..parts).map(|_| scope.spawn(move || {
            let mut done = Vec::new();
            loop {
                // (let go of before the work starts)
                let taken = next.lock().unwrap_or_else(std::sync::PoisonError::into_inner).next();
                let Some((k, item)) = taken else { return done };
                done.push((k, work(item)));
            }
        })).collect();
        running.into_iter().flat_map(|r| r.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    done.sort_unstable_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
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

    #[test]
    fn on_one_thread_nothing_leaves_the_thread_that_asks() {
        let here = std::thread::current().id();
        let of = || super::stretches(&[0u8; 100], 1, |_| std::thread::current().id());
        super::on_one_thread(|| {
            assert_eq!(of(), [here]);
            assert_eq!(super::both(|| std::thread::current().id(), || 0).0, here);
            super::on_one_thread(|| ());
            assert_eq!(of(), [here], "still, after one within it");
        });
        assert!(!super::ALONE.get());
    }

    #[test]
    fn items_of_uneven_size_come_back_in_their_order() {
        for least in [1, 100, 1_000_000] {
            let items: Vec<Vec<usize>> = (0..40).map(|k| vec![k; if k % 7 == 0 { 5000 } else { 1 }]).collect();
            let got = super::each(items, Vec::len, least, |item| (item[0], item.len()));
            assert_eq!(got, (0..40).map(|k| (k, if k % 7 == 0 { 5000 } else { 1 })).collect::<Vec<_>>(), "{least}");
        }
        assert!(super::each(Vec::<u8>::new(), |_| 9, 1, |item| item).is_empty());
    }
}
