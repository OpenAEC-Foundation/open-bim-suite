//! How the Validator's panel is laid out: the part it shows, the part beside it in the right pane,
//! the one under the 3D view, the one in a window of its own, and the heights dragged. Kept between
//! sessions, and under a name for who works in more than one way.

use crate::app::kinds::validator::events::Event;
use crate::app::kinds::validator::collab::State;
use crate::app::kinds::validator::state::Tab;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The parts of the Validator's own panel, in the order of its bar.
pub const PARTS: [Tab; 5] = [Tab::Checks, Tab::Clashes, Tab::Compare, Tab::Colours, Tab::Classes];

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub tab: Tab,
    pub beside: Option<Tab>,
    /// How high the part beside was dragged; none: half the window.
    pub beside_height: Option<f32>,
    /// The part under the 3D view, and how high it was dragged; none: a third of the window.
    pub below: Option<Tab>,
    pub below_height: Option<f32>,
    /// How high the list of models was dragged; none: as many rows as it needs.
    pub models_height: Option<f32>,
    /// The part in a window of its own, for a second screen.
    pub apart: Option<Tab>,
    /// Where that window was last on the screens and how large: left, top, width, height.
    pub apart_at: Option<[f32; 4]>,
}

/// A layout kept under a name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Named {
    pub name: String,
    #[serde(flatten)]
    pub layout: Layout,
}

/// Where a part shows: in the panel, in the right pane beside it, in a pane under the 3D view, or
/// in a window of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Panel,
    Beside,
    Below,
    Apart,
}

/// A window that is folded to the taskbar says it is this far away, or nothing wide.
const FOLDED: f32 = -30_000.0;

impl Layout {
    /// The layout kept in `path`; the usual one when there is none, or none that can be read.
    pub fn load(path: &Path) -> Layout {
        std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        std::fs::write(path, serde_json::to_vec_pretty(self)?)
    }

    /// Whether `other` shows the same parts at the same heights. Where the window of its own
    /// stands does not count: that is dragged about while the layout stays the same.
    pub fn shows_as(&self, other: &Layout) -> bool {
        Layout { apart_at: None, ..*self } == Layout { apart_at: None, ..*other }
    }
}

/// The layouts with a name in `path`; those that cannot be read are left out.
pub fn named_in(path: &Path) -> Vec<Named> {
    let all: Vec<serde_json::Value> = std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    all.into_iter().filter_map(|one| serde_json::from_value(one).ok()).collect()
}

/// Where the Validator keeps the layout of its panel: beside the preferences.
pub fn layout_file() -> Option<PathBuf> {
    // a test starts as a first run: it does not take over what the person set on this machine
    if crate::testing::active() {
        return None;
    }
    Some(crate::ui::host_io::settings_dir()?.join("validator-layout.json"))
}

impl State {
    /// The layout as it is now. (The Collaborator and Take-off show parts of their own over the
    /// same state: those are not where the Validator opens on.)
    pub fn layout(&self) -> Layout {
        Layout {
            tab: if PARTS.contains(&self.tab) { self.tab } else { self.layout_kept.tab },
            beside: self.beside,
            beside_height: self.beside_height,
            below: self.below,
            below_height: self.below_height,
            models_height: self.models_height,
            apart: self.apart,
            apart_at: self.apart_at,
        }
    }

    /// Lays the panel out as `kept` has it.
    pub fn lay_out(&mut self, kept: Layout) {
        let height = |h: Option<f32>| h.filter(|h| h.is_finite() && *h > 0.0);
        self.layout_kept = kept;
        self.tab = kept.tab;
        self.beside = kept.beside.filter(|t| *t != kept.tab);
        self.below = kept.below.filter(|t| *t != kept.tab && Some(*t) != self.beside);
        self.apart = kept.apart.filter(|t| *t != kept.tab && Some(*t) != self.beside && Some(*t) != self.below);
        self.apart_at = kept.apart_at.filter(|at| at.iter().all(|v| v.is_finite()) && at[2] > 0.0 && at[3] > 0.0);
        self.beside_height = height(kept.beside_height);
        self.below_height = height(kept.below_height);
        self.models_height = height(kept.models_height);
    }

    /// Writes the layout when it is another than was kept.
    pub fn keep_layout(&mut self) {
        let now = self.layout();
        if now != self.layout_kept {
            self.layout_kept = now;
            if let Some(Err(e)) = self.layout_path.as_deref().map(|path| now.save(path)) {
                eprintln!("layout: {e}");
            }
        }
    }

    /// The part in the window of its own; none where the app has one window only (a browser).
    pub fn apart_shown(&self) -> Option<Tab> {
        self.apart.filter(|_| self.windows)
    }

    /// Shows `part` in `place` and there alone: a panel that gives its part up takes the one
    /// that was in that place, or the first that shows nowhere.
    pub fn put(&mut self, part: Tab, place: Place) {
        if place != Place::Beside && self.beside == Some(part) {
            self.beside = None;
        }
        if place != Place::Below && self.below == Some(part) {
            self.below = None;
        }
        if place != Place::Apart && self.apart == Some(part) {
            self.apart = None;
        }
        if place != Place::Panel && self.tab == part {
            let free = |t: &Tab| *t != part && Some(*t) != self.beside && Some(*t) != self.below && Some(*t) != self.apart;
            let there = match place {
                Place::Beside => self.beside,
                Place::Below => self.below,
                Place::Panel | Place::Apart => None,
            };
            self.tab = there.filter(|t| PARTS.contains(t)).or_else(|| PARTS.into_iter().find(free)).unwrap_or_default();
        }
        match place {
            Place::Panel => self.tab = part,
            Place::Beside => self.beside = Some(part),
            Place::Below => self.below = Some(part),
            Place::Apart => self.apart = Some(part),
        }
    }

