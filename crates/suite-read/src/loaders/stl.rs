//! STL, flat shaded and kept Z up. Binary files are records of 50 bytes; ASCII files are read by
//! a lenient parser (it skips comment lines before `solid`, which some exporters write), each named
//! solid a layer when there are more. The colours some programs put in the two spare bytes of a
//! binary triangle are shown.

use super::{Loaded, Loader, Phase, Progress, DEFAULT_COLOR, Source};
use crate::model::{Layer, ProjectData};
use glam::Vec3;

pub struct StlLoader;

impl Loader for StlLoader {
    fn name(&self) -> &'static str {
        "STL"
    }

    fn featured(&self) -> Option<u8> {
        Some(5)
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["stl"]
    }

    fn load(&self, source: &Source) -> Result<Vec<Layer>, String> {
        self.load_with(source, &Progress::default()).map(|loaded| loaded.layers)
    }

    fn load_with(&self, source: &Source, progress: &Progress) -> Result<Loaded, String> {
        progress.set(Phase::Read);
        let data = source.read()?;
        progress.set(Phase::Convert);
        let mut project = ProjectData::default();
        let layers = if is_binary(&data) {
            let (triangles, colors, claimed) = read_binary(&data)?;
            if claimed > triangles.len() {
                project.info.push(("STL triangles".into(), format!("{} of the {claimed} the file says it has: it ends early", triangles.len())));
            }
            vec![Layer { colors, ..layer(source.stem(), &triangles) }]
        } else {
            let solids = read_ascii(&data)?;
            // the one solid of most files is named after the program that wrote it
            let one = solids.len() == 1;
            solids.iter().enumerate().map(|(k, (name, triangles))| {
                let name = if one { source.stem() } else if name.is_empty() { format!("Solid {}", k + 1) } else { name.clone() };
                layer(name, triangles)
            }).collect()
        };
        Ok(Loaded { structural: Vec::new(), origin: None, layers, views: Vec::new(), project })
    }
}

type Triangle = (Vec3, [Vec3; 3]);

fn layer(name: String, triangles: &[Triangle]) -> Layer {
    let mut positions = Vec::with_capacity(triangles.len() * 9);
    let mut normals = Vec::with_capacity(triangles.len() * 9);
    for (stored, v) in triangles {
        let mut n = (v[1] - v[0]).cross(v[2] - v[0]).normalize_or_zero();
        if n == Vec3::ZERO {
            n = stored.normalize_or(Vec3::Z);
        }
        for p in v {
            positions.extend_from_slice(&p.to_array());
            normals.extend_from_slice(&n.to_array());
        }
    }
    let count = (positions.len() / 3) as u32;
    Layer { name, color: DEFAULT_COLOR, positions, normals, indices: (0..count).collect(), ..Layer::default() }
}

/// Binary STL: 80-byte header, u32 count, 50 bytes per triangle. A binary header may begin with
/// `solid` as a text file does, and the length of a file may not agree with its count: what has
/// the words of a text file, or no byte that is no text, is one.
fn is_binary(data: &[u8]) -> bool {
    let Some(n) = data.get(80..84).map(|n| u32::from_le_bytes([n[0], n[1], n[2], n[3]]) as u64) else { return false };
    let word = |w: &[u8]| data.windows(w.len()).any(|at| at == w);
    84 + n * 50 == data.len() as u64 || data.get(..134).is_some_and(|start| start.contains(&0)) && !(word(b"facet") && word(b"vertex"))
}

/// The triangles, a colour per corner when the file has any, and how many triangles it claims.
#[allow(clippy::type_complexity)]
fn read_binary(data: &[u8]) -> Result<(Vec<Triangle>, Option<Vec<[u8; 4]>>, usize), String> {
    let (header, records) = data.split_at(84);
    let claimed = u32::from_le_bytes([header[80], header[81], header[82], header[83]]) as usize;
    let count = match claimed {
        // a program that writes as it goes leaves the count empty
        0 | 0xffff_ffff => records.len() / 50,
        n => n.min(records.len() / 50),
    };
    if count == 0 {
        return Err("STL: the file has no triangles".into());
    }
    // Two ways to write a colour of 3 × 5 bits. With `COLOR=` and red, green, blue and alpha in the
    // header: the colour of the whole, red first in the bits, and the highest bit set where a
    // triangle has none of its own. Without: blue first, and the highest bit set where it has one.
    let whole = header[..80].windows(6).position(|w| w == b"COLOR=").and_then(|at| header[..80].get(at + 6..at + 10)).map(|c| [c[0], c[1], c[2], 255]);
    let grey = DEFAULT_COLOR.map(|v| (v * 255.0).round() as u8);
    let mut out = Vec::with_capacity(count);
    let mut colors = Vec::with_capacity(count);
    let mut colored = whole.is_some();
    for record in records.chunks_exact(50).take(count) {
        let f = |k: usize| f32::from_le_bytes([record[4 * k], record[4 * k + 1], record[4 * k + 2], record[4 * k + 3]]);
        let v = |k: usize| Vec3::new(f(3 * k), f(3 * k + 1), f(3 * k + 2));
        out.push((v(0), [v(1), v(2), v(3)]));
        let bits = u16::from_le_bytes([record[48], record[49]]);
        let part = |at: u32| ((bits >> at & 31) as f32 * 255.0 / 31.0).round() as u8;
        colors.push(match whole {
            Some(whole) if bits & 0x8000 != 0 => whole,
            Some(_) => [part(0), part(5), part(10), 255],
            None if bits & 0x8000 != 0 => {
                colored = true;
                [part(10), part(5), part(0), 255]
            }
            None => [grey[0], grey[1], grey[2], 255],
        });
    }
    let colors = colored.then(|| colors.iter().flat_map(|c| [*c; 3]).collect());
    Ok((out, colors, if claimed == 0xffff_ffff { count } else { claimed }))
}

