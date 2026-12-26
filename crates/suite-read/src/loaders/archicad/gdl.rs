//! Static 3D geometry in embedded library parts. No code execution, file access or macro calls.
use super::{f64_at, u32_at, Body};

pub(super) type Key = [u8; 32];
pub(super) type Matrix = [f64; 12];

pub(super) fn script(data: &[u8]) -> Option<(Key, &str)> {
    let a = data[..data.len().min(4096)].windows(12).position(|w| w == b"MYSGCASGDAEH")?;
    let key = data.get(a + 32..a + 64)?.try_into().ok()?;
    let size = u32_at(data, a + 16)? as usize;
    if size > 65536 || size % 16 != 0 {
        return None;
    }
    for entry in data.get(a + 88..a + 88 + size)?.chunks_exact(16) {
        if &entry[..4] != b"CSD3" {
            continue;
        }
        // Directory offsets include the 40-byte file header preceding the part signature.
        let start = a.checked_sub(40)?.checked_add(u32_at(entry, 4)? as usize)?;
        let n = u32_at(entry, 8)? as usize;
        if !(16..=4 * 1024 * 1024).contains(&n) {
            return None;
        }
        let section = data.get(start..start.checked_add(n)?)?;
        if &section[..4] != b"CSD3" || u32_at(section, 8)? as usize != n {
            return None;
        }
        let text = std::str::from_utf8(&section[16..]).ok()?.trim_start_matches('\u{feff}');
        return Some((key, text));
    }
    None
}

pub(super) fn mapping(data: &[u8]) -> Option<Matrix> {
    let i = data.windows(9).position(|w| w == b"map_xform")?;
    if i < 20 || u32_at(data, i - 20)? != 4 || u32_at(data, i - 16)? != 3 || u32_at(data, i + 36)? != 120 {
        return None;
    }
    let offset = 18usize.checked_add(u32_at(data, i + 32)? as usize)?;
    let mut m = [0.; 12];
    for (j, v) in m.iter_mut().enumerate() {
        *v = f64_at(data, offset.checked_add(8 * (j / 4 + 3 * (j % 4)))?)?;
        if !v.is_finite() || v.abs() > 1e7 {
            return None;
        }
    }
    Some(m)
}

pub(super) fn placement(m: Matrix, xy: [f64; 2], rotation: f64, z: f64) -> Matrix {
    let (s, c) = rotation.sin_cos();
    let mut out = m;
    for i in 0..4 {
        out[i] = c * m[i] - s * m[i + 4];
        out[i + 4] = s * m[i] + c * m[i + 4];
    }
    out[3] += xy[0];
    out[7] += xy[1];
    out[11] += z;
    out
}

pub(super) fn point(m: &Matrix, p: [f64; 3]) -> [f64; 3] {
    [0, 4, 8].map(|i| m[i] * p[0] + m[i + 1] * p[1] + m[i + 2] * p[2] + m[i + 3])
}

fn number(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|x| x.abs() < 1e7)
}

fn polygon(args: &[&str], edges: &[[usize; 2]]) -> Option<Vec<Vec<usize>>> {
    let n = args.first()?.parse::<usize>().ok()?;
    if n > 8192 || n + 3 != args.len() {
        return None;
    }
    let mut loops = Vec::new();
    let mut ring = Vec::new();
    let mut end = None;
    for token in &args[3..] {
        let i = token.parse::<i32>().ok()?;
        if i == 0 {
            if ring.len() < 3 || ring.first() != end.as_ref() {
                return None;
            }
            loops.push(std::mem::take(&mut ring));
            end = None;
            continue;
        }
        let [mut a, mut b] = *edges.get(i.unsigned_abs() as usize - 1)?;
        if i < 0 {
            std::mem::swap(&mut a, &mut b);
        }
        if end.is_some_and(|v| v != a) {
            return None;
        }
        ring.push(a);
        end = Some(b);
    }
    if ring.len() < 3 || ring.first() != end.as_ref() {
        return None;
    }
    loops.push(ring);
    Some(loops)
}

