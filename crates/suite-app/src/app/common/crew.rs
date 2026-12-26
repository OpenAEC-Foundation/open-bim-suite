//! The crew: the agents seen at work when a model, a drawing or a sheet is made over remote control.
//!
//! What an agent asks for is made at once, so it never waits. The screen then plays it: agents with
//! a name and a colour go to every grid line, element, dimension and view that was made and put it
//! in its place. What is made in one go is an [`Act`] at one [`Stage`] (the model, a view, a sheet);
//! acts are played one after another, and the window shows the stage of the one that is on.
//!
//! An act is planned whole before it starts ([`plan`]): who does which job from when to when. What
//! the screen shows is a function of the time in it alone, so it runs evenly in the window and a
//! film taken of it frame by frame is the same however slow the computer is.
use crate::app::App;
use crate::model::{ElementKey, GridLine};
use crate::units::UNIT_HIDDEN;
use glam::{Mat4, Vec3};
use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::{mouse, Color, Point, Rectangle, Size};
use openaec_ui::Language;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

/// How many agents there are when nothing says so, and at most.
pub const AGENTS: usize = 10;
pub const MOST: usize = 24;
/// How long an element takes to land, and how long the screen rests after an act (seconds).
const LANDING: f32 = 0.55;
const REST: f32 = 0.9;
/// From how high an element comes down (metres).
const DROP: f32 = 3.0;
/// The height of a band of elements that is built before the one over it (metres).
const BAND: f32 = 2.5;
/// How long one job takes at most, and an act that nobody gave a time (seconds).
const JOB: f32 = 1.4;
const ACT: (f32, f32) = (1.5, 12.0);

const NAMES: [&str; 12] = ["Ada", "Bram", "Cas", "Dex", "Eva", "Finn", "Guus", "Iris", "Jip", "Kiki", "Lars", "Mila"];
const COLORS: [[u8; 3]; 12] = [
    [217, 119, 6], [37, 99, 235], [22, 163, 74], [219, 39, 119], [124, 58, 237], [8, 145, 178], [220, 38, 38], [101, 163, 13], [79, 70, 229], [192, 38, 211], [13, 148, 136], [161, 98, 7],
];

#[derive(Debug, Clone)]
pub enum CrewMessage {
    /// Show the work of agents, or not.
    Toggle,
    /// The crew builds the whole project once more.
    Play,
    FilmDialog,
    FilmPicked(Option<std::path::PathBuf>),
    Shot(iced::window::Screenshot),
}

/// What there was before a command.
pub struct Before {
    pub elements: std::collections::HashSet<u64>,
    pub grids: std::collections::HashSet<String>,
    pub dimensions: HashMap<String, usize>,
    pub placed: HashMap<String, usize>,
}

/// Where an act is played.
#[derive(Debug, Clone, PartialEq)]
pub enum Stage {
    Model,
    /// A floor plan or a section, by its path.
    View(Arc<str>),
    Sheet(Arc<str>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    Element(ElementKey),
    Grid(usize),
    /// Dimension `i` of the view of the stage, its points in the drawing.
    Dimension(usize, Vec<[f64; 2]>),
    /// View `i` of the sheet of the stage, with its size on paper.
    Placed(usize, [f32; 2]),
}

/// One thing to make: the agent goes to `from` and is at `to` when it is done.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub what: What,
    /// World coordinates of the model; on a sheet metres of paper.
    pub from: Vec3,
    pub to: Vec3,
    /// The box about an element.
    pub half: Vec3,
    /// What the agent is at, beside its name.
    pub doing: Arc<str>,
    /// The agent that has to do it, by its index; else any.
    pub agent: Option<usize>,
}

/// When a job is done and by whom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slot {
    pub agent: usize,
    pub from: f32,
    pub to: f32,
}

#[derive(Debug, Clone)]
pub struct Act {
    pub stage: Stage,
    /// The stage is framed whole as the act starts.
    pub fit: bool,
    /// Where each agent was when the act before it ended on the same stage.
    start: Vec<Option<Vec3>>,
    pub jobs: Vec<Job>,
    slots: Vec<Slot>,
    /// The jobs of every agent, in time.
    lanes: Vec<Vec<usize>>,
    pub seconds: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Agent {
    pub name: String,
    pub color: [u8; 3],
}

/// The agents and what they still have to show.
pub struct Crew {
    /// What is made over remote control is played.
    pub on: bool,
    pub agents: Vec<Agent>,
    /// How long an act takes (seconds); without it as long as its work asks for.
    pub seconds: Option<f32>,
    /// How fast the camera goes round the model meanwhile (degrees a second).
    pub orbit: f32,
    acts: VecDeque<Act>,
    /// The time in the first act, and when it was last moved on.
    time: f32,
    last: Option<web_time::Instant>,
    /// The first act is on its stage.
    set: bool,
    /// What the window showed before the crew took it elsewhere.
    pub home: Option<Stage>,
    /// The pictures asked for that wait until the crew is done.
    pub waiting: Vec<crate::app::kinds::remote::base::RemoteCall>,
    /// What there was before the commands whose work is not shown yet.
    pub before: Option<Before>,
    #[cfg(not(target_arch = "wasm32"))]
    pub film: Option<super::crew_film::Film>,
    /// The last film taken, and what came of it.
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(clippy::type_complexity)]
    pub filmed: Option<(std::path::PathBuf, Arc<std::sync::Mutex<Option<Result<String, String>>>>)>,
    /// The crew has shown a stage since it last had nothing to do.
    moved: bool,
    /// The units as the app has them, before the crew hides and lifts what is not there yet.
    pub(crate) plain: Option<(Arc<Vec<[f32; 4]>>, Arc<Vec<[f32; 4]>>)>,
}

