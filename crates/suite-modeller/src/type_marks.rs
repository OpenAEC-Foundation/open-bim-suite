//! The providers of the types of the marks of a drawing: texts, drawn lines, section marks and
//! grid lines. Their types are named types of the document, kept as the dimension styles are
//! (see `Document::text_types` and its likes), not entries of the library. Each provider says
//! what its type holds as fields, which the selector shows in its block and lets be typed over
//! (a mark holds what its type gives, so its own values are shown, not edited, there).

use crate::app::App;
use crate::placement::Choice;
use crate::type_select::{choices, copy_name, Mark, Retyped, Subject, TypeField, TypeProvider};
use crate::document::{Align, SectionKind, SectionType, TextType, STANDARD_TYPE};
use openaec_ui::Language;

/// "Own 1", or with the next number a name of `taken` is that.
fn own_name(taken: &[String]) -> String {
    (1..).map(|n| format!("Own {n}")).find(|c| !taken.contains(c)).unwrap_or_default()
}

/// Millimetres on paper as typed (a comma or a point), in metres; none for what is no length.
fn metres(typed: &str) -> Option<f64> {
    typed.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0).map(|mm| mm / 1000.0)
}

fn number(typed: &str) -> Option<f64> {
    typed.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0)
}

fn shown(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn name_field(l: Language, id: &str) -> TypeField {
    TypeField { key: "name", label: l.text("Naam", "Name").to_string(), value: id.to_string(), editable: id != STANDARD_TYPE }
}

/// The texts, and the level marks that are texts with a flag.
pub struct Texts;

impl Texts {
    fn of<'s>(s: &'s Subject) -> Option<(&'s str, usize)> {
        match s {
            Subject::Mark(Mark::Note(view, k)) => Some((view, *k)),
            _ => None,
        }
    }
}

impl TypeProvider for Texts {
    fn category(&self, s: &Subject) -> Option<String> {
        Self::of(s).map(|_| "text".to_string())
    }
    fn options(&self, app: &App, _: &str, _: Language) -> Vec<Choice> {
        choices(app.document.text_types().iter().map(|t| (t.name.clone(), t.name.clone())))
    }
    fn current(&self, app: &App, s: &Subject) -> Option<String> {
        let (view, k) = Self::of(s)?;
        app.document.text_type_of(view, k).map(|t| t.name.clone())
    }
    fn retype(&self, _: &App, s: &Subject, id: &str) -> Option<Retyped> {
        let (view, k) = Self::of(s)?;
        let (view, id) = (view.to_string(), id.to_string());
        Some(Retyped::Mark(Box::new(move |app| {
            app.document.set_note_type(&view, k, &id);
        })))
    }
    fn can_make(&self, s: &Subject) -> bool {
        Self::of(s).is_some()
    }
    fn make_document(&self, app: &App, s: &Subject) -> Option<Box<dyn FnOnce(&mut App) -> Option<String>>> {
        let (view, k) = Self::of(s)?;
        let note = app.document.view_notes(view)?.get(k)?.clone();
        Some(Box::new(move |app| {
            let taken: Vec<String> = app.document.text_types().iter().map(|t| t.name.clone()).collect();
            let name = own_name(&taken);
            app.document.set_text_type(TextType { name: name.clone(), size: note.size, face: note.face, align: note.align });
            Some(name)
        }))
    }
    fn duplicable(&self, app: &App, id: &str) -> bool {
        app.document.text_types().iter().any(|t| t.name == id)
    }
    fn duplicate(&self, app: &mut App, id: &str, _: Language) -> Option<String> {
        let mut copy = app.document.text_types().iter().find(|t| t.name == id)?.clone();
        let taken: Vec<String> = app.document.text_types().iter().map(|t| t.name.clone()).collect();
        copy.name = copy_name(id, &taken);
        let name = copy.name.clone();
        app.document.set_text_type(copy);
        Some(name)
    }
    fn deletable(&self, app: &App, id: &str) -> bool {
        id != STANDARD_TYPE && self.duplicable(app, id)
    }
    fn delete(&self, app: &mut App, id: &str) -> bool {
        app.document.remove_text_type(id)
    }
    fn fields(&self, app: &App, id: &str, l: Language) -> Vec<TypeField> {
        let Some(t) = app.document.text_types().iter().find(|t| t.name == id) else { return Vec::new() };
        vec![
            name_field(l, id),
            TypeField { key: "size", label: l.text("Letterhoogte [mm op papier]", "Letter height [mm on paper]").to_string(), value: shown(t.size * 1000.0), editable: true },
            TypeField { key: "family", label: l.text("Lettertype", "Typeface").to_string(), value: t.face.family.to_string(), editable: true },
            TypeField { key: "align", label: l.text("Uitlijning (left, center, right)", "Alignment (left, center, right)").to_string(), value: t.align.key().to_string(), editable: true },
        ]
    }
    fn set_field(&self, app: &mut App, id: &str, key: &str, value: &str) -> Option<String> {
        let mut t = app.document.text_types().iter().find(|t| t.name == id)?.clone();
        match key {
            "name" => return app.document.rename_text_type(id, value).then(|| value.trim().to_string()),
            "size" => t.size = metres(value)?,
            "family" => t.face.family = std::sync::Arc::from(value.trim()),
            "align" => t.align = Align::from_key(value.trim())?,
            _ => return None,
        }
        app.document.set_text_type(t);
        // (labels take their letters from it too)
        app.tag_plans();
        Some(id.to_string())
    }
}

