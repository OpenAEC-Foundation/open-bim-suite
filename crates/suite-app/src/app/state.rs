use super::*;

pub struct ModelEntry {
    pub model: Arc<Model>,
    pub visible: bool,
    pub layers: std::ops::Range<usize>,
    pub layer_visibility: Vec<bool>,
    /// Where it was moved to and where its zero point lies in it.
    pub placed: origin::Placed,
    /// The discipline and the party that made it (typed; kept in the project).
    pub discipline: String,
    pub party: String,
    /// When its file was written last as it was read (none where there is no file), and whether
    /// it was written again since.
    pub written: Option<std::time::SystemTime>,
    pub newer: bool,
    /// What the project says of its objects (kept in the project).
    pub metadata: crate::app::common::linked_metadata::State,
}

/// When the file at `path` was written last.
fn written(path: &std::path::Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl ModelEntry {
    pub fn new(model: Arc<Model>, first_layer: usize) -> Self {
        let layers = first_layer..first_layer + model.layers.len();
        let layer_visibility = model.layers.iter().map(|layer| !layer.hidden).collect();
        let written = written(&model.path);
        Self { model, visible: true, layers, layer_visibility, placed: origin::Placed::default(), discipline: String::new(), party: String::new(), written, newer: false, metadata: Default::default() }
    }

    /// Looks whether its file was written again since it was read. (One that is away for a
    /// moment, as while another program writes it, says nothing.)
    pub fn look_at_file(&mut self) {
        if let (Some(then), Some(now)) = (self.written, written(&self.model.path)) {
            self.newer = then != now;
        }
    }

    /// Its file as it is now is what is open: this program wrote it.
    pub fn file_is_read(&mut self) {
        (self.written, self.newer) = (written(&self.model.path), false);
        if let Ok(file) = std::fs::metadata(&self.model.path) {
            self.model.file_size.set(file.len());
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RibbonTab {
    #[default]
    Home,
    View,
}

#[derive(Debug, Clone)]
pub enum Status {
    Ready,
    Loading { file: String, since: Instant, progress: Arc<loaders::Progress> },
    Saving { file: String, since: Instant },
    Loaded(String),
    Error(String),
}

/// Where Save writes: a model file in a format (and IFC schema), or a project.
#[derive(Debug, Clone, PartialEq)]
pub enum SaveTarget {
    Model(PathBuf, export::IfcSchema),
    Project(PathBuf),
}

pub struct App {
    pub theme: ThemeKind,
    pub model: Option<Arc<Model>>,
    pub models: Vec<ModelEntry>,
    /// A part of the file being read, shown until the model itself is in.
    pub preview: Option<super::preview::Preview>,
    pub adding_model: bool,
    /// The files still to add after the one loading, when several are added at once: each is
    /// read, and the scene is built once, after the last.
    pub add_queue: Vec<loaders::Source>,
    /// Of the files that are being opened together: how many are in, and those that did not open,
    /// each its name and the reason. Said when the last has answered.
    pub opened_together: (usize, Vec<(String, String)>),
    pub work_packages: crate::app::kinds::validator::work_packages::Register,
    /// Facility management: the installations, their sensors and readings (see `fm`).
    pub fm: crate::app::kinds::fm::Fm,
    /// The project whose files are loading: its set-up is put back when the last is in.
    pub project_opening: Option<project_file::Opening>,
    /// Models read from the queue that the scene does not show yet.
    pub scene_stale: bool,
    /// What laying the added models on the first by their grids did, for the status bar.
    pub aligned: Vec<String>,
    /// The coordinate base every model of the project is placed by (see `origin::Base`), also one
    /// that is added; empty: as loaded, or laid on the first by their grids.
    pub models_base: String,
    /// The right pane shows the places of all models side by side.
    pub placement_report: bool,
    /// The person placed a model (see `App::note_placing`): the history looks at where they stand.
    pub placing: bool,
    /// An embedded project manages each link (including IFCX) with its own visibility and placement.
    pub independent_links: bool,
    /// Whether to label the origins of linked models in the viewport.
    pub show_model_origins: bool,
    /// The files of the last model when they layer over each other (IFCX) and that model: a
    /// file of the same kind added next composes with them into that model.
    pub layer_stack: (Vec<loaders::Source>, Option<u64>),
    /// Every file that is added is a model of its own, an IFCX file after another too: the page
    /// around an embedded viewer switches its models on and off one by one, and a file that
    /// layered over the one before would be read together with it again.
    pub models_apart: bool,
    /// The last click in the 3D view: its number (one more with every click) and the ray under
    /// it (a point and a direction, as the view shows the models). A page around the viewer
    /// asks for it to put something down where the user points.
    pub clicked: Option<(u64, glam::Vec3, glam::Vec3)>,
    /// Where the models that are added next stand (moved, and turned in degrees), in the order
    /// they come; one without a place (`None`) is laid on the first by its grids as always. So a
    /// model with a place of its own is at it when the scene is built, and not moved after.
    pub placing_added: std::collections::VecDeque<Option<(glam::DVec3, f64)>>,
    /// Whether the models that are added next start switched off, in the order they come: a page
    /// reads the small models of a project ahead, so that switching one on shows it at once.
    pub hiding_added: std::collections::VecDeque<bool>,
    /// What each layer of the scene covers (as the file has it, before the up axis is turned):
    /// found once when the scene is set, for framing what is in sight when layers are off.
    pub layer_bounds: Arc<Vec<crate::model::Bounds>>,
    /// The files of the load running now, and whether it replaces the last model (a restack).
    pub loading_stack: (Vec<loaders::Source>, bool),
    pub visible: Vec<bool>,
    pub camera: Camera,
    pub mode: RenderMode,
    pub grid: bool,
    pub flip_up: bool,
    pub tab: RibbonTab,
    pub show_layers: bool,
    pub show_properties: bool,
    /// What the explorer's search field holds.
    pub layer_filter: String,
    /// The tab of the right pane shown.
    pub side_tab: SideTab,
    /// The model picked in the explorer: its project data show in the properties.
    pub picked_model: Option<usize>,
    /// The folders of views in the explorer that are not as they start: an outer folder starts
    /// open, the folders in it closed. A folder is named by its path, its parts joined by U+001F.
    pub folded: std::collections::BTreeSet<String>,
    /// How the views of a file are ordered in the explorer: by the browser organization of this
    /// name where the file has it, by their kinds (an empty name), or (none) as the file's browser
    /// is taken to show them.
    pub view_order: Option<String>,
    /// The views (by path) laid in the 3D view in full: their lines and texts on their plane.
    pub projected: std::collections::BTreeSet<String>,
    /// The models whose content is folded away in the explorer.
    pub closed_models: std::collections::BTreeSet<usize>,
    /// Something was selected after the last message: the right pane follows the selection.
    pub(in crate::app) had_selection: bool,
    /// What the Layers tab's search field holds.
    pub layers_query: String,
    /// What is being typed in a field of the right pane's View section: the view's path, the
    /// field and the text.
    pub view_typing: Option<(String, ViewField, String)>,
    /// What is being typed there waits: it is used at Enter or when its field is left.
    pub view_typing_waits: bool,
    /// The 3D view's layer switches while another view shows: every layer's, and per model its
    /// own.
    pub(in crate::app) parked_layers: Option<(Vec<bool>, Vec<Vec<bool>>)>,
    /// The elements hidden in the 3D view while another view shows.
    pub(in crate::app) parked_hidden: Option<Arc<UnitKeySet>>,
    /// The undo histories of the views not shown, by view path (the 3D view: "").
    pub(in crate::app) parked_histories: std::collections::HashMap<String, History<ViewState>>,
    pub status: Status,
    /// The schema the next save writes a `.ifc` in (Export IFC 4x3, `save_file` with a schema);
    /// back to IFC 4 once that save starts.
    pub save_schema: export::IfcSchema,
    /// Where Save (Ctrl+S) writes without asking: the file or project saved to, or opened as a
    /// project, last.
    pub save_target: Option<SaveTarget>,
    /// The IFCX file the project came from, as it was opened or last saved: a save goes into it
    /// and keeps what others wrote there. A save under way fills in its own; another project
    /// gets another.
    pub opened: Arc<std::sync::Mutex<Option<export::ifcx_keep::Opened>>>,
    pub viewport_size: (f32, f32),
    /// The last press was a finger's, not the mouse's: the hint shows the touch gestures.
    pub fingers: bool,
    /// View preset to apply when the next model arrives (command line).
    pub initial_view: Option<ViewPreset>,
    /// `--window-screenshot`: capture the real window once the model is shown, then exit.
    pub window_shot: Option<PathBuf>,
    /// `--window-screenshot` with `--drawing`: the drawing (a plan, section or elevation, by
    /// name) to open when the model is in, before the window is captured.
    pub window_drawing: Option<String>,
    /// A file to open once the window runs (command line; the OpenAEC runtime has no boot task).
    pub pending_open: Option<PathBuf>,
    /// The picked layer and, for BIM formats, the element in it.
    pub selected: Option<(usize, Option<u64>)>,
    /// What is selected, in pick order; `selected` and `selection` follow it (see
    /// [`App::selection_changed`]).
    pub sel: Selection,
    /// Index ranges of the selection: (layer, first index, index count).
    pub selection: Vec<(usize, u32, u32)>,
    /// A running camera transition: from, to, start.
    pub anim: Option<(Camera, Camera, Instant)>,
    /// Last interactive 3D motion. Full annotation detail returns at rest.
    pub moving_camera: Option<Instant>,
    /// The section box (world); kept while switched off, so switching on restores it.
    pub section: Option<SectionBox>,
    pub section_on: bool,
    /// Fill the cut faces of solids.
    pub section_fill: bool,
    /// The section plane (world), when placed.
    pub plane: Option<SectionPlane>,
    /// The section plane as it was placed, before moves and flips: what Reset brings back.
    pub plane_placed: Option<SectionPlane>,
    /// Waiting for a click on a face to place the section plane.
    pub plane_picking: bool,
    /// Moving a model by two points picked in the 3D view: the model, and how many measurements
    /// there were when it began (the line drawn between the two points is not kept).
    pub moving_model: Option<(usize, usize)>,
    /// The move by picked points aligns by two pairs of them, turning the model as well.
    pub align_pairs: bool,
    /// The model (by its place among the models) a new revision is loading for.
    pub replacing: Option<usize>,
    /// The saved view last shown.
    pub active_view: Option<usize>,
    /// Show the model's grid lines with their bubbles.
    pub show_grids: bool,
    /// The grid line picked with a click (index into the model's grids), shown in the properties.
    pub picked_grid: Option<usize>,
    /// The grid lines picked beside `picked_grid` (a box drawn over several, Shift and a click):
    /// they count only while that one is picked (see `App::grids_picked`).
    pub more_grids: Vec<usize>,
    /// Explorer groups opened: views, rooms, layers, schedules, sheets.
    pub explorer_open: [bool; 7],
    /// The explorer's tab shown.
    pub explorer_tab: ExplorerTab,
    pub element_tree: crate::app::common::element_tree::TreeState,
    /// The project's library: materials, layered build-ups and linear types.
    pub library: bim_library::Library,
    /// The Library tab's open groups and pick.
    pub library_view: crate::app::kinds::library::explorer_tab::LibraryView,
    /// The BIM Validator's issues, checks and clashes of this project.
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    pub collab: crate::app::kinds::validator::collab::State,
    /// The project document (IfcX): the levels of the model and those added.
    pub document: Document,
    /// The form of a new level, while it is open.
    pub level_form: Option<LevelForm>,
    /// The height of the project zero above NAP as it is being typed, while it is.
    pub reference_draft: Option<String>,
    /// The height of the ground as it is typed, until another project is opened.
    pub ground_draft: Option<String>,
    /// The floor plan whose tab shows (its path); `None`: the 3D view.
    pub active_plan: Option<String>,
    /// Floor plans open in a document tab, in tab order, each with its own camera and section.
    pub open_plans: Vec<views::OpenPlan>,
    /// The view that stands beside the one worked in, while two are shown.
    pub beside: Option<super::common::beside::Beside>,
    /// The view worked in before the one shown now.
    pub(in crate::app) side_before: Option<super::common::beside::Side>,
    /// The kind of plan whose New in the Views tab lists the levels to make one of.
    pub views_picker: Option<crate::document::PlanKind>,
    /// Per unit, whether a structural plan leaves it out, and the explode index it was worked
    /// out for.
    pub(in crate::app) structure_units: Option<(Arc<ExplodeIndex>, Arc<Vec<bool>>)>,
    /// The 3D view's camera and section box while a floor plan's tab shows.
    pub(in crate::app) model_view: Option<views::ViewSlot>,
    /// Sheets of the document open in a document tab (paths), and the one shown.
    pub open_doc_sheets: Vec<String>,
    pub active_doc_sheet: Option<String>,
    pub sheet_zoom: f64,
    pub sheet_pan: [f64; 2],
    /// The sheet as its tab drew it last.
    pub sheet_kept: paper::KeptSheet,
    /// The cut of every floor plan placed on a sheet, by the plan's path.
    pub cuts: std::collections::HashMap<String, Arc<crate::drawing::Cut>>,
    /// What the colour scheme of each floor plan last coloured, a row to a value.
    pub scheme_rows: std::collections::HashMap<String, Vec<crate::drawing::colour_fill::Row>>,
    /// The colour being typed for a value of a plan's scheme: the plan, the value and what is
    /// typed so far, while that is no colour.
    pub scheme_typing: Option<(String, String, String)>,
    /// The drawings laid on the levels.
    pub underlays: Vec<crate::underlay::Underlay>,
    /// The layers whose elements were given colours of their own (`color_elements`): the model,
    /// its layer, and the colours the layer had before.
    pub painted: Vec<(usize, usize, Option<Vec<[u8; 4]>>)>,
    /// The lines the 3D view draws over the model, with their colours: the underlays' and the
    /// views' in 3D (world), made again when they change.
    pub overlay_lines: Arc<Vec<crate::views3d::Colored>>,
    /// The edges of the elements the Validator points at (world), seen through everything.
    pub through_lines: Arc<Vec<crate::views3d::Colored>>,
    /// The patterns materials show on their surfaces, by the material's name in lower case;
    /// whether they are drawn; and the lines they make on the model shown.
    pub surface_patterns: std::collections::BTreeMap<String, suite_domain::surface_pattern::SurfacePattern>,
    pub surface_patterns_on: bool,
    /// Only capped patterns need new geometry when the visible layers change.
    pub surface_patterns_capped: bool,
    pub surface_pattern_lines: Arc<suite_domain::surface_pattern::Drawn>,
    /// What the surfaces of the model shown are made of, for the rendered view, and of which layer
    /// each was found (`finishes`).
    pub finishes: Arc<crate::viewport::render::Finishes>,
    pub finished: Vec<(std::sync::Weak<crate::model::Layer>, Option<Arc<Vec<u8>>>)>,
    /// The filled triangles drawn with them: the arrow heads, supports and deformed profiles of
    /// a structural analysis model.
    pub overlay_faces: Arc<Vec<crate::structural::diagrams::Face>>,
    /// The cut faces of the section box and plane in their hatches, and what they were made from.
    pub cut_faces: Arc<crate::caps::CutFaces>,
    pub(in crate::app) cut_faces_key: Option<caps::CutFacesKey>,
    /// The cut faces are being made on a worker thread (see `caps`).
    pub(in crate::app) cut_faces_running: bool,
    /// What the faces of the section box cut before: moving one face cuts that one again alone.
    pub(in crate::app) kept_faces: caps::KeptCutFaces,
    /// The views stand in the 3D view on their planes; what they were drawn from, and their names.
    pub views_in_3d: bool,
    /// The drawings show with thin lines, however wide they are on paper.
    pub thin_lines: bool,
    /// The 3D view draws ambient shadows (in its shaded styles).
    pub ambient: bool,
    /// The sun that lights the 3D view and throws its shadows.
    pub sun: suite_domain::view3d::sun::Sun,
    /// What a drag with each mouse button does in the viewport (kept between sessions).
    pub mouse_buttons: crate::viewport::MouseButtons,
    /// What W, A, S and D do in the 3D view: fly, walk or nothing (a setting).
    pub key_navigation: walk::KeyNavigation,
    /// The size a point of a cloud is drawn at (pixels).
    pub point_size: f32,
    /// Shade the points of a cloud by depth (eye-dome lighting).
    pub cloud_depth: bool,
    /// What of a structural analysis model's loads and results the 3D view draws.
    pub analysis: crate::structural::diagrams::Shown,
    /// What is being typed in the scale field of the Analysis section, until Enter.
    pub analysis_scale: Option<String>,
    /// How the points of a cloud are coloured.
    pub cloud_color: crate::cloud_color::CloudColor,
    /// Which field of a simulation file colours its mesh, at which time step.
    pub field: fields::FieldView,
    /// A cloud is being meshed.
    pub meshing: bool,
    /// What the Pointcloud product keeps: its settings, the mesh made last, the details read.
    #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
    pub cloud: crate::app::kinds::pointcloud::base::State,
    /// In the 3D view: the heads of the grid lines that stand behind the model are left out;
    /// the distances between the grid lines are drawn; the levels are drawn as outlines with
    /// their marks.
    pub grid_heads_hidden: bool,
    pub grid_dims: bool,
    /// The crop of the view shown stands as a frame in its tab, with a grip on each side to drag.
    pub crop_shown: bool,
    /// The crop a view had when cropping it was switched off: switched on again it has it back.
    pub levels_3d: bool,
    /// A new model starts with a cube of 1 m with its corner on its zero point.
    pub zero_cube_new: bool,
    /// Which parts of the gizmo of a selection show.
    pub gizmo_parts: crate::app::kinds::modeller::gizmo::GizmoParts,
    /// A parallel view cuts the model at the eye when zoomed in (`Camera::cut_at_eye`).
    pub front_cut: bool,
    /// Which heads are seen (per grid, its two ends), and for what view they were worked out.
    pub heads_seen: (Option<(Camera, u64, (f32, f32), usize, usize)>, Vec<[bool; 2]>),
    /// As seen: each dimension between the grids, and each level's two marks.
    pub marks_seen: (Vec<bool>, Vec<[bool; 2]>),
    pub(in crate::app) views_3d_key: Vec<u64>,
    pub views_3d_labels: Vec<(String, [f32; 3])>,
    /// The bar's Export button is open: the formats to export the drawing shown in follow it.
    pub export_menu: bool,
    /// The sheets picked to export together, and as what.
    pub sheet_export: sheet_export::State,
    /// The dimension tool of the sheets is on.
    pub dimension_tool: bool,
    /// The dimension tool measures along the line between its two points (aligned); off, as it
    /// starts: level or plumb, whichever the points lie further apart in (linear).
    pub dimension_aligned: bool,
    /// The label tool of a floor plan is on: a click labels the element there (`false`), or every
    /// element of its kind on the level (`true`).
    pub label_tool: Option<bool>,
    /// A value being typed in the picked label: which label of which plan, its field, the text.
    pub label_typed: Option<(Arc<str>, usize, crate::document::LabelField, String)>,
    /// The label type the tool makes (its name); empty: the first the document has.
    pub label_type: String,
    pub reference_target: Option<(Arc<str>, usize)>,
    /// The view's bar offers its tools to dimension, write and cut (the Modeller and the
    /// Validator; the Viewer only looks).
    pub annotates: bool,
    /// A view's tab draws it as a sheet does: on paper, its cut in ink (else over the model
    /// as the 3D view shows it).
    pub drawing_on_paper: bool,
    /// The section tool of the sheets is on: two clicks on a floor plan draw a section.
    pub section_tool: bool,
    /// The line the section tool asks for is where a camera stands and what it looks at.
    pub camera_tool: bool,
    /// What is picked on the sheet shown, when that is one thing: a placed view or a dimension.
    pub sheet_pick: Option<paper::SheetPick>,
    /// All that is picked on the sheet shown, when that is more than one thing.
    pub sheet_picks: Vec<paper::SheetPick>,
    /// The field of a sheet's title block being typed into on the sheet, and what it said before.
    pub title_typing: Option<(std::sync::Arc<str>, bim_library::house::Field, String)>,
    /// The cut height being typed for a floor plan: its path and the text.
    pub cut_edit: Option<(String, String)>,
    /// The view taken from the Views list while the mouse button is down, to drop on a sheet.
    pub dragging_view: Option<Arc<str>>,
    /// The text tool is on: a click on a view (its tab, or placed on a sheet) puts a text there.
    pub note_tool: bool,
    /// The text tool places level marks (the Level mark tool): only with `note_tool` on.
    pub level_tool: bool,
    /// The basis the Level mark tool says heights on (`None`: the document's, see
    /// `Document::level_basis`).
    pub spot_basis: Option<bim_core::LevelBasis>,
    /// The level picked on the section or elevation shown (its path): its name and elevation can
    /// be changed, it can be copied and removed.
    pub picked_level: Option<String>,
    /// A copy of the picked level is under way: the distance typed for it (millimetres, up or
    /// down from the level), or a height clicked on the view.
    pub level_copy: Option<String>,
    /// The text tool writes the place it is clicked at on a floor plan (x and y of the model).
    pub coordinate_tool: bool,
    /// The views of this window may be made and marked from outside it (the command
    /// `drawings`), also where the window itself is the read-only viewer.
    pub marks_drawings: bool,
    /// The drawing tool that is on: lines, rectangles or circles on the view shown.
    pub draw_tool: Option<marks::DrawKind>,
    /// The component of the library placed last, and what is typed to find one.
    pub component_last: Option<&'static str>,
    pub component_find: String,
    /// The wording of the next text placed, or of the picked text.
    pub note_text: String,
    /// What was copied off a drawing, and the search of texts while its window is open.
    pub copied: crate::app::drawings::clip_edit::Copied,
    pub find_text: Option<crate::app::drawings::clip_edit::FindText>,
    /// The text of the view shown that is typed into where it stands (its index): a double click
    /// on it began that.
    pub note_edit: Option<usize>,
    /// What is picked on the view shown in its tab: a dimension or a text.
    pub mark_pick: Option<marks::MarkPick>,
    /// The lines drawn on the view picked beside `mark_pick` (a box drawn over several): they
    /// count only while that one is a line (see `App::lines_picked`).
    pub more_marks: Vec<usize>,
    /// The dimensions and texts a selection box took (see `App::marks_picked`).
    pub boxed_marks: Vec<crate::app::marks::MarkPick>,
    /// The outlines of what is selected on the view shown, kept until either changes.
    pub outlines_seen: marks::OutlinesSeen,
    /// The same of what lies under the cursor, kept apart so the two do not undo each other.
    pub hover_outlines_seen: marks::OutlinesSeen,
    /// Groups of layers opened in the explorer (closed by default).
    pub open_layer_groups: HashSet<String>,
    pub collapsed_view_groups: HashSet<&'static str>,
    /// Sheets open in a document tab, in tab order, and the one shown in the workspace.
    pub open_sheets: Vec<usize>,
    pub active_sheet: Option<usize>,
    /// The legends and drafting views open in tabs, the one shown and what is picked in it.
    pub open_drafts: Vec<usize>,
    pub active_draft: Option<usize>,
    pub draft_pick: Option<(u64, drafts::DraftPick)>,
    /// Schedules open in a document tab, in tab order, and the one shown under the viewport.
    pub open_schedules: Vec<usize>,
    pub active_schedule: Option<usize>,
    /// The schedules put together in the project, as they were last worked out.
    pub own_tables: super::common::own_schedules::OwnTables,
    /// The table of the shown schedule: scrolled offset and height (logical pixels).
    pub schedule_scroll: (f32, f32),
    /// The IFC tab: how the model's IFCX file is built up.
    pub ifc: IfcTab,
    /// The booklet: every sheet of the document in one tab.
    pub booklet: paper::Booklet,
    /// Docs: the documents of the project folder.
    pub docs: DocsTab,
    /// Library, the product: the source and the country its page shows.
    pub libraries: crate::app::kinds::library::base::LibrariesView,
    /// The project's drawing standard: its kinds of drawing and their settings. The Dutch one
    /// until it is changed or a project's file brings its own.
    pub standard: bim_library::drawing::Standard,
    /// What is picked of the standard on the Library page.
    pub standard_view: crate::app::kinds::library::standards::StandardView,
    /// The build-up edited on the Library page, and the role whose build-ups show.
    pub buildup_view: crate::app::kinds::library::buildups::BuildUpView,
    /// The material edited on the Library page, and what is being typed of it.
    pub material_view: crate::app::kinds::library::materials::MaterialView,
    pub price_view: crate::app::kinds::library::prices::PriceView,
    /// What is being typed of the property sets of a type or a material of the project.
    pub sets_view: crate::app::kinds::library::sets::SetsView,
    pub code_view: crate::app::kinds::library::codes::CodeView,
    pub object_view: crate::app::kinds::library::objects::ObjectView,
    pub connection_view: crate::app::kinds::library::connections::ConnectionView,
    pub service_view: crate::app::kinds::library::services::ServiceView,
    /// The online libraries: the place, its index once fetched, and what was added from it.
    pub online: crate::app::kinds::library::online::OnlineView,
    pub drawing_set_view: crate::app::kinds::library::drawing_sets::DrawingSetView,
    pub view_template_view: crate::app::kinds::library::view_templates::ViewTemplateView,
    /// The sample building as the template shown there draws it.
    pub template_samples: crate::app::drawings::template_sample::Drawn,
    /// The house style the project follows: how its sheets and documents look.
    pub house: bim_library::house::HouseStyle,
    pub house_view: crate::app::kinds::library::house::HouseView,
    /// The house styles kept on this machine, to choose in any project.
    pub house_styles: Vec<bim_library::house::HouseStyle>,
    /// The house style chosen for every OpenAEC tool on this computer.
    pub shared_house: crate::app::common::shared_house::SharedHouse,
    /// The linear type edited on the Library page, the role whose types show and what of the
    /// steel table shows.
    pub profile_view: crate::app::kinds::library::profiles::ProfileView,
    /// The system type edited on the Library page, the group whose types show and the part of it
    /// whose fields show.
    pub system_view: crate::app::kinds::library::systems::SystemView,
    /// The elements the kernel refused to make as their type is now, when a type was last
    /// changed on the Library page, each with why (see `type_follow`).
    pub follow_refused: Vec<(bim_core::ElementId, bim_core::Refusal)>,
    /// The GIS tab: the place of the project and what was fetched around it.
    pub gis: crate::app::kinds::site::gis::Gis,
    /// The Frames tab: the filter for the frames to take over.
    pub frames: crate::app::common::frames::Panel,
    /// The schedules of the model, once computed (they follow the model), and whether they are
    /// being computed.
    pub schedules: Vec<crate::model::Schedule>,
    pub schedules_pending: bool,
    /// The models (by id) whose drawings are still being read (see `later`).
    pub drawings_pending: std::collections::HashSet<u64>,
    /// The window cuts the views of the drawings ahead, on worker threads (see `precut`); off
    /// where nothing runs the tasks (a screenshot without a window, a test): views are then cut
    /// when they are asked for.
    pub background_cuts: bool,
    /// The views waiting to be cut ahead, those being cut, and a count that goes up whenever what
    /// views show changes: a cut started before is not kept.
    pub cut_queue: std::collections::VecDeque<String>,
    pub cutting: std::collections::HashSet<String>,
    pub cut_epoch: u64,
    /// The model as the views at LOD 200 draw it (see `drawings::outlined`).
    pub outlined_model: crate::app::drawings::outlined::Kept,
    /// The views being cut that changed since by themselves: they alone are cut again.
    pub cut_stale: std::collections::HashSet<String>,
    /// Measurements shown in the viewport (made through remote control).
    pub measurements: Vec<crate::annotations::Measurement>,
    /// The remarks pinned in the 3D view (of the page around the viewer: `remarks`).
    pub remarks: Vec<crate::annotations::Remark>,
    /// Where the viewport sits in the window (logical pixels), to cut it out of screenshots.
    pub viewport_origin: (f32, f32),
    /// Remote control (the MCP server): listening, and the calls waiting for an answer.
    pub remote: crate::app::kinds::remote::base::RemoteState,
    /// The agents seen at work when something is made over remote control.
    pub crew: crate::app::common::crew::Crew,
    /// The exploded view: on or off (the amounts are kept while off, as the section box), the
    /// mode asked for and the amount per axis (percent).
    pub explode_on: bool,
    pub explode_mode: ExplodeMode,
    pub explode: [f32; 3],
    /// The units of the model for the exploded view, built when it is loaded.
    pub explode_index: Option<Arc<ExplodeIndex>>,
    /// The offset (world) of every unit as drawn, and the world bounds while apart; shared with
    /// the renderer, replaced when they change.
    pub explode_offsets: Arc<Vec<[f32; 4]>>,
    /// What the renderer gets per unit: the explode offset and the flags (`crate::units`).
    pub units: Arc<Vec<[f32; 4]>>,
    /// How the renderer draws each unit otherwise than its material: as the 3D view of the file
    /// shown says (`crate::units::unit_look`); empty: all as their materials.
    pub unit_looks: Arc<Vec<[f32; 4]>>,
    /// Elements (and the rest of layers) hidden with Hide or Isolate, by keys that stay when a
    /// model is added.
    pub hidden: Arc<UnitKeySet>,
    /// Reveal hidden elements is on: what is hidden shows in one colour and the rest faint, so
    /// what the view leaves out can be seen and picked, and made to show again.
    pub reveal_hidden: bool,
    /// What lies under the cursor while nothing else follows it: a click would select it, and
    /// it is drawn in a colour of its own until the cursor leaves it.
    pub hovered: Option<Pickable>,
    /// When what lies under the cursor was last looked up, and how long that took: it is not
    /// looked up again sooner than that took twice.
    pub hovered_last: Option<(Instant, std::time::Duration)>,
    /// Where the cursor went since (x, y, width, height of the view): looked up on a next frame.
    pub hover_due: Option<(f32, f32, f32, f32)>,
    /// Undo and redo of what is shown: hidden elements and layer and model switches.
    pub history: History<ViewState>,
    /// Which history each step went into, in the order they were made (true: the modelled
    /// elements', false: the view's), and the same for the steps taken back.
    pub(in crate::app) undo_trail: Vec<bool>,
    pub(in crate::app) redo_trail: Vec<bool>,
    /// The field of a Library editor the message being handled types into, if it does; and the
    /// one the last step of the history was typed into: typing on in it is the same step (see
    /// `undo`).
    pub step_typing: Option<undo::Typing>,
    pub(in crate::app) last_typing: Option<undo::Typing>,
    /// The selection box while it is dragged: from, to (viewport pixels).
    pub box_select: Option<(Vec2, Vec2)>,
    /// The right-click menu, open at this viewport point (logical pixels).
    pub context_menu: Option<Vec2>,
    pub explode_bounds: Option<Bounds>,
    /// The measure tools and their results.
    pub measure: MeasureState,
    /// Where the cursor rests in the viewport (x, y, width, height), waiting to be looked up for
    /// the measure tool; when the last lookup ended and how long it took.
    pub hover_request: Option<(f32, f32, f32, f32)>,
    pub hover_last: Option<(Instant, std::time::Duration)>,
    /// What the hover was found in besides the view: the section box and plane and the shown
    /// layers. When they change, it is looked up again.
    pub hover_scene: Option<HoverScene>,
    /// Boxes around blocks of triangles of the model, for the ray of a click or hover.
    pub pick_index: Option<(u64, Arc<std::sync::OnceLock<PickIndex>>)>,
    /// The navigation under way: the point a drag orbits about, the depth it pans at, the
    /// point the wheel moves towards.
    pub nav: navigation::Navigation,
    /// The keys that walk through the model (W, A, S, D, Q, E), held now.
    pub walking: walk::Walking,
    /// Ctrl, Shift and Alt as they are held now.
    pub modifiers: keyboard::Modifiers,
    /// The row of a schedule (or takeoff) clicked last, while the Validator isolates what is
    /// clicked: clicking it again shows everything.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) picked_row: Option<(usize, usize)>,
    /// The selection and hover of structural nodes and members.
    pub structural: structural::StructuralView,
    /// The modelled elements and the tool placing them.
    pub modeller: crate::app::kinds::modeller::base::Modeller,
}

/// Width of the right-click menu (logical pixels), and about its height, to keep it inside the
/// viewport.
pub const MENU_WIDTH: f32 = 230.0;
pub const MENU_HEIGHT: f32 = 352.0;

pub(in crate::app) type HoverScene = (Option<SectionBox>, Option<SectionPlane>, Vec<bool>, Arc<UnitKeySet>);

/// The items of the right-click menu in the viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    Hide,
    Isolate,
    ShowAll,
    /// Reveal hidden elements on or off, and make the selected ones show again.
    RevealHidden,
    Unhide,
    SelectLayer,
    SelectInstances,
    /// All instances of the selected types that the view shows now.
    SelectInstancesInView,
    CreateSimilar,
    ClearSelection,
    /// The point under the menu is the one to orbit about (shown) until let go.
    PivotHere,
    ClearPivot,
    Undo,
    /// The selected modelled elements and the picked grid lines go, as Delete.
    Delete,
}

/// Length of a camera transition (view cube, presets).
pub const ANIM_SECONDS: f32 = 0.45;

impl Default for App {
    fn default() -> Self {
        crate::i18n::install();
        let mut app = Self {
            theme: ThemeKind::Light,
            model: None,
            models: Vec::new(),
            adding_model: false,
            add_queue: Vec::new(),
            opened_together: (0, Vec::new()),
            work_packages: Default::default(),
            fm: Default::default(),
            project_opening: None,
            scene_stale: false,
            aligned: Vec::new(),
            models_base: String::new(),
            placement_report: false,
            placing: false,
            independent_links: false,
            show_model_origins: true,
            layer_stack: (Vec::new(), None),
            models_apart: false,
            clicked: None,
            placing_added: Default::default(),
            hiding_added: Default::default(),
            layer_bounds: Default::default(),
            preview: None,
            loading_stack: (Vec::new(), false),
            visible: Vec::new(),
            camera: Camera::default(),
            mode: RenderMode::Solid,
            grid: true,
            flip_up: false,
            tab: RibbonTab::Home,
            show_layers: true,
            show_properties: true,
            layer_filter: String::new(),
            side_tab: SideTab::default(),
            picked_model: None,
            folded: std::collections::BTreeSet::new(),
            view_order: None,
            projected: std::collections::BTreeSet::new(),
            closed_models: std::collections::BTreeSet::new(),
            had_selection: false,
            layers_query: String::new(),
            view_typing: None,
            view_typing_waits: false,
            parked_layers: None,
            parked_hidden: None,
            parked_histories: Default::default(),
            status: Status::Ready,
            save_schema: export::IfcSchema::default(),
            save_target: None,
            opened: Arc::default(),
            viewport_size: (1000.0, 700.0),
            fingers: false,
            initial_view: None,
            window_shot: None,
            window_drawing: None,
            pending_open: None,
            selected: None,
            selection: Vec::new(),
            sel: Selection::default(),
            anim: None,
            moving_camera: None,
            section: None,
            section_on: false,
            section_fill: true,
            plane: None,
            plane_placed: None,
            plane_picking: false,
            moving_model: None,
            align_pairs: false,
            replacing: None,
            active_view: None,
            show_grids: true,
            picked_grid: None,
            more_grids: Vec::new(),
            explorer_open: [false, false, true, false, false, false, false],
            explorer_tab: ExplorerTab::Model,
            element_tree: Default::default(),
            library: bim_library::Library::starter(),
            library_view: crate::app::kinds::library::explorer_tab::LibraryView::default(),
            #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
            collab: crate::app::kinds::validator::collab::State::default(),
            document: Document::default(),
            level_form: None,
            reference_draft: None,
            ground_draft: None,
            active_plan: None,
            beside: None,
            side_before: None,
            open_plans: Vec::new(),
            views_picker: None,
            structure_units: None,
            model_view: None,
            open_doc_sheets: Vec::new(),
            active_doc_sheet: None,
            sheet_zoom: 1.0,
            sheet_pan: [0.; 2],
            sheet_kept: Default::default(),
            cuts: Default::default(),
            scheme_rows: Default::default(),
            scheme_typing: None,
            underlays: Vec::new(),
            painted: Vec::new(),
            overlay_lines: Arc::new(Vec::new()),
            through_lines: Arc::default(),
            surface_patterns: std::collections::BTreeMap::new(),
            surface_patterns_on: true,
            surface_patterns_capped: false,
            surface_pattern_lines: Arc::default(),
            finishes: Arc::default(),
            finished: Vec::new(),
            overlay_faces: Arc::new(Vec::new()),
            cut_faces: Default::default(),
            cut_faces_key: None,
            cut_faces_running: false,
            kept_faces: Default::default(),
            views_in_3d: false,
            thin_lines: false,
            ambient: false,
            sun: Default::default(),
            mouse_buttons: Default::default(),
            key_navigation: Default::default(),
            point_size: 2.5,
            cloud_depth: true,
            analysis: crate::structural::diagrams::Shown { scale: 1.0, ..Default::default() },
            analysis_scale: None,
            cloud_color: Default::default(),
            field: Default::default(),
            meshing: false,
            #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
            cloud: crate::app::kinds::pointcloud::base::State::default(),
            grid_heads_hidden: true,
            grid_dims: true,
            crop_shown: false,
            levels_3d: false,
            zero_cube_new: false,
            gizmo_parts: Default::default(),
            front_cut: false,
            heads_seen: (None, Vec::new()),
            marks_seen: (Vec::new(), Vec::new()),
            views_3d_key: Vec::new(),
            views_3d_labels: Vec::new(),
            export_menu: false,
            sheet_export: Default::default(),
            dimension_tool: false,
            dimension_aligned: false,
            label_tool: None,
            label_typed: None,
            label_type: String::new(),
            reference_target: None,
            annotates: true,
            drawing_on_paper: true,
            section_tool: false,
            camera_tool: false,
            sheet_pick: None,
            sheet_picks: Vec::new(),
            title_typing: None,
            cut_edit: None,
            dragging_view: None,
            note_tool: false,
            level_tool: false,
            spot_basis: None,
            picked_level: None,
            level_copy: None,
            coordinate_tool: false,
            marks_drawings: false,
            draw_tool: None,
            component_last: None,
            component_find: String::new(),
            note_text: String::new(),
            copied: Default::default(),
            find_text: None,
            note_edit: None,
            mark_pick: None,
            more_marks: Vec::new(),
            boxed_marks: Vec::new(),
            outlines_seen: Default::default(),
            hover_outlines_seen: Default::default(),
            open_layer_groups: HashSet::new(),
            collapsed_view_groups: HashSet::new(),
            open_sheets: Vec::new(),
            active_sheet: None,
            open_drafts: Vec::new(),
            active_draft: None,
            draft_pick: None,
            open_schedules: Vec::new(),
            active_schedule: None,
            own_tables: Default::default(),
            schedule_scroll: (0.0, 0.0),
            ifc: IfcTab::default(),
            booklet: paper::Booklet::default(),
            docs: DocsTab::default(),
            libraries: crate::app::kinds::library::base::LibrariesView::default(),
            standard: bim_library::drawing::Standard::netherlands(),
            standard_view: crate::app::kinds::library::standards::StandardView::default(),
            buildup_view: crate::app::kinds::library::buildups::BuildUpView::default(),
            material_view: crate::app::kinds::library::materials::MaterialView::default(),
            price_view: crate::app::kinds::library::prices::PriceView::default(),
            sets_view: Default::default(),
            code_view: crate::app::kinds::library::codes::CodeView::default(),
            object_view: crate::app::kinds::library::objects::ObjectView::default(),
            connection_view: crate::app::kinds::library::connections::ConnectionView { recent: crate::app::kinds::library::connections::kept_recent(), ..Default::default() },
            service_view: crate::app::kinds::library::services::ServiceView::default(),
            online: crate::app::kinds::library::online::OnlineView::default(),
            drawing_set_view: crate::app::kinds::library::drawing_sets::DrawingSetView::default(),
            view_template_view: crate::app::kinds::library::view_templates::ViewTemplateView::default(),
            template_samples: Default::default(),
            house: bim_library::house::HouseStyle::starter(),
            house_view: crate::app::kinds::library::house::HouseView::default(),
            house_styles: crate::app::kinds::library::house::kept_styles(),
            shared_house: crate::app::common::shared_house::SharedHouse::new(),
            profile_view: crate::app::kinds::library::profiles::ProfileView::default(),
            system_view: crate::app::kinds::library::systems::SystemView::default(),
            follow_refused: Vec::new(),
            gis: crate::app::kinds::site::gis::Gis::default(),
            frames: Default::default(),
            schedules: Vec::new(),
            schedules_pending: false,
            drawings_pending: Default::default(),
            background_cuts: false,
            cut_queue: Default::default(),
            cutting: Default::default(),
            cut_epoch: 0,
            outlined_model: None,
            cut_stale: Default::default(),
            measurements: Vec::new(),
            remarks: Vec::new(),
            viewport_origin: (0.0, 0.0),
            remote: Default::default(),
            crew: Default::default(),
            explode_on: false,
            explode_mode: ExplodeMode::Storeys,
            explode: [0.0; 3],
            explode_index: None,
            explode_offsets: Arc::default(),
            units: Arc::default(),
            unit_looks: Arc::default(),
            hidden: Arc::default(),
            reveal_hidden: false,
            hovered: None,
            hovered_last: None,
            hover_due: None,
            history: History::new(),
            undo_trail: Vec::new(),
            redo_trail: Vec::new(),
            step_typing: None,
            last_typing: None,
            box_select: None,
            context_menu: None,
            explode_bounds: None,
            measure: MeasureState::default(),
            hover_request: None,
            hover_last: None,
            hover_scene: None,
            pick_index: None,
            nav: Default::default(),
            walking: Default::default(),
            modifiers: keyboard::Modifiers::default(),
            picked_row: None,
            structural: Default::default(),
            modeller: Default::default(),
        };
        // the house style of this machine, with its pens and its hatches
        app.shared_house.look(&app.house_styles);
        app.take_house(app.first_house());
        app
    }
}

impl App {
    pub fn title(&self) -> String {
        match &self.model {
            Some(m) => format!("{} - Open BIM Suite", m.file_name()),
            None => "Open BIM Suite".to_string(),
        }
    }

    pub fn theme(&self) -> Theme {
        self.theme.theme()
    }

    /// Installs a freshly loaded model (also used by the headless screenshot path).
    /// A new, empty project for another tab, with this one's window settings, ribbon tab,
    /// explorer groups and measuring units.
    pub fn new_project(&self) -> App {
        let mut app = App::default();
        app.take_window_settings(self);
        app.tab = self.tab;
        app.show_layers = self.show_layers;
        app.show_properties = self.show_properties;
        app.explorer_open = self.explorer_open;
        app.measure.units = self.measure.units.clone();
        // how the 3D view draws is set for the app, not for a project
        (app.ambient, app.grid_heads_hidden, app.grid_dims, app.levels_3d) = (self.ambient, self.grid_heads_hidden, self.grid_dims, self.levels_3d);
        app.zero_cube_new = self.zero_cube_new;
        app.gizmo_parts = self.gizmo_parts;
        app.sun = self.sun;
        app.front_cut = self.front_cut;
        app.thin_lines = self.thin_lines;
        app.point_size = self.point_size;
        app.cloud_depth = self.cloud_depth;
        app.cloud_color = self.cloud_color;
        #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
        {
            app.cloud.settings = self.cloud.settings;
        }
        app
    }

    /// What belongs to the window, not to a project, from the project shown before: the theme,
    /// the viewport's size and place, touch input and the remote control.
    pub fn take_window_settings(&mut self, from: &App) {
        self.annotates = from.annotates;
        self.theme = from.theme;
        self.viewport_size = from.viewport_size;
        self.viewport_origin = from.viewport_origin;
        self.fingers = from.fingers;
        self.remote.enabled = from.remote.enabled;
        (self.crew.on, self.crew.agents, self.crew.seconds, self.crew.orbit) = (from.crew.on, from.crew.agents.clone(), from.crew.seconds, from.crew.orbit);
        self.mouse_buttons = from.mouse_buttons;
    }

    /// Whether this project has a model or is loading one: a new file then opens in a tab of its
    /// own.
    pub fn busy(&self) -> bool {
        self.model.is_some() || matches!(self.status, Status::Loading { .. })
    }
}

/// What is shown, as undo keeps it: the elements hidden with Hide or Isolate, every layer's
/// switch, and per model its switch and its own layer switches, and the steps on the points of a
/// cloud.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewState {
    pub hidden: Arc<UnitKeySet>,
    pub layers: Vec<bool>,
    pub models: Vec<(bool, Vec<bool>)>,
    /// How many steps on the points of a cloud were taken (deleting, moving, scaling).
    pub cloud: usize,
}
