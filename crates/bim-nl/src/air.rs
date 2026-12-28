//! The least ventilation of the rooms of a new building by the Dutch building decree (Besluit
//! bouwwerken leefomgeving, article 4.122, paragraphs 1, 2, 3, 5 and 6), as the information point
//! for that decree gives the figures.
//!
//! A room of a dwelling asks by its area, a room of another building by the people it is for. Not
//! in here: the fresh air among it, what may come from another room, how a shared system is sized,
//! and the cooking appliance in a building that is no dwelling. An aid for drawing, not a permit
//! check.

/// Where the figures come from.
pub const SOURCE: &str = "Bbl 4.122";

/// What a room is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomUse {
    /// A living area of a dwelling (verblijfsgebied): one or more rooms to live in, taken together.
    Area,
    /// One room to live in, in a living area of a dwelling (verblijfsruimte).
    Room,
    /// A living area of a dwelling with a place for a cooking appliance.
    Cooking,
    /// A toilet, in a building of any kind.
    Toilet,
    /// A bathroom, with a toilet in it or not, in a building of any kind.
    Bathroom,
    Office,
    Teaching,
    Childcare,
    /// Gathering without drinking alcohol: a restaurant, a meeting room, a theatre.
    Gathering,
    /// Gathering where alcohol is drunk: it asks by its area as well.
    Drinking,
    Shop,
    Sport,
    Industry,
    /// Healthcare with beds for patients, and without.
    Ward,
    Care,
    Lodging,
    /// The cell of a prison, and what else is in one.
    Cell,
    Prison,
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

impl RoomUse {
    pub const ALL: [RoomUse; 18] = [
        Self::Area,
        Self::Room,
        Self::Cooking,
        Self::Toilet,
        Self::Bathroom,
        Self::Office,
        Self::Teaching,
        Self::Childcare,
        Self::Gathering,
        Self::Drinking,
        Self::Shop,
        Self::Sport,
        Self::Industry,
        Self::Ward,
        Self::Care,
        Self::Lodging,
        Self::Cell,
        Self::Prison,
    ];

    /// What it is called in a file.
    pub fn key(self) -> &'static str {
        match self {
            Self::Area => "nl.dwelling.living-area",
            Self::Room => "nl.dwelling.living-room",
            Self::Cooking => "nl.dwelling.cooking",
            Self::Toilet => "nl.dwelling.toilet",
            Self::Bathroom => "nl.dwelling.bathroom",
            Self::Office => "nl.office",
            Self::Teaching => "nl.teaching",
            Self::Childcare => "nl.gathering.childcare",
            Self::Gathering => "nl.gathering",
            Self::Drinking => "nl.gathering.alcohol",
            Self::Shop => "nl.shop",
            Self::Sport => "nl.sport",
            Self::Industry => "nl.industry",
            Self::Ward => "nl.healthcare.beds",
            Self::Care => "nl.healthcare",
            Self::Lodging => "nl.lodging",
            Self::Cell => "nl.prison.cell",
            Self::Prison => "nl.prison",
        }
    }

    pub fn of_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.key() == key)
    }

    /// The air it asks for each person, in cubic decimetres a second; none for a room that does
    /// not ask by its people.
    pub fn per_person(self) -> Option<f64> {
        match self {
            Self::Area | Self::Room | Self::Cooking | Self::Toilet | Self::Bathroom => None,
            Self::Lodging | Self::Cell | Self::Ward => Some(12.0),
            Self::Teaching => Some(8.5),
            Self::Office | Self::Childcare | Self::Sport | Self::Industry | Self::Care | Self::Prison => Some(6.5),
            Self::Gathering | Self::Drinking | Self::Shop => Some(4.0),
        }
    }

    /// What one of `area` square metres for `people` asks, up to the next hundredth; none where it
    /// asks by its people and they are not said.
    pub fn needed(self, area: f64, people: Option<f64>) -> Option<Needed> {
        let (least, by_area, out) = match self {
            Self::Area => (7.0, 0.9, false),
            Self::Room => (7.0, 0.7, false),
            Self::Cooking => (21.0, 0.9, true),
            Self::Toilet => (7.0, 0.0, true),
            Self::Bathroom => (14.0, 0.0, true),
            Self::Drinking => (4.0 * people?, 3.8, false),
            _ => (self.per_person()? * people?, 0.0, false),
        };
        let hourly = f64::max(by_area * area, least) * HOURLY;
        Some(Needed { hourly: (hourly * 100.0 - 1e-6).ceil() / 100.0, out })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_room_of_a_dwelling_asks_by_its_area_and_never_less_than_its_least() {
        let asks = |room: RoomUse, area: f64| room.needed(area, None).map(|n| (n.hourly, n.out)).unwrap();
        // 20 m² at 0.9 and at 0.7 dm³/s for each
        assert_eq!((asks(RoomUse::Area, 20.0), asks(RoomUse::Room, 20.0)), ((64.8, false), (50.4, false)));
        // a small one asks 7 dm³/s
        assert_eq!((asks(RoomUse::Area, 5.0), asks(RoomUse::Room, 9.9)), ((25.2, false), (25.2, false)));
        // where is cooked 21, and more where it is large
        assert_eq!((asks(RoomUse::Cooking, 10.0), asks(RoomUse::Cooking, 40.0)), ((75.6, true), (129.6, true)));
        assert_eq!((asks(RoomUse::Toilet, 1.2), asks(RoomUse::Bathroom, 30.0)), ((25.2, true), (50.4, true)));
    }

    #[test]
    fn a_room_of_another_building_asks_by_its_people() {
        let asks = |room: RoomUse, area: f64, people: f64| room.needed(area, Some(people)).map(|n| (n.hourly, n.out)).unwrap();
        // 10 people at 6.5, 8.5, 12 and 4 dm³/s, however large it is
        assert_eq!((asks(RoomUse::Office, 20.0, 10.0), asks(RoomUse::Office, 200.0, 10.0)), ((234.0, false), (234.0, false)));
        assert_eq!((asks(RoomUse::Teaching, 50.0, 10.0).0, asks(RoomUse::Ward, 50.0, 10.0).0, asks(RoomUse::Shop, 50.0, 10.0).0), (306.0, 432.0, 144.0));
        // where alcohol is drunk 3.8 dm³/s for each m² at the least
        assert_eq!((asks(RoomUse::Drinking, 100.0, 50.0).0, asks(RoomUse::Drinking, 100.0, 100.0).0), (1368.0, 1440.0));
        // nothing is assumed of who is not said
        assert!(RoomUse::ALL.iter().all(|r| r.needed(20.0, None).is_none() == r.per_person().is_some()));
    }

    #[test]
    fn every_kind_is_found_by_its_key() {
        assert!(RoomUse::ALL.iter().all(|r| RoomUse::of_key(r.key()) == Some(*r)));
        assert_eq!(RoomUse::of_key(""), None);
    }
}
