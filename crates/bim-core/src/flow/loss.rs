//! The pressure that is lost from a unit to each terminal it feeds: by friction in the runs, in
//! the fittings and in the parts and the appliances on the way. The way that loses most is the
//! critical one; what the others lose less has to be throttled to balance the network.
//!
//! A fitting loses its factor times the pressure of what moves through it (half the density times
//! the speed squared): in a tee the speed in the branch, elsewhere the higher of the speeds in its
//! two runs. The factor is the one the user says ([`FittingData::factor`]); without one it is
//! estimated by general formulas: for a corner and a round bend those of Weisbach, for a run that
//! widens that of Borda and Carnot, and for one that narrows half of what the area gets less. In a
//! tee only the branch loses, as in a corner of its angle. Those are estimates for a design. What
//! the maker of a fitting measured goes before them.
//!
//! What a damper, a valve, a terminal or another appliance loses is only known when it is said
//! ([`FittingData::pressure`]). Until then it counts for nothing, and it is among
//! [`Routes::unknown`].

use super::*;
use crate::join::{BendMake, TeeMake, GORE};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// What is said of a fitting or an appliance of the building services besides what it looks like.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FittingData {
    /// The loss factor of a fitting; none: the estimate for its kind.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub factor: Option<f64>,
    /// The pressure lost in an appliance or a part at what flows through it (pascals).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pressure: Option<f64>,
    /// The number it is ordered by.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub article: String,
}

/// What is lost at one place on a way: in the unit, a run, a fitting, a part or the terminal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    pub id: ElementId,
    /// How far the way goes along it (metres): of a run alone. A run without a length is the corner
    /// it comes round where no fitting stands.
    pub length: f64,
    /// What is lost there (pascals).
    pub lost: f64,
}

/// The way from the unit to one terminal, and back where it is a circuit.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub terminal: ElementId,
    /// Everything on it, the unit first.
    pub through: Vec<ElementId>,
    /// What is lost along it one after the other, the unit first: together that is all of it.
    pub steps: Vec<Step>,
    /// What the terminal takes (cubic metres an hour).
    pub hourly: f64,
    /// How far it is along the axes of the runs (metres).
    pub length: f64,
    /// What is lost on the way (pascals).
    pub friction: f64,
    pub fittings: f64,
    pub parts: f64,
}

impl Route {
    /// All that is lost on the way (pascals).
    pub fn total(&self) -> f64 {
        self.friction + self.fittings + self.parts
    }
}

/// The ways from one unit to the terminals it feeds.
#[derive(Debug, Clone, PartialEq)]
pub struct Routes {
    /// The unit they are counted from, or the part it all comes in through; none in a network that
    /// has neither.
    pub source: Option<ElementId>,
    /// The services on the way: one, or the supply and the return of a circuit.
    pub services: Vec<Service>,
    pub fluid: Fluid,
    /// The way that loses most first.
    pub routes: Vec<Route>,
    /// What is on the way and of which it is not known what it loses: a run of no known wall, a
    /// part or a terminal of which it is not said, a terminal of a circuit that is not closed.
    pub unknown: BTreeSet<ElementId>,
    /// The factor each fitting is counted with, and what is lost in it (pascals): of one passed
    /// more than once the most.
    pub fitted: BTreeMap<ElementId, (f64, f64)>,
}

impl Routes {
    /// The way that loses most.
    pub fn critical(&self) -> Option<&Route> {
        self.routes.first()
    }

    /// How much less `route` loses than the critical way: what is to be throttled in it (pascals).
    pub fn surplus(&self, route: &Route) -> f64 {
        self.critical().map_or(0.0, |most| most.total() - route.total())
    }

    /// How many on `route` are unknown.
    pub fn unknown_on(&self, route: &Route) -> usize {
        route.through.iter().filter(|id| self.unknown.contains(id)).count()
    }
}

/// The flow coefficient (Kv) a valve is to have that throttles `pascals` when `hourly` cubic metres
/// an hour of `fluid` flow through it: how much water of 1000 kg/m³ flows through it at 1 bar.
/// None where nothing is to be throttled.
pub fn valve_coefficient(hourly: f64, pascals: f64, fluid: Fluid) -> Option<f64> {
    (hourly > 0.0 && pascals > 0.0).then(|| hourly * (fluid.density / 1000.0 / (pascals / 1e5)).sqrt())
}

/// The loss factor of a sharp corner of `turn` radians (Weisbach).
fn sharp(turn: f64) -> f64 {
    let square = (turn / 2.0).sin().powi(2);
    0.9457 * square + 2.047 * square * square
}

