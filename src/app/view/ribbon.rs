use super::*;
use openaec_ui::design::a11y::action::button;
use super::column;

#[easy_ext::ext(RibbonExt)]
pub impl App {
    // ---- ribbon ---------------------------------------------------------------------------

    fn ribbon(&self, p: Palette) -> Element<'_, Message> {
        let tab = |label: &'static str, t: RibbonTab| {
            let active = self.tab == t;
            button(text(label).size(p.look.text.body).font(if active { FONT_BOLD } else { FONT }))
                .padding([4, 14])
                .style(move |_, s| p.ribbon_button(active, s))
                .on_press(Message::Tab(t))
        };
        let file_tab = button(text("Open").size(p.look.text.body).font(FONT_BOLD))
            .padding([4, 14])
            .style(move |_, s| p.primary_button(s))
            .on_press(Message::OpenDialog);
        let tabs = row![
            file_tab,
            tab("Home", RibbonTab::Home),
            tab("View", RibbonTab::View),
            Space::new().width(Fill),
            text("Open BIM Suite").size(p.look.text.body).font(FONT_BOLD).color(p.accent),
            text(" · iced").size(p.look.text.body).color(p.text_muted),
        ]
        .spacing(4)
        .align_y(Center)
        .padding([4, 8]);

        let content: Element<'_, Message> = match self.tab {
            RibbonTab::Home => row![
                group(
                    p,
                    "File",
                    row![
                        big_button(p, icons::OPEN, "Import", Message::OpenDialog, false),
                        big_button(p, icons::SAVE_AS, "Save as", Message::SaveDialog, false),
                    ]
                    .spacing(2)
                    .into()
                ),
                separator(p),
                group(
                    p,
                    "Render mode",
                    row![
                        big_button(p, icons::SOLID, "Solid", Message::Mode(RenderMode::Solid), self.mode == RenderMode::Solid),
                        big_button(
                            p,
                            icons::WIREFRAME,
                            "Wireframe",
                            Message::Mode(RenderMode::Wireframe),
                            self.mode == RenderMode::Wireframe
                        ),
                        big_button(
                            p,
                            icons::EDGES,
                            "Edges",
                            Message::Mode(RenderMode::SolidEdges),
                            self.mode == RenderMode::SolidEdges
                        ),
                    ]
                    .spacing(2)
                    .into()
                ),
                separator(p),
                group(
                    p,
                    "Display",
                    row![
                        big_button(p, icons::GRID, "Grid", Message::ToggleGrid, self.grid),
                        big_button(p, icons::UP_AXIS, "Flip up", Message::ToggleFlipUp, self.flip_up),
                    ]
                    .spacing(2)
                    .into()
                ),
                separator(p),
                group(
                    p,
                    "Theme",
                    row(ThemeKind::ALL.map(|t| {
                        let active = self.theme == t;
                        let swatch = container(Space::new().width(14).height(14))
                            .style(move |_| Palette::swatch(t.palette().viewport));
                        button(column![swatch, text(t.label()).size(p.look.text.label)].spacing(4).align_x(Center))
                            .padding([6, 6])
                            .width(64)
                            .style(move |_, s| p.ribbon_button(active, s))
                            .on_press(Message::Theme(t))
                            .into()
                    }))
                    .spacing(2)
                    .into()
                ),
            ]
            .into(),
            RibbonTab::View => row![
                group(
                    p,
                    "Camera",
                    row![
                        big_button(p, icons::FIT, "Fit", Message::Fit, false),
                        big_button(p, icons::VIEW_ISO, "Iso", Message::Preset(ViewPreset::Iso), false),
                        big_button(p, icons::VIEW_TOP, "Top", Message::Preset(ViewPreset::Top), false),
                        big_button(p, icons::VIEW_FRONT, "Front", Message::Preset(ViewPreset::Front), false),
                        big_button(p, icons::VIEW_RIGHT, "Right", Message::Preset(ViewPreset::Right), false),
                    ]
                    .spacing(2)
                    .into()
                ),
                separator(p),
                group(
                    p,
                    "Projection",
                    row![
                        big_button(p, icons::PERSPECTIVE, "Perspective", Message::Ortho(false), !self.camera.ortho),
                        big_button(p, icons::ORTHO, "Orthographic", Message::Ortho(true), self.camera.ortho),
                    ]
                    .spacing(2)
                    .into()
                ),
                separator(p),
                group(p, "Explode", row![big_button(p, icons::EXPLODE, "Explode", Message::ToggleExplode, self.explode_on)].into()),
                separator(p),
                group(
                    p,
                    "Panels",
                    row![
                        big_button(p, icons::LAYERS, "Layers", Message::ToggleLayersPanel, self.show_layers),
                        big_button(p, icons::INFO, "Properties", Message::TogglePropertiesPanel, self.show_properties),
                    ]
                    .spacing(2)
                    .into()
                ),
            ]
            .into(),
        };

        column![
            container(tabs).width(Fill).style(move |_| p.title_bar()),
            container(content).width(Fill).height(84).padding([4, 6]).style(move |_| p.ribbon()),
        ]
        .into()
    }
}