// Closed line and arc profile with both caps and a local coordinate system.
fn extrude(body: &mut Body, args: &[&str], m: &Matrix) -> Option<()> {
    let count = args.first()?.parse::<usize>().ok()?;
    if !(4..=1024).contains(&count) || args.len() != 5 + 3 * count || args[4] != "1+2+4+16+32" {
        return None;
    }
    let delta = [number(args[1])?, number(args[2])?, number(args[3])?];
    if delta[2] <= 0.0 {
        return None;
    }
    let mut pts: Vec<[f64; 2]> = Vec::new();
    let mut center = None;
    for (i, p) in args[5..].chunks_exact(3).enumerate() {
        let xy = [number(p[0])?, number(p[1])?];
        let code = p[2].strip_suffix("+hiddenProfileEdge").unwrap_or(p[2]);
        match code {
            // The final copy of the first vertex may be rounded independently after an arc.
            "700" if i + 1 == count && center.is_none() => {
                let first = pts.first()?;
                if (first[0] - xy[0]).hypot(first[1] - xy[1]) > 1e-8 {
                    return None;
                }
            }
            _ if i + 1 == count => return None,
            "0" if center.is_none() => pts.push(xy),
            "900" if center.is_none() => center = Some(xy),
            "4000" if xy[0] == 0.0 && xy[1].abs() <= 360.0 && xy[1] != 0.0 => {
                let [cx, cy] = center.take()?;
                let [x, y] = *pts.last()?;
                let r = (x - cx).hypot(y - cy);
                if r < 1e-8 {
                    return None;
                }
                let angle = xy[1].to_radians();
                let start = (y - cy).atan2(x - cx);
                // Half-millimetre chord tolerance, bounded even for corrupt radii.
                let steps = (angle.abs() / (2.0 * (1.0 - 0.0005 / r).clamp(-1., 1.).acos()))
                    .ceil()
                    .clamp(2., 256.) as usize;
                for k in 1..=steps {
                    let (s, c) = (start + angle * k as f64 / steps as f64).sin_cos();
                    pts.push([cx + r * c, cy + r * s]);
                }
            }
            _ => return None,
        }
        if pts.len() > 4096 || body.vertices.len() + pts.len() * 2 > 100_000 {
            return None;
        }
    }
    let n = pts.len();
    let area: f64 = (0..n)
        .map(|i| {
            let [x, y] = pts[i];
            let [u, v] = pts[(i + 1) % n];
            x * v - u * y
        })
        .sum();
    if area.abs() < 1e-14 {
        return None;
    }
    if area < 0.0 {
        pts.reverse();
    }
    let base = body.vertices.len();
    for [dx, dy, z] in [[0.; 3], delta] {
        body.vertices.extend(pts.iter().map(|[x, y]| point(m, [x + dx, y + dy, z])));
    }
    body.faces.push(vec![(base..base + n).rev().collect()]);
    body.faces.push(vec![(base + n..base + 2 * n).collect()]);
    for i in 0..n {
        let (a, b) = (base + i, base + (i + 1) % n);
        body.faces.push(vec![vec![a, b, b + n, a + n]]);
    }
    Some(())
}