/// The loss factor of a bend of `turn` radians. A round one by Weisbach, and never more than that of
/// a sharp corner; one of straight pieces is as its corners, and no better than a round one.
fn bend(b: &crate::join::Bend, turn: f64) -> f64 {
    let round = (0.131 + 1.847 * (0.5 / b.radius.max(0.5)).powf(3.5)) * turn / std::f64::consts::FRAC_PI_2;
    let round = round.min(sharp(turn));
    match b.make {
        BendMake::Smooth => round,
        BendMake::Segments => {
            let corners = (turn / GORE - 1e-9).ceil().max(1.0);
            (corners * sharp(turn / corners)).max(round)
        }
        BendMake::Mitre => sharp(turn),
    }
}

/// The loss factor of a run that goes from a clear area of `up` to one of `down`, on the speed in
/// the smaller of the two.
fn change(up: f64, down: f64) -> f64 {
    let part = up.min(down) / up.max(down);
    if down > up { (1.0 - part).powi(2) } else { 0.5 * (1.0 - part) }
}

/// Where along `a` and along `b` (metres from the start of each) two runs meet that go on into each
/// other: where they are nearest at an end of either.
fn met(a: &LinearDef, b: &LinearDef) -> (f64, f64) {
    let on_a = [b.start, b.end].map(|q| (along(a, q), along(b, q), q.distance(at(a, along(a, q)))));
    let on_b = [a.start, a.end].map(|q| (along(a, q), along(b, q), q.distance(at(b, along(b, q)))));
    let nearest = on_a.into_iter().chain(on_b).min_by(|x, y| x.2.total_cmp(&y.2));
    nearest.map_or((0.0, 0.0), |(a, b, _)| (a, b))
}

/// How far along `l` the point nearest `q` is, and the point that far along it.
fn along(l: &LinearDef, q: DVec3) -> f64 {
    let way = (l.end - l.start).normalize_or_zero();
    (q - l.start).dot(way).clamp(0.0, l.start.distance(l.end))
}

fn at(l: &LinearDef, far: f64) -> DVec3 {
    l.start + (l.end - l.start).normalize_or_zero() * far
}

/// What was lost up to a place on the way.
#[derive(Debug, Clone, Copy, Default)]
struct Lost {
    length: f64,
    friction: f64,
    fittings: f64,
    parts: f64,
}

/// What flows out of a run: into another one, at this place along that, or to a terminal.
enum Out {
    Run(usize, f64),
    Terminal(ElementId),
}

/// The supply and the return of the heating make a circuit together.
fn circles(service: Service) -> bool {
    matches!(service, Service::HeatingSupply | Service::HeatingReturn)
}

impl Model {
    /// What is lost of the pressure between every unit and the terminals it feeds, for each network
    /// of which it is known what flows through it ([`Model::flows`]). `roughness`: that of the
    /// inside of a run (metres), where it is known. `of_type`: the loss factor the type of a fitting
    /// has, which counts where none is said of the fitting itself. The supply and the return of a
    /// radiator are one way.
    pub fn pressure_routes(&self, roughness: impl Fn(&Element) -> Option<f64>, of_type: impl Fn(&Element) -> Option<f64>) -> Vec<Routes> {
        let net = self.flow_networks();
        if net.trees.is_empty() {
            return Vec::new();
        }
        let place: BTreeMap<ElementId, usize> = net.runs.iter().enumerate().map(|(k, r)| (r.id, k)).collect();
        // the fittings between every two runs
        let mut joints: BTreeMap<(usize, usize), Vec<&Element>> = BTreeMap::new();
        for e in self.iter() {
            let Shape::Connection(c) = &e.shape else { continue };
            let on: Vec<usize> = c.members().filter_map(|id| place.get(&id).copied()).collect();
            for (n, &a) in on.iter().enumerate() {
                for &b in on[n + 1..].iter().filter(|b| **b != a) {
                    joints.entry((a.min(b), a.max(b))).or_default().push(e);
                }
            }
        }
        let found: Vec<Routes> = net.trees.iter().filter_map(|tree| self.routes_in(&net, tree, &joints, &roughness, &of_type)).collect();
        // the supply and the return of one unit, or of one terminal where there is no unit
        let mut all: Vec<Routes> = Vec::new();
        for mut next in found {
            if next.services.iter().copied().all(circles) {
                while let Some(k) = all.iter().position(|r| r.services.iter().copied().all(circles) && ((r.source.is_some() && r.source == next.source) || r.routes.iter().any(|a| next.routes.iter().any(|b| a.terminal == b.terminal)))) {
                    next = together(all.remove(k), next);
                }
            }
            all.push(next);
        }
        for r in &mut all {
            self.count_ends(r);
        }
        all
    }

