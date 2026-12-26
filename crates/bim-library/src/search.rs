//! Finding a thing of a library by what is typed: whatever the case and the accents, its words in
//! any order, and also by another word for the same thing ("muur" finds a wall).

/// Words for the same thing, in the languages of the suite, as they are typed: folded.
const SAME: &[&[&str]] = &[
    &["beton", "concrete"],
    &["staal", "stalen", "steel", "stahl", "acier"],
    &["hout", "timber", "wood", "holz", "bois"],
    &["baksteen", "metselwerk", "brick", "masonry", "mauerwerk", "maconnerie"],
    &["gips", "gipsplaat", "gipskarton", "gypsum", "plasterboard", "drywall"],
    &["isolatie", "insulation", "minerale wol", "mineral wool", "steenwol", "glaswol"],
    &["wand", "muur", "wall"],
    &["vloer", "floor", "slab"],
    &["dak", "roof"],
    &["kolom", "column", "stutze"],
    &["balk", "ligger", "beam"],
    &["paal", "heipaal", "pile"],
    &["deur", "door"],
    &["raam", "venster", "kozijn", "window"],
    &["trap", "stair"],
    &["leuning", "balustrade", "hekwerk", "railing"],
    &["toilet", "wc"],
    &["wastafel", "wasbak", "washbasin"],
    &["lamp", "armatuur", "verlichting", "luminaire", "lighting"],
    &["stopcontact", "wandcontactdoos", "socket"],
    &["schakelaar", "switch"],
    &["kanaal", "duct"],
    &["leiding", "buis", "pipe"],
    &["riool", "riolering", "afvoer", "drainage", "waste water"],
    &["verwarming", "heating"],
    &["meubel", "meubilair", "furniture"],
];

/// `text` as it is compared: in small letters without accents, "×" as "x" and a decimal comma as
/// a point.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut before = ' ';
    let mut chars = text.chars().flat_map(char::to_lowercase).peekable();
    while let Some(c) = chars.next() {
        match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => out.push('a'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => out.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => out.push('u'),
            'ý' | 'ÿ' => out.push('y'),
            'ñ' => out.push('n'),
            'ç' => out.push('c'),
            'ß' => out.push_str("ss"),
            'œ' => out.push_str("oe"),
            '×' => out.push('x'),
            ',' if before.is_ascii_digit() && chars.peek().is_some_and(char::is_ascii_digit) => out.push('.'),
            c => out.push(c),
        }
        before = c;
    }
    out
}

/// How well a thing is found, the best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Hit {
    /// All that is typed stands in its own words as it is typed.
    Whole,
    /// Every word of it stands in its own words.
    Words,
    /// Every word of it, or another word for the same, stands in what else is known of it: its
    /// name in another language.
    Meaning,
}

/// What is typed to find something.
#[derive(Debug, Clone)]
pub struct Query {
    whole: String,
    /// Each word, and the other words for the same.
    words: Vec<(String, Vec<&'static str>)>,
}

impl Query {
    pub fn new(typed: &str) -> Query {
        let folded = fold(typed);
        let words: Vec<(String, Vec<&'static str>)> = folded.split_whitespace().map(|word| (word.to_string(), same(word))).collect();
        Query { whole: words.iter().map(|(word, _)| word.as_str()).collect::<Vec<_>>().join(" "), words }
    }

    /// How the thing of `own` words (its name as it is listed, its key) and `more` (its names in
    /// other languages) is found; none when it is not. Nothing typed finds everything.
    pub fn hit(&self, own: &[&str], more: &[&str]) -> Option<Hit> {
        let own = fold(&own.join("\n"));
        if own.contains(&self.whole) {
            return Some(Hit::Whole);
        }
        if self.words.iter().all(|(word, _)| own.contains(word.as_str())) {
            return Some(Hit::Words);
        }
        let all = if more.is_empty() { own } else { format!("{own}\n{}", fold(&more.join("\n"))) };
        self.words.iter().all(|(word, same)| all.contains(word.as_str()) || same.iter().any(|other| all.contains(other))).then_some(Hit::Meaning)
    }
}

/// The other words for `word`, of which four letters are enough: "isol" is "isolatie".
fn same(word: &str) -> Vec<&'static str> {
    let is = |other: &&str| *other == word || word.chars().count() >= 4 && other.starts_with(word);
    SAME.iter().filter(|group| group.iter().any(|other| is(other))).flat_map(|group| group.iter().copied()).filter(|other| *other != word).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thing_is_found_whatever_the_case_the_accents_and_the_order_of_the_words() {
        let hit = |typed: &str, own: &str| Query::new(typed).hit(&[own], &[]);
        assert_eq!(hit("HEA 2", "HEA 200"), Some(Hit::Whole));
        assert_eq!((hit("beton  gewapend", "gewapend beton"), hit("gewapend beton", "Gewapend Beton")), (Some(Hit::Words), Some(Hit::Whole)));
        assert_eq!((hit("beton armé", "béton arme"), hit("mortel", "Mörtel"), hit("aussenwand", "Außenwand")), (Some(Hit::Whole), Some(Hit::Whole), Some(Hit::Whole)));
        // a size with a comma or a point, with a cross or an x
        assert_eq!((hit("12,5", "gipsplaat 12.5 mm"), hit("12.5", "gipsplaat 12,5 mm"), hit("600x600", "600×600")), (Some(Hit::Whole), Some(Hit::Whole), Some(Hit::Whole)));
        assert_eq!((hit("beton staal", "gewapend beton"), hit("", "anything")), (None, Some(Hit::Whole)));
    }

    #[test]
    fn another_word_for_it_and_its_name_in_another_language_find_it_after_its_own() {
        let query = Query::new("muur");
        assert_eq!((query.hit(&["spouwmuur"], &[]), query.hit(&["binnenwand 100"], &[]), query.hit(&["vloer"], &[])), (Some(Hit::Whole), Some(Hit::Meaning), None));
        assert!(Hit::Whole < Hit::Words && Hit::Words < Hit::Meaning, "the best first");
        assert_eq!(Query::new("chair").hit(&["stoel"], &["chair", "Stuhl"]), Some(Hit::Meaning));
        // each word may be found in its own way; four letters of a word say which it is
        assert_eq!(Query::new("betonnen muur 200").hit(&["betonnen wand 200"], &[]), Some(Hit::Meaning));
        assert_eq!((Query::new("isol").hit(&["mineral wool"], &[]), Query::new("iso").hit(&["mineral wool"], &[])), (Some(Hit::Meaning), None));
    }

    #[test]
    fn the_words_for_the_same_are_folded_and_stand_in_one_group() {
        let mut seen = std::collections::HashSet::new();
        for word in SAME.iter().flat_map(|group| group.iter()) {
            assert_eq!(fold(word), *word);
            assert!(seen.insert(*word), "{word} stands twice");
        }
    }
}
