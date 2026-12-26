use crate::app::common::levels::level_form;
use crate::app::common::view_props::{field_row, pick_row, Choice};
use crate::app::App;
use openaec_ui::design::a11y::{node as named, Node, Role};
use crate::app::Message;
use crate::app::FONT;
use crate::app::FONT_BOLD;
use crate::icons;
use crate::theme::Palette;
use iced::widget::text::Wrapping;
use iced::widget::button;
use iced::widget::column;
use iced::widget::container;
use iced::widget::row;
use iced::widget::rule;
use iced::widget::scrollable;
use iced::widget::svg;
use iced::widget::text;
use iced::widget::text_input;
use iced::widget::Column;
use iced::Center;
use iced::Element;
use iced::Fill;
use iced::Padding;
use openaec_ui::Language;
use std::sync::Arc;
use iced::FillPortion;
use crate::app::prop_row;
use iced::Length;
use super::*;

/// For how many values of a colour scheme the right pane has a field for their colour.
const SCHEME_COLOURS: usize = 60;

#[easy_ext::ext(ComposedExt)]
pub impl App {
    /// The explorer pane: its tabs, then the tab shown.
    fn explorer_body(&self, p: Palette, l: Language) -> Element<'static, Message> {
        let tab = |label: &'static str, t: ExplorerTab| {
            let active = self.explorer_tab == t;
            // named, so a remote client (ui_controls, ui_press) finds the tabs
            named(
                button(text(label).size(12).font(if active { FONT_BOLD } else { FONT }))
                    .padding([4, 12])
                    .style(move |_, s| p.ribbon_button(active, s))
                    .on_press(Message::ExplorerTab(t)),
                Node::new(Role::ToggleButton, label).selected(active),
            )
        };
        // the Modeller's project browser comes first; outside the Modeller it is not there
        let browser = self.has_project_browser();
        let tabs = row![tab(l.text("Project", "Project"), ExplorerTab::Project)].spacing(2);
        let tabs = row![
            browser.then_some(tabs),
            tab(l.text("Model", "Model"), ExplorerTab::Model),
            tab(l.text("Onderdelen", "Element tree"), ExplorerTab::Elements),
            tab(l.text("Niveaus", "Levels"), ExplorerTab::Levels),
            tab(l.text("Weergaven", "Views"), ExplorerTab::Views),
            tab(l.text("Bibliotheek", "Library"), ExplorerTab::Library),
        ]
        .spacing(2)
        .wrap()
        .vertical_spacing(2);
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
            return text(l.text("Geen model geopend", "No model loaded")).size(12).color(p.text_muted).into();
        }
        let levels = self.document.levels();
        let mut body = Column::new().spacing(1);
        body = body.push(
            container(
                row![
                    text(l.text("Niveaus", "Levels")).size(12).font(FONT_BOLD).width(Fill),
                    text(levels.len().to_string()).size(11).color(p.text_secondary),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([4, 6])
            .style(move |_| p.panel_header()),
        );
        body = body.push(self.reference_height_section(p, l));
        match &self.level_form {
            Some(form) => body = body.push(level_form(p, l, form)),
            None => {
                let plus = svg(icons::handle(icons::ADD)).width(14).height(14).style(move |_, _| svg::Style { color: Some(p.accent) });
                let label = text(l.text("Niveau toevoegen", "Add level")).size(12).color(p.text);
                // (named, so a screen reader and the remote control find it: it opens the form)
                body = body.push(named(
                    button(row![plus, label].spacing(6).align_y(Center))
                        .padding([5, 8])
                        .width(Fill)
                        .style(move |_, s| p.row_button(s))
                        .on_press(Message::NewLevel(l.text("Niveau", "Level"))),
                    Node::new(Role::Button, l.text("Nieuw niveau", "New level")),
                ));
            }
        }
        if levels.is_empty() && self.level_form.is_none() {
            let none = l.text("Dit model heeft geen niveaus. Voeg er een toe.", "This model has no levels. Add one.");
            body = body.push(container(text(none).size(12).color(p.text_muted).wrapping(Wrapping::WordOrGlyph)).padding([4, 8]));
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
            let closed = self.folded.contains(&key);
            let label = format!("{}  {title}", if closed { "▸" } else { "▾" });
            named(button(row![
                text(label).font(FONT_BOLD).size(12).width(Fill).wrapping(Wrapping::None),
                text(count.to_string()).size(11).color(p.text_secondary),
            ].align_y(Center)).width(Fill)
                .padding(Padding {left, right:6., top:3., bottom:3.})
                .style(move |_, s| p.row_button(s)).on_press(Message::ToggleFolder(key)),
                Node::new(Role::Button, title))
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
                        container(text(level.name.clone()).size(11).color(if level.added {p.accent} else {p.text})
                            .wrapping(Wrapping::None).width(Fill)).width(Fill).clip(true),
                        container(text(format!("{}  ·  {height}",level.name)).size(12)).padding(4).style(move |_| p.overlay()),
                        iced::widget::tooltip::Position::Top);
                    let elevation = text(height).size(11).color(p.text_secondary).wrapping(Wrapping::None);
                    let underlay = named(
                        button(svg(icons::handle(icons::LAYERS)).width(14).height(14).style(move |_,_| svg::Style {color:Some(p.text_secondary)}))
                            .padding(3)
                            .style(move |_, s| p.row_button(s))
                            .on_press(Message::AddUnderlay(Arc::from(level.path.as_str()))),
                        Node::new(Role::Button, format!("{} {}", l.text("Onderlegger", "Underlay"), level.name)),
                    );
                    // in the Modeller: the level's form in place of its row while it is edited
                    if let Some(form) = self.level_edit_form(&level.path, p, l) {
                        body = body.push(form);
                        continue;
                    }
                    let underlay = iced::widget::tooltip(underlay,
                        container(text(l.text("Onderlegger toevoegen", "Add underlay")).size(11)).padding(4).style(move |_|p.overlay()),
                        iced::widget::tooltip::Position::Top);
                    let mut item = row![name,elevation,underlay].spacing(3).align_y(Center);
                    // (said of the levels beside those of the file; where all are, it only takes the names' room)
                    if level.added && mixed && self.document.level_basis() != bim_core::LevelBasis::Both {
                        item = item.push(text(l.text("toegevoegd", "added")).size(10).color(p.accent).wrapping(Wrapping::None));
                    }
                    item = item.push(self.level_edit_button(&level.path, &level.name, p, l));
                    if level.added {
                        let close = svg(svg::Handle::from_memory(openaec_ui::icons::Icon::Close.bytes()))
                            .width(12)
                            .height(12)
                            .style(move |_, _| svg::Style { color: Some(p.text_secondary) });
                        item = item.push(
                            named(
                                button(close).padding(3).style(move |_, s| p.row_button(s)).on_press(Message::RemoveLevel(Arc::from(level.path.as_str()))),
                                Node::new(Role::Button, format!("{} {}", l.text("Verwijderen", "Remove"), level.name)),
                            ),
                        );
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
        let label = |s: &'static str| text(s).size(11).color(p.text_secondary);
        let typed = match &self.reference_draft {
            Some(draft) => draft.clone(),
            None => self.document.reference_height().map_or_else(String::new, |h| format!("{h:.3}")),
        };
        let height = named(
            text_input("0.000", &typed).on_input(Message::ReferenceHeight).size(12).padding([5, 8]),
            Node::new(Role::TextField, l.text("Peil boven NAP (m)", "Zero level above NAP (m)")),
        );
        let basis = self.document.level_basis();
        let choice = |text_: &'static str, this: bim_core::LevelBasis| {
            named(
                button(text(text_).size(11)).padding([3, 10]).style(move |_, s| p.ribbon_button(basis == this, s)).on_press(Message::LevelBasis(this)),
                Node::new(Role::ToggleButton, text_).selected(basis == this),
            )
        };
        let bases = row![
            choice(l.text("Peil", "Zero level"), bim_core::LevelBasis::Peil),
            choice(l.text("NAP", "NAP"), bim_core::LevelBasis::Nap),
            choice(l.text("Beide", "Both"), bim_core::LevelBasis::Both),
        ]
        .spacing(4);
        container(
            column![label(l.text("Peil boven NAP (m)", "Zero level above NAP (m)")), height, label(l.text("Hoogten t.o.v.", "Heights relative to")), bases].spacing(4),
        )
        .padding([6, 8])
        .width(Fill)
        .into()
    }

    /// The right pane: its tabs, then the tab shown.
    fn properties_body(&self, p: Palette, l: Language) -> Element<'static, Message> {
        self.properties_body_for(p, l, true)
    }

    /// The right pane, with the GIS and Geo tabs only where `geo` (the GIC product): elsewhere
    /// they are not there, and a GIS or Geo tab opened by something else shows the properties.
    fn properties_body_for(&self, p: Palette, l: Language, geo: bool) -> Element<'static, Message> {
        let shown = match self.side_tab {
            SideTab::Gis | SideTab::Geo if !geo => SideTab::Properties,
            t => t,
        };
        let tab = |label: &'static str, t: SideTab| {
            let active = shown == t;
            named(
                button(text(label).size(12).font(if active { FONT_BOLD } else { FONT }))
                    .padding([4, 12])
                    .style(move |_, s| p.ribbon_button(active, s))
                    .on_press(Message::SideTab(t)),
                Node::new(Role::ToggleButton, label).selected(active),
            )
        };
        let mut tabs = row![tab(l.text("Eigenschappen", "Properties"), SideTab::Properties), tab(l.text("Lagen", "Layers"), SideTab::Layers)].spacing(2);
        if geo {
            tabs = tabs.push(tab("GIS", SideTab::Gis)).push(tab("Geo", SideTab::Geo));
        }
        tabs = tabs.push(tab(l.text("Kozijnen", "Frames"), SideTab::Frames));
        let body = match shown {
            SideTab::Properties => self.properties_tab(p, l),
            SideTab::Layers => self.layers_tab(p, l),
            SideTab::Gis => self.gis_tab(p, l),
            SideTab::Geo => self.geo_tab(p, l),
            SideTab::Frames => self.frames_tab(p, l),
        };
        column![tabs, rule::horizontal(1), body].spacing(6).into()
    }

    /// The workspace: the shown sheet, or the viewport with the table of the shown schedule
    /// under it.
    fn workspace_view(&self, p: Palette, l: Language) -> Element<'_, Message> {
        self.workspace_with_ribbon(p, l, false)
    }

    fn workspace_with_ribbon(&self, p: Palette, l: Language, sketch_ribbon: bool) -> Element<'_, Message> {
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
        let viewport = self.viewport_with_ribbon(p, l, sketch_ribbon);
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
        sets.extend(self.library.drawing_sets.iter().filter(|s| (s.kind == "section") == section).map(|s| Choice { key: s.key.clone(), label: s.name(lang).to_string() }));
        let now = sets.iter().find(|c| Some(&c.key) == follows.set.as_ref()).cloned().or_else(|| sets.first().cloned());
        let picked = openaec_ui::design::a11y::menu::pick_list(sets, now, |c: Choice| Message::ViewDrawingSet(Some(c.key).filter(|k| !k.is_empty()))).label(l.text("Tekeningset", "Drawing set")).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
        rows = rows.push(pick_row(p, l.text("Tekeningset", "Drawing set"), picked.into()));
        if follows.set.is_some() {
            use crate::document::AnnotateMode;
            let modes = vec![
                Choice { key: "auto".into(), label: l.text("Automatisch", "Automatic").to_string() },
                Choice { key: "manual".into(), label: l.text("Met de hand", "By hand").to_string() },
                Choice { key: "once".into(), label: l.text("Eenmaal automatisch", "Automatic once").to_string() },
            ];
            let now = modes.iter().find(|c| c.key == follows.mode.key()).cloned();
            let picked = openaec_ui::design::a11y::menu::pick_list(modes, now, |c: Choice| Message::ViewAnnotateMode(AnnotateMode::from_key(&c.key).unwrap_or_default())).label(l.text("Annotatie", "Annotation")).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
            rows = rows.push(pick_row(p, l.text("Annotatie", "Annotation"), picked.into()));
            rows = rows.push(button(text(l.text("Nu toepassen", "Apply now")).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(Message::ViewAnnotateNow));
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
            let rows = column![row(l.text("Naam", "Name"), self.layers_view_name(&of, l)), row(l.text("Soort", "Kind"), l.text("3D-weergave", "3D view").into())];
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
                    let node = Node::new(Role::TextField, name.clone()).value(value);
                    iced::widget::row![
                        text(name).size(12).color(p.text_secondary).width(Length::FillPortion(2)),
                        named(text_input("", value).size(12).padding([2,6]).width(Length::FillPortion(3))
                            .on_input(move |s| Message::PileLegendField(key.clone(), field.clone(), s)), node)
                    ].align_y(Center).spacing(8).into()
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
                    let picked = openaec_ui::design::a11y::menu::pick_list(choices, now, move |c: Choice| Message::PileLegendField(at.clone(), PileLegendField::Layout, c.key)).label(label).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
                    rows = rows.push(pick_row(p, label, picked.into()));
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
                let picked = openaec_ui::design::a11y::menu::pick_list(like, None::<Choice>, |c: Choice| Message::ViewField(ViewField::Like, c.key)).label(label).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
                rows = rows.push(pick_row(p, label, picked.into()));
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
                let picked = openaec_ui::design::a11y::menu::pick_list(choices, now, |c: Choice| Message::ViewField(ViewField::MemberNames, c.key)).label(label).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
                rows = rows.push(pick_row(p, label, picked.into()));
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
                let picked = openaec_ui::design::a11y::menu::pick_list(choices, now, |c: Choice| Message::ViewField(ViewField::FloorNames, c.key)).label(label).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
                rows = rows.push(pick_row(p, label, picked.into()));
                // its beams and columns: with their strength and height, or their size alone
                let choices = vec![
                    Choice { key: String::new(), label: l.text("Maat, sterkte en hoogte", "Size, strength and height").to_string() },
                    Choice { key: "size".into(), label: l.text("Alleen de maat", "Size only").to_string() },
                ];
                let now = self.view_field_text(&path, ViewField::MemberNames);
                let now = choices.iter().find(|c| c.key == now).cloned();
                let label = l.text("Balken en kolommen", "Beams and columns");
                let picked = openaec_ui::design::a11y::menu::pick_list(choices, now, |c: Choice| Message::ViewField(ViewField::MemberNames, c.key)).label(label).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
                rows = rows.push(pick_row(p, label, picked.into()));
                // its walls: what they are and how thick, or nothing
                let choices = vec![
                    Choice { key: String::new(), label: l.text("Geen tekst", "No text").to_string() },
                    Choice { key: "size".into(), label: l.text("Soort en dikte", "Kind and thickness").to_string() },
                ];
                let now = self.view_field_text(&path, ViewField::WallNames);
                let now = choices.iter().find(|c| c.key == now).cloned();
                let label = l.text("Wanden", "Walls");
                let picked = openaec_ui::design::a11y::menu::pick_list(choices, now, |c: Choice| Message::ViewField(ViewField::WallNames, c.key)).label(label).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
                rows = rows.push(pick_row(p, label, picked.into()));
                // and what is written the same: at each of them, or once to an area
                let choices = vec![
                    Choice { key: String::new(), label: l.text("Overal", "Everywhere").to_string() },
                    Choice { key: "once".into(), label: l.text("Eén keer per gebied", "Once to an area").to_string() },
                ];
                let now = self.view_field_text(&path, ViewField::LabelRepeat);
                let now = choices.iter().find(|c| c.key == now).cloned();
                let label = l.text("Zelfde tekst", "Same label");
                let picked = openaec_ui::design::a11y::menu::pick_list(choices, now, |c: Choice| Message::ViewField(ViewField::LabelRepeat, c.key)).label(label).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
                rows = rows.push(pick_row(p, label, picked.into()));
            }
            // its rooms or areas filled by a parameter, with a legend
            let scheme = self.document.colour_scheme(&path);
            let of = scheme.as_ref().map_or(crate::drawing::colour_fill::Of::Rooms, |s| s.of);
            let keys = self.colour_scheme_keys(of);
            if scheme.is_some() || !keys.is_empty() {
                let mut by: Vec<Choice> = vec![Choice { key: String::new(), label: l.text("Geen", "None").to_string() }];
                by.extend(keys.iter().map(|k| Choice { key: k.clone(), label: k.clone() }));
                let now = scheme.as_ref().and_then(|s| by.iter().find(|c| c.key == s.by).cloned().or_else(|| Some(Choice { key: s.by.clone(), label: s.by.clone() }))).or_else(|| by.first().cloned());
                let picked = openaec_ui::design::a11y::menu::pick_list(by, now, |c: Choice| Message::ViewField(ViewField::ColourScheme, c.key)).label(l.text("Kleurschema", "Colour scheme")).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
                rows = rows.push(pick_row(p, l.text("Kleurschema", "Colour scheme"), picked.into()));
            }
            if scheme.is_some() {
                let of_choices = vec![Choice { key: "rooms".into(), label: l.text("Ruimten", "Rooms").to_string() }, Choice { key: "areas".into(), label: l.text("Gebieden", "Areas").to_string() }];
                let now = of_choices.iter().find(|c| (c.key == "areas") == (of == crate::drawing::colour_fill::Of::Areas)).cloned();
                let picked = openaec_ui::design::a11y::menu::pick_list(of_choices, now, |c: Choice| Message::ViewField(ViewField::ColourSchemeOf, c.key)).label(l.text("Kleurschema van", "Colour scheme of")).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
                rows = rows.push(pick_row(p, l.text("Kleurschema van", "Colour scheme of"), picked.into()));
                let places = [("beside", l.text("Naast de tekening", "Beside the drawing")), ("own", l.text("Eigen weergave", "View of its own")), ("none", l.text("Geen", "None"))];
                let places: Vec<Choice> = places.into_iter().map(|(key, label)| Choice { key: key.into(), label: label.to_string() }).collect();
                let now = self.colour_legend_place(&path);
                let now = places.iter().find(|c| c.key == now).cloned();
                let picked = openaec_ui::design::a11y::menu::pick_list(places, now, |c: Choice| Message::ViewField(ViewField::ColourLegend, c.key)).label(l.text("Legenda", "Legend")).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
                rows = rows.push(pick_row(p, l.text("Legenda", "Legend"), picked.into()));
                // the colour of each value, to type another (nothing: the usual one)
                let at: Arc<str> = Arc::from(path.as_str());
                for of in self.scheme_rows.get(&path).into_iter().flatten().take(SCHEME_COLOURS) {
                    let shown = self.scheme_colour_text(&path, of);
                    let name = if of.value.is_empty() { "-" } else { &of.value };
                    let (at, value) = (at.clone(), of.value.clone());
                    let input = iced::widget::text_input("#rrggbb", &shown).on_input(move |typed| Message::SchemeColour(at.clone(), value.clone(), typed)).size(12).padding([2, 6]);
                    let [r, g, b] = of.color;
                    let swatch = container(iced::widget::Space::new().width(14).height(14)).style(move |_| container::Style { background: Some(iced::Color::from_rgb8(r, g, b).into()), ..Default::default() });
                    let field = iced::widget::row![swatch, crate::app::common::view_props::said_field(input, name, &shown)].spacing(6).align_y(iced::Center).width(Length::FillPortion(3));
                    rows = rows.push(pick_row(p, name, field.into()));
                }
            }
            rows = self.drawing_set_rows(rows, &path, false, p, l);
        } else if let Some(s) = self.document.section(&path).filter(|s| s.is_isometric()) {
            // seen from which corner
            let corners = [l.text("Zuidwest", "South-west"), l.text("Zuidoost", "South-east"), l.text("Noordoost", "North-east"), l.text("Noordwest", "North-west")];
            let choices: Vec<Choice> = corners.iter().enumerate().map(|(k, c)| Choice { key: k.to_string(), label: c.to_string() }).collect();
            let now = crate::app::drawings::isometric::isometric_corner(s).and_then(|k| choices.get(k).cloned());
            let at: Arc<str> = Arc::from(path.as_str());
            let picked = openaec_ui::design::a11y::menu::pick_list(choices, now, move |c: Choice| Message::IsometricFrom(at.clone(), c.key.parse().unwrap_or(0))).label(l.text("Gezien uit", "Seen from")).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
            rows = rows.push(row(l.text("Soort", "Kind"), l.text("Isometrie", "Isometric view").into())).push(pick_row(p, l.text("Gezien uit", "Seen from"), picked.into()));
        } else if let Some(s) = self.document.section(&path) {
            let length = (s.to[0] - s.from[0]).hypot(s.to[1] - s.from[1]);
            rows = rows
                .push(row(l.text("Soort", "Kind"), if s.kind == crate::document::SectionKind::Elevation { l.text("Aanzicht", "Elevation view") } else { l.text("Doorsnede", "Section") }.into()))
                .push(row(l.text("Lengte", "Length"), format!("{:.0} mm", length * 1000.0)));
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
                    let picked = openaec_ui::design::a11y::menu::pick_list(choices, now, move |c: Choice| Message::ViewField(field, c.key)).label(label).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
                    rows = rows.push(pick_row(p, label, picked.into()));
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
                rows = rows.push(button(text(l.text("Zelfstandig maken", "Make independent")).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(Message::MakeIndependent(path.as_str().into())));
            }
        }
        // the drawing template it follows: what it shows and how that is drawn
        if self.view_kind(&path).is_some() {
            let lang = crate::app::kinds::library::explorer_tab::lang(l);
            let mut templates: Vec<Choice> = vec![Choice { key: String::new(), label: l.text("Geen", "None").to_string() }];
            templates.extend(self.view_template_choices(&path, lang).into_iter().map(|(key, label)| Choice { key, label }));
            let now = templates.iter().find(|c| Some(c.key.as_str()) == self.view_template_of(&path)).cloned().or_else(|| templates.first().cloned());
            let label = l.text("Tekeningtemplate", "Drawing template");
            let picked = openaec_ui::design::a11y::menu::pick_list(templates, now, |c: Choice| Message::ViewTemplateFollow(Some(c.key).filter(|k| !k.is_empty()))).label(label).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
            rows = rows.push(pick_row(p, label, picked.into()));
        }
        // its kind of drawing: picked from those of the drawing standard that are its kind of
        // view, with the scale it is drawn at and what the kind gives it
        if let Some(kind) = self.view_kind(&path) {
            let lang = crate::app::kinds::library::explorer_tab::lang(l);
            let kinds: Vec<Choice> = self.view_kinds(&path).iter().map(|k| Choice { key: k.key.clone(), label: k.names.get(lang).to_string() }).collect();
            let now = kinds.iter().find(|c| c.key == kind.key).cloned();
            let label = l.text("Tekeningsoort", "Kind of drawing");
            let picked = openaec_ui::design::a11y::menu::pick_list(kinds, now, |c: Choice| Message::ViewKind(c.key)).label(label).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
            rows = rows.push(pick_row(p, label, picked.into()));
            let scale = self.document.view_scale(&path).unwrap_or(crate::document::SHEET_SCALE).round() as u32;
            let mut scales = kind.scales.clone();
            if !scales.contains(&scale) {
                scales.push(scale);
            }
            let scales: Vec<Choice> = scales.iter().map(|s| Choice { key: s.to_string(), label: bim_library::drawing::scale_text(*s) }).collect();
            let now = scales.iter().find(|c| c.key == scale.to_string()).cloned();
            let label = l.text("Schaal", "Scale");
            let picked = openaec_ui::design::a11y::menu::pick_list(scales, now, |c: Choice| Message::ViewScale(c.key.parse().unwrap_or(100))).label(label).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
            rows = rows.push(pick_row(p, label, picked.into()));
            rows = rows.push(field(l.text("Eigen schaal 1 :", "Own scale 1 :"), ViewField::Scale));
            let rules = self.view_rules(&path);
            rows = rows.push(row(l.text("Lijndiktes", "Line weights"), format!("{} / {} mm", rules.cut.width, rules.beyond.width)));
            // the kind's own fields open under the view's: what is set there holds for every
            // drawing of the kind
            let open = self.standard_view.picked == Some(crate::app::kinds::library::standards::Setting::Kind(kind.key.clone()));
            let label = if open { l.text("Soort sluiten", "Close the kind") } else { l.text("Soort bewerken", "Edit the kind") };
            rows = rows.push(button(text(label).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(Message::ViewKindEdit(!open)));
            if open {
                rows = rows
                    .push(text(l.text("Wat je hier instelt, geldt voor elke tekening van deze soort.", "What is set here holds for every drawing of this kind.")).size(11).color(p.text_muted).wrapping(Wrapping::Word))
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
