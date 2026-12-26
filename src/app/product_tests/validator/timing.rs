#![allow(dead_code)]
use crate::app::{App, Message};
use crate::model::Model;
use std::path::PathBuf;
use std::sync::Arc;
use web_time::Instant;


/// Where the time goes when models are added one after the other (`O3V_MODELS_DIR`: a folder
/// of IFC files; skipped without it): `cargo test --lib timing -- --ignored --nocapture`.
#[test]
#[ignore = "reads a folder of models"]
fn adding_models_one_after_the_other() {
    let Some(dir) = std::env::var_os("O3V_MODELS_DIR").map(PathBuf::from) else { return };
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().filter_map(|e| Some(e.ok()?.path())).filter(|p| p.to_string_lossy().ends_with("-IFC4.ifc")).collect();
    files.sort();
    files.truncate(std::env::var("O3V_MODELS").ok().and_then(|n| n.parse().ok()).unwrap_or(10));
    let mut app = App::default();
    let mut total = std::time::Duration::ZERO;
    for file in &files {
        let t = Instant::now();
        let model = Arc::new(crate::loaders::load(file).unwrap());
        let read = t.elapsed();
        let mut sources: Vec<Arc<Model>> = app.models.iter().map(|e| e.model.clone()).collect();
        if sources.is_empty() {
            sources.extend(app.model.clone());
        }
        sources.push(model.clone());
        let t = Instant::now();
        let combined = Model::combine(&sources);
        let combine = t.elapsed();
        let t = Instant::now();
        let _ = crate::explode::ExplodeIndex::new(&combined);
        let index = t.elapsed();
        let t = Instant::now();
        app.add_model(model);
        let add = t.elapsed();
        total += read + add;
        eprintln!("{:>5.2} read {:>5.2} combine {:>5.2} explode index {:>5.2} add_model (all)  {} triangles  {}", read.as_secs_f32(), combine.as_secs_f32(), index.as_secs_f32(), add.as_secs_f32(), combined.triangle_count(), file.file_name().unwrap().to_string_lossy());
    }
    // the same files added at once: read one after the other, the scene built once
    let mut at_once = App::default();
    let t = Instant::now();
    let sources: Vec<crate::loaders::Source> = files.iter().cloned().map(crate::loaders::Source::File).collect();
    let mut message = Some(Message::AddSeveral(sources[1..].to_vec()));
    at_once.set_model(Arc::new(crate::loaders::load(&files[0]).unwrap()));
    let _ = at_once.update(message.take().unwrap());
    while at_once.adding_model {
        let next = at_once.loading_stack.0.last().cloned().unwrap();
        let crate::loaders::Source::File(path) = next else { break };
        let _ = at_once.update(Message::Loaded(crate::loaders::load(&path).map(Arc::new)));
    }
    eprintln!("one after the other: {:.1} s; at once: {:.1} s, {} models, {} triangles", total.as_secs_f32(), t.elapsed().as_secs_f32(), at_once.models.len(), at_once.model.as_ref().map_or(0, |m| m.triangle_count()));
    assert_eq!(at_once.models.len(), files.len());
    assert_eq!(at_once.model.as_ref().map(|m| m.triangle_count()), app.model.as_ref().map(|m| m.triangle_count()));
}
