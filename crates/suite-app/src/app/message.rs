use super::*;

/// What the panel of a picked label changes of it.
#[derive(Debug, Clone, PartialEq)]
pub enum LabelChange {
    /// Its label type, by name.
    Type(String),
    /// The way it stands (radians); none: as its type has it.
    Turn(Option<f64>),
    /// With or without a leader; none: as its type has it.
    Leader(Option<bool>),
    /// With a leader that ends at this place of the view (model metres).
    Point([f64; 2]),
    /// Back where its type puts it.
    Home,
    /// A value of its element, while it is typed and when it is given.
    Typing(crate::document::LabelField, String),
    Value(crate::document::LabelField, String),
    Remove,
}

#[derive(Debug, Clone)]
pub enum Message {
    OpenDialog,
    /// Choose a model kept as a folder (a Tekla model folder, an Allplan project) to open.
    OpenFolderDialog,
    AddDialog,
    Open(PathBuf),
    /// Save where it was saved last, else ask where (Save as, or Save project with more models).
    Save,
    /// A file dropped on the window: added to the model that is open, else opened (a project
    /// opens as itself).
    Dropped(PathBuf),
    Picked(Option<loaders::Source>),
    AddPicked(Option<loaders::Source>),
    /// Several files to add at once: read one after the other, shown together.
    AddSeveral(Vec<loaders::Source>),
    /// Stop the load that runs, and leave the files that wait for it: those that are in stay.
    CancelLoad,
    ModelVisible(usize, bool),
    /// Pick a model in the explorer (its project data show); picked already: fold or unfold it.
    PickModel(usize),
    /// Move the picked model by two points picked in the 3D view: from, then to.
    MoveModelByPoints,
    /// The picked model laid on others by two pairs of points: moved and turned.
    AlignModelByPairs,
    /// A new revision of the picked model's file to load in its place.
    ReplaceModelDialog,
    ReplacePicked(Option<loaders::Source>),
    /// The window has the user again: were the files of the open models written since?
    LookAtFiles,
    /// Reads the file of a model again, as it is now.
    RereadModel(usize),
    /// Open or close a folder of views in the explorer (by its path).
    ToggleFolder(String),
    /// Order the views of the files in the explorer: see [`App::view_order`].
    ViewOrder(Option<String>),
    /// The place of the picked model or of its zero point, typed in.
    Origin(origin::Message),
    /// The GIS tab: a place searched or chosen, the surroundings fetched.
    Gis(crate::app::kinds::site::gis::Message),
    /// The Frames tab of the right pane.
    Frames(crate::app::common::frames::Message),
    /// Lay a view (by path) in the 3D view in full, or take it out again.
    ProjectView(Arc<str>),
    Loaded(Result<Arc<Model>, String>),
    SaveDialog,
    #[cfg(not(target_arch = "wasm32"))]
    SourceArchive { extract: bool },
    #[cfg(not(target_arch = "wasm32"))]
    SourceFinished(Option<Result<PathBuf, String>>),
    /// File > Export IFC 4x3: ask where, then save the model as a `.ifc` in that schema.
    SaveIfcDialog(export::IfcSchema),
    SavePicked(Option<PathBuf>),
    /// Save the set-up of the session as a project file: asks where.
    SaveProjectDialog,
    SaveProjectPicked(Option<PathBuf>),
    /// The film of how the model is built: asking where to write it, where that is, and what
    /// came of it (what was written, or why not).
    BuildFilmDialog,
    BuildFilmPicked(Option<PathBuf>),
    BuildFilmDone(Result<(PathBuf, String), String>),
    /// A still of the model as the view shows it, rendered by Blender: asking where to write it
    /// and where that is (its outcome comes as that of the film does).
    RenderDialog,
    RenderPicked(Option<PathBuf>),
    /// A save finished: the file written and how long it took, or the error.
    Saved(Result<(PathBuf, f32), String>),
    /// Lets Blender in the environment render the file opened from Docs (the web app); and its
    /// answer, the name of the picture.
    BlenderRender,
    BlenderRendered(Result<String, String>),
    Mode(RenderMode),
    ToggleGrid,
    ToggleFlipUp,
    Theme(ThemeKind),
    Tab(RibbonTab),
    Preset(ViewPreset),
    Ortho(bool),
    Fit,
    NavigateSheet { zoom: f64, pan: [f64; 2] },
    ToggleLayersPanel,
    TogglePropertiesPanel,
    Layer(usize, bool),
    AllLayers(bool),
    /// Open or close a group of layers in the explorer (see [`LAYER_GROUP`]).
    ToggleLayerGroup(String),
    /// Show or hide every layer of a group.
    LayerGroup(String, bool),
    /// The elements of a class shown or not in the view whose look the right pane has.
    ClassShown(String, bool),
    LayerFilter(String),
    /// Show a tab of the right pane.
    SideTab(SideTab),
    /// What the Layers tab's search field holds.
    LayersQuery(String),
    /// A value given in the right pane's View section: used at once.
    ViewField(ViewField, String),
    /// Typed in a field there: a scale, a height or a depth waits until the field is done or left.
    ViewTyping(ViewField, String),
    /// The colour typed for a value of the colour scheme of a floor plan (its path).
    SchemeColour(Arc<str>, String, String),
    PileLegendField(Arc<str>, crate::document::PileLegendField, String),
    /// Enter in a field of the View section, or it is left: what waits is used, and the field
    /// shows the value in use again.
    ViewFieldDone,
    /// Escape in such a field: what waits is dropped.
    ViewFieldDrop,
    /// Tab in such a field (`true`: with Shift): what waits is used, and the focus goes on to the
    /// next field, or back.
    ViewFieldTab(bool),
    /// The kind of drawing picked for the view the right pane shows: a key of the drawing
    /// standard.
    ViewKind(String),
    /// The drawing set the plan the right pane shows follows (none: no set), when its rules are
    /// applied, and an application now.
    ViewDrawingSet(Option<String>),
    /// The selected slab becomes a floor, a roof or a ceiling: the same element, another class.
    SlabRole(bim_core::SlabRole),
    /// The selected wall reaches up to the underside of the roof or floor above it (true), or
    /// stops being held to it.
    AttachTop(bool),
    /// The selected wall stands on the floor or roof below it, or is let go of it.
    AttachBase(bool),
    ViewAnnotateMode(crate::document::AnnotateMode),
    ViewAnnotateNow,
    ViewDiscipline(Option<bim_library::drawing::Discipline>),
    /// The drawing template (its key) the view the right pane shows follows, or none.
    ViewTemplateFollow(Option<String>),
    /// The scale picked for that view in its own tab (1 : this).
    ViewScale(u32),
    /// Open the fields of that view's kind of drawing under its own, or close them.
    ViewKindEdit(bool),
    Navigate(Navigate),
    Cube(CubeEvent),
    /// Show a view saved in the file.
    ApplyView(usize),
    ToggleGrids,
    /// Open or close an explorer group (0 views, 1 rooms, 2 layers, 3 schedules, 4 sheets).
    ToggleExplorer(usize),
    ToggleViewGroup(&'static str),
    /// Show a tab of the explorer.
    ExplorerTab(ExplorerTab),
    /// The tree of the elements of every open model.
    ElementTree(crate::app::common::element_tree::TreeMessage),
    /// The Library tab.
    Library(crate::app::kinds::library::explorer_tab::LibraryMessage),
    /// Docs: the documents of the project folder.
    Docs(crate::app::kinds::docs::base::DocsMessage),
    /// Facility management (see `fm`).
    Fm(crate::app::kinds::fm::Event),
    /// Library, the product: the source or the country to show.
    Libraries(crate::app::kinds::library::base::LibrariesMessage),
    /// The drawing standard on the Library page: picking and setting its kinds and settings.
    Standard(crate::app::kinds::library::standards::StandardMessage),
    /// The build-ups of the project on the Library page: picking and editing one.
    BuildUp(crate::app::kinds::library::buildups::BuildUpMessage),
    /// The materials of the project on the Library page: picking and editing one.
    Material(crate::app::kinds::library::materials::MaterialMessage),
    /// The price of the type picked in the project, and the catalogue of prices.
    Price(crate::app::kinds::library::prices::PriceMessage),
    /// The property sets of a type or a material of the project's library.
    Sets(crate::app::kinds::library::sets::SetsMessage),
    Code(crate::app::kinds::library::codes::CodeMessage),
    Object(crate::app::kinds::library::objects::ObjectMessage),
    Connection(crate::app::kinds::library::connections::ConnectionMessage),
    Service(crate::app::kinds::library::services::ServiceMessage),
    /// The selected join takes the type of the project's library with this key.
    JoinType(String),
    Online(crate::app::kinds::library::online::OnlineMessage),
    DrawingSet(crate::app::kinds::library::drawing_sets::DrawingSetMessage),
    ViewTemplate(crate::app::kinds::library::view_templates::ViewTemplateMessage),
    House(crate::app::kinds::library::house::HouseMessage),
    /// The linear types of the project on the Library page: picking one and editing its profile.
    Profile(crate::app::kinds::library::profiles::ProfileMessage),
    /// The system types of the project on the Library page: picking one and editing its parts.
    SystemType(crate::app::kinds::library::systems::SystemMessage),
    #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
    Collab(crate::app::kinds::validator::events::Event),
    #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
    Pointcloud(crate::app::kinds::pointcloud::base::Event),
    /// Open the form of a new level, named after this word ("Level") and a number.
    NewLevel(&'static str),
    LevelName(String),
    LevelElevation(String),
    /// The height of the project's zero level above NAP, as typed (empty: not known).
    ReferenceHeight(String),
    /// Where the ground round the building lies against the zero level, as typed.
    GroundHeight(String),
    /// Show levels relative to the project zero, to NAP or both.
    LevelBasis(bim_core::LevelBasis),
    /// Add the level of the form.
    AddLevel,
    CancelLevel,
    /// Remove an added level (its IfcX path).
    RemoveLevel(Arc<str>),
    /// Make a floor plan of a level (its path) and show it.
    NewPlan(Arc<str>),
    /// Make a plan of a kind of a level (its path), named with the word after the level, and
    /// show it.
    NewPlanOf(Arc<str>, crate::document::PlanKind, &'static str),
    /// List the levels under a kind of plan in the Views tab, to make one of (`None`: close).
    PickLevelFor(Option<crate::document::PlanKind>),
    /// Show a view of the document (its path) in its tab.
    OpenPlan(Arc<str>),
    RemovePlan(Arc<str>),
    /// Make a 3D view of what the 3D tab shows, named with this and a number, and show it.
    NewView3d(&'static str),
    RemoveView3d(Arc<str>),
    /// Make a sheet of the document, named this, and show it.
    NewSheet(&'static str),
    /// Lay the views of a sheet (its path) out: one scale, in rows, centred.
    ArrangeSheet(Arc<str>),
    /// Put the views on no sheet on new sheets, named for floor plans and for sections.
    FillSheets([&'static str; 2]),
    /// Show a sheet of the document (its path) in its tab.
    OpenDocSheet(Arc<str>),
    /// Shows every sheet of the document in one tab, one under the other.
    ShowBooklet,
    /// Writes every sheet of the document as one PDF, a page per sheet.
    ExportBooklet,
    #[cfg(not(target_arch = "wasm32"))]
    ExportBookletTo(PathBuf, bool),
    #[cfg(not(target_arch = "wasm32"))]
    ExportStairTo(PathBuf, bool),
    /// The dialog that exports a series of sheets at once.
    SheetExport(sheet_export::Event),
    /// A file per sheet written: the folder, how many, how long it took.
    SheetsExported(Option<Result<(PathBuf, usize, f32), String>>),
    /// The modelled elements as one STEP file of their exact solids.
    ExportStep,
    /// Asks where to write the analysis model of the modelled beams and columns, and writes it.
    ExportAnalysis,
    RemoveSheet(Arc<str>),
    /// Place a floor plan on a sheet: sheet, plan.
    PlaceOnSheet(Arc<str>, Arc<str>),
    /// Move a placed view: sheet, its index on the sheet, its new middle (paper metres).
    MoveOnSheet(Arc<str>, usize, [f64; 2]),
    /// The same while it is dragged: one for every move of the pointer, one step together.
    DragOnSheet(Arc<str>, usize, [f64; 2]),
    /// Move the title of a placed view: sheet, the view's index on it, how far from its place
    /// under the view (paper metres).
    MoveTitle(Arc<str>, usize, [f64; 2]),
    /// Give the title of a placed view a type, by name.
    SetTitleType(Arc<str>, usize, String),
    /// Switch the dimension tool of the sheets on or off.
    DimensionTool(bool),
    /// Switch the label tool of a floor plan on (labelling one element, or `true`: all of its kind in
    /// the view) or off; the same mode again switches it off.
    LabelTool(Option<bool>),
    /// The label type the tool makes.
    LabelType(String),
    /// A click of the label tool at a point of a floor plan (model x, y).
    LabelAt(Arc<str>, [f64; 2]),
    /// Change label `index` of a floor plan.
    ChangeLabel(Arc<str>, usize, LabelChange),
    /// Changes a label type (its name): every label of it follows.
    EditLabelType(String, crate::app::drawings::label_types::LabelTypeChange),
    /// A key that walks through the model went down or up (W, A, S, D; Q and E down and up),
    /// `fast` with Shift: the camera moves every frame while one is held (`app::walk`).
    WalkKey { key: char, down: bool, fast: bool },
    /// Every walking key let go (the window lost the keyboard).
    WalkStop,
    /// Ctrl, Shift or Alt went down or up: a row clicked with Ctrl or Shift adds to the selection.
    Modifiers(keyboard::Modifiers),
    /// A view's tab draws it as on a sheet, or over the model.
    DrawingOnPaper(bool),
    /// Crop a floor plan (its path) to a rectangle in plan, or show all of it (`None`).
    CropPlan(Arc<str>, Option<([f64; 2], [f64; 2])>),
    /// Pick a placed view or a dimension on the sheet shown (`None`: nothing).
    PickOnSheet(Option<paper::SheetPick>),
    /// Pick all of these on the sheet shown.
    PickAllOnSheet(Vec<paper::SheetPick>),
    /// Move all that is picked on a sheet (its path) by this much (paper metres); while it is
    /// dragged, all of that is one step.
    ShiftPicked(Arc<str>, [f64; 2], bool),
    /// Pressed on a view in the Views list: it can be dragged onto the sheet shown.
    GrabView(Arc<str>),
    /// Let go over a view in the Views list: it opens (a click), unless another was carried.
    ReleaseView(Arc<str>),
    /// A view let go over the sheet shown, at a paper point: placed there, its middle on it.
    DropOnSheet(Arc<str>, [f64; 2]),
    /// The mouse button went up: the view carried, if any, is let go.
    LetGoView,
    /// Switch the text tool on or off.
    NoteTool(bool),
    /// The Level mark tool: a click in a section or an elevation marks the height there.
    LevelTool(bool),
    AddLevelMark(Arc<str>, [f64; 2]),
    /// The Level mark tool says heights on this basis (`None`: the document's).
    SpotBasis(Option<bim_core::LevelBasis>),
    /// A level mark of a view (its index among the view's texts) says its height on this basis.
    LevelMarkBasis(Arc<str>, usize, bim_core::LevelBasis),
    /// Pick the level (its path) whose line or mark was clicked on a section or an elevation
    /// (`None`: let go).
    PickLevel(Option<Arc<str>>),
    /// The distance typed (millimetres) to copy the picked level up or down by.
    LevelCopyText(String),
    /// Copy the picked level by the distance typed.
    LevelCopyApply,
    /// Copy the picked level to the height clicked on a view of its drawing (metres).
    LevelCopyAt(Arc<str>, [f64; 2]),
    /// An end of a level's line on a section was dragged: the view, the level, whether it is the
    /// right end, and where it is along the section.
    LevelEnd(Arc<str>, Arc<str>, bool, f64),
    /// The low end (0) or the high one (1) of the grid lines picked was dragged on a view that says
    /// itself how far they run: the view, the end, and how far along them (metres).
    GridRun(Arc<str>, usize, f64),
    /// Where the grid lines picked have their bubble on the view shown: at the low end, at the high
    /// one.
    GridRunHeads([bool; 2]),
    /// A level reaches as far as the building again.
    LevelAreaReset(Arc<str>),
    /// Let go of the copy of a level under way.
    LevelCopyCancel,
    /// The wording typed for the next text, or for the picked one.
    NoteText(String),
    /// Type into a text of the view shown where it stands (its index): a double click on it.
    EditNote(usize),
    /// The text typed into where it stands is done: Enter.
    NoteEditDone,
    /// Put a text on a view: the view, the point of its drawing, the wording.
    AddNote(Arc<str>, [f64; 2], String),
    /// Move a view's text (its index) to a point of its drawing.
    MoveNote(Arc<str>, usize, [f64; 2]),
    /// A text or label of a view turned about its point: the way it stands now (radians).
    TurnNote(Arc<str>, usize, f64),
    ShiftMark(Arc<str>, marks::MarkPick, [f64; 2]),
    /// A drawing tool on (or off): lines, rectangles and circles drawn on the view shown.
    DrawTool(Option<marks::DrawKind>),
    /// Typed to find a component of the library to place.
    ComponentFind(String),
    /// Lines drawn on a view (its own points).
    AddLines(Arc<str>, Vec<[[f64; 2]; 2]>),
    /// What a drawing tool drew on a view: its lines, one shape together.
    AddShape(Arc<str>, marks::DrawKind, Vec<[[f64; 2]; 2]>),
    /// A sign's tool was clicked on a view, at these points of its drawing.
    AddSign(Arc<str>, crate::signs::place::SignKind, Vec<[f64; 2]>),
    /// One leader more for the text picked.
    AddLeader,
    /// A view of what the picked detail frame of the view shown stands round, larger.
    MakeDetail,
    /// A view that shows nothing of the model, to draw on, called this; with the table of lap
    /// lengths of reinforcement on it.
    NewEmptyView(&'static str, bool),
    /// Typed or switched for how a view looks (its path).
    ViewLook(Arc<str>, crate::drawing::view_look::Field, String),
    /// The class of elements whose look in a view is set; empty: none.
    ViewLookClass(String),
    /// The type of that class whose look is set; empty: the class as a whole.
    ViewLookType(String),
    /// Typed for a size of the type of the picked dimension (millimetres on paper).
    DimensionSize(crate::app::drawings::view_looks::DimensionSize, String),
    /// Typed for how far a figure of a dimension of a view (the dimension, the figure) stands
    /// from the middle of what it measures, along the line, in millimetres on paper.
    FigureShift(Arc<str>, usize, usize, String),
    /// Typed for where a view (its place among the sheet's) stands on a sheet, in millimetres
    /// from the lower left corner: across, or up.
    PlacedTyped(Arc<str>, usize, bool, String),
    /// Pick a dimension or text on the view shown in its tab (`None`: nothing).
    PickMark(Option<marks::MarkPick>),
    /// Picks in the model at this point of the viewport, under the marks of the drawing there.
    PickUnder { x: f32, y: f32, width: f32, height: f32 },
    /// What is picked on a view, or one point of it, was dragged this far (metres of the drawing).
    DragMark(Arc<str>, marks::MarkPick, Option<usize>, [f64; 2]),
    /// A drag that changed something at every move ended: the next one is a step of its own.
    DragDone,
    /// Typed for the sign or the filled region picked.
    TypeMark(crate::signs::edit::Field, String),
    /// Remove what is picked on the view shown in its tab.
    RemoveMark,
    /// The shape picked on the floor plan shown becomes loose lines.
    ExplodeDrawn,
    /// Makes one line or polyline of the lines picked on the drawing shown.
    JoinDrawn,
    /// Select all, cut, copy, paste, group, or the search of texts.
    ClipEdit(crate::app::drawings::clip_edit::ClipEdit),
    /// Offset on or off, and the distance typed for it.
    OffsetTool,
    OffsetText(String),
    /// Trim, Extend, Fillet or Chamfer on or off, and the size typed for it.
    PairEdit(drawn_edit::PairKind),
    PairSize(String),
    /// Put the picked dimension on the other side of what it measures.
    FlipDimension,
    /// The line of a dimension of a view moves by this; what it measures stays.
    ShiftDimensionLine(Arc<str>, usize, [f64; 2]),
    /// A point a dimension of a view measures (its place among them) goes there.
    MoveDimensionReference(Arc<str>, usize, usize, [f64; 2]),
    /// A dimension of a view holds on to the model where its points lie, or lets go of it.
    HoldDimension(Arc<str>, usize, bool),
    /// Dimension of a view: divide equally (true) or locked (false), or no longer when it is.
    KeepDimension(Arc<str>, usize, bool),
    ArmDimensionReference(Option<(Arc<str>, usize)>),
    InsertDimensionReference(Arc<str>, usize, [f64; 2]),
    RemoveDimensionReference(Arc<str>, usize, usize),
    AddChainTotal(Arc<str>, usize),
    /// The type of the picked dimension changes.
    DimensionLook(marks::LookEdit),
    /// The name typed for the type of the picked dimension, and Enter there.
    DimensionTypeName(String),
    DimensionTypeNameApply,
    /// Give a view (its path) its standard dimensions.
    StandardDimensions(Arc<str>),
    /// Lay a drawing on a level (its path): asks for the file.
    AddUnderlay(Arc<str>),
    /// Insert: ask for an image to lay on the floor plan shown, or a drawing for under its level.
    InsertImage,
    /// The image picked was read: the floor plan it goes on and its bytes.
    ImageRead(Arc<str>, Vec<u8>),
    /// Image `k` of a floor plan lies in this rectangle now: dragged, or sized by a corner.
    PlaceImage(Arc<str>, usize, [[f64; 2]; 2]),
    /// A drawing (its name) read to lay on a level (its path): its lines and how many entities it
    /// left out, or why not.
    UnderlayRead(Arc<str>, String, underlays::UnderlayRead),
    /// Switch an underlay (its index) on or off.
    ToggleUnderlay(usize),
    /// Take an underlay (its index) away.
    RemoveUnderlay(usize),
    /// Lay a PDF underlay (its index) at the next scale.
    UnderlayScale(usize),
    /// Show the views in the 3D view on their planes, or not.
    ToggleViewsIn3d,
    /// Ambient shadows in the 3D view on or off.
    ToggleAmbient,
    /// The sun of the 3D view with its shadows on or off, its day of the year, and its time
    /// (minutes from midnight).
    ToggleSun,
    SunDay(u16),
    SunTime(u16),
    /// What a drag with each mouse button does in the viewport.
    MouseButtons(crate::viewport::MouseButtons),
    /// The setting of what W, A, S and D do in the 3D view.
    KeyNavigation(walk::KeyNavigation),
    /// Colour the points of the clouds another way.
    CloudColor(crate::cloud_color::CloudColor),
    /// Colour the mesh of a simulation file by another field, or show another time step.
    Field(fields::FieldChange),
    /// Shade the points of a cloud by depth, or not.
    ToggleCloudDepth,
    /// What of a structural analysis model's loads and results is drawn.
    Analysis(crate::structural::diagrams::Change),
    /// Typed in the scale field of the Analysis section, and Enter there.
    AnalysisScale(String),
    AnalysisScaleDone,
    ToggleGridHeadsHidden,
    ToggleGridDims,
    /// Crop the view shown to its frame, or show all of it again.
    ToggleCropView,
    /// The frame of the view's crop stands in its tab, or not.
    ToggleCropShown,
    /// The view shown cropped to its frame, or all of it; and its frame shown or not.
    CropView(bool),
    CropRegionShown(bool),
    ToggleLevels3d,
    /// New models start with a cube on the zero point, or without.
    ToggleZeroCubeNew,
    /// The drawings show with thin lines, or with the widths they have on paper.
    ToggleThinLines,
    /// The gizmo of a selection, or a part of it, shows or not.
    ToggleGizmo(crate::app::kinds::modeller::gizmo::GizmoSwitch),
    /// A parallel view cuts the model at the eye, or not.
    ToggleFrontCut,
    /// Open or close the bar's Export button.
    ExportMenu(bool),
    /// Export the drawing of the view or sheet shown in this format.
    ExportDrawing(crate::export::drawing::DrawingFormat),
    /// The drawing was exported (where, in how many seconds), or not; `None`: the dialog was
    /// cancelled.
    Exported(Option<Result<(PathBuf, f32), String>>),
    /// Delete was pressed (not in a text field): remove what is picked, on a sheet or a view.
    DeletePicked,
    DesignatePiles,
    /// The selected piles are columns again.
    ReleasePiles,
    PlacePileLegend(Arc<str>, &'static str),
    /// Place the general notes (named so) on this sheet: what the model is made of, and own lines.
    PlaceGeneralNotes(Arc<str>, &'static str),
    /// Place the schedule of this name on this sheet, as a table that follows it.
    PlaceSchedule(Arc<str>, String),
    /// Line k of the own lines of the general notes (their view) is typed; an empty one goes.
    GeneralNote(Arc<str>, usize, String),
    NewPileSchedule(Arc<str>, &'static str),
    /// Remove what is picked on the sheet shown.
    RemovePicked,
    /// Set the scale of a placed view: sheet, index, 1 : scale.
    SetScale(Arc<str>, usize, f64),
    SetPlacedTitle(Arc<str>, usize, Option<bool>),
    /// Give a sheet another paper (width, height in metres).
    SetPaper(Arc<str>, [f64; 2]),
    SheetField(Arc<str>, bim_library::house::Field, String),
    /// The date, phase, status and names of this sheet on every sheet.
    SheetFieldsEverywhere(Arc<str>),
    /// Type into a field of a sheet's title block, on the sheet itself: all it says is selected.
    TypeTitle(Arc<str>, bim_library::house::Field),
    /// Done typing there: what was typed stays, or (false) the field says again what it did.
    TitleTyped(bool),
    ProjectAddress(String),
    SheetRevision(Arc<str>, usize, bool, String),
    /// The cut height being typed, and its use.
    CutText(String),
    ApplyCut,
    /// Add a dimension to a floor plan: plan, from, to (model x, y).
    AddDimension(Arc<str>, [f64; 2], [f64; 2]),
    /// Show a document tab ([`App::doc_tabs`]).
    SelectTab(usize),
    /// Another open view beside the one shown, or that one alone again (WT).
    TileViews(openaec_ui::Language),
    /// The view beside is worked in from now on: it was clicked.
    WorkBeside,
    /// Close a document tab; the 3D view's stays.
    CloseTab(usize),
    /// Remove a section or elevation (its path).
    RemoveSection(Arc<str>),
    /// Make the four elevations of the model, named so (north, east, south, west).
    MakeElevations([&'static str; 4]),
    /// Makes an isometric view of the model, named with this word, and opens it.
    NewIsometric(&'static str),
    /// Turns an isometric view (its path) so that it looks from this corner (0 to 3).
    IsometricFrom(Arc<str>, usize),
    /// Make a section along a line drawn on a floor plan (plan x, y), named after this word.
    NewSection([f64; 2], [f64; 2], &'static str),
    /// Switch the section tool of the sheets on or off.
    SectionTool(bool),
    /// The two clicks of a camera: where it stands and what it looks at.
    CameraTool(bool),
    /// Makes a view that shows a part of the view shown, with the same marks and look.
    NewDependentView,
    /// Lets a dependent view go on by itself.
    MakeIndependent(Arc<str>),
    /// Open a sheet in its document tab.
    OpenSheet(usize),
    /// A legend or drafting view opened in its tab; what a click picked in the one shown.
    OpenDraft(usize),
    PickDraft(Option<(u64, drafts::DraftPick)>),
    /// Show a sheet's tab (`None`: not a sheet).
    ShowSheet(Option<usize>),
    CloseSheet(usize),
    /// A view on a sheet clicked: show it (index in `Model::views`).
    SheetView(usize),
    /// Open a schedule in its document tab.
    OpenSchedule(usize),
    /// Show a schedule's tab (`None`: the 3D view alone).
    ShowSchedule(Option<usize>),
    CloseSchedule(usize),
    /// The second element selected stays flush with the first; the one selected no longer
    /// follows another.
    TieSelected,
    Untie(bim_core::ElementId),
    /// A side of the walls or slabs selected finished in a material, or left bare.
    PaintSide(bim_core::paint::Side, Option<String>),
    /// The pit of the floor selected.
    Dig(crate::app::kinds::modeller::excavation::DigMessage),
    /// The dormers on the sloping roof selected.
    Dormer(crate::app::kinds::modeller::dormers::DormerMessage),
    /// The building made of the free body selected.
    Massing(crate::app::kinds::modeller::massing::MassMessage),
    /// The drains the slab selected falls to.
    Falls(crate::app::kinds::modeller::falls::FallMessage),
    /// The door, the window or the opening selected goes to the wall clicked next.
    PickWall,
    /// Circuits of the electric installation: of the appliances or the board selected.
    Circuit(crate::app::kinds::modeller::circuits::CircuitMessage),
    /// The phases the project is built in: of the elements selected, of the view shown, or their list.
    Phase(crate::app::common::phases::PhaseMessage),
    /// Makes or changes a schedule put together in the project.
    OwnSchedule(crate::app::common::own_schedules::OwnScheduleMessage),
    /// Writes the schedules to an Excel workbook, asked where.
    ExportSchedules,
    /// Writes the bending schedule as a file for the bending machine, asked where.
    ExportBars,
    /// Details the reinforcement of the project with these rules (concrete, stock length, laps).
    BarRules(bim_core::reinforcement::detailing::Detailing),
    /// Select the elements of a schedule row: schedule, row.
    ScheduleRow(usize, usize),
    ScheduleScroll(scrollable::Viewport),
    /// The schedules of a model (by id), computed.
    Schedules(u64, Vec<crate::model::Schedule>),
    /// The drawings of a model (by its id) are read: they were left for after the model showed.
    Drawings(u64, Box<crate::model::Drawings>),
    /// A view cut ahead (see `precut`): the count of when it was started, its path and its cut.
    CutAhead(u64, String, Option<Arc<crate::drawing::Cut>>),
    /// The cut faces of the section were made (see `caps`): what they were made from, and they.
    CutFaces(Box<Option<caps::CutFacesKey>>, Arc<crate::caps::CutFaces>),
    /// Open the IFC tab (the IFCX file of the model, read again), close it, pick what it shows.
    OpenIfc,
    CloseIfc,
    IfcView(IfcView),
    /// A card of the IFC tab's Cards view moved, folded, pinned, closed, opened or picked.
    IfcCards(ifc_cards::CardEvent),
    IfcScroll(IfcView, scrollable::Viewport),
    /// Pick a node of the IFC tab (its index): its elements are selected.
    IfcPick(u32),
    /// Open or close a row of the IFC tab's tree (its key).
    IfcToggle(String),
    /// The relation the IFC tab's Relations view shows (all: `None`).
    IfcRelation(Option<crate::ifcx_structure::Relation>),
    /// Search the IFC tab; jump to the next (or the previous) line found in its text.
    IfcQuery(String),
    IfcNext(bool),
    ToggleSection,
    ResetSection,
    SectionToSelection,
    ToggleSectionFill,
    Section(SectionEvent),
    /// A face set from the properties pane: axis, min face, percent of the model.
    SectionSlider(usize, bool, f32),
    /// The turn from the properties pane, degrees.
    SectionTurn(f32),
    /// Switch the section plane on (wait for a click on a face) or off.
    TogglePlane,
    /// Cut away the other side of the section plane.
    FlipPlane,
    /// Move the section plane along its normal (world units).
    PlaneMove(f32),
    /// The section plane from the properties pane: percent between its extremes.
    PlaneSlider(f32),
    /// Switch the exploded view on or off.
    ToggleExplode,
    ExplodeMode(ExplodeMode),
    /// An axis of the exploded view: axis, percent.
    Explode(usize, f32),
    /// All axes of the exploded view back to 0 %.
    ResetExplode,
    /// Switch a measure tool on, or off when it is on.
    Measure(Tool),
    /// Enter: close the polygon being measured.
    MeasureFinish,
    /// The edges of layers, built in the background for snapping.
    MeasureEdges(crate::measure::Edges),
    /// A structural hover grid built off the UI thread (`None`: the build was dropped).
    StructuralGrid(Option<structural::BuiltGrid>),
    MeasureDelete(usize),
    DeleteDimension3d(usize),
    /// The text the next remark in the model gets.
    MeasureNote(String),
    MeasureClear,
    MeasureLength(LengthUnit),
    MeasureArea(AreaUnit),
    MeasureVolume(VolumeUnit),
    /// Decimals shown for a category.
    MeasureDecimals(Category, u8),
    /// Go back to the visibility before the last change (layers, models, hidden elements).
    Undo,
    Redo,
    /// Select every element whose property (key, value) has this value.
    SelectWhere(String, String),
    /// Select everything on the layers the selection touches.
    SelectLayerOfSelection,
    /// Select the windows, doors and curtain walls of the opened files.
    SelectFrames,
    /// Take the selected frames (or all of them) over as a model of their own.
    TakeFramesOver,
    /// Hide the selected elements; the selection empties.
    HideSelection,
    /// Hide every element but the selected ones.
    IsolateSelection,
    /// Show every element that Hide or Isolate hid.
    ShowAllElements,
    /// Reveal hidden elements on or off: what is hidden shows in one colour, the rest faint.
    ToggleRevealHidden,
    /// The selected elements show again in the view (while hidden ones are revealed).
    UnhideSelection,
    /// An item of the right-click menu; the menu closes.
    ContextMenu(MenuItem),
    /// A click beside the right-click menu: it closes.
    CloseContextMenu,
    /// Esc: stop placing the section plane, else stop modelling or measuring, else clear the
    /// selection.
    Escape,
    /// Start an empty model to model in, its first level named so.
    NewModel(&'static str),
    /// Build editable elements from a reference survey.
    TraceDialog,
    TraceRead(Vec<u8>),
    DrawingSetDialog,
    DrawingSetRead(Vec<u8>),
    StairDialog(crate::app::kinds::modeller::stair_studio::Action, openaec_ui::Language),
    StairReady(serde_json::Value, openaec_ui::Language),
    StairFailed(String),
    StairSaved(String),
    /// Switch a modelling tool on (what it places named so), or off (`None`).
    ModelTool(Option<(crate::app::kinds::modeller::base::ModelTool, &'static str)>),
    /// Start the linear tool with a kind (and the section of a duct), or stop it when it is on so.
    LinearTool(bim_core::LinearKind, bool),
    /// Join the two linear elements selected (the first is the primary), the joint named so.
    Connect(bim_core::ConnectionKind, &'static str),
    /// Joins the selected members with what they meet, as when they are drawn now.
    JoinAgain,
    /// Join the whole steel frame: the connection that fits wherever its steel members meet and
    /// none joins them yet (see `bim_core::frame_joints`).
    ConnectFrame,
    /// The connectors of the catalogue: their list, and one picked from it.
    Connector(crate::app::kinds::modeller::connectors::ConnectorMessage),
    /// Move, copy, turn or mirror the selected modelled elements with the next clicks.
    Transform(crate::app::kinds::modeller::transform::TransformKind),
    /// Tab: into edit mode on the selected modelled element, or out of it.
    EditMode,
    /// Tab opens a planar profile where available, otherwise the element's regular editor.
    EditProfile,
    MeshCancel,
    MeshPress { x: f32, y: f32, width: f32, height: f32, add: bool },
    /// What the edit overlay reports: a point pressed, dragged, let go.
    Edit(crate::app::kinds::modeller::edit::EditEvent),
    /// The gizmo of a selection: an arrow pressed, dragged or let go.
    Gizmo(crate::app::kinds::modeller::gizmo::GizmoEvent),
    /// A key in edit mode: G grabs, X, Y and Z hold to an axis, A picks every point.
    EditKey(char),
    /// A length typed for the picked dimension, and Enter there: the element its last end holds
    /// on to moves (see `modeller::dim_refs`).
    DimensionValue(String),
    DimensionValueApply,
    /// A section's mark dragged on a floor plan: its place among the document's sections and its
    /// new line.
    SetSectionLine(usize, [f64; 2], [f64; 2]),
    /// The view depth being typed for the picked section, and Enter there.
    SectionDepth(String),
    SectionDepthApply,
    /// The section at this place looks the other way.
    FlipSection(usize),
    /// Goes to the section at this place: its tab opens.
    OpenSection(usize),
    /// What the dimension tool's clicks hold on to: the centre of a wall, its faces, a grid line.
    DimensionReference(crate::app::kinds::modeller::base::DimensionReference),
    /// Enter or the right button: the chain being made is done.
    EndDimensionChain,
    /// The dimension tool measures along the line between its points (aligned), or level and plumb (linear).
    DimensionAligned(bool),
    /// A field of a temporary dimension in the Modeller.
    TempDim(crate::app::kinds::modeller::temp_dims::TempDimMessage),
    /// Cancel in a floor's sketch: it leaves with the floor unchanged.
    SketchCancel,
    /// A tool of the open sketch, from the ribbon: the same tool its two letters take.
    SketchTool(crate::app::kinds::modeller::sketch::SketchTool),
    /// The outline of the one element selected opens as a sketch (the same sketch Tab opens on a floor).
    SketchEdit,
    Reinforcement(crate::app::kinds::modeller::reinforcement::Action),
    /// Shift+C in the Modeller: the 3D cursor goes home.
    Cursor3dHome,
    /// A value given in the selected modelled element's Definition section: used at once.
    ElementField(crate::app::kinds::modeller::element_props::ElementField, String),
    /// Typed in a field there: a size waits until the field is done or left.
    ElementTyping(crate::app::kinds::modeller::element_props::ElementField, String),
    /// Enter in such a field, or it is left: what waits is used, and the field shows the value in
    /// use again.
    ElementFieldDone,
    /// Escape in such a field: what waits is dropped.
    ElementFieldDrop,
    /// Tab in such a field (`true`: with Shift): what waits is used, and the focus goes on to the
    /// next field, or back.
    ElementFieldTab(bool),
    /// A character of the length typed for what a tool draws.
    ToolDigit(char),
    /// Tab while a tool draws: from the distance on to the angle typed beside it.
    ToolTab,
    /// The series field of the picked grid line.
    GridSeries(crate::app::kinds::modeller::grids::SeriesMessage),
    /// All the grid lines of the modelled project are picked.
    GridSelectAll,
    /// The picked grid lines are locked (pinned), or unlocked when all of them are locked.
    GridLock,
    /// New grid lines are locked as they are made, or not.
    GridLockNew(bool),
    /// The length typed for the picked grid lines (metres); Enter sets it.
    GridNameTyped(String),
    GridNameApply,
    GridLength(String),
    GridLengthDone,
    /// How far the picked grid lines bow out (millimetres, 0: straight); Enter sets it.
    GridRise(String),
    GridRiseDone,
    /// The ends (start, end) of the picked grid lines that show no bubble.
    GridBubbles([bool; 2]),
    /// The Grid tool draws curved lines, through a third point, or straight ones.
    GridCurved(bool),
    /// The name typed for the picked grid line; Enter sets it.
    GridName(String),
    GridNameDone,
    /// A tool on the grid of curtain walls: on, or off when it is on.
    CurtainTool(crate::app::kinds::modeller::curtain::CurtainTool),
    /// The line or the member picked of the selected curtain wall: pressed, dragged, its pin clicked.
    CurtainPart(crate::app::kinds::modeller::curtain::PartEvent),
    /// Grid line `index` of the selected curtain wall goes: an upright one (true) or a level one.
    RemoveGridLine(bool, usize),
    /// The selected curtain wall gets its equal grid back.
    EqualGrid,
    /// Select the network of the selected run, fitting or appliance.
    SelectNetwork,
    /// Close the open ends of the selected runs with a cap.
    CapOpenEnds,
    /// Makes a sleeve or an opening wherever the runs selected go through a wall or a floor.
    SleeveRuns,
    /// The line of runs the selected one is part of is drawn again beside itself, at the distance
    /// typed (see `ElementField::Beside`).
    RunBeside,
    /// Gives the runs selected the smallest size of their type in which it flows no faster than
    /// the speed typed.
    SizeRuns,
    /// Gives every terminal and unit selected the smallest type of the library that can carry what
    /// is asked of it.
    TypeByFlow,
    /// Selects everything on the way from the unit to a terminal through the element selected; the
    /// way that loses most of the pressure when there are more.
    SelectRoute,
    /// A schedule of what is lost on the way to every terminal, or (true) in every run.
    PressureSchedule(bool),
    /// A schedule of the pieces the runs of the building services are cut of.
    CuttingList,
    /// The report of the pressure loss, saved where the dialog says.
    PressureReport,
    /// A schedule of what is not right yet in the building services.
    CheckServices,
    /// Colours the ducts and the pipes by what flows through them; none: by their services.
    ColourRuns(Option<crate::app::kinds::modeller::pressure::RunColour>),
    /// Joins the two runs selected, which lie beside each other, by one fitting.
    OffsetRuns,
    /// The Roof tool, named as its roofs are: the Slab tool making a roof, its sketch open.
    RoofTool(&'static str),
    /// The System tool (named) with the types of a group of building systems, or off when it is
    /// on with that group. The curtain wall is a group as the others are.
    SystemTool(bim_library::SystemGroup, &'static str),
    /// The Ramp button: two clicks draw a ramp from the level worked on up to the next.
    RampTool,
    /// The button of a tool that takes its clicks along a path or on a wall: on, or off again.
    PathTool(crate::app::kinds::modeller::base::PathKind),
    /// The Ceiling button: the sketch of a new ceiling, named this.
    CeilingTool(&'static str),
    /// Automatic ceiling on or off: a click in a room gives it a ceiling, named this.
    CeilingRoomTool,
    /// Skirting boards in the room selected, or along the walls selected.
    Skirting,
    /// Split on or off: a click on a wall, a beam or a column cuts it in two there.
    SplitTool,
    /// Match type on or off: the type of the element picked first goes to those picked after it.
    MatchType,
    /// Cut line `k` drawn on a view in two at this point of its drawing.
    SplitLine(Arc<str>, usize, [f64; 2]),
    /// The points of the spline picked on a view were changed: the view and a line of it.
    EditSpline(Arc<str>, usize, crate::document::SplineEdit),
    /// The Driving zone button: sketches the outline of a new driving zone, or stops the sketch.
    ZoneTool,
    /// Draws the face of a free body on the work plane with this tool, or stops it when it is on.
    BodyTool(crate::app::kinds::modeller::sketch::SketchTool),
    /// The body selected follows the cursor up or down until a click, or a height typed.
    PushPull,
    /// The zone picked for the selected pile in its properties: none, or a driving zone.
    PileZone(Option<bim_core::ElementId>),
    /// The service picked for the selected run in its properties: the runs and fittings connected
    /// to it in the same service take it too.
    NetworkService(Option<bim_core::Service>),
    /// The runs selected get the insulation of this type of the library round them, or none.
    InsulateRuns(Option<String>),
    /// The ducts selected get the lining of this type of the library inside them, or none.
    LineRuns(Option<String>),
    /// The runs selected are laid like this: rigid, flexible or provisional.
    LayRuns(bim_core::Laid),
    /// The selected pile is locked to its zone (it takes the zone's values and follows them), or not.
    PileLock(bool),
    /// The piles selected are assigned to the driving zone selected with them.
    AssignToZone,
    /// The angle typed for the picked line of a roof's sketch.
    SketchSlope(String),
    SurfaceEdit(crate::app::kinds::modeller::sketch::SurfaceAction),
    /// The Stair tool's Sketch: opens the sketch of a new stair, or closes it.
    StairSketch,
    /// The angle typed for the turn under way (degrees), and Enter: the turn is made by it.
    TurnTyped(String),
    TurnApply,
    /// A snap switched on or off at the right of the status bar.
    SnapToggle(crate::app::kinds::modeller::snaps::Snap),
    /// An angle step picked at the right of the status bar, and the text typed for one.
    AngleStep(f64),
    AngleStepText(String),
    /// The steps count from the last segment, or from the x axis.
    AngleFromLast,
    /// A button of the status bar: every snap is off for the next click only.
    SnapsOffOnce,
    /// F3: the snaps of objects (ends, middles, grid, lines, crossings, perpendiculars) all off, or
    /// back on as they were.
    SnapsMaster,
    /// Enter or Space with no command running: the command run last, again.
    RepeatCommand,
    /// X or Y typed while a tool draws: the line is held to that axis (again: released).
    ToolAxis(char),
    /// Nothing is picked any more, in the model or on a drawing.
    DropSelection,
    /// The name typed for the space selected, and Enter in its field.
    SpaceName(String),
    SpaceNameDone,
    /// The air the space selected needs, one way (m³/h), as it is typed, and typed out.
    SpaceAir(crate::app::kinds::modeller::spaces::AirWay, String),
    SpaceAirDone,
    /// The zone or the number of people of the space selected, as it is typed, and typed out.
    SpaceSaid(crate::app::kinds::modeller::spaces::SpaceField, String),
    SpaceSaidDone,
    /// What the space selected is for, by its key; empty: not said.
    SpaceUsage(&'static str),
    /// The space selected is heated, or is not.
    SpaceHeated(bool),
    /// Saves the energy model of the rooms where the dialog says.
    EnergyModel,
    /// Something the type selector at the top of the right pane sends.
    TypeSelect(crate::app::kinds::modeller::type_select::TypeSelectMessage),
    /// Something the placement strip over the view sends.
    Place(crate::app::kinds::modeller::placement::PlaceMessage),
    /// Add a door (`true`) or a window to the selected wall.
    AddOpening(bool),
    /// Make the element drawing of the element selected, on a sheet of its own, and show it.
    ElementDrawing(Language),
    /// Make the laying plan of the level of the floor selected, on a sheet of its own, and show it.
    LayingSheet(Language),
    /// Makes the element's drawing on this sheet again from the model.
    RemakeDrawing(Arc<str>, Language),
    /// Something the properties of an opening, or of the door or window it is made for, send.
    Void(crate::app::kinds::modeller::voids::VoidMessage),
    /// Flip each selected member about its own axis: its left side becomes its right.
    FlipMembers,
    /// Give the selected member its reinforcement (true), or take it away.
    Reinforce(bool),
    /// Give the selected wall cages round its openings instead of nets (true), or nets again.
    Cages(bool),
    /// Lay the reinforcement of the selected member as the basket of a pile cap (true), or as a
    /// cage along it.
    Basket(bool),
    /// Give every wall as the selected one the reinforcement it has.
    ReinforceEqual,
    /// Give every element of the type of the selected one that has no reinforcement its own.
    ReinforceType,
    /// Hairpins that tie the selected beams to the slab over them, as loose bars.
    TieToSlab,
    /// Gives every meeting like that of the selected connection what it is.
    JoinAlike,
    /// Change the class of a slab without changing its identity.

    /// Remove an opening (its index) of the selected wall.
    RemoveOpening(usize),
    /// Give an opening (its index) of the selected timber frame its type's framing again.
    ResetOpeningFraming(usize),
    /// Ask for a joint between two prefab units of the selected timber frame, and take one (its
    /// index) back.
    AddBreak,
    RemoveBreak(usize),
    /// An opening more in the selected floor system: rectangular, or round.
    AddRecess(bool),
    SetDivision(bim_core::Division),
    /// The element drawings of the selected system: ask for a folder, then write them there.
    ElementDrawings(openaec_ui::Language),
    /// The same drawings on sheets of the project.
    ElementSheets(openaec_ui::Language),
    /// The whole drawing set of the project's framed building on sheets.
    FramedSet(openaec_ui::Language),
    ElementDrawingsTo(Option<std::path::PathBuf>, openaec_ui::Language),
    /// The rows of an element's top in the Modeller's properties.
    Top(crate::app::kinds::modeller::tops::TopMessage),
    /// A row of the Modeller's model explorer.
    Explorer(crate::app::kinds::modeller::explorer::ExplorerMessage),
    /// A row of the Modeller's project browser.
    Browser(crate::app::kinds::modeller::browser::BrowserMessage),
    /// The form of a level being edited in the Modeller.
    LevelEdit(crate::app::kinds::modeller::levels::LevelEditMessage),
    /// Switch the Modeller's Grid tool on or off.
    GridTool,
    /// Put the cube at the zero point of the project, or select the one that is there.
    ZeroCube,
    /// Switches a reinforcement tool on or off.
    RebarTool(crate::app::kinds::modeller::rebar::RebarTool),
    /// Of area reinforcement.
    Area(crate::app::kinds::modeller::rebar::AreaMessage, openaec_ui::Language),
    /// The cover the Cover tool gives a face, typed in millimetres.
    CoverDepth(String),
    /// The exposure class the Cover tool gives a face; the same again: none.
    CoverClass(String),
    /// The faces of the selected slab or wall get the cover their exposure class asks.
    CoverByClass,
    /// This side of the selected slab or wall has the cover of its sides again.
    CoverSideClear(usize),
    /// The nets of the selected slab or wall get a cover of their own, or lie inside that of
    /// their element again.
    CoverOwn(bool),
    /// The properties the user gave the selected element.
    Facts(crate::app::kinds::modeller::element_props::FactChange),
    /// Takes away one of the selected element's extras (stirrups or bars over a stretch, bars
    /// along a line), or makes it the next of its forms (below or on top, or hairpins).
    ExtraRemove(usize),
    /// Gives the selected member more bars or closer stirrups in the usual place.
    ExtraAdd(crate::app::kinds::modeller::rebar::MemberExtra),
    ExtraForm(usize),
    /// What an extra of the selected element is for.
    ExtraSort(usize, bim_core::reinforcement::BarSort),
    /// What the selected loose bars are for.
    BarSort(bim_core::reinforcement::BarSort),
    /// Gives the selected wall starter bars along its foot, or hairpins over its head.
    AddStarters,
    AddHeadHairpins,
    /// The Modeller's Select tool: every other tool off.
    SelectTool,
    /// A key of the Modeller (see modeller::keys), with the interface language its tools are named in.
    ModelKey(crate::app::kinds::modeller::keys::ModelKey, openaec_ui::Language),
    /// Give the selected join another kind.
    JoinKind(bim_core::ConnectionKind),
    /// Turn the selected join round: its other member runs through.
    SwapJoin,
    /// Give the selected join of planar elements (walls, slabs) another edge finish.
    JoinFinish(bim_core::EdgeFinish),
    /// Give the selected join of walls a gap of this width, or none.
    JoinGap(Option<f64>),
    /// How the one that stops goes into the other, in the selected join of planar elements.
    JoinInto(crate::app::kinds::modeller::element_props::JoinInto),
    /// Give the selected join of planar elements a profile along its edge, or take it away.
    JoinEdge(bool),
    /// Whether the end that stops at a gap is square to its own wall.
    JoinSquareEnd(bool),
    /// The outer layer of the wall that runs through goes round its end.
    JoinWrapped(bool),
    /// Whether the gap of the selected join is filled.
    JoinFilled(bool),
    /// Join the wall and the slab, or the two slabs, selected, the join named so.
    JoinPlanes(&'static str),
    /// Join the three or more walls selected where they meet: the first picked runs through, the
    /// join named so.
    JoinWallsThrough(&'static str),
    /// Join the three or more walls selected, all mitred to the centre.
    JoinWallsMitre(&'static str),
    /// Let a member of the selected join run through.
    JoinThrough(bim_core::ElementId),
    /// Let the selected end plate lie against the web of an I-section (`true`) or on the outermost face.
    JoinOnWeb(bool),
    /// A click on a join's mark: it is selected.
    PickJoin(bim_core::ElementId),
    /// A finger (`true`) or a mouse button (`false`) went down.
    Pressed(bool),
    /// A frame while loading (animates the loading card).
    Tick,
    TakeShot,
    Shot(window::Screenshot),
    /// A command from remote control (the MCP server).
    Remote(crate::app::kinds::remote::base::RemoteCall),
    /// The window captured for a remote `screenshot`.
    RemoteShot(window::Screenshot),
    /// A moment after a modelling command: its work is shown, unless the next one came already.
    ShowWaiting,
    /// The agents seen at work.
    Crew(crate::app::common::crew::CrewMessage),
    ClearMeasurements,
}

impl From<Navigate> for Message {
    fn from(n: Navigate) -> Self {
        Message::Navigate(n)
    }
}

impl From<SectionEvent> for Message {
    fn from(e: SectionEvent) -> Self {
        Message::Section(e)
    }
}

impl From<PlaneMove> for Message {
    fn from(m: PlaneMove) -> Self {
        Message::PlaneMove(m.0)
    }
}

impl From<CubeEvent> for Message {
    fn from(e: CubeEvent) -> Self {
        Message::Cube(e)
    }
}
