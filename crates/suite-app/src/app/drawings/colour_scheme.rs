//! The colour scheme of a floor plan: its rooms or areas filled by a parameter, with the legend.
//! The document keeps the scheme in the plan's presentation values; what it fills and says is
//! made here from the model whenever the plan is cut, and drawn with the plan's own fills. The
//! legend stands beside the drawing, or in a view of its own that is put on a sheet anywhere
//! and follows the plan (`colours_of` in its presentation values), or nowhere.

use crate::app::App;
use crate::drawing::colour_fill::{self, Of, Scheme};
use std::sync::{Arc, Mutex};

/// The parameters last looked up, for the model (by where it lives and how big it is), with what
/// they were looked up for: the right pane asks for them at every redraw.
type Known = ((usize, usize, usize), Vec<(Of, Vec<String>)>);
static KEYS: Mutex<Option<Known>> = Mutex::new(None);

/// Where a plan keeps the place of its legend among its presentation values.
const LEGEND: &str = "colour_legend";

impl App {
    /// Makes again what a plan's colour scheme fills and says, from the model as it is: nothing
    /// where the plan has no scheme. The legend stands to the right of the drawing, at its top,
    /// unless it has a view of its own. A legend's own view is filled from its plan.
    pub(crate) fn refresh_colour_scheme(&mut self, path: &str) {
        let Some(plan) = self.document.plan(path) else { return };
        if let Some(of) = plan.presentation["legend"]["colours_of"].as_str().map(String::from) {
            // (cutting the plan comes back here for it)
            self.cut_view(&of);
            return;
        }
        let legends = self.colour_legends(path);
        let Some(scheme) = Scheme::read(&plan.presentation) else {
            self.scheme_rows.remove(path);
            let filled = !plan.scheme_fills.is_empty() || !plan.scheme_notes.is_empty();
            for view in legends.iter().map(String::as_str).chain(filled.then_some(path)) {
                self.document.set_scheme_result(view, Vec::new(), Vec::new());
            }
            return;
        };
        let (Some(model), Some((_, cut))) = (self.model.clone(), self.document.plan_range(plan)) else { return };
        let scale = plan.scale;
        let beside = match plan.presentation[LEGEND].as_str() {
            Some("none") => false,
            Some("own") => legends.is_empty(),
            _ => true,
        };
        let mut result = colour_fill::colour(&model, &scheme, cut as f32);
        self.scheme_rows.insert(path.to_string(), result.rows.clone());
        // right of what the drawing shows, from its top
        let mut hi = self.cuts.get(path).and_then(|c| c.extent).map(|(_, hi)| hi.map(f64::from));
        for p in result.fills.iter().flat_map(|f| f.loops.iter().flatten()) {
            let at = hi.get_or_insert(*p);
            *at = [at[0].max(p[0]), at[1].max(p[1])];
        }
        for legend in legends {
            let Some(view) = self.document.plan(&legend) else { continue };
            let (fills, notes) = if result.rows.is_empty() { Default::default() } else { colour_fill::legend(&scheme, &result.rows, [0.0, 0.0], view.scale) };
            // as large as what it says
            let wide = notes.iter().map(|n| n.at[0] + n.text.chars().count() as f64 * n.size * 0.62 * view.scale).fold(0.1, f64::max);
            let low = fills.iter().flat_map(|f| f.loops.iter().flatten()).map(|p| p[1]).fold(-0.1, f64::min);
            let crop = Some(([0.0, low - 0.002 * view.scale], [wide, 0.0]));
            if view.crop != crop {
                self.document.set_crop(&legend, crop);
            }
            self.document.set_scheme_result(&legend, fills, notes);
        }
        let notes = match hi.filter(|_| beside && !result.rows.is_empty()) {
            Some(hi) => {
                let (swatches, notes) = colour_fill::legend(&scheme, &result.rows, [hi[0] + 0.02 * scale, hi[1]], scale);
                result.fills.extend(swatches);
                notes
            }
            None => Vec::new(),
        };
        self.document.set_scheme_result(path, result.fills, notes);
    }

    /// The views that hold the legend of plan `path` alone.
    fn colour_legends(&self, path: &str) -> Vec<String> {
        self.document.plans().iter().filter(|p| p.presentation["legend"]["colours_of"].as_str() == Some(path)).map(|p| p.path.clone()).collect()
    }

