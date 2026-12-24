//! The BIM platform on this computer: its page (`web/platform`, built) and the projects it shows,
//! served to this computer alone.
//!
//! A project is a folder in the folder of projects, with its files in it. Beside it the project
//! file `<folder>.project.ifcx` says what the page knows of it; a folder without one gets one with
//! the models and documents it holds, and what is put in the folder later is added to it. The page
//! asks for:
//!
//! - `GET /projects/index.json`: the project files (`{"projects": [...]}`)
//! - `GET /projects/<path>`: a file of a project
//! - `PUT /projects/<name>.project.ifcx`: keeps a project file that is there
//! - `PUT /projects/<name>/<file>`: puts a file in the folder of a project
//!
//! and everything else is a file of the page itself.

use serde_json::{json, Value};
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What the viewer opens as a model or a point cloud.
const MODELS: [&str; 9] = ["ifc", "ifcx", "ifczip", "rvt", "skp", "e57", "las", "laz", "ply"];
/// The largest model the page can take in.
const LARGEST_MODEL: u64 = 1_500_000_000;
/// What the page may put in the folder of a project.
const KEPT: [&str; 10] = ["ifcx", "ifccad", "ifc", "pdf", "dxf", "dwg", "html", "geojson", "samjson", "json"];
/// The largest file the page may put there.
const LARGEST_PUT: u64 = 1_500_000_000;
const PROJECT_FILE: &str = ".project.ifcx";

/// The built page beside a program: `platform/` in its folder, or the folder that
/// `OPEN_BIM_PLATFORM_PAGE` names.
pub fn page_beside_program() -> Option<PathBuf> {
    let named = std::env::var_os("OPEN_BIM_PLATFORM_PAGE").filter(|v| !v.is_empty()).map(PathBuf::from);
    let beside = || Some(std::env::current_exe().ok()?.parent()?.join("platform"));
    named.or_else(beside).filter(|page| page.join("index.html").is_file())
}

/// Where the projects are: the folder `OPEN_BIM_PLATFORM_PROJECTS` names, or `Open BIM Platform`
/// in the user's documents.
pub fn projects_folder() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("OPEN_BIM_PLATFORM_PROJECTS").filter(|v| !v.is_empty()) {
        return Some(named.into());
    }
    let home = PathBuf::from(std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?);
    let documents = home.join("Documents");
    Some(if documents.is_dir() { documents } else { home }.join("Open BIM Platform"))
}

/// The port the platform takes when it is free: a browser keeps what a page remembers (the theme,
/// the last project) by its address, so that stays the same.
const USUAL_PORT: u16 = 8771;

/// [`serve_on`] the usual port, or a free one when that is taken.
pub fn serve(page: PathBuf, projects: PathBuf) -> io::Result<String> {
    serve_on(page.clone(), projects.clone(), USUAL_PORT).or_else(|_| serve_on(page, projects, 0))
}

/// Serves `page` with the projects in `projects` on a thread of its own, to this computer alone,
/// and gives the address. `port` 0 takes a free one.
pub fn serve_on(page: PathBuf, projects: PathBuf, port: u16) -> io::Result<String> {
    fs::create_dir_all(&projects)?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    let port = listener.local_addr()?.port();
    let site = std::sync::Arc::new(Site { page, projects, port });
    std::thread::Builder::new().name("platform".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let site = site.clone();
            let _ = std::thread::Builder::new().name("platform request".into()).spawn(move || site.connection(stream));
        }
    })?;
    Ok(format!("http://127.0.0.1:{port}/"))
}

/// How much of a refused file is read and let go, so that its sender hears why (bytes).
const LET_GO: u64 = 256 * 1024 * 1024;

struct Site {
    page: PathBuf,
    projects: PathBuf,
    port: u16,
}

struct Request {
    method: String,
    path: String,
    host: String,
    origin: Option<String>,
    length: u64,
    close: bool,
}

enum Body {
    Text(String),
    File(fs::File, u64),
}

struct Reply {
    status: u16,
    kind: &'static str,
    body: Body,
}

impl Reply {
    fn text(status: u16, text: impl Into<String>) -> Self {
        Self { status, kind: "text/plain; charset=utf-8", body: Body::Text(text.into()) }
    }

    fn file(path: &Path) -> Self {
        match fs::File::open(path).and_then(|f| Ok((f.metadata()?, f))) {
            Ok((about, file)) if about.is_file() => Self { status: 200, kind: kind_of(path), body: Body::File(file, about.len()) },
            _ => Self::text(404, "not found"),
        }
    }
}