    /// The ways through one network, without what is lost in its unit and in its terminals.
    fn routes_in(&self, net: &Networks, tree: &Tree, joints: &BTreeMap<(usize, usize), Vec<&Element>>, roughness: &impl Fn(&Element) -> Option<f64>, of_type: &impl Fn(&Element) -> Option<f64>) -> Option<Routes> {
        let service = tree.order.iter().find_map(|k| net.runs[*k].service)?;
        let fluid = service.fluid()?;
        // (what it gives comes from the terminals and goes to the unit)
        let back = matches!(service, Service::ReturnAir | Service::ExhaustAir | Service::HeatingReturn);
        let mut routes = Routes { source: None, services: vec![service], fluid, routes: Vec::new(), unknown: BTreeSet::new(), fitted: BTreeMap::new() };
        // where it comes into each run, what was lost by then, and by way of what
        let mut comes: BTreeMap<usize, (f64, Lost)> = BTreeMap::new();
        let mut by: BTreeMap<usize, (usize, Vec<Step>)> = BTreeMap::new();
        let mut fed_by: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (c, before) in tree.from.iter().filter(|(c, _)| net.carried[**c] > 0.0) {
            if let Some(before) = before {
                fed_by.entry(*before).or_default().push(*c);
            }
        }
        for &k in &tree.order {
            let run = &net.runs[k];
            let long = run.line.start.distance(run.line.end);
            // (a flexible run is longer than from end to end)
            let bowed = self.run_length(run.id).map_or(1.0, |all| all / long.max(1e-9));
            let hose = |id: ElementId| self.get(id).is_some_and(|e| e.laid_as() == crate::Laid::Flexible);
            let mut outs: Vec<(f64, f64, Out)> = Vec::new();
            for &c in fed_by.get(&k).into_iter().flatten() {
                let (here, there) = met(&run.line, &net.runs[c].line);
                outs.push((here, net.carried[c], Out::Run(c, there)));
            }
            for (_, id, q) in net.terminals.iter().filter(|(on, ..)| *on == k) {
                if let Some(hourly) = self.get(*id).and_then(|e| e.flow).filter(|f| *f > 0.0) {
                    outs.push((along(&run.line, *q), hourly, Out::Terminal(*id)));
                }
            }
            let (enters, start) = match comes.get(&k) {
                Some(here) => *here,
                None => {
                    // on its unit, or on a part it comes in through; else at an end nothing is on
                    let lets_through = |id: ElementId| self.get(id).and_then(role_of).is_some_and(|r| r.in_line().is_some());
                    let source = net.sources.iter().filter(|(on, ..)| *on == k).min_by_key(|(_, id, _)| lets_through(*id));
                    routes.source = routes.source.or(source.map(|(_, id, _)| *id));
                    let free = |end: f64| outs.iter().all(|(here, ..)| (here - end).abs() > TOUCH);
                    let open = [0.0, long].into_iter().find(|end| free(*end)).unwrap_or(0.0);
                    (source.map_or(open, |(_, _, q)| along(&run.line, *q)), Lost::default())
                }
            };
            let section = run.clear();
            let rough = self.get(run.id).and_then(roughness);
            let way = (run.line.end - run.line.start).normalize_or_zero();
            outs.sort_by(|a, b| (a.0 - enters).abs().total_cmp(&(b.0 - enters).abs()));
            for side in [1.0, -1.0] {
                let here = |o: &&(f64, f64, Out)| if side > 0.0 { o.0 >= enters } else { o.0 < enters };
                let mut flowing: f64 = outs.iter().filter(here).map(|o| o.1).sum();
                let (mut far, mut lost) = (0.0, start);
                for (place, takes, out) in outs.iter().filter(here) {
                    let on = (place - enters).abs();
                    if on > far + 1e-9 {
                        lost.length += (on - far) * bowed;
                        match section.zip(rough).and_then(|((area, across), rough)| friction_through(area, across, flowing, fluid, rough)) {
                            Some(each) => lost.friction += (on - far) * bowed * each,
                            None => {
                                routes.unknown.insert(run.id);
                            }
                        }
                        far = on;
                    }
                    // how far along this run, and what that takes
                    let here = Step { id: run.id, length: lost.length - start.length, lost: lost.friction - start.friction };
                    match out {
                        Out::Terminal(id) => {
                            // the way it came, from the unit on
                            let mut steps = vec![Step { id: *id, length: 0.0, lost: 0.0 }, here];
                            let mut last = k;
                            while let Some((before, over)) = by.get(&last) {
                                steps.extend(over.iter().rev());
                                last = *before;
                            }
                            steps.reverse();
                            let through = steps.iter().map(|s| s.id).collect();
                            routes.routes.push(Route { terminal: *id, through, steps, hourly: *takes, length: lost.length, friction: lost.friction, fittings: lost.fittings, parts: lost.parts });
                        }
                        Out::Run(c, there) => {
                            let next = &net.runs[*c];
                            let mut lost = lost;
                            let mut over = vec![here];
                            let pair = (k.min(*c), k.max(*c));
                            if let Some(part) = net.between.get(&pair).and_then(|id| self.get(*id)) {
                                let pascals = part.fitting.as_ref().and_then(|f| f.pressure);
                                over.push(Step { id: part.id, length: 0.0, lost: pascals.unwrap_or(0.0) });
                                match pascals {
                                    Some(pascals) => lost.parts += pascals,
                                    None if matches!(role_of(part), Some(PointRole::Pump | PointRole::Fan)) => {}
                                    None => {
                                        routes.unknown.insert(part.id);
                                    }
                                }
                            } else {
                                let long = next.line.start.distance(next.line.end);
                                let (on, off) = (way * side, (next.line.end - next.line.start).normalize_or_zero());
                                let off = if *there <= TOUCH || (*there < long - TOUCH && on.dot(off) >= 0.0) { off } else { -off };
                                let turn = on.angle_between(off);
                                let speed = |section: Option<(f64, f64)>, hourly: f64| section.map(|(area, _)| hourly / 3600.0 / area);
                                let beyond = next.clear();
                                let speeds = speed(section, flowing).zip(speed(beyond, *takes));
                                let between = joints.get(&pair).map(Vec::as_slice).unwrap_or_default();
                                for e in between {
                                    let at = over.len();
                                    over.push(Step { id: e.id, length: 0.0, lost: 0.0 });
                                    let Shape::Connection(c) = &e.shape else { continue };
                                    let Some(((before, after), ((up, _), (down, _)))) = speeds.zip(section.zip(beyond)) else {
                                        routes.unknown.insert(e.id);
                                        continue;
                                    };
                                    let (up, down) = if back { (down, up) } else { (up, down) };
                                    let (usual, moves) = match &c.kind {
                                        ConnectionKind::Bend(b) => (bend(b, turn), before.max(after)),
                                        ConnectionKind::Tee(t) => {
                                            // (a branch that comes square to it is led off under 45° and bent on)
                                            let square = (turn - std::f64::consts::FRAC_PI_2).abs() < 0.02;
                                            let usual = if t.make == TeeMake::Wye && square { 2.0 * sharp(turn / 2.0) } else { sharp(turn) };
                                            (usual, if c.primary == run.id { after } else if c.primary == next.id { before } else { before.max(after) })
                                        }
                                        ConnectionKind::Transition(t) => {
                                            // over to a line beside it: a corner out and one back
                                            let gap = next.line.start - run.line.start;
                                            let beside = (gap - way * gap.dot(way)).length();
                                            let aside = if t.offset.is_some() { 2.0 * sharp(beside.atan2(t.length.max(beside))) } else { 0.0 };
                                            (change(up, down) + aside, before.max(after))
                                        }
                                        _ => (sharp(turn), before.max(after)),
                                    };
                                    let factor = e.fitting.as_ref().and_then(|f| f.factor).or_else(|| of_type(e)).unwrap_or(usual);
                                    let pascals = factor * fluid.density * moves * moves / 2.0;
                                    lost.fittings += pascals;
                                    over[at].lost = pascals;
                                    let most = routes.fitted.entry(e.id).or_insert((factor, pascals));
                                    if pascals > most.1 {
                                        *most = (factor, pascals);
                                    }
                                }
                                // round a corner that has no fitting (a hose has no corners)
                                if let (true, Some((before, after))) = (between.is_empty() && !hose(run.id) && !hose(next.id), speeds) {
                                    let pascals = sharp(turn) * fluid.density * before.max(after).powi(2) / 2.0;
                                    lost.fittings += pascals;
                                    over.push(Step { id: next.id, length: 0.0, lost: pascals });
                                }
                            }
                            comes.insert(*c, (*there, lost));
                            by.insert(*c, (k, over));
                        }
                    }
                    flowing -= takes;
                }
            }
        }
        (!routes.routes.is_empty()).then_some(routes)
    }

