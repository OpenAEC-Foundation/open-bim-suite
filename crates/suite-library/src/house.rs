//! The house style in the Library product: how an office's drawings and documents look
//! (`bim_library::house`), under the source Company.
//!
//! The page shows its colours, its typefaces and its sheet formats as tiles; a sheet format is
//! drawn with its margins and the title block in its corner. The right pane sets the office's
//! own data, its typefaces, the picked colour and how dimensions are written, under a sample
//! sheet that shows the style as it is set. What is typed is taken when the style still holds
//! together; otherwise it stays in its field and the pane says why not.
//!
//! How the house style writes dimensions is how the project's standard dimension type draws them:
//! a change of the one changes the other, and a button gives the drawings all of it. Texts and
//! labels follow its typeface and the text styles of its drawing standard in the same way.
//!
//! The house style is kept with the project, in its IFCX file, and a change of it is a step to
//! take back, as a change of the library or the drawing standard is.

use crate::app::{App, Message};
use crate::theme::Palette;
use crate::house_sample::HouseSampleExt;
use crate::MaterialsExt;
use crate::document::Tick;
use bim_library::house::carried::{Carried, Hatches};
use bim_library::house::{Colour, DimensionStyle, Field, HouseStyle, SheetFormat, Terminator};
use bim_library::{Lang, Names};
use iced::mouse;
use iced::widget::canvas::{self, Frame, Path, Stroke, Text};
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::menu::pick_list;
use iced::widget::{button, canvas as canvas_widget, column, container, row, text, text_input, Column, Space};
use iced::{Center, Color, Element, Fill, Length, Point, Rectangle, Size, Task};
use openaec_ui::design::a11y::{self, Role as Aria};
use openaec_ui::design::widgets as w;
use openaec_ui::Language;

pub use crate::app::kinds::library::house::Typed;

pub use crate::app::kinds::library::house::HouseMessage;

pub use crate::app::kinds::library::house::HouseView;

/// The roles a house style's colours have from the start: they are not removed.
const ROLES: [&str; 6] = ["primary", "secondary", "accent", "text", "muted", "background"];

fn name_mut(names: &mut Names, lang: Lang) -> &mut String {
    match lang {
        Lang::Nl => &mut names.nl,
        Lang::En => &mut names.en,
        Lang::De => &mut names.de,
        Lang::Fr => &mut names.fr,
    }
}

/// The mark at the end of a dimension line of the house style as a drawing draws it, and its
/// size there (metres on paper): a drawing has half the length of a stroke, and an arrow and a
/// dot whole.
fn end_of(d: &DimensionStyle) -> (Tick, f64) {
    let size = d.terminator_size / 1000.0;
    match d.terminator {
        Terminator::Tick => (Tick::Slash, size / 2.0),
        Terminator::Arrow => (Tick::Arrow, size),
        Terminator::Dot => (Tick::Dot, size),
    }
}

/// Gives `style`, a drawing's, all the house style says of dimensions.
pub fn take_dimensions(now: &DimensionStyle, style: &mut crate::document::DimensionStyle) {
    (style.tick, style.tick_size) = end_of(now);
    (style.size, style.font_size_pt) = (now.text_height / 1000.0, None);
    (style.gap, style.extension) = (now.gap / 1000.0, now.overshoot / 1000.0);
}

/// Gives `style` what differs between how the house style wrote dimensions (`was`) and how it
/// does now: what a drawing was given apart stays where the house style did not change.
pub fn follow_dimensions(was: &DimensionStyle, now: &DimensionStyle, style: &mut crate::document::DimensionStyle) {
    let mut all = style.clone();
    take_dimensions(now, &mut all);
    if (was.terminator, was.terminator_size) != (now.terminator, now.terminator_size) {
        (style.tick, style.tick_size) = (all.tick, all.tick_size);
    }
    if was.text_height != now.text_height {
        (style.size, style.font_size_pt) = (all.size, None);
    }
    if was.gap != now.gap {
        style.gap = all.gap;
    }
    if was.overshoot != now.overshoot {
        style.extension = all.extension;
    }
}

/// `typed` in field `field` of `style` (of colour `colour` for the colour's fields, of sheet
/// format `sheet` for the sheet's); none when it is no value for that field.
pub fn set(style: &HouseStyle, field: Typed, typed: &str, colour: Option<&str>, sheet: Option<&str>, lang: Lang) -> Option<HouseStyle> {
    let mut next = style.clone();
    let text = typed.to_string();
    let size = || crate::standards::number(typed);
    let format = next.sheets.iter_mut().find(|s| Some(s.key.as_str()) == sheet);
    match field {
        Typed::SheetKey => format?.key = text.trim().to_string(),
        Typed::SheetWidth => format?.width = size()?,
        Typed::SheetHeight => format?.height = size()?,
        Typed::SheetMargin(side) => *format?.margins.get_mut(side)? = size()?,
        Typed::Name => next.company.name = text,
        Typed::Address => next.company.address = text,
        Typed::Postcode => next.company.postcode = text,
        Typed::City => next.company.city = text,
        Typed::Country => next.company.country = text,
        Typed::Phone => next.company.phone = text,
        Typed::Email => next.company.email = text,
        Typed::Website => next.company.website = text,
        Typed::Slogan => next.company.slogan = text,
        Typed::Registration => next.company.registration = text,
        Typed::TextFont => next.fonts.text = text,
        Typed::HeadingFont => next.fonts.heading = text,
        Typed::Hex => next.colours.iter_mut().find(|c| Some(c.key.as_str()) == colour)?.rgb = crate::materials::colour_of(typed)?,
        Typed::ColourName => *name_mut(&mut next.colours.iter_mut().find(|c| Some(c.key.as_str()) == colour)?.names, lang) = text,
        Typed::TextHeight => next.dimensions.text_height = size()?,
        Typed::TerminatorSize => next.dimensions.terminator_size = size()?,
        Typed::Gap => next.dimensions.gap = size()?,
        Typed::Overshoot => next.dimensions.overshoot = size()?,
        Typed::BlockWidth => next.title_block.width = size()?,
        Typed::RowHeight(at) => next.title_block.rows.get_mut(at)?.height = size()?,
        Typed::CellShare(at, cell) => next.title_block.rows.get_mut(at)?.cells.get_mut(cell)?.share = size()?,
    }
    Some(next)
}

