//! The house style of an office and the project that follows it: the project takes the style with
//! the drawing standard and the hatches it carries (`bim_library::house::carried`), and gives
//! them back with it when it is kept or saved.

use crate::app::App;
use crate::title_block::SUITE_FONT;
use crate::typeface::Face;
use bim_library::drawing::{Standard, TextStyle};
use bim_library::house::HouseStyle;

/// The text style the texts and the labels of a drawing are written by, unless they say otherwise.
const NOTE_STYLE: &str = "2.5";

/// What the letters of a project's drawings are written by: the text styles of its drawing standard
/// and the typeface of its house style (empty: the suite's own).
#[derive(Debug, Clone, PartialEq)]
pub struct Lettering {
    styles: Vec<TextStyle>,
    family: String,
}

impl Lettering {
    /// That of a document that was given none.
    pub fn starter() -> Self {
        Self { styles: Standard::netherlands().text_styles, family: String::new() }
    }
}

impl App {
    /// The project follows `style`: its drawings have the pens, the line styles and the text
    /// styles it carries, and its materials the hatches. What the style carries none of stays as
    /// the project has it.
    pub fn take_house(&mut self, style: HouseStyle) {
        let (style, carried) = style.apart();
        if let Some(standard) = carried.drawing {
            self.standard = standard.brought_up();
            self.standard_view = Default::default();
        }
        if let Some(hatches) = carried.hatches {
            hatches.give(&mut self.library);
        }
        if let Some(key) = &style.hatch_standard {
            self.library.choose_hatch_standard(key);
        }
        self.house = style;
    }

    /// What the project's drawings are lettered by now.
    pub fn lettering(&self) -> Lettering {
        let family = self.house.fonts.text.trim();
        Lettering { styles: self.standard.text_styles.clone(), family: if family == SUITE_FONT { String::new() } else { family.to_string() } }
    }

    /// The typeface of the house style for running text, as a text on a drawing has it.
    pub fn house_face(&self) -> Face {
        Face::of(&self.lettering().family)
    }

    /// Gives the texts and the labels of the drawings what changed in their lettering since it was
    /// `was`; one that was given another height or typeface by hand keeps that. Whether anything
    /// changed: then the plans are to be labelled again.
    pub fn follow_lettering(&mut self, was: &Lettering) -> bool {
        let now = self.lettering();
        if now == *was {
            return false;
        }
        let paper = |mm: f64| mm / 1000.0;
        let height = |style: &TextStyle| Some((paper(style.height), paper(now.styles.iter().find(|s| s.key == style.key)?.height)));
        let mut heights: Vec<(f64, f64)> = was.styles.iter().filter(|s| s.key == NOTE_STYLE).filter_map(height).collect();
        // (a text not yet written by the style has the height every document starts with)
        if let Some((_, to)) = heights.first().copied().filter(|(from, to)| from != to) {
            heights.push((crate::document::NOTE_HEIGHT, to));
        }
        heights.extend(was.styles.iter().filter(|s| s.key != NOTE_STYLE).filter_map(height));
        self.document.follow_text_styles(&heights, (was.family != now.family).then_some((was.family.as_str(), now.family.as_str())))
    }

    /// The project's house style with the standards the project follows it by, to go elsewhere.
    pub fn whole_house(&self) -> HouseStyle {
        self.house.carrying(&self.standard, &self.library)
    }

    /// Whether the project is as `style`, one of [`App::offered_styles`], has it. The hatch
    /// standard is not looked at where the style leaves it to the project.
    pub fn as_house(&self, style: &HouseStyle) -> bool {
        let (style, carried) = style.clone().apart();
        let same = match style.hatch_standard {
            Some(_) => style == self.house,
            None => style == HouseStyle { hatch_standard: None, ..self.house.clone() },
        };
        same && carried.held(&self.standard, &self.library)
    }

    /// The house styles to choose from: the suite's, each as it is kept on this machine when it
    /// is, the others kept, the one chosen for every OpenAEC tool, and the project's own when it is none of those. One that carries no
    /// drawing standard has the suite's.
    pub fn offered_styles(&self) -> Vec<HouseStyle> {
        let mut styles = HouseStyle::offered();
        for kept in &self.house_styles {
            match styles.iter_mut().find(|s| s.key == kept.key) {
                Some(style) => *style = kept.clone(),
                None => styles.push(kept.clone()),
            }
        }
        if let Some((_, shared)) = self.shared_house.style.as_ref().filter(|(_, shared)| !styles.iter().any(|s| s.key == shared.key)) {
            styles.push(shared.clone());
        }
        if !styles.iter().any(|s| s.key == self.house.key) {
            styles.push(HouseStyle { frame: None, ..self.whole_house() });
        }
        for style in &mut styles {
            style.carried.get_or_insert_default().drawing.get_or_insert_with(Standard::netherlands);
        }
        styles
    }
}
