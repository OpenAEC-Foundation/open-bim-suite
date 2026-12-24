//! The price of a type of the project's library: a build-up, a linear type or a system type.
//!
//! The fields are those of a material's price (`price_fields`): a price per unit split into
//! what it is made up of, with its source and its day. What is typed is taken once it makes a
//! price with both; until then it stays in its fields. Under them the prices of the whole
//! library are saved as a catalogue of articles (`bim_library::cost::catalogue`) that an
//! estimate reads. No price is made up: a type has none until one is typed, and a build-up
//! without one shows what its materials make it, when each of them has a price.

use crate::app::{App, Message};
use crate::materials::{price_at, price_read, Price, UnitChoice};
use crate::theme::Palette;
use bim_library::cost::{Resource, Unit};
use iced::widget::text::Wrapping;
use iced::widget::{button, container, row, text, text_input, Column};
use iced::{Center, Element, Fill, Length, Task};
use openaec_ui::design::a11y::menu::pick_list;
use openaec_ui::design::a11y::{self, Role as Aria};
use openaec_ui::Language;

pub use crate::app::kinds::library::prices::{PriceMessage, PriceView};

use crate::app::kinds::library::explorer_tab::LibraryMessage;

/// The unit a type is priced per until it says another: a build-up and a system per square
/// metre, a linear type per metre.
fn usual_unit(app: &App) -> Unit {
    if app.buildup_view.picked.is_none() && app.profile_view.picked.is_some() { Unit::Metre } else { Unit::SquareMetre }
}

/// The fields of a price: its unit, its parts, its index and where it is from; then why it is
/// not taken, or the price as it is read (`taken`) with the way to take it away.
pub fn price_fields<'a>(p: Palette, l: Language, price: &[String; 11], unit: Unit, verified: bool, refused: Option<&str>, taken: Option<String>) -> Column<'a, PriceMessage> {
    let lang = crate::explorer_tab::lang(l);
    let labelled = |label: &'static str, field: Element<'a, PriceMessage>| row![text(label).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2)), container(field).width(Length::FillPortion(3))].spacing(8).align_y(Center);
    let units: Vec<UnitChoice> = Unit::ALL.map(|u| UnitChoice(u, bim_library::cost::unit_name(u, lang))).to_vec();
    let now = units.iter().find(|c| c.0 == unit).cloned();
    let per = l.text("Prijs per", "Price per");
    let pick = pick_list(units, now, |c: UnitChoice| PriceMessage::Unit(c.0)).text_size(12).padding([2, 6]).width(Fill);
    let mut fields = Column::new().spacing(6).push(labelled(per, a11y::named(pick, Aria::ComboBox, per)));
    for (field, label, hint) in [
        (Price::Currency, l.text("Valuta", "Currency"), "EUR"),
        (Price::Material, l.text("Materiaal", "Material"), "0"),
        (Price::Labour, l.text("Arbeid", "Labour"), "0"),
        (Price::Equipment, l.text("Materieel", "Equipment"), "0"),
        (Price::Subcontractor, l.text("Onderaannemer", "Subcontractor"), "0"),
        (Price::Other, l.text("Overig", "Other"), "0"),
        (Price::IndexName, l.text("Index", "Index"), "BDB"),
        (Price::IndexValue, l.text("Indexstand op die dag", "Index on that day"), "100"),
        (Price::Source, l.text("Bron van de prijs", "Source of the price"), ""),
        (Price::Date, l.text("Prijsdatum", "Price date"), "2026-11-23"),
        (Price::Region, l.text("Regio", "Region"), "NL"),
    ] {
        let input = text_input(hint, &price[field.at()]).on_input(move |typed| PriceMessage::Typed(field, typed)).size(12).padding([2, 6]);
        fields = fields.push(labelled(label, a11y::named(input, Aria::TextField, label)));
    }
    fields = fields.push(iced::widget::checkbox(verified).label(l.text("Gecontroleerd tegen de bron", "Checked against its source")).on_toggle(PriceMessage::Verified).size(14).text_size(12));
    match (refused, taken) {
        (Some(why), _) => fields.push(text(format!("{} ({why})", l.text("Niet overgenomen.", "Not taken."))).size(11).color(p.accent).wrapping(Wrapping::Word)),
        (None, Some(label)) => {
            let remove = l.text("Prijs verwijderen", "Remove the price");
            fields.push(text(label).size(12).color(p.text)).push(button(text(remove).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(PriceMessage::Remove))
        }
        (None, None) => fields,
    }
}

