use super::*;

/// A level (storey) of the building.
#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    /// The IfcX path of the node, a UUID.
    pub path: String,
    pub name: String,
    /// Metres, Z up, in the frame of the model's display coordinates.
    pub elevation: f64,
    /// Made in the app, not read from the model: only these can be removed.
    pub added: bool,
    /// The area it covers in plan, its lower left and upper right corner (metres): how far its
    /// line runs in a section and its rectangle in 3D. None: as far as the building.
    pub area: Option<[[f64; 2]; 2]>,
}

/// The key under which a model's project information holds where the site's reference height
/// lies: the height of the project's zero level above NAP, in metres (`IfcSite.RefElevation`).
pub const SITE_REFERENCE_KEY: &str = "Site reference elevation (m)";

/// Why a level was not added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelError {
    EmptyName,
    /// Another level has this name (case does not count).
    DuplicateName,
    /// The elevation is not a finite number.
    BadElevation,
}

/// What a project says of its zero level, the ground and how heights are shown.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Heights {
    /// The zero level above NAP (metres).
    pub reference: Option<f64>,
    /// The ground against the zero level (metres).
    pub ground: Option<f64>,
    pub basis: bim_core::LevelBasis,
}

impl Document {
    /// Adds a level and gives its index in [`Self::levels`].
    pub fn add_level(&mut self, name: &str, elevation: f64) -> Result<usize, LevelError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(LevelError::EmptyName);
        }
        if self.levels.iter().any(|l| same_name(&l.name, name)) {
            return Err(LevelError::DuplicateName);
        }
        if !elevation.is_finite() {
            return Err(LevelError::BadElevation);
        }
        let path = self.new_path("added", name);
        self.levels.push(Level { path: path.clone(), name: name.to_string(), elevation: micrometres(elevation), added: true, area: None });
        self.sort();
        Ok(self.levels.iter().position(|l| l.path == path).unwrap_or_default())
    }

    /// Puts the levels back as they were at a step of the history, low to high.
    pub fn set_levels(&mut self, levels: Vec<Level>) {
        self.levels = levels;
        self.sort();
        self.drop_orphan_plans();
    }

    /// Renames the level at `path` and puts it at `elevation`; a path that is no level changes
    /// nothing. A plan with the level's name takes the new one.
    pub fn set_level(&mut self, path: &str, name: &str, elevation: f64) -> Result<(), LevelError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(LevelError::EmptyName);
        }
        if !self.levels.iter().any(|l| l.path == path && same_name(&l.name, name))
            && self.levels.iter().any(|l| l.path != path && same_name(&l.name, name)) {
            return Err(LevelError::DuplicateName);
        }
        if !elevation.is_finite() {
            return Err(LevelError::BadElevation);
        }
        let mut called = Vec::new();
        if let Some(level) = self.levels.iter_mut().find(|l| l.path == path) {
            // a plan called after its level is so under the level's new name
            // ("Ground (ceiling)" too)
            called = self.plans.iter().filter(|p| p.level == path).filter_map(|p| Some((p.path.clone(), p.name.strip_prefix(level.name.as_str())?.to_string()))).filter(|(_, rest)| rest.is_empty() || rest.starts_with(" (")).collect();
            (level.name, level.elevation) = (name.to_string(), micrometres(elevation));
        }
        for (plan, rest) in called {
            self.set_view_name(&plan, &format!("{name}{rest}"));
        }
        self.sort();
        Ok(())
    }

    /// Says how far the level at `path` reaches in plan (none: as far as the building). False when
    /// it is no level, or the area has no size.
    pub fn set_level_area(&mut self, path: &str, area: Option<[[f64; 2]; 2]>) -> bool {
        let fits = area.is_none_or(|[lo, hi]| lo.iter().chain(&hi).all(|v| v.is_finite()) && hi[0] > lo[0] && hi[1] > lo[1]);
        let Some(level) = self.levels.iter_mut().find(|l| l.path == path).filter(|_| fits) else { return false };
        level.area = area.map(|corners| corners.map(|c| c.map(micrometres)));
        true
    }

    /// Removes the added level at `path`; a level of the model stays (false).
    pub fn remove_level(&mut self, path: &str) -> bool {
        let before = self.levels.len();
        self.levels.retain(|l| !(l.added && l.path == path));
        self.drop_orphan_plans();
        self.levels.len() < before
    }

    /// The height of the project's zero level above NAP, in metres; `None` while the project does
    /// not say.
    pub fn reference_height(&self) -> Option<f64> {
        self.reference_height
    }

    /// Says where the project's zero level lies above NAP (`None`: it does not say). The level
    /// marks say their heights anew. A height that is not a number is refused.
    pub fn set_reference_height(&mut self, height: Option<f64>) -> Result<(), LevelError> {
        if height.is_some_and(|h| !h.is_finite()) {
            return Err(LevelError::BadElevation);
        }
        // (a mark that knew no NAP height before says its height on the document's basis)
        let known = self.reference_height.is_some();
        self.reference_height = height.map(micrometres);
        self.retext_level_marks(known);
        Ok(())
    }

    /// Where the ground round the building lies against the project's zero level, in metres; `None`
    /// while the project does not say.
    pub fn ground_height(&self) -> Option<f64> {
        self.ground_height
    }

    /// Says where the ground round the building lies against the zero level (`None`: it does not
    /// say). A height that is not a number is refused.
    pub fn set_ground_height(&mut self, height: Option<f64>) -> Result<(), LevelError> {
        if height.is_some_and(|h| !h.is_finite()) {
            return Err(LevelError::BadElevation);
        }
        self.ground_height = height.map(micrometres);
        Ok(())
    }

    /// What the project says of its zero level, the ground and how heights are shown.
    pub fn heights(&self) -> Heights {
        Heights { reference: self.reference_height, ground: self.ground_height, basis: self.level_basis }
    }

    /// Puts `heights` back as they were. The level marks keep their texts: these are put back
    /// with the marks.
    pub fn set_heights(&mut self, heights: Heights) {
        (self.reference_height, self.ground_height, self.level_basis) = (heights.reference, heights.ground, heights.basis);
    }

    /// How levels and level marks show their height.
    pub fn level_basis(&self) -> bim_core::LevelBasis {
        self.level_basis
    }

    /// Shows heights relative to the project zero, to NAP or both; the level marks say theirs anew.
    pub fn set_level_basis(&mut self, basis: bim_core::LevelBasis) {
        self.level_basis = basis;
        self.retext_level_marks(false);
    }

    /// What the reinforcement of the project is detailed with.
    pub fn bar_rules(&self) -> bim_core::reinforcement::detailing::Detailing {
        self.bar_rules
    }

    /// Details the reinforcement with `rules`; what cannot be (no positive strength or stock
    /// length, a part lapped outside 0 to 1) is left as it was. Whether it was taken.
    pub fn set_bar_rules(&mut self, rules: bim_core::reinforcement::detailing::Detailing) -> bool {
        let fine = |v: f64| v.is_finite() && v > 0.0;
        if !(fine(rules.fck) && fine(rules.fyk) && fine(rules.stock) && fine(rules.life) && rules.lapped >= 0.0 && rules.lapped <= 1.0) {
            return false;
        }
        self.bar_rules = rules;
        true
    }

    /// A height relative to the project zero as text, on the basis chosen.
    pub fn level_label(&self, z: f64) -> String {
        bim_core::nap::level_label(z, self.reference_height, self.level_basis)
    }

    /// Every level mark says its height as the document shows heights now; with `own` a mark
    /// says it on the basis it said it on before (a spot elevation that was set to NAP stays so).
    pub(super) fn retext_level_marks(&mut self, own: bool) {
        let texts: Vec<(usize, usize, String)> = self
            .sections
            .iter()
            .enumerate()
            .flat_map(|(s, section)| section.notes.iter().enumerate().filter(|(_, n)| n.level).map(move |(n, note)| (s, n, note)))
            .map(|(s, n, note)| (s, n, bim_core::nap::level_label(note.at[1], self.reference_height, if own { super::notes::level_text_basis(&note.text) } else { self.level_basis })))
            .collect();
        for (s, n, text) in texts {
            self.sections[s].notes[n].text = text;
        }
    }

    /// The level at `path`.
    pub fn level(&self, path: &str) -> Option<&Level> {
        self.levels.iter().find(|l| l.path == path)
    }

    /// A floor plan goes with its level, and a placed view with its floor plan.
    pub(super) fn drop_orphan_plans(&mut self) {
        let gone: Vec<String> = self.plans.iter().filter(|p| self.level(&p.level).is_none()).map(|p| p.path.clone()).collect();
        for path in &gone {
            self.set_aside(path);
        }
        let levels = &self.levels;
        self.plans.retain(|p| levels.iter().any(|l| l.path == p.level));
        let (plans, sections) = (&self.plans, &self.sections);
        for sheet in &mut self.sheets {
            sheet.views.retain(|v| plans.iter().any(|p| p.path == v.plan) || sections.iter().any(|s| s.path == v.plan));
        }
    }

    /// Adds a copy of the level at `path` at `elevation`, named after it with `word` (`Level 1
    /// copy`, then `Level 1 copy 2`, ...): a name no other level has. Gives the copy's index in
    /// [`Self::levels`]; a path that is no level, or an elevation that is no number, adds none.
    pub fn copy_level(&mut self, path: &str, elevation: f64, word: &str) -> Result<usize, LevelError> {
        let name = self.level(path).map(|l| l.name.clone()).ok_or(LevelError::EmptyName)?;
        let name_of = |n: usize| if n == 1 { format!("{name} {word}") } else { format!("{name} {word} {n}") };
        let mut n = 1;
        while self.levels.iter().any(|l| same_name(&l.name, &name_of(n))) {
            n += 1;
        }
        let copy = name_of(n);
        let area = self.level(path).and_then(|l| l.area);
        let index = self.add_level(&copy, elevation)?;
        self.levels[index].area = area;
        Ok(index)
    }

    /// The levels added in the app, low to high.
    pub fn added_levels(&self) -> impl Iterator<Item = &Level> {
        self.levels.iter().filter(|l| l.added)
    }

    /// What a new level gets unless the user types otherwise: `<word> <n>` with the first free
    /// `n` from the number of levels up, 3 m above the highest level (0 without levels).
    pub fn next_level(&self, word: &str) -> (String, f64) {
        let mut n = self.levels.len();
        let name = loop {
            let name = format!("{word} {n}");
            if !self.levels.iter().any(|l| same_name(&l.name, &name)) {
                break name;
            }
            n += 1;
        };
        let elevation = self.levels.iter().map(|l| l.elevation).reduce(f64::max).map_or(0.0, |z| z + 3.0);
        (name, elevation)
    }
}
