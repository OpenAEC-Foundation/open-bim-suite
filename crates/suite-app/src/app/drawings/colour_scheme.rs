//! The colour scheme of a floor plan: its rooms or areas filled by a parameter, with the legend.
//! The document keeps the scheme in the plan's presentation values; what it fills and says is
//! made here from the model whenever the plan is cut, and drawn with the plan's own fills.

use crate::app::App;
use crate::drawing::colour_fill::{self, Of, Scheme};
use std::sync::{Arc, Mutex};

/// The parameters last looked up, for the model (by where it lives and how big it is) and what
/// they were looked up for: the right pane asks for them at every redraw.
static KEYS: Mutex<Option<(usize, usize, usize, Of, Vec<String>)>> = Mutex::new(None);

impl App {
    /// Makes again what a plan's colour scheme fills and says, from the model as it is: nothing
    /// where the plan has no scheme. The legend stands to the right of the drawing, at its top.
    pub(crate) fn refresh_colour_scheme(&mut self, path: &str) {
        let Some(plan) = self.document.plan(path) else { return };
        let Some(scheme) = Scheme::read(&plan.presentation) else {
            if !plan.scheme_fills.is_empty() || !plan.scheme_notes.is_empty() {
                self.document.set_scheme_result(path, Vec::new(), Vec::new());
            }
            return;
        };
        let (Some(model), Some((_, cut))) = (self.model.clone(), self.document.plan_range(plan)) else { return };
        let scale = plan.scale;
        let mut result = colour_fill::colour(&model, &scheme, cut as f32);
        // right of what the drawing shows, from its top
        let mut hi = self.cuts.get(path).and_then(|c| c.extent).map(|(_, hi)| hi.map(f64::from));
        for p in result.fills.iter().flat_map(|f| f.loops.iter().flatten()) {
            let at = hi.get_or_insert(*p);
            *at = [at[0].max(p[0]), at[1].max(p[1])];
        }
        let notes = match hi.filter(|_| !result.rows.is_empty()) {
            Some(hi) => {
                let (swatches, notes) = colour_fill::legend(&scheme, &result.rows, [hi[0] + 0.02 * scale, hi[1]], scale);
                result.fills.extend(swatches);
                notes
            }
            None => Vec::new(),
        };
        self.document.set_scheme_result(path, result.fills, notes);
    }

    /// The parameters the rooms or areas of the model have: what a plan's scheme can colour by.
    pub fn colour_scheme_keys(&self, of: Of) -> Vec<String> {
        let Some(model) = self.model.as_ref() else { return Vec::new() };
        let id = (Arc::as_ptr(model) as usize, model.layers.len(), model.props.len());
        let mut last = KEYS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((a, b, c, o, keys)) = last.as_ref() {
            if (*a, *b, *c) == id && *o == of {
                return keys.clone();
            }
        }
        let keys = colour_fill::keys(model, of);
        *last = Some((id.0, id.1, id.2, of, keys.clone()));
        keys
    }

    /// Colours the rooms of the plan the right pane shows by a parameter; the parameter `by`
    /// empty takes the scheme away.
    pub(crate) fn set_view_colour_by(&mut self, path: &str, by: &str) {
        let of = self.document.colour_scheme(path).map_or(Of::Rooms, |s| s.of);
        let scheme = (!by.trim().is_empty()).then(|| Scheme { of, by: by.trim().to_string() });
        if self.document.set_colour_scheme(path, scheme) {
            self.refresh_colour_scheme(path);
        }
    }

    /// Has the plan's scheme colour its rooms (`areas` false) or its areas.
    pub(crate) fn set_view_colour_of(&mut self, path: &str, areas: bool) {
        let Some(scheme) = self.document.colour_scheme(path) else { return };
        let of = if areas { Of::Areas } else { Of::Rooms };
        if self.document.set_colour_scheme(path, Some(Scheme { of, ..scheme })) {
            self.refresh_colour_scheme(path);
        }
    }
}
