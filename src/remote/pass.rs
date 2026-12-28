//! The way in for a plug-in the user switched on (`shell/plugins.rs`): the control port, with a
//! token of its own that holds as long as its process runs. It names commands as the API does
//! (`element.find`), and the user's choice about AI assistants says nothing of it: this one they
//! switched on themselves.

use super::{commands, hold_to_work_folder, new_token, Answer, RemoteCall};
use iced::futures::channel::mpsc::UnboundedSender;
use serde_json::Value;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Mutex, PoisonError};

/// The control port, once it is bound; 0 before.
static PORT: AtomicU16 = AtomicU16::new(0);
static PASSES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A token that lets commands in until it is dropped.
#[derive(Debug)]
pub(crate) struct Pass(String);

impl Pass {
    pub fn new() -> Self {
        let token = format!("{}{}", new_token(), new_token());
        PASSES.lock().unwrap_or_else(PoisonError::into_inner).push(token.clone());
        Self(token)
    }

    pub fn token(&self) -> &str {
        &self.0
    }
}

impl Drop for Pass {
    fn drop(&mut self) {
        PASSES.lock().unwrap_or_else(PoisonError::into_inner).retain(|t| *t != self.0);
    }
}

pub(super) fn listens(port: u16) {
    PORT.store(port, Ordering::Release);
}

/// The control port of this window; none when it takes no commands.
pub(crate) fn port() -> Option<u16> {
    Some(PORT.load(Ordering::Acquire)).filter(|p| *p != 0)
}

pub(super) fn lets_in(token: &str) -> bool {
    PASSES.lock().unwrap_or_else(PoisonError::into_inner).iter().any(|t| t == token)
}

/// Carries out `{"command": "element.find", "params": {...}}`.
pub(super) fn carry(request: &Value, tx: &UnboundedSender<RemoteCall>) -> Answer {
    let command = request["command"].as_str().ok_or("a request names a command: {\"token\", \"command\", \"params\"}")?;
    commands::carry(command, &request["params"], &hold_to_work_folder, &mut |plain, args| {
        let (call, answer) = RemoteCall::new(plain, args.clone());
        tx.unbounded_send(call).map_err(|_| "the app is closing".to_string())?;
        answer.recv().map_err(|_| "the app dropped the command".to_string())?
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::serve_client;
    use iced::futures::StreamExt;
    use serde_json::json;
    use std::io::{BufRead, BufReader, Write};
    use std::net::{Ipv4Addr, TcpListener, TcpStream};

    #[test]
    fn plugins_come_in_with_a_token_of_their_own_as_long_as_they_run() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, mut rx) = iced::futures::channel::mpsc::unbounded::<RemoteCall>();
        // the app: it says which command came
        std::thread::spawn(move || {
            while let Some(call) = iced::futures::executor::block_on(rx.next()) {
                call.answer(Ok(json!({ "ran": call.cmd, "args": call.args })));
            }
        });
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let tx = tx.clone();
                std::thread::spawn(move || serve_client(stream.try_clone().unwrap(), stream, &tx, "the token of the app"));
            }
        });
        let ask = |line: Value| -> Value {
            let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
            writeln!(stream, "{line}").unwrap();
            let mut answer = String::new();
            BufReader::new(stream).read_line(&mut answer).unwrap();
            serde_json::from_str(&answer).unwrap()
        };
        let pass = Pass::new();
        let token = pass.token().to_string();
        let find = json!({ "token": token, "command": "element.find", "params": { "text": "wall" } });
        let answer = ask(find.clone());
        assert_eq!((&answer["ok"], &answer["result"]["ran"], &answer["result"]["args"]["text"]), (&json!(true), &json!("find_elements"), &json!("wall")), "{answer}");
        assert!(ask(json!({ "token": token, "command": "no.such" }))["error"].as_str().unwrap().contains("no.such"));
        assert!(ask(json!({ "token": token }))["error"].as_str().unwrap().contains("command"));
        assert_eq!(ask(json!({ "token": "guess", "command": "element.find" }))["error"], "wrong token");
        // its process ended, and the token with it
        drop(pass);
        assert_eq!(ask(find)["error"], "wrong token");
        assert_ne!(Pass::new().token(), token);
    }
}