/// The lines drawn on a view.
pub struct Lines;

impl Lines {
    fn of<'s>(s: &'s Subject) -> Option<(&'s str, usize)> {
        match s {
            Subject::Mark(Mark::Line(view, k)) => Some((view, *k)),
            _ => None,
        }
    }
}

impl TypeProvider for Lines {
    fn category(&self, s: &Subject) -> Option<String> {
        Self::of(s).map(|_| "line".to_string())
    }
    fn options(&self, app: &App, _: &str, _: Language) -> Vec<Choice> {
        choices(app.document.line_types().iter().map(|t| (t.name.clone(), t.name.clone())))
    }
    fn current(&self, app: &App, s: &Subject) -> Option<String> {
        let (view, k) = Self::of(s)?;
        app.document.line_type_of(view, k).map(|t| t.name.clone())
    }
    fn retype(&self, _: &App, s: &Subject, id: &str) -> Option<Retyped> {
        let (view, k) = Self::of(s)?;
        let (view, id) = (view.to_string(), id.to_string());
        Some(Retyped::Mark(Box::new(move |app| {
            app.document.set_line_type(&view, k, &id);
        })))
    }
    fn duplicable(&self, app: &App, id: &str) -> bool {
        app.document.line_types().iter().any(|t| t.name == id)
    }
    fn duplicate(&self, app: &mut App, id: &str, _: Language) -> Option<String> {
        let mut copy = app.document.line_types().iter().find(|t| t.name == id)?.clone();
        let taken: Vec<String> = app.document.line_types().iter().map(|t| t.name.clone()).collect();
        copy.name = copy_name(id, &taken);
        let name = copy.name.clone();
        app.document.set_line_type_values(copy);
        Some(name)
    }
    fn deletable(&self, app: &App, id: &str) -> bool {
        id != STANDARD_TYPE && self.duplicable(app, id)
    }
    fn delete(&self, app: &mut App, id: &str) -> bool {
        app.document.remove_line_type(id)
    }
    fn fields(&self, app: &App, id: &str, l: Language) -> Vec<TypeField> {
        let Some(t) = app.document.line_types().iter().find(|t| t.name == id) else { return Vec::new() };
        let styles: Vec<String> = app.standard.line_styles.iter().map(|s| s.key.clone()).collect();
        vec![
            name_field(l, id),
            TypeField { key: "style", label: l.text("Lijnstijl van de tekennorm", "Line style of the drawing standard").to_string(), value: t.style.clone().unwrap_or_default(), editable: true },
            TypeField { key: "styles", label: l.text("Beschikbaar", "Available").to_string(), value: styles.join(", "), editable: false },
        ]
    }
    fn set_field(&self, app: &mut App, id: &str, key: &str, value: &str) -> Option<String> {
        let mut t = app.document.line_types().iter().find(|t| t.name == id)?.clone();
        match key {
            "name" => return app.document.rename_line_type(id, value).then(|| value.trim().to_string()),
            "style" => {
                let typed = value.trim();
                // a style of the drawing standard, or none: as the drawing draws its own lines
                if !typed.is_empty() && !app.standard.line_styles.iter().any(|s| s.key == typed) {
                    return None;
                }
                t.style = (!typed.is_empty()).then(|| typed.to_string());
            }
            _ => return None,
        }
        app.document.set_line_type_values(t);
        Some(id.to_string())
    }
}

