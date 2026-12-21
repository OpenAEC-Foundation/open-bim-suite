//! The command `construction_aids`: what building the foundation needs beside the foundation
//! itself, made from the piles and the footings in sight as a model of its own (see
//! `suite_domain::scene::stages`): the length the piles are driven over their heads, their
//! starter bars, the cages of the footing beams and the formwork, and the equipment of the site
//! beside it (`suite_domain::scene::equipment`). The model comes back as the
//! text of an IFCX file, for whoever asked to keep among the models of the project.

use crate::app::App;
use serde_json::{json, Value};
use suite_domain::scene::equipment::{equipment, Block, Place};
use suite_domain::scene::stages::{aids, Cage, Host, Settings};

type Answer = Result<Value, String>;

/// A length given in millimetres, as metres.
fn mm(v: Option<&Value>) -> Option<f32> {
    v.and_then(Value::as_f64).filter(|n| n.is_finite() && *n >= 0.0).map(|n| (n / 1000.0) as f32)
}

fn cage(v: &Value) -> Result<Cage, String> {
    let name = v.get("name").and_then(Value::as_str).unwrap_or("A").to_string();
    let bars = |key: &str| -> Result<(u32, f32), String> {
        let pair = v.get(key).and_then(Value::as_array).filter(|p| p.len() == 2).ok_or(format!("cage {name}: {key} is [how many, diameter in mm]"))?;
        Ok((pair[0].as_u64().unwrap_or(0) as u32, mm(pair.get(1)).unwrap_or(0.0)))
    };
    let stirrups = v.get("stirrups").and_then(Value::as_array).filter(|p| p.len() == 2).ok_or(format!("cage {name}: stirrups is [diameter, spacing] in mm"))?;
    Ok(Cage {
        width: mm(v.get("width")).ok_or(format!("cage {name}: width in mm"))?,
        top: bars("top")?,
        bottom: bars("bottom")?,
        flank: bars("flank").unwrap_or((0, 0.0)),
        stirrups: (mm(stirrups.first()).unwrap_or(0.0), mm(stirrups.get(1)).unwrap_or(0.0)),
        name,
    })
}

/// The words that say what a pile or a footing is: given as a list or as one text with commas
/// between, else `otherwise`. A word with a minus before it says what is none.
fn words(v: Option<&Value>, otherwise: &[&str]) -> Vec<String> {
    let given: Vec<String> = match v {
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        Some(Value::String(text)) => text.split([',', ';']).map(str::to_string).collect(),
        _ => Vec::new(),
    };
    let given: Vec<String> = given.iter().map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty() && w != "-").collect();
    if given.is_empty() { otherwise.iter().map(|w| w.to_string()).collect() } else { given }
}

/// Whether `said` (what an element says of itself, in small letters) holds one of the words and
/// none of those with a minus before them.
fn is(said: &str, words: &[String]) -> bool {
    words.iter().any(|w| !w.starts_with('-') && said.contains(w.as_str())) && !words.iter().any(|w| w.strip_prefix('-').is_some_and(|no| said.contains(no)))
}

