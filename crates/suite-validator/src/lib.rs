//! The Validator product: model checking, rules, clash and room checks, work packages and reports.
//!
//! `collab` is what the BIM Validator works with apart from the interface (the clash test on
//! meshes, the rule sets, the BCF service); `panel` is its work on the open project and the
//! panel that shows it.

// the core of the application, under the paths the code of the product has always used
use suite_app::*;

pub mod collab;
pub mod panel;
pub mod classify;
pub use classify::ClassifyExt;
pub(crate) mod clash_words;
pub use clash_words::ClashWordsExt;
pub(crate) mod cloud;
pub use cloud::CloudExt;
pub mod inform;
pub use inform::InformExt;
pub mod reports;
pub use reports::ReportsExt;
pub(crate) mod room_checks;
pub use room_checks::RoomChecksExt;
pub mod rule_views;
pub use rule_views::RuleViewsExt;
pub(crate) mod shape_checks;
pub use shape_checks::ShapeChecksExt;

/// The extension traits of this product, under the path the code has always used them by.
#[allow(unused_imports)]
pub(crate) mod ext {
    pub(crate) mod validator {
        pub(crate) use crate::collab::rules::{ClashRuleExt, ClassificationExt, RuleSetExt, SelectorExt};
        pub(crate) use crate::collab::measure::MeasureExt;
        pub(crate) use crate::panel::OptimizerExt;
        pub(crate) use crate::panel::StateExt;
        pub(crate) use crate::panel::{ClashViewExt, CommandsExt, PackagesExt, PackagesExt2, PackagesExt3, ReportJobsExt, RunExt, ValidatorUpdateExt, ValidatorViewExt, ViewpointsExt};
        pub(crate) use crate::{ClashWordsExt, ClassifyExt, CloudExt, InformExt, ReportsExt, RoomChecksExt, RuleViewsExt, ShapeChecksExt};
    }
}