impl Default for Crew {
    fn default() -> Self {
        let mut crew = Crew {
            on: true,
            agents: Vec::new(),
            seconds: None,
            orbit: 0.0,
            acts: VecDeque::new(),
            time: 0.0,
            last: None,
            set: false,
            home: None,
            waiting: Vec::new(),
            before: None,
            #[cfg(not(target_arch = "wasm32"))]
            film: None,
            #[cfg(not(target_arch = "wasm32"))]
            filmed: None,
            moved: false,
            plain: None,
        };
        crew.staff(AGENTS);
        crew
    }
}

impl Crew {
    /// `n` agents; those there are keep their names.
    pub fn staff(&mut self, n: usize) {
        self.agents.truncate(n.clamp(1, MOST));
        while self.agents.len() < n.clamp(1, MOST) {
            let k = self.agents.len();
            let name = NAMES[k % NAMES.len()];
            self.agents.push(Agent { name: if k < NAMES.len() { name.to_string() } else { format!("{name} {}", k / NAMES.len() + 1) }, color: COLORS[k % COLORS.len()] });
        }
    }

    /// The agent called `name`: one that is there, else the next to be renamed, from the last.
    pub fn named(&mut self, name: &str) -> usize {
        let name = name.trim();
        if let Some(k) = self.agents.iter().position(|a| a.name.eq_ignore_ascii_case(name)) {
            return k;
        }
        let own = self.agents.iter().position(|a| NAMES.contains(&a.name.as_str()));
        let k = own.unwrap_or_else(|| {
            self.staff(self.agents.len() + 1);
            self.agents.len() - 1
        });
        self.agents[k].name = name.chars().take(24).collect();
        k
    }

    pub fn busy(&self) -> bool {
        !self.acts.is_empty()
    }

    /// A film of the view alone is being taken: the view shows the model and the agents, not its
    /// own buttons and hints.
    pub fn films_view(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return self.film.as_ref().is_some_and(|f| !f.window);
        #[cfg(target_arch = "wasm32")]
        false
    }

    /// Whether a frame has to come: work to show, or a film to end.
    pub fn runs(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.film.is_some() {
            return true;
        }
        self.busy()
    }

    /// The act that is first is on its stage.
    pub fn playing(&self) -> bool {
        self.set && self.busy()
    }

    /// The stage that shows is one the crew went to.
    pub fn own(&self) -> bool {
        self.moved
    }

    /// The model is on, with parts still to come.
    pub fn builds(&self) -> bool {
        self.acts.iter().any(|a| a.stage == Stage::Model)
    }

    /// How long the crew still has work (seconds).
    pub fn left(&self) -> f32 {
        (self.acts.iter().map(|a| a.seconds + LANDING + REST).sum::<f32>() - self.time).max(0.0)
    }

    /// The first act and the time in it.
    pub fn act(&self) -> Option<(&Act, f32)> {
        self.acts.front().map(|a| (a, self.time))
    }

    /// The stage the window has to show before the act that is first can start.
    pub fn stage_to_set(&self) -> Option<Stage> {
        self.acts.front().filter(|_| !self.set).map(|a| a.stage.clone())
    }

    /// The stage is there: the act starts.
    pub fn start(&mut self) {
        self.set = true;
        self.moved = true;
        self.time = 0.0;
    }

    /// Work on `stage`. It joins the last act there when that one has not started, so an agent
    /// that asks for a thing at a time gets no show per thing.
    pub fn add(&mut self, stage: Stage, mut jobs: Vec<Job>, mut fit: bool) {
        if jobs.is_empty() {
            return;
        }
        let started = usize::from(self.set);
        if self.acts.len() > started && self.acts.back().is_some_and(|a| a.stage == stage) {
            if let Some(last) = self.acts.pop_back() {
                fit |= last.fit;
                jobs.splice(0..0, last.jobs);
            }
        }
        let seconds = self.seconds.unwrap_or_else(|| (jobs.len() as f32 * JOB / self.agents.len() as f32).clamp(ACT.0, ACT.1));
        let mut act = Act::new(stage, jobs, self.agents.len(), seconds);
        act.fit = fit;
        self.acts.push_back(act);
    }

    /// Everything is there at once.
    pub fn finish(&mut self) {
        self.acts.clear();
        self.set = false;
        self.moved = false;
        self.time = 0.0;
        self.last = None;
    }

