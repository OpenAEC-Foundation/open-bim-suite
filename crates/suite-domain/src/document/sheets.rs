use super::*;

/// A3 landscape, the paper of a new sheet (metres).
pub const A3_LANDSCAPE: [f64; 2] = [0.420, 0.297];
/// The papers a sheet can have, landscape: name, width and height (metres). The ISO ones, and
/// the length off a roll of A0 width that a long building is drawn on at 1:100.
pub const PAPERS: [(&str, [f64; 2]); 6] =
    [("A4", [0.297, 0.210]), ("A3", A3_LANDSCAPE), ("A2", [0.594, 0.420]), ("A1", [0.841, 0.594]), ("A0", [1.189, 0.841]), ("A0+", [1.800, 0.841])];

/// The scales a placed view can have (1 : this).
pub const SCALES: [f64; 6] = [20.0, 50.0, 100.0, 200.0, 500.0, 1000.0];
/// The scale a view gets when it is placed on a sheet (1 : this).
pub const SHEET_SCALE: f64 = 100.0;

/// A sheet: paper with views placed on it.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    /// The IfcX path, a UUID.
    pub path: String,
    pub number: String,
    pub(super) fields: TitleFields,
    pub revisions: [SheetRevision; 6],
    pub name: String,
    /// Number and name, as a tab shows them.
    pub title: String,
    /// Width and height (metres).
    pub paper: [f64; 2],
    pub background: Option<crate::raster::PlacedImage>,
    pub(super) presentation: Option<Arc<Value>>,
    pub views: Vec<PlacedView>,
}

impl Sheet {
    fn mark_stamp_field(&mut self, field: Field) {
        if self.background.is_none() { return; }
        let Some(presentation) = self.presentation.as_mut() else { return };
        let fields = &mut Arc::make_mut(presentation)["edited_stamp_fields"];
        if !fields.is_array() { *fields = json!([]); }
        if let Some(list) = fields.as_array_mut() {
            let key = json!(field);
            if !list.contains(&key) { list.push(key); }
        }
    }

    pub fn edited_stamp_fields(&self) -> impl Iterator<Item=Field> + '_ {
        self.presentation.as_ref().and_then(|p| p["edited_stamp_fields"].as_array()).into_iter().flatten()
            .filter_map(|v| serde_json::from_value(v.clone()).ok())
    }
}

/// One dated change in the sheet revision column.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SheetRevision {
    pub date: String,
    pub description: String,
}

/// A view on a sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedView {
    /// The path of the floor plan.
    pub plan: String,
    /// Where its middle is on the paper (metres from the lower left corner).
    pub at: [f64; 2],
    /// 1 : `scale`.
    pub scale: f64,
    /// Overrides the view's default name and scale caption on this placement only.
    pub show_title: Option<bool>,
    /// The type of its title ([`ViewTitleType`]); none: the standard one.
    pub title_type: Option<String>,
    /// How far its title was moved from its place under the view (metres on paper): it goes
    /// where the view goes.
    pub title_offset: [f64; 2],
}

impl PlacedView {
    /// Where its title stands under its frame, whose lower left corner is at `foot`.
    pub fn title_place(&self, foot: [f64; 2]) -> [f64; 2] {
        [foot[0] + self.title_offset[0], foot[1] - crate::sheet_layout::TITLE_UNDER + self.title_offset[1]]
    }

    pub fn to_paper(&self, origin: [f64; 2], point: [f64; 2]) -> [f64; 2] {
        [self.at[0] + (point[0] - origin[0]) / self.scale, self.at[1] + (point[1] - origin[1]) / self.scale]
    }

    pub fn to_model(&self, origin: [f64; 2], point: [f64; 2]) -> [f64; 2] {
        [origin[0] + (point[0] - self.at[0]) * self.scale, origin[1] + (point[1] - self.at[1]) * self.scale]
    }
}

impl Document {
    /// Pile layouts and their schedules supply their own annotation on paper.
    pub fn view_has_sheet_caption(&self, path: &str) -> bool {
        self.view_presentation(path)["sheet_caption"].as_bool().unwrap_or_else(|| {
            !matches!(self.view_drawing(path), Some("pile-plan" | "pile-schedule"))
                && !self.view_presentation(path)["legend"].is_object()
        })
    }

    /// Whether a sheet draws a frame round the view where it is cropped. A structural plan, a
    /// structural section and a detail out of one have none unless they say so: their grid lines
    /// and dimensions run on past what is cropped.
    pub fn view_has_sheet_frame(&self, path: &str) -> bool {
        self.view_presentation(path)["sheet_frame"].as_bool().unwrap_or_else(|| {
            let structural = self.plan(path).is_some_and(|p| p.kind.structural()) || matches!(self.view_drawing(path), Some("structural-section" | "structural-detail"));
            !structural && self.view_has_sheet_caption(path)
        })
    }

