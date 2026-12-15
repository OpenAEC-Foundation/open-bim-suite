//! Structural objects in the viewport: picking nodes and members on screen, their selection
//! (drawn again on top, as the mesh highlight) and the hover highlight.
//!
//! The selection holds element ids (a load or line support may be selected; its member or node is
//! what lights up, see `StructuralItem::unit_key`). Meshes are selected through the flags of their
//! units (`App::sel`); structural instances keep a selection of their own beside the mesh
//! selection (`App::sel`), drawn from instance ranges ([`Marks`]) that the renderer gathers into
//! instances of their own. A plain click replaces both; Ctrl-click adds or removes a node or
//! member ([`App::click_structural`]). Nodes and members are units of the exploded view, so box
//! select, hide, isolate and undo reach them through the units texture: a hidden unit is neither
//! drawn nor picked, and a unit selected that way is drawn in the selection colour. That selection
//! (in `App::sel`) and the structural one are not yet one list; the seam is
//! [`App::set_structural_selection`], which takes any number of ids.
//!
//! Hiding a model of a combined set (the models list), or hiding every layer, hides its structural
//! objects too: they are left out of the drawing by instance range and are not picked
//! ([`StructuralView::shown_items`]).
//!
//! The hover looks in a screen grid ([`HoverGrid`]) built off the UI thread once the camera has
//! rested ([`HOVER_REST`]); while the camera moves, or a measure tool or plane picking is on, there
//! is no structural hover. A click uses the grid too while it is fresh, else it scans every
//! instance. Both drop what lies behind a triangle under the cursor before a node is preferred
//! over a member.

use crate::app::{App, Message};
use crate::explode::ExplodeIndex;
use crate::structural::display::{Marks, StructuralDisplay};
use crate::structural::pick::{best, HoverGrid, Hit, Lod, Scene, View};
use crate::viewport::camera::Camera;
use glam::{Mat4, Vec2, Vec3};
use iced::Task;
use std::sync::Arc;
use web_time::{Duration, Instant};

/// The hover grid is built once the camera has rested this long; while it moves there is no
/// structural hover.
pub const HOVER_REST: Duration = Duration::from_millis(120);

/// What a hover grid is built from: the structural instances as drawn (the display, the units and
/// their state: offsets of the exploded view and hidden flags, the models shown), the camera, the
/// viewport and the up axis. It
/// holds the vectors themselves and compares them by pointer, so none can be freed and its address
/// reused for another while the key lives.
#[derive(Clone)]
pub struct HoverKey {
    pub model: u64,
    pub display: Arc<StructuralDisplay>,
    pub explode: Option<Arc<ExplodeIndex>>,
    pub offsets: Arc<Vec<[f32; 4]>>,
    pub shown: Option<Arc<Vec<bool>>>,
    pub camera: Camera,
    pub size: (f32, f32),
    pub model_matrix: Mat4,
}

impl PartialEq for HoverKey {
    fn eq(&self, other: &Self) -> bool {
        fn same<T>(a: &Option<Arc<T>>, b: &Option<Arc<T>>) -> bool {
            match (a, b) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
        }
        self.model == other.model
            && Arc::ptr_eq(&self.display, &other.display)
            && same(&self.explode, &other.explode)
            && Arc::ptr_eq(&self.offsets, &other.offsets)
            && same(&self.shown, &other.shown)
            && self.camera == other.camera
            && self.size == other.size
            && self.model_matrix == other.model_matrix
    }
}

impl std::fmt::Debug for HoverKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HoverKey").field("model", &self.model).field("size", &self.size).finish_non_exhaustive()
    }
}

impl HoverKey {
    /// The instances as drawn for this key.
    pub fn scene(&self) -> Scene<'_> {
        let (width, height) = self.size;
        let aspect = width / height.max(1.0);
        let view = View {
            view_proj: self.camera.view_proj(aspect),
            model: self.model_matrix,
            proj11: self.camera.projection(aspect).y_axis.y,
            size: Vec2::new(width, height),
        };
        Scene {
            display: &self.display,
            units: self.explode.as_deref().map_or(&[][..], ExplodeIndex::display_units),
            offsets: &self.offsets,
            view,
            lod: Lod::default(),
            shown_items: self.shown.as_deref().map(|v| &v[..]),
        }
    }
}

/// A hover grid built for its key (`Message::StructuralGrid`).
pub type BuiltGrid = Arc<(HoverKey, HoverGrid)>;

