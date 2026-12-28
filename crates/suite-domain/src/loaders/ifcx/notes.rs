//! What of an IFCX file was not read as it is written, in words: each kind of fault once, with how
//! often it was met and the first nodes it was met at.

use std::collections::BTreeMap;

/// A kind of fault, in English and in Dutch.
#[derive(Debug, PartialEq, Eq)]
pub struct Kind(&'static str, &'static str);

/// The information row that holds one (see [`Notes::rows`]).
pub const ROW: &str = "IFCX not read as written";

/// The information row of a file that holds nothing to draw: what it does hold (see [`contents`]).
pub const CONTENTS: &str = "IFCX contents";

macro_rules! kinds {
    ($($name:ident: $english:literal, $dutch:literal;)*) => {
        $(pub const $name: Kind = Kind($english, $dutch);)*
        const ALL: &[Kind] = &[$($name),*];
    };
}

kinds! {
    VERSION: "Written in another version of IFCX", "Geschreven in een andere versie van IFCX";
    SCHEMA: "The header names another release of the shared schema than the imports, which count", "De kop noemt een andere uitgave van het gedeelde schema dan de imports, en die gelden";
    IMPORT_MISSING: "An imported file is not there", "Een geïmporteerd bestand is er niet";
    IMPORT_UNREAD: "An imported file could not be read", "Een geïmporteerd bestand is niet te lezen";
    IMPORT_CIRCLE: "Files import each other in a circle", "Bestanden importeren elkaar in een kring";
    WRONG: "A value of the wrong kind was passed over", "Een waarde van de verkeerde soort is overgeslagen";
    NAMELESS: "A node without a path was passed over", "Een knoop zonder pad is overgeslagen";
    UNKNOWN: "A node that is held or inherited is not in the file", "Een knoop die wordt vastgehouden of geërfd staat niet in het bestand";
    CIRCLE: "Nodes hold or inherit each other in a circle, which was cut", "Knopen houden of erven elkaar in een kring; die is doorgeknipt";
    NO_CHILD: "Something is added to a child that is not there", "Er wordt iets toegevoegd aan een kind dat er niet is";
    LONG_PATH: "A path of too many steps was passed over", "Een pad met te veel stappen is overgeslagen";
    DEEP: "The tree is too deep; what lies below was left out", "De boom is te diep; wat eronder ligt is weggelaten";
    MANY: "The nodes hold each other so often that the model has no end; the rest was left out", "De knopen houden elkaar zo vaak vast dat het model geen einde heeft; de rest is weggelaten";
    TRANSFORM: "A placement is no 4 x 4 matrix and was left out", "Een plaatsing is geen matrix van 4 x 4 en is weggelaten";
    TRANSPOSED: "A placement has its translation in the last column; it was read that way round", "Een plaatsing heeft de verschuiving in de laatste kolom; zo is ze gelezen";
    FACES: "Faces name a point that is not there and were left out", "Vlakken noemen een punt dat er niet is en zijn weggelaten";
    COUNTS: "The corners of the faces do not add up", "Het aantal hoeken van de vlakken klopt niet";
    NORMALS: "Normals that fit neither the points nor the corners were left out", "Normalen die niet bij de punten of de hoeken passen zijn weggelaten";
    COLOURS: "Colours that do not fit the points were left out", "Kleuren die niet bij de punten passen zijn weggelaten";
    CLOUD: "A point cloud could not be read", "Een puntenwolk is niet te lezen";
    IMAGE: "The images on a surface could not be read", "De afbeeldingen op een oppervlak zijn niet te lezen";
    SPLATS: "The splats of a scene could not be read; its points are shown", "De splats van een scène zijn niet te lezen; de punten staan er wel";
    BESIDE: "What the file holds beside its elements could not all be read", "Wat het bestand naast zijn elementen heeft is niet allemaal te lezen";
    LIBRARY: "The materials and types of the file could not be read", "De materialen en typen van het bestand zijn niet te lezen";
    NOTHING: "Nothing to draw; nodes in the file", "Niets om te tekenen; knopen in het bestand";
}

/// How many nodes are named with a fault, and how long a name may be.
const NAMED: usize = 3;
const LONGEST: usize = 100;

#[derive(Debug, Default)]
pub struct Notes(Vec<(&'static Kind, usize, Vec<String>)>);

impl Notes {
    /// Notes a fault of `kind` at `place` (a node, a file, what was wrong).
    pub fn say(&mut self, kind: &'static Kind, place: &str) {
        self.count(kind, 1, place);
    }

    /// Notes `times` faults of `kind` at one place.
    pub fn count(&mut self, kind: &'static Kind, times: usize, place: &str) {
        if times == 0 {
            return;
        }
        let at = match self.0.iter().position(|n| n.0 == kind) {
            Some(at) => at,
            None => {
                self.0.push((kind, 0, Vec::new()));
                self.0.len() - 1
            }
        };
        let (_, all, places) = &mut self.0[at];
        *all += times;
        if places.len() < NAMED && !place.is_empty() {
            let mut short: String = place.chars().take(LONGEST).collect();
            if short.len() < place.len() {
                short.push('…');
            }
            if !places.contains(&short) {
                places.push(short);
            }
        }
    }

    /// Whether a shape, or another part of what the files hold, may have been left out: a model
    /// that shows nothing after that is not one that holds nothing.
    pub fn left_out(&self) -> bool {
        const LEFT_OUT: [&Kind; 14] = [&IMPORT_MISSING, &IMPORT_UNREAD, &IMPORT_CIRCLE, &WRONG, &NAMELESS, &LONG_PATH, &DEEP, &MANY, &FACES, &COUNTS, &CLOUD, &SPLATS, &BESIDE, &LIBRARY];
        self.0.iter().any(|(kind, ..)| LEFT_OUT.contains(kind))
    }

    /// The faults as rows of the project's information.
    pub fn rows(&self) -> impl Iterator<Item = (String, String)> + '_ {
        self.0.iter().map(|(kind, times, places)| {
            let times = if *times > 1 { format!(" ({times} x)") } else { String::new() };
            let places = if places.is_empty() { String::new() } else { format!(": {}", places.join(", ")) };
            (ROW.to_string(), format!("{}{times}{places}", kind.0))
        })
    }
}

/// What stands in the row [`CONTENTS`]: how many nodes there are, and of which classes.
pub fn contents(nodes: usize, classes: &BTreeMap<String, usize>) -> String {
    const LISTED: usize = 20;
    let mut listed: Vec<String> = classes.iter().take(LISTED).map(|(class, count)| format!("{class} {count}")).collect();
    if classes.len() > LISTED {
        listed.push("…".into());
    }
    let of = if listed.is_empty() { String::new() } else { format!(" ({})", listed.join(", ")) };
    format!("{}: {nodes}{of}", NOTHING.0)
}

/// A fault as [`Notes::rows`] says it, or what [`contents`] says, in Dutch; none for another text.
pub fn dutch(said: &str) -> Option<String> {
    ALL.iter().find_map(|kind| said.strip_prefix(kind.0).map(|rest| format!("{}{rest}", kind.1)))
}