    /// The seconds since the last frame of the window (a long wait counts as a short one).
    pub fn since_last(&mut self) -> f32 {
        let now = web_time::Instant::now();
        let dt = self.last.map_or(0.0, |l| now.duration_since(l).as_secs_f32().min(0.1));
        self.last = Some(now);
        dt
    }

    /// Moves the act on; whether what is shown changed by it. It hurries when a picture waits for
    /// it (not while it is filmed).
    pub fn advance(&mut self, dt: f32) -> bool {
        if !self.set || self.acts.is_empty() {
            return false;
        }
        let hurry = if self.waiting.is_empty() { 1.0 } else { 6.0 };
        self.time += dt * hurry;
        let on = self.acts.get(1).is_some_and(|next| next.stage == self.acts[0].stage);
        let rest = if on { 0.0 } else { REST };
        if self.time > self.acts[0].seconds + LANDING + rest {
            if let (Some(done), Some(next)) = (self.acts.pop_front(), self.acts.front_mut().filter(|_| on)) {
                next.start = (0..self.agents.len()).map(|k| done.agent_at(k, f32::INFINITY).map(|(p, _)| p)).collect();
            }
            self.time = 0.0;
            self.set = false;
        }
        if self.acts.is_empty() {
            self.moved = false;
            self.last = None;
        }
        true
    }

    /// How far each grid line, dimension or placed view that is not there yet is (0 to 1).
    fn shown(&self, find: impl Fn(&Stage, &What) -> bool) -> f32 {
        for (k, act) in self.acts.iter().enumerate() {
            if let Some(i) = act.jobs.iter().position(|j| find(&act.stage, &j.what)) {
                return if k > 0 || !self.set { 0.0 } else { act.progress(i, self.time) };
            }
        }
        1.0
    }

    pub fn grid_shown(&self, i: usize) -> f32 {
        if self.acts.is_empty() { 1.0 } else { self.shown(|_, w| *w == What::Grid(i)) }
    }

    pub fn dimension_shown(&self, view: &str, i: usize) -> bool {
        self.acts.is_empty() || self.shown(|s, w| matches!((s, w), (Stage::View(v), What::Dimension(k, _)) if &**v == view && *k == i)) >= 1.0
    }

    pub fn placed_shown(&self, sheet: &str, i: usize) -> bool {
        self.acts.is_empty() || self.shown(|s, w| matches!((s, w), (Stage::Sheet(p), What::Placed(k, _)) if &**p == sheet && *k == i)) >= 1.0
    }
}

impl Act {
    pub fn new(stage: Stage, mut jobs: Vec<Job>, agents: usize, seconds: f32) -> Act {
        if stage == Stage::Model {
            in_building_order(&mut jobs);
        }
        let slots = plan(&jobs, agents, seconds);
        let mut lanes = vec![Vec::new(); agents.max(1)];
        for (i, s) in slots.iter().enumerate() {
            lanes[s.agent].push(i);
        }
        for lane in &mut lanes {
            lane.sort_by(|a, b| slots[*a].from.total_cmp(&slots[*b].from));
        }
        Act { stage, fit: false, start: Vec::new(), jobs, slots, lanes, seconds }
    }

    /// How far job `i` is at `time`: an element while it lands, a line while it is drawn.
    pub fn progress(&self, i: usize, time: f32) -> f32 {
        let s = self.slots[i];
        let end = if matches!(self.jobs[i].what, What::Element(_)) { s.from + LANDING } else { s.to };
        ((time - s.from) / (end - s.from).max(1e-3)).clamp(0.0, 1.0)
    }