/// A colour more of the office's own, grey to start with; its key.
pub fn add_colour(style: &mut HouseStyle) -> String {
    let key = bim_library::first_free(1, |n| format!("own-{n}"), |key| style.colour(key).is_some());
    style.colours.push(Colour { key: key.clone(), names: Names::new("eigen kleur", "own colour", "eigene Farbe", "couleur propre"), rgb: [128, 128, 128] });
    key
}

/// A sheet format more: a copy of `of`, with a name of its own; that name.
pub fn add_sheet(style: &mut HouseStyle, of: &SheetFormat) -> String {
    let key = bim_library::first_free(2, |n| format!("{}-{n}", of.key), |key| style.sheet(key).is_some());
    style.sheets.push(SheetFormat { key: key.clone(), ..of.clone() });
    key
}

/// The house style as a file of its own: IFCX with the style's node alone.
pub fn house_bytes(style: &HouseStyle, name: &str) -> Vec<u8> {
    let file = bim_library::house::file(style, name, &format!("Open BIM Suite {}", suite_app::version::app()), &crate::export::ifcx::timestamp());
    serde_json::to_vec(&file).unwrap_or_default()
}

/// The first house style in the bytes of an IFCX file: one of its own, or that of a project,
/// which then carries the drawing standard and the hatches that project has.
pub fn house_of(bytes: &[u8]) -> Result<HouseStyle, String> {
    let file: serde_json::Value = serde_json::from_slice(bytes).map_err(|why| why.to_string())?;
    let styles = bim_library::house::read(&file).map_err(|why| why.to_string())?;
    let mut style = styles.into_iter().next().ok_or_else(|| "no house style in it".to_string())?;
    if style.carried.is_none() {
        let drawing = bim_library::drawing::read(&file).ok().and_then(|held| held.into_iter().next());
        let hatches = style.hatch_standard.as_ref().and_then(|key| Hatches::of(&bim_library::ifcx::read(&file).ok()?, key));
        style.carried = (drawing.is_some() || hatches.is_some()).then(|| Box::new(Carried { drawing, hatches }));
    }
    Ok(style)
}

/// A name for the file of a house style: the office's, in what a file name may hold.
fn file_name(style: &HouseStyle) -> String {
    let name: String = style.company.name.trim().chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') { c } else { '-' }).collect();
    format!("{name}.ifcx")
}

fn rgb(c: [u8; 3]) -> Color {
    Color::from_rgb8(c[0], c[1], c[2])
}

fn mm(v: f64) -> String {
    bim_library::millimetres(v / 1000.0, Lang::En)
}

#[cfg(not(target_arch = "wasm32"))]
pub use crate::app::common::shared_house::{with_letterhead, with_logo};