impl Site {
    fn connection(&self, stream: TcpStream) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));
        let _ = stream.set_nodelay(true);
        let Ok(mut write) = stream.try_clone() else { return };
        let mut read = BufReader::new(stream);
        while let Ok(Some(request)) = read_request(&mut read) {
            let mut body = (&mut read).take(request.length);
            let reply = self.answer(&request, &mut body);
            // what was not read of a refused file stands before the next request
            let done = body.limit() == 0 && !request.close;
            if send(&mut write, reply, request.method == "HEAD", done).is_err() {
                return;
            }
            if !done {
                // a connection closed with some of the file still unread is broken off, and the
                // answer that says why may be lost with it: the rest is read first, and let go
                let _ = write.shutdown(std::net::Shutdown::Write);
                let _ = write.set_read_timeout(Some(Duration::from_secs(5)));
                let _ = io::copy(&mut body.take(LET_GO), &mut io::sink());
                return;
            }
        }
    }

    fn answer(&self, request: &Request, body: &mut impl Read) -> Reply {
        // a page elsewhere reaches this computer by a name of its own, or says where it comes from
        let own = [format!("127.0.0.1:{}", self.port), format!("localhost:{}", self.port)];
        let foreign = request.origin.as_ref().is_some_and(|o| !own.iter().any(|h| *o == format!("http://{h}")));
        if !own.contains(&request.host) || foreign {
            return Reply::text(403, "only the platform's own page is answered");
        }
        let Some(parts) = parts_of(&request.path) else { return Reply::text(400, "not a path") };
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        match (request.method.as_str(), parts.as_slice()) {
            ("GET" | "HEAD", ["projects", "index.json"]) => self.index(),
            ("GET" | "HEAD", ["projects", path @ ..]) => within(&self.projects, path),
            ("GET" | "HEAD", []) => Reply::file(&self.page.join("index.html")),
            ("GET" | "HEAD", [path @ .., last]) if request.path.split('?').next().is_some_and(|p| p.ends_with('/')) => within(&self.page, &[path, &[last, "index.html"]].concat()),
            ("GET" | "HEAD", path) => within(&self.page, path),
            ("PUT", ["projects", path @ ..]) => match self.keep(path, request.length, body) {
                Ok(()) => Reply::text(204, ""),
                Err((status, why)) => Reply::text(status, why),
            },
            _ => Reply::text(405, "not answered here"),
        }
    }

    /// The project files; without one the page shows its sample.
    fn index(&self) -> Reply {
        match projects_in(&self.projects) {
            Ok(names) if names.is_empty() => Reply::text(404, "no projects yet"),
            Ok(names) => Reply { status: 200, kind: "application/json", body: Body::Text(json!({ "projects": names }).to_string()) },
            Err(e) => Reply::text(500, e.to_string()),
        }
    }

    fn keep(&self, path: &[&str], length: u64, body: &mut impl Read) -> Result<(), (u16, String)> {
        let failed = |e: io::Error| (500, e.to_string());
        if length > LARGEST_PUT {
            return Err((413, "too large".into()));
        }
        let file = match path {
            [name] if name.ends_with(PROJECT_FILE) && self.projects.join(name).is_file() => {
                let mut bytes = Vec::new();
                body.read_to_end(&mut bytes).map_err(failed)?;
                let is_project = serde_json::from_slice::<Value>(&bytes).is_ok_and(|f| f["data"].as_array().is_some_and(|d| d.iter().any(|n| !n["attributes"]["openaec::project"].is_null())));
                if bytes.len() as u64 != length || !is_project {
                    return Err((400, "not a project file".into()));
                }
                return replace(&self.projects.join(name), &mut bytes.as_slice(), length).map_err(failed);
            }
            [project, name] if self.projects.join(format!("{project}{PROJECT_FILE}")).is_file() => {
                if !KEPT.contains(&extension(Path::new(name)).as_str()) {
                    return Err((400, "no kind of file the page keeps".into()));
                }
                self.projects.join(project).join(name)
            }
            _ => return Err((404, "no such project".into())),
        };
        fs::create_dir_all(file.parent().unwrap_or(&self.projects)).map_err(failed)?;
        replace(&file, body, length).map_err(failed)
    }
}

