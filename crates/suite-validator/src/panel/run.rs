use crate::ext::validator::*;
use super::*;

/// Work on a thread of its own, its result as an event.
pub(crate) fn job(work: impl FnOnce() -> Event + Send + 'static) -> Task<Message> {
    Task::perform(
        async move {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let _ = tx.send(work());
            });
            rx.await.unwrap_or(Event::Dismiss)
        },
        Message::Collab,
    )
}

/// The value of a text field of an element's flat JSON properties.
pub fn field<'a>(props: &'a str, key: &str) -> Option<&'a str> {
    let start = props.find(&format!("\"{key}\":\""))? + key.len() + 4;
    let rest = &props[start..];
    let mut end = 0;
    let bytes = rest.as_bytes();
    while end < bytes.len() && bytes[end] != b'"' {
        end += if bytes[end] == b'\\' { 2 } else { 1 };
    }
    rest.get(..end)
}

/// An element's name for a list: its name, else its class.
pub(crate) fn element_name(model: &Model, id: u64) -> String {
    let props = model.props.get(&id).map(String::as_str).unwrap_or("");
    let (name, class) = (field(props, "Name").unwrap_or("").trim(), field(props, "IfcType").unwrap_or(""));
    match (name.is_empty(), class.is_empty()) {
        (false, false) => format!("{name} ({class})"),
        (false, true) => name.to_string(),
        (true, false) => class.to_string(),
        (true, true) => format!("#{id}"),
    }
}

/// The clash tests of a rule set on a model: its elements as solids, each rule's two sides, the
/// clashes found, each pair once over all the tests (with the first that finds it), each on its
/// own until [`group_clashes`] puts them together.
pub fn run_clashes(model: &Model, models: &[(String, std::ops::Range<usize>)], rules: &[ClashRule], cancel: &AtomicBool) -> Vec<ClashRow> {
    run_clashes_among(model, models, &[], rules, cancel, &mut HashMap::new())
}

/// As [`run_clashes`], without the elements of the models at the places `left`. Each test keeps
/// its first [`MOST_CLASHES`], so one that finds a great many does not leave the next without.
/// What each has to say beside its clashes goes to `told`, by its name.
pub(crate) fn run_clashes_among(model: &Model, models: &[(String, std::ops::Range<usize>)], left: &[usize], rules: &[ClashRule], cancel: &AtomicBool, told: &mut HashMap<String, ClashTold>) -> Vec<ClashRow> {
    run_tests(model, models, left, rules, cancel, told, &mut HashMap::new())
}