    /// Where a custom caption of the view stands, in metres on paper.
    fn caption_at(&self, v: &PlacedView) -> Option<[f64; 2]> {
        let offset = self.view_presentation(&v.plan).get("caption")?.get("offset")?;
        Some([v.at[0] + offset[0].as_f64()? + v.title_offset[0], v.at[1] + offset[1].as_f64()? + v.title_offset[1]])
    }

    /// What names a placed view in its title, and where a custom caption has it stand (none:
    /// under the view's frame).
    pub fn placed_title_words(&self, v: &PlacedView) -> (String, Option<[f64; 2]>) {
        let c = &self.view_presentation(&v.plan)["caption"];
        let name = c["text"].as_str().or_else(|| self.view_name(&v.plan)).unwrap_or_default();
        (format!("{}{name}", c["prefix"].as_str().unwrap_or("")), self.caption_at(v))
    }

    /// The title of a placed view whose frame has its lower left corner at `foot`; none when it
    /// has no title, or a custom caption ([`Document::placed_caption`]).
    pub fn placed_title(&self, v: &PlacedView, foot: [f64; 2]) -> Option<PlacedTitle> {
        if !self.placed_view_has_title(v) || self.placed_caption(v).is_some() {
            return None;
        }
        let (name, at) = self.placed_title_words(v);
        Some(PlacedTitle::of(self.view_title_type_of(v), &name, v.scale, at.unwrap_or_else(|| v.title_place(foot))))
    }

    /// Moves the title of a placed view: `offset` from its place under the view.
    pub fn move_placed_title(&mut self, sheet: &str, index: usize, offset: [f64; 2]) -> bool {
        let Some(v) = self.sheets.iter_mut().find(|s| s.path == sheet).and_then(|s| s.views.get_mut(index)) else { return false };
        if !offset.iter().all(|x| x.is_finite()) {
            return false;
        }
        v.title_offset = offset;
        true
    }

    /// A custom caption is anchored to the placement, in metres on paper; a title given a type
    /// is drawn as that type has it.
    pub fn placed_caption(&self, v: &PlacedView) -> Option<([f64; 2], Note)> {
        if v.title_type.is_some() {
            return None;
        }
        let c = self.view_presentation(&v.plan).get("caption")?;
        let at = self.caption_at(v)?;
        let name = c["text"].as_str().or_else(|| self.view_name(&v.plan))?;
        let text = if c["scale"] == false { format!("{}{name}", c["prefix"].as_str().unwrap_or("")) } else { format!("{}{}{}{}", c["prefix"].as_str().unwrap_or(""), name, c["separator"].as_str().unwrap_or(" · 1:"), v.scale) };
        let size = c["size"].as_f64().filter(|s| *s > 0.0).unwrap_or(0.003);
        Some((at, Note { at, text, size, angle: 0., level: false, ty: None, rule: None, align: Align::Left, face: crate::typeface::Face { italic: c["italic"] == true, bold: c["bold"] == true, ..crate::typeface::Face::of("Segoe UI") } }))
    }

    pub fn placed_view_has_title(&self, view: &PlacedView) -> bool {
        view.show_title.unwrap_or_else(|| self.view_presentation(&view.plan)["caption"].is_object() || self.view_has_sheet_caption(&view.plan))
    }

    pub fn set_placed_title(&mut self, sheet: &str, index: usize, show: Option<bool>) {
        if let Some(v) = self.sheets.iter_mut().find(|s| s.path == sheet).and_then(|s| s.views.get_mut(index)) {
            v.show_title = show;
        }
    }

    /// The sheets, in the order they were made.
    pub fn sheets(&self) -> &[Sheet] {
        &self.sheets
    }

    /// The sheet at `path`.
    pub fn sheet(&self, path: &str) -> Option<&Sheet> {
        self.sheets.iter().find(|s| s.path == path)
    }

    pub fn view_origin(&self, path: &str) -> Option<[f64; 2]> {
        let origin = self.view_presentation(path).get("origin")?;
        Some([origin.get(0)?.as_f64()?, origin.get(1)?.as_f64()?])
    }