/// The solids of a text file that have facets: their names and triangles.
fn read_ascii(data: &[u8]) -> Result<Vec<(String, Vec<Triangle>)>, String> {
    let text = String::from_utf8_lossy(data);
    let mut solids: Vec<(String, Vec<Triangle>)> = Vec::new();
    let mut name = String::new();
    let mut fresh = true;
    let mut normal = Vec3::ZERO;
    let mut verts: Vec<Vec3> = Vec::with_capacity(3);
    let parse3 = |it: &mut std::str::SplitWhitespace| -> Option<Vec3> {
        let mut v = [0.0f32; 3];
        for c in &mut v {
            *c = it.next()?.parse().ok()?;
        }
        Some(Vec3::from_array(v))
    };
    for line in text.lines() {
        let mut it = line.split_whitespace();
        match it.next() {
            Some("solid") => {
                name = it.collect::<Vec<_>>().join(" ");
                fresh = true;
            }
            Some("facet") => {
                it.next(); // "normal"
                normal = parse3(&mut it).unwrap_or(Vec3::ZERO);
                verts.clear();
            }
            Some("vertex") => {
                verts.push(parse3(&mut it).ok_or("STL: bad vertex line")?);
                if verts.len() == 3 {
                    if std::mem::take(&mut fresh) {
                        solids.push((std::mem::take(&mut name), Vec::new()));
                    }
                    solids.last_mut().unwrap().1.push((normal, [verts[0], verts[1], verts[2]]));
                    verts.clear();
                }
            }
            _ => {}
        }
    }
    if solids.is_empty() {
        return Err("STL: no facets found".into());
    }
    Ok(solids)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A binary file of a triangle per pair of spare bytes, the k-th at height k.
    fn binary(header: &[u8], spare: &[u16]) -> Vec<u8> {
        let mut d = vec![0u8; 80];
        d[..header.len()].copy_from_slice(header);
        d.extend((spare.len() as u32).to_le_bytes());
        for (k, bits) in spare.iter().enumerate() {
            let z = k as f32;
            for v in [0.0f32, 0.0, 1.0, 0.0, 0.0, z, 1.0, 0.0, z, 0.0, 1.0, z] {
                d.extend(v.to_le_bytes());
            }
            d.extend(bits.to_le_bytes());
        }
        d
    }

    fn load(name: &str, data: Vec<u8>) -> crate::model::Model {
        crate::loaders::load_with(&Source::Bytes { name: name.into(), data: std::sync::Arc::new(data) }, &Progress::default()).expect(name)
    }

    #[test]
    fn binary_single_triangle() {
        let d = binary(b"", &[0]);
        assert!(is_binary(&d));
        let (t, colors, _) = read_binary(&d).unwrap();
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].1[1], Vec3::X);
        assert_eq!(colors, None);
    }

    #[test]
    fn a_binary_file_opens_whatever_its_header_and_count_say() {
        assert_eq!(load("a.stl", binary(b"solid part", &[0, 0])).triangle_count(), 2);
        // something after the triangles
        let mut longer = binary(b"solid part", &[0, 0]);
        longer.extend([7; 30]);
        assert_eq!(load("b.stl", longer).triangle_count(), 2);
        // no count, and a file that ends in its last triangle: that is said
        let mut open = binary(b"", &[0, 0, 0]);
        open[80..84].fill(0);
        assert_eq!(load("c.stl", open).triangle_count(), 3);
        let mut cut = binary(b"", &[0, 0, 0]);
        cut.truncate(cut.len() - 20);
        let model = load("d.stl", cut);
        assert_eq!(model.triangle_count(), 2);
        assert!(model.project.info.iter().any(|(k, v)| k == "STL triangles" && v.starts_with("2 of the 3")), "{:?}", model.project.info);
    }

    #[test]
    fn the_colours_of_binary_triangles_are_shown_in_both_ways_they_are_written() {
        // red on the second: highest bit set, red in the bits from 10
        let model = load("a.stl", binary(b"", &[0, 0x8000 | 31 << 10]));
        let colors = model.layers[0].colors.as_ref().unwrap();
        assert_eq!((colors[0], colors[3]), ([184, 184, 189, 255], [255, 0, 0, 255]));
        // the whole blue, the second its own red: highest bit clear, red in the lowest bits
        let model = load("b.stl", binary(b"COLOR=\x00\x00\xff\xff", &[0x8000, 31]));
        let colors = model.layers[0].colors.as_ref().unwrap();
        assert_eq!((colors[0], colors[3]), ([0, 0, 255, 255], [255, 0, 0, 255]));
    }

    #[test]
    fn the_named_solids_of_a_text_file_are_layers() {
        let facet = "facet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\n";
        let text = format!("solid left part\n{facet}endsolid left part\nsolid empty\nendsolid empty\nsolid\n{facet}{facet}endsolid\n");
        let model = load("both.stl", text.into_bytes());
        let layers: Vec<(&str, usize)> = model.layers.iter().map(|l| (l.name.as_str(), l.triangle_count())).collect();
        assert_eq!(layers, [("left part", 1), ("Solid 2", 2)]);
        let model = load("one.stl", format!("solid x\n{facet}endsolid x\n").into_bytes());
        assert_eq!(model.layers[0].name, "one");
    }

    #[test]
    fn ascii_with_leading_comments() {
        let s = b";; comment\nsolid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid x\n";
        assert!(!is_binary(s));
        assert_eq!(read_ascii(s).unwrap()[0].1.len(), 1);
    }
}