    /// Where agent `k` is at `time` and what it is at (`None`: it has nothing to do in this act).
    pub fn agent_at(&self, k: usize, time: f32) -> Option<(Vec3, Option<usize>)> {
        let lane = self.lanes.get(k).filter(|l| !l.is_empty())?;
        let at = lane.partition_point(|&i| self.slots[i].from <= time);
        let ease = |t: f32| {
            let t = t.clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        if at == 0 {
            let first = self.jobs[lane[0]].from;
            let start = self.start.get(k).copied().flatten().unwrap_or(first);
            return Some((start.lerp(first, ease(time / self.slots[lane[0]].from.max(1e-3))), None));
        }
        let (i, s) = (lane[at - 1], self.slots[lane[at - 1]]);
        let job = &self.jobs[i];
        if time < s.to {
            return Some((job.from.lerp(job.to, ease((time - s.from) / (s.to - s.from).max(1e-3))), Some(i)));
        }
        Some(match lane.get(at) {
            Some(&next) => {
                let until = self.slots[next].from;
                (job.to.lerp(self.jobs[next].from, ease((time - s.to) / (until - s.to).max(1e-3))), Some(next))
            }
            None => (job.to, None),
        })
    }
}

/// From the ground up, in bands; within a band the grid lines, then what carries before what is
/// carried and what closes it, each kind from one end of the building to the other.
fn in_building_order(jobs: &mut [Job]) {
    let ground = jobs.iter().map(|j| j.to.z - j.half.z).fold(f32::INFINITY, f32::min);
    let order = |j: &Job| {
        let grid = matches!(j.what, What::Grid(_));
        // (the top counts for a floor: it lies on the walls of its storey)
        let band = if grid { -1 } else { ((j.to.z - j.half.z - ground) / BAND).round() as i32 };
        (band, trade(&j.doing), j.doing.clone(), j.to.x + 0.35 * j.to.y)
    };
    jobs.sort_by(|a, b| {
        let (a, b) = (order(a), order(b));
        a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then_with(|| a.2.cmp(&b.2)).then(a.3.total_cmp(&b.3))
    });
}

/// The order of the trades within a band, by the class of an element (as it is named here: see
/// [`word`]).
fn trade(doing: &str) -> usize {
    const ORDER: [&[&str]; 7] = [
        &["Paal", "Pile"],
        &["Fundering", "Footing"],
        &["Kolom", "Column"],
        &["Balk", "Beam"],
        &["Vloer", "Floor"],
        &["Wand", "Wall", "Gevel", "Curtain wall"],
        &["Trap", "Stair", "Dak", "Roof"],
    ];
    ORDER.iter().position(|names| names.contains(&doing)).unwrap_or(ORDER.len())
}

/// What an agent placing an element of `class` is said to be at.
pub fn word(class: &str, l: Language) -> &'static str {
    match class.trim_end_matches("StandardCase") {
        "IfcWall" => l.text("Wand", "Wall"),
        "IfcSlab" => l.text("Vloer", "Floor"),
        "IfcRoof" => l.text("Dak", "Roof"),
        "IfcColumn" => l.text("Kolom", "Column"),
        "IfcBeam" | "IfcMember" => l.text("Balk", "Beam"),
        "IfcPile" => l.text("Paal", "Pile"),
        "IfcFooting" => l.text("Fundering", "Footing"),
        "IfcCurtainWall" => l.text("Gevel", "Curtain wall"),
        "IfcWindow" => l.text("Raam", "Window"),
        "IfcDoor" => l.text("Deur", "Door"),
        "IfcStair" | "IfcStairFlight" | "IfcRamp" | "IfcRampFlight" => l.text("Trap", "Stair"),
        "IfcReinforcingBar" | "IfcReinforcingMesh" => l.text("Wapening", "Reinforcement"),
        "IfcDuctSegment" | "IfcPipeSegment" | "IfcCableCarrierSegment" => l.text("Installatie", "Services"),
        _ => l.text("Onderdeel", "Part"),
    }
}

/// Divides `jobs`, in their order, over `agents` so that all are done in `seconds`. The jobs go out
/// in runs of neighbours: the agent that is free first takes the next run, the nearest of those
/// that are free together. A job with an agent of its own waits for that one.
pub fn plan(jobs: &[Job], agents: usize, seconds: f32) -> Vec<Slot> {
    let agents = agents.max(1);
    let run = (jobs.len() / (agents * 5)).clamp(1, 12);
    let mut free = vec![0.0f32; agents];
    let mut place: Vec<Option<Vec3>> = vec![None; agents];
    let mut slots = Vec::with_capacity(jobs.len());
    let mut i = 0;
    while i < jobs.len() {
        let mut end = i + 1;
        while end < jobs.len() && end - i < run && jobs[end].agent == jobs[i].agent && jobs[end].doing == jobs[i].doing {
            end += 1;
        }
        let k = jobs[i].agent.filter(|k| *k < agents).unwrap_or_else(|| {
            let first = free.iter().copied().fold(f32::INFINITY, f32::min);
            let far = |k: usize| place[k].map_or(0.0, |p| p.distance_squared(jobs[i].from));
            (0..agents).filter(|&k| free[k] <= first + 0.5).min_by(|&a, &b| far(a).total_cmp(&far(b)).then(a.cmp(&b))).unwrap_or(0)
        });
        for job in &jobs[i..end] {
            // (one part of the time on the way, the rest at work)
            let from = free[k] + if place[k].is_some() { 0.35 } else { 0.05 + 0.6 * k as f32 / agents as f32 };
            slots.push(Slot { agent: k, from, to: from + 1.0 });
            free[k] = from + 1.0;
            place[k] = Some(job.to);
        }
        i = end;
    }
    let total = free.iter().copied().fold(1e-3, f32::max);
    for s in &mut slots {
        s.from *= seconds / total;
        s.to *= seconds / total;
    }
    slots
}

/// The units as they are drawn in `act` at `time`: what is still to come is hidden, what lands
/// comes down in the colour of its agent. `later` acts are hidden whole.
fn dress(units: &mut [[f32; 4]], looks: &mut Vec<[f32; 4]>, act: &Act, time: Option<f32>, agents: &[Agent], unit_of: &dyn Fn(ElementKey) -> Option<usize>) {
    for (i, job) in act.jobs.iter().enumerate() {
        let What::Element(key) = job.what else { continue };
        let p = time.map_or(0.0, |t| act.progress(i, t));
        if p >= 1.0 {
            continue;
        }
        let Some(u) = unit_of(key).filter(|u| *u > 0 && *u < units.len()) else { continue };
        if p <= 0.0 {
            units[u][3] = ((units[u][3] as u8) | UNIT_HIDDEN) as f32;
            continue;
        }
        let left = (1.0 - p).powi(3);
        units[u][2] += DROP * left;
        if looks.len() < units.len() {
            looks.resize(units.len(), [0.0; 4]);
        }
        let [r, g, b] = agents[act.slots[i].agent % agents.len()].color;
        let ink = ((u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)) + 1) as f32;
        looks[u] = [ink, ink, 0.6 * left, 0.0];
    }
}

