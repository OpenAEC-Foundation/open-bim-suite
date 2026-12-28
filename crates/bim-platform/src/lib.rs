//! The BIM platform on this computer: its page (`web/platform`, built) and the projects it shows.
//! It answers this computer alone.
//!
//! A project is a folder in the folder of projects, with its files in it. Beside it the project
//! file `<folder>.project.ifcx` says what the page knows of it; a folder without one gets one with
//! the models and documents it holds, and what is put in the folder later is added to it.
//!
//! Every address there is, with who may ask it, is a [`Route`]; `docs/api.md` describes them. What
//! is no route is a file of the page itself. The folder is kept by [`store`], the users by
//! [`rights`], and [`checks`] has the Validator look at a model.

mod checks;
mod http;
mod project;
mod rights;
mod sha256;
mod store;

pub use checks::{by_program, checker_beside_program, outcome as check_outcome, Run};
pub use rights::{Gate, Role};

use checks::Checks;
use http::{parts_of, read_request, send, Place, Refused, Reply, Request, Timed};
use project::PROJECT_FILE;
use rights::{Sessions, Who};
use serde_json::{json, Value};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;
use std::time::Duration;
use store::{real, Condition, Done, Store};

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

/// What the platform serves.
#[derive(Clone)]
pub struct Settings {
    /// The folder of the built page.
    pub page: PathBuf,
    /// The folder of projects.
    pub projects: PathBuf,
    /// What does the checks; without it they are not offered.
    pub checks: Option<Arc<Run>>,
    /// The address others reach the platform by, `https://bim.example.org`: that of a web server on
    /// this computer that passes requests on. Only with users, as everybody is an admin otherwise.
    pub address: Option<String>,
    /// The web server before the platform that signs people in, if one does.
    pub gate: Option<Gate>,
}

impl Settings {
    pub fn new(page: PathBuf, projects: PathBuf) -> Self {
        Self { page, projects, checks: None, address: None, gate: None }
    }
}

/// [`serve_on`] the usual port, or a free one when that is taken.
pub fn serve(settings: Settings) -> io::Result<String> {
    serve_on(settings.clone(), USUAL_PORT).or_else(|_| serve_on(settings, 0))
}

/// Serves the page and the projects on a thread of its own, to this computer alone, and gives the
/// address. `port` 0 takes a free one.
pub fn serve_on(settings: Settings, port: u16) -> io::Result<String> {
    let store = open(&settings.projects)?;
    let address = settings.address.map(|a| public(&a)).transpose()?;
    if (address.is_some() || settings.gate.is_some()) && !rights::in_force(&store) {
        return Err(io::Error::other("an address for others needs users first: open-bim-platform --add-user NAME --role admin"));
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    let port = listener.local_addr()?.port();
    let site = Arc::new(Site { page: settings.page, store: Arc::new(store), checks: Checks::new(settings.checks), sessions: Sessions::default(), port, address, gate: settings.gate });
    std::thread::Builder::new().name("platform".into()).spawn(move || {
        let taken = Arc::new(AtomicUsize::new(0));
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                // out of handles and the like: wait for some to come free
                std::thread::sleep(Duration::from_millis(100));
                continue;
            };
            let Some(place) = Place::take(&taken, MOST_CONNECTIONS) else {
                let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
                let _ = send(&mut stream, Reply::refusal(503, "too many connections"), false, false);
                continue;
            };
            let site = site.clone();
            let _ = std::thread::Builder::new().name("platform request".into()).spawn(move || {
                let _place = place;
                site.connection(stream);
            });
        }
    })?;
    Ok(format!("http://127.0.0.1:{port}/"))
}

/// Makes the person with this name (or e-mail address) at the [`Gate`] an admin, unless the platform
/// knows them already.
pub fn first_admin(projects: &Path, name: &str) -> Result<(), String> {
    let store = open(projects).map_err(|e| e.to_string())?;
    rights::first_admin(&store, name).map_err(|Refused(_, why)| why)
}

