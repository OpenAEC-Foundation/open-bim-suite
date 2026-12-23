//! Text and rows of the reinforcement of an element, for drawings and properties.

use bim_core::{Element, Shape};

/// The bars the reinforcement of `e` makes in it: a member's top and bottom bars and its
/// stirrups, or the bars of the nets of a slab or a wall (with the openings `model` has in it).
/// `None` when it has none.
pub fn bars_of(model: &bim_core::Model, e: &Element) -> Option<Result<Vec<bim_core::reinforcement::BarRow>, bim_core::Refusal>> {
    match (&e.reinforcement, &e.nets, &e.shape) {
        (Some(r), _, Shape::Linear(l)) => Some(l.profile.profile().and_then(|profile| r.rows_cut(&profile, (l.end - l.start).length(), &e.extras, &model.tongues(e.id)))),
        (_, Some(n), Shape::Planar(p)) => {
            let openings = model.openings_of(e.id);
            // the rows of the nets, then those of the starters and head hairpins of a wall
            Some(n.laid(p, &openings, &e.extras).and_then(|bars| {
                let mut rows = bim_core::reinforcement::net_rows(&bars);
                rows.extend(bim_core::reinforcement::bent_rows(&n.bent(p, &openings, &e.extras, model.footing_of(e).as_ref())?));
                Ok(rows)
            }))
        }
        _ => None,
    }
}

/// The nets of a slab or a wall in a line, or the cages of a wall `holed` by openings ("4Ø20 +
/// 2Ø16, Ø8-150 / Ø8-200 / Ø6-200": its strips' bars, the stirrups under and over the openings
/// and the ties of the piers): "onder Ø10-150 #, boven Ø8-150 #", with the words
/// for below and on top.
pub fn nets_text(n: &bim_core::reinforcement::Nets, holed: bool, below: &str, above: &str) -> String {
    let mm = |v: f64| (v * 1000.0).round() as i64;
    if let (Some(c), true) = (&n.cages, holed) {
        let tie = |t: bim_core::reinforcement::Ties| format!("Ø{}-{}", mm(t.diameter), mm(t.spacing));
        return format!("{}Ø{} + 2Ø{}, {} / {} / {}", 2 * c.rows, mm(c.bottom), mm(c.top), tie(c.lower), tie(c.upper), tie(c.ties));
    }
    let net = |word: &str, net: bim_core::reinforcement::Net| format!("{word} Ø{}-{} #", mm(net.diameter), mm(net.spacing));
    std::iter::once(net(below, n.bottom)).chain(n.top.map(|t| net(above, t))).collect::<Vec<_>>().join(", ")
}

/// A member's reinforcement in a line: "2Ø12 + 3Ø16, Ø8-150".
pub fn bars_text(r: &bim_core::reinforcement::Reinforcement) -> String {
    let mm = |v: f64| (v * 1000.0).round() as i64;
    let row = |b: bim_core::reinforcement::Bars| format!("{}Ø{}", b.count, mm(b.diameter));
    let along: Vec<String> = [r.top, r.bottom, if r.basket { r.side } else { bim_core::reinforcement::Bars { count: 0, diameter: 0.0 } }].into_iter().filter(|b| b.count > 0).map(row).collect();
    format!("{}, Ø{}-{}", along.join(" + "), mm(r.stirrup), mm(r.spacing))
}