    /// Where a part dragged by its head from `from` comes when it is let go at `at`, a point in
    /// the window it was dragged in: low in the middle of the main window it is under the 3D
    /// view, else over the left half it is the panel's and over the right half beside it, and off
    /// the window it gets one of its own, there. None when it stays where it was.
    pub fn landing(&mut self, from: Place, at: [f32; 2]) -> Option<Place> {
        let [left, top, width, height] = self.window;
        let [mut x, mut y] = at;
        if from == Place::Apart {
            // both windows have their place on the screens
            let [l, t, ..] = self.apart_at?;
            (x, y) = (x + l - left, y + t - top);
        }
        let off = x < 0.0 || y < 0.0 || x > width || y > height;
        // (at the sides the panes reach down to the edge themselves)
        let low = y > height * 0.75 && (width * 0.25..width * 0.75).contains(&x);
        let place = match (off, x < width / 2.0) {
            (true, _) if self.windows => Place::Apart,
            _ if low => Place::Below,
            (_, true) => Place::Panel,
            (_, false) => Place::Beside,
        };
        if place == Place::Apart && from != Place::Apart {
            // its head comes under the pointer
            let [_, _, w, h] = self.apart_at.unwrap_or([0.0, 0.0, 560.0, 800.0]);
            self.apart_at = Some([left + x - 60.0, top + y - 20.0, w, h]);
        }
        Some(place).filter(|p| *p != from)
    }

    /// The window of its own moved or changed size, in the interface's units.
    pub fn apart_moved(&mut self, at: Option<[f32; 2]>, size: Option<[f32; 2]>) {
        let [x, y, w, h] = self.apart_at.unwrap_or([0.0, 0.0, 560.0, 800.0]);
        let [x, y] = at.filter(|at| at[0] > FOLDED).unwrap_or([x, y]);
        let [w, h] = size.filter(|s| s[0] > 0.0 && s[1] > 0.0).unwrap_or([w, h]);
        self.apart_at = Some([x, y, w, h]);
    }

    /// The file of the layouts with a name: beside the one of the layout as it was left.
    fn layouts_path(&self) -> Option<PathBuf> {
        let path = self.layout_path.as_deref()?;
        Some(path.with_file_name(format!("{}s.json", path.file_stem()?.to_str()?)))
    }

    /// Reads the layouts with a name again: another project or window may have added one.
    pub fn read_layouts(&mut self) {
        if let Some(path) = self.layouts_path() {
            self.layouts = named_in(&path);
        }
    }

    /// Changes the layouts with a name and writes them.
    fn change_layouts(&mut self, change: impl FnOnce(&mut Vec<Named>)) {
        self.read_layouts();
        change(&mut self.layouts);
        let written = self.layouts_path().map(|path| std::fs::write(path, serde_json::to_vec_pretty(&self.layouts)?));
        if let Some(Err(e)) = written {
            eprintln!("layouts: {e}");
        }
    }

    /// Keeps the layout as it is now under the name typed; one with that name is replaced.
    fn save_layout(&mut self) {
        let Some(name) = self.layout_name.as_deref().map(str::trim).filter(|n| !n.is_empty()).map(str::to_string) else { return };
        let layout = self.layout();
        self.change_layouts(|all| match all.iter_mut().find(|k| k.name.to_lowercase() == name.to_lowercase()) {
            Some(there) => *there = Named { name, layout },
            None => all.push(Named { name, layout }),
        });
        self.layout_name = None;
    }

    /// The layout with a name that shows what is on the screen now.
    pub fn layout_now(&self) -> Option<usize> {
        let now = self.layout();
        self.layouts.iter().position(|k| k.layout.shows_as(&now))
    }

    /// What an event about the layout does; whether it was one.
    pub fn layout_event(&mut self, event: &Event) -> bool {
        match event {
            Event::Apart(Some(part)) => self.put(*part, Place::Apart),
            Event::Apart(None) => self.apart = None,
            Event::Beside(Some(part)) if *part != self.tab => self.put(*part, Place::Beside),
            Event::Beside(Some(_)) | Event::Beside(None) => self.beside = None,
            Event::Below(Some(part)) if *part != self.tab => self.put(*part, Place::Below),
            Event::Below(Some(_)) | Event::Below(None) => self.below = None,
            Event::PartTo(part, place) => self.put(*part, *place),
            Event::PartDropped(from, part, at) => {
                // (the issues are no part of this panel's own bar)
                if let Some(place) = self.landing(*from, *at).filter(|to| *to != Place::Panel || PARTS.contains(part)) {
                    self.put(*part, place);
                }
            }
            Event::LayoutKept => {}
            Event::LayoutReset => {
                (self.beside, self.beside_height, self.models_height) = (None, None, None);
                (self.below, self.below_height) = (None, None);
                (self.apart, self.apart_at) = (None, None);
            }
            Event::LayoutTyped(name) => {
                self.read_layouts();
                self.layout_name = name.clone();
            }
            Event::LayoutSave => self.save_layout(),
            Event::LayoutPick(name) => {
                if let Some(picked) = self.layouts.iter().find(|k| k.name == *name).map(|k| k.layout) {
                    // (kept as what the panel opens on, by what follows every event)
                    let (was, at) = (self.layout_kept, self.apart_at);
                    self.lay_out(picked);
                    self.layout_kept = was;
                    self.apart_at = self.apart_at.or(at);
                }
            }
            Event::LayoutDelete(name) => self.change_layouts(|all| all.retain(|k| k.name != *name)),
            _ => return false,
        }
        true
    }
}
