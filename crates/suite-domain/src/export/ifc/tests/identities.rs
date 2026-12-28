//! A file whose GlobalIds are none (too short, or not there) loses nothing of what it says.

use super::*;

/// `text` with every GlobalId cut short.
fn cut(text: &str) -> String {
    text.replace("00000000000", "")
}

#[test]
fn a_file_with_ids_that_are_none_keeps_what_it_says_and_is_written_with_good_ones() {
    let model = read_back(&cut(HOUSE));
    let named = |id: &&u64| model.element_props(**id).iter().any(|(key, name)| key == "Name" && name == "Wall 1");
    let wall = *model.props.keys().find(named).expect("the wall");
    let facts = model.project.facts.as_ref().expect("the facts of the file");
    assert_eq!((facts.property(wall as u32, "Maker.Depth").as_deref(), facts.property(wall as u32, "Pset_WallCommon.IsExternal").as_deref()), (Some("40 mm"), Some("true")));
    let s = ifc(&model);
    sound(&s);
    // each has an identity as IFC wants it, and its own name, type and sets
    for class in ["IFCPROJECT", "IFCSITE", "IFCBUILDING", "IFCWALL", "IFCWINDOW", "IFCSANITARYTERMINAL"] {
        let line = only(&s, class);
        assert_eq!(line.split('\'').nth(1).map(str::len), Some(22), "{line}");
    }
    assert_eq!(s.lines().filter(|l| l.contains("=IFCBUILDINGSTOREY(")).filter(|l| l.split('\'').nth(1).is_some_and(|id| id.len() == 22)).count(), 2);
    assert!(only(&s, "IFCBUILDING").contains(",$,'House A',"));
    let back = read_back(&s);
    let facts = back.project.facts.as_ref().expect("the facts of the file");
    let wall: u32 = number(only(&s, "IFCWALL")).trim_start_matches('#').parse().unwrap();
    assert_eq!(facts.property(wall, "Maker.Depth").as_deref(), Some("0.04 m"));
    assert_eq!(facts.type_of(wall).and_then(|of| facts.property(of, "Name")).as_deref(), Some("Outer 300"));
}

#[test]
fn two_files_that_give_their_project_no_id_are_not_of_one_project() {
    let nameless = |name: &str| HOUSE.replace("'0Project00000000000001',$,'House'", &format!("$,$,'{name}'"));
    let files = [nameless("North"), nameless("South").replace("'0", "'1")];
    let s = ifc(&Model::combine(&files.map(|text| std::sync::Arc::new(read_back(&text)))));
    sound(&s);
    let project = only(&s, "IFCPROJECT");
    assert!(!project.contains("'North'") && !project.contains("'South'"), "{project}");
}
