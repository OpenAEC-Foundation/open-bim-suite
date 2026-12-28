//! HTTP as far as the platform needs it: requests in with a limit on their size and their time,
//! answers out with what a browser needs to handle them safely.

use serde_json::{json, Value};
use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The largest head of a request (bytes).
const LARGEST_HEAD: u64 = 64 * 1024;
/// The largest request in JSON (bytes).
const LARGEST_JSON: u64 = 1024 * 1024;

/// Why something is not done: the status and a sentence for whoever asked. It never holds a path
/// of this computer.
#[derive(Debug, PartialEq)]
pub struct Refused(pub u16, pub String);

impl Refused {
    pub fn new(status: u16, why: impl Into<String>) -> Self {
        Self(status, why.into())
    }
}

impl From<io::Error> for Refused {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::StorageFull => Self::new(507, "the disk is full"),
            io::ErrorKind::UnexpectedEof | io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Self::new(400, "the file did not come in whole"),
            io::ErrorKind::PermissionDenied => Self::new(500, "the folder of the projects refuses it; the file may be open in another program"),
            _ => {
                eprintln!("the platform: {e}");
                Self::new(500, "the folder of the projects cannot be read or written")
            }
        }
    }
}

#[derive(Default)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub host: String,
    pub origin: Option<String>,
    /// None without a `Content-Length`.
    pub length: Option<u64>,
    pub close: bool,
    /// The sender waits for a word before it sends its file.
    pub waits: bool,
    pub if_match: Option<String>,
    pub if_none_match: Option<String>,
    /// Where a browser says the request comes from, and what for (`Sec-Fetch-*`).
    pub site: String,
    pub destination: String,
    /// Whether the sender shows pages.
    pub html: bool,
    pub bearer: Option<String>,
    /// The name and the word of `Authorization: Basic`, as a web server before this one says who asks.
    pub basic: Option<(String, String)>,
    pub cookies: String,
}

impl Request {
    pub fn cookie(&self, name: &str) -> Option<&str> {
        self.cookies.split(';').filter_map(|c| c.trim().split_once('=')).find(|(n, _)| *n == name).map(|(_, v)| v)
    }

    /// The value of a field in the query of the address.
    pub fn asked(&self, name: &str) -> Option<String> {
        let query = self.path.split_once('?')?.1.split('#').next()?;
        query.split('&').filter_map(|p| p.split_once('=')).find(|(n, _)| *n == name).and_then(|(_, v)| decoded(v))
    }

    /// The whole of a small body.
    pub fn text(&self, body: &mut impl Read) -> Result<Vec<u8>, Refused> {
        let length = self.length.unwrap_or(0);
        if length > LARGEST_JSON {
            return Err(Refused::new(413, "the request is too large"));
        }
        let mut bytes = Vec::new();
        body.read_to_end(&mut bytes)?;
        if bytes.len() as u64 != length {
            return Err(Refused::new(400, "the request did not come in whole"));
        }
        Ok(bytes)
    }

    /// The object in JSON a request holds; an empty one for an empty body.
    pub fn json(&self, body: &mut impl Read) -> Result<Value, Refused> {
        let bytes = self.text(body)?;
        if bytes.iter().all(u8::is_ascii_whitespace) {
            return Ok(json!({}));
        }
        serde_json::from_slice(&bytes).ok().filter(Value::is_object).ok_or(Refused::new(422, "the body is a JSON object"))
    }
}

/// Reads the head of a request: none when the connection ends before one, an error of the kind
/// `InvalidData` for one that is not well formed.
pub fn read_request(read: &mut impl BufRead) -> io::Result<Option<Request>> {
    let mut head = read.take(LARGEST_HEAD);
    let mut line = String::new();
    if head.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    let bad = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why.to_string());
    let mut words = line.split_whitespace();
    let (Some(method), Some(path)) = (words.next(), words.next()) else { return Err(bad("no request")) };
    let mut request = Request { method: method.into(), path: path.into(), ..Request::default() };
    let mut hosts = 0;
    loop {
        let mut line = String::new();
        if head.read_line(&mut line)? == 0 {
            return Err(bad("the request ends in its head"));
        }
        let line = line.trim_end();
        if line.is_empty() {
            return if hosts < 2 { Ok(Some(request)) } else { Err(bad("more than one Host")) };
        }
        // (a line that goes on from the one before, or a name with a space, is read one way here and
        // perhaps another way by a server before this one)
        let Some((name, value)) = line.split_once(':').filter(|(n, _)| !n.is_empty() && !n.contains([' ', '\t'])) else { return Err(bad("no header")) };
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "host" => {
                hosts += 1;
                request.host = value.to_ascii_lowercase();
            }
            "origin" => request.origin = Some(value.to_ascii_lowercase()),
            "content-length" => {
                let digits = !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit());
                let length = value.parse().ok().filter(|_| digits).ok_or_else(|| bad("no length"))?;
                if request.length.replace(length).is_some_and(|before| before != length) {
                    return Err(bad("two lengths"));
                }
            }
            "transfer-encoding" => return Err(bad("a file comes with its length")),
            "connection" => request.close = value.eq_ignore_ascii_case("close"),
            "expect" => request.waits = value.eq_ignore_ascii_case("100-continue"),
            "if-match" => request.if_match = Some(value.into()),
            "if-none-match" => request.if_none_match = Some(value.into()),
            "sec-fetch-site" => request.site = value.to_ascii_lowercase(),
            "sec-fetch-dest" => request.destination = value.to_ascii_lowercase(),
            "accept" => request.html = value.contains("text/html"),
            "authorization" => {
                let (scheme, said) = value.split_once(' ').unwrap_or_default();
                request.bearer = scheme.eq_ignore_ascii_case("bearer").then(|| said.trim().to_string());
                request.basic = Some(said).filter(|_| scheme.eq_ignore_ascii_case("basic")).and_then(name_and_word);
            }
            "cookie" => request.cookies = value.into(),
            _ => {}
        }
    }
}

