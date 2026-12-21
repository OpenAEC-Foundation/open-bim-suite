//! Build source profiles and adopt all recognised beams as one model transaction.
use crate::ext::modeller::*;
use bim_core::{Element, Shape};
use std::sync::Arc;
use crate::app::App;
use crate::file_types::{free, material_of, slug};
use crate::model::{Model, SourceLayer};
use crate::scene::members::{self, SourceType};
use bim_library::LinearType;
use std::collections::BTreeMap;

pub(super) fn register(app: &mut App, model: &Model, adopt: bool) -> bool {
    let mut beams = Vec::new();
    let mut removed = std::collections::HashSet::new();
    let mut ranges = BTreeMap::new();
    for (i, layer) in model.layers.iter().enumerate() {
        for &(id, first, count) in &layer.elements {
            ranges
                .entry(id)
                .or_insert_with(Vec::new)
                .push((i, first, count));
        }
    }
    for (id, parts) in ranges {
        let props = model.element_props(id);
        let Some(source) = SourceType::read(&props) else {
            continue;
        };
        if let Some(wall) = model.project.walls.get(&id) {
            let fallback = [SourceLayer {
                material: source.material,
                thickness: wall.thickness,
                function: "Structure".into(),
                colour: None,
            }];
            let layers = if wall.layers.is_empty() {
                &fallback[..]
            } else {
                &wall.layers
            };
            if let Some(ty) = crate::file_types::file_build_up(
                &mut app.library,
                &source.name,
                wall.thickness,
                layers,
            ) {
                app.modeller.member_types.insert((model.id, id), ty.id);
            }
            continue;
        }
        let Some(role) = source.role else { continue };
        let Some((detected, fitted)) = members::from_ranges(model, &parts, source.upright(), source.hint())
        else {
            continue;
        };
        // File placements, edits and overlays may have invalidated the saved sweep.
        let sweep = props
            .iter()
            .find(|(k, _)| k == members::SWEEP)
            .and_then(|(_, v)| serde_json::from_str::<bim_core::LinearDef>(v).ok())
            .filter(|s| {
                s.profile == detected.profile
                    && s.start.abs_diff_eq(detected.start, 1e-5)
                    && s.end.abs_diff_eq(detected.end, 1e-5)
                    && s.roll == detected.roll
                    && s.role == detected.role
            })
            .unwrap_or(detected);
        let Some(shape) = members::section(&sweep.profile) else {
            continue;
        };
        let layer = SourceLayer {
            material: source.material,
            thickness: 0.,
            function: "Structure".into(),
            colour: None,
        };
        let lib = &mut app.library;
        let Some(material) = material_of(lib, &layer) else {
            continue;
        };
        let base = format!(
            "source.{}.{}",
            role.name().to_lowercase(),
            slug(&format!(
                "{}-{}-{}",
                source.family, source.name, source.symbol
            ))
        );
        let mut ty = LinearType::new(&base, role, &material, shape);
        let mut name = source.name;
        if let bim_library::ProfileShape::Rectangle { width, depth } = ty.profile {
            // Distinguish trimmed rectangular sections carrying the same nominal name.
            if let Some((a, b)) = name
                .split_whitespace()
                .last()
                .and_then(|s| s.split_once(['x', 'X', '×']))
                .and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)))
            {
                let (w, h) = (
                    (width * 1000.).round() as u32,
                    (depth * 1000.).round() as u32,
                );
                if (a, b) != (w, h) && (a, b) != (h, w) {
                    name.push_str(&format!(" · {w} × {h} mm"));
                }
            }
        }
        ty.name = Some(name);
        let existing = lib
            .linear_types_of(role)
            .find(|t| {
                (t.id == base || t.id.starts_with(&format!("{base}-")))
                    && t.name == ty.name
                    && t.material == ty.material
                    && t.profile.same(&ty.profile)
            })
            .map(|t| t.id.clone());
        let key = if let Some(existing) = existing {
            existing
        } else {
            // In one file a name can occur with several measured sections.
            ty.id = free(&base, |k| lib.linear_type(k).is_some());
            let key = ty.id.clone();
            if lib.add_linear_type(ty).is_err() {
                continue;
            }
            key
        };
        app.modeller.member_types.insert((model.id, id), key.clone());
        if !adopt || role != bim_library::LinearRole::Beam { continue; }
        let Some(profile) = suite_app::app::type_follow::linear_profile(lib, &key) else { continue };
        let mut axis = sweep;
        axis.profile = profile;
        let mut data: BTreeMap<_,_> = props.into_iter().filter(|(k,_)| matches!(k.as_str(),
            "id" | "Id" | "type" | "family" | "category" | "level" | "materials" | "SourceTypeId" |
            "SourceFrame" | "SourceDocument" | "SourceElementId" | "SourceLayer")).collect();
        let number = data.get("SourceElementId").or_else(|| data.get("id")).cloned().unwrap_or_else(|| id.to_string());
        data.insert("SourceElementId".into(),number.clone());
        data.insert("localId".into(),id.to_string());
        let level = data.get("level").and_then(|name| app.document.levels().iter().find(|l| &l.name == name).map(|l| l.path.clone()));
        let mut e = Element::in_project(&app.modeller.model.grid, format!("{} {number}",axis.profile.name()),level,Shape::Linear(axis));
        let path = data.get("Id").cloned().filter(|_| model.format == "IFCX");
        e.fitted = fitted;
        e.source = Some(Box::new(data));
        let Ok(native) = app.modeller.model.add(e) else { continue };
        if let Some(path) = path { app.modeller.authored_paths.insert(native.0,path); }
        beams.push(native);
        removed.insert(id);
    }
    if beams.is_empty() { return false; }
    // Establish the opening baseline without recording a user edit per element.
    let rest = model.without_elements(&removed);
    app.modeller.imported_owner = Some((model.id, rest.id));
    for ((owner, id), key) in std::mem::take(&mut app.modeller.member_types) {
        if owner != model.id || !removed.contains(&id) {
            app.modeller.member_types.insert((if owner == model.id {rest.id} else {owner},id),key);
        }
    }
    app.models[0] = crate::app::ModelEntry::new(Arc::new(rest),0);
    app.modeller.project_file = Some(if crate::export::source::is_archive(&model.path) {
        model.path.with_extension("").with_extension("studio.ifcx")
    } else { model.path.with_extension("ifcx") });
    app.joins_follow(&beams);
    true
}