/// Builds the hover grid of `key` on a thread of its own.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn grid_task(key: HoverKey) -> Task<Message> {
    Task::perform(
        async move {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let grid = key.scene().grid();
                let _ = tx.send(Arc::new((key, grid)));
            });
            rx.await.ok()
        },
        Message::StructuralGrid,
    )
}

/// Builds the hover grid of `key` in the browser (no threads there): after the next frame, so the
/// frame that is due is not held up.
#[cfg(target_arch = "wasm32")]
pub(crate) fn grid_task(key: HoverKey) -> Task<Message> {
    Task::perform(
        async move {
            crate::ui::host_io::next_frame().await;
            let grid = key.scene().grid();
            Some(Arc::new((key, grid)))
        },
        Message::StructuralGrid,
    )
}

/// The structural selection and hover.
#[derive(Debug, Default)]
pub struct StructuralView {
    /// Selected element ids; the first one's properties show.
    pub selected: Vec<u64>,
    /// Its instance ranges, for the renderer.
    pub selected_marks: Arc<Marks>,
    /// The element under the cursor and its instance ranges.
    pub hovered: Option<u64>,
    pub hovered_marks: Arc<Marks>,
    /// Per display item, whether its source model is shown, and the instance ranges of those
    /// (`None`: every model is).
    pub shown_items: Option<Arc<Vec<bool>>>,
    pub shown_marks: Option<Arc<Marks>>,
    /// Every layer was hidden ("Hide all"): the structural objects of every model too.
    pub all_hidden: bool,
    pub grid: Option<BuiltGrid>,
    /// The key of the grid being built.
    pub building: Option<HoverKey>,
    /// Where the cursor was last reported (x, y, width, height), to look again when the grid
    /// arrives.
    pub cursor: Option<(f32, f32, f32, f32)>,
    /// The camera as last seen by `App::update`, and since when.
    pub camera_seen: Option<(Camera, Instant)>,
}

impl StructuralView {
    /// Forgets the selection, the hover, what is hidden and the grid (another model).
    pub fn reset(&mut self) {
        *self = Self { camera_seen: self.camera_seen, ..Self::default() };
    }

    /// The camera after an update: remembers when it last changed. True when it did change: the
    /// hover then no longer lies under the cursor.
    pub fn note_camera(&mut self, camera: Camera) -> bool {
        if self.camera_seen.is_some_and(|(c, _)| c == camera) {
            return false;
        }
        self.camera_seen = Some((camera, Instant::now()));
        self.grid = None;
        true
    }

    pub(crate) fn resting(&self) -> bool {
        self.camera_seen.is_none_or(|(_, since)| since.elapsed() >= HOVER_REST)
    }

    /// The grid, if it was built for `key`.
    pub fn grid_for(&self, key: &HoverKey) -> Option<&HoverGrid> {
        self.grid.as_deref().filter(|(k, _)| k == key).map(|(_, g)| g)
    }
}

impl App {
    /// What the structural instances are drawn from now, in a viewport of width × height
    /// (logical pixels).
    pub fn structural_key(&self, width: f32, height: f32) -> Option<HoverKey> {
        let model = self.model.as_ref()?;
        let display = model.structural_display.clone().filter(|d| !d.is_empty())?;
        Some(HoverKey {
            model: model.id,
            display,
            explode: self.explode_index.clone(),
            offsets: self.units.clone(),
            shown: self.structural.shown_items.clone(),
            camera: self.camera,
            size: (width, height),
            model_matrix: self.model_matrix(),
        })
    }

    /// Whether hit `h` is not behind `triangle` (the world point of the triangle under the same
    /// cursor): a triangle in front of it by more than 1 % of the view distance hides it.
    pub(crate) fn not_hidden_by(&self, triangle: Option<Vec3>) -> impl Fn(&Hit) -> bool {
        let seen = self.not_behind(triangle);
        move |h: &Hit| seen(h.world)
    }

    /// Whether a world point is not behind `triangle` (the world point of the triangle under the
    /// same cursor) by more than 1 % of the view distance.
    pub(crate) fn not_behind(&self, triangle: Option<Vec3>) -> impl Fn(Vec3) -> bool {
        let eye = self.camera.eye();
        let forward = (self.camera.target - eye).normalize_or_zero();
        let depth = move |w: Vec3| (w - eye).dot(forward);
        let margin = 0.01 * self.camera.distance;
        move |w: Vec3| triangle.is_none_or(|t| depth(t) >= depth(w) - margin)
    }