#[easy_ext::ext(HouseExt)]
pub impl App {
    fn house_update(&mut self, message: HouseMessage) -> Task<Message> {
        match message {
            HouseMessage::OpenBrand => {
                let dialog = crate::app::dialog_titled("brand.yaml").add_filter("YAML", &["yaml", "yml"]);
                return crate::app::ask(
                    dialog,
                    // (read through the handle, so it works in the browser too)
                    |dialog| async move {
                        let file = dialog.pick_file().await?;
                        let text = String::from_utf8(file.read().await).map_err(|why| why.to_string());
                        // the logo and the letterhead beside it come along
                        #[cfg(not(target_arch = "wasm32"))]
                        let text = text.map(|text| with_letterhead(with_logo(text, file.path()), file.path()));
                        Some(text)
                    },
                    |read| Message::House(HouseMessage::BrandRead(read)),
                );
            }
            #[cfg(not(target_arch = "wasm32"))]
            HouseMessage::OpenShared => {
                let dialog = crate::app::dialog_titled("brand.yaml");
                return crate::app::ask(dialog, |dialog| async move { Some(dialog.pick_folder().await?.path().to_path_buf()) }, |folder| Message::House(HouseMessage::Shared(folder)));
            }
            HouseMessage::OpenLogo => {
                let dialog = crate::app::dialog_titled("Logo").add_filter("SVG, PNG, JPEG", &["svg", "png", "jpg", "jpeg"]);
                return crate::app::ask(dialog, |dialog| async move { Some(dialog.pick_file().await?.read().await) }, |read| Message::House(HouseMessage::LogoRead(read)));
            }
            HouseMessage::SaveBrand => {
                let text = self.house.brand();
                let dialog = crate::app::dialog_titled("brand.yaml").set_file_name("brand.yaml").add_filter("YAML", &["yaml", "yml"]);
                return crate::app::ask(
                    dialog,
                    move |dialog| async move {
                        let file = dialog.save_file().await?;
                        Some(file.write(text.as_bytes()).await.map(|()| file.file_name()).map_err(|why| why.to_string()))
                    },
                    |saved| Message::House(HouseMessage::BrandSaved(saved)),
                );
            }
            HouseMessage::OpenFile => {
                let dialog = crate::app::dialog_titled("IFCX").add_filter("IFCX", &["ifcx", "json"]);
                return crate::app::ask(
                    dialog,
                    move |dialog| async move {
                        let file = dialog.pick_file().await?;
                        Some((file.file_name(), file.read().await))
                    },
                    |read| Message::House(HouseMessage::FileRead(read)),
                );
            }
            HouseMessage::SaveFile => {
                let (style, name) = (self.whole_house(), file_name(&self.house));
                let dialog = crate::app::dialog_titled("IFCX").set_file_name(&name).add_filter("IFCX", &["ifcx"]);
                return crate::app::ask(
                    dialog,
                    move |dialog| async move {
                        let file = dialog.save_file().await?;
                        let bytes = house_bytes(&style, &file.file_name());
                        Some(file.write(&bytes).await.map(|()| file.file_name()).map_err(|why| why.to_string()))
                    },
                    |saved| Message::House(HouseMessage::FileSaved(saved)),
                );
            }
            _ => {}
        }
        let (before, lettered) = (self.house.clone(), self.lettering());
        let picked = self.selected_modelled();
        // (a style taken whole brings pens and hatches, also where it is the same by itself)
        let whole = matches!(message, HouseMessage::Style(_) | HouseMessage::FileRead(Some(_)) | HouseMessage::Shared(Some(_)));
        self.house_apply(message);
        // what changed in how the style writes dimensions changes on the drawings
        let (was, now) = (&before.dimensions, &self.house.dimensions);
        if was != now {
            self.document.edit_dimension_style(0, |style| follow_dimensions(was, now, style));
        }
        // and so do the letters of its texts and labels
        if self.follow_lettering(&lettered) {
            self.tag_plans();
        }
        // the project's file holds its house style: what the model shows is made again
        if (whole || self.house != before) && self.modeller.shown.is_some() {
            self.show_modelled();
            // (the one element it was chosen from stays selected)
            if let [one] = picked[..] {
                self.select_modelled(one);
            }
        } else if whole {
            self.show_hatches();
        }
        Task::none()
    }

