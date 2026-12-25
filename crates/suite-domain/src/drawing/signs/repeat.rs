//! The detail that repeats along a line: the courses of a brick wall, insulation, battens or the
//! ground, to the left of the line as it was drawn. Its sizes are those of the thing itself, in
//! millimetres of the model.

use super::*;
use std::f64::consts::TAU;

/// What can repeat, by its key, with how deep it is and how far it goes on (millimetres).
pub const MOTIFS: [(&str, f64, f64); 4] = [("brick", 100.0, 62.5), ("insulation", 100.0, 60.0), ("batten", 38.0, 400.0), ("ground", 100.0, 300.0)];

/// The joint between two bricks, and how wide a batten is (millimetres).
const JOINT: f64 = 12.5;
const BATTEN: f64 = 38.0;
/// Steps closer on paper than this are drawn as one (millimetres), and at most so many are.
const CLOSEST: f64 = 0.35;
const MOST: f64 = 5000.0;

/// The motif of a sign: its key, how deep it is and how far it goes on. The first where it names
/// none, and its usual sizes where it says none.
pub fn motif(sign: &Value) -> (&'static str, f64, f64) {
    let (key, depth, step) = sign["motif"].as_str().and_then(|k| MOTIFS.into_iter().find(|m| m.0 == k)).unwrap_or(MOTIFS[0]);
    let or = |v: &Value, usual: f64| Some(number(v, usual)).filter(|x| *x > 0.0).unwrap_or(usual);
    (key, or(&sign["depth"], depth), or(&sign["step"], step))
}

pub(super) fn repeat(d: &mut Draw, s: &Value) {
    let (key, depth, step) = motif(s);
    let (depth, step) = (depth / 1000.0, step / 1000.0);
    let (width, ink) = (number(&s["width"], 0.18), colour(&s["color"]).unwrap_or(BLACK));
    let side = if s["other_side"] == true { -1.0 } else { 1.0 };
    for pair in points(&s["points"]).windows(2) {
        let long = pair[0].distance(pair[1]);
        let along = (pair[1] - pair[0]).normalize_or_zero();
        let across = along.perp() * side;
        let at = |x: f64, y: f64| pair[0] + along * x + across * y;
        if key == "ground" || step < CLOSEST * d.mm || long / step > MOST {
            d.line(pair[0], pair[1], if key == "ground" { width * 2.0 } else { width }, ink);
            if key != "ground" {
                d.line(at(0.0, depth), at(long, depth), width, ink);
                continue;
            }
        }
        if step < CLOSEST * d.mm || long / step > MOST {
            continue;
        }
        let mut wave = Vec::new();
        for k in 0..(long / step - 1e-9).ceil() as usize {
            let x = k as f64 * step;
            match key {
                "brick" | "batten" => {
                    let wide = if key == "brick" { (step - JOINT / 1000.0).max(step * 0.5) } else { (BATTEN / 1000.0).min(step) };
                    let (to, whole) = ((x + wide).min(long), x + wide <= long + 1e-9);
                    d.path(&[at(x, 0.0), at(to, 0.0), at(to, depth), at(x, depth), at(x, 0.0)], width, ink);
                    // timber cut across has its diagonals
                    if key == "batten" && whole {
                        d.line(at(x, 0.0), at(to, depth), width, ink);
                        d.line(at(x, depth), at(to, 0.0), width, ink);
                    }
                }
                "ground" => {
                    for i in 0..3 {
                        let from = x + step * (0.2 + 0.2 * i as f64);
                        if from - depth >= 0.0 && from <= long {
                            d.line(at(from, 0.0), at(from - depth, -depth), width, ink);
                        }
                    }
                }
                _ => {
                    for i in usize::from(k > 0)..=16 {
                        let t = i as f64 / 16.0;
                        // (the loops bulge over each other, as a quilt is drawn)
                        let bulge = (2.0 * TAU * t).sin() * step * 0.22;
                        let on = (x + step * t - bulge).clamp(0.0, long);
                        if x + step * t <= long + 1e-9 {
                            wave.push(at(on, depth * (1.0 - (TAU * t).cos()) / 2.0));
                        }
                    }
                }
            }
        }
        if !wave.is_empty() {
            d.path(&wave, width, ink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lines(sign: Value, scale: f64) -> Vec<([f64; 2], [f64; 2])> {
        edit::one(&Document::default(), &sign, scale).into_iter().filter_map(|op| if let Op::Line(a, b, ..) = op { Some((a, b)) } else { None }).collect()
    }

    fn reach(lines: &[([f64; 2], [f64; 2])], k: usize) -> (f64, f64) {
        lines.iter().flat_map(|(a, b)| [a[k], b[k]]).fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
    }

    #[test]
    fn a_motif_repeats_along_its_line_and_stays_on_its_side() {
        let sign = |motif: &str| json!({"kind": "repeat", "motif": motif, "points": [[0.0, 0.0], [1.0, 0.0]]});
        // sixteen courses of a brick wall to the metre, four lines each
        let bricks = lines(sign("brick"), 10.0);
        assert_eq!(bricks.len(), 16 * 4);
        for motif in MOTIFS {
            let drawn = lines(sign(motif.0), 10.0);
            let (x, y) = (reach(&drawn, 0), reach(&drawn, 1));
            assert!(x.0 > -1e-9 && x.1 < 1.0 + 1e-9, "{motif:?}: {x:?}");
            // (the ground lies under its line)
            let deep = if motif.0 == "ground" { -y.0 } else { y.1 };
            assert!((deep - motif.1 / 1000.0).abs() < 1e-6, "{motif:?}: {y:?}");
        }
        let mut other = sign("batten");
        other["other_side"] = true.into();
        assert!(reach(&lines(other, 10.0), 1).1 < 1e-9);
        // so small on paper that nothing of it can be told apart, it is its two sides
        assert_eq!(lines(sign("brick"), 500.0).len(), 2);
    }

    #[test]
    fn its_sizes_are_typed_and_come_back_to_the_usual_when_left_empty() {
        use edit::{retyped, typed, Field};
        let sign = json!({"kind": "repeat", "motif": "brick", "points": [[0.0, 0.0], [1.0, 0.0]]});
        assert_eq!([typed(&sign, Field::Depth), typed(&sign, Field::Step)], ["100", "62.5"]);
        let own = retyped(&sign, Field::Depth, "140").unwrap();
        assert_eq!(motif(&own), ("brick", 140.0, 62.5));
        assert_eq!(motif(&retyped(&own, Field::Depth, "").unwrap()).1, 100.0);
        // another motif has sizes of its own
        assert_eq!(motif(&retyped(&own, Field::Motif, "batten").unwrap()), ("batten", 38.0, 400.0));
        assert_eq!(retyped(&sign, Field::Motif, "nothing like it"), None);
    }
}
