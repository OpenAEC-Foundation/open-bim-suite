//! The table of lap lengths of reinforcement as an office puts it on a sheet: what the concrete
//! is, and per diameter how far bars run on past each other, below and above in the pour. It is
//! made of signs like any other, so every word and line of it can be picked, typed and moved. The
//! lengths are left open: they are the engineer's.

use super::*;
use serde_json::json;

/// What the table takes on a view at full size (metres).
pub const SIZE: ([f64; 2], [f64; 2]) = ([0.0, 0.0], [0.19, 0.13]);

/// The table in the two colours of the office: that of its banners, and the one that ends them.
pub fn laps(dark: [u8; 3], bright: [u8; 3]) -> Vec<Value> {
    const RULE: [u8; 3] = [175, 160, 175];
    const WHITE: [u8; 3] = [255; 3];
    let mut out = Vec::new();
    // everything in millimetres
    let at = |x: f64, y: f64| json!([(x * 10.0).round() / 1e4, (y * 10.0).round() / 1e4]);
    let area = |points: &[(f64, f64)], colour: [u8; 3]| json!({"kind": "area", "points": points.iter().map(|p| at(p.0, p.1)).collect::<Vec<_>>(), "color": colour});
    let quad = |x0: f64, y0: f64, x1: f64, y1: f64, colour| area(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], colour);
    let line = |x0: f64, y0: f64, x1: f64, y1: f64| json!({"kind": "line", "points": [at(x0, y0), at(x1, y1)], "width": 0.13, "color": RULE});
    let text = |x: f64, y: f64, says: &str, size: f64, bold: bool, colour: [u8; 3]| json!({"kind": "leader", "text": says, "at": at(x, y), "size": size, "opaque": false, "bold": bold, "color": colour});
    let banner = |y: f64| {
        let round = |cx: f64, from: f64| (0..=6).map(move |k| { let a = (from + 15.0 * f64::from(k)).to_radians(); (cx + 4.0 * a.cos(), y + 5.0 + 4.0 * a.sin()) });
        let mut left: Vec<(f64, f64)> = vec![(151.1, y), (160.1, y + 9.0)];
        left.extend(round(9.0, 90.0));
        left.push((5.0, y));
        let mut right = vec![(160.1, y), (185.0, y)];
        right.extend(round(181.0, 0.0));
        right.push((160.1, y + 9.0));
        [area(&left, dark), area(&right, bright)]
    };
    // what the concrete is, under a banner of its own
    out.extend(banner(115.4));
    out.push(text(8.0, 118.3, "Algemeen", 4.23, true, WHITE));
    for (a, b, c, d) in [(5.0, 89.4, 5.0, 115.4), (185.0, 89.4, 185.0, 115.4), (5.0, 89.4, 185.0, 89.4)] {
        out.push(line(a, b, c, d));
    }
    out.push(text(7.8, 110.0, "...", 2.82, false, dark));
    out.extend(banner(73.4));
    out.push(text(8.0, 76.3, "Renvooi verankeringslengten", 4.23, true, WHITE));
    // the bands behind the headings
    out.push(quad(5.0, 37.4, 27.0, 73.4, bright));
    out.push(quad(43.0, 69.4, 185.0, 73.4, [239, 189, 117]));
    for (x0, x1) in [(43.0, 119.0), (123.0, 185.0)] {
        out.push(quad(x0, 65.4, x1, 69.4, [219, 76, 64]));
        out.push(quad(x0, 49.4, x1, 65.4, [235; 3]));
    }
    for y in [37.4, 41.4, 45.4, 49.4, 57.4, 65.4] {
        out.push(line(5.0, y, 43.0, y));
    }
    out.push(line(43.0, 25.4, 43.0, 73.4));
    for (x0, x1) in [(43.0, 119.0), (123.0, 185.0)] {
        for y in [25.4, 29.4, 33.4, 37.4, 41.4, 45.4, 49.4, 65.4] {
            out.push(line(x0, y, x1, y));
        }
    }
    out.push(line(43.0, 57.4, 99.0, 57.4));
    out.push(line(123.0, 57.4, 165.0, 57.4));
    for (x, top) in [(57.0, 65.4), (71.0, 57.4), (85.0, 57.4), (99.0, 65.4), (119.0, 65.4), (123.0, 65.4), (137.0, 57.4), (151.0, 57.4), (165.0, 65.4), (185.0, 65.4)] {
        out.push(line(x, 25.4, x, top));
    }
    for (y, says, value) in [(70.5, "Onderdeel:", "..."), (66.4, "Betonkwaliteit:", "C30/37"), (60.5, "Betonstaal:", "B500"), (52.5, "Milieuklassen:", "..."), (46.6, "Dekking binnen:", "..."), (42.6, "Dekking buiten:", "..."), (38.6, "Dekking overig:", "...")] {
        out.push(text(5.9, y, says, 2.65, true, WHITE));
        out.push(text(27.6, y, value, 2.82, false, dark));
    }
    out.push(text(97.8, 70.5, "OVERLAPPINGSLENGTE:", 2.82, true, dark));
    out.push(text(56.7, 66.4, "onderwapening (goede aanhechting)", 2.82, true, WHITE));
    out.push(text(128.9, 66.4, "bovenwapening (slechte aanhechting)", 2.82, true, WHITE));
    out.push(text(44.0, 52.5, "diameter", 2.82, true, dark));
    for (x, wide) in [(58.4, 14.0), (124.4, 14.0)] {
        let x0 = x - 1.4;
        out.push(text(x, 60.2, "verspringende overlappingen", 2.82, true, dark));
        out.push(text(x0 + 3.4, 52.5, "enkel", 2.82, true, dark));
        for k in [1.0, 2.0] {
            out.push(text(x0 + k * wide + 2.3, 54.4, "bundel", 2.82, true, dark));
            out.push(text(x0 + k * wide + 3.4, 50.5, &format!("van {}", k + 1.0), 2.82, true, dark));
        }
        out.push(text(x0 + 49.4, 58.2, "niet", 2.82, true, dark));
        out.push(text(x0 + 43.2, 54.3, "verspringend", 2.82, true, dark));
    }
    for (k, diameter) in ["6", "8", "10", "12", "16", "20"].into_iter().enumerate() {
        let y = 46.5 - 4.0 * k as f64;
        out.push(text(48.9, y, diameter, 2.82, false, dark));
        for x in [61.7, 75.7, 89.7, 106.7, 127.7, 141.7, 155.7, 172.7] {
            out.push(text(x, y, "-", 2.82, false, dark));
        }
    }
    for (k, says) in [
        "1) Vrije ruimte tussen overlappende staven niet groter dan: 4x diameter of 50 mm",
        "2) Slechte aanhechting: bovenwapening als storthoogte >250 mm",
        "3) Maximaal 25% van de overlappingen vinden plaats in 1 doorsnede, overige verspringend met minimaal 1.3 * overlappingslengte",
        "4) Niet verspringende overlappingen: als meer dan 50% van de overlappingen in 1 doorsnede zitten.",
        "5) Bij staafbundels grootste diameter aanhouden.",
    ].into_iter().enumerate() {
        out.push(text(7.8, 21.8 - 3.93 * k as f64, says, 2.82, false, dark));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_lies_within_its_size_and_every_part_can_be_changed() {
        let (lo, hi) = SIZE;
        let all = laps([53, 14, 53], [69, 182, 168]);
        for sign in &all {
            let ops = edit::one(&Document::default(), sign, 1.0);
            assert!(!ops.is_empty() && !edit::fields(sign).is_empty(), "{sign}");
            for op in ops {
                let points = match op {
                    Op::Line(a, b, ..) => vec![a, b],
                    Op::Area(points, _) | Op::Mask(points) => points,
                    // (in the typeface of the signs, and in the one that stands in for it)
                    Op::Text(t) => [em_width(&t.text, FAMILY, t.bold, t.italic), width_in(Some(own_font(t.bold)), &t.text)].into_iter().map(|wide| [t.at[0] + wide * t.height, t.at[1]]).chain([t.at]).collect(),
                };
                assert!(points.iter().all(|p| p[0] >= lo[0] && p[1] >= lo[1] && p[0] <= hi[0] && p[1] <= hi[1]), "{sign}");
            }
        }
    }
}
