//! Resolve one file picker in the messages emitted by a real widget click.
use super::{Message, Msg};
use std::path::Path;

pub(super) fn choose(
    messages: &mut [Msg],
    value: &serde_json::Value,
    overwrite: bool,
) -> Result<Option<crate::export::IfcSchema>, String> {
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
        if path.symlink_metadata().is_ok() && (!overwrite || !path.is_file() || path.is_symlink()) {
            return Err(
                "target exists; choose a different path or pass overwrite: true for a regular file"
                    .to_owned(),
            );
        }
        Ok(Some(path.clone()))
    };
    let folder = || {
        if path.is_dir() {
            Ok(())
        } else {
            Err("choose a folder".to_string())
        }
    };
    let schema = match action {
        Message::SaveDialog | Message::Save => Some(crate::export::IfcSchema::Ifc4),
        Message::SaveIfcDialog(schema) => Some(*schema),
        _ => None,
    };
    *action = match action {
        #[cfg(not(target_arch = "wasm32"))]
        Message::ExportBooklet => Message::ExportBookletTo(save(&["pdf"])?.unwrap(), overwrite),
        #[cfg(not(target_arch = "wasm32"))]
        Message::StairDialog(crate::app::modeller::stair_studio::Action::Export, _) => {
            if !path.to_string_lossy().to_ascii_lowercase().ends_with(".oss.json") {
                return Err("choose a .oss.json file".into());
            }
            Message::ExportStairTo(save(&["json"])?.unwrap(), overwrite)
        }
        Message::Docs(crate::app::DocsMessage::Choose) => {
            folder()?;
            Message::Docs(crate::app::DocsMessage::Chosen(Some(path)))
        }
        #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
        Message::Pointcloud(crate::app::pointcloud::Event::Export(kind)) => {
            use crate::app::pointcloud::{Event, Export};
            let target = save(match kind {
                Export::Points | Export::Photos => &["laz", "las", "e57", "ply", "xyz", "pts", "csv"],
                Export::Mesh => &["obj", "ply", "stl", "dxf", "dwg", "ifc"],
                Export::Ortho => &["png"],
                Export::Texture => &["obj"],
                Export::Faces => &["json"],
                Export::Drawing => &["dxf", "dwg"],
            })?;
            Message::Pointcloud(Event::ExportTo(*kind, target))
        }
        Message::OpenFolderDialog => {
            folder()?;
            Message::Picked(Some(crate::loaders::Source::File(path)))
        }
        Message::ReplaceModelDialog => {
            open()?;
            Message::ReplacePicked(Some(crate::loaders::Source::File(path)))
        }
        Message::SaveProjectDialog => {
            if !path
                .to_string_lossy()
                .to_ascii_lowercase()
                .ends_with(crate::app::project_file::SUFFIX)
            {
                return Err("choose a .project.ifcx file".into());
            }
            Message::SaveProjectPicked(save(&["ifcx"])?)
        }
        Message::SaveDialog | Message::Save | Message::SaveIfcDialog(_) => {
            if matches!(action, Message::SaveIfcDialog(_)) {
                check(&["ifc"])?;
            }
            Message::SavePicked(save(&["ifcx", "ifc"])?)
        }
        Message::RenderDialog => Message::RenderPicked(save(&["png"])?),
        Message::Crew(crate::app::common::crew::CrewMessage::FilmDialog) => Message::Crew(crate::app::common::crew::CrewMessage::FilmPicked(save(&["mp4"])?)),
        Message::BuildFilmDialog => Message::BuildFilmPicked(save(&["mp4", "usda"])?),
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
            use crate::app::collab::{ClassEvent as C, Event as E, File, Report};
            Message::Collab(match event {
                E::ShareFolder => {
                    folder()?;
                    E::ShareFolderIs(Some(path))
                }
                E::HouseLogo => {
                    open()?;
                    check(&["svg", "png", "jpg", "jpeg"])?;
                    E::HouseLogoIs(Some(path))
                }
                E::Classes(C::Import) => {
                    open()?;
                    check(&["json"])?;
                    E::Classes(C::Imported(Some(path)))
                }
                E::Classes(C::Export) => E::Classes(C::Exported(save(&["json"])?)),
                E::Open(kind) => {
                    open()?;
                    check(match kind {
                        File::Ids => &["ids"],
                        File::Rules => &["json"],
                        File::Bcf => &["bcfzip", "bcf", "ifcx"],
                    })?;
                    E::Opened(*kind, Some(path))
                }
                E::Optimize => {
                    if path.symlink_metadata().is_ok() {
                        return Err("choose a new IFC destination".into());
                    }
                    E::OptimizeTo(save(&["ifc", "ifczip"])?)
                }
                E::Export(kind) => E::ExportTo(*kind, save(&[kind.destination().1])?),
                E::ExportIssues => E::ExportTo(Report::IssuesHtml, save(&["html"])?),
                E::SaveRules => E::SaveRulesTo(save(&["json"])?),
                E::SaveIssues => E::SaveIssuesTo(save(&["bcfzip", "bcf", "ifcx"])?),
                E::Send => E::SendTo(save(&["bcfzip", "bcf", "ifcx"])?),
                _ => return Err("not a file button".into()),
            })
        }
        _ => return Err("not a supported file button".into()),
    };
    Ok(schema)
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