/// Writes a file whole or not at all: what is there stays until the new one is complete.
fn replace(file: &Path, from: &mut impl Read, length: u64) -> io::Result<()> {
    let draft = file.with_file_name(format!(".{}.part", uuid::Uuid::new_v4()));
    let written = fs::File::create(&draft).and_then(|mut to| {
        let n = io::copy(from, &mut to)?;
        to.sync_all()?;
        if n == length { Ok(()) } else { Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the file did not come in whole")) }
    });
    let kept = written.and_then(|()| fs::rename(&draft, file));
    if kept.is_err() {
        let _ = fs::remove_file(&draft);
    }
    kept
}

/// The project files in `folder`, by name. A folder in it without one gets one, and files that
/// came into a folder since are added to its project.
pub fn projects_in(folder: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder)?.flatten() {
        let Ok(name) = entry.file_name().into_string() else { continue };
        if name.starts_with('.') {
            continue;
        }
        if name.ends_with(PROJECT_FILE) && entry.path().is_file() {
            names.push(name);
        } else if entry.path().is_dir() && !name.contains(NO_ADDRESS) {
            let file = folder.join(format!("{name}{PROJECT_FILE}"));
            let made = if file.exists() { with_new_files(&file, &entry.path(), &name)? } else { project_of(&entry.path(), &name)? };
            if let Some(project) = made {
                let text = serde_json::to_vec_pretty(&project)?;
                replace(&file, &mut text.as_slice(), text.len() as u64)?;
                names.push(format!("{name}{PROJECT_FILE}"));
            }
        }
    }
    names.sort();
    names.dedup();
    Ok(names)
}

/// A name with one of these is no address the page can follow.
const NO_ADDRESS: [char; 3] = ['#', '?', '%'];

/// What the folder of a project holds, as the project file names it.
#[derive(Default)]
struct Held {
    linked: Vec<Value>,
    models: Vec<Value>,
    documents: Vec<Value>,
    /// The names of these files: what is not among them came later.
    names: Vec<String>,
}

fn held(folder: &Path, title: &str, wanted: impl Fn(&str) -> bool) -> io::Result<Held> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)?.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    files.sort();
    let mut held = Held::default();
    for file in files {
        let (Some(name), Some(label)) = (file.file_name().and_then(|n| n.to_str()), file.file_stem().and_then(|n| n.to_str())) else { continue };
        if name.contains(NO_ADDRESS) || name.starts_with('.') || !wanted(name) {
            continue;
        }
        let (path, ext, about) = (format!("{title}/{name}"), extension(&file), file.metadata()?);
        if MODELS.contains(&ext.as_str()) && about.len() <= LARGEST_MODEL {
            held.linked.push(json!({ "path": path, "visible": true, "discipline": format!("{} · {:.1} MB", ext.to_uppercase(), about.len() as f64 / 1e6) }));
            held.models.push(json!({ "path": path, "name": label, "versions": [{ "version": "A", "date": about.modified().map(day).unwrap_or_default(), "status": "Draft", "path": path, "note": name }] }));
        } else if ["pdf", "bcfzip"].contains(&ext.as_str()) {
            held.documents.push(json!({ "label": format!("{label} ({ext})"), "path": path }));
        } else {
            continue;
        }
        held.names.push(name.to_string());
    }
    Ok(held)
}

/// The project file of a folder of models and documents, or none when it holds neither.
fn project_of(folder: &Path, title: &str) -> io::Result<Option<Value>> {
    let held = held(folder, title, |_| true)?;
    if held.names.is_empty() {
        return Ok(None);
    }
    let digits = title.len() - title.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (number, rest) = title.split_at(digits);
    let name = if rest.trim().is_empty() { title } else { rest.trim() };
    Ok(Some(json!({
        "header": { "id": "", "ifcxVersion": "ifcx_alpha", "dataVersion": "1.0.0", "author": "Open BIM Platform", "timestamp": format!("{}T00:00:00.000Z", day(std::time::SystemTime::now())) },
        "imports": [],
        "schemas": {},
        "data": [{ "path": uuid::Uuid::new_v4().to_string(), "attributes": {
            "openaec::project": { "version": 1, "models": held.linked },
            "openaec::platform": { "version": 1, "number": number, "name": name, "models": held.models, "documents": held.documents, "folder": held.names },
        } }],
    })))
}

/// The project in `file` with what was put in its folder since, or none when nothing was. A
/// project file made elsewhere does not say what its folder held, and stays as it is; so does one
/// that cannot be read. What someone took out of the project does not come back.
fn with_new_files(file: &Path, folder: &Path, title: &str) -> io::Result<Option<Value>> {
    let text = fs::read_to_string(file)?;
    let Ok(mut project) = serde_json::from_str::<Value>(&text) else { return Ok(None) };
    let Some(attributes) = project["data"].as_array_mut().and_then(|d| d.iter_mut().find(|n| !n["attributes"]["openaec::project"].is_null())).map(|n| &mut n["attributes"]) else { return Ok(None) };
    let Some(known) = attributes["openaec::platform"]["folder"].as_array().map(|f| f.iter().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>()) else { return Ok(None) };
    let mut new = held(folder, title, |name| !known.iter().any(|k| k == name))?;
    if new.names.is_empty() {
        return Ok(None);
    }
    // (a file the page put there itself, such as a report, is in the project already)
    let named = |v: &Value| text.contains(&v["path"].to_string());
    new.linked.retain(|v| !named(v));
    new.models.retain(|v| !named(v));
    new.documents.retain(|v| !named(v));
    let mut add = |of: &str, list: &str, more: Vec<Value>| {
        let list = &mut attributes[of][list];
        if !list.is_array() {
            *list = json!([]);
        }
        list.as_array_mut().into_iter().for_each(|l| l.extend(more.iter().cloned()));
    };
    add("openaec::project", "models", new.linked);
    add("openaec::platform", "models", new.models);
    add("openaec::platform", "documents", new.documents);
    add("openaec::platform", "folder", new.names.into_iter().map(Value::String).collect());
    Ok(Some(project))
}