/// As [`run_clashes_among`]; and to `tested`, by the name of each test on single elements (a
/// size, in sight, steel around it), the elements it looked at.
fn run_tests(model: &Model, models: &[(String, std::ops::Range<usize>)], left: &[usize], rules: &[ClashRule], cancel: &AtomicBool, told: &mut HashMap<String, ClashTold>, tested: &mut HashMap<String, Vec<u64>>) -> Vec<ClashRow> {
    struct Item {
        id: u64,
        model: usize,
        layer: usize,
        class: String,
        solid: Solid,
    }
    let mut items: Vec<Item> = Vec::new();
    for (l, layer) in model.layers.iter().enumerate().filter(|(_, layer)| !layer.points) {
        let which = models.iter().position(|(_, range)| range.contains(&l));
        if which.is_some_and(|k| left.contains(&k)) {
            continue;
        }
        let which = which.unwrap_or(0);
        let point = |i: u32| {
            let k = i as usize * 3;
            layer.positions.get(k..k + 3).map(|p| Vec3::new(p[0], p[1], p[2]))
        };
        for &(id, first, count) in &layer.elements {
            let indices = layer.indices.get(first as usize..(first + count) as usize).unwrap_or(&[]);
            let triangles = indices.chunks_exact(3).filter_map(|t| Some([point(t[0])?, point(t[1])?, point(t[2])?])).collect();
            let Some(solid) = Solid::new(triangles) else { continue };
            // an element drawn in several layers is one element: its parts join
            match items.iter_mut().rev().take(8).find(|item| item.id == id) {
                Some(item) => {
                    item.solid.min = item.solid.min.min(solid.min);
                    item.solid.max = item.solid.max.max(solid.max);
                    item.solid.triangles.extend(solid.triangles);
                }
                None => {
                    let class = model.props.get(&id).and_then(|p| field(p, "IfcType")).unwrap_or("").to_string();
                    items.push(Item { id, model: which, layer: l, class, solid });
                }
            }
        }
    }
    let levels = &model.project.levels;
    let mut rows: Vec<ClashRow> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for rule in rules.iter().filter(|r| r.on) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let most = rows.len() + MOST_CLASHES;
        let mut elsewhere = 0;
        let side = |s: &Selector| -> Vec<usize> {
            let takes = |item: &Item| {
                s.takes_element(item.id, &models[item.model.min(models.len().saturating_sub(1))].0, &model.layers[item.layer].name, &item.class)
                    && (s.names.is_empty() || s.takes_name(model.props.get(&item.id).and_then(|p| field(p, "Name")).unwrap_or("")))
            };
            // a side that takes what an earlier test found: the elements of its clashes
            let found: Option<std::collections::HashSet<u64>> = (!s.found_by.trim().is_empty()).then(|| rows.iter().filter(|r| r.rule.trim().eq_ignore_ascii_case(s.found_by.trim())).flat_map(|r| [r.a, r.b]).collect());
            (0..items.len()).filter(|&k| (models.is_empty() || takes(&items[k])) && found.as_ref().is_none_or(|f| f.contains(&items[k].id))).collect()
        };
        // the test's scope: its storeys and its property, on both sides
        let storey = |item: &Item| -> &str {
            let foot = item.solid.min.z + 0.3;
            let under = levels.iter().filter(|l| l.1 <= foot).max_by(|x, y| x.1.total_cmp(&y.1));
            under.or_else(|| levels.iter().min_by(|x, y| x.1.total_cmp(&y.1))).map_or("", |l| l.0.as_str())
        };
        // what the test leaves out: elements its exceptions say so of, on both sides
        let except = crate::collab::except::Exceptions::parse(&rule.except);
        let excepted = |item: &Item| {
            if except.is_empty() {
                return false;
            }
            let props = model.props.get(&item.id);
            let property = |name: &str| props.and_then(|p| field(p, name)).map(str::to_string);
            let facts = crate::collab::except::Facts {
                class: &item.class,
                name: props.and_then(|p| field(p, "Name")).unwrap_or(""),
                layer: &model.layers[item.layer].name,
                model: models.get(item.model.min(models.len().saturating_sub(1))).map_or("", |m| m.0.as_str()),
                property: &property,
            };
            except.leaves_out(&facts)
        };
        let in_scope = |k: &usize| {
            let item = &items[*k];
            !excepted(item) && (rule.storeys.trim().is_empty() || rule.takes_storey(storey(item)))
                && (rule.property.is_empty() || model.props.get(&item.id).and_then(|p| field(p, &rule.property)).is_some_and(|v| crate::collab::rules::matches(&rule.value, v)))
        };
        let (a, b): (Vec<usize>, Vec<usize>) = (side(&rule.a).into_iter().filter(in_scope).collect(), side(&rule.b).into_iter().filter(in_scope).collect());
        let solids = |side: &[usize]| side.iter().map(|&k| items[k].solid.clone()).collect::<Vec<_>>();
        if rule.kind == ClashKind::Measure {
            // each element of the first side that measures less or more than the bounds say
            for &k in &a {
                if cancel.load(Ordering::Relaxed) || rows.len() >= most {
                    break;
                }
                let item = &items[k];
                let value = rule.measure.of(&item.solid);
                if !crate::collab::measure::outside(value, rule.bound_min, rule.bound_max) {
                    continue;
                }
                rows.push(ClashRow {
                    rule: rule.name.clone(),
                    severity: rule.severity,
                    a: item.id,
                    b: item.id,
                    a_name: element_name(model, item.id),
                    b_name: element_name(model, item.id),
                    kind: Kind::Measured(rule.measure),
                    at: ((item.solid.min + item.solid.max) / 2.0).to_array(),
                    distance: value,
                    decision: if rule.accept { Decision::Accepted } else { Decision::Open },
                    group: rows.len(),
                    copy: false,
                    key: String::new(), assigned: String::new(), note: String::new(),
                    fresh: false,
                    reach: Reach::Partly, nearest: None,
                });
            }
            told.insert(rule.name.clone(), ClashTold { elsewhere, whole: rows.len() < most });
            continue;
        }
        if matches!(rule.kind, ClashKind::Measure | ClashKind::Must) {
            tested.insert(rule.name.clone(), a.iter().map(|&k| items[k].id).collect());
        }
        if rule.kind == ClashKind::Must {
            // each element of the first side holds, of the second side, a count or a sum: the
            // rows are of those that hold less or more than the bounds say
            let held = crate::collab::measure::held(&solids(&a), &solids(&b), rule.measure, &|i, j| items[a[i]].id == items[b[j]].id);
            for (&k, value) in a.iter().zip(held) {
                if cancel.load(Ordering::Relaxed) || rows.len() >= most {
                    break;
                }
                let item = &items[k];
                if !crate::collab::measure::outside(value, rule.bound_min, rule.bound_max) {
                    continue;
                }
                rows.push(ClashRow {
                    rule: rule.name.clone(),
                    severity: rule.severity,
                    a: item.id,
                    b: item.id,
                    a_name: element_name(model, item.id),
                    b_name: element_name(model, item.id),
                    kind: Kind::Counted(rule.measure),
                    at: ((item.solid.min + item.solid.max) / 2.0).to_array(),
                    distance: value,
                    decision: if rule.accept { Decision::Accepted } else { Decision::Open },
                    group: rows.len(),
                    copy: false,
                    key: String::new(), assigned: String::new(), note: String::new(),
                    fresh: false,
                    reach: Reach::Partly, nearest: None,
                });
            }
            told.insert(rule.name.clone(), ClashTold { elsewhere, whole: rows.len() < most });
            continue;
        }
        if rule.kind == ClashKind::Frame {
            // each opening of the first side in a wall the test takes: the sides no steel of the
            // second side frames; a pane within another opening is that opening's
            let lower = |k: usize| format!("{} {}", items[k].class, model.layers[items[k].layer].name).to_ascii_lowercase();
            let walls: Vec<usize> = (0..items.len()).filter(|&k| { let l = lower(k); l.starts_with("ifcwall") || l.ends_with("/ walls") || l.ends_with(" walls") || l.starts_with("swall") }).collect();
            let bounds = |k: usize| (items[k].solid.min, items[k].solid.max);
            let steel: Vec<crate::collab::frame::Bounds> = b.iter().map(|&k| bounds(k)).collect();
            let reach = rule.frame_reach_mm.max(0.0) / 1000.0;
            for &o in &a {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let (lo, hi) = bounds(o);
                if (hi.x - lo.x).max(hi.y - lo.y) < 0.2 || a.iter().any(|&p| p != o && crate::collab::frame::within(bounds(o), bounds(p))) {
                    continue;
                }
                // the wall it is in: the smallest whose box holds its middle
                let mid = (lo + hi) / 2.0;
                let host = walls.iter().copied().filter(|&w| { let (wl, wh) = bounds(w); mid.cmpge(wl - Vec3::splat(0.15)).all() && mid.cmple(wh + Vec3::splat(0.15)).all() })
                    .min_by(|&x, &y| { let v = |k: usize| { let (l, h) = bounds(k); (h - l).x * (h - l).y * (h - l).z }; v(x).total_cmp(&v(y)) });
                let wall_name = host.and_then(|w| model.props.get(&items[w].id).and_then(|p| field(p, "type").or_else(|| field(p, "Name")))).unwrap_or("");
                if !rule.frame_walls.trim().is_empty() && (host.is_none() || !rule.takes_frame_wall(wall_name)) {
                    continue;
                }
                tested.entry(rule.name.clone()).or_default().push(items[o].id);
                let door = lower(o).contains("door") || lower(o).contains("deur");
                let missing = crate::collab::frame::missing((lo, hi), host.map(bounds), &steel, reach, !door);
                if missing == 0 {
                    continue;
                }
                let ia = &items[o];
                let ib = host.map_or(ia, |w| &items[w]);
                rows.push(ClashRow {
                    rule: rule.name.clone(),
                    severity: rule.severity,
                    a: ia.id,
                    b: ib.id,
                    a_name: element_name(model, ia.id),
                    b_name: element_name(model, ib.id),
                    kind: Kind::Unframed,
                    at: mid.to_array(),
                    // the sides that are missing, as bits
                    distance: missing as f32,
                    decision: if rule.accept { Decision::Accepted } else { Decision::Open },
                    group: rows.len(),
                    copy: false,
                    key: String::new(), assigned: String::new(), note: String::new(),
                    fresh: false,
                    reach: Reach::Partly, nearest: None,
                });
            }
            told.insert(rule.name.clone(), ClashTold { elsewhere, whole: rows.len() < most });
            continue;
        }
        if rule.kind == ClashKind::Sight {
            // each element of the first side has to be seen from the room it is in: from places
            // at eye height all over it (or, without a room, around it), no further off than the
            // test says; what of the second side stands in more of those lines than the test
            // allows hides it. What an eye sees through is no hindrance.
            let lower = |k: usize| items[k].class.to_ascii_lowercase();
            let open = |k: usize| ["ifcspace", "ifcopening", "ifcwindow", "ifcvirtual", "ifccurtainwall", "ifcrailing"].iter().any(|c| lower(k).starts_with(c));
            let rooms: Vec<usize> = (0..items.len()).filter(|&k| lower(k) == "ifcspace").collect();
            for &t in &a {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                if !rule.takes_sight_name(model.props.get(&items[t].id).and_then(|p| field(p, "Name")).unwrap_or("")) {
                    continue;
                }
                tested.entry(rule.name.clone()).or_default().push(items[t].id);
                let target = &items[t].solid;
                let centre = (target.min + target.max) / 2.0;
                let room = rooms.iter().map(|&k| &items[k].solid).filter(|s| centre.cmpge(s.min - Vec3::splat(0.3)).all() && centre.cmple(s.max + Vec3::splat(0.3)).all()).min_by(|x, y| (x.max - x.min).length_squared().total_cmp(&(y.max - y.min).length_squared()));
                let reach = rule.sight_m.max(1.0);
                let (lo, hi, floor) = match room {
                    Some(r) => (r.min, r.max, r.min.z),
                    None => (centre - Vec3::splat(reach), centre + Vec3::splat(reach), centre.z - 2.2),
                };
                let eye = floor + 1.6;
                let (mut places, mut hidden) = (0usize, 0usize);
                let mut by: HashMap<usize, usize> = HashMap::new();
                const GRID: usize = 6;
                for i in 0..GRID {
                    for j in 0..GRID {
                        let at = |lo: f32, hi: f32, k: usize| lo + (hi - lo) * (k as f32 + 0.5) / GRID as f32;
                        let from = Vec3::new(at(lo.x, hi.x, i), at(lo.y, hi.y, j), eye);
                        let far = from.distance(centre);
                        if far > reach || far < 0.5 {
                            continue;
                        }
                        places += 1;
                        // up to just before it: it does not hide itself
                        let to = centre + (from - centre) / far * 0.1;
                        if let Some(&k) = b.iter().find(|&&k| k != t && !open(k) && clash::segment_hits(&items[k].solid, from, to)) {
                            hidden += 1;
                            *by.entry(k).or_default() += 1;
                        }
                    }
                }
                let Some((&most, _)) = by.iter().max_by_key(|(k, n)| (**n, std::cmp::Reverse(**k))) else { continue };
                if places == 0 || (hidden * 100) as f32 <= rule.sight_blocked_pct * places as f32 {
                    continue;
                }
                let (ia, ib) = (&items[t], &items[most]);
                if !seen.insert((ia.id.min(ib.id), ia.id.max(ib.id))) {
                    continue;
                }
                rows.push(ClashRow {
                    rule: rule.name.clone(),
                    severity: rule.severity,
                    a: ia.id,
                    b: ib.id,
                    a_name: element_name(model, ia.id),
                    b_name: element_name(model, ib.id),
                    kind: Kind::Hidden,
                    at: centre.to_array(),
                    // the share of the places it is not seen from
                    distance: hidden as f32 / places as f32,
                    decision: if rule.accept { Decision::Accepted } else { Decision::Open },
                    group: rows.len(),
                    copy: false,
                    key: String::new(), assigned: String::new(), note: String::new(),
                    fresh: false,
                    reach: Reach::Partly, nearest: None,
                });
            }
            told.insert(rule.name.clone(), ClashTold { elsewhere, whole: rows.len() < most });
            continue;
        }
        let (sa, sb) = (solids(&a), if rule.within() { Vec::new() } else { solids(&b) });
        // a test between models leaves the pairs of one model out, when there is more than one
        let apart = rule.between_models && models.len() > 1;
        let skip = |i: usize, j: usize| apart && items[a[i]].model == items[b[j]].model;
        // a batch at a time, so the run stops when it has as many clashes as it keeps
        let mut full = false;
        clash::clashes_in_batches(&sa, if rule.within() { &sa } else { &sb }, rule.within(), rule.test(), &skip, cancel, &mut |found| {
        for c in found {
            if rows.len() >= most {
                break;
            }
            let (ia, ib) = (&items[a[c.a]], &items[b[c.b]]);
            // a pair two tests find is one clash: it stays with the first
            // their classes may cross further than the test allows
            if c.kind == Kind::Crossing && rule.pair_tolerance(&ia.class, &ib.class).is_some_and(|t| c.distance <= t) {
                continue;
            }
            if ia.id == ib.id {
                continue;
            }
            if !seen.insert((ia.id.min(ib.id), ia.id.max(ib.id))) {
                elsewhere += 1;
                continue;
            }
            let same = |p: Vec3, q: Vec3| (p - q).abs().max_element() < 0.005;
            let copy = c.kind != Kind::Near && ia.class == ib.class && same(ia.solid.min, ib.solid.min) && same(ia.solid.max, ib.solid.max);
            rows.push(ClashRow {
                rule: rule.name.clone(),
                    severity: rule.severity,
                a: ia.id,
                b: ib.id,
                a_name: element_name(model, ia.id),
                b_name: element_name(model, ib.id),
                kind: c.kind,
                at: c.at.to_array(),
                distance: c.distance,
                nearest: c.nearest.map(|[p, q]| [p.to_array(), q.to_array()]),
                decision: if rule.accept { Decision::Accepted } else { Decision::Open },
                group: rows.len(),
                copy,
                key: String::new(), assigned: String::new(), note: String::new(),
                fresh: false,
                reach: if copy { Reach::Through } else { Reach::of(c.kind, c.distance, (ia.solid.min, ia.solid.max), (ib.solid.min, ib.solid.max)) },
            });
        }
        full = rows.len() >= most;
        !full
        });
        told.insert(rule.name.clone(), ClashTold { elsewhere, whole: !full });
    }
    rows
}

