//! The Modeller's keys, as the reference modeller has them: two letters typed within [`WINDOW`]
//! are one command (WA draws a wall, DR places a door, MV moves, CS makes another like the one
//! selected), and some letters are a command alone. A letter that starts a pair waits for the
//! second one; when none comes in time it does what it does alone (W a wall, D a door). G and S
//! do not wait: G grabs and S selects at once, and still start their pairs (GR, SB, SE).
//!
//! Only plain letters count: with Ctrl or Alt a key is a shortcut of the app, and a key a text
//! field takes never gets here. PageUp and PageDown step through the levels (the shell maps them).

use web_time::{Duration, Instant};

/// How long a letter that starts a pair waits for the second one.
pub const WINDOW: Duration = Duration::from_millis(750);

pub use crate::app::kinds::modeller::keys::ModelKey;

/// The letters that are a command alone (lower case).
pub const SINGLE: &[(char, ModelKey)] = &[
    ('s', ModelKey::Select),
    ('w', ModelKey::Wall),
    ('g', ModelKey::Grab),
    ('i', ModelKey::Grid),
    ('d', ModelKey::Door),
    ('o', ModelKey::Window),
    ('c', ModelKey::Section),
];

/// The two letters that are a command together (lower case).
pub const PAIRS: &[(&str, ModelKey)] = &[
    ("wa", ModelKey::Wall),
    ("dr", ModelKey::Door),
    ("wn", ModelKey::Window),
    ("sb", ModelKey::Slab),
    ("gr", ModelKey::Grid),
    ("gl", ModelKey::Grid),
    ("sl", ModelKey::Slab),
    ("se", ModelKey::Section),
    ("tx", ModelKey::Text),
    ("li", ModelKey::DrawLine),
    ("pl", ModelKey::DrawPolyline),
    // AR is the array, as the reference modeller has it; with nothing selected it draws an arc
    // on the view as it did (see `key_actions`)
    ("ar", ModelKey::Array),
    ("ra", ModelKey::ArrayRadial),
    ("el", ModelKey::DrawEllipse),
    ("rc", ModelKey::DrawRectangle),
    ("ci", ModelKey::DrawCircle),
    ("cs", ModelKey::CreateSimilar),
    ("sa", ModelKey::SelectInstances),
    ("ma", ModelKey::MatchType),
    ("de", ModelKey::Delete),
    ("mv", ModelKey::Move),
    ("co", ModelKey::Copy),
    ("ro", ModelKey::Rotate),
    ("re", ModelKey::Scale),
    ("sp", ModelKey::Split),
    ("mm", ModelKey::Mirror),
    ("al", ModelKey::Align),
    ("cl", ModelKey::Column),
    ("bm", ModelKey::Beam),
    ("di", ModelKey::Dimension),
    ("fl", ModelKey::Slab),
    ("cw", ModelKey::System),
    ("ob", ModelKey::Object),
    ("iv", ModelKey::CastIn),
    ("za", ModelKey::ZoomAll),
    ("lv", ModelKey::LevelMark),
    // BE is the beam as well as BM (the letters of the drawing commands elsewhere)
    ("be", ModelKey::Beam),
    ("lb", ModelKey::Label),
    ("tr", ModelKey::Trim),
    ("ex", ModelKey::Extend),
    ("of", ModelKey::Offset),
    ("tw", ModelKey::JoinMitre),
    ("jt", ModelKey::JoinLast),
    ("gp", ModelKey::Group),
    ("ug", ModelKey::Ungroup),
    // the reference modeller's other letters for what is here already: ZF and ZE fit the
    // model as ZA does, DM mirrors as MM does (the axis is drawn either way), DL draws a
    // line on the view, MD goes back to selecting and CM places an object
    ("zf", ModelKey::ZoomAll),
    ("ze", ModelKey::ZoomAll),
    ("dm", ModelKey::Mirror),
    ("dl", ModelKey::DrawLine),
    ("md", ModelKey::Select),
    ("cm", ModelKey::Object),
    // the view's style. (HH, HI, HR and HL are left out: H alone hides at once, and a pair on
    // H would make it wait for a second letter.)
    ("wf", ModelKey::Wireframe),
    ("sd", ModelKey::Shaded),
];

/// The two letters of commands of the ribbon that are no [`ModelKey`]: the letters and the id of
/// the command.
pub const COMMANDS: &[(&str, &str)] = &[
    ("rf", "model.roof"),
    ("cg", "model.ceiling"),
    ("rp", "model.ramp"),
    ("rl", "model.railing"),
    ("rb", "model.rebar"),
    ("nr", "model.number"),
    ("ek", "sketch.edit"),
    ("ll", "project.level"),
    ("sh", "project.sheet"),
    ("tl", "view.thin-lines"),
    ("vv", "view.looks"),
    ("wt", "view.tile"),
    ("vg", "view.looks"),
    ("pn", "grid.lock"),
];

