
/// What a sync did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Synced {
    /// Issues taken over from the folder (new or newer there) and written to it.
    pub pulled: usize,
    pub pushed: usize,
    /// Issues removed here because another removed them.
    pub removed: usize,
    /// Decisions on clashes taken over and written.
    pub decisions_pulled: usize,
    pub decisions_pushed: usize,
    /// Comments on clashes taken over and written.
    pub comments_pulled: usize,
    pub comments_pushed: usize,
}

impl Synced {
    pub fn nothing(&self) -> bool {
        *self == Synced::default()
    }
}