/// Adds a user to the platform with this folder of projects and gives the key, which is not kept.
/// The first user is an admin; from then on nobody gets in without a key.
pub fn add_user(projects: &Path, name: &str, role: Role) -> Result<String, String> {
    let store = open(projects).map_err(|e| e.to_string())?;
    rights::add(&store, name, role).map_err(|Refused(_, why)| why)
}

fn open(projects: &Path) -> io::Result<Store> {
    let projects = std::path::absolute(projects)?;
    std::fs::create_dir_all(&projects)?;
    Ok(Store::new(projects))
}

/// An address as a browser says it: `https://bim.example.org`, without a path.
fn public(address: &str) -> io::Result<String> {
    let address = address.trim().trim_end_matches('/').to_ascii_lowercase();
    let host = address.strip_prefix("https://").or_else(|| address.strip_prefix("http://")).unwrap_or_default();
    if host.is_empty() || host.contains(['/', '?', '#', '@', ' ', ',']) {
        return Err(io::Error::other("the address for others is like https://bim.example.org"));
    }
    Ok(address)
}

/// Connections at the same time; the next ones are refused at once.
const MOST_CONNECTIONS: usize = 128;
/// How long a connection may lie idle, and how long the head of a request may take.
const IDLE: Duration = Duration::from_secs(60);
const HEAD: Duration = Duration::from_secs(30);
/// How slow a file may come in, in bytes a second.
const SLOWEST: u64 = 20_000;
/// How much of a refused file is read and let go, so that its sender hears why (bytes).
const LET_GO: u64 = 256 * 1024 * 1024;

struct Site {
    page: PathBuf,
    store: Arc<Store>,
    checks: Checks,
    sessions: Sessions,
    port: u16,
    address: Option<String>,
    gate: Option<Gate>,
}