/// Checks the files of the models open on a rule set, several at a time: each file is read and
/// checked on its own, so they share the processor's cores. The answers come in the files' order.
pub(crate) fn check_files(files: Vec<(usize, String, PathBuf)>, rules: &RuleSet, cancel: &AtomicBool) -> Vec<Checked> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done: std::sync::Mutex<Vec<(usize, Checked)>> = std::sync::Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 8).min(files.len().max(1));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let k = next.fetch_add(1, Ordering::Relaxed);
                let Some((model, name, path)) = files.get(k) else { break };
                let report = std::panic::catch_unwind(|| check_file(path, rules, cancel)).unwrap_or_else(|_| Err("The check stopped unexpectedly".into()));
                let checked = Checked { model: *model, name: name.clone(), report: report.map(Arc::new) };
                done.lock().unwrap_or_else(|e| e.into_inner()).push((k, checked));
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_else(|e| e.into_inner());
    done.sort_by_key(|(k, _)| *k);
    done.into_iter().map(|(_, checked)| checked).collect()
}

/// Checks one IFC file on a rule set: each IDS in turn, the built-in checks with the first.
pub(crate) fn check_file(path: &std::path::Path, rules: &RuleSet, cancel: &AtomicBool) -> Result<ValidationReport, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let ils = rules.ils.then(|| IlsOptions {
        storey_name_pattern: if rules.storey_pattern.trim().is_empty() { bim_validator_core::DEFAULT_STOREY_PATTERN.into() } else { rules.storey_pattern.clone() },
        file_name: path.file_name().map(|n| n.to_string_lossy().into_owned()),
        ..IlsOptions::default()
    });
    let mut documents = rules.ids.iter().map(|path| crate::collab::rules::ids_text(path)).collect::<Result<Vec<_>, _>>()?;
    documents.extend(rules.own_ids());
    let rooms = rules.rooms.on.then(|| bim_validator_core::RoomOptions { door_width: f64::from(rules.rooms.door_width), door_height: f64::from(rules.rooms.door_height), threshold: f64::from(rules.rooms.threshold), ramp_run: f64::from(rules.rooms.ramp_run) });
    let options = ValidationOptions { ids_xml: None, model_checks: rules.model_checks, ils, rooms };
    bim_validator_core::validate_documents(&bytes, &options, &documents, cancel)
}

