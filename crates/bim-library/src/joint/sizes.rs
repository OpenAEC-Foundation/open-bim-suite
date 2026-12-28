//! The sizes of a connector as they are shown and picked.

use super::{Form, Joint, Param, Unit};
use crate::bolt::{Grade, Size};
use crate::{millimetres, Lang};

impl Joint {
    /// Whether a size says nothing while another is off: the depth of a haunch that is not there.
    pub fn idle(&self, p: Param) -> bool {
        match p {
            Param::HaunchDepth | Param::HaunchBoth => self.get(Param::Haunch) == 0.0,
            // a blind bolt has its collar under its head, and only one side to be set from
            Param::Washers | Param::BoltTurn => self.blind(),
            Param::RibHeight => !self.on(Param::Ribs),
            Param::RibLength | Param::RibThickness => !self.on(Param::PlateRibs),
            Param::Hole | Param::BoltGrade => self.get(Param::Bolt) == 0.0,
            // where along the joint: in the middle, or from its start at a pitch
            Param::Pitch => self.count(Param::Number) == 1,
            Param::Seam => self.members != 1,
            Param::Sides => self.members == 1 && self.form == Form::Hammer,
            Param::Anchor => self.form == Form::Hammer && self.count(Param::Sides) > 1 || self.form == Form::Slot && self.members != 1,
            // slots in the ends of the slabs of a floor: what they bear on is not part of it
            Param::Offset | Param::RingBars | Param::Ring | Param::Strip => self.members == 1 && self.form == Form::Slot,
            _ => false,
        }
    }

    /// What there is to pick from for a size instead of typing it: each value as it is shown, with
    /// its Dutch and its English name; nothing for one that is typed. A preloaded set only with a
    /// size it is made in, and the other way round; so for a blind bolt.
    pub fn choices(&self, p: Param) -> Vec<(f64, String, String)> {
        let hv = Grade::Hv.code();
        let made = |j: Joint| !(p == Param::Bolt || p == Param::BoltGrade) || (j.get(Param::BoltGrade) != hv || j.preloadable()) && (!j.blind() || Size::blind_hole(j.get(Param::Bolt)).is_some());
        if p == Param::Bolt && self.bolted() {
            let own = self.shown(p);
            let mut all: Vec<f64> = Size::all().map(|d| (d * 1e4).round() / 10.0).filter(|d| *d >= 10.0 && made(self.with(p, d / 1000.0))).collect();
            if !all.contains(&own) {
                all.push(own);
                all.sort_by(f64::total_cmp);
            }
            return all.into_iter().map(|d| (d, format!("M{d}"), format!("M{d}"))).collect();
        }
        p.choices().iter().enumerate().map(|(k, (nl, en))| (k as f64, nl, en)).filter(|(k, ..)| made(self.with(p, *k))).map(|(k, nl, en)| (k, nl.to_string(), en.to_string())).collect()
    }

    /// A size in words, with what it is counted in.
    pub fn says(&self, p: Param, lang: Lang) -> String {
        let nl = lang == Lang::Nl;
        let pick = |dutch: &str, english: &str| if nl { dutch } else { english }.to_string();
        match p.unit() {
            Unit::Length => format!("{} mm", millimetres(self.get(p), lang)),
            Unit::Degrees => format!("{}°", self.get(p)),
            Unit::Count => self.count(p).to_string(),
            Unit::Switch => if self.on(p) { pick("ja", "yes") } else { pick("nee", "no") },
            Unit::Choice => p.choices().get(self.count(p)).map_or(String::new(), |(dutch, english)| pick(dutch, english)),
        }
    }
}
