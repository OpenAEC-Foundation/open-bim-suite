//! The extension for the Netherlands in the Modeller: the sizes of a stair beside the least the
//! building decree asks of a building that is there (`bim_nl::stair`). Nothing of it shows while
//! the extension is switched off.

use crate::app::{App, Message};
use bim_core::StairShape;
use bim_nl::stair::{existing, Finding, Size, Stair};
use openaec_ui::Language;

/// What a finding that does not meet its limit says.
fn short(f: &Finding, l: Language) -> String {
    let mm = |v: f64| crate::document::millimetres_text(v, 0);
    let (name, limit) = match f.size {
        Size::Width => (l.text("Breedte", "Width"), l.text("minstens", "at least")),
        Size::Tread => (l.text("Aantrede", "Going"), l.text("minstens", "at least")),
        Size::Riser => (l.text("Optrede", "Riser"), l.text("hoogstens", "at most")),
        Size::Landing => (l.text("Bordes", "Landing"), l.text("minstens", "at least")),
    };
    format!("{name} {}: {limit} {}", mm(f.is), mm(f.limit))
}

#[easy_ext::ext(DutchStairExt)]
pub impl App {
    /// The rows of the properties: whether a stair meets the limits, and which it does not.
    fn dutch_stair_rows(&self, height: f64, risers: usize, shape: &StairShape, p: crate::theme::Palette, l: Language) -> iced::widget::Column<'static, Message> {
        use iced::widget::{column, text, text::Wrapping};
        let mut rows = column![].spacing(5);
        let Some(sizes) = bim_core::element::stair_sizes(height, risers, shape).ok().filter(|_| self.modeller.netherlands) else { return rows };
        let found = existing(&Stair { width: sizes.width, tread: sizes.tread, riser: sizes.riser, landing: sizes.landing });
        // (the usual rule of thumb for a stride: 570 to 630 mm)
        rows = rows.push(crate::app::prop_row(p, l.text("2 × optrede + aantrede", "2 × riser + going").into(), crate::document::millimetres_text(2.0 * sizes.riser + sizes.tread, 0)));
        rows = rows.push(crate::app::prop_row(p, l.text("Toets", "Check").into(), l.text("Bbl, bestaande bouw", "Bbl, existing building").into()));
        let note = |words: String, colour| text(words).size(12).color(colour).wrapping(Wrapping::WordOrGlyph);
        for f in found.iter().filter(|f| !f.meets) {
            rows = rows.push(note(short(f, l), p.accent));
        }
        if found.iter().all(|f| f.meets) {
            rows = rows.push(note(l.text("Voldoet aan de kleinste maten voor bestaande bouw", "Meets the least sizes of an existing building").into(), p.text));
        }
        rows.push(note(l.text("Nieuwbouw vraagt meer. Vrije hoogte en leuning zijn niet getoetst.", "A new building asks more. Headroom and handrail are not checked.").into(), p.text_muted))
    }
}