// A file error must survive as a report item when the GUI can still check
// the displayed geometry. No file-based specification passed in this case.
pub(super) const FILE_CHECK_ERROR: &str = "IFC-READ";

pub(super) fn partial_report(error: &str, format: &str, l: Language) -> ValidationReport {
    ValidationReport {
        schema: format.to_owned(),
        model: None,
        ids_title: String::new(),
        status: ValidationStatus::NotCheckable,
        specifications: vec![SpecificationResult {
            name: l.text("Bestandscontrole mislukt", "File check failed").into(),
            identifier: Some(FILE_CHECK_ERROR.into()),
            status: ValidationStatus::NotCheckable,
            applicable_count: 0,
            passed_count: 0,
            failed_count: 0,
            findings: Vec::new(),
            reasons: vec![error.to_owned()],
            source: bim_validator_core::RuleSource::ModelChecks,
            severity: Severity::Error,
        }],
    }
}

/// The checks on the elements as they are drawn, with all they need to run in the background.
pub struct ElementChecks {
    model: Option<Arc<Model>>,
    models: Vec<(String, std::ops::Range<usize>)>,
    formats: Vec<String>,
    left: Vec<usize>,
    tests: Vec<ClashRule>,
    language: Language,
}

impl ElementChecks {
    /// Runs them, and adds a rule for each to the reports of the models that have elements it
    /// looks at; when none has, to that of the first model, saying so.
    pub(super) fn add_to(&self, checked: &mut Vec<Checked>, cancel: &AtomicBool) {
        let (Some(model), l) = (self.model.as_ref().filter(|_| !self.tests.is_empty()), self.language) else { return };
        let (mut told, mut tested) = (HashMap::new(), HashMap::new());
        let rows = run_tests(model, &self.models, &self.left, &self.tests, cancel, &mut told, &mut tested);
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        for test in &self.tests {
            let ids = tested.remove(&test.name).unwrap_or_default();
            let of = |id: u64| model.element_key(id).model as usize;
            let mut places: Vec<usize> = ids.iter().map(|&id| of(id)).collect();
            places.sort_unstable();
            places.dedup();
            if places.is_empty() {
                places.extend((0..self.models.len()).find(|k| !self.left.contains(k)));
            }
            for k in places {
                let looked = ids.iter().filter(|&&id| of(id) == k).count();
                let failed: Vec<&ClashRow> = rows.iter().filter(|r| r.rule == test.name && of(r.a) == k).collect();
                let finding = |row: &&ClashRow| {
                    let props = model.props.get(&row.a).map(String::as_str).unwrap_or("");
                    let reason = match row.kind {
                        Kind::Hidden => format!("{:.0}% {} {}", row.distance * 100.0, l.text("van de plekken zonder zicht, door", "of the places without sight, because of"), row.b_name),
                        Kind::Unframed => format!("{} {}", l.text("Geen staal:", "No steel:"), crate::collab::frame::words(row.distance as u8, l == Language::Dutch)),
                        Kind::Measured(m) | Kind::Counted(m) => format!("{}: {}", crate::collab::measure::measure_name(m, l == Language::Dutch), crate::collab::measure::value_text(m, row.distance)),
                        _ => String::new(),
                    };
                    bim_validator_core::Finding {
                        comparison: None,
                        express_id: model.element_key(row.a).source as u32,
                        global_id: field(props, "GlobalId").map(str::to_string),
                        entity_type: field(props, "IfcType").unwrap_or("").to_ascii_uppercase(),
                        facet: "element".into(),
                        status: ValidationStatus::Failed,
                        reason,
                        name: field(props, "Name").map(str::to_string),
                        storey: None,
                    }
                };
                let mut reasons = Vec::new();
                if looked == 0 {
                    reasons.push(match test.kind {
                        ClashKind::Sight => format!("{} ({})", l.text("Geen elementen met zo'n naam in het model", "No elements of such a name in the model"), test.sight_names),
                        ClashKind::Frame => l.text("Geen ramen of deuren gevonden in de wanden waar deze controle over gaat", "No windows or doors found in the walls this check is about").to_string(),
                        _ => l.text("Geen elementen gevonden waar deze controle over gaat", "No elements found that this check is about").to_string(),
                    });
                }
                let spec = SpecificationResult {
                    name: test.name.clone(),
                    identifier: None,
                    status: if looked == 0 { ValidationStatus::NotCheckable } else if failed.is_empty() { ValidationStatus::Passed } else { ValidationStatus::Failed },
                    applicable_count: looked,
                    passed_count: looked.saturating_sub(failed.len()),
                    failed_count: failed.len(),
                    findings: failed.iter().map(finding).collect(),
                    reasons,
                    source: bim_validator_core::RuleSource::ModelChecks,
                    severity: Severity::Error,
                };
                // a model without a report gets one, and one whose file could not be read too
                let format = self.formats.get(k).map(String::as_str).unwrap_or("");
                if !checked.iter().any(|c| c.model == k) {
                    let report = ValidationReport { schema: format.to_string(), ids_title: String::new(), status: ValidationStatus::Passed, specifications: Vec::new(), model: None };
                    checked.push(Checked { model: k, name: self.models[k].0.clone(), report: Ok(Arc::new(report)) });
                    checked.sort_by_key(|c| c.model);
                }
                let Some(c) = checked.iter_mut().find(|c| c.model == k) else { continue };
                if let Err(e) = &c.report {
                    c.report = Ok(Arc::new(partial_report(e, format, l)));
                }
                if let Ok(report) = &mut c.report {
                    Arc::make_mut(report).specifications.push(spec);
                }
            }
        }
    }
}

/// The quality of what was checked as a number from 0 to 100 and a letter (A from 90, B from 80,
/// C from 70, D from 60, else E): of each rule the share of its elements that pass, a rule that
/// fails the report counting twice as much as a warning. None when nothing was checked.
pub fn quality_score<'a>(specs: impl Iterator<Item = &'a SpecificationResult>) -> Option<(u8, char)> {
    let (mut sum, mut weight) = (0.0f64, 0.0f64);
    for s in specs {
        if s.status == ValidationStatus::NotCheckable {
            if s.source == bim_validator_core::RuleSource::ModelChecks && s.identifier.as_deref() == Some(FILE_CHECK_ERROR) {
                return None;
            }
            continue;
        }
        let w = if s.severity == Severity::Warning { 1.0 } else { 2.0 };
        let share = if s.applicable_count > 0 { s.passed_count as f64 / s.applicable_count as f64 } else if s.status == ValidationStatus::Passed { 1.0 } else { 0.0 };
        sum += w * share;
        weight += w;
    }
    (weight > 0.0).then(|| {
        let score = (100.0 * sum / weight).round().clamp(0.0, 100.0) as u8;
        (score, match score { 90.. => 'A', 80.. => 'B', 70.. => 'C', 60.. => 'D', _ => 'E' })
    })
}

