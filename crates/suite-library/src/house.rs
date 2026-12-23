//! The house style in the Library product: how an office's drawings and documents look
//! (`bim_library::house`), under the source Company.
//!
//! The page shows its colours, its typefaces and its sheet formats as tiles; a sheet format is
//! drawn with its margins and the title block in its corner. The right pane sets the office's
//! own data, its typefaces, the picked colour and how dimensions are written, under a sample
//! sheet that shows the style as it is set. What is typed is taken when the style still holds
//! together; otherwise it stays in its field and the pane says why not.
//!
//! The house style is kept with the project, in its IFCX file, and a change of it is a step to
//! take back, as a change of the library or the drawing standard is.

use crate::app::{App, Message, FONT_BOLD};
use crate::theme::Palette;
use bim_library::house::{Colour, Field, HouseStyle, SheetFormat, Terminator};
use bim_library::{Lang, Names};
use iced::mouse;
use iced::widget::canvas::{self, Frame, Path, Stroke, Text};
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::menu::pick_list;
use iced::widget::{button, canvas as canvas_widget, column, container, row, text, text_input, Column, Space};
use iced::{Center, Color, Element, Fill, Length, Point, Rectangle, Size, Task};
use openaec_ui::design::a11y::{self, Role as Aria};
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

/// `typed` in field `field` of `style` (of colour `colour` for the colour's fields); none when
/// it is no value for that field.
pub fn set(style: &HouseStyle, field: Typed, typed: &str, colour: Option<&str>, lang: Lang) -> Option<HouseStyle> {
    let mut next = style.clone();
    let text = typed.to_string();
    let size = || crate::standards::number(typed);
    match field {
        Typed::Name => next.company.name = text,
        Typed::Address => next.company.address = text,
        Typed::Postcode => next.company.postcode = text,
        Typed::City => next.company.city = text,
        Typed::Country => next.company.country = text,
        Typed::Phone => next.company.phone = text,
        Typed::Email => next.company.email = text,
        Typed::Website => next.company.website = text,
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
    }
    Some(next)
}

/// A colour more of the office's own, grey to start with; its key.
pub fn add_colour(style: &mut HouseStyle) -> String {
    let key = (1..).map(|n| format!("own-{n}")).find(|key| style.colour(key).is_none()).unwrap_or_default();
    style.colours.push(Colour { key: key.clone(), names: Names::new("eigen kleur", "own colour", "eigene Farbe", "couleur propre"), rgb: [128, 128, 128] });
    key
}

fn rgb(c: [u8; 3]) -> Color {
    Color::from_rgb8(c[0], c[1], c[2])
}

fn mm(v: f64) -> String {
    bim_library::millimetres(v / 1000.0, Lang::En)
}