impl App {
    /// Puts what the crew still has to place out of sight, in what the renderer gets per unit.
    /// `fresh`: the units were just made anew.
    pub fn crew_units(&mut self, fresh: bool) {
        if !self.crew.busy() {
            if let Some((units, looks)) = self.crew.plain.take().filter(|_| !fresh) {
                (self.units, self.unit_looks) = (units, looks);
            }
            return;
        }
        if fresh || self.crew.plain.is_none() {
            self.crew.plain = Some((self.units.clone(), self.unit_looks.clone()));
        }
        let (Some((plain, plain_looks)), Some(index), Some(model)) = (&self.crew.plain, &self.explode_index, &self.model) else { return };
        let (mut units, mut looks) = (plain.to_vec(), plain_looks.to_vec());
        let unit_of = |key: ElementKey| index.element_unit(model.element_with_key(key)?);
        for (k, act) in self.crew.acts.iter().enumerate().filter(|(_, a)| a.stage == Stage::Model) {
            dress(&mut units, &mut looks, act, Some(self.crew.time).filter(|_| k == 0 && self.crew.set), &self.crew.agents, &unit_of);
        }
        self.units = Arc::new(units);
        if !looks.is_empty() || !self.unit_looks.is_empty() {
            self.unit_looks = Arc::new(looks);
        }
    }

    /// The elements `keys` of the model shown and those of its grid lines that `grid` takes, as jobs.
    pub fn crew_model_jobs(&self, keys: impl IntoIterator<Item = ElementKey>, grid: impl Fn(&GridLine) -> bool, agent: Option<usize>, l: Language) -> Vec<Job> {
        let (Some(model), Some(index)) = (&self.model, &self.explode_index) else { return Vec::new() };
        let matrix = self.model_matrix();
        let class: HashMap<u64, &str> = model.layers.iter().flat_map(|layer| layer.elements.iter().map(|e| (e.0, layer.name.as_str()))).collect();
        let mut jobs: Vec<Job> = model.project.grids.iter().enumerate().filter(|(_, g)| grid(g)).map(|(i, g)| self.grid_job(i, g, matrix, agent, l)).collect();
        for key in keys {
            let Some((id, unit)) = model.element_with_key(key).and_then(|id| Some((id, index.element_unit(id)?))) else { continue };
            let Some(b) = index.unit_bounds(unit as u32).filter(|b| b.is_valid()) else { continue };
            let b = crate::model::transform_bounds(&b, &matrix);
            let (lo, hi) = (Vec3::from(b.min), Vec3::from(b.max));
            let (middle, half) = ((lo + hi) / 2.0, (hi - lo) / 2.0);
            let doing = Arc::from(word(class.get(&id).copied().unwrap_or_default(), l));
            jobs.push(Job { what: What::Element(key), from: middle, to: middle, half, doing, agent });
        }
        jobs
    }

    fn grid_job(&self, i: usize, g: &GridLine, matrix: Mat4, agent: Option<usize>, l: Language) -> Job {
        let (from, to) = (matrix.transform_point3(g.a.into()), matrix.transform_point3(g.b.into()));
        Job { what: What::Grid(i), from, to, half: Vec3::ZERO, doing: Arc::from(format!("{} {}", l.text("Stramien", "Grid"), g.name)), agent }
    }

    /// The dimensions of view `path` from the `first` on, as jobs: they are drawn from their first
    /// point to their last.
    pub fn crew_dimension_jobs(&self, path: &str, first: usize, agent: Option<usize>, l: Language) -> Vec<Job> {
        let (Some(frame), Some((dimensions, _))) = (self.drawing_frame(path), self.document.view_marks(path)) else { return Vec::new() };
        dimensions
            .iter()
            .enumerate()
            .skip(first)
            .map(|(i, d)| {
                let points: Vec<[f64; 2]> = d.references().map(|(q, _)| q).collect();
                let (from, to) = (frame.world(d.from), frame.world(d.to));
                Job { what: What::Dimension(i, points), from, to, half: Vec3::ZERO, doing: Arc::from(l.text("Maatlijn", "Dimension")), agent }
            })
            .collect()
    }

    /// The views of sheet `path` from the `first` on, as jobs: they are brought in from the side.
    pub fn crew_sheet_jobs(&self, path: &str, first: usize, agent: Option<usize>, l: Language) -> Vec<Job> {
        let Some(sheet) = self.document.sheet(path) else { return Vec::new() };
        sheet
            .views
            .iter()
            .enumerate()
            .skip(first)
            .map(|(i, v)| {
                let extent = self.cuts.get(&v.plan).and_then(|c| c.extent).map_or([0.12, 0.09], |(lo, hi)| [0, 1].map(|k| (hi[k] - lo[k]) / v.scale as f32));
                let to = Vec3::new(v.at[0] as f32, v.at[1] as f32, 0.0);
                let from = Vec3::new(if v.at[0] < sheet.paper[0] / 2.0 { -0.05 } else { sheet.paper[0] as f32 + 0.05 }, to.y, 0.0);
                let doing = self.document.view_name(&v.plan).unwrap_or(l.text("Aanzicht", "View")).to_string();
                Job { what: What::Placed(i, extent), from, to, half: Vec3::ZERO, doing: Arc::from(doing), agent }
            })
            .collect()
    }