#[easy_ext::ext(RunExt)]
pub impl App {
    /// The value of a property of an element of the open model, by the name the groups are
    /// made by: nothing when it has none.
    fn clash_group_value(&self, id: u64) -> String {
        let name = self.collab.group_property.trim();
        self.model.as_ref().and_then(|m| m.props.get(&id)).and_then(|p| field(p, name)).unwrap_or("").to_string()
    }

    /// Puts the clashes in groups the way the panel asks: also by the property chosen.
    fn group_rows(&self, rows: &mut Vec<ClashRow>, by: Grouping) {
        group_clashes_with(rows, by, &|r| self.clash_group_value(r.a));
    }

    /// The topic of a clash: what clashes, and a viewpoint on it.
    fn collab_clash_topic(&self, row: &ClashRow, l: Language) -> Topic {
        let mut topic = Topic::new(&format!("{}: {} × {}", row.rule, row.a_name, row.b_name), &self.collab.author);
        topic.kind = "Clash".into();
        // as heavy as its test says, and the classes of its two elements as labels
        topic.priority = match row.severity {
            crate::collab::rules::Severity::Critical => "Critical",
            crate::collab::rules::Severity::Moderate => "Normal",
            crate::collab::rules::Severity::Low => "Low",
        }
        .into();
        topic.labels = self.class_labels(&[row.a, row.b]);
        let mm = (row.distance * 1000.0).round();
        topic.description = match row.kind {
            Kind::Crossing => format!("{} {mm} mm", l.text("De elementen doorsnijden elkaar over", "The elements cross by")),
            Kind::Inside => l.text("Het ene element ligt binnen het andere", "One element lies inside the other").to_string(),
            Kind::Near => format!("{} {mm} mm", l.text("De elementen liggen op", "The elements are apart by")),
            Kind::Above => l.text("Het eerste element ligt {mm} mm boven het tweede", "The first element lies {mm} mm above the second").replace("{mm}", &format!("{mm}")),
            Kind::Measured(m) => format!("{}: {} {}", l.text("Het element valt buiten de grenzen", "The element is outside the bounds"), crate::collab::measure::measure_name(m, l == Language::Dutch), crate::collab::measure::value_text(m, row.distance)),
            Kind::Counted(m) => format!("{}: {} {}", l.text("Het element bevat te weinig of te veel", "The element holds too little or too much"), crate::collab::measure::measure_name(m, l == Language::Dutch), crate::collab::measure::value_text(m, row.distance)),
            Kind::Hidden => format!("{} {:.0}% {}", l.text("Het eerste element is vanaf", "The first element is out of sight from"), row.distance * 100.0, l.text("van de plekken in zijn ruimte niet te zien: het tweede staat ervoor", "of the places in its room: the second stands before it")),
            Kind::Unframed => format!("{} {}", l.text("Om het kozijn ontbreekt staal:", "Steel is missing around the frame:"), crate::collab::frame::words(row.distance as u8, l == Language::Dutch)),
        };
        // whom the clash was given to and what was said of it go with the issue
        if !row.assigned.is_empty() {
            topic.assigned_to = row.assigned.clone();
        }
        if !row.note.trim().is_empty() {
            topic.description = format!("{}\n\n{}", topic.description, row.note.trim());
        }
        let reach = self.model.as_ref().and_then(|m| Some(m.element_bounds(row.a)?.radius().max(m.element_bounds(row.b)?.radius()))).unwrap_or(2.0);
        let mut view = self.collab_viewpoint_at(Vec3::from_array(row.at), reach.min(6.0), &[row.a, row.b]);
        // the shortest distance, as a dimension line in the viewpoint
        if let Some([p, q]) = row.nearest {
            view.lines.push((self.collab_to_world(Vec3::from_array(p)), self.collab_to_world(Vec3::from_array(q))));
        }
        topic.viewpoints.push(view);
        topic
    }

    /// The key of a clash that lasts from one run to the next: its two elements by GlobalId
    /// (else by their number), the lesser first.
    fn collab_clash_key(&self, c: &ClashRow) -> String {
        let of = |id: u64| self.collab_guid_of(id).filter(|g| !g.is_empty()).unwrap_or_else(|| format!("#{id}"));
        let (a, b) = (of(c.a), of(c.b));
        if a <= b { format!("{a}|{b}") } else { format!("{b}|{a}") }
    }

    /// Whether open model `k` is one to clash: each is, unless it was left out.
    fn clashes_model(&self, k: usize) -> bool {
        self.models.len() < 2 || self.models.get(k).is_some_and(|e| !self.collab.unclashed_models.contains(&e.model.path))
    }

    /// Whether the last run looked for clash `memo` of the rule set at place `set`: its test ran
    /// and neither of its elements is of a model left out. Only then its absence says something.
    fn clash_looked_for(&self, set: usize, memo: &crate::collab::rules::ClashMemo) -> bool {
        let state = &self.collab;
        let told = state.clash_told.lock().unwrap_or_else(|e| e.into_inner());
        let whole = |shown: &str| told.get(shown).is_none_or(|t| t.whole);
        let ran = state.clash_tests.is_empty() || state.clash_tests.iter().any(|(shown, k, own)| *k == set && *own == memo.rule && whole(shown));
        ran && (state.clash_left.is_empty() || !memo.key.split('|').any(|key| state.clash_left.contains(key)))
    }