#[easy_ext::ext(HouseExt)]
pub impl App {
    fn house_update(&mut self, message: HouseMessage) -> Task<Message> {
        match message {
            HouseMessage::OpenBrand => {
                let dialog = rfd::AsyncFileDialog::new().set_title("brand.yaml").add_filter("YAML", &["yaml", "yml"]);
                return Task::perform(
                    // (read through the handle, so it works in the browser too)
                    async move {
                        let file = dialog.pick_file().await?;
                        Some(String::from_utf8(file.read().await).map_err(|why| why.to_string()))
                    },
                    |read| Message::House(HouseMessage::BrandRead(read)),
                );
            }
            HouseMessage::OpenLogo => {
                let dialog = rfd::AsyncFileDialog::new().set_title("Logo").add_filter("PNG, JPEG", &["png", "jpg", "jpeg"]);
                return Task::perform(async move { Some(dialog.pick_file().await?.read().await) }, |read| Message::House(HouseMessage::LogoRead(read)));
            }
            HouseMessage::SaveBrand => {
                let text = self.house.brand();
                let dialog = rfd::AsyncFileDialog::new().set_title("brand.yaml").set_file_name("brand.yaml").add_filter("YAML", &["yaml", "yml"]);
                return Task::perform(
                    async move {
                        let file = dialog.save_file().await?;
                        Some(file.write(text.as_bytes()).await.map(|()| file.file_name()).map_err(|why| why.to_string()))
                    },
                    |saved| Message::House(HouseMessage::BrandSaved(saved)),
                );
            }
            _ => {}
        }
        let before = self.house.clone();
        self.house_apply(message);
        // the project's file holds its house style: what the model shows is made again
        if self.house != before && self.modeller.shown.is_some() {
            self.show_modelled();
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
            HouseMessage::Sheet(key) => self.house_view.sheet = Some(key),
            HouseMessage::Typed(field, typed, lang) => {
                let taken = set(&self.house, field, &typed, self.house_view.colour.as_deref(), lang).ok_or_else(|| "?".to_string()).and_then(|next| next.check().map(|()| next).map_err(|why| why.to_string()));
                match taken {
                    Ok(next) => {
                        self.house = next;
                        (self.house_view.draft, self.house_view.refused) = (None, None);
                    }
                    Err(why) => (self.house_view.draft, self.house_view.refused) = (Some((field, typed)), Some(why)),
                }
            }
            HouseMessage::Terminator(terminator) => self.house.dimensions.terminator = terminator,
            // (the dialogs are opened in `house_update`)
            HouseMessage::OpenBrand | HouseMessage::SaveBrand | HouseMessage::OpenLogo => {}
            HouseMessage::Stamp(on) => stamp(&mut self.house, on),
            HouseMessage::LogoRead(None) => {}
            HouseMessage::LogoRead(Some(bytes)) => match crate::raster::data_uri(&bytes) {
                Ok(uri) => (self.house.logo, self.house_view.refused) = (Some(uri), None),
                Err(why) => self.house_view.refused = Some(why),
            },
            HouseMessage::RemoveLogo => self.house.logo = None,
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
                if key.as_deref().is_none_or(|key| self.library.hatch_standards.iter().any(|s| s.key == key)) {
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
        if self.library.hatch_standard().is_some_and(|s| s.key != key) && self.library.choose_hatch_standard(&key) && self.modeller.shown.is_some() && self.modeller.model.iter().next().is_some() {
            self.show_modelled();
        }
    }

    /// Takes over the house style an opened project's file holds.
    fn adopt_house_impl(&mut self, style: &serde_json::Value) {
        if let Ok(style) = serde_json::from_value::<HouseStyle>(style.clone()) {
            if style.check().is_ok() {
                self.house = style;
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
        // the hatch standard the office hatches by: one of the project's, or the library's own choice
        let by_library = Standard(None, l.text("zoals de bibliotheek kiest", "as the library chooses").to_string());
        let standards: Vec<Standard> = std::iter::once(by_library).chain(self.library.hatch_standards.iter().map(|s| Standard(Some(s.key.clone()), s.name(lang).to_string()))).collect();
        let now = standards.iter().find(|s| s.0 == style.hatch_standard).cloned();
        let hatch_name = l.text("Arceringen volgens", "Hatches by");
        let pick = pick_list(standards, now, |s: Standard| HouseMessage::HatchStandard(s.0)).text_size(12).padding([2, 6]).width(Fill);
        fields = fields.push(caption(l.text("Arceringen", "Hatches")));
        fields = fields.push(row![text(hatch_name).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2)), container(a11y::named(pick, Aria::ComboBox, hatch_name)).width(Length::FillPortion(3))].spacing(8).align_y(Center));
        fields = fields.push(caption(l.text("Titelblok", "Title block")));
        let act = |label: &'static str, on: bool, message: HouseMessage| button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(on, s)).on_press(message);
        let office = style.key.eq_ignore_ascii_case("3bm");
        fields = fields.push(row![act(l.text("Standaard kader", "Standard frame"), !office, HouseMessage::Stamp(false)), act(l.text("3BM-kader", "3BM frame"), office, HouseMessage::Stamp(true)), Space::new().width(Fill)].spacing(4));
        let mut logo = row![act(l.text("Logo kiezen…", "Choose logo…"), false, HouseMessage::OpenLogo)].spacing(4);
        if style.logo.is_some() {
            logo = logo.push(act(l.text("Logo weghalen", "Remove logo"), false, HouseMessage::RemoveLogo));
        }
        fields = fields.push(logo.push(Space::new().width(Fill)));
        fields = fields.push(typed(Typed::BlockWidth, mm(style.title_block.width), l.text("Breedte (mm)", "Width (mm)")));
        // the name, the colours and the typefaces to and from a brand.yaml of the OpenAEC Blueprint
        let act = |label: &'static str, message: HouseMessage| button(text(label).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(message);
        fields = fields.push(caption(l.text("Huisstijl van OpenAEC Blueprint (brand.yaml)", "House style of OpenAEC Blueprint (brand.yaml)")));
        fields = fields.push(row![act(l.text("Overnemen uit bestand", "Take from a file"), HouseMessage::OpenBrand), act(l.text("Bewaren als bestand", "Save as a file"), HouseMessage::SaveBrand), Space::new().width(Fill)].spacing(4));
        if let Some(did) = &view.brand {
            fields = fields.push(text(format!("brand.yaml: {did}")).size(11).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph));
        }
        let refused = view.refused.as_ref().map(|why| text(format!("{} ({why})", l.text("Niet overgenomen.", "Not taken."))).size(11).color(p.accent).wrapping(Wrapping::Word));
        let sample: Element<'_, Message> = match self.sample_sheet() {
            Some(sheet) => {
                let about = format!("{} · {} × {} mm · {}", sheet.key, mm(sheet.width), mm(sheet.height), l.text("voorbeeldblad", "sample sheet"));
                column![canvas_widget(SampleSheet { style: style.clone(), sheet: sheet.clone(), ink: p.text, labels: true }).width(Fill).height(200.0), text(about).size(11).color(p.text_muted)].spacing(2).into()
            }
            None => Space::new().into(),
        };
        let pane = column![text(style.company.name.clone()).size(14).font(FONT_BOLD).color(p.text).wrapping(Wrapping::Word), sample, Element::from(fields.push(refused)).map(Message::House)].spacing(8);
        container(pane).padding(8).into()
    }
}