    /// The agents over what is shown, while an act is on.
    pub fn crew_overlay(&self) -> Option<CrewOverlay> {
        let (act, time) = self.crew.act().filter(|_| self.crew.set)?;
        let here = match &act.stage {
            Stage::Model => self.shown_view().is_none() && self.active_doc_sheet.is_none(),
            Stage::View(v) => self.shown_view() == Some(&**v),
            Stage::Sheet(s) => self.active_doc_sheet.as_deref() == Some(&**s),
        };
        if !here {
            return None;
        }
        let onto = match &act.stage {
            Stage::Sheet(s) => Onto::Paper { paper: self.document.sheet(s)?.paper, zoom: self.sheet_zoom, pan: self.sheet_pan },
            _ => Onto::World(self.camera.view_proj(self.aspect())),
        };
        let frame = match &act.stage {
            Stage::View(v) => self.drawing_frame(v),
            _ => None,
        };
        let mut shapes = Vec::new();
        for (i, (job, slot)) in act.jobs.iter().zip(&act.slots).enumerate() {
            let p = act.progress(i, time);
            if p <= 0.0 || p >= 1.0 {
                continue;
            }
            let color = tint(self.crew.agents[slot.agent].color);
            match &job.what {
                What::Element(_) => shapes.push(Shape::Box { middle: job.to + Vec3::Z * DROP * (1.0 - p).powi(3), half: job.half, color, fade: 1.0 - p }),
                What::Grid(_) => shapes.push(Shape::Line { points: vec![job.from, job.from.lerp(job.to, p)], ticks: false, color }),
                What::Dimension(_, points) => {
                    let Some(frame) = &frame else { continue };
                    shapes.push(Shape::Line { points: along(&points.iter().map(|q| frame.world(*q)).collect::<Vec<_>>(), p), ticks: true, color });
                }
                What::Placed(_, size) => {
                    let e = p * p * (3.0 - 2.0 * p);
                    shapes.push(Shape::Frame { middle: job.from.lerp(job.to, e), size: *size, color });
                }
            }
        }
        let agents = self.crew.agents.iter().enumerate().filter_map(|(k, a)| {
            let (at, job) = act.agent_at(k, time)?;
            Some((at, a.name.clone(), job.map(|i| act.jobs[i].doing.clone()), tint(a.color)))
        });
        // they fade out in the rest after the act
        let last = self.crew.acts.get(1).is_none_or(|next| next.stage != act.stage);
        let ink = if last { ((act.seconds + LANDING + REST - time) / REST).clamp(0.0, 1.0) } else { 1.0 };
        Some(CrewOverlay { onto, shapes, agents: agents.collect(), ink, shields: act.stage != Stage::Model })
    }
}

fn tint([r, g, b]: [u8; 3]) -> Color {
    Color::from_rgb8(r, g, b)
}

/// The first part `p` (0 to 1) of the line through `points`.
fn along(points: &[Vec3], p: f32) -> Vec<Vec3> {
    let whole: f32 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut left = whole * p;
    let mut out: Vec<Vec3> = points.first().copied().into_iter().collect();
    for w in points.windows(2) {
        let run = w[0].distance(w[1]);
        if left <= run {
            out.push(w[0].lerp(w[1], left / run.max(1e-6)));
            break;
        }
        left -= run;
        out.push(w[1]);
    }
    out
}

/// How places become pixels.
#[derive(Debug, Clone, Copy)]
enum Onto {
    World(Mat4),
    Paper { paper: [f64; 2], zoom: f64, pan: [f64; 2] },
}

impl Onto {
    fn point(&self, p: Vec3, size: Size) -> Option<Point> {
        match *self {
            Onto::World(view_proj) => crate::measure::hover::Screen { view_proj, size: (size.width, size.height) }.project(p).map(|q| Point::new(q.x, q.y)),
            Onto::Paper { paper, zoom, pan } => Some(crate::app::drawings::paper::Fit::of(paper, size).navigated(size, zoom, pan).point([p.x.into(), p.y.into()])),
        }
    }
}

enum Shape {
    Box { middle: Vec3, half: Vec3, color: Color, fade: f32 },
    Line { points: Vec<Vec3>, ticks: bool, color: Color },
    Frame { middle: Vec3, size: [f32; 2], color: Color },
}

/// The agents and what they are at, over the view.
pub struct CrewOverlay {
    onto: Onto,
    shapes: Vec<Shape>,
    agents: Vec<(Vec3, String, Option<Arc<str>>, Color)>,
    ink: f32,
    /// Takes the clicks: a view or a sheet that is being made.
    shields: bool,
}

