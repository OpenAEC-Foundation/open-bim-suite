use super::*;

#[easy_ext::ext(StatusExt)]
pub impl App {
    // ---- status bar -----------------------------------------------------------------------

    fn status_bar(&self, p: Palette) -> Element<'_, Message> {
        let (msg, color) = match &self.status {
            Status::Ready => ("Ready".to_string(), p.status_text),
            Status::Loading { file, since, .. } if self.preview_shown().is_some() => {
                (format!("Loading {file}… {:.0} s · a part shows, the rest follows", since.elapsed().as_secs_f32()), p.accent)
            }
            Status::Loading { file, since, .. } => {
                (format!("Loading {file}… {:.0} s", since.elapsed().as_secs_f32()), p.accent)
            }
            Status::Saving { file, since } => (format!("Saving {file}… {:.0} s", since.elapsed().as_secs_f32()), p.accent),
            Status::Loaded(s) => (s.clone(), p.status_text),
            Status::Error(e) => (format!("Error: {e}"), iced::Color::from_rgb8(0xF8, 0x71, 0x71)),
        };
        let item = |label: &'static str, value: String| {
            row![text(format!("{label}:")).size(p.look.text.label).color(Palette::dim(p.status_text)), text(value).size(p.look.text.label)].spacing(4)
        };
        let mut right = row![].spacing(16).align_y(Center);
        if let Some(m) = &self.model {
            right = right
                .push(item("Layers", m.layers.len().to_string()))
                .push(item("Vertices", format_count(m.vertex_count())));
            let (triangles, points) = (m.triangle_count(), m.point_count());
            if triangles > 0 || points == 0 {
                right = right.push(item("Triangles", format_count(triangles)));
            }
            if points > 0 {
                right = right.push(item("Points", format_count(points)));
            }
        }
        right = right.push(item(
            "Mode",
            match self.mode {
                RenderMode::Solid => "Solid",
                RenderMode::Wireframe => "Wireframe",
                RenderMode::SolidEdges => "Edges",
                RenderMode::HiddenLine => "Hidden line",
                RenderMode::Rendered => "Rendered",
            }
            .into(),
        ));
        container(
            row![text(msg).size(p.look.text.label).color(color).width(Fill), right]
                .align_y(Vertical::Center)
                .padding([0, 10]),
        )
        .height(24)
        .align_y(Center)
        .width(Fill)
        .style(move |_| p.status_bar())
        .into()
    }
}
