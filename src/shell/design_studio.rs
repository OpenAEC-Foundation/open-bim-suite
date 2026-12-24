//! One independent editor process per document and discipline. A private pipe
//! carries the selected design in and the confirmed result back. No HTTP service.
use super::*;
use crate::app::modeller::studio_design;
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Return {
    project: u64,
    editor: &'static str,
    original: Option<bim_core::ElementId>,
    payload: Result<Option<std::sync::Arc<Value>>, String>,
    reply: Option<std::sync::mpsc::Sender<Result<(), String>>>,
}

impl Studio {
    pub(super) fn launch_design_studio(&mut self, editor: &'static str) -> Task<Msg> {
        if self.product() != Product::Modeller
            || !matches!(editor, "stair" | "frame")
            || self.app.refuse_view_only()
        {
            return Task::none();
        }
        // without the linked editor beside the app its own tool does the work
        #[cfg(not(target_arch = "wasm32"))]
        if studio_program(editor).is_err() && studio_design::selection(&self.app, editor).is_none() {
            use crate::app::modeller::ModelTool;
            let tool = if editor == "stair" { ModelTool::Stair } else { self.app.modeller.placement.frame };
            let label = tool.label(self.l());
            return self.update(Msg::App(Message::ModelTool(Some((tool, label)))));
        }
        let project = self.project;
        if self.studio_links.contains(&(project, editor)) {
            self.app.status =
                Status::Loaded("This project already has a linked editor open.".into());
            return Task::none();
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let selection = studio_design::selection(&self.app, editor);
            let original = selection
                .as_ref()
                .and_then(|_| self.app.selected_modelled().first().copied());
            let selection = if editor == "stair" {
                Some(
                    serde_json::json!({"selection":selection, "context":studio_design::stair_context(&self.app,original)}),
                )
            } else {
                selection
            };
            let session = Return {
                project,
                editor,
                original,
                payload: Ok(None),
                reply: None,
            };
            self.studio_links.push((project, editor));
            let (tx, rx) = iced::futures::channel::mpsc::unbounded();
            std::thread::spawn(move || {
                let result = run(&session, selection, &tx);
                let _ = tx.unbounded_send(Return {
                    payload: result.map(|_| None),
                    ..session
                });
            });
            return Task::run(rx, Msg::DesignReturn);
        }
        #[cfg(target_arch = "wasm32")]
        Task::none()
    }

    pub(super) fn return_design(&mut self, event: Return) -> Task<Msg> {
        let Return {
            project,
            editor,
            original,
            payload,
            reply,
        } = event;
        let data = match payload {
            Ok(Some(data)) => data,
            end => {
                self.studio_links.retain(|pair| *pair != (project, editor));
                if let Err(e) = end {
                    self.app.status = Status::Error(e)
                }
                return Task::none();
            }
        };
        let mut task = Task::none();
        let result = (|| -> Result<(), String> {
            if self.product() != Product::Modeller || self.project != project {
                return Err("Switch back to the original Modeller project and try again.".into());
            }
            if !self.app.annotates || self.app.refuse_view_only() || self.app.model.is_none() {
                return Err("Open the editable model first.".into());
            }
            if self.app.modeller.sketch.is_some() || self.app.modeller.edit.is_some() {
                return Err("Finish the current model edit first.".into());
            }
            let update = match data["action"].as_str() {
                Some("update") => {
                    if original.is_none()
                        || self.app.selected_modelled().as_slice() != original.as_slice()
                    {
                        return Err("Reselect the original element or place a new one.".into());
                    }
                    true
                }
                Some("place") => false,
                Some("detail") if editor == "stair" => {
                    let ifc = data["ifc"]
                        .as_str()
                        .filter(|s| s.trim_start().starts_with("ISO-10303-21;"))
                        .ok_or("Invalid stair detail")?;
                    task = self.update(Msg::App(Message::AddPicked(Some(
                        crate::loaders::Source::Bytes {
                            name: "Stair detail.ifc".into(),
                            data: std::sync::Arc::new(ifc.as_bytes().to_vec()),
                        },
                    ))));
                    return Ok(());
                }
                _ => return Err("Unknown editor action".into()),
            };
            let l = self.l();
            studio_design::apply(&mut self.app, editor, &data, update, l)?;
            self.app.status = Status::Loaded(
                if update {
                    "Design updated"
                } else if editor == "frame" {
                    "Pick a wall or a point to place the frame"
                } else {
                    "Pick the foot and then the ascent direction"
                }
                .into(),
            );
            task = self.update(Msg::App(Message::Tick));
            Ok(())
        })();
        if let Err(e) = &result {
            self.app.status = Status::Error(e.clone());
        }
        if let Some(reply) = reply {
            let _ = reply.send(result);
        }
        task
    }
}

/// The program of the linked editor, when it and its files stand beside the app.
#[cfg(not(target_arch = "wasm32"))]
fn studio_program(editor: &str) -> Result<std::path::PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("Missing application folder")?;
    let program = dir.join(format!("open-{editor}-studio.exe"));
    if program.is_file() && dir.join("studios").join(editor).join("index.html").is_file() {
        return Ok(program);
    }
    Err(format!("Missing {editor} Studio files. Install the linked Studio build or use the basic frame or stair."))
}

#[cfg(not(target_arch = "wasm32"))]
fn run(
    session: &Return,
    selection: Option<Value>,
    tx: &iced::futures::channel::mpsc::UnboundedSender<Return>,
) -> Result<(), String> {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        process::{Command, Stdio},
    };
    let editor = session.editor;
    let program = studio_program(editor)?;
    let dir = program.parent().ok_or("Missing application folder")?;
    let mut child = Command::new(&program)
        .arg(format!("--{editor}"))
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let exchange = (|| -> Result<(), String> {
        writeln!(input, "{}", selection.unwrap_or(Value::Null)).map_err(|e| e.to_string())?;
        loop {
            let mut line = String::new();
            if output
                .by_ref()
                .take(64 * 1024 * 1024)
                .read_line(&mut line)
                .map_err(|e| e.to_string())?
                == 0
            {
                break;
            }
            if !line.ends_with(char::from(10)) {
                return Err("Studio design exceeds 64 MB".into());
            }
            let data: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
            if data["action"] == "ready" {
                continue;
            }
            let (reply, rx) = std::sync::mpsc::channel();
            tx.unbounded_send(Return {
                payload: Ok(Some(std::sync::Arc::new(data))),
                reply: Some(reply),
                ..session.clone()
            })
            .map_err(|_| "Closed project")?;
            match rx.recv().map_err(|_| "Closed project")? {
                Ok(()) => {
                    let _ = writeln!(input, "ok");
                    break;
                }
                Err(e) => writeln!(input, "{}", Value::String(e)).map_err(|e| e.to_string())?,
            }
        }
        Ok(())
    })();
    drop(input);
    drop(output);
    let status = child.wait().map_err(|e| e.to_string())?;
    exchange?;
    if !status.success() {
        return Err(format!("The {editor} editor closed with {status}"));
    }
    Ok(())
}
