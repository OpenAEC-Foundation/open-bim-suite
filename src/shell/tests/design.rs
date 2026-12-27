//! How much of the interface is still built beside the design system, counted in the source: per
//! crate the raw widgets, which bring no name, no height and no colours of their own, and the
//! texts with a size written in, which the text size setting does not reach. The numbers may only
//! go down: use `openaec_ui::design::widgets` and `look.text`, and lower them here when they do.

use std::collections::BTreeMap;
use std::path::Path;

/// Per crate: its raw widgets and its texts with a size of their own.
const LEFT: &[(&str, usize, usize)] = &[
    ("bim-core", 0, 5),
    ("open-bim", 8, 0),
    ("openaec-ui", 45, 87),
    ("suite-app", 64, 109),
    ("suite-docs", 2, 0),
    ("suite-fm", 2, 0),
    ("suite-library", 147, 360),
    ("suite-modeller", 167, 273),
    ("suite-pointcloud", 2, 0),
    ("suite-site", 1, 0),
    ("suite-validator", 36, 18),
];

const WIDGETS: [&str; 7] = ["button(", "text_input(", "pick_list(", "checkbox(", "slider(", "toggler(", "radio("];

/// The raw widgets and the written sizes in one line of source.
fn count(line: &str) -> (usize, usize) {
    if line.trim_start().starts_with("//") {
        return (0, 0);
    }
    let raw = |at: usize| {
        let before = &line[..at];
        // a longer name, a method, a definition, or a widget of the design system itself
        !before.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.')
            && !before.ends_with("fn ")
            && !before.ends_with("widgets::")
            && !before.ends_with("cm::")
            && !before.strip_suffix("w::").is_some_and(|rest| !rest.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_'))
    };
    let widgets = WIDGETS.iter().flat_map(|name| line.match_indices(name)).filter(|(at, _)| raw(*at)).count();
    let sized = [".size(", ".text_size("].iter().flat_map(|call| line.match_indices(call).map(|(at, _)| at + call.len())).filter(|&at| line[at..].starts_with(|c: char| c.is_ascii_digit())).count();
    (widgets, sized)
}

/// Adds up the source files under `dir`, up to their tests.
fn add_up(dir: &Path, sum: &mut (usize, usize)) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
        // (the design system makes its widgets out of the raw ones)
        if name.contains("test") || path.ends_with("openaec-ui/src/design") {
            continue;
        }
        if path.is_dir() {
            add_up(&path, sum);
        } else if name.ends_with(".rs") {
            let source = std::fs::read_to_string(&path).unwrap_or_default();
            for line in source.lines().take_while(|line| !line.trim_start().trim_start_matches("pub ").starts_with("mod tests {")) {
                let (widgets, sized) = count(line);
                *sum = (sum.0 + widgets, sum.1 + sized);
            }
        }
    }
}

#[test]
fn no_more_is_built_beside_the_design_system_than_there_is() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let crates = std::fs::read_dir(root.join("crates")).expect("the crates").flatten().map(|e| e.path());
    for dir in crates.chain([root.to_path_buf(), root.join("vendor/openaec-ui")]) {
        let name = if dir == root { "open-bim".to_string() } else { dir.file_name().unwrap_or_default().to_string_lossy().into_owned() };
        add_up(&dir.join("src"), found.entry(name).or_default());
    }
    assert!(found.len() > 10 && found.values().map(|sum| sum.0).sum::<usize>() > 0, "the source is not where it was: {found:?}");
    let now: String = found.iter().filter(|(_, sum)| **sum != (0, 0)).map(|(name, (widgets, sized))| format!("    (\"{name}\", {widgets}, {sized}),\n")).collect();
    for (name, (widgets, sized)) in &found {
        let left = LEFT.iter().find(|(of, ..)| of == name).map_or((0, 0), |l| (l.1, l.2));
        assert!(*widgets <= left.0, "{name}: {widgets} raw widgets, {} before; make them with `openaec_ui::design::widgets`\n{now}", left.0);
        assert!(*sized <= left.1, "{name}: {sized} texts with a size of their own, {} before; take it from `look.text`\n{now}", left.1);
    }
}

#[test]
fn a_raw_widget_and_a_written_size_are_told_from_those_of_the_design_system() {
    assert_eq!(count("        let b = button(text(label).size(12)).padding(4);"), (1, 1));
    assert_eq!(count("a11y::menu::pick_list(all, now, f).text_size(12), iced::widget::checkbox(on)"), (2, 1));
    assert_eq!(count("w::button(look, label), cm::button(look), widgets::checkbox(look), icon_button(p), self.button(x)"), (0, 0));
    assert_eq!(count("pub fn button(look: Look) { text(label).size(look.text.body) }"), (0, 0));
    assert_eq!(count("    // button(text(label).size(12))"), (0, 0));
}