    /// Counts what is lost in the unit and in the terminals with it, once for every way, and puts
    /// the way that loses most first.
    fn count_ends(&self, r: &mut Routes) {
        let pressure = |id: ElementId| self.get(id).and_then(|e| e.fitting.as_ref()?.pressure);
        let circuit = r.services.iter().copied().all(circles);
        for route in &mut r.routes {
            match pressure(route.terminal) {
                Some(pascals) => {
                    route.parts += pascals;
                    route.steps.iter_mut().find(|s| s.id == route.terminal).into_iter().for_each(|s| s.lost = pascals);
                }
                None => {
                    r.unknown.insert(route.terminal);
                }
            }
            // a way there and none back
            if circuit && route.through.iter().filter(|id| **id == route.terminal).count() < 2 {
                r.unknown.insert(route.terminal);
            }
            let mut seen = BTreeSet::new();
            route.through.retain(|id| seen.insert(*id));
            if let Some(source) = r.source {
                let pascals = pressure(source).unwrap_or(0.0);
                route.parts += pascals;
                route.through.insert(0, source);
                route.steps.insert(0, Step { id: source, length: 0.0, lost: pascals });
            }
        }
        // (what a unit loses inside is its own affair; a valve it comes in through is not one)
        r.unknown.extend(r.source.filter(|id| pressure(*id).is_none() && self.get(*id).and_then(role_of).is_some_and(|role| role.in_line().is_some() && !matches!(role, PointRole::Pump | PointRole::Fan))));
        debug_assert!(r.routes.iter().all(|way| (way.steps.iter().map(|s| s.lost).sum::<f64>() - way.total()).abs() < 1e-6 * way.total().max(1.0)));
        r.routes.sort_by(|a, b| b.total().total_cmp(&a.total()).then(a.terminal.cmp(&b.terminal)));
    }
}

