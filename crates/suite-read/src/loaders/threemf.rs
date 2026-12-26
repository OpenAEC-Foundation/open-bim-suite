//! Adapter from the 3MF reader (crate threemf-read, repository 3mf-dll) to the app's scene model.
use super::{bounds, Loader, Source};
use crate::model::Layer;
use std::collections::HashMap;

/// How deep the reader follows objects within objects.
const DEEPEST: usize = 32;

pub struct ThreeMfLoader;

impl Loader for ThreeMfLoader {
    fn name(&self) -> &'static str { "3MF" }
    fn extensions(&self) -> &'static [&'static str] { &["3mf"] }
    fn load(&self, source: &Source) -> Result<Vec<Layer>, String> {
        let data = source.read()?;
        check(&data)?;
        let items = threemf_read::read(&data)?;
        Ok(items.into_iter().enumerate().map(|(n, item)| {
            let id = n as u64 + 1;
            let props = serde_json::Value::Object(item.props.into_iter().map(|(k, v)| (k, v.into())).collect()).to_string();
            let count = item.positions.len() as u32 / 3;
            // the slice contours follow the triangles as line segments
            let first = count;
            let mut positions = item.positions;
            let mut normals = item.normals;
            positions.extend_from_slice(&item.lines);
            normals.extend(std::iter::repeat_n([0.0, 0.0, 1.0], item.lines.len() / 3).flatten());
            let colors = match (item.colors, item.line_colors) {
                (None, None) => None,
                (colors, lines) => Some(colors.unwrap_or_default().into_iter().chain(lines.unwrap_or_default()).collect()),
            };
            let lines: Vec<u32> = (first..first + item.lines.len() as u32 / 3).collect();
            Layer { name: item.name, color: item.color, positions, normals, colors, indices: (0..count).collect(), elements: vec![(id, 0, count)], props: vec![(id, props)], lines, ..Layer::default() }
        }).collect())
    }
}

/// Refuses a package whose objects place each other more often than can be shown: two times one
/// that places two times another is a billion after thirty steps, which is as deep as they are
/// followed. Only the tags that say so are looked at.
fn check(data: &[u8]) -> Result<(), String> {
    // (what is wrong with the container the reader tells)
    let Ok(mut archive) = zip::ZipArchive::new(std::io::Cursor::new(data)) else { return Ok(()) };
    // an object by its part and number: its own triangles and the objects it places
    let mut objects: HashMap<(String, u32), (u64, Vec<(String, u32)>)> = HashMap::new();
    let mut built: Vec<(String, u32)> = Vec::new();
    for k in 0..archive.len() {
        let Ok(file) = archive.by_index(k) else { continue };
        let Ok(part) = file.name().map(|n| n.to_string()) else { continue };
        if !part.to_lowercase().ends_with(".model") {
            continue;
        }
        let bytes = bounds::unzip(file, "3MF")?;
        let text = String::from_utf8_lossy(&bytes);
        bounds::nesting(&text, "3MF")?;
        let mut within = None;
        for tag in text.split('<').skip(1) {
            let tag = &tag[..tag.find('>').unwrap_or(tag.len())];
            let name = tag.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or_default();
            let name = name.rsplit(':').next().unwrap_or_default();
            let number = |of: &str| attribute(tag, of).and_then(|v| v.trim().parse::<u32>().ok());
            match name {
                "object" => {
                    within = number("id").map(|id| (part.clone(), id));
                    if let Some(object) = &within {
                        objects.insert(object.clone(), Default::default());
                    }
                }
                "triangle" => {
                    if let Some(object) = within.as_ref().and_then(|o| objects.get_mut(o)) {
                        object.0 += 1;
                    }
                }
                "component" => {
                    if let (Some(object), Some(id)) = (within.as_ref().and_then(|o| objects.get_mut(o)), number("objectid")) {
                        object.1.push((attribute(tag, "path").map_or(part.clone(), |p| p.trim_start_matches('/').to_string()), id));
                    }
                }
                "item" => built.extend(number("objectid").map(|id| (part.clone(), id))),
                _ => {}
            }
        }
    }
    // the parts and triangles of every object, the ones it places included, one step deeper a time
    let mut whole: HashMap<&(String, u32), (u64, u64)> = HashMap::new();
    for _ in 0..DEEPEST {
        let deeper: HashMap<_, _> = objects.iter().map(|(object, (triangles, placed))| {
            (object, placed.iter().filter_map(|p| whole.get(p)).fold((1, *triangles), |s: (u64, u64), p| (s.0.saturating_add(p.0), s.1.saturating_add(p.1))))
        }).collect();
        if whole == deeper {
            break;
        }
        whole = deeper;
    }
    let (parts, triangles) = built.iter().filter_map(|b| whole.get(b)).fold((0u64, 0u64), |s, p| (s.0.saturating_add(p.0), s.1.saturating_add(p.1)));
    if bounds::Placed::fits(parts, triangles) { Ok(()) } else { Err(bounds::Placed::refusal("3MF")) }
}

/// The value of an attribute in a tag, whatever its prefix.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    tag.match_indices(name).find_map(|(at, _)| {
        let value = tag[at + name.len()..].trim_start().strip_prefix('=')?.trim_start();
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        tag[..at].ends_with(|c: char| c.is_whitespace() || c == ':').then(|| value[1..].split(quote).next())?
    })
}
