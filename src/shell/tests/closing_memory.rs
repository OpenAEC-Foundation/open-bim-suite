//! What a project holds of the memory, and that closing it gives that back: measured with the
//! counting allocator of the tests, in a process where nothing else runs.

use super::*;
use crate::app::core_tests::opening_time::{building, count_from_here, held};
use crate::loaders;

/// How often a small project is opened and closed before the large one: what is kept once for all
/// projects (fonts, names, libraries) is there after it, whatever the size of a project.
const SMALL: usize = 2;
/// How often the large project is opened and closed.
const LARGE: usize = 8;

/// What is held once nothing changes it any more: a thread that is still at work on a project (its
/// edges are found behind the window) holds what it works with until it is done.
fn settled() -> isize {
    use std::time::{Duration, Instant};
    let start = Instant::now();
    let (mut now, mut since) = (held(), start);
    while since.elapsed() < Duration::from_millis(500) && start.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(10));
        let next = held();
        if next != now {
            (now, since) = (next, Instant::now());
        }
    }
    now
}

/// Opens the same file and closes it, again and again, after a small one of the same kind: prints
/// what is held with it open and after it is closed (bytes). Runs by
/// [`opening_a_project_again_does_not_grow_the_memory`].
#[test]
#[ignore = "counts the memory of its whole process; the test beside it starts it"]
fn open_and_close_the_same_project() {
    let count = std::env::var("ELEMENTS").ok().and_then(|n| n.parse().ok()).unwrap_or(5_000);
    let file = |count: usize| loaders::Source::Bytes { name: "building.ifc".into(), data: std::sync::Arc::new(building(count)) };
    let (small, large) = (file(200), file(count));
    let mut studio = Studio::new(App::default());
    studio.set_product(Product::Modeller);
    drop(iced_test::simulator(studio.view()));
    count_from_here();
    for round in 0..SMALL + LARGE {
        let (file, count) = if round < SMALL { (&small, 200) } else { (&large, count) };
        let model = std::sync::Arc::new(loaders::load_first(std::slice::from_ref(file), &loaders::Progress::default()).expect("the building"));
        assert!(model.triangle_count() > count);
        let _ = studio.update(Msg::Project(studio.project, Message::Loaded(Ok(model))));
        // what is worked out of it and kept: a plan with its cut, a selection and its data
        let level = std::sync::Arc::<str>::from(studio.app.document.levels()[0].path.as_str());
        let _ = studio.update(Msg::App(Message::NewPlan(level)));
        let one = studio.app.model.as_ref().and_then(|m| m.props.keys().next().copied()).unwrap();
        studio.app.click(Some(crate::selection::Pickable::Element(one)), false);
        drop(iced_test::simulator(studio.view()));
        let open = settled();
        let shown = studio.app.model.as_ref().map(std::sync::Arc::downgrade).unwrap();
        let at = studio.tabs.iter().position(|t| *t == studio.project).unwrap();
        studio.close_project_now(at);
        drop(iced_test::simulator(studio.view()));
        // (a thread that had it may still be at work on a machine with much else to do)
        let start = std::time::Instant::now();
        while shown.strong_count() > 0 && start.elapsed() < std::time::Duration::from_secs(60) {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(shown.strong_count(), 0, "the model of a closed project is let go of");
        println!("|> {round} {open} {}", settled());
    }
}

#[test]
fn opening_a_project_again_does_not_grow_the_memory() {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "shell::tests::closing_memory::open_and_close_the_same_project", "--ignored", "--nocapture", "--test-threads=1"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{said}\n{}", String::from_utf8_lossy(&output.stderr));
    // (the test program's own words may stand before the first of ours)
    let rounds: Vec<[f64; 2]> = said
        .lines()
        .filter_map(|l| l.split_once("|> "))
        .map(|(_, l)| {
            let bytes: Vec<f64> = l.split_whitespace().skip(1).map(|n| n.parse().unwrap()).collect();
            [bytes[0], bytes[1]]
        })
        .collect();
    assert_eq!(rounds.len(), SMALL + LARGE, "{said}");
    // what stays is held in every round: the least of a few leaves out what a thread had in hand
    let least = |of: &[[f64; 2]], k: usize| of.iter().map(|r| r[k]).fold(f64::MAX, f64::min);
    let (small, large) = rounds.split_at(SMALL);
    let once = small[SMALL - 1][1];
    let project = least(large, 0) - once;
    assert!(project > 1e6, "a project holds something: {rounds:?}");
    // the first rounds fill what is kept once for all projects (fonts, names)
    let (first, last) = large[2..].split_at((LARGE - 2) / 2);
    let grown = (least(last, 1) - least(first, 1)) / first.len() as f64;
    assert!(grown < 0.01 * project, "each time {grown:.0} bytes more, of the {project:.0} it holds: {rounds:?}");
    // against what the small project left, which is all but what is kept once
    let left = least(last, 1) - once;
    assert!(left < 0.05 * project, "a closed project lets go of what it held, {left:.0} bytes stay of {project:.0}: {rounds:?}");
}

#[test]
fn little_memory_is_told_with_a_project_open_and_once() {
    let mut studio = Studio::new(App::default());
    studio.prefs.language = Language::English;
    // (a new model is made in the Modeller: the Viewer, which a studio starts with, makes none)
    studio.set_product(Product::Modeller);
    let said = |studio: &Studio| studio.status_text().contains("Little memory left (300 MB)");
    // with nothing open there is nothing to close or save
    studio.warn_of_little_memory(Some(300_000_000));
    assert!(!said(&studio));
    let _ = studio.update(Msg::App(Message::NewModel("Level 0")));
    studio.warn_of_little_memory(Some(5_000_000_000));
    assert!(!said(&studio));
    studio.warn_of_little_memory(Some(300_000_000));
    assert!(said(&studio), "{}", studio.status_text());
    // the next minutes leave what the status bar says since then
    studio.app.status = Status::Ready;
    studio.warn_of_little_memory(Some(290_000_000));
    assert!(matches!(studio.app.status, Status::Ready));
}
