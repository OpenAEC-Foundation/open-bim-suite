//! The right pane of a sheet: its paper, its title block and house style, and its fields.

use super::*;
use openaec_ui::design::a11y::action::button;

impl App {
    /// The papers a sheet may have, by name: the usual ones, and the sheet formats of the house
    /// style that are none of those. A usual one the house style names is called as it says.
    pub fn sheet_papers(&self) -> Vec<(String, [f64; 2])> {
        let formats: Vec<(&str, [f64; 2])> = self.house.sheets.iter().map(|s| (s.key.as_str(), [s.width / 1000.0, s.height / 1000.0])).collect();
        let same = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4;
        let usual = PAPERS.iter().map(|&(name, size)| (formats.iter().find(|f| same(f.1, size)).map_or(name, |f| f.0).to_string(), size));
        let own = formats.iter().filter(|f| !PAPERS.iter().any(|p| same(p.1, f.1))).map(|f| (f.0.to_string(), f.1));
        usual.chain(own).collect()
    }

    /// The house styles to choose from: the suite's, each as it is kept on this machine when it
    /// is, the others kept, and the project's own when it is none of those.
    pub fn offered_styles(&self) -> Vec<bim_library::house::HouseStyle> {
        let mut styles = bim_library::house::HouseStyle::offered();
        for kept in &self.house_styles {
            match styles.iter_mut().find(|s| s.key == kept.key) {
                Some(style) => *style = kept.clone(),
                None => styles.push(kept.clone()),
            }
        }
        if !styles.iter().any(|s| s.key == self.house.key) {
            styles.push(bim_library::house::HouseStyle { frame: None, ..self.house.clone() });
        }
        styles
    }