/// The marks of sections and elevations.
pub struct Sections;

impl Sections {
    fn of(s: &Subject) -> Option<usize> {
        match s {
            Subject::Mark(Mark::Section(k)) => Some(*k),
            _ => None,
        }
    }
}

impl TypeProvider for Sections {
    fn category(&self, s: &Subject) -> Option<String> {
        Self::of(s).map(|_| "section".to_string())
    }
    fn options(&self, app: &App, _: &str, _: Language) -> Vec<Choice> {
        choices(app.document.section_types().iter().map(|t| (t.name.clone(), t.name.clone())))
    }
    fn current(&self, app: &App, s: &Subject) -> Option<String> {
        app.document.section_type_of(Self::of(s)?).map(|t| t.name.clone())
    }
    fn retype(&self, _: &App, s: &Subject, id: &str) -> Option<Retyped> {
        let k = Self::of(s)?;
        let id = id.to_string();
        Some(Retyped::Mark(Box::new(move |app| {
            app.document.set_section_type(k, &id);
        })))
    }
    fn can_make(&self, s: &Subject) -> bool {
        Self::of(s).is_some()
    }
    fn make_document(&self, app: &App, s: &Subject) -> Option<Box<dyn FnOnce(&mut App) -> Option<String>>> {
        let section = app.document.sections().get(Self::of(s)?)?;
        let (kind, depth, scale) = (section.kind, section.depth, section.scale);
        Some(Box::new(move |app| {
            let taken: Vec<String> = app.document.section_types().iter().map(|t| t.name.clone()).collect();
            let name = own_name(&taken);
            app.document.set_section_type_values(SectionType { name: name.clone(), kind, depth, scale });
            Some(name)
        }))
    }
    fn duplicable(&self, app: &App, id: &str) -> bool {
        app.document.section_types().iter().any(|t| t.name == id)
    }
    fn duplicate(&self, app: &mut App, id: &str, _: Language) -> Option<String> {
        let mut copy = app.document.section_types().iter().find(|t| t.name == id)?.clone();
        let taken: Vec<String> = app.document.section_types().iter().map(|t| t.name.clone()).collect();
        copy.name = copy_name(id, &taken);
        let name = copy.name.clone();
        app.document.set_section_type_values(copy);
        Some(name)
    }
    fn deletable(&self, app: &App, id: &str) -> bool {
        id != STANDARD_TYPE && self.duplicable(app, id)
    }
    fn delete(&self, app: &mut App, id: &str) -> bool {
        app.document.remove_section_type(id)
    }
    fn fields(&self, app: &App, id: &str, l: Language) -> Vec<TypeField> {
        let Some(t) = app.document.section_types().iter().find(|t| t.name == id) else { return Vec::new() };
        vec![
            name_field(l, id),
            TypeField { key: "kind", label: l.text("Soort (section, elevation)", "Kind (section, elevation)").to_string(), value: t.kind.key().to_string(), editable: true },
            TypeField { key: "depth", label: l.text("Kijkdiepte [m]", "Depth looked [m]").to_string(), value: shown(t.depth), editable: true },
            TypeField { key: "scale", label: l.text("Schaal (1 :)", "Scale (1 :)").to_string(), value: shown(t.scale), editable: true },
        ]
    }
    fn set_field(&self, app: &mut App, id: &str, key: &str, value: &str) -> Option<String> {
        let mut t = app.document.section_types().iter().find(|t| t.name == id)?.clone();
        match key {
            "name" => return app.document.rename_section_type(id, value).then(|| value.trim().to_string()),
            "kind" => t.kind = match value.trim() {
                "section" => SectionKind::Section,
                "elevation" => SectionKind::Elevation,
                _ => return None,
            },
            "depth" => t.depth = number(value)?,
            "scale" => t.scale = number(value).filter(|s| *s >= 1.0)?,
            _ => return None,
        }
        app.document.set_section_type_values(t);
        Some(id.to_string())
    }
}

