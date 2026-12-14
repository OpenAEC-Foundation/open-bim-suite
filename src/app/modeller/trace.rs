//! Draw from measured reference lines and contours. Only retire geometry from
//! the linked file after the native elements and their openings evaluate.
use crate::app::{App, Message, ModelEntry};
use bim_core::element::PlanarForm;
use bim_core::{
    Element, Opening, OpeningKind, OwnGrid, PlanarDef, PointDef, Shape, SlabRole, SystemDef,
};
use glam::{DVec2, DVec3};
use iced::Task;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Deserialize)]
struct Trace {
    source: String,
    items: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    name: String,
    level: String,
    refs: Vec<String>,
    bounds: [DVec3; 2],
    sketch: Sketch,
    fitted: Option<bim_core::fitted::FittedForm>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Contour {
    outline: Vec<DVec2>,
    #[serde(default)]
    holes: Vec<Vec<DVec2>>,
}

impl Contour {
    fn slab(self, top: f64, thickness: f64) -> Shape {
        Shape::Planar(PlanarDef {
            form: PlanarForm::Slab {
                outline: self.outline,
                holes: self.holes,
                top,
                role: SlabRole::Floor,
                slope: None,
                bulges: vec![],
            },
            thickness,
            openings: vec![],
            build_up: None,
        })
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Sketch {
    Wall {
        start: DVec2,
        end: DVec2,
        base: f64,
        height: f64,
        thickness: f64,
        #[serde(default)]
        openings: Vec<Opening>,
    },
    Floor {
        contours: Vec<Contour>,
        top: f64,
        thickness: f64,
    },
    Frame {
        at: DVec3,
        rotation: f64,
        size: DVec3,
        opening: OpeningKind,
        #[serde(default)]
        mirrored: bool,
    },
    Facade {
        start: DVec2,
        end: DVec2,
        base: f64,
        height: f64,
        member: DVec2,
        panel: f64,
        grid: OwnGrid,
    },
    Trim {
        at: DVec3,
        rotation: f64,
        size: DVec3,
    },
    FittedMember {
        start: DVec3,
        end: DVec3,
        profile: bim_core::ProfileDef,
    },
    Member {
        upright: bool,
        profile: Option<bim_core::ProfileDef>,
        #[serde(default)]
        pile: bool,
    },
}

impl Sketch {
    fn shapes(self, file: &crate::model::Model, id: u64, name: &str) -> Option<Vec<Shape>> {
        Some(vec![match self {
            Self::Wall {
                start,
                end,
                base,
                height,
                thickness,
                openings,
            } => Shape::Planar(PlanarDef {
                form: PlanarForm::Wall {
                    start,
                    end,
                    base,
                    height,
                },
                thickness,
                openings,
                build_up: None,
            }),
            Self::Floor {
                contours,
                top,
                thickness,
            } => {
                return Some(
                    contours
                        .into_iter()
                        .map(|c| c.slab(top, thickness))
                        .collect(),
                )
            }
            Self::Frame {
                at,
                rotation,
                size,
                opening,
                mirrored,
            } => Shape::Point(PointDef {
                at,
                rotation,
                size,
                opening: Some(opening),
                mirrored,
                role: Default::default(),
            }),
            Self::Facade {
                start,
                end,
                base,
                height,
                member,
                panel,
                grid,
            } => Shape::System(SystemDef {
                start,
                end,
                base,
                height,
                member,
                panel,
                grid: Some(grid),
                spacing: DVec2::new(start.distance(end), height),
                system_type: None,
                openings: vec![],
                breaks: vec![],
                outline: vec![],
                division: None,
            }),
            Self::Trim { at, rotation, size } => Shape::Point(PointDef {
                at,
                rotation,
                size,
                opening: None,
                mirrored: false,
                role: Default::default(),
            }),
            Self::FittedMember {
                start,
                end,
                profile,
            } => Shape::Linear(bim_core::LinearDef {
                start,
                end,
                profile,
                roll: 0.,
                role: Default::default(),
            }),
            Self::Member {
                upright, profile, ..
            } => Shape::Linear(super::take_over::member_from_mesh(
                file,
                id,
                upright,
                profile.or_else(|| super::take_over::named_profile(&[name.to_owned()])),
            )?),
        }])
    }
}

impl App {
    pub(in crate::app) fn trace_dialog(&self) -> Task<Message> {
        Task::perform(
            async {
                let f = rfd::AsyncFileDialog::new()
                    .set_title("Open BIM Suite - Trace")
                    .add_filter("JSON", &["json"])
                    .pick_file()
                    .await?;
                Some(f.read().await)
            },
            |bytes| bytes.map_or(Message::Picked(None), Message::TraceRead),
        )
    }

    pub(in crate::app) fn trace_reference(&mut self, data: &[u8]) -> Result<String, String> {
        let trace: Trace = serde_json::from_slice(data).map_err(|e| e.to_string())?;
        let source_error = || format!("Reference: {}", trace.source);
        if !self.modeller.in_modeller || trace.items.is_empty() {
            return Err(source_error());
        }
        let mut files = self
            .models
            .iter()
            .filter(|e| Some(e.model.id) != self.modeller.shown);
        let file = if self.models.is_empty() {
            self.model.clone().ok_or_else(source_error)?
        } else {
            let entry = files.next().ok_or_else(source_error)?;
            if files.next().is_some()
                || entry.placed.moved != DVec3::ZERO
                || entry.placed.turned != 0.
            {
                return Err(source_error());
            }
            entry.model.clone()
        };
        if file.path.file_name().and_then(|s| s.to_str()) != Some(trace.source.as_str()) {
            return Err(source_error());
        }
        let mut ids = HashMap::new();
        for id in file
            .layers
            .iter()
            .flat_map(|l| l.elements.iter().map(|e| e.0))
            .collect::<HashSet<_>>()
        {
            if let Some((_, key)) = file
                .element_props(id)
                .into_iter()
                .find(|(k, _)| k == "GlobalId")
            {
                if ids.insert(key, id).is_some() {
                    return Err("Ambiguous GlobalId".into());
                }
            }
        }
        let mut model = self.modeller.model.clone();
        let mut gone = HashSet::new();
        let mut made = Vec::new();
        let mut skipped = 0;
        for item in trace.items {
            let Some(level) = self.document.levels().iter().find(|l| l.name == item.level) else {
                return Err(item.level);
            };
            if item.refs.is_empty() || item.name.trim().is_empty() {
                return Err("Missing source or name".into());
            }
            let Some(keys) = item
                .refs
                .iter()
                .map(|key| ids.get(key).copied())
                .collect::<Option<Vec<_>>>()
            else {
                skipped += 1;
                continue;
            };
            // Reject measurements taken from a different revision or coordinate frame.
            let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
            for key in &keys {
                for (layer, first, count) in file.element_ranges(*key) {
                    let l = &file.layers[layer];
                    for &index in &l.indices[first as usize..first as usize + count as usize] {
                        let j = 3 * index as usize;
                        let p = glam::Vec3::from_slice(&l.positions[j..j + 3]).as_dvec3();
                        lo = lo.min(p);
                        hi = hi.max(p);
                    }
                }
            }
            if !lo.abs_diff_eq(item.bounds[0], 0.005) || !hi.abs_diff_eq(item.bounds[1], 0.005) {
                skipped += 1;
                continue;
            }
            if keys.iter().any(|key| gone.contains(key)) {
                return Err(format!("Duplicate: {}", item.name));
            }
            let pile = matches!(
                item.sketch,
                Sketch::Member {
                    pile: true,
                    upright: true,
                    ..
                }
            );
            if keys.len() != 1 && !matches!(item.sketch, Sketch::Facade { .. }) {
                return Err(format!("Expected one source: {}", item.name));
            }
            if matches!(
                item.sketch,
                Sketch::FittedMember { .. } | Sketch::Trim { .. }
            ) && item.fitted.is_none()
            {
                return Err(format!("Missing fitted shape: {}", item.name));
            }
            let Some(shapes) = item.sketch.shapes(&file, keys[0], &item.name) else {
                skipped += 1;
                continue;
            };
            if shapes.is_empty() {
                return Err(format!("Missing contours: {}", item.name));
            }
            if let Some(form) = &item.fitted {
                if shapes.len() != 1 {
                    return Err(item.name);
                }
                let solid = form
                    .solid(&shapes[0])
                    .map_err(|e| format!("{}: {e:?}", item.name))?;
                let (min, max) = solid.bounds();
                if !lo.abs_diff_eq(min, 0.005) || !hi.abs_diff_eq(max, 0.005) {
                    skipped += 1;
                    continue;
                }
            }
            let split = shapes.len() > 1;
            for (index, shape) in shapes.into_iter().enumerate() {
                let name = if split {
                    format!("{} · {}", item.name, index + 1)
                } else {
                    item.name.clone()
                };
                let mut el =
                    Element::in_project(&model.grid, &name, Some(level.path.clone()), shape);
                el.fitted = item.fitted.clone();
                if pile {
                    el.pile_number = Some(0);
                }
                let id = model
                    .add(el)
                    .map_err(|err| format!("{}: {err:?}", item.name))?;
                made.push(id);
            }
            gone.extend(keys);
        }
        if made.is_empty() {
            return Err(source_error());
        }
        for e in model.iter() {
            model
                .evaluate(e.id)
                .map_err(|err| format!("{}: {err:?}", e.name))?;
        }
        if self.models.is_empty() {
            self.models.push(ModelEntry::new(file.clone(), 0))
        }
        let original = self
            .modeller
            .files
            .iter()
            .find(|(_, (_, now))| *now == file.id)
            .map_or(file.id, |(id, _)| *id);
        self.modeller
            .files
            .entry(original)
            .or_insert((file.clone(), file.id));
        let mut taken = (*self.modeller.taken).clone();
        taken.extend(gone.into_iter().map(|id| (original, id)));
        self.show_files_without(Arc::new(taken));
        self.modeller
            .project_file
            .get_or_insert_with(|| file.path.with_extension("ifcx"));
        self.modeller.model = model;
        self.show_modelled();
        Ok(format!("{} modelled · {} skipped", made.len(), skipped))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn sample() -> (App, Value) {
        let mut app = App::default();
        let mut room = crate::app::layers::tests::room();
        let model = Arc::get_mut(&mut room).unwrap();
        model.path = "sample.ifc".into();
        model
            .props
            .insert(10, json!({"GlobalId":"wall"}).to_string());
        model
            .props
            .insert(20, json!({"GlobalId":"other"}).to_string());
        app.set_model(room);
        app.modeller.in_modeller = true;
        let item = json!({"name":"Wall","level":"00","refs":["wall"],
            "bounds":[[0,0,0],[8,5,3]],"sketch":{"kind":"wall","start":[0,2.5],"end":[8,2.5],
            "base":0,"height":3,"thickness":0.1}});
        (app, item)
    }

    fn data(items: Value) -> Vec<u8> {
        serde_json::to_vec(&json!({"source":"sample.ifc","items":items})).unwrap()
    }

    #[test]
    fn trace_keeps_unmatched_geometry_and_can_be_undone() {
        let (mut app, item) = sample();
        let mut stale = item.clone();
        stale["refs"] = json!(["other"]);
        let _ = app.update(Message::TraceRead(data(json!([item, stale]))));
        assert_eq!(app.modeller.model.iter().count(), 1);
        assert!(app.models[0].model.element_ranges(10).is_empty());
        assert!(!app.models[0].model.element_ranges(20).is_empty());
        assert_eq!(app.modeller.taken.len(), 1);
        let _ = app.update(Message::Undo);
        assert!(app.modeller.taken.is_empty());
        assert_eq!(app.modeller.model.iter().count(), 0);
    }

    #[test]
    fn separate_floor_islands_share_a_source_but_keep_their_own_sketches() {
        let (mut app, mut item) = sample();
        item["sketch"] = json!({"kind":"floor","top":3,"thickness":0.2,"contours":[
            {"outline":[[0,0],[4,0],[4,5],[0,5]],"holes":[[[1,1],[1,2],[2,2],[2,1]]]},
            {"outline":[[6,0],[8,0],[8,5],[6,5]]}
        ]});
        app.trace_reference(&data(json!([item]))).unwrap();
        assert_eq!(app.modeller.model.iter().count(), 2);
        assert_eq!(app.modeller.taken.len(), 1);
    }

    #[test]
    fn measured_wall_stretches_with_the_axis_and_refuses_an_open_shell() {
        let (mut app, mut item) = sample();
        item["sketch"]["thickness"] = json!(5);
        // A triangular prism, with one end sloping from the base to the head.
        item["fitted"] = json!({
            "vertices":[[0,0,0],[1,0,0],[0,0,1],[0,1,0],[1,1,0],[0,1,1]],
            "triangles":[[0,1,2],[3,5,4],[0,3,4],[0,4,1],[1,4,5],[1,5,2],[2,5,3],[2,3,0]]
        });
        let mut bad = item.clone();
        bad["fitted"]["triangles"].as_array_mut().unwrap().pop();
        assert!(app.trace_reference(&data(json!([bad]))).is_err());
        assert!(app.modeller.taken.is_empty());
        app.trace_reference(&data(json!([item]))).unwrap();
        let model = &mut app.modeller.model;
        let element = model.iter().next().unwrap().clone();
        let mut next = element.shape_in_project(&model.grid);
        if let Shape::Planar(p) = &mut next {
            p.thickness = 2.;
            if let PlanarForm::Wall { end, .. } = &mut p.form {
                end.x = 12.;
            }
        }
        model.replace(element.reshaped(&model.grid, next)).unwrap();
        let solid = &model.evaluate(element.id).unwrap()[0].solid;
        assert!((solid.volume() - 36.).abs() < 1e-6);
    }

    #[test]
    fn conflicting_sources_abort_the_entire_batch() {
        let (mut app, item) = sample();
        assert!(app.trace_reference(&data(json!([item, item]))).is_err());
        assert!(app.modeller.taken.is_empty());
        assert_eq!(app.modeller.model.iter().count(), 0);
        app.modeller.in_modeller = false;
        assert!(app.trace_reference(&data(json!([item]))).is_err());
        assert!(app.modeller.taken.is_empty());
    }
}
