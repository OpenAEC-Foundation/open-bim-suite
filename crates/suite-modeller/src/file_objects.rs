//! A family instance keeps its insertion frame, level and instance properties.
//! A replacement uses the actual triangles of a sibling type, including mirrors.
use crate::app::App;
use crate::ext::modeller::*;
use crate::model::{ElementKey, Model};
use crate::placement::Choice;
use crate::scene::members::SourceType;
use crate::selection::Pickable;
use glam::{DMat3, DVec3, Vec3};
use std::collections::BTreeMap;
use std::sync::Arc;

fn frame(model: &Model, id: u64) -> Option<(DVec3, DMat3)> {
    let (_, v) = model
        .element_props(id)
        .into_iter()
        .find(|(k, _)| k == "SourceFrame")?;
    let (origin, axes): ([f64; 3], [f64; 9]) = serde_json::from_str(&v).ok()?;
    let m = DMat3::from_cols_array(&axes);
    let at = DVec3::from_array(origin);
    (at.is_finite() && (m.transpose() * m).abs_diff_eq(DMat3::IDENTITY, 1e-6)).then_some((at, m))
}

fn part(model: &Model, id: u64) -> Option<(usize, usize, usize)> {
    let [(k, start, count)] = model.element_ranges(id)[..] else {
        return None;
    };
    let l = &model.layers[k];
    (count > 0 && count % 3 == 0 && l.texturing.is_none() && l.lines.is_empty() && !l.points)
        .then_some((k, start as usize, count as usize))
}

fn key(id: u64) -> String {
    format!("instance.{id}")
}

pub(super) fn choices(app: &App, source: &SourceType) -> Option<(String, Vec<Choice>)> {
    if source.role.is_some() || source.symbol.is_empty() || source.family.is_empty() {
        return None;
    }
    match source.category.as_str() {
        "Generic models"
        | "Furniture"
        | "Furniture systems"
        | "Plumbing fixtures"
        | "Mechanical equipment"
        | "Electrical equipment"
        | "Lighting fixtures"
        | "Specialty equipment"
        | "Casework"
        | "Planting"
        | "Entourage" => {}
        _ => return None,
    }
    let (_, owner, Pickable::Element(id), file) = app.imported_key()? else {
        return None;
    };
    let entry = app.models.get(owner)?;
    let original = app
        .modeller
        .files
        .values()
        .find(|(_, now)| *now == file)
        .map_or(&entry.model, |(m, _)| m);
    if app
        .modeller
        .mesh_changes
        .get(&(original.id, Pickable::Element(id)))
        .is_some_and(|c| c.moved.is_some())
    {
        return None;
    }
    let (layer, ..) = part(original, id)?;
    frame(original, id)?;
    let mut variants = BTreeMap::new();
    for &(other, _, _) in &original.layers[layer].elements {
        let Some(t) = SourceType::read(&original.element_props(other)) else {
            continue;
        };
        if t.family != source.family
            || t.category != source.category
            || t.symbol.is_empty()
            || variants.contains_key(&t.symbol)
            || frame(original, other).is_none()
            || part(original, other).is_none()
        {
            continue;
        }
        variants.insert(
            t.symbol,
            Choice {
                id: Some(key(other)),
                name: t.name,
            },
        );
    }
    let current = variants.get(&source.symbol)?.id.clone()?;
    Some((current, variants.into_values().collect()))
}

pub(super) fn replace(app: &mut App, source: &SourceType, chosen: &str) {
    let Some((current, options)) = choices(app, source) else {
        return;
    };
    if current == chosen || !options.iter().any(|c| c.id.as_deref() == Some(chosen)) {
        return;
    }
    let Some(prototype) = chosen
        .strip_prefix("instance.")
        .and_then(|v| v.parse::<u64>().ok())
    else {
        return;
    };
    let Some((_, owner, target @ Pickable::Element(id), file)) = app.imported_key() else {
        return;
    };
    let shown = app.models[owner].model.clone();
    let original = app
        .modeller
        .files
        .iter()
        .find(|(_, (_, now))| *now == file)
        .map_or(file, |(id, _)| *id);
    app.modeller
        .files
        .entry(original)
        .or_insert((shown.clone(), file));
    let mut changes = app.modeller.mesh_changes.clone();
    let edits = Arc::make_mut(&mut changes);
    if prototype == id {
        edits.remove(&(original, target));
    } else {
        edits.entry((original, target)).or_default().prototype = Some(prototype);
    }
    app.modeller
        .project_file
        .get_or_insert_with(|| shown.path.with_extension("ifcx"));
    app.show_file_edits(app.modeller.taken.clone(), changes);
    app.show_modelled();
    if let Some(selected) = app.model.as_ref().and_then(|m| {
        m.element_with_key(ElementKey {
            model: owner as u32,
            source: id,
        })
    }) {
        app.sel.set(Some(Pickable::Element(selected)));
        app.selection_changed();
    }
}

pub(super) fn apply(model: &mut Model, original: &Model, id: u64, from: u64) -> Option<()> {
    let (at, to) = frame(original, id)?;
    let (base, old) = frame(original, from)?;
    let rot = to * old.transpose();
    let (src, begin, len) = part(original, from)?;
    let (dst, start, count) = part(model, id)?;
    let donor = &original.layers[src];
    let mut props =
        serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(model.props.get(&id)?)
            .ok()?;
    let other = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(
        original.props.get(&from)?,
    )
    .ok()?;
    for k in [
        "SourceTypeId",
        "type",
        "Type",
        "materials",
        "Material",
        "ObjectType",
        "TypeName",
    ] {
        props.remove(k);
        if let Some(v) = other.get(k) {
            props.insert(k.into(), v.clone());
        }
    }
    let json = serde_json::Value::Object(props).to_string();
    let mut indices = donor.indices.get(begin..begin + len)?.to_vec();
    if rot.determinant() < 0. {
        for tri in indices.chunks_exact_mut(3) {
            tri.swap(1, 2)
        }
    }
    let layer = &mut model.layers[dst];
    let mut vertices = std::collections::HashMap::new();
    for index in &mut indices {
        let i = *index as usize;
        if let Some(&v) = vertices.get(index) {
            *index = v;
            continue;
        }
        let v =
            (at + rot * (Vec3::from_slice(&donor.positions[3 * i..]).as_dvec3() - base)).as_vec3();
        let new = (layer.positions.len() / 3) as u32;
        vertices.insert(*index, new);
        layer.positions.extend_from_slice(&v.to_array());
        model.bounds.extend(v.to_array());
        if layer.normals.len() == 3 * new as usize {
            let normal = donor
                .normals
                .get(3 * i..3 * i + 3)
                .map_or(Vec3::ZERO, Vec3::from_slice);
            layer
                .normals
                .extend_from_slice(&(rot * normal.as_dvec3()).as_vec3().to_array());
        }
        if let (Some(colors), Some(old)) = (&mut layer.colors, &donor.colors) {
            colors.push(old[i]);
        }
        *index = new;
    }
    layer.indices.splice(start..start + count, indices);
    for (element, first, n) in &mut layer.elements {
        if *element == id {
            *n = len as u32;
        } else if *first as usize > start {
            *first = (*first as usize - count + len) as u32;
        }
    }
    for (e, v) in &mut layer.props {
        if *e == id {
            *v = json.clone();
        }
    }
    model.props.insert(id, json);
    Some(())
}
