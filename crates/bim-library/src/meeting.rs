//! The ways two elements meet: the one vocabulary of butt, mitre, bend, tee, transition, cap and
//! coupling.
//!
//! The kernel's connection (`bim_core::ConnectionKind`), its join (`bim_core::join::JoinKind`) and
//! the library's recipe ([`crate::connection::Recipe`]) each carry what they need to make a
//! meeting (a plate's sizes, a fitting's radius and run), and each answers `meeting()` with what
//! it is. What the meetings are called, in a key, in English as data, and in the four languages,
//! is here and only here.
//!
//! The notion is no file format: a file holds the serde form of the carrier it is in (the
//! connection's `butt_to_profile`, the type's key `steel.butt-to-profile`), and each of those
//! keeps its own written form. [`Meeting::id`] is the form of a type's key.

use crate::Lang;

/// How two elements meet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Meeting {
    /// The second stops at the face of the first, which runs through.
    Butt,
    /// Both are cut by the plane that halves the angle between them.
    Mitre,
    /// A butt that follows the profile of the first.
    ButtToProfile,
    /// A fitting that turns one run of a service into another at a corner.
    Bend,
    /// A fitting on the face of one run that takes the end of another.
    Tee,
    /// A fitting between two runs in one line with different profiles.
    Transition,
    /// A fitting that closes the open end of one run.
    Cap,
    /// A fitting round the ends of two runs in one line with one profile.
    Coupling,
}

impl Meeting {
    pub const ALL: [Meeting; 8] = [Meeting::Butt, Meeting::Mitre, Meeting::ButtToProfile, Meeting::Bend, Meeting::Tee, Meeting::Transition, Meeting::Cap, Meeting::Coupling];

    /// The fittings among them: the ones that are a body of their own in a run.
    pub const FITTINGS: [Meeting; 5] = [Meeting::Bend, Meeting::Tee, Meeting::Transition, Meeting::Cap, Meeting::Coupling];

    /// Whether it is a fitting between runs of a service, or on the end of one.
    pub fn is_fitting(self) -> bool {
        Self::FITTINGS.contains(&self)
    }

    /// Its word in the key of a connection type (`steel.butt-to-profile`, `services.bend.duct`).
    pub fn id(self) -> &'static str {
        match self {
            Meeting::Butt => "butt",
            Meeting::Mitre => "mitre",
            Meeting::ButtToProfile => "butt-to-profile",
            Meeting::Bend => "bend",
            Meeting::Tee => "tee",
            Meeting::Transition => "transition",
            Meeting::Cap => "cap",
            Meeting::Coupling => "coupling",
        }
    }

    /// Its name in English, as data: what an exported property says.
    pub fn english(self) -> &'static str {
        match self {
            Meeting::Butt => "Butt",
            Meeting::Mitre => "Mitre",
            Meeting::ButtToProfile => "Butt to profile",
            Meeting::Bend => "Bend",
            Meeting::Tee => "Tee",
            Meeting::Transition => "Transition",
            Meeting::Cap => "Cap",
            Meeting::Coupling => "Coupling",
        }
    }

    /// What a butt, a mitre and a butt to profile are called by rule; a fitting is named for the
    /// run it is in ([`Meeting::named_for`]), and is called by its noun here.
    pub fn name(self, lang: Lang) -> String {
        let pick = |nl: &str, en: &str, de: &str, fr: &str| match lang {
            Lang::Nl => nl.to_string(),
            Lang::En => en.to_string(),
            Lang::De => de.to_string(),
            Lang::Fr => fr.to_string(),
        };
        match self {
            Meeting::Butt => pick("Stompe aansluiting", "Butt joint", "Stumpfer Anschluss", "Assemblage bout à bout"),
            Meeting::Mitre => pick("Verstek", "Mitre", "Gehrung", "Assemblage à onglet"),
            Meeting::ButtToProfile => pick("Stomp op profiel", "Butt to profile", "Stumpfer Anschluss am Profil", "Assemblage bout à bout sur profilé"),
            Meeting::Bend | Meeting::Tee | Meeting::Transition | Meeting::Cap | Meeting::Coupling => self.noun(lang).unwrap_or_default().to_string(),
        }
    }

    /// What a fitting is, in a word; none for a butt and a mitre.
    fn noun(self, lang: Lang) -> Option<&'static str> {
        let [nl, en, de, fr] = match self {
            Meeting::Bend => ["Bocht", "bend", "Bogen", "Coude"],
            Meeting::Tee => ["T-stuk", "tee", "Abzweig", "Té"],
            Meeting::Transition => ["Overgang", "transition", "Übergang", "Réduction"],
            Meeting::Cap => ["Eindkap", "cap", "Endkappe", "Bouchon"],
            Meeting::Coupling => ["Koppeling", "coupling", "Muffe", "Manchon"],
            Meeting::Butt | Meeting::Mitre | Meeting::ButtToProfile => return None,
        };
        Some(match lang {
            Lang::Nl => nl,
            Lang::En => en,
            Lang::De => de,
            Lang::Fr => fr,
        })
    }

    /// A fitting named for the run it is in, given the word for that run in `lang` (`duct`):
    /// "Bocht kanaal", "Duct bend", "Kanal-Bogen", "Coude gaine".
    pub fn named_for(self, lang: Lang, run: &str) -> String {
        let capital = |word: &str| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
        };
        let Some(noun) = self.noun(lang) else { return self.name(lang) };
        match lang {
            Lang::Nl | Lang::Fr => format!("{noun} {run}"),
            Lang::En => format!("{} {noun}", capital(run)),
            Lang::De => format!("{}-{noun}", capital(run)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_meeting_has_its_own_id_english_name_and_names() {
        for (i, a) in Meeting::ALL.iter().enumerate() {
            for b in &Meeting::ALL[i + 1..] {
                assert!(a.id() != b.id() && a.english() != b.english(), "{a:?} and {b:?}");
            }
            for lang in Lang::ALL {
                assert!(!a.name(lang).is_empty());
            }
        }
        assert_eq!(Meeting::FITTINGS.map(Meeting::is_fitting), [true; 5]);
        assert_eq!(Meeting::ALL.iter().filter(|m| m.is_fitting()).count(), 5);
    }

    #[test]
    fn a_fitting_is_named_for_its_run_in_every_language() {
        let named = |m: Meeting, run: [&str; 4]| Lang::ALL.map(|l| m.named_for(l, run[l as usize]));
        let duct = ["kanaal", "duct", "kanal", "gaine"];
        assert_eq!(named(Meeting::Bend, duct), ["Bocht kanaal", "Duct bend", "Kanal-Bogen", "Coude gaine"]);
        assert_eq!(named(Meeting::Tee, duct), ["T-stuk kanaal", "Duct tee", "Kanal-Abzweig", "Té gaine"]);
        assert_eq!(named(Meeting::Cap, duct), ["Eindkap kanaal", "Duct cap", "Kanal-Endkappe", "Bouchon gaine"]);
        assert_eq!(named(Meeting::Coupling, duct), ["Koppeling kanaal", "Duct coupling", "Kanal-Muffe", "Manchon gaine"]);
        assert_eq!(named(Meeting::Transition, ["leiding", "pipe", "rohr", "tuyau"]), ["Overgang leiding", "Pipe transition", "Rohr-Übergang", "Réduction tuyau"]);
    }
}