    fn house_apply(&mut self, message: HouseMessage) {
        match message {
            HouseMessage::Colour(key) => self.house_view = HouseView { colour: Some(key), sheet: self.house_view.sheet.take(), ..HouseView::default() },
            HouseMessage::AddColour => {
                let key = add_colour(&mut self.house);
                self.house_view = HouseView { colour: Some(key), sheet: self.house_view.sheet.take(), ..HouseView::default() };
            }
            HouseMessage::RemoveColour => {
                if let Some(key) = self.house_view.colour.clone().filter(|key| !ROLES.contains(&key.as_str())) {
                    self.house.colours.retain(|c| c.key != key);
                    self.house_view.colour = None;
                }
            }
            HouseMessage::Style(key) => {
                if let Some(mut style) = self.offered_styles().into_iter().find(|s| s.key == key) {
                    // (one that names no hatch standard leaves the project's)
                    style.hatch_standard = style.hatch_standard.or_else(|| self.house.hatch_standard.clone());
                    self.take_house(style);
                    self.house_view = HouseView { sheet: self.house_view.sheet.take(), ..HouseView::default() };
                }
            }
            HouseMessage::Frame(key) => {
                if let Some(style) = self.offered_styles().into_iter().find(|s| s.key == key) {
                    self.house.frame = (key != self.house.key).then(|| Box::new(bim_library::house::HouseStyle { frame: None, ..style.apart().0 }));
                }
            }
            HouseMessage::Keep => {
                self.house_styles.retain(|s| s.key != self.house.key);
                self.house_styles.push(self.whole_house());
                self.house_view.refused = crate::app::kinds::library::house::keep_styles(&self.house_styles).err();
                self.shared_house.look(&self.house_styles);
            }
            HouseMessage::Sheet(key) => self.house_view.sheet = Some(key),
            HouseMessage::Typed(field, typed, lang) => {
                let sheet = self.sample_sheet().map(|s| s.key.clone());
                let taken = set(&self.house, field, &typed, self.house_view.colour.as_deref(), sheet.as_deref(), lang).ok_or_else(|| "?".to_string()).and_then(|next| next.check().map(|()| next).map_err(|why| why.to_string()));
                match taken {
                    Ok(next) => {
                        // (the format shown stays shown under its new name)
                        self.house_view.sheet = if field == Typed::SheetKey { Some(typed.trim().to_string()) } else { sheet };
                        self.house = next;
                        (self.house_view.draft, self.house_view.refused) = (None, None);
                    }
                    Err(why) => (self.house_view.draft, self.house_view.refused) = (Some((field, typed)), Some(why)),
                }
            }
            HouseMessage::Terminator(terminator) => self.house.dimensions.terminator = terminator,
            HouseMessage::UseDimensions => {
                let now = self.house.dimensions.clone();
                self.document.edit_dimension_style(0, |style| take_dimensions(&now, style));
            }
            // (the dialogs are opened in `house_update`)
            HouseMessage::Shared(None) => {}
            HouseMessage::Shared(Some(folder)) => match self.shared_house.choose(&folder, &self.house_styles) {
                Ok(()) => {
                    let mut style = self.first_house();
                    style.hatch_standard = style.hatch_standard.or_else(|| self.house.hatch_standard.clone());
                    self.take_house(style);
                    self.house_view = HouseView::default();
                }
                Err(why) => self.house_view.refused = Some(why),
            },
            HouseMessage::LeaveShared => self.house_view.refused = self.shared_house.leave().err(),
            HouseMessage::OpenShared | HouseMessage::OpenBrand | HouseMessage::SaveBrand | HouseMessage::OpenLogo | HouseMessage::OpenFile | HouseMessage::SaveFile => {}
            HouseMessage::AddSheet => {
                if let Some(of) = self.sample_sheet().cloned() {
                    let key = add_sheet(&mut self.house, &of);
                    self.house_view = HouseView { colour: self.house_view.colour.take(), sheet: Some(key), ..HouseView::default() };
                }
            }
            HouseMessage::RemoveSheet => {
                // (a style has a sheet to draw on)
                if let Some(key) = self.sample_sheet().map(|s| s.key.clone()).filter(|_| self.house.sheets.len() > 1) {
                    self.house.sheets.retain(|s| s.key != key);
                    self.house_view = HouseView { colour: self.house_view.colour.take(), ..HouseView::default() };
                }
            }
            HouseMessage::Block(edit) => {
                // (a row taken back leaves the last one)
                let at = self.house_view.row.min(self.house.title_block.rows.len().saturating_sub(1));
                let Some((block, row)) = crate::house_block::edited(&self.house.title_block, at, edit) else { return };
                let next = HouseStyle { title_block: block, ..self.house.clone() };
                (self.house_view.draft, self.house_view.refused) = (None, next.check().err().map(|why| why.to_string()));
                if self.house_view.refused.is_none() {
                    (self.house, self.house_view.row) = (next, row);
                }
            }
            HouseMessage::FileRead(None) | HouseMessage::FileSaved(None) => {}
            HouseMessage::FileRead(Some((name, bytes))) => match house_of(&bytes) {
                Ok(mut style) => {
                    // (one that names no hatch standard leaves the project's)
                    style.hatch_standard = style.hatch_standard.or_else(|| self.house.hatch_standard.clone());
                    self.take_house(style);
                    self.house_view = HouseView { file: Some(name), ..HouseView::default() };
                }
                Err(why) => (self.house_view.file, self.house_view.refused) = (None, Some(why)),
            },
            HouseMessage::FileSaved(Some(saved)) => (self.house_view.file, self.house_view.refused) = (saved.clone().ok(), saved.err()),
            HouseMessage::LogoRead(None) => {}
            HouseMessage::LogoRead(Some(bytes)) => match crate::raster::data_uri(&bytes) {
                Ok(uri) => (self.house.logo, self.house_view.refused) = (Some(uri), None),
                Err(why) => self.house_view.refused = Some(why),
            },
            HouseMessage::RemoveLogo => self.house.logo = None,
            HouseMessage::RemoveLetterhead => self.house.letterhead = None,
            HouseMessage::BrandRead(read) => {
                let taken = match read {
                    None => return,
                    Some(Err(why)) => Err(why),
                    Some(Ok(text)) => self.house.take_brand(&text).map_err(|why| why.to_string()).and_then(|taken| if taken == 0 { Err("no name, colours or typefaces in it".to_string()) } else { Ok(taken) }),
                };
                (self.house_view.draft, self.house_view.refused, self.house_view.brand) = (None, taken.clone().err(), taken.ok().map(|taken| format!("{taken}")));
            }
            HouseMessage::BrandSaved(saved) => match saved {
                None => {}
                Some(Ok(name)) => (self.house_view.refused, self.house_view.brand) = (None, Some(name)),
                Some(Err(why)) => self.house_view.refused = Some(why),
            },
            HouseMessage::HatchStandard(key) => {
                // (a standard the project does not have is not named)
                if key.as_deref().is_none_or(|key| self.library.hatch_choices().iter().any(|s| s.key == key)) {
                    self.house.hatch_standard = key;
                    self.follow_house_hatches();
                }
            }
        }
    }

    /// Chooses the hatch standard the house style names in the project's library, so its
    /// drawings hatch by it; a style that names none, or one the library lacks, changes nothing.
    fn follow_house_hatches(&mut self) {
        let Some(key) = self.house.hatch_standard.clone() else { return };
        if self.library.hatch_standard().is_some_and(|s| s.key != key) && self.library.choose_hatch_standard(&key) {
            self.show_hatches();
        }
    }

    /// Takes over the house style an opened project's file holds.
    fn adopt_house_impl(&mut self, style: &serde_json::Value) {
        if let Ok(style) = serde_json::from_value::<HouseStyle>(style.clone()) {
            if style.check().is_ok() {
                // (its standards are in the project's file by themselves)
                self.house = style.apart().0;
                self.house_view = HouseView::default();
                self.follow_house_hatches();
            }
        }
    }