    /// The structural node or member under (x, y), leaving out what a triangle lies clearly in
    /// front of (`triangle` is the world point of the triangle the same click hits) before a node
    /// is preferred over a member. Looks in the hover grid when it is fresh, else at everything.
    pub fn pick_structural(&self, x: f32, y: f32, width: f32, height: f32, triangle: Option<Vec3>) -> Option<Hit> {
        let key = self.structural_key(width, height)?;
        let scene = key.scene();
        let shown = self.shown();
        let cursor = Vec2::new(x, y);
        let hits = match self.structural.grid_for(&key) {
            Some(grid) => grid.hits(&scene, cursor, &shown),
            None => scene.hits(cursor, &shown),
        };
        let visible = self.not_hidden_by(triangle);
        best(hits.into_iter().filter(|h| visible(h)))
    }

    /// Selects structural element ids (none: clears), the first one's properties shown. Leaves the
    /// mesh selection alone.
    pub fn set_structural_selection(&mut self, ids: Vec<u64>) {
        self.structural.selected_marks = Arc::new(self.structural_marks(&ids));
        self.structural.selected = ids;
    }

    /// A click on structural element `id`: without `add` it is the selection (the mesh selection
    /// cleared); with `add` (Ctrl) it is added, or removed when it was selected, and the rest of the
    /// selection stays.
    pub fn click_structural(&mut self, id: u64, add: bool) {
        if !add {
            self.click(None, false);
            return self.set_structural_selection(vec![id]);
        }
        let mut ids = self.structural.selected.clone();
        match ids.iter().position(|&s| s == id) {
            Some(k) => {
                ids.remove(k);
            }
            None => ids.push(id),
        }
        self.set_structural_selection(ids);
    }

    /// The instance ranges that draw `ids`: a node or member itself, the item a load or line
    /// support sits on.
    pub(crate) fn structural_marks(&self, ids: &[u64]) -> Marks {
        let Some(model) = &self.model else { return Marks::default() };
        let Some(display) = &model.structural_display else { return Marks::default() };
        let items = ids
            .iter()
            .filter_map(|&id| model.structural_item(id)?.unit_key())
            .filter_map(|unit| display.item(unit));
        display.marks(items)
    }

    /// Looks up the structural object under the cursor (viewport point (x, y) of width ×
    /// height) for the hover highlight, in a screen grid. Once the camera rests and no grid is
    /// there for it, starts building one (the task's message looks again).
    pub fn hover_structural(&mut self, x: f32, y: f32, width: f32, height: f32) -> Task<Message> {
        self.structural.cursor = Some((x, y, width, height));
        let Some(key) = self.structural_key(width, height) else {
            self.set_structural_hover(None);
            return Task::none();
        };
        let Some(grid) = self.structural.grid_for(&key) else {
            self.structural.grid = None;
            self.set_structural_hover(None);
            if !self.structural.resting() || self.structural.building.as_ref() == Some(&key) {
                return Task::none();
            }
            self.structural.building = Some(key.clone());
            return grid_task(key);
        };
        let hits = grid.hits(&key.scene(), Vec2::new(x, y), &self.shown());
        // what a triangle hides is not hovered (the exploded view has no triangle index: there
        // the ray would test every triangle on each mouse move, so it is left out)
        let triangle = if hits.is_empty() || self.explode_on { None } else { self.triangle_under(x, y, width, height) };
        let visible = self.not_hidden_by(triangle);
        let hit = best(hits.into_iter().filter(|h| visible(h)));
        self.set_structural_hover(hit.map(|h| h.element));
        Task::none()
    }

    /// A hover grid arrived: kept if it is still the one wanted, and the cursor looked up again.
    pub fn structural_grid_built(&mut self, built: Option<BuiltGrid>) -> Task<Message> {
        let Some(built) = built else {
            self.structural.building = None;
            return Task::none();
        };
        if self.structural.building.as_ref() == Some(&built.0) {
            self.structural.building = None;
        }
        let (width, height) = built.0.size;
        if self.structural_key(width, height).as_ref() != Some(&built.0) {
            return Task::none();
        }
        self.structural.grid = Some(built);
        match self.structural.cursor {
            Some((x, y, w, h)) if self.measure.tool.is_none() && !self.plane_picking => self.hover_structural(x, y, w, h),
            _ => Task::none(),
        }
    }

