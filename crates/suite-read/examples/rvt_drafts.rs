//! The drawings of a Revit file whose name holds one of the words given, with their texts:
//! `cargo run --release -p suite-read --example rvt_drafts -- model.rvt wapening balk`

use suite_domain::loaders::{self, Progress, Source};

fn main() {
    suite_read::install();
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next() else { return eprintln!("give a file and words of the names of its drawings") };
    let words: Vec<String> = args.map(|w| w.to_lowercase()).collect();
    let mut model = match loaders::load_stack(&[Source::File(path.into())], &Progress::default()) {
        Ok(model) => model,
        Err(e) => return eprintln!("{e}"),
    };
    // the drawings are read after the model: here at once
    if let Some(work) = model.project.later.take() {
        model.project.take_over(work());
    }
    for draft in &model.project.drafts {
        let name = draft.name.to_lowercase();
        if !words.is_empty() && !words.iter().any(|w| name.contains(w)) {
            continue;
        }
        println!("== {} \"{}\" 1:{} · {} lines, {} texts, {} dimensions", draft.id, draft.name, draft.scale, draft.lines.len(), draft.texts.len(), draft.dimensions.len());
        let mut texts: Vec<_> = draft.texts.iter().collect();
        texts.sort_by(|a, b| b.at[1].total_cmp(&a.at[1]).then(a.at[0].total_cmp(&b.at[0])));
        for t in texts {
            println!("   ({:.3}, {:.3}) {}", t.at[0], t.at[1], t.text.replace('\n', " | "));
        }
    }
}