/// The grid lines.
pub struct Grids;

impl Grids {
    fn name_of(app: &App, s: &Subject) -> Option<String> {
        match s {
            Subject::Grid(k) => app.modeller.model.grids().get(*k).map(|g| g.name.clone()),
            _ => None,
        }
    }
}

impl TypeProvider for Grids {
    fn category(&self, s: &Subject) -> Option<String> {
        matches!(s, Subject::Grid(_)).then(|| "grid".to_string())
    }
    fn options(&self, app: &App, _: &str, _: Language) -> Vec<Choice> {
        choices(app.document.grid_types().iter().map(|t| (t.name.clone(), t.name.clone())))
    }
    fn current(&self, app: &App, s: &Subject) -> Option<String> {
        Some(app.document.grid_type_of(&Self::name_of(app, s)?).name.clone())
    }
    fn retype(&self, app: &App, s: &Subject, id: &str) -> Option<Retyped> {
        let (grid, id) = (Self::name_of(app, s)?, id.to_string());
        Some(Retyped::Mark(Box::new(move |app| {
            app.document.set_grid_type(&grid, &id);
        })))
    }
    fn duplicable(&self, app: &App, id: &str) -> bool {
        app.document.grid_types().iter().any(|t| t.name == id)
    }
    fn duplicate(&self, app: &mut App, id: &str, _: Language) -> Option<String> {
        let mut copy = app.document.grid_types().iter().find(|t| t.name == id)?.clone();
        let taken: Vec<String> = app.document.grid_types().iter().map(|t| t.name.clone()).collect();
        copy.name = copy_name(id, &taken);
        let name = copy.name.clone();
        app.document.set_grid_type_values(copy);
        Some(name)
    }
    fn deletable(&self, app: &App, id: &str) -> bool {
        id != STANDARD_TYPE && self.duplicable(app, id)
    }
    fn delete(&self, app: &mut App, id: &str) -> bool {
        app.document.remove_grid_type(id)
    }
    fn fields(&self, app: &App, id: &str, l: Language) -> Vec<TypeField> {
        let Some(t) = app.document.grid_types().iter().find(|t| t.name == id) else { return Vec::new() };
        vec![
            name_field(l, id),
            TypeField { key: "bubble", label: l.text("Straal van de bel [mm op papier]", "Bubble radius [mm on paper]").to_string(), value: shown(t.bubble), editable: true },
            TypeField { key: "extension", label: l.text("Doorloop voorbij de einden [m]", "Run past the ends [m]").to_string(), value: shown(t.extension), editable: true },
        ]
    }
    fn set_field(&self, app: &mut App, id: &str, key: &str, value: &str) -> Option<String> {
        let mut t = app.document.grid_types().iter().find(|t| t.name == id)?.clone();
        match key {
            "name" => return app.document.rename_grid_type(id, value).then(|| value.trim().to_string()),
            "bubble" => t.bubble = number(value)?,
            "extension" => t.extension = value.trim().replace(',', ".").parse::<f64>().ok().filter(|e| e.is_finite() && *e >= 0.0)?,
            _ => return None,
        }
        app.document.set_grid_type_values(t);
        Some(id.to_string())
    }
}

