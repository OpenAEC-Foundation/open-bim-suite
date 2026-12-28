//! What a project holds of the memory, and that closing it gives that back: measured with the
//! counting allocator of the tests, in a process where nothing else runs.

use super::*;
use crate::app::core_tests::opening_time::{building, count_from_here, held};
use crate::loaders;

/// Opens the same file and closes it, again and again: prints what is held with it open and
/// after it is closed (bytes). Runs by [`opening_a_project_again_does_not_grow_the_memory`].
#[test]
#[ignore = "counts the memory of its whole process; the test beside it starts it"]
fn open_and_close_the_same_project() {
    let count = std::env::var("ELEMENTS").ok().and_then(|n| n.parse().ok()).unwrap_or(5_000);
    let file = loaders::Source::Bytes { name: "building.ifc".into(), data: std::sync::Arc::new(building(count)) };
    let mut studio = Studio::new(App::default());
    studio.set_product(Product::Modeller);
    drop(iced_test::simulator(studio.view()));
    count_from_here();
    for round in 0..8 {
        let model = std::sync::Arc::new(loaders::load_first(std::slice::from_ref(&file), &loaders::Progress::default()).expect("the building"));
        assert!(model.triangle_count() > count);
        let _ = studio.update(Msg::Project(studio.project, Message::Loaded(Ok(model))));
        // what is worked out of it and kept: a plan with its cut, a selection and its data
        let level = std::sync::Arc::<str>::from(studio.app.document.levels()[0].path.as_str());
        let _ = studio.update(Msg::App(Message::NewPlan(level)));
        let one = studio.app.model.as_ref().and_then(|m| m.props.keys().next().copied()).unwrap();
        studio.app.click(Some(crate::selection::Pickable::Element(one)), false);
        drop(iced_test::simulator(studio.view()));
        let open = held();
        let at = studio.tabs.iter().position(|t| *t == studio.project).unwrap();
        studio.close_project_now(at);
        drop(iced_test::simulator(studio.view()));
        println!("|> {round} {open} {}", held());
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
    assert_eq!(rounds.len(), 8, "{said}");
    // the first rounds fill what is kept once for all projects (fonts, names)
    let project = rounds[2][0] - rounds[1][1];
    assert!(project > 1e6, "a project holds something: {rounds:?}");
    let grown = (rounds[7][1] - rounds[2][1]) / 5.0;
    assert!(grown < 0.01 * project, "each time {grown:.0} bytes more, of the {project:.0} it holds: {rounds:?}");
    assert!(rounds[7][1] < 0.1 * project, "a closed project lets go of what it held: {rounds:?}");
}

#[test]
fn little_memory_is_told_with_a_project_open_and_once() {
    let mut studio = Studio::new(App::default());
    studio.prefs.language = Language::English;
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
