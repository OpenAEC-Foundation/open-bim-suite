use glam::DVec3;

/// The 3D cursor: where it is (scene coordinates), whether the user placed it (at home it is no
/// snap point), and whether it moved since a tool last used it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Cursor3d {
    pub at: DVec3,
    pub placed: bool,
    pub fresh: bool,
}
