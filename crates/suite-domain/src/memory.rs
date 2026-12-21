//! How much memory is left to build with, so that a large project stops with a clear message
//! instead of a failed allocation.

use std::sync::Mutex;

/// The bytes still free to build with: what the system has left now, spent piece by piece.
/// Without a figure for the system (`None`) every request is allowed.
pub struct Budget {
    left: Mutex<Option<u64>>,
}

impl Budget {
    /// A budget of the given bytes (`None`: unknown, nothing is ever refused).
    pub fn of(bytes: Option<u64>) -> Budget {
        Budget { left: Mutex::new(bytes) }
    }

    /// A budget of what the system has free now.
    pub fn free_now() -> Budget {
        Budget::of(available_bytes())
    }

    /// Takes `bytes` from the budget; false, and nothing taken, when that is more than is left.
    pub fn take(&self, bytes: u64) -> bool {
        let mut left = self.left.lock().unwrap_or_else(|e| e.into_inner());
        match left.as_mut() {
            None => true,
            Some(room) if *room >= bytes => {
                *room -= bytes;
                true
            }
            Some(_) => false,
        }
    }

    /// The bytes left, when known.
    pub fn left(&self) -> Option<u64> {
        *self.left.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The most memory that building a mesh of `triangles` triangles takes: three vertices of a
/// position, a normal (3 floats each) and a colour (4 bytes), and the three indices.
pub fn mesh_bytes(triangles: u64) -> u64 {
    triangles * (3 * (12 + 12 + 4) + 3 * 4)
}

/// The memory the system can still give out (bytes), when it can say.
#[cfg(windows)]
pub fn available_bytes() -> Option<u64> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: `status` is a valid, correctly sized structure
    unsafe { GlobalMemoryStatusEx(&mut status).ok()? };
    // what a process can still commit: the free part of physical memory and the page file
    Some(status.ullAvailPageFile)
}

#[cfg(target_os = "linux")]
pub fn available_bytes() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = text.lines().find(|l| l.starts_with("MemAvailable:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn available_bytes() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_budget_refuses_what_does_not_fit_and_keeps_the_rest() {
        let budget = Budget::of(Some(1_000));
        assert!(budget.take(600));
        assert!(!budget.take(500), "more than is left is refused");
        assert_eq!(budget.left(), Some(400), "a refusal takes nothing");
        assert!(budget.take(400));
        assert!(!budget.take(1));
    }

    #[test]
    fn a_budget_without_a_figure_refuses_nothing() {
        assert!(Budget::of(None).take(u64::MAX));
    }

    #[test]
    fn a_mesh_needs_bytes_for_its_vertices_and_indices() {
        assert_eq!(mesh_bytes(0), 0);
        assert_eq!(mesh_bytes(1), 96);
    }

    #[test]
    fn the_system_says_how_much_is_free_where_it_can() {
        if cfg!(any(windows, target_os = "linux")) {
            assert!(available_bytes().is_some_and(|b| b > 0));
        }
    }
}