    /// Keeps the clashes as they are now in the rule sets they are of, with what was decided on
    /// them, for the next run to compare with. What the last run did not look for (a test that
    /// was off, a model left out) stays as it was remembered. Nothing when there are no
    /// clashes: what was remembered stays.
    fn collab_remember(&mut self) {
        use crate::collab::rules::ClashMemo;
        if (self.collab.clashes.is_empty() && self.collab.clashes_aside.is_empty()) || self.collab.partial_run {
            return;
        }
        let of: HashMap<&str, (usize, String)> = self.collab.clash_tests.iter().map(|(shown, k, own)| (shown.as_str(), (*k, own.clone()))).collect();
        let rows: Vec<(usize, ClashMemo)> = self
            .collab
            .clashes
            .iter()
            .chain(&self.collab.clashes_aside)
            .map(|c| {
                let (set, rule) = of.get(c.rule.as_str()).cloned().unwrap_or_else(|| self.collab.clash_test_of(&c.rule));
                (set, ClashMemo { key: if c.key.is_empty() { self.collab_clash_key(c) } else { c.key.clone() }, decision: c.decision.key().into(), rule, a: c.a_name.clone(), b: c.b_name.clone(), at: c.at, assigned: c.assigned.clone(), note: c.note.clone() })
            })
            .collect();
        let now: HashMap<&str, (usize, &ClashMemo)> = rows.iter().map(|(set, memo)| (memo.key.as_str(), (*set, memo))).collect();
        for k in self.collab.clash_memory_sets() {
            let Some(before) = self.collab.rule_sets.get(k).map(|r| r.clash_memory.clone()) else { continue };
            let mut memory: Vec<ClashMemo> = rows.iter().filter(|(set, _)| *set == k).map(|(_, memo)| memo.clone()).collect();
            for old in before {
                match now.get(old.key.as_str()) {
                    Some((set, _)) if *set == k => {}
                    // found by a test of another set this time: one clash, one decision
                    Some((_, memo)) => memory.push(ClashMemo { rule: old.rule, ..(*memo).clone() }),
                    None if !self.clash_looked_for(k, &old) => memory.push(old),
                    None => {}
                }
            }
            self.collab.rule_sets[k].clash_memory = memory;
        }
    }

    /// The checks on the elements as they are drawn that `tests` ask, on the models to check.
    fn element_checks(&self, tests: Vec<ClashRule>) -> ElementChecks {
        ElementChecks {
            model: self.model.clone(),
            models: self.clash_models(),
            formats: self.models.iter().map(|e| e.model.format.to_string()).collect(),
            left: (0..self.models.len()).filter(|&k| !self.checks_model(k)).collect(),
            tests,
            language: self.collab.language,
        }
    }

    /// The tests ticked, of all the rule sets ticked, for the run about to begin: notes what
    /// they are of, and which models are left out. A name two rule sets share gets the name of
    /// its set before it. A command (`all`) runs every test of the rule set it chose, also those
    /// the panel has among the checks.
    fn clash_plan(&mut self, all: bool) -> Vec<ClashRule> {
        let places = if all && !self.collab.clash_sets_ticked { vec![self.collab.rule_set] } else { self.collab.clash_set_places() };
        let (mut tests, mut names): (Vec<ClashRule>, Vec<(String, usize, String)>) = (Vec::new(), Vec::new());
        for &k in &places {
            let mut own = self.collab.rule_sets[k].clash_rules();
            own.retain(|r| all || is_clash(r));
            own.extend(self.class_clash_tests_of(k));
            let set = self.collab.rule_sets[k].name.clone();
            let taken: Vec<String> = own.iter().map(|r| r.name.clone()).filter(|n| names.iter().any(|(shown, of, _)| shown == n && *of != k)).collect();
            let shown = |name: &str| if taken.iter().any(|t| t.trim().eq_ignore_ascii_case(name.trim())) { format!("{set} · {}", name.trim()) } else { name.to_string() };
            for mut rule in own {
                let name = shown(&rule.name);
                if !names.iter().any(|(n, _, _)| *n == name) {
                    names.push((name.clone(), k, rule.name.clone()));
                }
                rule.name = name;
                (rule.a.found_by, rule.b.found_by) = (shown(&rule.a.found_by), shown(&rule.b.found_by));
                tests.push(rule);
            }
        }
        self.collab.clashed_sets = places;
        self.collab.clash_tests = names;
        self.collab.clash_ran = Some(self.clash_asked());
        self.note_clash_left();
        tests
    }

    /// The models left out of the clash tests, by place; and notes the keys of their elements.
    fn note_clash_left(&mut self) {
        let left = self.clash_left_models();
        self.collab.clash_left = match &self.model {
            Some(_) if !left.is_empty() => {
                self.clash_left_ids().into_iter().map(|id| self.collab_guid_of(id).filter(|g| !g.is_empty()).unwrap_or_else(|| format!("#{id}"))).collect()
            }
            _ => Default::default(),
        };
    }

    fn clash_left_models(&self) -> Vec<usize> {
        (0..self.models.len()).filter(|&k| !self.clashes_model(k)).collect()
    }

    /// What a run would be asked now.
    fn clash_asked(&self) -> crate::app::kinds::validator::collab::ClashAsked {
        let sets = || self.collab.clash_set_places().into_iter().map(|k| &self.collab.rule_sets[k]).collect::<Vec<_>>();
        crate::app::kinds::validator::collab::ClashAsked {
            tests: sets().iter().flat_map(|r| r.clash_rules()).filter(is_clash).collect(),
            pairs: sets().iter().flat_map(|r| r.class_matrix.iter().filter(|p| p.on).cloned()).collect(),
            models: self.models.iter().enumerate().filter(|(k, _)| self.clashes_model(*k)).map(|(_, e)| e.model.path.clone()).collect(),
        }
    }

    /// Whether the clashes shown are not of what is ticked now: other tests, or a model ticked
    /// since that was not clashed. (Those of a selection are what they are.)
    fn clash_stale(&self) -> bool {
        let Some(ran) = self.collab.clash_ran.as_ref().filter(|_| !self.collab.partial_run) else { return false };
        let now = self.clash_asked();
        ran.tests != now.tests || ran.pairs != now.pairs || now.models.iter().any(|m| !ran.models.contains(m))
    }

    /// Runs `tests` in the background; the clashes come as [`Event::Clashed`].
    fn clash_job(&mut self, tests: Vec<ClashRule>) -> Task<Message> {
        let Some(model) = self.model.clone() else { return Task::none() };
        let models = self.clash_models();
        let left = self.clash_left_models();
        self.collab.tab = Tab::Clashes;
        self.collab.clash_sets_open = false;
        self.collab.cancel = Arc::new(AtomicBool::new(false));
        self.collab.run += 1;
        self.collab.running = true;
        self.collab.clashing = true;
        self.collab.clashes.clear();
        self.collab.clashes_aside.clear();
        self.collab.clash = None;
        self.collab.open_test = None;
        self.collab.notice = None;
        // (a run of its own to write to: one that was stopped may still be writing to the last)
        self.collab.clash_told = Default::default();
        let (run, cancel, tell) = (self.collab.run, self.collab.cancel.clone(), self.collab.clash_told.clone());
        job(move || {
            let found = std::panic::catch_unwind(|| {
                let mut told = HashMap::new();
                (run_clashes_among(&model, &models, &left, &tests, &cancel, &mut told), told)
            });
            let (rows, told) = found.unwrap_or_default();
            *tell.lock().unwrap_or_else(|e| e.into_inner()) = told;
            Event::Clashed(run, rows)
        })
    }