/// The date of a moment, `2026-12-23` (UTC).
fn day(at: std::time::SystemTime) -> String {
    let days = at.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| (d.as_secs() / 86_400) as i64);
    // the civil calendar in years that begin on 1 March, so the leap day comes last
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{:04}-{m:02}-{d:02}", yoe + era * 400 + i64::from(m <= 2))
}

/// The file at `path` under `root`, wherever links in it lead only while they stay under it.
fn within(root: &Path, path: &[&str]) -> Reply {
    let file = path.iter().fold(root.to_path_buf(), |at, part| at.join(part));
    match (root.canonicalize(), file.canonicalize()) {
        (Ok(root), Ok(file)) if file.starts_with(&root) => Reply::file(&file),
        _ => Reply::text(404, "not found"),
    }
}

/// The names in the path of a request, decoded; none for a path that could leave its folder.
fn parts_of(target: &str) -> Option<Vec<String>> {
    let path = target.split(['?', '#']).next()?.strip_prefix('/')?;
    let parts = path.split('/').filter(|p| !p.is_empty()).map(decoded).collect::<Option<Vec<_>>>()?;
    let plain = |p: &String| !p.starts_with('.') && !p.ends_with(['.', ' ']) && !p.contains(['/', '\\', ':', '*', '"', '<', '>', '|']) && !p.contains(char::is_control);
    parts.iter().all(plain).then_some(parts)
}

fn decoded(text: &str) -> Option<String> {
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

fn extension(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase()
}

fn kind_of(path: &Path) -> &'static str {
    match extension(path).as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "ifcx" | "ifccad" | "geojson" | "samjson" => "application/json",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        "pdf" => "application/pdf",
        "csv" | "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn read_request(read: &mut impl BufRead) -> io::Result<Option<Request>> {
    let mut head = read.take(64 * 1024);
    let mut line = String::new();
    if head.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    let bad = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why.to_string());
    let mut words = line.split_whitespace();
    let (Some(method), Some(path)) = (words.next(), words.next()) else { return Err(bad("no request")) };
    let mut request = Request { method: method.into(), path: path.into(), host: String::new(), origin: None, length: 0, close: false };
    loop {
        let mut line = String::new();
        if head.read_line(&mut line)? == 0 {
            return Err(bad("the request ends in its head"));
        }
        let line = line.trim_end();
        if line.is_empty() {
            return Ok(Some(request));
        }
        let Some((name, value)) = line.split_once(':') else { return Err(bad("no header")) };
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "host" => request.host = value.to_ascii_lowercase(),
            "origin" => request.origin = Some(value.to_ascii_lowercase()),
            "content-length" => request.length = value.parse().map_err(|_| bad("no length"))?,
            "transfer-encoding" => return Err(bad("a file comes with its length")),
            "connection" => request.close = value.eq_ignore_ascii_case("close"),
            _ => {}
        }
    }
}

fn send(write: &mut TcpStream, reply: Reply, head_only: bool, stays: bool) -> io::Result<()> {
    let reason = match reply.status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Content Too Large",
        _ => "Internal Server Error",
    };
    let length = match &reply.body {
        Body::Text(text) => text.len() as u64,
        Body::File(_, length) => *length,
    };
    write!(write, "HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\n", reply.status, reply.kind)?;
    if reply.status != 204 {
        write!(write, "Content-Length: {length}\r\n")?;
    }
    write!(write, "Cache-Control: no-cache\r\nX-Content-Type-Options: nosniff\r\nConnection: {}\r\n\r\n", if stays { "keep-alive" } else { "close" })?;
    match reply.body {
        _ if head_only || reply.status == 204 => {}
        Body::Text(text) => write.write_all(text.as_bytes())?,
        Body::File(file, length) => {
            io::copy(&mut file.take(length), write)?;
        }
    }
    write.flush()
}

#[cfg(test)]
mod tests;