/// The ways of a supply and those of its return as one: those to one terminal are one way.
fn together(mut a: Routes, b: Routes) -> Routes {
    a.source = a.source.or(b.source);
    a.services.extend(b.services.into_iter().filter(|s| !a.services.contains(s)).collect::<Vec<_>>());
    a.unknown.extend(b.unknown);
    a.fitted.extend(b.fitted);
    for r in b.routes {
        match a.routes.iter_mut().find(|o| o.terminal == r.terminal) {
            Some(same) => {
                same.through.extend(r.through);
                // (there and back again)
                same.steps.extend(r.steps.into_iter().rev().skip(1));
                same.length += r.length;
                same.friction += r.friction;
                same.fittings += r.fittings;
                same.parts += r.parts;
            }
            None => a.routes.push(r),
        }
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::join::{Bend, Tee};
    use crate::ProfileDef;

    const ROUGH: f64 = 0.00015;
    const SQUARE: ProfileDef = ProfileDef::Rectangle { width: 0.3, height: 0.3 };

    fn run(m: &mut Model, service: Service, from: DVec3, to: DVec3, profile: ProfileDef) -> ElementId {
        let line = LinearDef { start: from, end: to, profile, roll: 0.0, role: service.role() };
        let mut e = Element::in_project(&m.grid, "Run", None, Shape::Linear(line));
        e.service = Some(service);
        m.add(e).unwrap()
    }

    fn point(m: &mut Model, role: PointRole, at: [f64; 3], size: [f64; 3], flow: Option<f64>, pressure: Option<f64>) -> ElementId {
        let shape = Shape::Point(PointDef { at: at.into(), rotation: 0.0, size: size.into(), opening: None, mirrored: false, role });
        let mut e = Element::in_project(&m.grid, "Thing", None, shape);
        e.flow = flow;
        e.fitting = pressure.map(|p| Box::new(FittingData { pressure: Some(p), ..Default::default() }));
        m.add(e).unwrap()
    }

    /// A unit whose supply is at the origin.
    fn unit(m: &mut Model) -> ElementId {
        point(m, PointRole::AirHandlingUnit, [-1.0, -0.25, -0.5], [2.0, 1.0, 1.0], None, None)
    }

    /// A terminal on the end of a run at `at`.
    fn grille(m: &mut Model, at: DVec3, flow: f64, pressure: Option<f64>) -> ElementId {
        point(m, PointRole::AirTerminal, (at - DVec3::Z * 0.1).to_array(), [0.3, 0.3, 0.1], Some(flow), pressure)
    }

    fn near(found: f64, by_hand: f64) {
        assert!((found / by_hand - 1.0).abs() < 0.005, "{found} {by_hand}");
    }

    fn say(m: &mut Model, id: ElementId, factor: Option<f64>) {
        let e = Element { fitting: Some(Box::new(FittingData { factor, ..Default::default() })), ..m.get(id).unwrap().clone() };
        m.replace(e).unwrap();
    }

    fn joint(m: &Model, of: impl Fn(&ConnectionKind) -> bool) -> ElementId {
        m.iter().find(|e| matches!(&e.shape, Shape::Connection(c) if of(&c.kind))).unwrap().id
    }

    #[test]
    fn the_factors_of_fittings_are_those_worked_out_by_hand() {
        let quarter = std::f64::consts::FRAC_PI_2;
        // a sharp corner of 90°: sin² 45° = 0.5, so 0.9457 × 0.5 + 2.047 × 0.25 = 0.985; one of
        // 45°: sin² 22.5° = 0.1464, so 0.1385 + 0.0439 = 0.182
        near(sharp(quarter), 0.985);
        near(sharp(quarter / 2.0), 0.1824);
        assert_eq!(sharp(0.0), 0.0);
        // a round bend as sharp as the duct is wide: 0.131 + 1.847 × 0.5^3.5 = 0.294, and half of
        // it for half the turn; at one and a half times 0.131 + 1.847 × 0.3333^3.5 = 0.1705
        let of = |radius, make| Bend { radius, make, ..Bend::of(LinearRole::Duct) };
        near(bend(&of(1.0, BendMake::Smooth), quarter), 0.2943);
        near(bend(&of(1.0, BendMake::Smooth), quarter / 2.0), 0.1471);
        near(bend(&of(1.5, BendMake::Smooth), quarter), 0.1705);
        // without room to go round it is no worse than a corner
        near(bend(&of(0.5, BendMake::Smooth), quarter), 0.985);
        near(bend(&of(1.0, BendMake::Mitre), quarter), 0.985);
        // three corners of 30°: 3 × (0.9457 × 0.06699 + 2.047 × 0.004487) = 0.2176; at a wide
        // radius that is more than the round one has, at a sharp one less
        near(bend(&of(3.0, BendMake::Segments), quarter), 0.2176);
        near(bend(&of(1.0, BendMake::Segments), quarter), 0.2943);
        // to a quarter of the area 0.5 × 0.75, and out of it 0.75²
        near(change(0.4, 0.1), 0.375);
        near(change(0.1, 0.4), 0.5625);
        assert_eq!(change(0.1, 0.1), 0.0);
        // 0.2 m³/h of water of 983.2 kg/m³ at 4000 Pa, 0.04 bar: 0.2 × √(0.9832 / 0.04) = 0.9916
        near(valve_coefficient(0.2, 4000.0, Fluid::HOT_WATER).unwrap(), 0.9916);
        assert_eq!(valve_coefficient(0.2, 0.0, Fluid::HOT_WATER), None);
    }

    #[test]
    fn a_duct_round_a_corner_loses_what_is_worked_out_by_hand() {
        let mut m = Model::default();
        let unit = unit(&mut m);
        let corner = DVec3::new(10.0, 0.0, 0.0);
        let end = DVec3::new(10.0, 5.0, 0.0);
        let a = run(&mut m, Service::SupplyAir, DVec3::ZERO, corner, SQUARE);
        let b = run(&mut m, Service::SupplyAir, corner, end, SQUARE);
        m.update_joins("Join", None);
        let grille = grille(&mut m, end, 1296.0, Some(20.0));
        let all = m.pressure_routes(|_| Some(ROUGH), |_| None);
        let [r] = &all[..] else { panic!("{all:?}") };
        let way = r.critical().unwrap();
        let round = joint(&m, |k| matches!(k, ConnectionKind::Bend(_)));
        assert_eq!((r.source, way.terminal, &way.through[..]), (Some(unit), grille, &[unit, a, round, b, grille][..]));
        // 1296 m³/h is 4 m/s: 0.671 Pa in every metre (see the test of the friction), over 15 m
        assert!((way.length - 15.0).abs() < 1e-9);
        near(way.friction, 15.0 * 0.671);
        // half of 1.2 × 4² is 9.6 Pa, times 0.294
        near(way.fittings, 2.825);
        assert_eq!((way.parts, r.unknown.len()), (20.0, 0));
        near(way.total(), 32.89);
        // and place by place: 6.71 Pa in the first duct, the bend, 3.355 Pa in the second, the grille
        assert_eq!(way.steps.iter().map(|s| (s.id, s.length.round())).collect::<Vec<_>>(), [(unit, 0.0), (a, 10.0), (round, 0.0), (b, 5.0), (grille, 0.0)]);
        for (step, by_hand) in way.steps[1..].iter().zip([6.71, 2.825, 3.355, 20.0]) {
            near(step.lost, by_hand);
        }
        // the factor the maker of the bend says goes before the estimate
        say(&mut m, round, Some(0.5));
        let r = &m.pressure_routes(|_| Some(ROUGH), |_| None)[0];
        near(r.critical().unwrap().fittings, 4.8);
        assert!((r.fitted[&round].0 - 0.5).abs() < 1e-12 && (r.fitted[&round].1 - 4.8).abs() < 0.03);
        // of a duct of no known wall the friction is not known, and it is said which
        let r = &m.pressure_routes(|e| (e.id != b).then_some(ROUGH), |_| None)[0];
        near(r.critical().unwrap().friction, 10.0 * 0.671);
        assert_eq!(r.unknown.iter().copied().collect::<Vec<_>>(), [b]);
        assert_eq!(r.unknown_on(r.critical().unwrap()), 1);
    }

    #[test]
    fn past_a_branch_less_flows_and_the_way_that_loses_most_is_the_critical_one() {
        let mut m = Model::default();
        unit(&mut m);
        let (tee, end, side) = (DVec3::new(4.0, 0.0, 0.0), DVec3::new(8.0, 0.0, 0.0), DVec3::new(4.0, 2.0, 0.0));
        let main = run(&mut m, Service::SupplyAir, DVec3::ZERO, end, SQUARE);
        let branch = run(&mut m, Service::SupplyAir, tee, side, SQUARE);
        m.update_joins("Join", None);
        let far = grille(&mut m, end, 648.0, Some(0.0));
        let near_by = grille(&mut m, side, 648.0, Some(0.0));
        let r = &m.pressure_routes(|_| Some(ROUGH), |_| None)[0];
        assert_eq!(r.routes.iter().map(|r| r.terminal).collect::<Vec<_>>(), [near_by, far]);
        // Up to the branch 1296 m³/h, 0.671 Pa/m; past it 648 m³/h at 2 m/s: Re = 39 735, 1/√λ =
        // 6.524, λ = 0.0235, 0.0235 / 0.3 × 2.4 = 0.188 Pa/m.
        let straight = &r.routes[1];
        near(straight.friction, 4.0 * 0.671 + 4.0 * 0.188);
        assert_eq!((straight.fittings, straight.through.contains(&branch)), (0.0, false));
        // into the branch: 0.985 times the 2.4 Pa of its 2 m/s
        let turned = &r.routes[0];
        near(turned.friction, 4.0 * 0.671 + 2.0 * 0.188);
        near(turned.fittings, 2.364);
        assert!(turned.through.contains(&main));
        // which is 2.364 - 2 × 0.188 more: to be throttled at the far one
        near(r.surplus(straight), 1.988);
        assert_eq!(r.surplus(turned), 0.0);
        // a branch led off under 45°: twice 0.1824
        let made = joint(&m, |k| matches!(k, ConnectionKind::Tee(_)));
        let mut e = m.get(made).unwrap().clone();
        if let Shape::Connection(c) = &mut e.shape {
            c.kind = ConnectionKind::Tee(Tee { make: TeeMake::Wye, ..Tee::of(LinearRole::Duct) });
        }
        m.replace(e).unwrap();
        near(m.pressure_routes(|_| Some(ROUGH), |_| None)[0].fitted[&made].0, 0.3648);

        // what its type says goes before the estimate, and what is said of itself before that
        let of_type = |e: &Element| (e.id == made).then_some(0.5);
        let factor = |m: &Model| m.pressure_routes(|_| Some(ROUGH), of_type)[0].fitted[&made].0;
        near(factor(&m), 0.5);
        let mut e = m.get(made).unwrap().clone();
        e.fitting = Some(Box::new(FittingData { factor: Some(0.0), ..FittingData::default() }));
        m.replace(e).unwrap();
        assert_eq!(factor(&m), 0.0);
    }

    #[test]
    fn a_duct_that_narrows_the_way_the_air_goes_widens_for_air_that_comes_back() {
        // from 0.3 × 0.3 to 0.3 × 0.1 m, a third of the area: 1296 m³/h is 12 m/s in it, 86.4 Pa.
        // Into it 0.5 × 2/3 of that, out of it (2/3)²
        for (service, by_hand) in [(Service::SupplyAir, 28.8), (Service::ReturnAir, 38.4)] {
            let mut m = Model::default();
            let (half, end) = (DVec3::new(5.0, 0.0, 0.0), DVec3::new(10.0, 0.0, 0.0));
            let wide = run(&mut m, service, DVec3::ZERO, half, SQUARE);
            run(&mut m, service, half, end, ProfileDef::Rectangle { width: 0.3, height: 0.1 });
            m.update_joins("Join", None);
            grille(&mut m, end, 1296.0, None);
            // (without a unit it is counted from the largest run, at its open end)
            let r = &m.pressure_routes(|_| Some(ROUGH), |_| None)[0];
            let way = r.critical().unwrap();
            near(way.fittings, by_hand);
            assert!((r.source, way.through[0]) == (None, wide) && (way.length - 10.0).abs() < 1e-9);
            assert_eq!(r.unknown_on(way), 1, "what the grille loses is not said");
        }
    }

    #[test]
    fn a_damper_loses_what_is_said_of_it_and_is_named_until_it_is() {
        let mut m = Model::default();
        unit(&mut m);
        let end = DVec3::new(10.0, 0.0, 0.0);
        let duct = run(&mut m, Service::SupplyAir, DVec3::ZERO, end, SQUARE);
        grille(&mut m, end, 1296.0, Some(20.0));
        let (damper, beyond) = m.put_in_run(duct, DVec3::new(5.0, 0.0, 0.0), PointRole::Damper, DVec3::new(0.2, 0.3, 0.3), "Damper", "Duct 2").unwrap();
        let r = &m.pressure_routes(|_| Some(ROUGH), |_| None)[0];
        let way = r.critical().unwrap();
        assert_eq!((way.parts, r.unknown.iter().copied().collect::<Vec<_>>()), (20.0, vec![damper]));
        assert!(way.through.contains(&damper) && way.through.contains(&beyond));
        // (the 0.2 m the damper takes is not duct)
        near(way.friction, 9.8 * 0.671);
        let e = Element { fitting: Some(Box::new(FittingData { pressure: Some(15.0), ..Default::default() })), ..m.get(damper).unwrap().clone() };
        m.replace(e).unwrap();
        let r = &m.pressure_routes(|_| Some(ROUGH), |_| None)[0];
        assert_eq!((r.critical().unwrap().parts, r.unknown.len()), (35.0, 0));
    }

    #[test]
    fn a_radiator_is_on_one_way_there_and_back() {
        let mut m = Model::default();
        let boiler = point(&mut m, PointRole::Boiler, [0.0, 0.0, 1.0], [0.45, 0.35, 0.7], None, None);
        // 4.41 Pa/m of water of 60 °C (see the test of the friction)
        let tube = ProfileDef::Rectangle { width: 0.013, height: 0.013 };
        let ends = |m: &Model, id: ElementId, service: Service| m.connectors(id).into_iter().find(|(c, _)| c.service == Some(service)).unwrap().0.at;
        let mut far = Vec::new();
        for x in [4.0, 9.0] {
            let radiator = point(&mut m, PointRole::Radiator, [x, 0.0, 0.1], [1.0, 0.1, 0.6], Some(0.03042), Some(500.0));
            far.push(radiator);
            if x > 4.0 {
                continue;
            }
            let mut long = 0.0;
            for service in [Service::HeatingSupply, Service::HeatingReturn] {
                let (a, b) = (ends(&m, boiler, service), ends(&m, radiator, service));
                long += a.distance(b);
                run(&mut m, service, a, b, tube.clone());
            }
            let all = m.pressure_routes(|_| Some(ROUGH), |_| None);
            let [r] = &all[..] else { panic!("{all:?}") };
            assert_eq!((r.source, r.services.len(), r.routes.len(), r.unknown.len()), (Some(boiler), 2, 1, 0));
            let way = r.critical().unwrap();
            assert!((way.length - long).abs() < 1e-9);
            near(way.friction, 4.41 * long);
            // (what the radiator loses is counted once, though two pipes end on it)
            assert_eq!(way.parts, 500.0);
            assert_eq!(way.through.iter().filter(|id| **id == radiator).count(), 1);
        }
        // a radiator with a supply and no return: that is told
        let (a, b) = (ends(&m, far[0], Service::HeatingSupply), ends(&m, far[1], Service::HeatingSupply));
        run(&mut m, Service::HeatingSupply, a, b, tube);
        let all = m.pressure_routes(|_| Some(ROUGH), |_| None);
        assert_eq!((all.len(), all[0].routes.len()), (1, 2));
        assert_eq!(all[0].unknown.iter().copied().collect::<Vec<_>>(), [far[1]]);
    }

    #[test]
    fn nothing_is_worked_out_for_what_does_not_fill_its_pipe() {
        let mut m = Model::default();
        let basin = point(&mut m, PointRole::Sanitary, [0.0, 0.0, 0.0], [0.4, 0.7, 0.4], Some(1.0), None);
        let waste = m.connectors(basin).into_iter().find(|(c, _)| c.service == Some(Service::Waste)).unwrap().0.at;
        run(&mut m, Service::Waste, waste, waste + DVec3::Y * 3.0, ProfileDef::Circle { diameter: 0.05 });
        assert_eq!((m.flows().len(), m.pressure_routes(|_| Some(ROUGH), |_| None).len()), (1, 0));
    }
}
