//! What ducts, pipes, cable trays and conduits are cut of.
//!
//! A service type of the library says the length it is sold in. A run is cut to length between its
//! fittings ([`bim_core::Model::cut_length`]) and is so many whole lengths and a rest. Both are
//! among its properties, in the pane and in the cutting list, which has one row for all pieces of
//! one type, size and length. A run without a type has its length only: nothing says what it is
//! sold in.
//!
//! A hose and a run that is not worked out yet have none: their type tells of stiff pieces. What a
//! piece goes into the socket of a fitting is not counted, and rests are not put together from one
//! length.

use crate::app::{App, Message};
use crate::document::own_schedule::{Only, OwnColumn, OwnSchedule, Test, COUNT};
use bim_core::{Element, Laid, LinearKind};
use iced::Task;

/// The name of the length between the fittings among the properties.
const CUT: &str = "Cut length";

/// A run as it is cut: how long it is between its fittings, the length it is sold in, how many
/// whole ones go into it and what is left (metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pieces {
    pub long: f64,
    pub sold: Option<f64>,
    pub whole: usize,
    pub rest: f64,
}

impl Pieces {
    /// Half a millimetre is no piece.
    const NOTHING: f64 = 0.0005;

    pub fn of(long: f64, sold: Option<f64>) -> Self {
        let whole = sold.map_or(0, |sold| ((long + Self::NOTHING) / sold).floor() as usize);
        let rest = long - whole as f64 * sold.unwrap_or(0.0);
        Self { long, sold, whole, rest: if rest < Self::NOTHING { 0.0 } else { rest } }
    }

    /// "2 × 3.000 m + 0.450 m"
    pub fn text(&self) -> String {
        let metres = |v: f64| crate::document::metres_text(v, 3);
        match (self.sold, self.whole, self.rest) {
            (Some(sold), whole, 0.0) if whole > 0 => format!("{whole} × {}", metres(sold)),
            (Some(sold), whole, rest) if whole > 0 => format!("{whole} × {} + {}", metres(sold), metres(rest)),
            _ => metres(self.long),
        }
    }
}

#[easy_ext::ext(PiecesExt)]
pub impl App {
    /// How run `e` of a building service is cut; none for one that is not cut to length.
    fn pieces_of(&self, e: &Element) -> Option<Pieces> {
        if !e.linear_kind().is_some_and(LinearKind::is_service) || e.laid_as() != Laid::Rigid {
            return None;
        }
        let sold = e.service_type.as_deref().and_then(|id| self.library.service_type(id)).and_then(|t| t.length);
        self.modeller.model.cut_length(e.id).filter(|long| *long > Pieces::NOTHING).map(|long| Pieces::of(long, sold))
    }

    /// What is said of run `e` among its properties (values are data, in English).
    fn pieces_told(&self, e: &Element) -> Vec<(&'static str, String)> {
        let Some(pieces) = self.pieces_of(e) else { return Vec::new() };
        let name = e.service_type.as_deref().and_then(|id| self.library.service_type(id)).map(|t| t.name(bim_library::Lang::En).to_string());
        let mut told: Vec<(&'static str, String)> = name.map(|name| ("Run type", name)).into_iter().collect();
        told.push((CUT, crate::document::metres_text(pieces.long, 3)));
        if pieces.sold.is_some() {
            told.extend([("Whole lengths", pieces.whole.to_string()), ("Rest length", crate::document::metres_text(pieces.rest, 3))]);
        }
        told
    }

    /// Makes the cutting list of the ducts, pipes, cable trays and conduits.
    fn cutting_list(&mut self) -> Task<Message> {
        let Some(level) = self.document.levels().first().map(|l| l.path.clone()) else { return Task::none() };
        let l = crate::app::generated_language();
        let column = |heading: &str, says: &str| OwnColumn { heading: heading.to_string(), says: says.to_string() };
        let own = OwnSchedule {
            columns: vec![
                column(l.text("Type", "Type"), "Run type"),
                column(l.text("Profiel", "Profile"), "Profile"),
                column(l.text("Zaaglengte", "Cut length"), CUT),
                column(l.text("Aantal", "Count"), COUNT),
                column(l.text("Hele lengtes", "Whole lengths"), "=[Whole lengths]"),
                column(l.text("Reststuk", "Rest length"), "Rest length"),
            ],
            only: vec![Only { says: CUT.into(), test: Test::Over, than: "0".into() }],
            group: true,
            total: true,
            ..Default::default()
        };
        self.add_own_schedule(&level, &own, l.text("Zaagstaat installaties", "Cutting list of the services"))
    }
}

#[cfg(test)]
mod tests {
    use super::Pieces;

    #[test]
    fn a_run_is_whole_lengths_and_a_rest() {
        let of = |long, sold| {
            let p = Pieces::of(long, sold);
            (p.whole, (p.rest * 1000.0).round() as i64, p.text())
        };
        assert_eq!(of(6.45, Some(3.0)), (2, 450, "2 × 3.000 m + 0.450 m".into()));
        // what comes to a whole one within half a millimetre leaves nothing
        assert_eq!(of(5.9998, Some(3.0)), (2, 0, "2 × 3.000 m".into()));
        assert_eq!(of(1.2, Some(3.0)), (0, 1200, "1.200 m".into()));
        assert_eq!(of(1.2, None), (0, 1200, "1.200 m".into()));
    }
}