    /// The colours of the house style as tiles: a swatch, its name and its hexadecimal value.
    fn house_colour_tiles(&self, p: Palette, l: Language) -> Vec<Element<'_, Message>> {
        let lang = crate::explorer_tab::lang(l);
        let mut tiles: Vec<Element<'_, Message>> = self
            .house
            .colours
            .iter()
            .map(|c| {
                let colour = rgb(c.rgb);
                let swatch = container(Space::new().width(Fill).height(64.0)).style(move |_| container::Style { background: Some(colour.into()), border: iced::Border { color: p.border, width: 1.0, radius: 3.0.into() }, ..Default::default() });
                let on = self.house_view.colour.as_deref() == Some(c.key.as_str());
                crate::tile(p, swatch.into(), c.names.get(lang).to_string(), crate::materials::hex(c.rgb), on, Some(Message::House(HouseMessage::Colour(c.key.clone()))))
            })
            .collect();
        tiles.push(crate::tile_more(p, l.text("+ Kleur", "+ Colour"), Message::House(HouseMessage::AddColour)));
        tiles
    }

    /// The typefaces of the house style as tiles.
    fn house_font_tiles(&self, p: Palette, l: Language) -> Vec<Element<'_, Message>> {
        let tile = |family: &str, role: &'static str| crate::tile(p, container(text("Aa Bb 123").size(26).color(p.text)).width(Fill).align_x(Center).into(), family.to_string(), role.to_string(), false, None);
        vec![tile(&self.house.fonts.text, l.text("lopende tekst", "running text")), tile(&self.house.fonts.heading, l.text("koppen", "headings"))]
    }

    /// The sheet formats of the house style as tiles, each drawn with its margins and its title
    /// block; a click shows it as the sample.
    fn house_sheet_tiles(&self, p: Palette) -> Vec<Element<'_, Message>> {
        let shown = self.sample_sheet().map(|s| s.key.clone());
        self.house
            .sheets
            .iter()
            .map(|sheet| {
                let look = canvas_widget(SampleSheet { style: self.house.clone(), sheet: sheet.clone(), ink: p.text, labels: false }).width(Fill).height(64.0);
                let on = shown.as_deref() == Some(sheet.key.as_str());
                crate::tile(p, look.into(), sheet.key.clone(), format!("{} × {} mm", mm(sheet.width), mm(sheet.height)), on, Some(Message::House(HouseMessage::Sheet(sheet.key.clone()))))
            })
            .collect()
    }

    /// The sheet format the sample shows: the one picked, else A3, else the first.
    fn sample_sheet(&self) -> Option<&SheetFormat> {
        let picked = self.house_view.sheet.as_deref().and_then(|key| self.house.sheet(key));
        picked.or_else(|| self.house.sheet("A3")).or_else(|| self.house.sheets.first())
    }

    /// The right pane of the source Company: a sample sheet, and the fields of the house style.
    fn house_pane(&self, p: Palette, l: Language) -> Element<'_, Message> {
        let lang = crate::explorer_tab::lang(l);
        let style = &self.house;
        let view = &self.house_view;
        let caption = |label: &'static str| text(label).size(11).color(p.text_muted);
        let typed = |field: Typed, now: String, label: &'static str| -> Element<'_, HouseMessage> {
            let shown = match &view.draft {
                Some((at, typed)) if *at == field => typed.clone(),
                _ => now,
            };
            let input = text_input("", &shown).on_input(move |typed| HouseMessage::Typed(field, typed, lang)).size(12).padding([2, 6]);
            row![text(label).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2)), container(a11y::named(input, Aria::TextField, label)).width(Length::FillPortion(3))].spacing(8).align_y(Center).into()
        };
        let mut fields: Column<'_, HouseMessage> = Column::new().spacing(4);
        // the whole style of an office, and whose drawing frame the sheets have
        let offered = self.offered_styles();
        let named: Vec<Office> = offered.iter().map(|s| Office(s.key.clone(), s.company.name.clone())).collect();
        for (label, now, set) in [
            (l.text("Huisstijl", "House style"), &style.key, HouseMessage::Style as fn(String) -> HouseMessage),
            (l.text("Tekeningkader", "Drawing frame"), &style.framed().key, HouseMessage::Frame),
        ] {
            let pick = pick_list(named.clone(), named.iter().find(|o| o.0 == *now).cloned(), move |o: Office| set(o.0)).text_size(12).padding([2, 6]).width(Fill);
            fields = fields.push(row![text(label).size(12).color(p.text_secondary).width(Length::FillPortion(2)), container(a11y::named(pick, Aria::ComboBox, label)).width(Length::FillPortion(3))].spacing(8).align_y(Center));
        }
        let act = |label: &'static str, message: HouseMessage| button(text(label).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(message);
        let as_offered = offered.iter().find(|s| s.key == style.key).is_some_and(|s| self.as_house(s));
        if !as_offered {
            fields = fields.push(text(l.text("Dit project wijkt af van de huisstijl.", "This project differs from the house style.")).size(11).color(p.text_muted).wrapping(Wrapping::Word));
            fields = fields.push(row![act(l.text("Terug naar de huisstijl", "Back to the house style"), HouseMessage::Style(style.key.clone())), act(l.text("Bewaren voor alle projecten", "Keep for all projects"), HouseMessage::Keep)].spacing(4).wrap());
        } else if self.shared_house.style.is_none() && self.first_house().key != style.key {
            fields = fields.push(act(l.text("Voor elk nieuw project gebruiken", "Use for every new project"), HouseMessage::Keep));
        }
        let c = &style.company;
        fields = fields.push(caption(l.text("Bedrijf", "Company")));
        for (field, now, label) in [
            (Typed::Name, &c.name, l.text("Naam", "Name")),
            (Typed::Address, &c.address, l.text("Adres", "Address")),
            (Typed::Postcode, &c.postcode, l.text("Postcode", "Postcode")),
            (Typed::City, &c.city, l.text("Plaats", "City")),
            (Typed::Country, &c.country, l.text("Land", "Country")),
            (Typed::Phone, &c.phone, l.text("Telefoon", "Phone")),
            (Typed::Email, &c.email, l.text("E-mail", "E-mail")),
            (Typed::Website, &c.website, l.text("Website", "Website")),
            (Typed::Slogan, &c.slogan, l.text("Slogan", "Slogan")),
            (Typed::Registration, &c.registration, l.text("KvK-nummer", "Trade register")),
        ] {
            fields = fields.push(typed(field, now.clone(), label));
        }
        fields = fields.push(caption(l.text("Lettertypen", "Fonts")));
        fields = fields.push(typed(Typed::TextFont, style.fonts.text.clone(), l.text("Lopende tekst", "Running text")));
        fields = fields.push(typed(Typed::HeadingFont, style.fonts.heading.clone(), l.text("Koppen", "Headings")));
        if let Some(colour) = view.colour.as_deref().and_then(|key| style.colours.iter().find(|c| c.key == key)) {
            fields = fields.push(caption(l.text("Kleur", "Colour")));
            fields = fields.push(typed(Typed::ColourName, colour.names.get(lang).to_string(), l.text("Naam", "Name")));
            fields = fields.push(typed(Typed::Hex, crate::materials::hex(colour.rgb), l.text("Waarde", "Value")));
            if !ROLES.contains(&colour.key.as_str()) {
                let remove = button(text(l.text("Kleur verwijderen", "Remove colour")).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(HouseMessage::RemoveColour);
                fields = fields.push(remove);
            }
        }
        fields = fields.push(caption(l.text("Maatvoering (mm op papier)", "Dimensions (mm on paper)")));
        let ends = [Named(Terminator::Tick, l.text("streepje", "tick")), Named(Terminator::Arrow, l.text("pijl", "arrow")), Named(Terminator::Dot, l.text("punt", "dot"))];
        let now = ends.iter().find(|n| n.0 == style.dimensions.terminator).cloned();
        let end_name = l.text("Einde van de maatlijn", "End of the dimension line");
        let pick = pick_list(ends.to_vec(), now, |n: Named| HouseMessage::Terminator(n.0)).text_size(12).padding([2, 6]).width(Fill);
        fields = fields.push(row![text(end_name).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2)), container(a11y::named(pick, Aria::ComboBox, end_name)).width(Length::FillPortion(3))].spacing(8).align_y(Center));
        let d = &style.dimensions;
        fields = fields.push(typed(Typed::TerminatorSize, mm(d.terminator_size), l.text("Grootte van het einde", "Size of the end")));
        fields = fields.push(typed(Typed::TextHeight, mm(d.text_height), l.text("Teksthoogte", "Text height")));
        fields = fields.push(typed(Typed::Gap, mm(d.gap), l.text("Afstand tot het gemetene", "Gap to what is measured")));
        fields = fields.push(typed(Typed::Overshoot, mm(d.overshoot), l.text("Uitsteek", "Overshoot")));
        // a project from before this follows a change alone: the button gives its drawings the rest
        let mut same = self.document.dimension_style(0).clone();
        take_dimensions(d, &mut same);
        if same != *self.document.dimension_style(0) {
            fields = fields.push(text(l.text("De maten op de tekeningen zien er anders uit.", "The dimensions on the drawings look otherwise.")).size(11).color(p.text_muted).wrapping(Wrapping::Word));
            fields = fields.push(row![act(l.text("Overnemen op de tekeningen", "Use on the drawings"), HouseMessage::UseDimensions), Space::new().width(Fill)]);
        }
        // the hatch standard the office hatches by: one of the project's, or the library's own choice
        let by_library = Standard(None, l.text("zoals de bibliotheek kiest", "as the library chooses").to_string());
        let standards: Vec<Standard> = std::iter::once(by_library).chain(self.library.hatch_choices().iter().map(|s| Standard(Some(s.key.clone()), s.name(lang).to_string()))).collect();
        let now = standards.iter().find(|s| s.0 == style.hatch_standard).cloned();
        let hatch_name = l.text("Arceringen volgens", "Hatches by");
        let pick = pick_list(standards, now, |s: Standard| HouseMessage::HatchStandard(s.0)).text_size(12).padding([2, 6]).width(Fill);
        fields = fields.push(caption(l.text("Arceringen", "Hatches")));
        fields = fields.push(row![text(hatch_name).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2)), container(a11y::named(pick, Aria::ComboBox, hatch_name)).width(Length::FillPortion(3))].spacing(8).align_y(Center));
        // the paper of the reports comes with the brand of the office
        if style.letterhead.is_some() {
            fields = fields.push(caption(l.text("Briefpapier", "Letterhead")));
            fields = fields.push(text(l.text("De bladzijden van een rapport komen op het briefpapier van het bedrijf.", "The pages of a report are printed on the letterhead of the office.")).size(11).color(p.text_muted).wrapping(Wrapping::Word));
            fields = fields.push(row![act(l.text("Briefpapier weghalen", "Remove letterhead"), HouseMessage::RemoveLetterhead), Space::new().width(Fill)]);
        }
        fields = fields.push(caption(l.text("Titelblok", "Title block")));
        let mut logo = row![act(l.text("Logo kiezen…", "Choose logo…"), HouseMessage::OpenLogo)].spacing(4);
        if style.logo.is_some() {
            logo = logo.push(act(l.text("Logo weghalen", "Remove logo"), HouseMessage::RemoveLogo));
        }
        fields = fields.push(logo.push(Space::new().width(Fill)));
        fields = fields.push(typed(Typed::BlockWidth, mm(style.title_block.width), l.text("Breedte (mm)", "Width (mm)")));
        fields = fields.push(crate::house_block::fields(style, view, p, l, &typed));
        // the sheet format the sample shows
        if let Some(sheet) = self.sample_sheet() {
            fields = fields.push(caption(l.text("Bladformaat (mm)", "Sheet format (mm)")));
            fields = fields.push(typed(Typed::SheetKey, sheet.key.clone(), l.text("Naam van het formaat", "Name of the format")));
            fields = fields.push(typed(Typed::SheetWidth, mm(sheet.width), l.text("Breedte van het blad", "Width of the sheet")));
            fields = fields.push(typed(Typed::SheetHeight, mm(sheet.height), l.text("Hoogte van het blad", "Height of the sheet")));
            for (side, label) in [l.text("Marge links", "Left margin"), l.text("Marge boven", "Top margin"), l.text("Marge rechts", "Right margin"), l.text("Marge onder", "Bottom margin")].into_iter().enumerate() {
                fields = fields.push(typed(Typed::SheetMargin(side), mm(sheet.margins[side]), label));
            }
            let mut formats = row![act(l.text("Formaat toevoegen", "Add a format"), HouseMessage::AddSheet)].spacing(4);
            if style.sheets.len() > 1 {
                formats = formats.push(act(l.text("Formaat verwijderen", "Remove the format"), HouseMessage::RemoveSheet));
            }
            fields = fields.push(formats.wrap());
        }
        // the whole style to and from a file of its own
        fields = fields.push(caption(l.text("Hele huisstijl als bestand (IFCX)", "Whole house style as a file (IFCX)")));
        fields = fields.push(row![act(l.text("Huisstijl openen…", "Open a house style…"), HouseMessage::OpenFile), act(l.text("Huisstijl opslaan…", "Save the house style…"), HouseMessage::SaveFile)].spacing(4).wrap());
        if let Some(name) = &view.file {
            fields = fields.push(text(name.clone()).size(11).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph));
        }
        // the name, the colours and the typefaces to and from a brand.yaml of the OpenAEC Blueprint
        fields = fields.push(caption(l.text("Huisstijl van OpenAEC Blueprint (brand.yaml)", "House style of OpenAEC Blueprint (brand.yaml)")));
        fields = fields.push(row![act(l.text("Overnemen uit bestand", "Take from a file"), HouseMessage::OpenBrand), act(l.text("Bewaren als bestand", "Save as a file"), HouseMessage::SaveBrand), Space::new().width(Fill)].spacing(4));
        if let Some(did) = &view.brand {
            fields = fields.push(text(format!("brand.yaml: {did}")).size(11).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph));
        }
        // the choice every OpenAEC tool on this computer follows
        if self.shared_house.root.is_some() {
            fields = fields.push(caption(l.text("Huisstijl van alle OpenAEC-programma's", "House style of all OpenAEC programs")));
            let mut acts = row![act(l.text("Map kiezen…", "Choose a folder…"), HouseMessage::OpenShared)].spacing(4);
            let now = match &self.shared_house.style {
                Some((_, shared)) => {
                    if shared.key != style.key {
                        acts = acts.push(act(l.text("In dit project gebruiken", "Use in this project"), HouseMessage::Style(shared.key.clone())));
                    }
                    acts = acts.push(act(l.text("Niet meer gebruiken", "Stop using"), HouseMessage::LeaveShared));
                    format!("{}: {}", l.text("Nieuwe projecten beginnen met", "New projects start with"), shared.company.name)
                }
                None => l.text("Geen gekozen. Kies de map met brand.yaml van het bedrijf.", "None chosen. Choose the company's folder with its brand.yaml.").to_string(),
            };
            fields = fields.push(w::note(p.look, &now)).push(acts.wrap());
        }
        let refused = view.refused.as_ref().map(|why| text(format!("{} ({why})", l.text("Niet overgenomen.", "Not taken."))).size(11).color(p.accent).wrapping(Wrapping::Word));
        let sample: Element<'_, Message> = match self.sample_sheet() {
            Some(sheet) => {
                let about = format!("{} · {} × {} mm · {}", sheet.key, mm(sheet.width), mm(sheet.height), l.text("voorbeeldblad", "sample sheet"));
                column![canvas_widget(SampleSheet { style: style.clone(), sheet: sheet.clone(), ink: p.text, labels: true }).width(Fill).height(200.0), text(about).size(11).color(p.text_muted)].spacing(2).into()
            }
            None => Space::new().into(),
        };
        let pane = column![w::heading(p.look, style.company.name.clone(), p.look.text.panel_heading).wrapping(Wrapping::Word), sample, self.house_sample(p, l), Element::from(fields.push(refused)).map(Message::House)].spacing(8);
        container(pane).padding(8).into()
    }
}

