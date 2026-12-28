//! What the files of a scene say of their project, building and storeys is in the IFC file it is
//! written as.

use super::*;

/// The house with a property set of its project, its building and its upper storey; `owner` and
/// `use_of` are what those of the last two say.
fn house(owner: &str, use_of: &str) -> String {
    let set = |at: u32, of: u32, name: &str, key: &str, said: &str| {
        format!(
            "#{at}=IFCPROPERTYSINGLEVALUE('{key}',$,IFCLABEL('{said}'),$);\n#{}=IFCPROPERTYSET('0Set000000000000000{at}',$,'{name}',$,(#{at}));\n\
             #{}=IFCRELDEFINESBYPROPERTIES('0Has000000000000000{at}',$,$,$,(#{of}),#{});\n",
            at + 1,
            at + 2,
            at + 1
        )
    };
    let sets = [set(110, 9, "Contract", "Number", "C-7"), set(120, 12, "Pset_BuildingCommon", "Owner", owner), set(130, 17, "Level", "Use", use_of)].concat();
    HOUSE.replace("ENDSEC;\nEND-ISO", &format!("{sets}ENDSEC;\nEND-ISO"))
}

fn scene(files: [&str; 2]) -> Model {
    Model::combine(&files.map(|text| std::sync::Arc::new(read_back(text))))
}

/// The property sets of the one record of `class` in the file, or of the one with GlobalId `guid`:
/// the name of each and its values. (What the scene itself knows of its project is a set besides.)
fn sets(model: &Model, class: &str, guid: Option<&str>) -> Vec<(String, Vec<String>)> {
    let facts = model.project.facts.as_ref().expect("the facts of the file");
    let all: Vec<u32> = facts.spatial_ids(class).into_iter().filter(|(_, own)| guid.is_none_or(|guid| guid == own)).map(|(id, _)| id).collect();
    assert_eq!(all.len(), 1, "{class}");
    let sets = facts.of(all[0]).into_iter().filter(|said| said.facet == crate::loaders::ifc_facts::Facet::PropertySet && said.name != "Project information");
    sets.map(|said| (said.name, said.rows.into_iter().map(|(key, value)| format!("{key}: {value}")).collect())).collect()
}

#[test]
fn a_scene_of_two_files_of_one_building_keeps_what_both_say_of_it() {
    // (the second file has other elements and storeys of the same project)
    let mut other = house("Province", "Office").replace("'0", "'1");
    for same in ["Project", "Site", "Building"] {
        other = other.replace(&format!("'1{same}0"), &format!("'0{same}0"));
    }
    let s = ifc(&scene([&house("Town", "Home"), &other]));
    sound(&s);
    assert!(only(&s, "IFCPROJECT").contains("('0Project00000000000001',$,'House'"), "{}", only(&s, "IFCPROJECT"));
    assert!(only(&s, "IFCBUILDING").contains("('0Building0000000000001',$,'House A'"), "{}", only(&s, "IFCBUILDING"));
    let back = read_back(&s);
    let one = |name: &str, said: &str| (name.to_string(), vec![said.to_string()]);
    // what they say alike is there once, and what they do not agree on is there of both
    assert_eq!(sets(&back, "IfcProject", None), [one("Contract", "Number: C-7")]);
    assert_eq!(s.matches(",'Contract',").count(), 1);
    assert_eq!(sets(&back, "IfcBuilding", None), [one("Pset_BuildingCommon", "Owner: Town"), one("read.ifc / Pset_BuildingCommon", "Owner: Province")]);
    // each storey has its own
    assert_eq!(sets(&back, "IfcBuildingStorey", Some("0Storey000000000000002")), [one("Level", "Use: Home")]);
    assert_eq!(sets(&back, "IfcBuildingStorey", Some("1Storey000000000000002")), [one("Level", "Use: Office")]);
    assert!(sets(&back, "IfcBuildingStorey", Some("0Storey000000000000001")).is_empty());
}

#[test]
fn a_scene_of_two_projects_is_neither_of_them_and_keeps_the_sets_of_both() {
    let other = house("Province", "Office").replace("'0", "'1").replace("C-7", "C-8");
    let s = ifc(&scene([&house("Town", "Home"), &other]));
    sound(&s);
    let project = only(&s, "IFCPROJECT");
    assert!(!project.contains("Project0000") && !only(&s, "IFCBUILDING").contains("'House A'"), "{project}");
    let names = |class: &str| sets(&read_back(&s), class, None).into_iter().map(|(name, _)| name).collect::<Vec<_>>();
    assert_eq!(names("IfcProject"), ["Contract", "read.ifc / Contract"]);
    assert_eq!(names("IfcBuilding"), ["Pset_BuildingCommon", "read.ifc / Pset_BuildingCommon"]);
}
