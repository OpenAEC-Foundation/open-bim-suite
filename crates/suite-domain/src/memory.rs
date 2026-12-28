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

/// macOS says it through `vm_stat`: the pages that are free, and those it gives up when asked.
#[cfg(target_os = "macos")]
pub fn available_bytes() -> Option<u64> {
    let said = std::process::Command::new("/usr/bin/vm_stat").output().ok()?;
    vm_stat_bytes(&String::from_utf8_lossy(&said.stdout))
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn available_bytes() -> Option<u64> {
    None
}

/// The bytes that can be given out by what `vm_stat` prints: the size of a page in its first
/// line, and counts of pages under it. What is inactive or speculative is let go for others.
#[cfg(any(target_os = "macos", test))]
fn vm_stat_bytes(text: &str) -> Option<u64> {
    let page: u64 = text.lines().next()?.split("page size of ").nth(1)?.split_whitespace().next()?.parse().ok()?;
    let pages = |name: &str| text.lines().find_map(|l| l.strip_prefix(name)?.trim().trim_end_matches('.').parse::<u64>().ok());
    let free = pages("Pages free:")?;
    let given_up: u64 = ["Pages inactive:", "Pages speculative:", "Pages purgeable:"].into_iter().filter_map(pages).sum();
    Some((free + given_up) * page)
}

/// A run that would need more memory than there is: what it needs and what is free (bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortage {
    pub needs: u64,
    pub free: u64,
}

impl Shortage {
    /// Both in gigabytes, to say.
    pub fn gigabytes(self) -> (f64, f64) {
        (self.needs as f64 / 1e9, self.free as f64 / 1e9)
    }
}

/// Whether a run that needs `needs` bytes would run out of memory, with `free` bytes left
/// (`None`: unknown, then it may try).
pub fn shortage_of(needs: u64, free: Option<u64>) -> Option<Shortage> {
    free.filter(|&free| needs > free).map(|free| Shortage { needs, free })
}

/// As [`shortage_of`], with what the system has free now. Asked before a large run, which can
/// then say so instead of ending the program on a failed allocation.
pub fn shortage(needs: u64) -> Option<Shortage> {
    // what is small is not worth asking for
    if needs < 64_000_000 { None } else { shortage_of(needs, available_bytes()) }
}

/// Under this much free memory the person is told, before something that needs more ends the
/// program; and above this much again, it may be told once more.
pub const LOW: u64 = 500_000_000;
const ENOUGH: u64 = 1_000_000_000;

/// Watches the free memory: says it once when little is left, and not again until there was
/// enough in between.
#[derive(Debug, Default)]
pub struct Watch {
    told: bool,
}

impl Watch {
    /// Whether to say now that `free` bytes is little.
    pub fn low(&mut self, free: Option<u64>) -> bool {
        match free {
            Some(free) if free < LOW => !std::mem::replace(&mut self.told, true),
            Some(free) if free > ENOUGH => {
                self.told = false;
                false
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn little_memory_is_said_once_until_there_was_enough_again() {
        let mut watch = Watch::default();
        assert!(!watch.low(None) && !watch.low(Some(4_000_000_000)));
        assert!(watch.low(Some(400_000_000)));
        // it stays low, and goes a little up and down
        assert!(!watch.low(Some(300_000_000)) && !watch.low(Some(700_000_000)) && !watch.low(Some(400_000_000)));
        assert!(!watch.low(Some(2_000_000_000)));
        assert!(watch.low(Some(400_000_000)));
    }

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
        if cfg!(any(windows, target_os = "linux", target_os = "macos")) {
            assert!(available_bytes().is_some_and(|b| b > 0));
        }
    }

    #[test]
    fn what_vm_stat_prints_is_read() {
        let said = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free:                               100.\nPages active:                             900.\nPages inactive:                           50.\nPages speculative:                        6.\nPages throttled:                          0.\nPages purgeable:                          4.\n";
        assert_eq!(vm_stat_bytes(said), Some(160 * 16384));
        assert_eq!(vm_stat_bytes("something else"), None);
    }

    #[test]
    fn a_run_that_does_not_fit_is_known_before_it_starts() {
        assert_eq!(shortage_of(100, Some(200)), None);
        assert_eq!(shortage_of(200, Some(100)), Some(Shortage { needs: 200, free: 100 }));
        assert_eq!(shortage_of(u64::MAX, None), None, "nothing known: it may try");
        assert!(shortage(u64::MAX).is_some() || available_bytes().is_none());
    }
}