/// The commands that run at once although their letter starts a pair: alone they do no harm before
/// the pair's (G grabs, and GR lets go again for the grid tool; I is the grid tool, and IV takes
/// the cast-in tool in its place).
pub const EAGER: &[ModelKey] = &[ModelKey::Grab, ModelKey::Select, ModelKey::Grid];

/// What a letter typed comes to: a command of the Modeller, a command of the ribbon by its id, or
/// a letter without a use here, given back to the app's own shortcuts (F fits, H hides).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Key(ModelKey),
    Command(&'static str),
    Letter(char),
}

/// The letters and pairs of letters that are a command, as they come or as the user set them.
#[derive(Debug, Clone, PartialEq)]
pub struct Letters(Vec<(String, Step)>);

impl Letters {
    /// One letter or two (lower case) and what they do; of the same letters the first counts.
    pub fn new(letters: Vec<(String, Step)>) -> Letters {
        Letters(letters)
    }

    /// The letters as they come.
    pub fn standard() -> std::sync::Arc<Letters> {
        static STANDARD: std::sync::OnceLock<std::sync::Arc<Letters>> = std::sync::OnceLock::new();
        STANDARD
            .get_or_init(|| {
                let singles = SINGLE.iter().map(|(c, k)| (c.to_string(), Step::Key(*k)));
                let pairs = PAIRS.iter().map(|(p, k)| (p.to_string(), Step::Key(*k)));
                std::sync::Arc::new(Letters(singles.chain(pairs).chain(COMMANDS.iter().map(|(p, id)| (p.to_string(), Step::Command(id)))).collect()))
            })
            .clone()
    }

    fn get(&self, letters: &str) -> Option<Step> {
        self.0.iter().find(|(l, _)| l == letters).map(|(_, s)| *s)
    }

    /// A letter alone: its command, else the letter itself.
    fn alone(&self, c: char) -> Step {
        self.get(c.encode_utf8(&mut [0; 4])).unwrap_or(Step::Letter(c))
    }

    /// Whether a pair starts with this letter.
    fn starts_pair(&self, c: char) -> bool {
        self.0.iter().any(|(l, _)| l.len() == 2 && l.starts_with(c))
    }
}

/// The letters typed so far: the one waiting for its pair, and when it was typed.
#[derive(Debug, Clone, Default)]
pub struct KeySequence {
    /// The letter, when it was typed, and whether it ran already (see [`EAGER`]).
    pending: Option<(char, Instant, bool)>,
    /// The letters as the user set them; `None` as they come.
    letters: Option<std::sync::Arc<Letters>>,
}

impl KeySequence {
    /// The letters that count from now on (`None`: as they come).
    pub fn set_letters(&mut self, letters: Option<std::sync::Arc<Letters>>) {
        self.pending = None;
        self.letters = letters;
    }

    fn letters(&self) -> std::sync::Arc<Letters> {
        self.letters.clone().unwrap_or_else(Letters::standard)
    }

    /// Whether letter `c` alone is the command `key`.
    pub fn is_alone(&self, c: char, key: ModelKey) -> bool {
        self.letters().alone(c) == Step::Key(key)
    }

    /// Whether letter `c`, typed now, makes a pair with the one waiting.
    pub fn completes(&self, c: char) -> bool {
        self.pending.is_some_and(|(first, ..)| self.letters().get(&format!("{first}{}", c.to_ascii_lowercase())).is_some())
    }

    /// Letter `c` typed at `now`: what it comes to, in order (nothing while it waits for a
    /// second letter).
    pub fn steps(&mut self, c: char, now: Instant) -> Vec<Step> {
        let c = c.to_ascii_lowercase();
        let letters = self.letters();
        let mut out = Vec::new();
        if let Some((first, at, ran)) = self.pending.take() {
            if now.duration_since(at) <= WINDOW {
                let pair: String = [first, c].iter().collect();
                if let Some(step) = letters.get(&pair) {
                    return vec![step];
                }
            }
            // no such pair, or too late: the first is what it is alone
            if !ran {
                out.push(letters.alone(first));
            }
        }
        if letters.starts_pair(c) {
            let eager = matches!(letters.alone(c), Step::Key(k) if EAGER.contains(&k));
            if eager {
                out.push(letters.alone(c));
            }
            self.pending = Some((c, now, eager));
        } else {
            out.push(letters.alone(c));
        }
        out
    }

    /// The commands of [`KeySequence::steps`] alone.
    pub fn press(&mut self, c: char, now: Instant) -> Vec<ModelKey> {
        self.steps(c, now).into_iter().filter_map(|s| match s {
            Step::Key(k) => Some(k),
            _ => None,
        }).collect()
    }

