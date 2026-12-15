//! Exceptions of a clash test: the elements it leaves out. Written as a short expression:
//! alternatives with `;` between (any of them leaves an element out: OR), in each alternative
//! terms with `&` between (all of them have to hold: AND), and `!` before a term turns it round
//! (NOT). A term is `class:IfcWall*`, `name:*beton*`, `layer:Temp*`, `model:Arch*` or
//! `property:FireRating=60*`; the same patterns as the sides of a test take (`*` at an end, `|`
//! between choices). A term without a name before it is a class.
//!
//! `class:IfcWall* & !name:*buiten*; layer:Temp*` leaves out the walls that are not called
//! `buiten`, and everything on a layer that starts with `Temp`.

use super::rules::matches;

/// What an expression asks of an element, one term of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Term {
    pub not: bool,
    pub what: What,
    pub pattern: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    Class,
    Name,
    Layer,
    Model,
    /// A property by its name.
    Property(String),
}

/// What an element is, as the terms ask for it.
pub struct Facts<'a> {
    pub class: &'a str,
    pub name: &'a str,
    pub layer: &'a str,
    pub model: &'a str,
    /// The value of a property by its name.
    pub property: &'a dyn Fn(&str) -> Option<String>,
}

/// An expression read: the alternatives, each its terms.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Exceptions(pub Vec<Vec<Term>>);

impl Exceptions {
    /// Reads the text; an alternative with a term that cannot be read (a name that is none, a
    /// term of nothing) is left out whole, so a mistake in typing makes the rule leave out less,
    /// not more.
    pub fn parse(text: &str) -> Exceptions {
        let alternatives = text.split(';').filter_map(|alternative| {
            let terms: Option<Vec<Term>> = alternative.split('&').filter(|t| !t.trim().is_empty()).map(Self::term).collect();
            terms.filter(|t| !t.is_empty())
        });
        Exceptions(alternatives.collect())
    }

    fn term(text: &str) -> Option<Term> {
        let text = text.trim();
        let (not, text) = match text.strip_prefix('!') {
            Some(rest) => (true, rest.trim()),
            None => (false, text),
        };
        let (what, pattern) = match text.split_once(':') {
            Some((kind, pattern)) => {
                let kind = kind.trim().to_lowercase();
                let what = match kind.as_str() {
                    "class" | "klasse" => What::Class,
                    "name" | "naam" => What::Name,
                    "layer" | "laag" => What::Layer,
                    "model" => What::Model,
                    "property" | "eigenschap" => {
                        let (name, value) = pattern.split_once('=')?;
                        return (!name.trim().is_empty()).then(|| Term { not, what: What::Property(name.trim().to_string()), pattern: value.trim().to_string() });
                    }
                    _ => return None,
                };
                (what, pattern.trim())
            }
            None => (What::Class, text),
        };
        (!pattern.is_empty()).then(|| Term { not, what, pattern: pattern.to_string() })
    }

    /// Whether there is nothing to leave out.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether the element is left out: all the terms of some alternative hold.
    pub fn leaves_out(&self, facts: &Facts) -> bool {
        self.0.iter().any(|terms| terms.iter().all(|t| t.holds(facts)))
    }
}

impl Term {
    fn holds(&self, facts: &Facts) -> bool {
        let fits = match &self.what {
            What::Class => matches(&self.pattern, facts.class),
            What::Name => matches(&self.pattern, facts.name),
            What::Layer => matches(&self.pattern, facts.layer),
            What::Model => matches(&self.pattern, facts.model),
            What::Property(name) => (facts.property)(name).is_some_and(|v| matches(&self.pattern, &v)),
        };
        fits != self.not
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left_out(text: &str, class: &str, name: &str, layer: &str, rating: Option<&str>) -> bool {
        let property = |p: &str| (p == "FireRating").then(|| rating.map(str::to_string)).flatten();
        Exceptions::parse(text).leaves_out(&Facts { class, name, layer, model: "arch.ifc", property: &property })
    }

    #[test]
    fn terms_with_and_are_all_asked_alternatives_with_semicolons_any() {
        let text = "class:IfcWall* & !name:*buiten*; layer:Temp*";
        // a wall that is not called outside: left out
        assert!(left_out(text, "IfcWall", "Binnenwand", "A", None));
        // an outside wall is not, except on a temporary layer
        assert!(!left_out(text, "IfcWall", "Buitenwand", "A", None));
        assert!(left_out(text, "IfcWall", "Buitenwand", "Temp 1", None));
        // other classes only by the layer
        assert!(!left_out(text, "IfcDuct", "Kanaal", "A", None));
        assert!(left_out(text, "IfcDuct", "Kanaal", "Temp 2", None));
    }

    #[test]
    fn a_term_with_no_name_is_a_class_and_a_property_is_read_by_its_name() {
        assert!(left_out("IfcDoor*", "IfcDoorStandardCase", "", "", None));
        assert!(left_out("property:FireRating=60*", "IfcWall", "", "", Some("60 min")));
        assert!(!left_out("property:FireRating=60*", "IfcWall", "", "", Some("30 min")));
        assert!(!left_out("property:FireRating=60*", "IfcWall", "", "", None));
        // not having a rating
        assert!(left_out("!property:FireRating=*", "IfcWall", "", "", None));
        // any case, and Dutch names of the terms
        assert!(left_out("KLASSE:ifcwall; model:ARCH*", "IfcSlab", "", "", None));
        assert!(left_out("laag:LEIDING* | KABEL*", "IfcPipe", "", "Kabelbaan", None));
    }

    #[test]
    fn what_cannot_be_read_leaves_nothing_out() {
        for text in ["", " ; & ", "colour:red", "property:FireRating", "class:", "!"] {
            assert!(Exceptions::parse(text).is_empty(), "{text:?}");
            assert!(!left_out(text, "IfcWall", "Wand", "A", Some("60")), "{text:?}");
        }
        // a mistake in one term loses its alternative, not just the term (which would leave out more)
        assert_eq!(Exceptions::parse("class:IfcWall & colour:red; layer:Temp*").0.len(), 1);
        assert!(!left_out("class:IfcWall & colour:red", "IfcWall", "", "", None));
    }
}