/// Gives the sheets of `house` the stamp of 3BM, with the colours and the letters that go with it,
/// or the usual title block again. What the office typed of itself stays; a name, colours and
/// letters that are still those the other starts with change along.
fn stamp(house: &mut HouseStyle, on: bool) {
    let starter = HouseStyle::starter();
    let mut office = starter.clone();
    office.key = "3bm".into();
    office.company.name = "3BM".into();
    (office.fonts.text, office.fonts.heading) = ("Segoe UI".into(), "Segoe UI".into());
    for colour in &mut office.colours {
        match colour.key.as_str() {
            "primary" => colour.rgb = [53, 14, 53],
            "accent" => colour.rgb = [69, 182, 168],
            _ => {}
        }
    }
    let (from, to) = if on { (&starter, &office) } else { (&office, &starter) };
    house.key = to.key.clone();
    for (now, was, new) in [
        (&mut house.company.name, &from.company.name, &to.company.name),
        (&mut house.fonts.text, &from.fonts.text, &to.fonts.text),
        (&mut house.fonts.heading, &from.fonts.heading, &to.fonts.heading),
    ] {
        if now == was {
            now.clone_from(new);
        }
    }
    for colour in &mut house.colours {
        let of = |style: &HouseStyle| style.colours.iter().find(|c| c.key == colour.key).map(|c| c.rgb);
        if let (Some(was), Some(new)) = (of(from), of(to)) {
            if colour.rgb == was {
                colour.rgb = new;
            }
        }
    }
}

#[cfg(test)]
mod stamp_tests {
    use super::*;

    #[test]
    fn the_stamp_of_the_office_brings_its_look_and_leaves_what_was_typed() {
        let mut house = HouseStyle::starter();
        house.fonts.heading = "Georgia".into();
        stamp(&mut house, true);
        assert_eq!((house.key.as_str(), house.company.name.as_str(), house.fonts.text.as_str(), house.fonts.heading.as_str()), ("3bm", "3BM", "Segoe UI", "Georgia"));
        assert_eq!((house.colour("primary"), house.colour("accent")), (Some([53, 14, 53]), Some([69, 182, 168])));
        stamp(&mut house, false);
        house.fonts.heading = HouseStyle::starter().fonts.heading;
        assert_eq!(house, HouseStyle::starter());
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
        let [area_w, area_h] = sheet.drawing_area();
        let (left, top) = (sheet.margins[0], sheet.margins[1]);
        frame.stroke(&Path::rectangle(at(left, top), size(area_w, area_h)), Stroke::default().with_color(self.ink).with_width(1.0));
        // the title block in the lower right corner of the drawing area
        let block = &self.style.title_block;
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
