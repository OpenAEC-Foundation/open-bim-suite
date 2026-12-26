//! Adapter from the OpenDRIVE reader (crate xodr-read) to the app's scene model.
use super::{Loaded, Loader, Phase, Progress, Source};
use crate::model::{Layer, ProjectData};

pub struct XodrLoader;

impl Loader for XodrLoader {
    fn name(&self) -> &'static str { "OpenDRIVE" }
    fn extensions(&self) -> &'static [&'static str] { &["xodr"] }
    fn load(&self, source: &Source) -> Result<Vec<Layer>, String> {
        self.load_with(source, &Progress::default()).map(|loaded| loaded.layers)
    }
    fn load_with(&self, source: &Source, progress: &Progress) -> Result<Loaded, String> {
        progress.set(Phase::Read);
        let data = source.read()?;
        progress.set(Phase::Convert);
        let text = String::from_utf8_lossy(&data);
        super::bounds::nesting(&text, "OpenDRIVE")?;
        let net = xodr_read::read(&text)?;
        let props = |props: Vec<(String, String)>| serde_json::Value::Object(props.into_iter().map(|(k, v)| (k, v.into())).collect()).to_string();
        let mut layers: Vec<Layer> = net.surfaces.into_iter().map(|s| Layer {
            name: s.lane_type, color: s.color, positions: s.positions, normals: s.normals, indices: s.indices, elements: s.elements,
            props: s.props.into_iter().map(|(id, p)| (id, props(p))).collect(), ..Layer::default()
        }).collect();
        let mut lines = Layer { name: "reference lines".into(), color: [0.95, 0.80, 0.20], ..Layer::default() };
        for (_, points) in &net.reference_lines {
            let first = (lines.positions.len() / 3) as u32;
            for p in points {
                lines.positions.extend_from_slice(p);
                lines.normals.extend_from_slice(&[0.0, 0.0, 1.0]);
            }
            for k in 1..points.len() as u32 {
                lines.lines.extend([first + k - 1, first + k]);
            }
        }
        if !lines.lines.is_empty() {
            layers.push(lines);
        }
        let mut info = net.info;
        if let Some(crs) = net.geo_reference {
            info.push(("Coordinate reference system".into(), crs));
        }
        info.push(("OpenDRIVE world origin".into(), format!("{:.0}, {:.0}, {:.0}", net.origin[0], net.origin[1], net.origin[2])));
        if !net.skipped.is_empty() {
            info.push(("Roads left out".into(), net.skipped.join("; ")));
        }
        let origin = Some(glam::DVec3::from_array(net.origin));
        Ok(Loaded { layers, views: Vec::new(), project: ProjectData { info, ..ProjectData::default() }, structural: Vec::new(), origin })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn source(data: &[u8]) -> Source {
        Source::Bytes { name: "street.xodr".into(), data: Arc::new(data.to_vec()) }
    }

    /// A street of 100 m straight on, a bend and a spiral, in the national grid.
    const STREET: &[u8] = include_bytes!("../../../../test-models/opendrive-street.xodr");

    #[test]
    fn a_street_has_its_lanes_its_reference_line_and_its_origin() {
        let loaded = XodrLoader.load_with(&source(STREET), &Progress::default()).unwrap();
        assert!(loaded.layers.iter().any(|l| l.name == "sidewalk" && l.triangle_count() > 0 && !l.props.is_empty()));
        let line = loaded.layers.iter().find(|l| l.name == "reference lines").unwrap();
        // the reference line of the street is as long as the road says, 215.708 m seen from above,
        // and that of the side street as long as its parabola: 80 m times the mean of
        // sqrt(1 + t²/4) for t from 0 to 1
        let at = |i: u32| glam::Vec2::new(line.positions[3 * i as usize], line.positions[3 * i as usize + 1]);
        let (mut lengths, mut end) = (Vec::new(), None);
        for e in line.lines.chunks_exact(2) {
            if end != Some(e[0]) {
                lengths.push(0.0);
            }
            *lengths.last_mut().unwrap() += at(e[0]).distance(at(e[1]));
            end = Some(e[1]);
        }
        assert!(matches!(lengths[..], [street, side] if (street - 215.708_f32).abs() < 0.1 && (side - 83.218_f32).abs() < 0.1), "{lengths:?}");
        // near its own origin, so the millimetres stay
        assert!(loaded.layers.iter().flat_map(|l| &l.positions).all(|v| v.is_finite() && v.abs() < 1000.0));
        assert!(loaded.origin.is_some_and(|o| (o.x - 155_000.0).abs() < 1000.0 && (o.y - 463_000.0).abs() < 1000.0));
    }

    #[test]
    fn an_empty_or_broken_file_is_refused_without_a_panic() {
        assert!(XodrLoader.load(&source(b"")).is_err());
        assert!(XodrLoader.load(&source(b"<LandXML/>")).is_err());
        crate::loaders::damage::assert_robust("OpenDRIVE", STREET, |bytes| {
            let _ = XodrLoader.load(&source(bytes));
        });
    }
}