/// What `Authorization: Basic` holds: `name:word` in base64.
fn name_and_word(said: &str) -> Option<(String, String)> {
    let (mut bytes, mut held, mut bits) = (Vec::new(), 0u32, 0);
    for sign in said.trim().trim_end_matches('=').bytes() {
        let value = match sign {
            b'A'..=b'Z' => sign - b'A',
            b'a'..=b'z' => sign - b'a' + 26,
            b'0'..=b'9' => sign - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        held = (held << 6 | u32::from(value)) & 0xffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((held >> bits) as u8);
        }
    }
    String::from_utf8(bytes).ok()?.split_once(':').map(|(name, word)| (name.to_string(), word.to_string()))
}

/// Whether a list of tags (`"a", "b"`, or `*`) names this one.
pub fn names_tag(list: &str, tag: &str) -> bool {
    list.trim() == "*" || list.split(',').any(|t| t.trim().trim_start_matches("W/") == tag)
}

pub enum Body {
    Text(Vec<u8>),
    File(fs::File, u64),
}

pub struct Reply {
    pub status: u16,
    pub kind: &'static str,
    pub body: Body,
    /// Which state of the file this is (`ETag`).
    pub tag: Option<String>,
    pub more: Vec<(&'static str, String)>,
}

impl Reply {
    pub fn new(status: u16, kind: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Self { status, kind, body: Body::Text(body.into()), tag: None, more: Vec::new() }
    }

    pub fn json(status: u16, value: &Value) -> Self {
        Self::new(status, "application/json", value.to_string())
    }

    /// Done, with nothing to say but the state of the file.
    pub fn done(tag: Option<String>) -> Self {
        Self { tag, ..Self::new(204, "text/plain; charset=utf-8", "") }
    }

    /// The shape every refusal of an OpenAEC service has.
    pub fn refusal(status: u16, why: &str) -> Self {
        let (code, remedy) = match status {
            400 => ("bad_request", "Send a well-formed request, and a file of a kind the project keeps."),
            401 => ("unauthorized", "Sign in, or send the header Authorization: Bearer <key> with your own key."),
            403 => ("forbidden", "Ask an admin of the project for the right to do this."),
            404 => ("not_found", "See docs/api.md for the addresses, and /projects/index.json for the projects."),
            405 => ("method_not_allowed", "See docs/api.md for what each address takes."),
            409 => ("conflict", "Read the project again and do what you want on what is there now."),
            411 => ("length_required", "Send the header Content-Length."),
            412 => ("changed", "Someone saved this file after you read it: read it again, put your change in it and save that."),
            413 => ("too_large", "Send less at once, or put the file in the folder of the project."),
            422 => ("invalid_input", "Correct the input; docs/api.md says what each address takes."),
            501 => ("not_available", "Start the platform from an installed Open BIM Suite."),
            503 => ("busy", "Ask again in a moment."),
            507 => ("disk_full", "Make room on the disk of the projects."),
            _ => ("failed", "Try again; the window of the platform may say more."),
        };
        Self::json(status, &json!({ "error_code": code, "melding": why, "remedie": remedy }))
    }

    pub fn file(path: &Path) -> Self {
        match fs::File::open(path).and_then(|f| Ok((f.metadata()?, f))) {
            Ok((about, file)) if about.is_file() => Self { status: 200, kind: kind_of(path), tag: Some(stamp(&about)), body: Body::File(file, about.len()), more: Vec::new() },
            _ => Self::refusal(404, "not found"),
        }
    }

    /// The same answer, or that nothing changed since the sender read this state of it.
    pub fn unless_known(mut self, request: &Request) -> Self {
        if self.status == 200 && request.if_none_match.as_deref().zip(self.tag.as_deref()).is_some_and(|(known, tag)| names_tag(known, tag)) {
            self.status = 304;
            self.body = Body::Text(Vec::new());
        }
        self
    }

