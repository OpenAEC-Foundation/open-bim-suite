//! The least ventilation of the rooms of a new dwelling by the Dutch building decree (Besluit
//! bouwwerken leefomgeving, article 4.122, paragraphs 1, 3 and 5), as the information point for
//! that decree gives the figures.
//!
//! What a room of another building needs goes by the people in it, and is not in here; nor are the
//! fresh air among it, what may come from another room and how a shared system is sized. An aid
//! for drawing, not a permit check.

/// Where the figures come from.
pub const SOURCE: &str = "Bbl 4.122";

/// What a room of a dwelling is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DwellingRoom {
    /// A living area (verblijfsgebied): one or more rooms to live in, taken together.
    Area,
    /// One room to live in, in a living area (verblijfsruimte).
    Room,
    /// A living area with a place for a cooking appliance.
    Cooking,
    Toilet,
    /// A bathroom, with a toilet in it or not.
    Bathroom,
}

/// What a room asks: how much (cubic metres an hour), and whether that is taken out of it; else it
/// is brought in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Needed {
    pub hourly: f64,
    pub out: bool,
}

/// Cubic decimetres a second in cubic metres an hour.
const HOURLY: f64 = 3.6;

impl DwellingRoom {
    pub const ALL: [DwellingRoom; 5] = [Self::Area, Self::Room, Self::Cooking, Self::Toilet, Self::Bathroom];

    /// What it is called in a file.
    pub fn key(self) -> &'static str {
        match self {
            Self::Area => "nl.dwelling.living-area",
            Self::Room => "nl.dwelling.living-room",
            Self::Cooking => "nl.dwelling.cooking",
            Self::Toilet => "nl.dwelling.toilet",
            Self::Bathroom => "nl.dwelling.bathroom",
        }
    }

    pub fn of_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.key() == key)
    }

    /// What one of `area` square metres asks, up to the next hundredth.
    pub fn needed(self, area: f64) -> Needed {
        let (least, by_area, out) = match self {
            Self::Area => (7.0, 0.9, false),
            Self::Room => (7.0, 0.7, false),
            Self::Cooking => (21.0, 0.9, true),
            Self::Toilet => (7.0, 0.0, true),
            Self::Bathroom => (14.0, 0.0, true),
        };
        let hourly = f64::max(by_area * area, least) * HOURLY;
        Needed { hourly: (hourly * 100.0 - 1e-6).ceil() / 100.0, out }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_room_asks_by_its_area_and_never_less_than_its_least() {
        let asks = |room: DwellingRoom, area: f64| (room.needed(area).hourly, room.needed(area).out);
        // 20 m² at 0.9 and at 0.7 dm³/s for each
        assert_eq!((asks(DwellingRoom::Area, 20.0), asks(DwellingRoom::Room, 20.0)), ((64.8, false), (50.4, false)));
        // a small one asks 7 dm³/s
        assert_eq!((asks(DwellingRoom::Area, 5.0), asks(DwellingRoom::Room, 9.9)), ((25.2, false), (25.2, false)));
        // where is cooked 21, and more where it is large
        assert_eq!((asks(DwellingRoom::Cooking, 10.0), asks(DwellingRoom::Cooking, 40.0)), ((75.6, true), (129.6, true)));
        assert_eq!((asks(DwellingRoom::Toilet, 1.2), asks(DwellingRoom::Bathroom, 30.0)), ((25.2, true), (50.4, true)));
    }

    #[test]
    fn every_kind_is_found_by_its_key() {
        assert!(DwellingRoom::ALL.iter().all(|r| DwellingRoom::of_key(r.key()) == Some(*r)));
        assert_eq!(DwellingRoom::of_key(""), None);
    }
}