/// The prices of `library` as the bytes of a catalogue file, in the currency most of them are
/// in, with how many prices it holds and how many in another currency it leaves out; none
/// without a price.
pub fn catalogue_bytes(library: &bim_library::Library, day: &str) -> Option<(Vec<u8>, usize, usize)> {
    let currency = bim_library::cost::main_currency(library)?;
    let costs: Vec<_> = library.aspects.iter().filter_map(|a| bim_library::cost::Cost::of(a).ok()).collect();
    let taken = costs.iter().filter(|cost| cost.currency == currency).count();
    let bytes = serde_json::to_vec_pretty(&bim_library::cost::catalogue(library, "open-bim-library", day, &currency)).ok()?;
    Some((bytes, taken, costs.len() - taken))
}

#[easy_ext::ext(PricesExt)]
pub impl App {
    fn price_update(&mut self, message: PriceMessage) -> Task<Message> {
        let Some(item) = self.priced_type() else { return Task::none() };
        if matches!(message, PriceMessage::Remove) {
            self.library.remove_aspect(&item, bim_library::aspect::Kind::Cost);
            self.price_view = PriceView::default();
            return Task::none();
        }
        let (mut fields, mut unit, mut verified) = self.typed_price(&item);
        match message {
            PriceMessage::Typed(field, typed) => fields[field.at()] = typed,
            PriceMessage::Unit(to) => unit = to,
            PriceMessage::Verified(on) => verified = on,
            PriceMessage::Remove => {}
        }
        // taken when the fields make a price with a source and a day; else they stay as typed
        let taken = price_read(&fields, unit, verified).map_err(str::to_string).and_then(|(cost, origin)| self.library.set_cost(&item, &cost, origin).map_err(|why| why.to_string()));
        self.price_view = PriceView { draft: Some((item, fields, unit, verified)), refused: taken.err() };
        Task::none()
    }

    /// Asks where to save the prices of the project's library, and writes them there.
    fn export_prices(&self) -> Task<Message> {
        let Some((bytes, taken, left)) = catalogue_bytes(&self.library, &crate::export::ifcx::timestamp()[..10]) else { return Task::none() };
        let dialog = rfd::AsyncFileDialog::new().set_title("JSON").set_file_name("prices.json").add_filter("JSON", &["json"]);
        Task::perform(
            async move {
                let file = dialog.save_file().await?;
                let left = if left > 0 { format!(", {left} in another currency left out") } else { String::new() };
                Some(file.write(&bytes).await.map(|()| format!("{}: {taken} prices saved{left}", file.file_name())).map_err(|why| why.to_string()))
            },
            |saved| Message::Library(LibraryMessage::PricesExported(saved)),
        )
    }

    /// The price of the type at `item` as its fields show it: as it is being typed, else as the
    /// library has it.
    fn typed_price(&self, item: &str) -> ([String; 11], Unit, bool) {
        match &self.price_view.draft {
            Some((of, fields, unit, verified)) if of == item => (fields.clone(), *unit, *verified),
            _ => price_at(&self.library, item, usual_unit(self)),
        }
    }

    /// What stands under the editor of what is picked in the project: the price of a type, and
    /// the way to save every price of the library.
    fn price_pane(&self, p: Palette, l: Language) -> Element<'_, Message> {
        let mut pane = Column::new().spacing(6);
        if let Some(item) = self.priced_type() {
            pane = pane.push(text(l.text("Kosten", "Costs")).size(11).color(p.text_muted));
            let own = self.library.cost(&item).map(|(cost, _)| cost.label());
            // (a build-up without a price of its own costs what its materials make it)
            if let Some(cost) = own.is_none().then(|| self.buildup_view.picked.as_deref().and_then(|id| self.library.buildup(id)).and_then(|b| self.library.buildup_cost(b))).flatten() {
                let parts: Vec<String> = cost.parts().map(|(resource, price): (Resource, f64)| format!("{} {price:.2}", l.text(resource.names().0, resource.names().1))).collect();
                pane = pane.push(text(format!("{} ({}: {})", cost.label(), l.text("uit zijn materialen", "from its materials"), parts.join(" · "))).size(11).color(p.text_secondary).wrapping(Wrapping::Word));
            }
            let (fields, unit, verified) = self.typed_price(&item);
            let refused = self.price_view.refused.as_deref().filter(|_| self.price_view.draft.as_ref().is_some_and(|d| d.0 == item));
            pane = pane.push(Element::from(price_fields(p, l, &fields, unit, verified, refused, own)).map(Message::Price));
        }
        if bim_library::cost::main_currency(&self.library).is_some() {
            let save = l.text("Alle prijzen opslaan voor een begroting…", "Save all prices for an estimate…");
            pane = pane.push(button(text(save).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(Message::Library(LibraryMessage::ExportPrices)));
        }
        container(pane).padding(8).into()
    }
}
