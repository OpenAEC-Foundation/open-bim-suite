//! Online libraries in the Library product: library files that are not compiled in, kept in a
//! place with an index (`bim_library::remote`), listed from the index and fetched when asked.
//!
//! The place the suite starts with is the Open BIM Library on GitHub. The page shows the
//! libraries of its index as tiles once the index is fetched; the right pane shows the picked
//! one (what it holds, how many types at each level of development, where it comes from) with
//! a button that fetches it and adds to the project's library what the project lacks.
//!
//! Nothing is fetched until it is asked for, and only from the place set.

use crate::app::{App, Message, FONT_BOLD};
use crate::theme::Palette;
use bim_library::lod::Lod;
use bim_library::remote::{Entry, Index};
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::action::button;
use iced::widget::{column, container, row, text, Column, Space};
use iced::{Center, Element, Fill, Task};
use openaec_ui::Language;

pub use crate::app::kinds::library::online::PLACE;

pub use crate::app::kinds::library::online::OnlineMessage;

pub use crate::app::kinds::library::online::OnlineView;

/// The address of `file` of the place: the place's folder and the file's path in it.
pub fn address(place: &str, file: &str) -> String {
    format!("{}/{file}", place.trim_end_matches('/'))
}

/// Fetches the text at `address` (https only), at most 32 MB.
#[cfg(not(target_arch = "wasm32"))]
pub fn fetch(address: &str) -> Result<String, String> {
    use std::io::Read;
    if !address.starts_with("https://") {
        return Err("only https addresses are fetched".into());
    }
    let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(30)).user_agent(&format!("OpenBIMSuite/{}", suite_app::version::app())).build();
    let answer = agent.get(address).call().map_err(|e| match e {
        ureq::Error::Status(404, _) => "the place has no such file".to_string(),
        other => other.to_string(),
    })?;
    let mut text = String::new();
    answer.into_reader().take(32 * 1024 * 1024).read_to_string(&mut text).map_err(|e| e.to_string())?;
    Ok(text)
}

#[cfg(target_arch = "wasm32")]
pub fn fetch(_: &str) -> Result<String, String> {
    Err("not in the browser".into())
}

/// Fetches `address` on a worker thread and says `done` of what came back.
fn fetch_task(address: String, done: impl FnOnce(Result<String, String>) -> OnlineMessage + Send + 'static) -> Task<Message> {
    Task::perform(
        async move {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let _ = tx.send(fetch(&address));
            });
            rx.await.unwrap_or_else(|_| Err("nothing came back".into()))
        },
        move |result| Message::Online(done(result)),
    )
}

/// What a library of the index holds, in a line: "materials 37 · build-ups 79 · objects 146".
pub fn holds(entry: &Entry, l: Language) -> String {
    let c = &entry.counts;
    [
        (l.text("materialen", "materials"), c.materials),
        (l.text("opbouwen", "build-ups"), c.buildups),
        (l.text("staaftypen", "linear types"), c.linear_types),
        (l.text("systemen", "systems"), c.system_types),
        (l.text("objecten", "objects"), c.object_types),
        (l.text("tekeningsets", "drawing sets"), c.drawing_sets),
        (l.text("tekeningtemplates", "drawing templates"), c.view_templates),
    ]
    .into_iter()
    .filter(|(_, count)| *count > 0)
    .map(|(what, count)| format!("{what} {count}"))
    .collect::<Vec<_>>()
    .join(" · ")
}

/// The levels of development of a library of the index, in a line: "LOD 200: 17 · LOD 300: 129".
pub fn levels(entry: &Entry) -> String {
    Lod::ALL.iter().zip(entry.lod).filter(|(_, count)| *count > 0).map(|(lod, count)| format!("{}: {count}", lod.name())).collect::<Vec<_>>().join(" · ")
}