/// `cages` (a list: `{ name, width, top: [n, d], bottom: [n, d], flank: [n, d], stirrups: [d,
/// spacing] }`, all in mm; the first is the one a beam takes when none has its width), and
/// optionally `cover`, `overlength`, `starters` and `formwork` (mm) and `name` (the file's name).
/// `piles` and `footings` are the words an element is known by as one or the other, in its
/// class, its name or its layer (a minus before a word: not those); without them the classes
/// IfcPile and IfcFooting and the usual words for them.
/// With `equipment: false` the machines of the site (the pile rig, the trucks, the pump, the
/// crane) are left out; with `aids: false` what is made of the piles and footings is, so the
/// machines come as a model of their own. `machines` says where a machine stands, by its name:
/// `{ at: [x, y], turned }` (metres as the view shows them, degrees); the others stand in their
/// rows beside the foundation. The answer says where each stands (`stands`) and on what level
/// (`ground`). `objects` is what else stands on the site, as its drawing has it (a cabin, a
/// container, a place to store): `{ name, outline: [[x, y], ...], height, colour: [r, g, b] }`,
/// metres and 0 to 1.
/// Answers with `text` (the IFCX file) and how many of each aid were made.
pub fn command(app: &App, a: &Value) -> Answer {
    let model = app.model.clone().ok_or("no model is open")?;
    let cages = a.get("cages").and_then(Value::as_array).map(|list| list.iter().map(cage).collect::<Result<Vec<_>, _>>()).transpose()?.unwrap_or_default();
    let defaults = Settings::default();
    let settings = Settings {
        cover: mm(a.get("cover")).unwrap_or(defaults.cover),
        overlength: mm(a.get("overlength")).unwrap_or(defaults.overlength),
        starters: mm(a.get("starters")).unwrap_or(defaults.starters),
        formwork: mm(a.get("formwork")).unwrap_or(defaults.formwork),
    };
    let pile_words = words(a.get("piles"), &["ifcpile", "funderingspaal", "foundation pile", "-bestaand", "-existing"]);
    let footing_words = words(a.get("footings"), &["ifcfooting", "funderingsbalk", "balk_beton", "foundation beam", "strokenfundering", "-bestaand", "-existing"]);
    let shown = app.model_matrix();
    // the machines alone stand beside the foundation whether it shows or not: moving one does
    // not ask for the building to be switched on
    let all = a.get("aids").and_then(Value::as_bool) == Some(false);
    let mut hosts = Vec::new();
    for (id, layers) in super::element_layers(&model) {
        if !all && !layers.iter().any(|&l| app.visible.get(l).copied().unwrap_or(true)) {
            continue;
        }
        let props = model.element_props(id);
        let value = |key: &str| props.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
        // (what this command made before is no host of more)
        if value("Stage").is_some() {
            continue;
        }
        let said = format!("{} {} {} {}", value("IfcType").or(value("Class")).unwrap_or_default(), value("Name").unwrap_or_default(), value("ObjectType").or(value("Type")).unwrap_or_default(), model.layers[layers[0]].name).to_lowercase();
        let pile = is(&said, &pile_words);
        if !pile && !is(&said, &footing_words) {
            continue;
        }
        let mut points = Vec::new();
        for (l, first, count) in model.element_ranges(id) {
            let layer = &model.layers[l];
            let mut corners: Vec<u32> = layer.indices.get(first as usize..(first + count) as usize).unwrap_or(&[]).to_vec();
            corners.sort_unstable();
            corners.dedup();
            points.extend(corners.into_iter().filter_map(|i| layer.positions.get(3 * i as usize..3 * i as usize + 3)).map(|p| shown.transform_point3(glam::Vec3::new(p[0], p[1], p[2]))));
        }
        hosts.push(Host { name: value("Name").filter(|n| !n.trim().is_empty()).map_or_else(|| format!("{id}"), str::to_string), key: value("GlobalId").unwrap_or_default().to_string(), pile, points });
    }
    if hosts.is_empty() {
        return Err("no piles or footings in sight: switch on the model that has the foundation, or say by which words its piles and footings are known".into());
    }
    let on = |key: &str| a.get(key).and_then(Value::as_bool).unwrap_or(true);
    let (mut layers, counts) = if on("aids") { aids(&hosts, &cages, settings) } else { Default::default() };
    let (mut stands, mut ground) = (Vec::new(), Value::Null);
    if on("equipment") {
        let places: std::collections::HashMap<String, Place> = a
            .get("machines")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .map(|(name, p)| {
                let at = p.get("at").and_then(Value::as_array).filter(|xy| xy.len() >= 2).and_then(|xy| Some(glam::Vec2::new(xy[0].as_f64()? as f32, xy[1].as_f64()? as f32)));
                (name.clone(), Place { at, turned: p.get("turned").and_then(Value::as_f64).unwrap_or(0.0) as f32 })
            })
            .collect();
        let blocks: Vec<Block> = a
            .get("objects")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|o| {
                let outline: Vec<glam::Vec2> = o.get("outline")?.as_array()?.iter().filter_map(|p| Some(glam::Vec2::new(p.get(0)?.as_f64()? as f32, p.get(1)?.as_f64()? as f32))).collect();
                let colour: Vec<f32> = o.get("colour").and_then(Value::as_array).into_iter().flatten().filter_map(|c| c.as_f64().map(|c| c as f32)).collect();
                Some(Block { name: o.get("name")?.as_str()?.to_string(), outline, height: o.get("height").and_then(Value::as_f64).unwrap_or(2.5) as f32, colour: <[f32; 3]>::try_from(colour).unwrap_or([0.7, 0.7, 0.7]) })
            })
            .collect();
        if let Some((layer, stood, level)) = equipment(&hosts, &places, &blocks) {
            layers.push(layer);
            stands = stood.iter().map(|s| json!({ "name": s.name, "at": [s.at.x, s.at.y], "turned": s.turned })).collect();
            ground = json!(level);
        }
    }
    if layers.is_empty() {
        return Err("nothing to make: both aids and equipment are switched off".into());
    }
    let machines = stands.len();
    let name = a.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty()).unwrap_or("Construction aids.ifcx");
    let made = crate::model::Model::new(std::path::PathBuf::from(name), "Construction aids", layers);
    let mut document = crate::document::Document::default();
    document.recognise(&made);
    let text = crate::export::ifcx::write_value(&made, &document, name, true).to_string();
    Ok(json!({
        "name": name, "text": text,
        "piles": hosts.iter().filter(|h| h.pile).count(), "footings": hosts.iter().filter(|h| !h.pile).count(),
        "overlengths": counts.overlengths, "starters": counts.starters, "cages": counts.cages, "bars": counts.bars, "formworks": counts.formworks, "machines": machines, "stands": stands, "ground": ground,
        "triangles": made.triangle_count(),
    }))
}
