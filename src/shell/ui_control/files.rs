//! Resolve one file picker in the messages emitted by a real widget click.
use super::{Message, Msg};
use std::path::Path;

pub(super) fn choose(
    messages: &mut [Msg],
    value: &serde_json::Value,
    overwrite: bool,
) -> Result<(), String> {
    let path =
        crate::managed::confine(Path::new(value.as_str().ok_or("file_path must be a path")?))?;
    let [msg] = messages else {
        return Err("select one file button".into());
    };
    let mut target = msg;
    while let Msg::RibbonRun(inner) = target {
        target = inner;
    }
    let Msg::App(action) = target else {
        return Err("not a file button".into());
    };
    let open = || {
        if path.is_file() {
            Ok(())
        } else {
            Err(format!("file not found: {}", path.display()))
        }
    };
    *action = match action {
        Message::OpenDialog | Message::AddDialog => {
            open()?;
            let src = Some(crate::loaders::Source::File(path));
            if matches!(action, Message::OpenDialog) {
                Message::Picked(src)
            } else {
                Message::AddPicked(src)
            }
        }
        #[cfg(feature = "validator")]
        Message::Collab(event) => {
            use crate::app::collab::{Event as E, File, Report};
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let check = |allowed: &[&str]| {
                if allowed.contains(&ext.as_str()) {
                    Ok(())
                } else {
                    Err(format!("expected {}", allowed.join(" or ")))
                }
            };
            let save = |allowed: &[&str]| {
                check(allowed)?;
                if path.symlink_metadata().is_ok()
                    && (!overwrite || !path.is_file() || path.is_symlink())
                {
                    return Err("target exists; choose a different path or pass overwrite: true for a regular file".to_owned());
                }
                Ok(Some(path.clone()))
            };
            Message::Collab(match event {
                E::Open(kind) => {
                    open()?;
                    check(match kind {
                        File::Ids => &["ids"],
                        File::Rules => &["json"],
                        File::Bcf => &["bcfzip", "bcf"],
                    })?;
                    E::Opened(*kind, Some(path))
                }
                E::Export(kind) => E::ExportTo(*kind, save(&[kind.destination().1])?),
                E::ExportIssues => E::ExportTo(Report::IssuesHtml, save(&["html"])?),
                E::SaveRules => E::SaveRulesTo(save(&["json"])?),
                E::SaveIssues => E::SaveIssuesTo(save(&["bcfzip", "bcf"])?),
                E::Send => E::SendTo(save(&["bcfzip", "bcf"])?),
                _ => return Err("not a file button".into()),
            })
        }
        _ => return Err("not a supported file button".into()),
    };
    Ok(())
}

#[cfg(all(test, feature = "validator"))]
mod tests {
    use super::*;
    use crate::app::collab::{Event, File, Report};
    use serde_json::json;

    #[test]
    fn file_choice_matches_the_clicked_widget_and_its_format() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/ids/NL_BIM_Basis_ILS_v2.ids");
        let mut input = [Msg::App(Message::Collab(Event::Open(File::Ids)))];
        choose(&mut input, &json!(path), false).unwrap();
        assert!(
            matches!(&input[0], Msg::App(Message::Collab(Event::Opened(File::Ids, Some(p)))) if p == &path)
        );
        let mut output = [Msg::App(Message::Collab(Event::Export(Report::Pdf)))];
        assert!(choose(&mut output, &json!(path), true).is_err());
        let mut existing = [Msg::App(Message::Collab(Event::Export(Report::OwnIds)))];
        assert!(choose(&mut existing, &json!(path), false).is_err());
        let mut other = [Msg::App(Message::Collab(Event::Check))];
        assert!(choose(&mut other, &json!(path), false).is_err());
    }
}