#[easy_ext::ext(OnlineExt)]
pub impl App {
    fn online_update(&mut self, message: OnlineMessage) -> Task<Message> {
        match message {
            OnlineMessage::Refresh => {
                self.online.busy = true;
                self.online.failed = None;
                return fetch_task(address(&self.online.place, "index.json"), OnlineMessage::Index);
            }
            OnlineMessage::Index(result) => {
                self.online.busy = false;
                match result.and_then(|text| Index::parse(&text).map_err(|e| e.to_string())) {
                    Ok(index) => {
                        self.online.picked = self.online.picked.take().filter(|key| index.entry(key).is_some());
                        self.online.index = Some(index);
                    }
                    Err(why) => self.online.failed = Some(why),
                }
            }
            OnlineMessage::Pick(key) => self.online.picked = Some(key),
            OnlineMessage::Take(key) => {
                if let Some(file) = self.online.index.as_ref().and_then(|index| index.entry(&key)).map(|entry| entry.file.clone()) {
                    self.online.busy = true;
                    self.online.failed = None;
                    return fetch_task(address(&self.online.place, &file), move |result| OnlineMessage::Library(key, result));
                }
            }
            OnlineMessage::Library(key, result) => {
                self.online.busy = false;
                match result.and_then(|text| bim_library::remote::library(&text).map_err(|e| e.to_string())) {
                    Ok(library) => {
                        let added = self.library.merge(&library);
                        self.online.added = Some((key, added));
                        if self.modeller.shown.is_some() {
                            self.show_modelled();
                        }
                    }
                    Err(why) => self.online.failed = Some(why),
                }
            }
        }
        Task::none()
    }

    /// The libraries of the place's index as tiles, and a tile that fetches the index.
    fn online_tiles(&self, p: Palette, l: Language) -> Vec<Element<'_, Message>> {
        let lang = crate::explorer_tab::lang(l);
        let mut tiles: Vec<Element<'_, Message>> = self
            .online
            .index
            .iter()
            .flat_map(|index| &index.libraries)
            .map(|entry| {
                let look = container(text(entry.counts.total().to_string()).size(26).color(p.text)).width(Fill).align_x(Center);
                let on = self.online.picked.as_deref() == Some(entry.key.as_str());
                crate::tile(p, look.into(), entry.names.get(lang).to_string(), levels(entry), on, Some(Message::Online(OnlineMessage::Pick(entry.key.clone()))))
            })
            .collect();
        let fetch = if self.online.index.is_some() { l.text("Index verversen", "Refresh the index") } else { l.text("Index ophalen", "Fetch the index") };
        tiles.push(crate::tile_more(p, fetch, Message::Online(OnlineMessage::Refresh)));
        tiles
    }

    /// The right pane for the online libraries: the place, what was last said, and the picked
    /// library with the button that adds it to the project.
    fn online_pane(&self, p: Palette, l: Language) -> Element<'_, Message> {
        let lang = crate::explorer_tab::lang(l);
        let view = &self.online;
        let line = |content: String| text(content).size(11).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph);
        let mut pane: Column<'_, Message> = column![
            text(view.index.as_ref().map_or(l.text("Online bibliotheken", "Online libraries").to_string(), |index| index.name.clone())).size(14).font(FONT_BOLD).color(p.text).wrapping(Wrapping::Word),
            line(view.place.clone()),
        ]
        .spacing(4);
        if view.index.is_none() && !view.busy {
            pane = pane.push(line(l.text("Er wordt niets opgehaald tot je erom vraagt. Klik \"Index ophalen\" om te zien welke bibliotheken er zijn.", "Nothing is fetched until you ask. Click \"Fetch the index\" to see which libraries there are.").to_string()));
        }
        if view.busy {
            pane = pane.push(line(l.text("Bezig met ophalen...", "Fetching...").to_string()));
        }
        if let Some(why) = &view.failed {
            pane = pane.push(text(format!("{} ({why})", l.text("Niet opgehaald.", "Not fetched."))).size(11).color(p.accent).wrapping(Wrapping::Word));
        }
        if let Some((key, added)) = &view.added {
            let name = view.index.as_ref().and_then(|index| index.entry(key)).map_or(key.as_str(), |entry| entry.names.get(lang));
            pane = pane.push(line(format!("{name}: {} {added}", l.text("toegevoegd aan het project:", "added to the project:"))));
        }
        if let Some(entry) = view.picked.as_deref().and_then(|key| view.index.as_ref()?.entry(key)) {
            let take = button(text(l.text("Aan het project toevoegen", "Add to the project")).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s));
            let take = if view.busy { take } else { take.on_press(Message::Online(OnlineMessage::Take(entry.key.clone()))) };
            pane = pane
                .push(text(entry.names.get(lang).to_string()).size(13).font(FONT_BOLD).color(p.text).wrapping(Wrapping::Word))
                .push(line(entry.about.clone()))
                .push(line(holds(entry, l)))
                .push(line(levels(entry)))
                .push(line(entry.source.clone()))
                .push(row![take, Space::new().width(Fill)]);
        }
        container(pane).padding(8).into()
    }
}