impl<M> canvas::Program<M> for CrewOverlay {
    type State = ();

    /// A drawing is not marked while part of it is still to come.
    fn update(&self, _: &mut (), event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<M>> {
        (self.shields && matches!(event, iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))) && cursor.is_over(bounds)).then(canvas::Action::capture)
    }

    fn draw(&self, _: &(), renderer: &iced::Renderer, _: &iced::Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let size = bounds.size();
        let mut frame = Frame::new(renderer, size);
        let px = |p: Vec3| self.onto.point(p, size);
        let line = |frame: &mut Frame, points: &[Vec3], color: Color, width: f32| {
            let Some(points) = points.iter().map(|p| px(*p)).collect::<Option<Vec<_>>>() else { return };
            let path = Path::new(|b| {
                for (k, p) in points.iter().enumerate() {
                    if k == 0 { b.move_to(*p) } else { b.line_to(*p) }
                }
            });
            frame.stroke(&path, Stroke::default().with_color(color).with_width(width));
        };
        for shape in &self.shapes {
            match shape {
                Shape::Box { middle, half, color, fade } => {
                    let at = |x: f32, y: f32, z: f32| *middle + *half * Vec3::new(x, y, z);
                    let color = Color { a: 0.9 * fade, ..*color };
                    for z in [-1.0, 1.0] {
                        line(&mut frame, &[at(-1.0, -1.0, z), at(1.0, -1.0, z), at(1.0, 1.0, z), at(-1.0, 1.0, z), at(-1.0, -1.0, z)], color, 1.5);
                    }
                    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                        line(&mut frame, &[at(x, y, -1.0), at(x, y, 1.0)], color, 1.5);
                    }
                }
                Shape::Line { points, ticks, color } => {
                    line(&mut frame, points, *color, 2.0);
                    if *ticks {
                        for p in points.iter().filter_map(|p| px(*p)) {
                            frame.fill(&Path::circle(p, 3.0), *color);
                        }
                    }
                }
                Shape::Frame { middle, size: [w, h], color } => {
                    let half = Vec3::new(w / 2.0, h / 2.0, 0.0);
                    if let (Some(a), Some(b)) = (px(*middle - half), px(*middle + half)) {
                        let (corner, area) = (Point::new(a.x.min(b.x), a.y.min(b.y)), Size::new((b.x - a.x).abs(), (b.y - a.y).abs()));
                        frame.fill_rectangle(corner, area, Color { a: 0.12, ..*color });
                        frame.stroke(&Path::rectangle(corner, area), Stroke::default().with_color(*color).with_width(2.0));
                    }
                }
            }
        }
        for (at, name, doing, color) in &self.agents {
            let Some(p) = px(*at).filter(|p| p.x.is_finite() && p.y.is_finite()) else { continue };
            // one that works out of sight waits at the edge
            let p = Point::new(p.x.clamp(4.0, (size.width - 20.0).max(4.0)), p.y.clamp(4.0, (size.height - 30.0).max(4.0)));
            let color = Color { a: self.ink, ..*color };
            let white = Color { a: self.ink, ..Color::WHITE };
            let arrow = Path::new(|b| {
                for (k, (x, y)) in [(0.0, 0.0), (0.0, 19.0), (5.2, 14.4), (12.6, 14.0)].into_iter().enumerate() {
                    let q = Point::new(p.x + x, p.y + y);
                    if k == 0 { b.move_to(q) } else { b.line_to(q) }
                }
                b.close();
            });
            frame.fill(&arrow, color);
            frame.stroke(&arrow, Stroke::default().with_color(white).with_width(1.5));
            let label = doing.as_ref().map_or(name.clone(), |d| format!("{name} · {d}"));
            let wide = label.chars().count() as f32 * 6.6 + 14.0;
            let corner = Point::new((p.x + 13.0).min((size.width - wide - 4.0).max(0.0)), p.y + 17.0);
            frame.fill(&Path::rounded_rectangle(corner, Size::new(wide, 20.0), 6.0.into()), color);
            frame.fill_text(canvas::Text { content: label, position: Point::new(corner.x + 7.0, corner.y + 3.0), color: white, size: 12.0.into(), ..Default::default() });
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(k: u64, at: Vec3, doing: &str) -> Job {
        Job { what: What::Element(ElementKey { model: 0, source: k }), from: at, to: at, half: Vec3::splat(0.5), doing: Arc::from(doing), agent: None }
    }

    fn tower() -> Vec<Job> {
        (0..200u64).map(|k| element(k, Vec3::new((k % 20) as f32, 0.0, 0.5 + (k / 20) as f32 * 3.0), if k % 2 == 0 { "Wall" } else { "Column" })).collect()
    }

    #[test]
    fn every_job_is_done_in_time_and_no_agent_does_two_at_once() {
        let act = Act::new(Stage::Model, tower(), 10, 8.0);
        assert_eq!(act.slots.len(), 200);
        assert!(act.slots.iter().all(|s| s.from >= 0.0 && s.to <= 8.001 && s.from < s.to));
        assert!((act.slots.iter().map(|s| s.to).fold(0.0, f32::max) - 8.0).abs() < 0.01, "it fills the time asked for");
        for lane in &act.lanes {
            assert!(!lane.is_empty(), "every agent has work");
            assert!(lane.windows(2).all(|w| act.slots[w[0]].to <= act.slots[w[1]].from));
        }
        // from the ground up, columns before walls
        let start = |k: u64| act.slots[act.jobs.iter().position(|j| j.what == What::Element(ElementKey { model: 0, source: k })).unwrap()].from;
        assert!(start(1) < start(181) && start(0) > start(1));
    }

    #[test]
    fn a_job_with_an_agent_of_its_own_is_done_by_that_one() {
        let mut crew = Crew::default();
        let noor = crew.named("Noor");
        assert_eq!((crew.agents.len(), crew.named("noor")), (AGENTS, noor), "the same name is the same agent");
        let mut jobs = tower();
        for j in jobs.iter_mut().take(5) {
            j.agent = Some(noor);
        }
        let act = Act::new(Stage::Model, jobs, crew.agents.len(), 5.0);
        assert!(act.jobs.iter().zip(&act.slots).filter(|(j, _)| j.agent.is_some()).all(|(_, s)| s.agent == noor));
        // more names than agents: one comes along
        for k in 0..AGENTS {
            crew.named(&format!("Agent {k}"));
        }
        assert_eq!(crew.agents.len(), AGENTS + 1);
    }

    #[test]
    fn an_element_is_hidden_until_its_agent_lands_it_and_then_as_it_was() {
        let act = Act::new(Stage::Model, tower(), 4, 6.0);
        let agents = Crew::default().agents;
        let at = |time: Option<f32>| {
            let (mut units, mut looks) = (vec![[0.0f32; 4]; 201], Vec::new());
            dress(&mut units, &mut looks, &act, time, &agents, &|k| Some(k.source as usize + 1));
            units
        };
        let hidden = |u: &[[f32; 4]]| u.iter().filter(|u| u[3] as u8 & UNIT_HIDDEN != 0).count();
        assert_eq!(hidden(&at(None)), 200);
        let (early, late) = (at(Some(2.0)), at(Some(4.0)));
        assert!(hidden(&early) > hidden(&late) && hidden(&late) > 0);
        assert!(early.iter().any(|u| u[2] > 0.0 && u[3] == 0.0), "one is on its way down");
        assert_eq!(at(Some(6.0 + LANDING)), vec![[0.0f32; 4]; 201]);
    }

    #[test]
    fn acts_are_played_one_after_another_and_leave_nothing_behind() {
        let mut crew = Crew { seconds: Some(2.0), ..Crew::default() };
        crew.add(Stage::Model, tower(), false);
        let line = Job { what: What::Dimension(3, vec![[0.0, 0.0], [5.0, 0.0]]), to: Vec3::X * 5.0, ..element(0, Vec3::ZERO, "Dimension") };
        crew.add(Stage::View("plan".into()), vec![line], false);
        assert_eq!(crew.stage_to_set(), Some(Stage::Model));
        assert!(!crew.dimension_shown("plan", 3) && crew.dimension_shown("plan", 2) && crew.dimension_shown("other", 3));
        crew.start();
        let mut stages = vec![Stage::Model];
        for _ in 0..500 {
            crew.advance(1.0 / 60.0);
            if let Some(stage) = crew.stage_to_set() {
                stages.push(stage);
                crew.start();
            }
        }
        assert_eq!(stages, [Stage::Model, Stage::View("plan".into())]);
        assert!(!crew.busy() && crew.dimension_shown("plan", 3));
    }

    #[test]
    fn small_orders_after_one_another_become_one_act_and_a_picture_makes_it_hurry() {
        let mut crew = Crew::default();
        crew.add(Stage::Model, vec![element(1, Vec3::ZERO, "Wall")], true);
        crew.start();
        for k in 2..60 {
            crew.add(Stage::Model, vec![element(k, Vec3::X * k as f32, "Wall")], false);
        }
        assert_eq!(crew.acts.len(), 2, "one is on, the rest waits as one");
        assert_eq!(crew.acts[1].jobs.len(), 58);
        assert!(crew.left() < 16.0);
        let frames = |crew: &mut Crew| {
            let mut n = 0;
            while crew.busy() {
                if crew.stage_to_set().is_some() {
                    crew.start();
                }
                crew.advance(1.0 / 60.0);
                n += 1;
            }
            n
        };
        let slow = frames(&mut crew);
        crew.add(Stage::Model, tower(), false);
        crew.waiting.push(crate::app::kinds::remote::base::RemoteCall::new("screenshot", serde_json::Value::Null).0);
        assert!(frames(&mut crew) < 200 && slow > 300);
    }

    #[test]
    fn a_line_grows_through_its_points() {
        let points = [Vec3::ZERO, Vec3::X * 2.0, Vec3::X * 6.0];
        assert_eq!(along(&points, 0.5), [Vec3::ZERO, Vec3::X * 2.0, Vec3::X * 3.0]);
        assert_eq!(along(&points, 1.0), points);
    }
}
