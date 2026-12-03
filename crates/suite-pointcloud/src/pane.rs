//! The right pane of the Pointcloud product: the cards one under the other.

use crate::app::Message;
use crate::{BuildingsExt, IndexExt, OrthoExt, PointsExt, RegisterExt, StationsExt};
use iced::widget::{column, rule};
use iced::{Element, Length};
use openaec_ui::design::Look;
use openaec_ui::Language;

#[easy_ext::ext(PaneExt)]
pub impl crate::app::App {
    /// What the pane shows of an open cloud, above the properties: editing the points, the
    /// scanner stations and their photos.
    fn cloud_pane(&self, look: Look, l: Language) -> Element<'_, Message> {
        column![self.points_card(look, l), rule::horizontal(1), self.stations_card(look, l), rule::horizontal(1), self.index_card(look, l), rule::horizontal(1), self.pictures_card(look, l), rule::horizontal(1), self.register_card(look, l), rule::horizontal(1), self.buildings_card(look, l)].spacing(10).width(Length::Fill).into()
    }
}