    /// The answer for a file that somebody put in a project: a page or a picture that can hold a
    /// script runs apart from the platform, and cannot do there what its reader may.
    pub fn of_others(mut self) -> Self {
        if self.kind.starts_with("text/html") || self.kind == "image/svg+xml" {
            self.more.push(("Content-Security-Policy", "sandbox allow-scripts allow-popups allow-modals; frame-ancestors 'self'".into()));
        }
        self
    }
}

impl From<Refused> for Reply {
    fn from(Refused(status, why): Refused) -> Self {
        Self::refusal(status, &why)
    }
}

/// Which state of a file this is, by its size and the moment it was written.
pub fn stamp(about: &fs::Metadata) -> String {
    let at = about.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
    format!("\"{:x}-{at:x}\"", about.len())
}

pub fn kind_of(path: &Path) -> &'static str {
    match extension(path).as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "ifcx" | "ifccad" | "geojson" | "samjson" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "pdf" => "application/pdf",
        "bcfzip" | "ifczip" | "zip" => "application/zip",
        "csv" | "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

pub fn extension(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase()
}

/// Sends an answer; `head_only` leaves out the body, as `HEAD` asks.
pub fn send(write: &mut TcpStream, reply: Reply, head_only: bool, stays: bool) -> io::Result<()> {
    let reason = match reply.status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        303 => "See Other",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        411 => "Length Required",
        412 => "Precondition Failed",
        413 => "Content Too Large",
        422 => "Unprocessable Content",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        507 => "Insufficient Storage",
        _ => "Internal Server Error",
    };
    let bare = matches!(reply.status, 204 | 304);
    let length = match &reply.body {
        Body::Text(text) => text.len() as u64,
        Body::File(_, length) => *length,
    };
    let mut head = format!("HTTP/1.1 {} {reason}\r\n", reply.status);
    if !bare {
        head += &format!("Content-Type: {}\r\nContent-Length: {length}\r\n", reply.kind);
    }
    if let Some(tag) = &reply.tag {
        head += &format!("ETag: {tag}\r\n");
    }
    if !reply.more.iter().any(|(name, _)| *name == "Content-Security-Policy") {
        // (no page elsewhere shows the platform in a frame and has the user click in it)
        head += "Content-Security-Policy: frame-ancestors 'self'\r\n";
    }
    for (name, value) in &reply.more {
        head += &format!("{name}: {value}\r\n");
    }
    // (a file is asked again with its tag; anything else, such as a new key, is kept nowhere)
    head += if reply.tag.is_some() { "Cache-Control: no-cache\r\n" } else { "Cache-Control: no-store\r\n" };
    head += "X-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\nReferrer-Policy: same-origin\r\n";
    head += if stays { "Connection: keep-alive\r\n\r\n" } else { "Connection: close\r\n\r\n" };
    write.write_all(head.as_bytes())?;
    match reply.body {
        _ if head_only || bare => {}
        Body::Text(text) => write.write_all(&text)?,
        Body::File(file, length) => {
            // (a file that became shorter meanwhile: the connection ends, so the reader notices)
            if io::copy(&mut file.take(length), write)? < length {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
        }
    }
    write.flush()
}

/// A stream whose reads stop at a moment, not only after a pause: who sends a byte now and then
/// does not keep a connection for ever.
pub struct Timed {
    stream: TcpStream,
    until: Instant,
}

impl Timed {
    pub fn new(stream: TcpStream, time: Duration) -> Self {
        Self { stream, until: Instant::now() + time }
    }

    /// Gives the reads from now on this much time together.
    pub fn allow(&mut self, time: Duration) {
        self.until = Instant::now() + time;
    }
}

impl Read for Timed {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        self.stream.read(buf)
    }
}

/// A place among a number of them, given back when it is dropped.
pub struct Place(Arc<AtomicUsize>);

impl Place {
    /// A place, while fewer than `most` are taken.
    pub fn take(taken: &Arc<AtomicUsize>, most: usize) -> Option<Self> {
        // (taken first: one too many is given back by its drop)
        let before = taken.fetch_add(1, Ordering::AcqRel);
        let place = Self(taken.clone());
        (before < most).then_some(place)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// The names in the path of a request, decoded; none for a path that could leave its folder.
pub fn parts_of(target: &str) -> Option<Vec<String>> {
    let path = target.split(['?', '#']).next()?.strip_prefix('/')?;
    let parts = path.split('/').filter(|p| !p.is_empty()).map(decoded).collect::<Option<Vec<_>>>()?;
    let plain = |p: &String| !p.starts_with('.') && !p.ends_with(['.', ' ']) && !p.contains(['/', '\\', ':', '*', '"', '<', '>', '|', '?']) && !p.contains(char::is_control) && !is_device(p);
    parts.iter().all(plain).then_some(parts)
}

/// Whether Windows takes a name for a device, whatever its extension: `CON`, `nul.pdf`, `COM1.ifc`.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_uppercase();
    let numbered = |of: &str| stem.strip_prefix(of).is_some_and(|n| n.chars().count() == 1 && n.contains(['1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³']));
    ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str()) || numbered("COM") || numbered("LPT")
}

pub fn decoded(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        out.push(if b == b'%' {
            let digit = |b: Option<u8>| (b? as char).to_digit(16);
            (digit(bytes.next())? * 16 + digit(bytes.next())?) as u8
        } else {
            b
        });
    }
    String::from_utf8(out).ok()
}