/// Everything there is to ask.
#[derive(Debug, PartialEq)]
enum Route<'a> {
    Health,
    SignIn,
    SignOut,
    Me,
    Index,
    Read(&'a [&'a str]),
    Save(&'a [&'a str]),
    Delete(&'a [&'a str]),
    Files(&'a str),
    Status(&'a str),
    /// (of a file, or of the project file without a name)
    Versions(&'a str, Option<&'a str>),
    Version(&'a str, Option<&'a str>, &'a str),
    Restore(&'a str, Option<&'a str>, &'a str),
    Changes(&'a str),
    Checks(&'a str),
    StartCheck(&'a str),
    Check(&'a str, &'a str),
    CheckFile(&'a str, &'a str, &'a str),
    Users,
    AddUser,
    ChangeUser(&'a str),
    RemoveUser(&'a str),
    /// A file of the page.
    Page(&'a [&'a str]),
    /// Something there is, asked in a way there is not.
    NotSo,
    Unknown,
}

impl<'a> Route<'a> {
    fn of(method: &str, parts: &'a [&'a str]) -> Self {
        let get = matches!(method, "GET" | "HEAD");
        match (method, parts) {
            (_, ["api", "health"]) if get => Self::Health,
            ("POST", ["api", "session"]) => Self::SignIn,
            ("DELETE", ["api", "session"]) => Self::SignOut,
            (_, ["api", "me"]) if get => Self::Me,
            (_, ["api", "users"]) if get => Self::Users,
            ("POST", ["api", "users"]) => Self::AddUser,
            ("PUT", ["api", "users", name]) => Self::ChangeUser(name),
            ("DELETE", ["api", "users", name]) => Self::RemoveUser(name),
            (_, ["api", "projects", p, "files"]) if get => Self::Files(p),
            ("POST", ["api", "projects", p, "status"]) => Self::Status(p),
            (_, ["api", "projects", p, "changes"]) if get => Self::Changes(p),
            (_, ["api", "projects", p, "versions"]) if get => Self::Versions(p, None),
            (_, ["api", "projects", p, "versions", n]) if get => Self::Version(p, None, n),
            ("POST", ["api", "projects", p, "versions", n, "restore"]) => Self::Restore(p, None, n),
            (_, ["api", "projects", p, "files", f, "versions"]) if get => Self::Versions(p, Some(*f)),
            (_, ["api", "projects", p, "files", f, "versions", n]) if get => Self::Version(p, Some(*f), n),
            ("POST", ["api", "projects", p, "files", f, "versions", n, "restore"]) => Self::Restore(p, Some(*f), n),
            (_, ["api", "projects", p, "checks"]) if get => Self::Checks(p),
            ("POST", ["api", "projects", p, "checks"]) => Self::StartCheck(p),
            (_, ["api", "projects", p, "checks", id]) if get => Self::Check(p, id),
            (_, ["api", "projects", p, "checks", id, file @ ("report.json" | "issues.bcfzip")]) if get => Self::CheckFile(p, id, file),
            // (one of these asked with another method is there, and says so)
            (_, ["api", "health" | "session" | "me" | "users"] | ["api", "users", _] | ["api", "projects", _, "files" | "status" | "changes" | "versions" | "checks"]) => Self::NotSo,
            (_, ["api", ..]) => Self::Unknown,
            (_, ["projects", "index.json"]) if get => Self::Index,
            (_, ["projects", path @ ..]) if get => Self::Read(path),
            ("PUT", ["projects", path @ ..]) => Self::Save(path),
            ("DELETE", ["projects", path @ ..]) => Self::Delete(path),
            (_, path) if get => Self::Page(path),
            _ => Self::NotSo,
        }
    }

    /// Who may ask it: a role and those above it, or everybody (none).
    fn role(&self) -> Option<Role> {
        match self {
            Self::Health | Self::SignIn | Self::SignOut => None,
            Self::Me | Self::Index | Self::Read(_) | Self::Files(_) | Self::Versions(..) | Self::Version(..) | Self::Changes(_) | Self::Checks(_) | Self::Check(..) | Self::CheckFile(..) | Self::Page(_) | Self::NotSo | Self::Unknown => Some(Role::View),
            Self::Save(_) | Self::Status(_) | Self::Restore(..) | Self::StartCheck(_) => Some(Role::Link),
            Self::Delete(_) | Self::Users | Self::AddUser | Self::ChangeUser(_) | Self::RemoveUser(_) => Some(Role::Admin),
        }
    }
}

impl Site {
    fn connection(&self, stream: TcpStream) {
        let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));
        let _ = stream.set_nodelay(true);
        let Ok(mut write) = stream.try_clone() else { return };
        let mut read = BufReader::new(Timed::new(stream, IDLE));
        loop {
            read.get_mut().allow(IDLE);
            if !read.fill_buf().is_ok_and(|b| !b.is_empty()) {
                return;
            }
            read.get_mut().allow(HEAD);
            let request = match read_request(&mut read) {
                Ok(Some(request)) => request,
                Ok(None) => return,
                Err(e) => {
                    if e.kind() == io::ErrorKind::InvalidData {
                        let _ = send(&mut write, Reply::refusal(400, "this is no request the platform reads"), false, false);
                        finish(&write, &mut read);
                    }
                    return;
                }
            };
            let length = request.length.unwrap_or(0);
            read.get_mut().allow(IDLE + Duration::from_secs(length / SLOWEST));
            let mut body = Awaited { from: (&mut read).take(length), ask: (request.waits && length > 0).then_some(&write) };
            let reply = self.answer(&request, &mut body);
            // what was not read of a refused file stands before the next request
            let done = body.from.limit() == 0 && !request.close;
            if send(&mut write, reply, request.method == "HEAD", done).is_err() {
                return;
            }
            if !done {
                finish(&write, &mut read);
                return;
            }
        }
    }

    fn answer(&self, request: &Request, body: &mut impl Read) -> Reply {
        // a page elsewhere reaches this computer by a name of its own, or says where it comes from
        let mut own = vec![format!("http://127.0.0.1:{}", self.port), format!("http://localhost:{}", self.port)];
        own.extend(self.address.clone());
        let host = own.iter().any(|o| o.split_once("://").is_some_and(|(_, host)| host == request.host));
        let foreign = request.origin.as_ref().is_some_and(|o| !own.contains(o));
        // (another page may lead its reader here, and that is all it may)
        let elsewhere = matches!(request.site.as_str(), "cross-site" | "same-site") && !(request.method == "GET" && request.destination == "document");
        if !host || foreign || elsewhere {
            return Reply::refusal(403, "only the platform's own page is answered");
        }
        let Some(parts) = parts_of(&request.path) else { return Reply::refusal(400, "not a path") };
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        let route = Route::of(&request.method, &parts);
        let who = match rights::who(&self.store, &self.sessions, request, &self.cookie(), self.address.is_some() || self.gate.is_some(), self.gate.as_ref()) {
            Ok(who) => who,
            Err(refused) if route.role().is_some() => return refused.into(),
            Err(_) => None,
        };
        let who = match (route.role(), who) {
            (None, who) => who,
            (Some(_), None) if request.html && request.method == "GET" => return self.sign_in_page(false),
            (Some(_), None) => return Reply { more: vec![("WWW-Authenticate", "Bearer".into())], ..Reply::refusal(401, "no key, or a wrong one") },
            (Some(needed), Some(who)) if who.role < needed => return Reply::refusal(403, &format!("this takes the role {}; yours is {}", needed.name(), who.role.name())),
            (Some(_), who) => who,
        };
        self.done(&route, who, request, body).unwrap_or_else(Reply::from).unless_known(request)
    }

    /// Does what was asked. Whoever asks it has the role for it; `who` is nobody only where
    /// everybody may ask.
    fn done(&self, route: &Route, who: Option<Who>, request: &Request, body: &mut impl Read) -> Done<Reply> {
        let store = &self.store;
        let role = who.as_ref().map_or(Role::View, |w| w.role);
        let by = who.as_ref().map(|w| w.name.as_str()).unwrap_or_default();
        let on = Condition::of(request);
        // a contributor saves the project file, and changes in it what a contributor may
        let may = |before: &Value, after: &Value| -> Done<()> {
            if role < Role::Admin && project::admins_only(before, after) {
                return Err(Refused::new(403, "only an admin changes the details, the parties, the extensions and the Git setting of a project"));
            }
            Ok(())
        };
        let file_of = |project: &str, name: Option<&str>| match name {
            Some(name) => store.target(&[project, name]),
            None => store.target(&[format!("{project}{PROJECT_FILE}").as_str()]),
        };
        let number = |n: &str| n.parse::<u64>().map_err(|_| Refused::new(404, "no such version"));
        Ok(match *route {
            Route::Health => Reply::json(200, &json!({ "status": "ok", "name": "Open BIM Platform", "version": env!("CARGO_PKG_VERSION") })),
            Route::SignIn => self.sign_in(request, body)?,
            Route::SignOut => {
                if let Some(session) = request.cookie(&self.cookie()) {
                    self.sessions.close(session);
                }
                Reply { more: vec![("Set-Cookie", format!("{}=; Path=/; Max-Age=0", self.cookie()))], ..Reply::done(None) }
            }
            Route::Me => Reply::json(200, &json!({ "name": by, "role": role.name(), "rights": rights::in_force(store), "gate": who.as_ref().is_some_and(|w| w.gate) })),
            Route::Index => {
                // without one the page shows its sample
                let names = store.index()?;
                if names.is_empty() {
                    return Err(Refused::new(404, "no projects yet"));
                }
                Reply::json(200, &json!({ "projects": names }))
            }
            Route::Read(path) => match path {
                // (its tag is by what it holds, and a save is held against that)
                [name] if name.ends_with(PROJECT_FILE) => {
                    let file = real(&store.projects, &store.projects.join(name)).ok_or(Refused::new(404, "no such project"))?;
                    let bytes = std::fs::read(file)?;
                    Reply { tag: Some(store::tag_of(&bytes)), ..Reply::new(200, "application/json", bytes) }
                }
                _ => within(&store.projects, path).of_others(),
            },
            Route::Save(path) => {
                let target = store.target(path)?;
                let length = request.length.ok_or(Refused::new(411, "a file comes with its length"))?;
                let draft = store.receive(&target, length, body)?;
                let tag = store.save(&target, draft, &on, by, may)?;
                Reply::done(Some(tag))
            }
            Route::Delete(path) => {
                store.delete(&store.target(path)?, &on, by)?;
                Reply::done(None)
            }
            Route::Files(project) => Reply::json(200, &json!({ "files": store.files(project)? })),
            Route::Status(project) => {
                let asked = request.json(body)?;
                let (Some(path), Some(status)) = (asked["path"].as_str(), asked["status"].as_str()) else { return Err(Refused::new(422, "path and status are texts")) };
                let tag = store.edit(project, &on, by, "status", |file| project::set_status(file, path, status))?;
                Reply { tag: Some(tag), ..Reply::json(200, &json!({ "path": path, "status": status })) }
            }
            Route::Versions(project, name) => Reply::json(200, &json!({ "versions": store.versions(&file_of(project, name)?) })),
            Route::Version(project, name, n) => {
                let target = file_of(project, name)?;
                let file = store.version_file(&target, number(n)?).ok_or(Refused::new(404, "no such version"))?;
                let mut reply = Reply::file(&file);
                // (kept under its number: what it is, is in the name it had)
                if reply.status == 200 {
                    reply.kind = http::kind_of(Path::new(name.unwrap_or(PROJECT_FILE)));
                }
                reply.of_others()
            }
            Route::Restore(project, name, n) => Reply::done(Some(store.restore(&file_of(project, name)?, number(n)?, &on, by, may)?)),
            Route::Changes(project) => {
                file_of(project, None)?;
                let number = |name: &str, usual: u64| match request.asked(name) {
                    None => Ok(usual),
                    Some(v) => v.parse::<u64>().map_err(|_| Refused::new(422, format!("{name} is a number"))),
                };
                let (last, changes) = store.changes(project, number("after", 0)?, number("limit", 100)?.min(1000) as usize);
                Reply::json(200, &json!({ "last": last, "changes": changes }))
            }
            Route::Checks(project) => {
                file_of(project, None)?;
                Reply::json(200, &json!({ "checks": Checks::all(store, project) }))
            }
            Route::StartCheck(project) => {
                file_of(project, None)?;
                Reply::json(202, &self.checks.start(store, project, &request.json(body)?, by)?)
            }
            Route::Check(project, id) => Reply::json(200, &Checks::one(store, project, id)?),
            Route::CheckFile(project, id, name) => {
                let file = Checks::file(store, project, id, name).ok_or(Refused::new(404, "no such file of a check"))?;
                let mut reply = Reply::file(&file);
                reply.more.push(("Content-Disposition", format!("attachment; filename=\"{name}\"")));
                reply
            }
            Route::Users => Reply::json(200, &json!({ "users": rights::list(store)? })),
            Route::AddUser => {
                let asked = request.json(body)?;
                let (name, role) = (asked["name"].as_str().ok_or(Refused::new(422, "name is a text"))?, role_in(&asked)?);
                let key = rights::add(store, name, role)?;
                Reply::json(201, &json!({ "name": name.trim(), "role": role.name(), "key": key }))
            }
            Route::ChangeUser(name) => {
                let role = role_in(&request.json(body)?)?;
                rights::change(store, name, Some(role))?;
                Reply::json(200, &json!({ "name": name, "role": role.name() }))
            }
            Route::RemoveUser(name) => {
                rights::change(store, name, None)?;
                Reply::done(None)
            }
            Route::Page([]) => Reply::file(&self.page.join("index.html")),
            Route::Page(path) => {
                let folder = request.path.split('?').next().is_some_and(|p| p.ends_with('/'));
                if folder { within(&self.page, &[path, &["index.html"]].concat()) } else { within(&self.page, path) }
            }
            Route::NotSo => return Err(Refused::new(405, "not answered here")),
            Route::Unknown => return Err(Refused::new(404, "there is no such address")),
        })
    }

    /// The cookie of who is signed in. (A browser gives those of one port to every other.)
    fn cookie(&self) -> String {
        format!("open_bim_platform_{}", self.port)
    }

    /// Signs in: with `{"key": "..."}` from a program, or from the page below.
    fn sign_in(&self, request: &Request, body: &mut impl Read) -> Done<Reply> {
        let bytes = request.text(body)?;
        let form = std::str::from_utf8(&bytes).ok().and_then(|t| t.trim().strip_prefix("key=")).map(str::to_string);
        let key = form.clone().or_else(|| serde_json::from_slice::<Value>(&bytes).ok()?["key"].as_str().map(str::to_string)).unwrap_or_default();
        let Some(session) = self.sessions.open(&self.store, &key) else {
            return if form.is_some() { Ok(self.sign_in_page(true)) } else { Err(Refused::new(401, "a wrong key")) };
        };
        let secure = if self.address.as_ref().is_some_and(|a| a.starts_with("https://")) && !request.host.starts_with("127.0.0.1:") && !request.host.starts_with("localhost:") { "; Secure" } else { "" };
        let cookie = ("Set-Cookie", format!("{}={session}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}{secure}", self.cookie(), rights::signed_in_for()));
        Ok(if form.is_some() { Reply { status: 303, more: vec![cookie, ("Location", "/".into())], ..Reply::done(None) } } else { Reply { more: vec![cookie], ..Reply::done(None) } })
    }

    /// Asks a reader for the key. It is a page of the server, as the platform's own page is for
    /// who is let in.
    fn sign_in_page(&self, wrong: bool) -> Reply {
        let said = if wrong { "<p role=\"alert\">This key is not known.</p>" } else { "" };
        let page = format!(
            "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>Open BIM Platform</title>\
             <style>body{{font:16px/1.5 system-ui,sans-serif;max-width:24rem;margin:15vh auto;padding:0 1rem}}input,button{{font:inherit;box-sizing:border-box;width:100%;padding:.5rem;margin:.25rem 0}}</style>\
             <h1>Open BIM Platform</h1>{said}<form method=\"post\" action=\"/api/session\"><label for=\"key\">Your key</label><input id=\"key\" name=\"key\" type=\"password\" autocomplete=\"current-password\" required autofocus><button>Sign in</button></form></html>"
        );
        let policy = "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; base-uri 'none'; frame-ancestors 'self'";
        Reply { more: vec![("Content-Security-Policy", policy.into())], ..Reply::new(401, "text/html; charset=utf-8", page) }
    }
}

fn role_in(asked: &Value) -> Done<Role> {
    asked["role"].as_str().and_then(Role::parse).ok_or_else(|| Refused::new(422, format!("role is one of: {}", Role::ALL.map(Role::name).join(", "))))
}

/// The file at `path` under `root`, wherever links in it lead only while they stay under it.
fn within(root: &Path, path: &[&str]) -> Reply {
    let file = path.iter().fold(root.to_path_buf(), |at, part| at.join(part));
    match real(root, &file) {
        Some(file) => Reply::file(&file),
        None => Reply::refusal(404, "not found"),
    }
}

/// A connection closed with some of what was sent still unread is broken off, and the answer that
/// says why may be lost with it: the rest is read first, and let go.
fn finish(write: &TcpStream, read: &mut BufReader<Timed>) {
    let _ = write.shutdown(std::net::Shutdown::Write);
    read.get_mut().allow(IDLE);
    let _ = io::copy(&mut read.take(LET_GO), &mut io::sink());
}

/// The body of a request, whose sender may wait to be asked for it: a file that is refused by its
/// name alone is then not sent at all.
struct Awaited<'a, R> {
    from: io::Take<R>,
    ask: Option<&'a TcpStream>,
}

impl<R: Read> Read for Awaited<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(mut to) = self.ask.take() {
            to.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
        }
        self.from.read(buf)
    }
}

#[cfg(test)]
mod tests;