    /// Where the legend of a plan's scheme stands: `beside` it, in a view of its `own` or `none`.
    pub fn colour_legend_place(&self, path: &str) -> &'static str {
        match self.document.view_presentation(path)[LEGEND].as_str() {
            Some("none") => "none",
            Some("own") if !self.colour_legends(path).is_empty() => "own",
            _ => "beside",
        }
    }

    /// Puts the legend of a plan's scheme beside it, in a view of its own or nowhere. A view of
    /// its own is made the first time, and laid at the upper right of the sheets the plan is on.
    pub(crate) fn set_colour_legend_place(&mut self, path: &str, place: &str) {
        if self.document.colour_scheme(path).is_none() || self.colour_legend_place(path) == place {
            return;
        }
        let value = if place == "beside" { serde_json::Value::Null } else { place.into() };
        self.present(path, LEGEND, value);
        let made = (place == "own" && self.colour_legends(path).is_empty()).then(|| {
            let plan = self.document.plan(path)?;
            let (level, name) = (plan.level.clone(), format!("{} {}", crate::app::generated_language().text("Legenda", "Legend"), plan.name));
            let legend = self.document.add_empty_view(&level, &name)?;
            self.present(&legend, "legend", serde_json::json!({"colours_of": path}));
            Some(legend)
        });
        if !self.cuts.contains_key(path) {
            self.cut_view(path);
        } else {
            self.refresh_colour_scheme(path);
        }
        let Some(legend) = made.flatten() else { return };
        let sheets: Vec<String> = self.document.sheets().iter().filter(|s| s.views.iter().any(|v| v.plan == path)).map(|s| s.path.clone()).collect();
        for sheet in sheets {
            if let Some(centre) = self.pile_legend_centre(&sheet, &legend) {
                self.place_view_at(&sheet, &legend, centre);
            }
        }
    }

    /// The parameters the rooms or areas of the model have: what a plan's scheme can colour by.
    pub fn colour_scheme_keys(&self, of: Of) -> Vec<String> {
        let Some(model) = self.model.as_ref() else { return Vec::new() };
        let id = (Arc::as_ptr(model) as usize, model.layers.len(), model.props.len());
        let mut last = KEYS.lock().unwrap_or_else(|e| e.into_inner());
        if last.as_ref().is_none_or(|(known, _)| *known != id) {
            *last = Some((id, Vec::new()));
        }
        let known = &mut last.get_or_insert_with(|| (id, Vec::new())).1;
        if let Some((_, keys)) = known.iter().find(|(o, _)| *o == of) {
            return keys.clone();
        }
        let keys = colour_fill::keys(model, of);
        known.push((of, keys.clone()));
        keys
    }

    /// What plan `path` colours, or would when it is given a scheme: its rooms, or its areas in a
    /// model that has those alone.
    pub fn colours_what(&self, path: &str) -> Of {
        match self.document.colour_scheme(path) {
            Some(scheme) => scheme.of,
            None if self.colour_scheme_keys(Of::Rooms).is_empty() && !self.colour_scheme_keys(Of::Areas).is_empty() => Of::Areas,
            None => Of::Rooms,
        }
    }

    /// Colours the rooms of the plan the right pane shows by a parameter; the parameter `by`
    /// empty takes the scheme away.
    pub(crate) fn set_view_colour_by(&mut self, path: &str, by: &str) {
        let of = self.colours_what(path);
        let scheme = (!by.trim().is_empty()).then(|| Scheme::new(of, by.trim()));
        self.scheme_typing = None;
        if self.document.set_colour_scheme(path, scheme) {
            self.refresh_colour_scheme(path);
        }
    }

    /// What is typed as the colour of `value` in the scheme of plan `path`: used as soon as it is
    /// a colour; nothing typed gives the usual one back. Until then the field keeps it.
    pub fn type_scheme_colour(&mut self, path: &str, value: &str, typed: String) {
        let Some(mut scheme) = self.document.colour_scheme(path) else { return };
        let colour = crate::drawing::signs::edit::colour_typed(&typed);
        if colour.is_none() && !typed.trim().is_empty() {
            self.scheme_typing = Some((path.to_string(), value.to_string(), typed));
            return;
        }
        self.scheme_typing = None;
        match colour {
            Some(colour) => scheme.colours.insert(value.to_string(), colour),
            None => scheme.colours.remove(value),
        };
        if self.document.set_colour_scheme(path, Some(scheme)) {
            self.refresh_colour_scheme(path);
        }
    }

    /// What the field for the colour of `value` shows: what is being typed in it, else the colour in use.
    pub fn scheme_colour_text(&self, path: &str, row: &colour_fill::Row) -> String {
        match &self.scheme_typing {
            Some((of, value, typed)) if of == path && *value == row.value => typed.clone(),
            _ => format!("#{:02x}{:02x}{:02x}", row.color[0], row.color[1], row.color[2]),
        }
    }

    /// Has the plan's scheme colour its rooms (`areas` false) or its areas.
    pub(crate) fn set_view_colour_of(&mut self, path: &str, areas: bool) {
        let Some(scheme) = self.document.colour_scheme(path) else { return };
        let of = if areas { Of::Areas } else { Of::Rooms };
        // a parameter the others have not would leave them all in one colour: by their name
        let keys = self.colour_scheme_keys(of);
        let known = |by: &str| keys.iter().find(|k| k.eq_ignore_ascii_case(by)).cloned();
        let by = if keys.is_empty() || known(&scheme.by).is_some() { scheme.by.clone() } else { known("Name").unwrap_or_else(|| keys[0].clone()) };
        if self.document.set_colour_scheme(path, Some(Scheme { of, by, ..scheme })) {
            self.refresh_colour_scheme(path);
        }
    }
}