// Recognise the static mesh dialect only. Reject the entire part on unsupported geometry.
pub(super) fn parse(text: &str) -> Option<Body> {
    let mut body = Body {
        vertices: vec![],
        faces: vec![],
        open: false,
    };
    let mut edges = Vec::new();
    let mut base = 0usize;
    let mut mapped = false;
    let mut local = None;
    let mut done = false;
    let mut style = false;
    let mut lines = text
        .lines()
        .map(|l| l.split('!').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty());
    while let Some(line) = lines.next() {
        if done {
            return None;
        }
        let (op, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let mut args = Vec::new();
        let mut row = rest.trim();
        loop {
            let more = row.ends_with(',');
            args.extend(row.trim_end_matches(',').split(',').map(str::trim));
            if args.len() > 8195 {
                return None;
            }
            if !more {
                break;
            }
            row = lines.next()?;
        }
        match op {
            "IF" if !mapped && rest.contains("gs_ifc_showOnlyContourEdgesIn3D") => style = true,
            "ENDIF" if style => style = false,
            "defaultResolution" | "hiddenProfileEdge" | "hiddenBodyEdge" | "smoothBodyEdge" | "visibleBodyEdge"
                if !mapped && rest.trim().starts_with('=') =>
            {
                ()
            }
            "RESOL" | "HOTSPOT" | "MATERIAL" | "BUILDING_MATERIAL" | "VECT" => (),
            "XFORM" if !mapped && !style && args.len() == 12 => {
                for (i, key) in args.iter().enumerate() {
                    if *key != format!("map_xform[{}][{}]", i % 4 + 1, i / 4 + 1) {
                        return None;
                    }
                }
                mapped = true;
            }
            "XFORM" if mapped && local.is_none() && args.len() == 12 && body.vertices.len() == base => {
                let mut m = [0.; 12];
                for (v, s) in m.iter_mut().zip(args) {
                    *v = number(s)?;
                }
                local = Some(m);
            }
            "EXTRUDE" if mapped && body.vertices.len() == base => {
                extrude(&mut body, &args, local.as_ref()?)?;
                base = body.vertices.len();
            }
            "DEL" if rest.trim() == "1" && local.is_some() => local = None,
            "VERT" if mapped && local.is_none() && args.len() == 3 => {
                body.vertices.push([number(args[0])?, number(args[1])?, number(args[2])?])
            }
            "EDGE" if mapped && args.len() == 5 => {
                let index = |s: &str| {
                    base.checked_add(s.parse::<usize>().ok()?.checked_sub(1)?)
                        .filter(|&i| i < body.vertices.len())
                };
                edges.push([index(args[0])?, index(args[1])?]);
            }
            "PGON" if mapped => body.faces.push(polygon(&args, &edges)?),
            "BODY" if mapped && !edges.is_empty() && matches!(rest.trim(), "1" | "4") => {
                body.open |= rest.trim() == "4";
                edges.clear();
                base = body.vertices.len();
            }
            "DEL" if mapped && local.is_none() && rest.trim() == "TOP" && base == body.vertices.len() && edges.is_empty() => done = true,
            _ => return None,
        }
    }
    (done && !body.faces.is_empty()).then_some(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(content: &str) -> String {
        let keys = (0..12)
            .map(|i| format!("map_xform[{}][{}]", i % 4 + 1, i / 4 + 1))
            .collect::<Vec<_>>()
            .join(",");
        format!("XFORM {keys}\n{content}\nDEL TOP")
    }

    #[test]
    fn directed_edges_make_one_closed_loop() {
        let text =
            program("VERT 0,0,0\nVERT 1,0,0\nVERT 0,1,0\nEDGE 1,2,1,0,0\nEDGE 3,2,1,0,0\nEDGE 3,1,1,0,0\nPGON 3,1,-1,\n1,-2,3\nBODY 4");
        let body = parse(&text).unwrap();
        assert_eq!(body.faces, vec![vec![vec![0, 1, 2]]]);
        assert!(parse(&text.replace("-2,3", "2,3")).is_none());
        assert!(parse(&text.replace("-2,3", "-9,3")).is_none());
        assert!(parse(&text.replace("BODY 4", "CALL unknown\nBODY 4")).is_none());
        assert!(parse(&text.replace("VERT 0", "VERT NaN")).is_none());
    }

    #[test]
    fn extrusion_uses_both_coordinate_systems() {
        let source = program("XFORM 1,0,0,2,0,1,0,3,0,0,1,4\nEXTRUDE 4,0,0,2,1+2+4+16+32,\n0,0,0,1,0,0,0,1,0,0,0,700\nDEL 1");
        let body = parse(&source).unwrap();
        assert_eq!(body.faces.len(), 5);
        assert_eq!(body.vertices[3], [2., 3., 6.]);
        let m = placement(
            [1., 0., 0., 1., 0., 1., 0., 0., 0., 0., 1., 0.],
            [8., 9.],
            std::f64::consts::FRAC_PI_2,
            3.,
        );
        assert_eq!(point(&m, body.vertices[3]), [5., 12., 9.]);
        assert!(parse(&source.replace("700", "900")).is_none());
        assert!(parse(&source.replace("0,0,700", "0,0.00000000001,700")).is_some());
        assert!(parse(&source.replace("0,0,700", "0,0.01,700")).is_none());
    }

    #[test]
    fn arc_needs_a_center_and_follows_the_signed_sweep() {
        let m = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.];
        let mut b = Body {
            vertices: vec![],
            faces: vec![],
            open: false,
        };
        let args: Vec<_> = "5,0,0,1,1+2+4+16+32,0,0,0,1,0,0,0,0,900,0,90,4000+hiddenProfileEdge,0,0,700"
            .split(',')
            .collect();
        extrude(&mut b, &args, &m).unwrap();
        let last = b.vertices[b.vertices.len() / 2 - 1];
        assert!(last[0].abs() < 1e-9 && (last[1] - 1.).abs() < 1e-9);
        let mut invalid = args;
        invalid[13] = "0";
        assert!(extrude(&mut b, &invalid, &m).is_none());
    }

    #[test]
    fn directory_is_bounded_and_preserves_revision() {
        let mut d = vec![0; 164];
        d[40..52].copy_from_slice(b"MYSGCASGDAEH");
        d[56] = 16;
        d[103] = 9;
        d[128..132].copy_from_slice(b"CSD3");
        d[132] = 144;
        d[136] = 20;
        d[144..148].copy_from_slice(b"CSD3");
        d[152] = 20;
        d[160..164].copy_from_slice(b"BODY");
        let (key, text) = script(&d).unwrap();
        assert_eq!(key[31], 9);
        assert_eq!(text, "BODY");
        for i in 0..d.len() {
            assert!(script(&d[..i]).is_none());
        }
        d[132..136].fill(255);
        assert!(script(&d).is_none());
    }
}
