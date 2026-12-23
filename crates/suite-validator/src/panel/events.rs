use super::*;

/// The most groups of a test, and clashes of a group, a page of the list of clashes has.
pub(crate) const CLASH_PAGE: usize = 40;

pub(crate) fn go(event: Event) -> Message {
    Message::Collab(event)
}

pub use crate::app::kinds::validator::events::Exchange;

pub use crate::app::kinds::validator::events::Overview;

/// The name most of `names` are (the first of those most named); empty without names.
pub(crate) fn most<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let mut count: Vec<(&str, usize)> = Vec::new();
    for name in names.filter(|n| !n.is_empty()) {
        match count.iter_mut().find(|(n, _)| *n == name) {
            Some(c) => c.1 += 1,
            None => count.push((name, 1)),
        }
    }
    count.iter().rev().max_by_key(|(_, c)| *c).map(|(n, _)| n.to_string()).unwrap_or_default()
}

pub use crate::app::kinds::validator::events::File;

pub use crate::app::kinds::validator::events::Report;

pub use crate::app::kinds::validator::events::ShotBack;

pub use crate::app::kinds::validator::events::Shot;

pub use crate::app::kinds::validator::events::ReportJob;

pub use crate::app::kinds::validator::events::Event;

/// Asks for a file to open (or, with `save`, where to save one) in a dialog that belongs to the
/// window, so it opens in front of it, and then the message `then` makes of the answer.
pub(crate) fn ask_file(
    make: impl Fn() -> rfd::AsyncFileDialog + Send + Sync + Clone + 'static,
    save: bool,
    then: impl Fn(Option<PathBuf>) -> Message + Send + Sync + Clone + 'static,
) -> Task<Message> {
    let alone = make.clone();
    iced::window::latest()
        .then(move |id| match id {
            Some(id) => {
                let make = make.clone();
                iced::window::run(id, move |window| make().set_parent(window))
            }
            None => Task::done(alone()),
        })
        .then(move |dialog| {
            let then = then.clone();
            Task::perform(
                async move {
                    let file = if save { dialog.save_file().await } else { dialog.pick_file().await };
                    file.map(|f| f.path().to_path_buf())
                },
                then,
            )
        })
}