    pub fn sheet_type_selector(&self, p: Palette, l: Language) -> Option<Element<'static, Message>> {
        let path = self.active_doc_sheet.as_ref()?;
        if self.sheet_pick == Some(SheetPick::Block) {
            // whose title block and frame it is, for every sheet
            let label = l.text("Tekeningkader (alle bladen)", "Drawing frame (all sheets)");
            let offered = self.offered_styles();
            let framed = &self.house.framed().key;
            let held = offered.iter().find(|s| s.key == *framed).map(|s| s.company.name.clone());
            let names: Vec<String> = offered.iter().map(|s| s.company.name.clone()).collect();
            let pick = iced::widget::pick_list(names, held, move |name| {
                let key = offered.iter().find(|s| s.company.name == name).map(|s| s.key.clone()).unwrap_or_default();
                Message::House(crate::app::kinds::library::house::HouseMessage::Frame(key))
            }).text_size(12).padding([2, 6]).width(Fill);
            let rows = iced::widget::Column::new().spacing(6)
                .push(text(l.text("Titelblok met kader", "Title block with frame")).font(FONT_BOLD).size(13))
                .push(text(label).size(12).color(p.text_secondary))
                .push(openaec_ui::design::a11y::named(pick, openaec_ui::design::a11y::Role::ComboBox, label));
            return Some(container(rows).padding([2, 8]).into());
        }
        let SheetPick::View(i) = self.sheet_pick? else { return None };
        let view = self.document.sheet(path)?.views.get(i)?;
        let data = self.document.view_presentation(&view.plan);
        let name = self.document.view_name(&view.plan).unwrap_or_default().to_owned();
        let schedule = data["schedule"].is_object();
        let kind = if schedule { l.text("Staat", "Schedule") }
            else if data["legend"].is_object() { l.text("Legenda", "Legend") }
            else if self.document.section(&view.plan).is_some() { l.text("Doorsnede", "Section") }
            else { l.text("Plattegrond", "Floor plan") };
        let mut rows = iced::widget::Column::new().spacing(6)
            .push(text(format!("{} · {kind}", l.text("Bladvenster", "Viewport"))).size(12).color(p.text_secondary))
            .push(text(name).font(FONT_BOLD).size(13));
        if self.annotates && !schedule {
            rows = rows.push(text(l.text("Beeldtitel", "View caption")).size(12).color(p.text_secondary));
            let mut options = Row::new().spacing(2);
            for (setting, word) in [(None, l.text("Standaard", "Default")), (Some(true), l.text("Met titel", "Titled")), (Some(false), l.text("Zonder titel", "Untitled"))] {
                let active = view.show_title == setting;
                options = options.push(button(text(word).size(11)).padding([4, 5])
                    .style(move |_, s| p.ribbon_button(active, s))
                    .on_press(Message::SetPlacedTitle(Arc::from(path.as_str()), i, setting)));
            }
            rows = rows.push(options.wrap());
            // the type of its title: how it looks (picked itself, the title shows what the type holds)
            let label = l.text("Type beeldtitel", "Type of the title");
            let names: Vec<String> = self.document.view_title_types().iter().map(|t| t.name.clone()).collect();
            let held = (self.document.placed_view_has_title(view) && self.document.placed_caption(view).is_none()).then(|| self.document.view_title_type_of(view).name.clone());
            let sheet: Arc<str> = Arc::from(path.as_str());
            let pick = openaec_ui::design::a11y::menu::pick_list(names, held, move |name| Message::SetTitleType(sheet.clone(), i, name)).placeholder(l.text("Geen type", "No type")).text_size(12).padding([2, 6]).width(Fill);
            rows = rows.push(text(label).size(12).color(p.text_secondary)).push(openaec_ui::design::a11y::named(pick, openaec_ui::design::a11y::Role::ComboBox, label));
        }
        Some(container(rows).padding([2, 8]).into())
    }

    /// The Sheet section of the right pane while a sheet is shown: its paper, its arranging, its
    /// export and the views to place on it; or, for what is picked on it, what can be done with
    /// that (a view's scale and crop, a text's wording, a dimension's side).
    pub fn sheet_properties(&self, p: Palette, l: Language) -> Option<Element<'static, Message>> {
        let path = self.active_doc_sheet.as_ref()?;
        if !self.annotates { return Some(self.export_control(p, l)); }
        let sheet = self.document.sheet(path)?;
        let key: Arc<str> = Arc::from(path.as_str());
        let small = |label: String, active: bool, message: Message| -> Element<'static, Message> {
            button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(active, s)).on_press(message).into()
        };
        let label = |words: &str| -> Element<'static, Message> { text(words.to_string()).size(12).color(p.text_secondary).into() };
        let choices = |items: Vec<Element<'static, Message>>| -> Element<'static, Message> { Row::with_children(items).spacing(4).wrap().into() };
        let mut rows = iced::widget::Column::new().spacing(6);
        // a tool on: what it waits for, and the wording of a text to place
        let hint = |words: &'static str| text(words).size(12).color(p.text_secondary);
        if self.dimension_tool {
            rows = rows.push(hint(l.text("Klik twee punten op een plattegrond; Esc breekt af.", "Click two points on a floor plan; Esc cancels.")));
        } else if self.note_tool {
            rows = rows.push(crate::app::view_props::said_field(iced::widget::text_input(l.text("Tekst", "Text"), &self.note_text).on_input(Message::NoteText).size(12).padding([3, 6]), l.text("Tekst", "Text"), &self.note_text));
            rows = rows.push(hint(l.text("Klik op een weergave waar de tekst komt.", "Click on a view where the text goes.")));
        } else if self.section_tool {
            rows = rows.push(hint(l.text(
                "Klik het begin en eind van de doorsnede op een plattegrond; hij kijkt naar links.",
                "Click where the section starts and ends on a floor plan; it looks to the left.",
            )));
        }
        // the drawing of an element: made again from what the element is now
        if let Some((_, outdated)) = self.drawn_element(path) {
            if outdated {
                rows = rows.push(hint(l.text(
                    "Gemaakt met een oudere versie: aanzicht, doorsneden en buigstaat staan nog in één weergave.",
                    "Made with an older version: the elevation, the sections and the bar schedule are still one view.",
                )));
            }
            rows = rows.push(small(l.text("Tekening opnieuw maken", "Make the drawing again").to_string(), outdated, Message::RemakeDrawing(key.clone(), l)));
        }
        if let Some(several) = self.several_on_sheet(p, l) {
            return Some(container(rows.push(several)).padding([2, 8]).into());
        }
        let picked_view = match self.sheet_pick {
            Some(SheetPick::View(i)) => sheet.views.get(i).map(|v| (i, v)),
            _ => None,
        };
        if let Some((i, view)) = picked_view {
            let schedule = &self.document.view_presentation(&view.plan)["schedule"];
            if let Some(records) = schedule["rows"].as_array() {
                rows = rows.push(label(&format!("{} {}", records.len(), l.text("rijen", "rows"))));
                rows = rows.push(small(l.text("Van blad halen", "Take off sheet").to_string(), false, Message::RemovePicked));
            } else if let Some(lines) = schedule["lines"].as_array() {
                // the general notes: what the model says stands there by itself, these are added
                rows = rows.push(label(l.text("Eigen regels", "Own lines")));
                let said = lines.iter().map(|t| t.as_str().unwrap_or_default().to_string()).chain([String::new()]);
                for (k, line) in said.enumerate() {
                    use openaec_ui::design::a11y::{node, Node, Role};
                    let of: Arc<str> = Arc::from(view.plan.as_str());
                    let input = iced::widget::text_input(l.text("Nieuwe regel", "New line"), &line).on_input(move |t| Message::GeneralNote(of.clone(), k, t)).size(12).padding([3, 6]);
                    rows = rows.push(node(input, Node::new(Role::TextField, &format!("{} {}", l.text("Regel", "Line"), k + 1)).value(line.clone())));
                }
                rows = rows.push(small(l.text("Van blad halen", "Take off sheet").to_string(), false, Message::RemovePicked));
            } else if schedule.is_object() {
                rows = rows.push(small(l.text("Van blad halen", "Take off sheet").to_string(), false, Message::RemovePicked));
            } else {
            rows = rows.push(label(l.text("Schaal", "Scale")));
            // the scales of its kind of drawing, the one it has here and the one it has of its own
            let mut scales: Vec<f64> = self.view_scales(&view.plan).into_iter().map(f64::from).collect();
            if scales.is_empty() {
                scales = SCALES.to_vec();
            }
            if !scales.contains(&view.scale) {
                scales.push(view.scale);
            }
            if let Some(own) = self.document.view_scale(&view.plan).filter(|own| !scales.contains(own)) {
                scales.push(own);
            }
            rows = rows.push(choices(scales.iter().map(|&scale| small(format!("1:{scale}"), view.scale == scale, Message::SetScale(key.clone(), i, scale))).collect()));
            if let Some((_, typed)) = &self.cut_edit {
                rows = rows.push(
                    row![
                        label(l.text("Snijhoogte (mm)", "Cut height (mm)")),
                        crate::app::view_props::said_field(iced::widget::text_input("1200", &crate::document::shown_mm(typed)).on_input(|s| Message::CutText(crate::document::typed_mm(&s))).on_submit(Message::ApplyCut).size(12).padding([3, 6]).width(64), l.text("Snijhoogte (mm)", "Cut height (mm)"), &crate::document::shown_mm(typed)),
                    ]
                    .spacing(8)
                    .align_y(Center),
                );
            }
            rows = rows.push(self.placed_rows(&key, i, view.at, p, l));
            let cropped = self.document.plan(&view.plan).filter(|p| p.crop.is_some());
            if cropped.is_some() {
                rows = rows.push(small(l.text("Bijsnijden opheffen", "Show all").to_string(), false, Message::CropPlan(Arc::from(view.plan.as_str()), None)));
            } else {
                rows = rows.push(text(l.text("sleep een rand om bij te snijden", "drag a side to crop")).size(12).color(p.text_muted));
            }
            rows = rows.push(choices(vec![
                small(l.text("Standaard maatvoering", "Standard dimensions").to_string(), false, Message::StandardDimensions(Arc::from(view.plan.as_str()))),
                small(l.text("Van blad halen", "Take off sheet").to_string(), false, Message::RemovePicked),
            ]));
            }
        } else if let Some(SheetPick::Title(i)) = self.sheet_pick {
            rows = rows.push(text(l.text("De titel hoort bij zijn aanzicht en gaat mee als dat verschuift.", "The title belongs to its view and goes along when that moves.")).size(12).color(p.text_muted).wrapping(iced::widget::text::Wrapping::Word));
            rows = rows.push(choices(vec![
                small(l.text("Terug onder het aanzicht", "Back under the view").to_string(), false, Message::MoveTitle(key.clone(), i, [0.0; 2])),
                small(l.text("Titel weglaten", "Leave out the title").to_string(), false, Message::RemovePicked),
            ]));
        } else if let Some(SheetPick::Note(..)) = self.sheet_pick {
            rows = rows.push(crate::app::view_props::said_field(iced::widget::text_input(l.text("Tekst", "Text"), &self.note_text).on_input(Message::NoteText).size(12).padding([3, 6]), l.text("Tekst", "Text"), &self.note_text));
            rows = rows.push(small(l.text("Tekst verwijderen", "Remove text").to_string(), false, Message::RemovePicked));
        } else if let Some(SheetPick::Dimension(i,k)) = self.sheet_pick {
            if let Some(v) = sheet.views.get(i) {
                rows = rows.push(self.reference_controls(&v.plan, k, l)).push(self.dimension_type_controls(&v.plan, k, p, l));
            }
            rows = rows.push(choices(vec![
                small(l.text("Andere kant", "Other side").to_string(), false, Message::FlipDimension),
                small(l.text("Maat verwijderen", "Remove dimension").to_string(), false, Message::RemovePicked),
            ]));
        } else {
            use bim_library::house::Field;
            for (heading, fields) in [
                (l.text("Projectgegevens", "Project information"), &[Field::Project, Field::ProjectNumber, Field::Client][..]),
                (l.text("Bladgegevens", "Sheet information"), &[Field::Title, Field::Number, Field::Revision, Field::Date, Field::Phase, Field::Status, Field::DrawnBy, Field::CheckedBy][..]),
            ] {
                rows = rows.push(text(heading).size(13).font(FONT_BOLD));
                for &field in fields {
                    let (nl, en) = field.label()?;
                    let path = key.clone();
                    let now = self.document.title_value(sheet, field);
                    let input = crate::app::view_props::said_field(iced::widget::text_input("", now)
                        .on_input(move |value| Message::SheetField(path.clone(), field, value)).size(12).padding([3, 6]), l.text(nl, en), now);
                    rows = rows.push(row![container(text(capital(l.text(nl, en))).size(12).color(p.text_secondary)).width(92), input].align_y(Center).spacing(4));
                }
            }
            if self.document.sheets().len() > 1 {
                rows = rows.push(small(l.text("Datum, fase, status en namen op alle bladen", "Date, phase, status and names on all sheets").to_string(), false, Message::SheetFieldsEverywhere(key.clone())));
            }
            rows = rows.push(row![container(label(l.text("Projectadres", "Project address"))).width(92),
                    crate::app::view_props::said_field(iced::widget::text_input("", &self.document.project_address).on_input(Message::ProjectAddress).size(12).padding([3,6]), l.text("Projectadres", "Project address"), &self.document.project_address)].align_y(Center).spacing(4));
                rows = rows.push(label(l.text("Revisies", "Revisions")));
                for (i, revision) in sheet.revisions.iter().enumerate() {
                    let (a,b) = (key.clone(),key.clone());
                    rows = rows.push(row![text(format!("{}.", (b'A'+i as u8) as char)).size(12),
                        crate::app::view_props::said_field(iced::widget::text_input(l.text("Datum", "Date"), &revision.date).on_input(move |v| Message::SheetRevision(a.clone(),i,true,v)).width(76).size(12), l.text("Datum", "Date"), &revision.date),
                        crate::app::view_props::said_field(iced::widget::text_input(l.text("Wijziging", "Change"), &revision.description).on_input(move |v| Message::SheetRevision(b.clone(),i,false,v)).size(12), l.text("Wijziging", "Change"), &revision.description)].align_y(Center).spacing(4));
                }
            }
            // (the title block picked: what it says, and no more)
            if self.sheet_pick == Some(SheetPick::Block) {
                return Some(container(rows).padding([2, 8]).into());
            }
            rows = rows.push(label(l.text("Tekeningkader (alle bladen)", "Drawing frame (all sheets)")));
            let framed = &self.house.framed().key;
            rows = rows.push(choices(self.offered_styles().into_iter().map(|s| small(s.company.name.clone(), s.key == *framed, Message::House(crate::app::kinds::library::house::HouseMessage::Frame(s.key.clone())))).collect()));
            rows = rows.push(label(l.text("Papier", "Paper")));
            rows = rows.push(choices(self.sheet_papers().into_iter().map(|(name, size)| small(name, sheet.paper == size, Message::SetPaper(key.clone(), size))).collect()));
            if !sheet.views.is_empty() {
                rows = rows.push(small(l.text("Indelen", "Arrange").to_string(), false, Message::ArrangeSheet(key.clone())));
            }
            rows = rows.push(self.export_control(p, l));
            rows = rows.push(label(l.text("Plaats op dit blad:", "Place on this sheet:")));
            let has_legend = sheet.views.iter().any(|v| self.document.view_drawing(&v.plan) == Some("pile-schedule"));
            if !has_legend && !self.document.levels().is_empty() {
                let name = l.text("Paallegenda", "Pile legend");
                rows = rows.push(small(name.into(), false, Message::PlacePileLegend(key.clone(), name)));
            }
            let has_notes = sheet.views.iter().any(|v| self.document.view_presentation(&v.plan)["schedule"]["of"] == "notes");
            if self.annotates && !has_notes && !self.document.levels().is_empty() {
                let name = l.text("Algemene opmerkingen", "General notes");
                rows = rows.push(small(name.into(), false, Message::PlaceGeneralNotes(key.clone(), name)));
            }
            let listed = self.schedules_to_place(sheet);
            if self.annotates && !listed.is_empty() && !self.document.levels().is_empty() {
                let (label, on) = (l.text("Staat", "Schedule"), key.clone());
                let picked = openaec_ui::design::a11y::menu::pick_list(listed, None::<String>, move |name: String| Message::PlaceSchedule(on.clone(), name)).label(label).placeholder(l.text("Staat…", "Schedule…")).text_size(12).padding([3, 8]).width(Fill);
                rows = rows.push(picked);
            }
            if self.document.plans().is_empty() && self.document.sections().is_empty() {
                rows = rows.push(text(l.text("maak eerst een plattegrond in Weergaven", "make a floor plan in Views first")).size(12).color(p.text_muted));
            }
            let views = self.document.plans().iter().map(|v| (&v.name, &v.path)).chain(self.document.sections().iter().map(|s| (&s.name, &s.path)));
            for (name, path) in views {
                rows = rows.push(
                    button(text(name.clone()).size(12))
                        .padding([3, 8])
                        .width(Fill)
                        .style(move |_, s| p.row_button(s))
                        .on_press(Message::PlaceOnSheet(key.clone(), Arc::from(path.as_str()))),
                );
            }
        Some(container(rows).padding([2, 8]).into())
    }
}
