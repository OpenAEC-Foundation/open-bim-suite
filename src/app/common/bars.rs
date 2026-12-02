//! Text and rows of the reinforcement of an element, for drawings and properties.

use bim_core::{Element, Shape};

/// The bars the reinforcement of `e` makes in it: a member's top and bottom bars and its
/// stirrups, or the bars of the nets of a slab or a wall (with the openings `model` has in it).
/// `None` when it has none.
pub(in crate::app) fn bars_of(model: &bim_core::Model, e: &Element) -> Option<Result<Vec<bim_core::reinforcement::BarRow>, bim_core::Refusal>> {
    match (&e.reinforcement, &e.nets, &e.shape) {
        (Some(r), _, Shape::Linear(l)) => Some(l.profile.profile().and_then(|profile| r.rows(&profile, (l.end - l.start).length(), &e.extras))),
        (_, Some(n), Shape::Planar(p)) => Some(n.laid(p, &model.openings_of(e.id), &e.extras).map(|bars| bim_core::reinforcement::net_rows(&bars))),
        _ => None,
    }
}

/// The nets of a slab or a wall in a line: "onder Ø10-150 #, boven Ø8-150 #", with the words
/// for below and on top.
pub(in crate::app) fn nets_text(n: &bim_core::reinforcement::Nets, below: &str, above: &str) -> String {
    let mm = |v: f64| (v * 1000.0).round() as i64;
    let net = |word: &str, net: bim_core::reinforcement::Net| format!("{word} Ø{}-{} #", mm(net.diameter), mm(net.spacing));
    std::iter::once(net(below, n.bottom)).chain(n.top.map(|t| net(above, t))).collect::<Vec<_>>().join(", ")
}

/// A member's reinforcement in a line: "2Ø12 + 3Ø16, Ø8-150".
pub(in crate::app) fn bars_text(r: &bim_core::reinforcement::Reinforcement) -> String {
    let mm = |v: f64| (v * 1000.0).round() as i64;
    let row = |b: bim_core::reinforcement::Bars| format!("{}Ø{}", b.count, mm(b.diameter));
    let along: Vec<String> = [r.top, r.bottom].into_iter().filter(|b| b.count > 0).map(row).collect();
    format!("{}, Ø{}-{}", along.join(" + "), mm(r.stirrup), mm(r.spacing))
}