    /// The open models as a run takes them: the name of each, and its layers.
    fn clash_models(&self) -> Vec<(String, std::ops::Range<usize>)> {
        self.models.iter().map(|e| (e.model.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), e.layers.clone())).collect()
    }

    /// The elements of the models left out of the clash tests.
    fn clash_left_ids(&self) -> std::collections::HashSet<u64> {
        let Some(model) = &self.model else { return Default::default() };
        let layers = self.clash_left_models().into_iter().flat_map(|k| self.models[k].layers.clone());
        layers.filter_map(|l| model.layers.get(l)).flat_map(|layer| layer.elements.iter().map(|e| e.0)).collect()
    }

    /// The clashes as the list has them: each test of the last run in its order (the name in
    /// the list), with the groups of its clashes that show, each by the places of its rows.
    fn clash_list(&self) -> Vec<(String, Vec<Vec<usize>>)> {
        let state = &self.collab;
        let hidden = |k: usize| !state.show_accepted && state.clashes[k].decision == Decision::Accepted && state.clash != Some(k);
        let mut tests: Vec<(String, Vec<Vec<usize>>)> = state.clash_tests.iter().map(|t| (t.0.clone(), Vec::new())).collect();
        let mut at: HashMap<&str, usize> = state.clash_tests.iter().enumerate().map(|(k, t)| (t.0.as_str(), k)).collect();
        for group in self.collab_groups() {
            let rule = state.clashes[group[0]].rule.as_str();
            let k = *at.entry(rule).or_insert_with(|| {
                tests.push((rule.to_string(), Vec::new()));
                tests.len() - 1
            });
            let shown: Vec<usize> = group.into_iter().filter(|&k| !hidden(k)).collect();
            if !shown.is_empty() {
                tests[k].1.push(shown);
            }
        }
        tests
    }

    /// Opens the list of clashes where group `g` is (and clash `k` in it): its rule set, its
    /// test and its page.
    fn clash_list_open(&mut self, g: usize, k: Option<usize>) {
        let Some(rule) = self.collab.clashes.iter().find(|c| c.group == g).map(|c| c.rule.clone()) else { return };
        let set = self.collab.clash_test_of(&rule).0;
        self.collab.folded_clash_sets.remove(&set);
        let list = self.clash_list();
        let groups = list.iter().find(|(name, _)| *name == rule).map(|(_, groups)| groups.as_slice()).unwrap_or(&[]);
        let at = groups.iter().position(|rows| self.collab.clashes[rows[0]].group == g);
        let row = at.and_then(|at| groups[at].iter().position(|&row| Some(row) == k));
        self.collab.clash_page = at.unwrap_or(0) / CLASH_PAGE;
        self.collab.clash_group_page = row.unwrap_or(0) / CLASH_PAGE;
        self.collab.open_test = Some(rule);
    }

    /// Takes the clashes a run found: each gets its lasting key and, where the run before had
    /// it, the decision made on it then; the others are new. What the run before had and this one
    /// has not is solved. The run is added to the runs so far. A run of a selection only takes
    /// the decisions over.
    fn collab_take_clashes(&mut self, rows: &mut [ClashRow]) {
        let sets = self.collab.clash_memory_sets();
        // what the sets of this run remember, each clash once: with a decision before without
        let mut memory: Vec<crate::collab::rules::ClashMemo> = Vec::new();
        let mut looked: Vec<bool> = Vec::new();
        let mut place: HashMap<String, usize> = HashMap::new();
        for &k in &sets {
            for memo in self.collab.rule_sets.get(k).map(|r| r.clash_memory.as_slice()).unwrap_or(&[]) {
                let sought = self.clash_looked_for(k, memo);
                match place.get(&memo.key) {
                    Some(&at) => {
                        looked[at] |= sought;
                        if matches!(memory[at].decision.as_str(), "" | "open") {
                            memory[at] = memo.clone();
                        }
                    }
                    None => {
                        place.insert(memo.key.clone(), memory.len());
                        memory.push(memo.clone());
                        looked.push(sought);
                    }
                }
            }
        }
        let known: HashMap<&str, &crate::collab::rules::ClashMemo> = memory.iter().map(|m| (m.key.as_str(), m)).collect();
        let compared = !memory.is_empty() && !self.collab.partial_run;
        // a test that ran for the first time has nothing new: there is no run before to compare with
        let first_time: std::collections::HashSet<String> = self
            .collab
            .clash_tests
            .iter()
            .filter(|(_, k, own)| {
                self.collab.rule_sets.get(*k).is_some_and(|r| !(r.clash_runs.is_empty() && !r.clash_memory.is_empty()) && !r.clash_runs.iter().any(|run| run.tests.is_empty() || run.tests.contains(own)) && !r.clash_memory.iter().any(|m| m.rule == *own))
            })
            .map(|t| t.0.clone())
            .collect();
        let named: HashMap<&str, &str> = self.collab.clash_tests.iter().map(|t| (t.0.as_str(), t.2.as_str())).collect();
        let mut found = std::collections::HashSet::new();
        for c in rows.iter_mut() {
            c.key = self.collab_clash_key(c);
            found.insert(c.key.clone());
        }
        // an element modelled anew has another key: its clash is the one of the run before in
        // the same test, between elements of the same names, within half a metre
        let mut again: HashMap<String, &crate::collab::rules::ClashMemo> = HashMap::new();
        let mut taken = std::collections::HashSet::new();
        for c in rows.iter().filter(|c| !known.contains_key(c.key.as_str())) {
            let same = |m: &&crate::collab::rules::ClashMemo| {
                m.rule == named.get(c.rule.as_str()).copied().unwrap_or(c.rule.as_str()) && ((m.a == c.a_name && m.b == c.b_name) || (m.a == c.b_name && m.b == c.a_name)) && !found.contains(&m.key) && !taken.contains(&m.key) && Vec3::from_array(m.at).distance(Vec3::from_array(c.at)) < 0.5
            };
            if let Some(memo) = memory.iter().filter(same).min_by(|x, y| Vec3::from_array(x.at).distance(Vec3::from_array(c.at)).total_cmp(&Vec3::from_array(y.at).distance(Vec3::from_array(c.at)))) {
                taken.insert(memo.key.clone());
                again.insert(c.key.clone(), memo);
            }
        }
        found.extend(taken);
        for c in rows.iter_mut() {
            match known.get(c.key.as_str()).or_else(|| again.get(c.key.as_str())) {
                Some(memo) => {
                    c.decision = Decision::parse(&memo.decision).unwrap_or_default();
                    (c.assigned, c.note) = (memo.assigned.clone(), memo.note.clone());
                }
                None => c.fresh = compared && !first_time.contains(&c.rule),
            }
        }
        if self.collab.partial_run {
            return;
        }
        self.collab.compared = compared;
        self.collab.resolved = memory.iter().zip(&looked).filter(|(m, looked)| **looked && !found.contains(&m.key)).map(|(m, _)| m.clone()).collect();
        let date = crate::export::ifcx::timestamp();
        let minute = |stamp: String| stamp.get(..16).unwrap_or(&stamp).replace('T', " ");
        // the models it ran on, each with when its file was last written
        let models = self
            .models
            .iter()
            .enumerate()
            .filter(|(k, _)| self.clashes_model(*k))
            .map(|(_, e)| {
                let written = std::fs::metadata(&e.model.path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
                let name = e.model.path.file_name().map_or_else(|| e.model.path.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
                (name, written.map_or(String::new(), |d| minute(crate::export::ifcx::timestamp_of(d.as_secs() as i64))))
            })
            .collect();
        let run = crate::collab::rules::ClashRun {
            models,
            date: minute(date),
            total: rows.len(),
            new: rows.iter().filter(|c| c.fresh).count(),
            resolved: self.collab.resolved.len(),
            open: rows.iter().filter(|c| c.decision != Decision::Accepted).count(),
            per_test: {
                let mut per: Vec<(String, usize)> = Vec::new();
                for c in rows.iter().filter(|c| c.decision != Decision::Accepted) {
                    match per.iter_mut().find(|(name, _)| *name == c.rule) {
                        Some(found) => found.1 += 1,
                        None => per.push((c.rule.clone(), 1)),
                    }
                }
                per
            },
            tests: Vec::new(),
            sets: if sets.len() > 1 { sets.iter().filter_map(|&k| self.collab.rule_sets.get(k)).map(|r| r.name.clone()).collect() } else { Vec::new() },
        };
        for k in sets {
            let tests = self.collab.clash_tests.iter().filter(|t| t.1 == k).map(|t| t.2.clone()).collect();
            let Some(rules) = self.collab.rule_sets.get_mut(k) else { continue };
            rules.clash_runs.push(crate::collab::rules::ClashRun { tests, ..run.clone() });
            // the last hundred are enough to see where it goes
            let extra = rules.clash_runs.len().saturating_sub(100);
            rules.clash_runs.drain(..extra);
        }
    }

    /// What the issues and the decisions on the clashes are now, as one number: a change in them
    /// changes it.
    fn collab_share_mark(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for t in &self.collab.issues.topics {
            (&t.guid, &t.modified_date, &t.status, &t.title, t.comments.len(), t.viewpoints.len()).hash(&mut h);
        }
        for c in &self.collab.clashes {
            (&c.key, c.decision.key()).hash(&mut h);
        }
        self.collab.share_removed.hash(&mut h);
        h.finish()
    }

    /// Brings the issues and the decisions on clashes here and in the shared folder to the
    /// same; `say` tells what it did also when that is nothing.
    fn collab_sync(&mut self, say: bool) {
        let Some(folder) = self.collab.share_folder.clone() else { return };
        let l = self.collab.language;
        let removed = std::mem::take(&mut self.collab.share_removed);
        let before = self.collab.issues.clone();
        let mut done = match crate::collab::share::sync_issues(&folder, &mut self.collab.issues, &removed) {
            Ok(done) => done,
            Err(e) => {
                self.collab.share_removed = removed;
                self.collab.share_seen = self.collab_share_mark();
                self.collab_note(Tone::Error, format!("{}: {e}", l.text("Delen lukt niet", "Sharing failed")));
                return;
            }
        };
        let mine: Vec<(String, String)> = self.collab.clashes.iter().map(|c| (c.key.clone(), c.decision.key().to_string())).collect();
        let now = bim_bcf::issues::now();
        let author = self.collab.author.clone();
        match crate::collab::share::sync_decisions(&folder, &mine, &mut self.collab.share_known, &author, &now, &mut done) {
            Ok(take) => {
                for (key, decision) in take {
                    if let (Some(c), Some(d)) = (self.collab.clashes.iter_mut().find(|c| c.key == key), Decision::parse(&decision)) {
                        c.decision = d;
                    }
                }
            }
            Err(e) => self.collab_note(Tone::Error, format!("{}: {e}", l.text("Delen lukt niet", "Sharing failed"))),
        }
        if self.collab.topic.as_ref().is_some_and(|g| !self.collab.issues.topics.iter().any(|t| &t.guid == g)) {
            self.collab.topic = None;
        }
        self.collab.share_seen = self.collab_share_mark();
        // what the others changed in the issues, unless there is nothing new to tell
        let from = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| folder.display().to_string());
        let overview = Overview::of(&from, &before, &self.collab.issues);
        if overview.total() > 0 {
            self.collab.overview = Some(overview);
        }
        if say || done.pulled + done.removed + done.decisions_pulled > 0 {
            let got = done.pulled + done.removed + done.decisions_pulled;
            let sent = done.pushed + done.decisions_pushed;
            self.collab_note(Tone::Success, format!("{}: {got} {} · {sent} {}", l.text("Gedeelde map", "Shared folder"), l.text("opgehaald", "taken over"), l.text("weggeschreven", "written")));
        }
    }

    /// The groups of the clashes, each as the places of its rows, in their order.
    fn collab_groups(&self) -> Vec<Vec<usize>> {
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for (k, c) in self.collab.clashes.iter().enumerate() {
            match groups.last_mut() {
                Some(last) if self.collab.clashes[last[0]].group == c.group => last.push(k),
                _ => groups.push(vec![k]),
            }
        }
        groups
    }

    /// The topic of a group of clashes: what they share, each clash in the description, and a
    /// viewpoint on all of them.
    fn collab_group_topic(&self, rows: &[&ClashRow], l: Language) -> Topic {
        let shared = group_title(rows);
        let (words, priority) = self.clash_words(rows, l);
        let title = words.map_or(shared.clone(), |w| format!("{w} · {shared}"));
        let mut topic = Topic::new(&format!("{}: {title} ({} {})", rows[0].rule, rows.len(), l.text("clashes", "clashes")), &self.collab.author);
        topic.kind = "Clash".into();
        topic.priority = priority.bcf().into();
        topic.description = rows
            .iter()
            .take(30)
            .map(|r| format!("{} × {}: {} mm", r.a_name, r.b_name, (r.distance * 1000.0).round()))
            .chain((rows.len() > 30).then(|| format!("+ {}", rows.len() - 30)))
            .collect::<Vec<_>>()
            .join("\n");
        // whom the group was given to (when all its clashes are for one person) and what was said of it
        if let Some(person) = rows.first().map(|r| r.assigned.as_str()).filter(|a| !a.is_empty() && rows.iter().all(|r| r.assigned == *a)) {
            topic.assigned_to = person.to_string();
        }
        let mut remarks: Vec<&str> = rows.iter().map(|r| r.note.trim()).filter(|n| !n.is_empty()).collect();
        remarks.dedup();
        let middle = rows.iter().map(|r| Vec3::from_array(r.at)).sum::<Vec3>() / rows.len() as f32;
        let reach = rows.iter().map(|r| Vec3::from_array(r.at).distance(middle)).fold(1.0f32, f32::max);
        let mut ids: Vec<u64> = rows.iter().flat_map(|r| [r.a, r.b]).collect();
        ids.sort_unstable();
        ids.dedup();
        topic.viewpoints.push(self.collab_viewpoint_at(middle, reach.min(30.0), &ids));
        // each remark is a comment on the issue, at its view
        let at = topic.viewpoints.first().map(|v| v.guid.clone());
        for remark in remarks {
            topic.comment(remark, &self.collab.author, at.clone());
        }
        topic
    }
}
