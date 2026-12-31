use crate::app::common::levels::level_form;
use crate::app::common::view_props::{field_row, Choice};
use crate::app::App;
use openaec_ui::design::widgets as w;
use crate::app::Message;
use crate::icons;
use crate::theme::Palette;
use iced::widget::text::Wrapping;
use iced::widget::column;
use iced::widget::container;
use iced::widget::row;
use iced::widget::rule;
use iced::widget::scrollable;
use iced::widget::text;
use iced::widget::Column;
use iced::Center;
use iced::Element;
use iced::Fill;
use iced::Padding;
use openaec_ui::Language;
use std::sync::Arc;
use iced::FillPortion;
use crate::app::prop_row;
use super::*;

/// For how many values of a colour scheme the right pane has a field for their colour.
const SCHEME_COLOURS: usize = 60;

/// A button of a pane that does what it says, beside the one that matters most.
fn plain(p: Palette, label: &str, message: Message) -> Element<'static, Message> {
    w::button(p.look, label, w::ButtonKind::Secondary, w::Density::Compact, None, Some(message))
}

#[easy_ext::ext(ComposedExt)]
pub impl App {
    /// The explorer pane: its tabs, then the tab shown.
    fn explorer_body(&self, p: Palette, l: Language) -> Element<'static, Message> {
        // the Modeller's project browser comes first; outside the Modeller it is not there
        let browser = self.has_project_browser();
        let mut choices = vec![
            (ExplorerTab::Model, l.text("Model", "Model").to_string()),
            (ExplorerTab::Elements, l.text("Onderdelen", "Element tree").to_string()),
            (ExplorerTab::Levels, l.text("Niveaus", "Levels").to_string()),
            (ExplorerTab::Views, l.text("Weergaven", "Views").to_string()),
            (ExplorerTab::Library, l.text("Bibliotheek", "Library").to_string()),
        ];
        if browser {
            choices.insert(0, (ExplorerTab::Project, l.text("Project", "Project").to_string()));
        }
        let shown = match self.explorer_tab {
            ExplorerTab::Project if !browser => ExplorerTab::Model,
            t => t,
        };
        // each tab is named, so a remote client (ui_controls, ui_press) finds it
        let tabs = w::choice_bar(p.look, w::ChoiceWeight::Main, &choices, &[], 3, shown, Message::ExplorerTab);
        let body = match self.explorer_tab {
            ExplorerTab::Project if browser => self.project_browser(p, l),
            ExplorerTab::Model | ExplorerTab::Project => self.model_body(p, l),
            ExplorerTab::Elements => self.elements_body(p, l),
            ExplorerTab::Levels => self.levels_body(p, l),
            ExplorerTab::Views => self.views_body(p, l),
            ExplorerTab::Library => self.library_body(p, l),
        };
        column![tabs, rule::horizontal(1), body].spacing(6).into()
    }

    /// The Levels tab.
    fn levels_body(&self, p: Palette, l: Language) -> Element<'static, Message> {
        if self.model.is_none() {
            return w::empty_note(p.look, l.text("Geen model geopend", "No model loaded"));
        }
        let levels = self.document.levels();
        let mut body = Column::new().spacing(1);
        body = body.push(crate::app::list_header(p, l.text("Niveaus", "Levels"), levels.len(), None, None));
        body = body.push(self.reference_height_section(p, l));
        match &self.level_form {
            Some(form) => body = body.push(level_form(p, l, form)),
            None => {
                // (named, so a screen reader and the remote control find it: it opens the form)
                body = body.push(crate::app::adding_row(p, l.text("Niveau toevoegen", "Add level"), l.text("Nieuw niveau", "New level"), None, Message::NewLevel(l.text("Niveau", "Level"))));
            }
        }
        if levels.is_empty() && self.level_form.is_none() {
            let none = l.text("Dit model heeft geen niveaus. Voeg er een toe.", "This model has no levels. Add one.");
            body = body.push(w::empty_note(p.look, none));
        }
        let project = &self.model.as_ref().unwrap().project;
        let mut sites = std::collections::BTreeMap::new();
        for level in levels.iter().rev() {
            let branch = project.level_branches.get(&level.path);
            let site = branch.and_then(|b| b.site.clone()).unwrap_or_else(|| (String::new(), "Site".into()));
            let building = branch.and_then(|b| b.building.clone()).unwrap_or_else(|| (String::new(), l.text("Gebouw", "Building").into()));
            sites.entry(site).or_insert_with(std::collections::BTreeMap::new)
                .entry(building).or_insert_with(Vec::new).push(level);
        }
        let group = |key: String, title: String, left: f32, count: usize| {
            let open = !self.folded.contains(&key);
            container(w::expander(p.look, &title, None, Some(count.to_string()), open, Message::ToggleFolder(key))).padding(Padding { left, ..Padding::ZERO })
        };
        let mixed = self.document.levels().iter().any(|level| !level.added);
        for ((site_id, site_name), buildings) in sites {
            let key = format!("levels/site/{site_id}");
            let closed = self.folded.contains(&key);
            body = body.push(group(key,site_name,5.,buildings.len()));
            if closed { continue; }
            for ((building_id, name), storeys) in buildings {
                let key = format!("levels/building/{site_id}/{building_id}");
                let closed = self.folded.contains(&key);
                body = body.push(group(key,name,15.,storeys.len()));
                if closed { continue; }
                for level in storeys {
                    let height = format!("{} m", self.document.level_label(level.elevation));
                    let name = iced::widget::tooltip(
                        container(text(level.name.clone()).size(p.look.text.body).color(if level.added {p.accent} else {p.text})
                            .wrapping(Wrapping::None).width(Fill)).width(Fill).clip(true),
                        container(text(format!("{}  ·  {height}",level.name)).size(p.look.text.body)).padding(4).style(move |_| p.overlay()),
                        iced::widget::tooltip::Position::Top);
                    let elevation = text(height).size(p.look.text.label).color(p.text_secondary).wrapping(Wrapping::None);
                    let said = format!("{} {}", l.text("Onderlegger", "Underlay"), level.name);
                    let underlay = w::icon_button(p.look, icons::LAYERS, 20.0, false, &said, Some(Message::AddUnderlay(Arc::from(level.path.as_str()))));
                    // in the Modeller: the level's form in place of its row while it is edited
                    if let Some(form) = self.level_edit_form(&level.path, p, l) {
                        body = body.push(form);
                        continue;
                    }
                    let underlay = w::with_tooltip(p.look, underlay, l.text("Onderlegger toevoegen", "Add underlay"), None);
                    let mut item = row![name,elevation,underlay].spacing(3).align_y(Center);
                    // (said of the levels beside those of the file; where all are, it only takes the names' room)
                    if level.added && mixed && self.document.level_basis() != bim_core::LevelBasis::Both {
                        item = item.push(text(l.text("toegevoegd", "added")).size(p.look.text.label).color(p.accent).wrapping(Wrapping::None));
                    }
                    item = item.push(self.level_edit_button(&level.path, &level.name, p, l));
                    if level.added {
                        item = item.push(crate::app::remove_button(p, l, &level.name, Some(Message::RemoveLevel(Arc::from(level.path.as_str())))));
                    }
                    body = body.push(container(item).padding(Padding {left:24.,right:2.,..Padding::ZERO}).width(Fill));
                    if let Some(rows) = self.underlay_rows(&level.path, p, l) {
                        body = body.push(rows);
                    }
                }
            }
        }
        scrollable(body.padding(Padding { top: 0.0, right: 4.0, bottom: 8.0, left: 0.0 })).height(Fill).spacing(4).into()
    }

    /// Where the project's zero level lies above NAP, and what the levels are shown against.
    fn reference_height_section(&self, p: Palette, l: Language) -> Element<'static, Message> {
        let label = |s: &str| w::note(p.look, s);
        let typed = match &self.reference_draft {
            Some(draft) => draft.clone(),
            None => self.document.reference_height().map_or_else(String::new, |h| format!("{h:.3}")),
        };
        let height = w::text_field_named(p.look, l.text("Peil boven NAP (m)", "Zero level above NAP (m)"), "0.000", &typed, Some(Message::ReferenceHeight), None, w::Density::Regular, None);
        // (only a project modelled here has rooms whose walls and floors go by it)
        let ground = self.modeller.in_modeller.then(|| {
            let name = l.text("Maaiveld t.o.v. peil (m)", "Ground against zero level (m)");
            let typed = self.ground_draft.clone().unwrap_or_else(|| self.document.ground_height().map_or_else(String::new, |h| format!("{h:.3}")));
            column![label(name), w::text_field_named(p.look, name, "0.000", &typed, Some(Message::GroundHeight), None, w::Density::Regular, None)].spacing(4)
        });
        let choices = [
            (bim_core::LevelBasis::Peil, l.text("Peil", "Zero level").to_string()),
            (bim_core::LevelBasis::Nap, l.text("NAP", "NAP").to_string()),
            (bim_core::LevelBasis::Both, l.text("Beide", "Both").to_string()),
        ];
        let bases = w::choice_bar(p.look, w::ChoiceWeight::Setting, &choices, &[], 3, self.document.level_basis(), Message::LevelBasis);
        container(
            column![label(l.text("Peil boven NAP (m)", "Zero level above NAP (m)")), height, ground, label(l.text("Hoogten t.o.v.", "Heights relative to")), bases].spacing(4),
        )
        .padding([6, 8])
        .width(Fill)
        .into()
    }

    /// The right pane: its tabs, then the tab shown.
    fn properties_body(&self, p: Palette, l: Language) -> Element<'static, Message> {
        self.properties_body_for(p, l, true, false)
    }

    /// The right pane, with the GIS and Geo tabs only where `geo` (the GIC product): elsewhere
    /// they are not there, and a GIS or Geo tab opened by something else shows the properties.
    /// `sketch_on_ribbon`: the ribbon shows the tools of the open sketch, so the pane does not.
    fn properties_body_for(&self, p: Palette, l: Language, geo: bool, sketch_on_ribbon: bool) -> Element<'static, Message> {
        let shown = match self.side_tab {
            SideTab::Gis | SideTab::Geo if !geo => SideTab::Properties,
            t => t,
        };
        let mut choices = vec![(SideTab::Properties, l.text("Eigenschappen", "Properties").to_string()), (SideTab::Layers, l.text("Lagen", "Layers").to_string())];
        if geo {
            choices.push((SideTab::Gis, "GIS".to_string()));
            choices.push((SideTab::Geo, "Geo".to_string()));
        }
        choices.push((SideTab::Frames, l.text("Kozijnen", "Frames").to_string()));
        // five beside each other would run into one another
        let per_bar = if choices.len() > 4 { 3 } else { 4 };
        let tabs = w::choice_bar(p.look, w::ChoiceWeight::Main, &choices, &[], per_bar, shown, Message::SideTab);
        let body = match shown {
            SideTab::Properties => self.properties_tab(p, l, sketch_on_ribbon),
            SideTab::Layers => self.layers_tab(p, l),
            SideTab::Gis => self.gis_tab(p, l),
            SideTab::Geo => self.geo_tab(p, l),
            SideTab::Frames => self.frames_tab(p, l),
        };
        column![tabs, rule::horizontal(1), body].spacing(6).into()
    }

    /// The workspace: the shown sheet, or the viewport with the table of the shown schedule
    /// under it.
    /// What the workspace shows: the view worked in, and beside it another one when two are asked
    /// for (WT). A frame in the accent colour says which of the two is worked in.
    fn workspace_view(&self, p: Palette, l: Language) -> Element<'_, Message> {
        use super::viewport::ViewportExt;
        let one = self.workspace_page(p, l);
        // (the documents of the project fill the workspace)
        let Some(beside) = self.beside.as_ref().filter(|_| self.model.is_some() && !self.docs.shown && !matches!(self.status, Status::Loading { .. })) else { return one };
        let frame = container(iced::widget::Space::new().width(iced::Fill).height(iced::Fill)).width(iced::Fill).height(iced::Fill).style(move |_| container::Style { border: iced::Border { color: p.accent, width: 1.5, radius: 0.0.into() }, ..Default::default() });
        fn half<'a>(view: Element<'a, Message>) -> container::Container<'a, Message> {
            container(view).width(FillPortion(1)).height(iced::Fill).clip(true)
        }
        let worked = half(iced::widget::stack![one, frame].width(iced::Fill).height(iced::Fill).into());
        let other = half(self.view_beside(p, l, beside));
        let line = rule::vertical(1);
        if beside.right { iced::widget::row![other, line, worked].into() } else { iced::widget::row![worked, line, other].into() }
    }

    fn workspace_page(&self, p: Palette, l: Language) -> Element<'_, Message> {
        // Docs: the project folder fills the workspace, also without a model
        if self.docs.shown {
            return self.docs_page(p, l);
        }
        if let Some(sheet) = self.doc_sheet_workspace(p, l) {
            return sheet;
        }
        if let Some(draft) = self.active_draft.and_then(|i| self.drafts().get(i)) {
            return self.draft_view_element(p, l, draft);
        }
        if let Some(sheet) = self.active_sheet.and_then(|i| self.sheets().get(i)) {
            // the sheet alone: its export is in the right pane
            return self.sheet_view_element(p, l, sheet);
        }
        let viewport = self.viewport_view(p, l);
        // nothing stands over the viewport: what a view or a tool offers is in the right pane
        // the IFCX page: the file fills the workspace
        if self.ifc.shown && self.ifc.full && self.ifc.structure.is_some() {
            return container(self.ifc_panel(p, l)).width(iced::Fill).height(iced::Fill).style(move |_| p.panel()).into();
        }
        if self.ifc.shown && self.ifc.structure.is_some() {
            return column![container(viewport).height(FillPortion(1)), rule::horizontal(1), container(self.ifc_panel(p, l)).height(FillPortion(1)).style(move |_| p.panel())].into();
        }
        let Some((i, s)) = self.active_schedule.and_then(|i| Some((i, self.schedules.get(i)?))) else {
            return viewport;
        };
        column![
            container(viewport).height(FillPortion(3)),
            rule::horizontal(1),
            container(self.schedule_table(p, l, i, s)).height(FillPortion(2)).style(move |_| p.panel()),
        ]
        .into()
    }

    /// The rows of the drawing set that annotates view `path` (`section`: a section or an
    /// elevation, else a floor plan), and when its rules are applied.
    fn drawing_set_rows(&self, mut rows: Column<'static, Message>, path: &str, section: bool, p: Palette, l: Language) -> Column<'static, Message> {
        // the drawing set whose rules annotate it, and when they are applied
        let lang = crate::app::kinds::library::explorer_tab::lang(l);
        let follows = self.document.view_annotation(path);
        let mut sets: Vec<Choice> = vec![Choice { key: String::new(), label: l.text("Geen", "None").to_string() }];
        // (the one it follows is said, whatever it is for)
        sets.extend(self.library.drawing_sets.iter().filter(|s| self.annotates_sections(s) == section || follows.set.as_ref() == Some(&s.key)).map(|s| Choice { key: s.key.clone(), label: s.name(lang).to_string() }));
        let now = sets.iter().find(|c| Some(&c.key) == follows.set.as_ref()).cloned().or_else(|| sets.first().cloned());
        rows = rows.push(w::select_row(p.look, l.text("Tekeningset", "Drawing set"), sets, now, |c: Choice| Message::ViewDrawingSet(Some(c.key).filter(|k| !k.is_empty()))));
        if follows.set.is_some() {
            use crate::document::AnnotateMode;
            let modes = vec![
                Choice { key: "auto".into(), label: l.text("Automatisch", "Automatic").to_string() },
                Choice { key: "manual".into(), label: l.text("Met de hand", "By hand").to_string() },
                Choice { key: "once".into(), label: l.text("Eenmaal automatisch", "Automatic once").to_string() },
            ];
            let now = modes.iter().find(|c| c.key == follows.mode.key()).cloned();
            rows = rows.push(w::select_row(p.look, l.text("Annotatie", "Annotation"), modes, now, |c: Choice| Message::ViewAnnotateMode(AnnotateMode::from_key(&c.key).unwrap_or_default())));
            rows = rows.push(plain(p, l.text("Nu toepassen", "Apply now"), Message::ViewAnnotateNow));
        }
        rows
    }

    /// The properties of the view whose layers the right pane shows: its name and kind, a floor
    /// plan's level, cut height and view depth, a section's length and depth, and how many
    /// layers it shows otherwise than the model. The name, heights and depths can be typed.
    fn view_properties(&self, p: Palette, l: Language) -> Option<Element<'static, Message>> {
        let of = self.layers_of()?;
        let row = |k: &str, v: String| prop_row(p, k.to_string(), v);
        let Some(path) = self.properties_view() else {
            let rows = column![row(l.text("Naam", "Name"), self.layers_view_name(&of, l)), row(l.text("Soort", "Kind"), l.text("3D-weergave", "3D view").into()), self.shadow_rows(p.look, l)];
            return Some(rows.spacing(5).into());
        };
        let field = |k: &str, f: ViewField| field_row(p, k, self.view_field_text(&path, f), f);
        let mut rows = column![field(l.text("Naam", "Name"), ViewField::Name)].spacing(5);
        if let Some(plan) = self.document.plan(&path) {
            if plan.drawing.as_deref() == Some("pile-schedule") {
                use crate::document::PileLegendField;
                let legend = &plan.presentation["legend"];
                let edit = |name: String, value: &str, field: PileLegendField| -> Element<'static, Message> {
                    let key: std::sync::Arc<str> = path.as_str().into();
                    w::text_row(p.look, &name, "", value, move |s| Message::PileLegendField(key.clone(), field.clone(), s), None)
                };
                let office = self.house.key.eq_ignore_ascii_case("3bm") || legend["layout"] == "pile-renvooi";
                if !office {
                    let choices = vec![
                        Choice { key: String::new(), label: l.text("Per paalpunt", "Per pile tip").to_string() },
                        Choice { key: "lengths".into(), label: l.text("Per lengte", "By length").to_string() },
                    ];
                    let now = choices.iter().find(|c| c.key == legend["layout"].as_str().unwrap_or("")).cloned();
                    let at: Arc<str> = path.as_str().into();
                    let label = l.text("Indeling", "Layout");
                    rows = rows.push(w::select_row(p.look, label, choices, now, move |c: Choice| Message::PileLegendField(at.clone(), PileLegendField::Layout, c.key)));
                }
                if office {
                    rows = rows.push(edit(l.text("Uitvoering", "Execution").into(), legend["execution"].as_str().unwrap_or(""), PileLegendField::Execution))
                        .push(edit(l.text("Funderingsadvies", "Foundation advice").into(), legend["advice"].as_str().unwrap_or(""), PileLegendField::Advice));
                }
                rows = rows.push(edit(l.text("Sondeerrapport", "Sounding report").into(), legend["report"].as_str().unwrap_or(""), PileLegendField::Report))
                    .push(edit(l.text("Peil t.o.v. NAP", "Datum relative to NAP").into(), legend["datum"].as_str().unwrap_or(""), PileLegendField::Datum));
                for entry in legend["rows"].as_array().into_iter().flatten() {
                    let Some(key) = entry["key"].as_str() else { continue };
                    let kind = entry["type"].as_str().unwrap_or("");
                    let toe = entry["toe"].as_f64().unwrap_or_default();
                    if office {
                        for (label, prop, field) in [
                        (l.text("O.K. voet [mm t.o.v. peil]", "Foot underside [mm from datum]"), "foot", PileLegendField::Foot(key.into())),
                        (l.text("B.K. ongesnelde paal [mm t.o.v. peil]", "Uncut pile head [mm from datum]"), "uncut", PileLegendField::Uncut(key.into())),
                        ] { rows = rows.push(edit(format!("{label} · {kind}"), legend[prop][key].as_str().unwrap_or(""), field)); }
                    }
                    let cutoff = if legend["cutoffLabel"].as_str().is_some_and(|s| s.starts_with("AFHAKMAAT")) {
                        l.text("Afhakmaat [mm]", "Cut-off dimension [mm]")
                    } else { l.text("Afhakhoogte", "Cut-off level") };
                    let caption = format!("{cutoff} · {kind} ({toe:+.2} m)");
                    rows = rows.push(edit(caption, legend["cutoffs"][key].as_str().unwrap_or(""), PileLegendField::Cutoff(key.to_owned())));
                }
                return Some(rows.into());
            }
            let level = self.document.level(&plan.level).map(|lv| lv.name.clone()).unwrap_or_default();
            let kind = match plan.kind {
                crate::document::PlanKind::Floor => l.text("Plattegrond", "Floor plan"),
                crate::document::PlanKind::Structural => l.text("Constructieve plattegrond", "Structural plan"),
                crate::document::PlanKind::Ceiling => l.text("Plafondplan", "Ceiling plan"),
                crate::document::PlanKind::StructuralUp => l.text("Constructieve plattegrond, omhoog gezien", "Structural plan, looking up"),
            };
            rows = rows
                .push(row(l.text("Soort", "Kind"), kind.into()))
                .push(row(l.text("Niveau", "Level"), level))
                .push(field(l.text("Snijhoogte (m)", "Cut height (m)"), ViewField::Cut))
                .push(field(l.text("Kijkdiepte (m)", "View depth (m)"), ViewField::Depth));
            // another plan of the kind that looks as this one should
            let like: Vec<Choice> = self.plans_like(&path).into_iter().map(|v| Choice { key: v.path.clone(), label: v.name.clone() }).collect();
            if !like.is_empty() && !plan.presentation["schedule"].is_object() {
                let label = l.text("Opmaak overnemen van", "Take looks from");
                rows = rows.push(w::select_row(p.look, label, like, None::<Choice>, |c: Choice| Message::ViewField(ViewField::Like, c.key)));
            }
            if plan.presentation["schedule"].is_object() {
                rows = rows.push(field(l.text("Kolomhoogte [mm op papier]", "Column height [mm on paper]"), ViewField::TableHigh));
            }
            // a plan of the piles: the numbers of the piles alone, or the caps and beams named too
            if plan.kind.looks_up() {
                let choices = vec![
                    Choice { key: String::new(), label: l.text("Palen, poeren en balken", "Piles, caps and beams").to_string() },
                    Choice { key: "piles".into(), label: l.text("Alleen palen", "Piles only").to_string() },
                ];
                let now = self.view_field_text(&path, ViewField::MemberNames);
                let now = choices.iter().find(|c| c.key == now).cloned();
                let label = l.text("Teksten bij", "Labels on");
                rows = rows.push(w::select_row(p.look, label, choices, now, |c: Choice| Message::ViewField(ViewField::MemberNames, c.key)));
            }
            // a plan of a floor: each plank with its mark, or each field with the way it spans
            if plan.kind == crate::document::PlanKind::Structural {
                let choices = vec![
                    Choice { key: String::new(), label: l.text("Platen met merk", "Planks with marks").to_string() },
                    Choice { key: "span".into(), label: l.text("Overspanning per veld", "Span of each field").to_string() },
                ];
                let now = self.view_field_text(&path, ViewField::FloorNames);
                let now = choices.iter().find(|c| c.key == now).cloned();
                let label = l.text("Vloeren", "Floors");
                rows = rows.push(w::select_row(p.look, label, choices, now, |c: Choice| Message::ViewField(ViewField::FloorNames, c.key)));
                // its beams and columns: with their strength and height, or their size alone
                let choices = vec![
                    Choice { key: String::new(), label: l.text("Maat, sterkte en hoogte", "Size, strength and height").to_string() },
                    Choice { key: "size".into(), label: l.text("Alleen de maat", "Size only").to_string() },
                ];
                let now = self.view_field_text(&path, ViewField::MemberNames);
                let now = choices.iter().find(|c| c.key == now).cloned();
                let label = l.text("Balken en kolommen", "Beams and columns");
                rows = rows.push(w::select_row(p.look, label, choices, now, |c: Choice| Message::ViewField(ViewField::MemberNames, c.key)));
                // its walls: what they are and how thick, or nothing
                let choices = vec![
                    Choice { key: String::new(), label: l.text("Geen tekst", "No text").to_string() },
                    Choice { key: "size".into(), label: l.text("Soort en dikte", "Kind and thickness").to_string() },
                ];
                let now = self.view_field_text(&path, ViewField::WallNames);
                let now = choices.iter().find(|c| c.key == now).cloned();
                let label = l.text("Wanden", "Walls");
                rows = rows.push(w::select_row(p.look, label, choices, now, |c: Choice| Message::ViewField(ViewField::WallNames, c.key)));
                // and what is written the same: at each of them, or once to an area
                let choices = vec![
                    Choice { key: String::new(), label: l.text("Overal", "Everywhere").to_string() },
                    Choice { key: "once".into(), label: l.text("Eén keer per gebied", "Once to an area").to_string() },
                ];
                let now = self.view_field_text(&path, ViewField::LabelRepeat);
                let now = choices.iter().find(|c| c.key == now).cloned();
                let label = l.text("Zelfde tekst", "Same label");
                rows = rows.push(w::select_row(p.look, label, choices, now, |c: Choice| Message::ViewField(ViewField::LabelRepeat, c.key)));
            }
            // its rooms or areas filled by a parameter, with a legend
            let scheme = self.document.colour_scheme(&path);
            let of = self.colours_what(&path);
            let keys = self.colour_scheme_keys(of);
            if scheme.is_some() || !keys.is_empty() {
                let mut by: Vec<Choice> = vec![Choice { key: String::new(), label: l.text("Geen", "None").to_string() }];
                by.extend(keys.iter().map(|k| Choice { key: k.clone(), label: k.clone() }));
                let now = scheme.as_ref().and_then(|s| by.iter().find(|c| c.key == s.by).cloned().or_else(|| Some(Choice { key: s.by.clone(), label: s.by.clone() }))).or_else(|| by.first().cloned());
                rows = rows.push(w::select_row(p.look, l.text("Kleurschema", "Colour scheme"), by, now, |c: Choice| Message::ViewField(ViewField::ColourScheme, c.key)));
            }
            if scheme.is_some() {
                let of_choices = vec![Choice { key: "rooms".into(), label: l.text("Ruimten", "Rooms").to_string() }, Choice { key: "areas".into(), label: l.text("Gebieden", "Areas").to_string() }];
                let now = of_choices.iter().find(|c| (c.key == "areas") == (of == crate::drawing::colour_fill::Of::Areas)).cloned();
                rows = rows.push(w::select_row(p.look, l.text("Kleurschema van", "Colour scheme of"), of_choices, now, |c: Choice| Message::ViewField(ViewField::ColourSchemeOf, c.key)));
                let places = [("beside", l.text("Naast de tekening", "Beside the drawing")), ("own", l.text("Eigen weergave", "View of its own")), ("none", l.text("Geen", "None"))];
                let places: Vec<Choice> = places.into_iter().map(|(key, label)| Choice { key: key.into(), label: label.to_string() }).collect();
                let now = self.colour_legend_place(&path);
                let now = places.iter().find(|c| c.key == now).cloned();
                rows = rows.push(w::select_row(p.look, l.text("Legenda", "Legend"), places, now, |c: Choice| Message::ViewField(ViewField::ColourLegend, c.key)));
                // the colour of each value, to type another (nothing: the usual one)
                let at: Arc<str> = Arc::from(path.as_str());
                for of in self.scheme_rows.get(&path).into_iter().flatten().take(SCHEME_COLOURS) {
                    let shown = self.scheme_colour_text(&path, of);
                    let name = if of.value.is_empty() { "-" } else { &of.value };
                    let (at, value) = (at.clone(), of.value.clone());
                    let input = w::text_field_named(p.look, name, "#rrggbb", &shown, Some(move |typed| Message::SchemeColour(at.clone(), value.clone(), typed)), None, w::Density::Compact, None);
                    let [r, g, b] = of.color;
                    let swatch = container(iced::widget::Space::new().width(14).height(14)).style(move |_| container::Style { background: Some(iced::Color::from_rgb8(r, g, b).into()), ..Default::default() });
                    let field = iced::widget::row![swatch, input].spacing(6).align_y(iced::Center);
                    rows = rows.push(w::control_row(p.look, name, field));
                }
            }
            rows = self.drawing_set_rows(rows, &path, false, p, l);
        } else if let Some(s) = self.document.section(&path).filter(|s| s.is_isometric()) {
            // seen from which corner
            let corners = [l.text("Zuidwest", "South-west"), l.text("Zuidoost", "South-east"), l.text("Noordoost", "North-east"), l.text("Noordwest", "North-west")];
            let choices: Vec<Choice> = corners.iter().enumerate().map(|(k, c)| Choice { key: k.to_string(), label: c.to_string() }).collect();
            let now = crate::app::drawings::isometric::isometric_corner(s).and_then(|k| choices.get(k).cloned());
            let at: Arc<str> = Arc::from(path.as_str());
            rows = rows
                .push(row(l.text("Soort", "Kind"), l.text("Isometrie", "Isometric view").into()))
                .push(w::select_row(p.look, l.text("Gezien uit", "Seen from"), choices, now, move |c: Choice| Message::IsometricFrom(at.clone(), c.key.parse().unwrap_or(0))));
        } else if let Some(s) = self.document.section(&path) {
            let length = (s.to[0] - s.from[0]).hypot(s.to[1] - s.from[1]);
            rows = rows
                .push(row(l.text("Soort", "Kind"), if s.kind == crate::document::SectionKind::Elevation { l.text("Aanzicht", "Elevation view") } else { l.text("Doorsnede", "Section") }.into()))
                .push(row(l.text("Lengte", "Length"), crate::document::millimetres_text(length, 0)));
            if s.level().is_some() {
                rows = rows.push(field(l.text("Snijhoogte (m)", "Cut height (m)"), ViewField::Cut));
            }
            rows = rows.push(field(l.text("Diepte (m)", "Depth (m)"), ViewField::Depth));
            if s.is_upright() {
                rows = self.drawing_set_rows(rows, &path, true, p, l);
            }
            // the bars of an element drawing: as lines or as thick as they are, and their colours
            if self.document.view_presentation(&path)["bars"] == true {
                let fields = [
                    (ViewField::BarLook, l.text("Staven als", "Bars as"), vec![("lines", l.text("Lijnen", "Lines")), ("thick", l.text("Werkelijke dikte", "Real thickness"))]),
                    (ViewField::BarColours, l.text("Kleur staven", "Colour bars by"), vec![("", l.text("Geen", "None")), ("diameter", l.text("Diameter", "Diameter")), ("kind", l.text("Soort", "Kind"))]),
                ];
                for (field, label, choices) in fields {
                    let choices: Vec<Choice> = choices.into_iter().map(|(key, label)| Choice { key: key.into(), label: label.to_string() }).collect();
                    let now = self.view_field_text(&path, field);
                    let now = choices.iter().find(|c| c.key == now).cloned();
                    rows = rows.push(w::select_row(p.look, label, choices, now, move |c: Choice| Message::ViewField(field, c.key)));
                }
            }
        } else if let Some(v) = self.document.view_3d(&path) {
            // the projection shown now in its tab, else as it was left
            let perspective = if self.active_plan.as_deref() == Some(path.as_str()) { !self.camera.ortho } else { v.camera.perspective };
            rows = rows
                .push(row(l.text("Soort", "Kind"), l.text("3D-weergave", "3D view").into()))
                .push(row(l.text("Projectie", "Projection"), if perspective { l.text("Perspectief", "Perspective") } else { l.text("Parallel", "Parallel") }.into()));
        }
        // the phase it stands in
        if self.annotates && self.modeller.in_modeller && self.document.view_3d(&path).is_none() {
            rows = rows.push(self.view_phase_rows(&path, p, l));
        }
        // a part of another view: which one, and the way to let it go on by itself
        if let Some(main) = self.document.main_view(&path).and_then(|main| self.document.view_name(main)) {
            rows = rows.push(row(l.text("Hoort bij", "Belongs to"), main.to_string()));
            if self.annotates {
                rows = rows.push(plain(p, l.text("Zelfstandig maken", "Make independent"), Message::MakeIndependent(path.as_str().into())));
            }
        }
        // the drawing template it follows: what it shows and how that is drawn
        if self.view_kind(&path).is_some() {
            let lang = crate::app::kinds::library::explorer_tab::lang(l);
            let mut templates: Vec<Choice> = vec![Choice { key: String::new(), label: l.text("Geen", "None").to_string() }];
            templates.extend(self.view_template_choices(&path, lang).into_iter().map(|(key, label)| Choice { key, label }));
            let now = templates.iter().find(|c| Some(c.key.as_str()) == self.view_template_of(&path)).cloned().or_else(|| templates.first().cloned());
            let label = l.text("Tekeningtemplate", "Drawing template");
            rows = rows.push(w::select_row(p.look, label, templates, now, |c: Choice| Message::ViewTemplateFollow(Some(c.key).filter(|k| !k.is_empty()))));
        }
        // its kind of drawing: picked from those of the drawing standard that are its kind of
        // view, with the scale it is drawn at and what the kind gives it
        if let Some(kind) = self.view_kind(&path) {
            let lang = crate::app::kinds::library::explorer_tab::lang(l);
            let kinds: Vec<Choice> = self.view_kinds(&path).iter().map(|k| Choice { key: k.key.clone(), label: k.names.get(lang).to_string() }).collect();
            let now = kinds.iter().find(|c| c.key == kind.key).cloned();
            let label = l.text("Tekeningsoort", "Kind of drawing");
            rows = rows.push(w::select_row(p.look, label, kinds, now, |c: Choice| Message::ViewKind(c.key)));
            let scale = self.document.view_scale(&path).unwrap_or(crate::document::SHEET_SCALE).round() as u32;
            let mut scales = kind.scales.clone();
            if !scales.contains(&scale) {
                scales.push(scale);
            }
            let scales: Vec<Choice> = scales.iter().map(|s| Choice { key: s.to_string(), label: bim_library::drawing::scale_text(*s) }).collect();
            let now = scales.iter().find(|c| c.key == scale.to_string()).cloned();
            let label = l.text("Schaal", "Scale");
            rows = rows.push(w::select_row(p.look, label, scales, now, |c: Choice| Message::ViewScale(c.key.parse().unwrap_or(100))));
            // its crop and the frame of it, when it is the view that shows
            if self.shown_view() == Some(path.as_str()) {
                let switch = |on: bool| {
                    let all = vec![Choice { key: "on".into(), label: l.text("Aan", "On").to_string() }, Choice { key: String::new(), label: l.text("Uit", "Off").to_string() }];
                    let now = all[usize::from(!on)].clone();
                    (all, Some(now))
                };
                let (all, now) = switch(self.shown_crop().is_some());
                rows = rows.push(w::select_row(p.look, l.text("Uitsnede", "Crop view"), all, now, |c: Choice| Message::CropView(!c.key.is_empty())));
                let (all, now) = switch(self.crop_shown);
                rows = rows.push(w::select_row(p.look, l.text("Kader zichtbaar", "Crop region visible"), all, now, |c: Choice| Message::CropRegionShown(!c.key.is_empty())));
            }
            rows = rows.push(field(l.text("Eigen schaal 1 :", "Own scale 1 :"), ViewField::Scale));
            let rules = self.view_rules(&path);
            rows = rows.push(row(l.text("Lijndiktes", "Line weights"), format!("{} / {} mm", rules.cut.width, rules.beyond.width)));
            // the kind's own fields open under the view's: what is set there holds for every
            // drawing of the kind
            let open = self.standard_view.picked == Some(crate::app::kinds::library::standards::Setting::Kind(kind.key.clone()));
            let label = if open { l.text("Soort sluiten", "Close the kind") } else { l.text("Soort bewerken", "Edit the kind") };
            rows = rows.push(plain(p, label, Message::ViewKindEdit(!open)));
            if open {
                rows = rows
                    .push(w::note(p.look, l.text("Wat je hier instelt, geldt voor elke tekening van deze soort.", "What is set here holds for every drawing of this kind.")))
                    .push(self.standard_pane(p, l));
            }
        }
        if self.annotates && self.document.view_3d(&path).is_none() {
            rows = rows.push(self.look_rows(&path, p, l));
        }
        let own = self.document.view_layers(&path).map_or(0, |o| o.len());
        let own = if own == 0 { l.text("zoals het model", "as the model").to_string() } else { own.to_string() };
        let hidden = self.document.view_hidden(&path).map_or(0, |h| h.len());
        let hidden = if hidden == 0 { l.text("geen", "none").to_string() } else { crate::app::format_count(hidden) };
        Some(rows.push(row(l.text("Eigen lagen", "Own layers"), own)).push(row(l.text("Verborgen elementen", "Hidden elements"), hidden)).into())
    }
}