    /// The world point of the visible triangle under viewport point (x, y), if any.
    pub(crate) fn triangle_under(&mut self, x: f32, y: f32, width: f32, height: f32) -> Option<Vec3> {
        let model = self.model.clone().filter(|m| !m.layers.is_empty())?;
        if !self.visible.iter().any(|&v| v) {
            return None;
        }
        let (width, height) = (width.max(1.0), height.max(1.0));
        let (origin, dir, hit) = self.cast(&model, x, y, width, height);
        let (l, t, s) = hit?;
        let (p, _) = crate::app::face_at(&model.layers[l], t, origin - s, dir)?;
        Some(self.model_matrix().transform_point3(p + s))
    }

    pub fn set_structural_hover(&mut self, element: Option<u64>) {
        if self.structural.hovered == element {
            return;
        }
        self.structural.hovered = element;
        self.structural.hovered_marks = Arc::new(element.map(|id| self.structural_marks(&[id])).unwrap_or_default());
    }

    /// The cursor left the viewport.
    pub fn structural_hover_off(&mut self) {
        self.structural.cursor = None;
        self.set_structural_hover(None);
    }

    /// Whether the viewport reports the cursor for the structural hover.
    pub fn structural_hover_on(&self) -> bool {
        self.model.as_ref().and_then(|m| m.structural_display.as_ref()).is_some_and(|d| !d.is_empty())
    }

    /// Works out which structural objects are shown from the models list (a hidden model hides
    /// its structural objects) and "Hide all"; drops the hidden ones from the selection and the
    /// hover. Cheap when nothing changed.
    /// Per source model of `model` (an index into its origins) whether its structural objects
    /// show: not while its model is switched off in the models list, nor after "Hide all". The
    /// loads and results of an analysis model follow this too.
    pub(crate) fn structural_models_on(&self, model: &crate::model::Model) -> Vec<bool> {
        let mut on = vec![!self.structural.all_hidden; model.origins.len().max(1)];
        let mut first = 0;
        for entry in &self.models {
            let n = entry.model.origins.len().max(1);
            for shown in on.iter_mut().skip(first).take(n) {
                *shown &= entry.visible;
            }
            first += n;
        }
        on
    }

    pub fn refresh_structural_visibility(&mut self) {
        let Some(model) = self.model.clone() else { return };
        let Some(display) = model.structural_display.as_ref().filter(|d| !d.is_empty()) else { return };
        let on = self.structural_models_on(&model);
        // `None` while every item is shown (a hidden model may have no structural objects)
        // the Analysis section leaves out the nodes or the members' lines
        let (no_nodes, no_members) = (self.analysis.hide_nodes, self.analysis.hide_members);
        let kind_shown = |kind: bim_structural::ItemKind| !((no_nodes && kind == bim_structural::ItemKind::Node) || (no_members && kind == bim_structural::ItemKind::Member));
        let items: Option<Vec<bool>> = (!on.iter().all(|&v| v) || no_nodes || no_members)
            .then(|| display.items.iter().map(|i| on.get(i.model as usize).copied().unwrap_or(true) && kind_shown(i.kind)).collect::<Vec<bool>>())
            .filter(|items| !items.iter().all(|&v| v));
        if items.as_ref() == self.structural.shown_items.as_deref() {
            return;
        }
        self.structural.shown_marks = items.as_ref().map(|items| {
            let shown = items.iter().enumerate().filter(|(_, &v)| v).map(|(k, _)| k as u32);
            Arc::new(display.marks(shown))
        });
        self.structural.shown_items = items.map(Arc::new);
        // the loads and results are drawn for the models that show
        self.refresh_overlay();
        // what is hidden is neither selected nor hovered
        let shown = self.structural.shown_items.clone();
        let hidden = |id: u64| {
            let item = model.structural_item(id).and_then(|i| i.unit_key()).and_then(|u| display.item(u));
            item.zip(shown.as_deref()).is_some_and(|(i, s)| !s.get(i as usize).copied().unwrap_or(true))
        };
        let selected: Vec<u64> = self.structural.selected.iter().copied().filter(|&id| !hidden(id)).collect();
        let hovered_hidden = self.structural.hovered.is_some_and(&hidden);
        if selected.len() != self.structural.selected.len() {
            self.set_structural_selection(selected);
        }
        if hovered_hidden {
            self.set_structural_hover(None);
        }
    }
}