    /// The time is `now`: a letter that waited longer than [`WINDOW`] is what it is alone.
    pub fn expire_step(&mut self, now: Instant) -> Option<Step> {
        let (c, at, ran) = self.pending?;
        if now.duration_since(at) <= WINDOW {
            return None;
        }
        self.pending = None;
        (!ran).then(|| self.letters().alone(c))
    }

    /// The command of [`KeySequence::expire_step`], if it is one.
    pub fn expire(&mut self, now: Instant) -> Option<ModelKey> {
        match self.expire_step(now)? {
            Step::Key(k) => Some(k),
            _ => None,
        }
    }

    /// The letter waiting for its pair.
    pub fn pending(&self) -> Option<char> {
        self.pending.map(|(c, ..)| c)
    }

    /// Forgets the letter waiting.
    pub fn clear(&mut self) {
        self.pending = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use web_time::Duration;

    #[test]
    fn a_letter_that_starts_no_pair_runs_at_once_and_one_that_does_waits() {
        let t = Instant::now();
        let mut k = KeySequence::default();
        assert_eq!(k.press('i', t), vec![ModelKey::Grid]);
        // w starts wa and wn: it waits, and alone it is the wall
        assert!(k.press('w', t).is_empty());
        assert_eq!(k.pending(), Some('w'));
        assert_eq!(k.expire(t + Duration::from_millis(500)), None);
        assert_eq!(k.expire(t + Duration::from_millis(760)), Some(ModelKey::Wall));
        assert_eq!(k.pending(), None);
    }

    #[test]
    fn the_reference_modellers_other_letters_give_what_is_there_already() {
        let t = Instant::now();
        let mut k = KeySequence::default();
        let mut pair = |a: char, b: char| {
            k.press(a, t);
            k.press(b, t + Duration::from_millis(100)).last().copied()
        };
        // fitting, mirroring about a drawn axis, a line on the view, selecting, an object
        assert_eq!((pair('z', 'f'), pair('z', 'e'), pair('d', 'm')), (Some(ModelKey::ZoomAll), Some(ModelKey::ZoomAll), Some(ModelKey::Mirror)));
        assert_eq!((pair('d', 'l'), pair('m', 'd'), pair('c', 'm')), (Some(ModelKey::DrawLine), Some(ModelKey::Select), Some(ModelKey::Object)));
        assert_eq!((pair('a', 'r'), pair('r', 'a')), (Some(ModelKey::Array), Some(ModelKey::ArrayRadial)));
        // the view's style
        assert_eq!((pair('w', 'f'), pair('s', 'd')), (Some(ModelKey::Wireframe), Some(ModelKey::Shaded)));
        // no two commands on one pair
        for (i, (p, _)) in PAIRS.iter().enumerate() {
            assert!(PAIRS[i + 1..].iter().all(|(q, _)| q != p), "{p} twice");
        }
        // H alone is still the app's own (it hides) and runs at once: no pair starts with it
        let mut k = KeySequence::default();
        assert_eq!(k.steps('h', t), vec![Step::Letter('h')]);
    }

    #[test]
    fn two_letters_within_the_window_are_one_command() {
        let t = Instant::now();
        let mut k = KeySequence::default();
        let mut pair = |a: char, b: char| {
            assert!(k.press(a, t).is_empty(), "{a}");
            k.press(b, t + Duration::from_millis(300))
        };
        for (a, b, key) in [
            ('w', 'a', ModelKey::Wall),
            ('d', 'r', ModelKey::Door),
            ('w', 'n', ModelKey::Window),
            ('c', 'l', ModelKey::Column),
            ('b', 'm', ModelKey::Beam),
            ('d', 'i', ModelKey::Dimension),
            ('d', 'e', ModelKey::Delete),
            ('m', 'v', ModelKey::Move),
            ('c', 'o', ModelKey::Copy),
            ('r', 'o', ModelKey::Rotate),
            ('m', 'm', ModelKey::Mirror),
            ('c', 's', ModelKey::CreateSimilar),
            ('t', 'x', ModelKey::Text),
            ('z', 'a', ModelKey::ZoomAll),
        ] {
            assert_eq!(pair(a, b), vec![key], "{a}{b}");
        }
        // too late: the first runs alone, the second waits for its own pair
        assert!(k.press('d', t).is_empty());
        assert_eq!(k.press('w', t + Duration::from_millis(800)), vec![ModelKey::Door]);
        k.clear();
        // a pending letter with no command of its own and no pair: nothing
        assert!(k.press('m', t).is_empty());
        assert_eq!(k.press('x', t + Duration::from_millis(100)), vec![]);
        assert_eq!(k.pending(), None);
        // upper case is the same key
        assert_eq!(k.press('I', t), vec![ModelKey::Grid]);
    }

    #[test]
    fn the_two_letter_aliases_of_the_drawing_commands_are_pairs() {
        let t = Instant::now();
        let mut k = KeySequence::default();
        for (a, b, key) in [
            ('l', 'v', ModelKey::LevelMark),
            ('b', 'e', ModelKey::Beam),
            ('l', 'b', ModelKey::Label),
            ('t', 'r', ModelKey::Trim),
            ('e', 'x', ModelKey::Extend),
            ('o', 'f', ModelKey::Offset),
        ] {
            assert!(k.press(a, t).is_empty(), "{a} waits for its pair");
            assert_eq!(k.press(b, t + Duration::from_millis(300)), vec![key], "{a}{b}");
        }
        // O alone is still the window, once its time is up
        assert!(k.press('o', t).is_empty());
        assert_eq!(k.expire(t + Duration::from_millis(760)), Some(ModelKey::Window));
    }

    #[test]
    fn g_and_s_run_at_once_and_still_start_their_pairs() {
        let t = Instant::now();
        let mut k = KeySequence::default();
        // G grabs at once; R right after it makes it the grid tool instead
        assert_eq!(k.press('g', t), vec![ModelKey::Grab]);
        assert_eq!(k.press('r', t + Duration::from_millis(200)), vec![ModelKey::Grid]);
        // alone it ran already: nothing more when its time is up, nor before another letter
        assert_eq!(k.press('g', t), vec![ModelKey::Grab]);
        assert_eq!(k.expire(t + Duration::from_millis(800)), None);
        assert_eq!(k.pending(), None);
        assert_eq!(k.press('g', t), vec![ModelKey::Grab]);
        assert_eq!(k.press('i', t + Duration::from_millis(100)), vec![ModelKey::Grid]);
        // S selects at once, and SB is the slab, SE the section
        assert_eq!(k.press('s', t), vec![ModelKey::Select]);
        assert_eq!(k.press('b', t + Duration::from_millis(100)), vec![ModelKey::Slab]);
        assert_eq!(k.press('s', t), vec![ModelKey::Select]);
        assert_eq!(k.press('e', t + Duration::from_millis(100)), vec![ModelKey::Section]);
    }

    #[test]
    fn letters_the_user_set_count_instead_of_those_that_come_along() {
        let t = Instant::now();
        let mut k = KeySequence::default();
        // as they come: RF is the roof, a command of the ribbon
        assert!(k.steps('r', t).is_empty() && k.completes('f') && !k.completes('q'));
        assert_eq!(k.steps('f', t), vec![Step::Command("model.roof")]);
        // Q grabs, QQ is the wall, W nothing any more
        let own = vec![("q".to_string(), Step::Key(ModelKey::Grab)), ("qq".to_string(), Step::Key(ModelKey::Wall))];
        k.set_letters(Some(std::sync::Arc::new(Letters::new(own))));
        assert!(k.is_alone('q', ModelKey::Grab) && !k.is_alone('g', ModelKey::Grab));
        assert_eq!(k.steps('w', t), vec![Step::Letter('w')]);
        assert_eq!(k.steps('q', t), vec![Step::Key(ModelKey::Grab)], "grabbing does not wait");
        assert_eq!(k.steps('q', t), vec![Step::Key(ModelKey::Wall)]);
        k.set_letters(None);
        assert!(k.is_alone('g', ModelKey::Grab));
    }

    #[test]
    fn letters_without_a_command_of_the_modeller_are_given_back() {
        let t = Instant::now();
        let mut k = KeySequence::default();
        // h hides in the app: not the Modeller's, so it is given back at once
        assert_eq!(k.steps('h', t), vec![Step::Letter('h')]);
        // f starts fl: it waits, and when no l comes it is given back
        assert!(k.steps('f', t).is_empty());
        assert_eq!(k.expire_step(t + Duration::from_millis(800)), Some(Step::Letter('f')));
        // m then x within the window: no pair, both given back
        assert!(k.steps('m', t).is_empty());
        assert_eq!(k.steps('x', t + Duration::from_millis(100)), vec![Step::Letter('m'), Step::Letter('x')]);
        // a command stays a command
        assert_eq!(k.steps('i', t), vec![Step::Key(ModelKey::Grid)]);
    }

    #[test]
    fn every_pair_and_letter_is_in_the_table_once() {
        let mut seen = std::collections::HashSet::new();
        for (c, _) in SINGLE {
            assert!(seen.insert(c.to_string()));
        }
        for (p, _) in PAIRS {
            assert!(seen.insert(p.to_string()) && p.len() == 2, "{p}");
        }
        for (p, _) in COMMANDS {
            assert!(seen.insert(p.to_string()) && p.len() == 2, "{p}");
        }
        // a command that runs at once has a letter alone that starts a pair
        let letters = Letters::standard();
        for key in EAGER {
            assert!(SINGLE.iter().any(|(c, k)| k == key && letters.starts_pair(*c)), "{key:?}");
        }
    }
}