/// The titles of the views on a sheet.
pub struct ViewTitles;

impl ViewTitles {
    fn of<'s>(s: &'s Subject) -> Option<(&'s str, usize)> {
        match s {
            Subject::Mark(Mark::ViewTitle(sheet, k)) => Some((sheet, *k)),
            _ => None,
        }
    }
    fn get(app: &App, id: &str) -> Option<crate::document::ViewTitleType> {
        app.document.view_title_types().iter().find(|t| t.name == id).cloned()
    }
}

impl TypeProvider for ViewTitles {
    fn category(&self, s: &Subject) -> Option<String> {
        Self::of(s).map(|_| "text".to_string())
    }
    fn options(&self, app: &App, _: &str, _: Language) -> Vec<Choice> {
        choices(app.document.view_title_types().iter().map(|t| (t.name.clone(), t.name.clone())))
    }
    fn current(&self, app: &App, s: &Subject) -> Option<String> {
        let (sheet, k) = Self::of(s)?;
        let view = app.document.sheet(sheet)?.views.get(k)?;
        // (a caption a drawing gives itself is of no type until it gets one)
        app.document.placed_caption(view).is_none().then(|| app.document.view_title_type_of(view).name.clone())
    }
    fn retype(&self, _: &App, s: &Subject, id: &str) -> Option<Retyped> {
        let (sheet, k) = Self::of(s)?;
        let (sheet, id) = (sheet.to_string(), id.to_string());
        Some(Retyped::Mark(Box::new(move |app| {
            app.document.set_placed_title_type(&sheet, k, &id);
        })))
    }
    fn duplicable(&self, app: &App, id: &str) -> bool {
        Self::get(app, id).is_some()
    }
    fn duplicate(&self, app: &mut App, id: &str, _: Language) -> Option<String> {
        let mut copy = Self::get(app, id)?;
        let taken: Vec<String> = app.document.view_title_types().iter().map(|t| t.name.clone()).collect();
        copy.name = copy_name(id, &taken);
        let name = copy.name.clone();
        app.document.set_view_title_type(copy);
        Some(name)
    }
    fn deletable(&self, app: &App, id: &str) -> bool {
        id != STANDARD_TYPE && self.duplicable(app, id)
    }
    fn delete(&self, app: &mut App, id: &str) -> bool {
        app.document.remove_view_title_type(id)
    }
    fn fields(&self, app: &App, id: &str, l: Language) -> Vec<TypeField> {
        let Some(t) = Self::get(app, id) else { return Vec::new() };
        let field = |key, label: &str, value: f64| TypeField { key, label: label.to_string(), value: shown(value), editable: true };
        vec![
            name_field(l, id),
            field("size", l.text("Hoogte naam [mm op papier]", "Height of the name [mm on paper]"), t.size * 1000.0),
            field("scale_size", l.text("Hoogte schaal [mm op papier; 0: geen]", "Height of the scale [mm on paper; 0: none]"), t.scale_size * 1000.0),
            field("line", l.text("Lijn onder de naam [mm; 0: geen]", "Line under the name [mm; 0: none]"), t.line),
        ]
    }
    fn set_field(&self, app: &mut App, id: &str, key: &str, value: &str) -> Option<String> {
        let mut t = Self::get(app, id)?;
        let or_none = || value.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0);
        match key {
            "name" => return app.document.rename_view_title_type(id, value).then(|| value.trim().to_string()),
            "size" => t.size = metres(value)?,
            "scale_size" => t.scale_size = or_none()? / 1000.0,
            "line" => t.line = or_none()?,
            _ => return None,
        }
        app.document.set_view_title_type(t);
        Some(id.to_string())
    }
}