/// A hatch standard (its key, or none for the library's own choice) with its name, to pick.
#[derive(Debug, Clone, PartialEq)]
struct Standard(Option<String>, String);

impl std::fmt::Display for Standard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

/// A house style by its key, with the office's name, to pick.
#[derive(Debug, Clone, PartialEq)]
struct Office(String, String);

impl std::fmt::Display for Office {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

/// A terminator with its name, to pick.
#[derive(Debug, Clone, PartialEq)]
struct Named(Terminator, &'static str);

impl std::fmt::Display for Named {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}

/// A sheet of a house style, drawn to fit: the paper, the frame of its drawing area, and the
/// title block in the lower right corner with its cells; with `labels`, the office's name and
/// the labels of the fields.
struct SampleSheet {
    style: HouseStyle,
    sheet: SheetFormat,
    ink: Color,
    labels: bool,
}

impl SampleSheet {
    /// Where the paper lies in `bounds` and how many pixels a millimetre is.
    fn fit(&self, bounds: Size) -> (Point, f32) {
        let scale = ((bounds.width - 2.0) / self.sheet.width as f32).min((bounds.height - 2.0) / self.sheet.height as f32).max(0.0);
        let origin = Point::new((bounds.width - self.sheet.width as f32 * scale) / 2.0, (bounds.height - self.sheet.height as f32 * scale) / 2.0);
        (origin, scale)
    }
}

impl<M> canvas::Program<M> for SampleSheet {
    type State = ();

    fn draw(&self, _state: &(), renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("SampleSheet");
        let mut frame = Frame::new(renderer, bounds.size());
        let (origin, scale) = self.fit(bounds.size());
        let at = |x: f64, y: f64| Point::new(origin.x + x as f32 * scale, origin.y + y as f32 * scale);
        let size = |w: f64, h: f64| Size::new(w as f32 * scale, h as f32 * scale);
        let sheet = &self.sheet;
        let colour = |key: &str, otherwise: Color| self.style.colour(key).map_or(otherwise, rgb);
        let thin = Stroke::default().with_color(self.ink).with_width(0.6);
        // the paper and the frame of its drawing area
        frame.fill_rectangle(at(0.0, 0.0), size(sheet.width, sheet.height), colour("background", Color::WHITE));
        frame.stroke(&Path::rectangle(at(0.0, 0.0), size(sheet.width, sheet.height)), thin);
        // a frame with a stamp of its own shape is drawn as the sheets have it
        if self.style.has_stamp() {
            let mut document = suite_app::document::Document::default();
            let path = document.add_sheet("");
            let Some(mut blank) = document.sheet(&path).cloned() else { return vec![frame.into_geometry()] };
            blank.paper = [sheet.width / 1000.0, sheet.height / 1000.0];
            let block = suite_app::title_block::title_block(&document, &blank, &self.style);
            let on = |q: [f64; 2]| at(q[0] * 1000.0, sheet.height - q[1] * 1000.0);
            for shape in block.polygons.iter().filter(|s| !s.points.is_empty()) {
                let path = Path::new(|b| {
                    b.move_to(on(shape.points[0]));
                    shape.points[1..].iter().for_each(|q| b.line_to(on(*q)));
                    b.close();
                });
                frame.fill(&path, rgb(shape.color));
            }
            for line in &block.lines {
                frame.stroke(&Path::line(on(line.a), on(line.b)), Stroke::default().with_color(line.color.map_or(self.ink, rgb)).with_width(0.8));
            }
            return vec![frame.into_geometry()];
        }
        let [area_w, area_h] = sheet.drawing_area();
        let (left, top) = (sheet.margins[0], sheet.margins[1]);
        frame.stroke(&Path::rectangle(at(left, top), size(area_w, area_h)), Stroke::default().with_color(self.ink).with_width(1.0));
        // the title block in the lower right corner of the drawing area
        let block = &self.style.framed().title_block;
        let (bx, by) = (left + area_w - block.width, top + area_h - block.height());
        for (field, [x, y, w, h]) in block.cells() {
            let corner = at(bx + x, by + y);
            match field {
                Field::Logo => frame.fill_rectangle(corner, size(w, h), colour("primary", self.ink)),
                Field::Company => frame.fill_rectangle(corner, size(w, h), colour("secondary", self.ink)),
                _ => {}
            }
            frame.stroke(&Path::rectangle(corner, size(w, h)), thin);
            // a label is written where a millimetre is large enough to read it
            if self.labels && scale > 0.9 {
                if let Some((_, en)) = field.label() {
                    frame.fill_text(Text { content: en.to_string(), position: Point::new(corner.x + 1.5, corner.y + 1.0), color: colour("muted", self.ink), size: (2.2 * scale).into(), ..Text::default() });
                }
            }
        }
        vec![frame.into_geometry()]
    }
}
