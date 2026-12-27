use bim_core::ElementId;
use glam::DVec3;

impl From<EditEvent> for crate::app::Message {
    fn from(e: EditEvent) -> Self {
        crate::app::Message::Edit(e)
    }
}

/// What the edit overlay reports.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EditEvent {
    /// The button went down on point `index` (`add`: with Ctrl).
    Press { index: usize, add: bool },
    /// The button went down on an arrow of the gizmo at end `index`: the drag is held to `way`.
    PressWay { index: usize, way: DVec3 },
    /// The cursor moved while a point is dragged, to (x, y) in a viewport of width × height.
    Drag { x: f32, y: f32, width: f32, height: f32 },
    /// The button came up after dragging.
    Release,
}

/// Edit mode on a modelled element.
#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    pub mesh: Option<Box<super::mesh_edit::Mesh>>,
    pub element: ElementId,
    /// The picked points (indices into [`edit_points`]).
    pub picked: Vec<usize>,
    pub grab: Option<Grab>,
    /// A drag of a grip, not edit mode: it ends when the move is put down or dropped.
    pub grips: bool,
    /// Opened by a click on an end of the selected element: a click beside its ends leaves.
    pub ends: bool,
}

/// A move under way.
#[derive(Debug, Clone, PartialEq)]
pub struct Grab {
    /// The element's points when the move began (scene coordinates).
    pub from: Vec<DVec3>,
    /// Where the point the cursor holds was when the move began: one of `from`, or a grip's middle.
    pub origin: DVec3,
    /// How far the picked points have moved.
    pub delta: DVec3,
    pub axis: Option<Axis>,
    /// The way the move is held to by an arrow of the gizmo at an end (a unit vector).
    pub way: Option<DVec3>,
    /// Begun with G: it follows the cursor and a click puts it down (a drag ends when the button
    /// comes up).
    pub by_key: bool,
    /// The distance typed for the move (see `modeller::typed_move`); empty: the cursor says.
    pub typed: String,
    pub base: GrabBase,
}

/// What of the points on the move the cursor holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GrabBase {
    /// The point grabbed itself (G, or a drag).
    #[default]
    Point,
    /// A base point that a click is still to say (MV): until then nothing moves.
    Asked,
    /// The base point clicked: the next click says where it goes.
    Clicked,
}

/// An axis a move is held to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}