    /// Keep a fixed model origin on paper, even before a view has been cut.
    pub fn set_view_layout(&mut self, path: &str, origin: [f64; 2], grids: bool, section_marks: bool) -> bool {
        if !origin.iter().all(|v| v.is_finite()) { return false; }
        let presentation = if let Some(v) = self.plans.iter_mut().find(|v| v.path == path) {
            &mut v.presentation
        } else if let Some(v) = self.sections.iter_mut().find(|v| v.path == path) {
            &mut v.presentation
        } else {
            return false;
        };
        if !presentation.is_object() && !presentation.is_null() { return false; }
        presentation["origin"] = serde_json::json!(origin);
        presentation["grids"] = grids.into();
        presentation["section_marks"] = section_marks.into();
        true
    }

    pub fn set_revision(&mut self, sheet: &str, index: usize, date: bool, value: String) {
        if let Some(entry) = self.sheets.iter_mut().find(|s| s.path == sheet).and_then(|s| s.revisions.get_mut(index)) {
            if date { entry.date = value; } else { entry.description = value; }
        }
    }

    pub fn set_project_address(&mut self, address: String) {
        if self.project_address != address {
            for sheet in &mut self.sheets { sheet.mark_stamp_field(Field::Address); }
            self.project_address = address;
        }
    }

    pub fn title_value<'a>(&'a self, sheet: &'a Sheet, field: Field) -> &'a str {
        match field {
            Field::Number => &sheet.number,
            Field::Title => &sheet.name,
            Field::Project | Field::ProjectNumber | Field::Client => self.project_fields.get(&field).map_or("", String::as_str),
            _ => sheet.fields.get(&field).map_or("", String::as_str),
        }
    }

    pub fn set_title_value(&mut self, path: &str, field: Field, value: String) {
        let Some(current) = self.sheet(path) else { return };
        if self.title_value(current, field) == value { return; }
        let shared = matches!(field, Field::Project | Field::ProjectNumber | Field::Client);
        for sheet in self.sheets.iter_mut().filter(|s| shared || s.path == path) {
            sheet.mark_stamp_field(field);
        }
        let Some(sheet) = self.sheets.iter_mut().find(|s| s.path == path) else { return };
        match field {
            Field::Number => sheet.number = value,
            Field::Title => sheet.name = value,
            Field::Project | Field::ProjectNumber | Field::Client => {
                self.project_fields.insert(field, value);
                return;
            }
            Field::Logo | Field::Company | Field::Address | Field::Format | Field::Scale => return,
            _ => {
                sheet.fields.insert(field, value);
                return;
            }
        }
        sheet.title = format!("{} {}", sheet.number, sheet.name);
    }

    /// Gives every sheet the date, phase, status and names of the one at `path`; one it has not
    /// filled in stays as it is on the others.
    pub fn share_title_values(&mut self, path: &str) {
        let Some(from) = self.sheet(path) else { return };
        let values: Vec<(Field, String)> = [Field::Date, Field::Phase, Field::Status, Field::DrawnBy, Field::CheckedBy]
            .into_iter()
            .map(|field| (field, self.title_value(from, field).to_string()))
            .filter(|(_, value)| !value.is_empty())
            .collect();
        let others: Vec<String> = self.sheets.iter().filter(|s| s.path != path).map(|s| s.path.clone()).collect();
        for other in &others {
            for (field, value) in &values {
                self.set_title_value(other, *field, value.clone());
            }
        }
    }

    /// Makes an empty A3 sheet numbered after the last (`A01`, `A02`, ..) and named `name`, and
    /// gives its path.
    pub fn add_sheet(&mut self, name: &str) -> String {
        let mut n = self.sheets.len() + 1;
        while self.sheets.iter().any(|s| s.number == format!("A{n:02}")) {
            n += 1;
        }
        let path = self.new_path("sheet", &n.to_string());
        let number = format!("A{n:02}");
        let title = format!("{number} {name}");
        self.sheets.push(Sheet { background: None, presentation: None, path: path.clone(), number, revisions: Default::default(), fields: TitleFields::new(), name: name.to_string(), title, paper: A3_LANDSCAPE, views: Vec::new() });
        path
    }

    /// A path for a new `kind` of thing called `name`, that no level, view or sheet of the project
    /// has: the count starts again with every file opened, so what was made before the project was
    /// saved may have the one that comes next.
    pub(super) fn new_path(&mut self, kind: &str, name: &str) -> String {
        loop {
            self.added += 1;
            let path = uuid(&format!("{kind}/{}/{name}", self.added));
            let taken = self.levels.iter().map(|l| &l.path).chain(self.plans.iter().map(|p| &p.path)).chain(self.sections.iter().map(|s| &s.path))
                .chain(self.views_3d.iter().map(|v| &v.path)).chain(self.sheets.iter().map(|s| &s.path)).any(|p| *p == path);
            if !taken {
                return path;
            }
        }
    }

