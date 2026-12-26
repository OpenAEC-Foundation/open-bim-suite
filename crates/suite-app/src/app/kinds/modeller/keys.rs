
/// A command of the Modeller a key gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelKey {
    Select,
    Wall,
    Slab,
    Column,
    Beam,
    System,
    Object,
    /// IV: what is cast into a concrete element.
    CastIn,
    Door,
    Window,
    Grid,
    Section,
    Dimension,
    /// A text on the drawing shown.
    Text,
    /// Lines, a rectangle or a circle drawn on the view shown.
    DrawLine,
    DrawPolyline,
    DrawRectangle,
    DrawCircle,
    DrawArc,
    DrawEllipse,
    /// Another element like the one selected: its tool, with its type and sizes.
    CreateSimilar,
    /// SA: every element of the types of what is selected, in the whole project.
    SelectInstances,
    /// The type of one element given to others.
    MatchType,
    /// G: grabs the picked points in edit mode, else moves the selection.
    Grab,
    Move,
    Copy,
    Rotate,
    Mirror,
    Align,
    /// AR and RA: a row of copies, and copies about a centre.
    Array,
    ArrayRadial,
    /// RE: larger or smaller about a base point. SP: one element cut in two where it is clicked.
    Scale,
    Split,
    Delete,
    LevelUp,
    LevelDown,
    /// ZA: the whole model in view (Zoom All).
    ZoomAll,
    /// LV: a level mark (a peilmaat) on the drawing shown.
    LevelMark,
    /// LB: a label of the element clicked on the drawing shown.
    Label,
    /// TR and EX: the Edit tools of two lines.
    Trim,
    Extend,
    /// OF: a copy of the line or shape picked, a typed distance aside.
    Offset,
    /// TW: the two walls or beams selected joined with a mitre.
    JoinMitre,
    /// JT: the selected connection gets the type of the library last given to one like it.
    JoinLast,
    /// GP and UG: the selected elements made one group, and a group taken apart.
    Group,
    Ungroup,
    /// WF and SD: the view as a wireframe, or shaded.
    Wireframe,
    Shaded,
}