    /// Whether the sheets are `then`. A view placed on them then that is no longer in the project
    /// does not count: it left the sheet with the view.
    pub fn sheets_are(&self, then: &[Sheet]) -> bool {
        if self.sheets == then {
            return true;
        }
        self.sheets.len() == then.len() && self.sheets.iter().zip(then).all(|(now, was)| *now == self.with_views_there(was))
    }

    /// Whether the sheets had views `then` that left the project with a drawing.
    pub fn sheets_lack(&self, then: &[Sheet]) -> bool {
        then.iter().flat_map(|s| &s.views).any(|v| self.view_name(&v.plan).is_none() && (self.aside.0.iter().any(|p| p.path == v.plan) || self.aside.1.iter().any(|s| s.path == v.plan)))
    }

    /// Puts back the sheets as they were `then`, with the views that are still in the project and
    /// those that left it with a drawing.
    pub fn set_sheets(&mut self, then: &[Sheet]) {
        self.swap_views(then);
        self.sheets = then.iter().map(|s| self.with_views_there(s)).collect();
    }

    fn with_views_there(&self, sheet: &Sheet) -> Sheet {
        let mut sheet = sheet.clone();
        sheet.views.retain(|v| self.view_name(&v.plan).is_some());
        sheet
    }

    /// Removes the sheet at `path`.
    pub fn remove_sheet(&mut self, path: &str) -> bool {
        let before = self.sheets.len();
        self.sheets.retain(|s| s.path != path);
        self.sheets.len() < before
    }

    /// Places a view (a floor plan, section or elevation) in the middle of a sheet at the view's
    /// own scale and gives its index on the sheet.
    pub fn place_plan(&mut self, sheet: &str, plan: &str) -> Option<usize> {
        self.view_name(plan)?;
        let scale = self.view_scale(plan).unwrap_or(SHEET_SCALE);
        let sheet = self.sheets.iter_mut().find(|s| s.path == sheet)?;
        let at = [sheet.paper[0] / 2.0, sheet.paper[1] / 2.0];
        sheet.views.push(PlacedView { plan: plan.to_string(), at, scale, show_title: None, title_type: None, title_offset: [0.0; 2] });
        Some(sheet.views.len() - 1)
    }

    /// Moves a placed view so that its middle is at `at`, kept on the paper.
    pub fn move_placed(&mut self, sheet: &str, index: usize, at: [f64; 2]) -> bool {
        let Some(sheet) = self.sheets.iter_mut().find(|s| s.path == sheet) else { return false };
        let paper = sheet.paper;
        let Some(view) = sheet.views.get_mut(index) else { return false };
        if !(at[0].is_finite() && at[1].is_finite()) {
            return false;
        }
        view.at = [at[0].clamp(0.0, paper[0]), at[1].clamp(0.0, paper[1])];
        true
    }

    /// Puts a placed view's middle at `at`, wherever that is: the middle of all a view cuts may
    /// lie off the paper while the part its crop keeps lies on it.
    pub fn put_placed(&mut self, sheet: &str, index: usize, at: [f64; 2]) -> bool {
        let Some(view) = self.sheets.iter_mut().find(|s| s.path == sheet).and_then(|s| s.views.get_mut(index)) else { return false };
        if !(at[0].is_finite() && at[1].is_finite()) {
            return false;
        }
        view.at = at;
        true
    }

    /// Sets the scale of a placed view (1 : `scale`).
    pub fn set_scale(&mut self, sheet: &str, index: usize, scale: f64) -> bool {
        if !(scale.is_finite() && scale > 0.0) {
            return false;
        }
        let Some(view) = self.sheets.iter_mut().find(|s| s.path == sheet).and_then(|s| s.views.get_mut(index)) else { return false };
        view.scale = scale;
        true
    }

    /// Gives a sheet another paper; its views stay on it.
    pub fn set_paper(&mut self, sheet: &str, paper: [f64; 2]) -> bool {
        if !(paper.iter().all(|v| v.is_finite() && *v > 0.0)) {
            return false;
        }
        let Some(sheet) = self.sheets.iter_mut().find(|s| s.path == sheet) else { return false };
        sheet.paper = paper;
        for view in &mut sheet.views {
            view.at = [view.at[0].min(paper[0]), view.at[1].min(paper[1])];
        }
        true
    }

    /// Takes a view off a sheet.
    pub fn remove_placed(&mut self, sheet: &str, index: usize) -> bool {
        let Some(sheet) = self.sheets.iter_mut().find(|s| s.path == sheet) else { return false };
        if index >= sheet.views.len() {
            return false;
        }
        sheet.views.remove(index);
        true
    }
}
