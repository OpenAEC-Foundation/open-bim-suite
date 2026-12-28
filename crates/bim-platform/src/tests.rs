use super::*;
use super::project::day;
use std::collections::BTreeSet;
use std::fs;
use std::time::SystemTime;

struct Place {
    root: PathBuf,
    url: String,
}

impl Place {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("bim-platform-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join("page/viewer")).unwrap();
        fs::write(root.join("page/index.html"), "the page").unwrap();
        fs::write(root.join("page/viewer/index.html"), "the viewer").unwrap();
        fs::write(root.join("secret.txt"), "secret").unwrap();
        let url = serve_on(Settings::new(root.join("page"), root.join("projects")), 0).unwrap();
        Self { root, url }
    }

    /// The same folder, served once more with these settings.
    fn served(&self, change: impl FnOnce(&mut Settings)) -> io::Result<Self> {
        let mut settings = Settings::new(self.root.join("page"), self.root.join("projects"));
        change(&mut settings);
        Ok(Self { root: self.root.clone(), url: serve_on(settings, 0)? })
    }

    /// What comes back for a request sent as it stands: its status, its head and its body.
    fn raw(&self, request: &str) -> (u16, String, String) {
        let mut stream = TcpStream::connect(self.host()).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let _ = stream.shutdown(std::net::Shutdown::Write);
        let mut said = Vec::new();
        stream.read_to_end(&mut said).unwrap();
        let said = String::from_utf8_lossy(&said).into_owned();
        let (head, body) = said.split_once("\r\n\r\n").unwrap_or((&said, ""));
        (head.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0), head.to_string(), body.to_string())
    }

    /// The same with these lines in its head.
    fn with(&self, more: &str, method: &str, path: &str, body: &str) -> (u16, String, String) {
        self.raw(&format!("{method} {path} HTTP/1.1\r\nHost: {}\r\n{more}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", self.host(), body.len()))
    }

    fn json(&self, method: &str, path: &str, body: Value) -> (u16, Value) {
        let (status, said) = self.ask(method, path, &body.to_string());
        (status, serde_json::from_str(&said).unwrap_or_default())
    }

    fn tag(&self, path: &str) -> String {
        header(&self.with("", "GET", path, "").1, "ETag").unwrap()
    }

    /// The project of [`Self::project`], known to the platform.
    fn known(&self) {
        self.project();
        assert_eq!(self.ask("GET", "/projects/index.json", "").0, 200);
    }

    fn host(&self) -> &str {
        self.url.trim_start_matches("http://").trim_end_matches('/')
    }

    fn ask_as(&self, host: &str, more: &str, method: &str, path: &str, body: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(self.host()).unwrap();
        write!(stream, "{method} {path} HTTP/1.1\r\nHost: {host}\r\n{more}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        let mut said = String::new();
        stream.read_to_string(&mut said).unwrap();
        let (head, body) = said.split_once("\r\n\r\n").unwrap();
        (head.split(' ').nth(1).unwrap().parse().unwrap(), body.to_string())
    }

    fn ask(&self, method: &str, path: &str, body: &str) -> (u16, String) {
        self.ask_as(self.host(), "", method, path, body)
    }

    fn project(&self) {
        let folder = self.root.join("projects/1234 School");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("model.ifc"), "ISO-10303-21;").unwrap();
        fs::write(folder.join("plan a.pdf"), "%PDF").unwrap();
        fs::write(folder.join("notes.txt"), "no part of it").unwrap();
    }
}

fn header(head: &str, name: &str) -> Option<String> {
    head.lines().filter_map(|l| l.split_once(": ")).find(|(n, _)| *n == name).map(|(_, v)| v.to_string())
}

const OF: &str = "/projects/1234%20School.project.ifcx";
const MODEL: &str = "/projects/1234%20School/model.ifc";
const API: &str = "/api/projects/1234%20School";

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn the_page_and_its_folders_are_served() {
    let place = Place::new();
    assert_eq!(place.ask("GET", "/", ""), (200, "the page".into()));
    assert_eq!(place.ask("GET", "/viewer/?embed=1", ""), (200, "the viewer".into()));
    assert_eq!(place.ask("GET", "/nothing.js", "").0, 404);
    assert_eq!(place.ask("HEAD", "/", ""), (200, String::new()));
}

#[test]
fn a_folder_with_a_model_becomes_a_project() {
    let place = Place::new();
    assert_eq!(place.ask("GET", "/projects/index.json", "").0, 404, "without projects the page shows its sample");
    place.project();
    let (status, index) = place.ask("GET", "/projects/index.json", "");
    assert_eq!((status, serde_json::from_str::<Value>(&index).unwrap()), (200, json!({ "projects": ["1234 School.project.ifcx"] })));
    let project: Value = serde_json::from_str(&place.ask("GET", "/projects/1234%20School.project.ifcx", "").1).unwrap();
    let platform = &project["data"][0]["attributes"]["openaec::platform"];
    assert_eq!((&platform["number"], &platform["name"]), (&json!("1234"), &json!("School")));
    assert_eq!(platform["models"][0]["path"], "1234 School/model.ifc");
    assert_eq!(platform["documents"], json!([{ "label": "plan a (pdf)", "path": "1234 School/plan a.pdf" }]));
    assert_eq!(place.ask("GET", "/projects/1234%20School/model.ifc", ""), (200, "ISO-10303-21;".into()));
}

#[test]
fn a_project_file_is_kept_and_read_again() {
    let place = Place::new();
    place.project();
    place.ask("GET", "/projects/index.json", "");
    let at = "/projects/1234%20School.project.ifcx";
    let changed = json!({ "data": [{ "attributes": { "openaec::project": {}, "mine": 1 } }] }).to_string();
    assert_eq!(place.ask("PUT", at, &changed).0, 204);
    place.ask("GET", "/projects/index.json", "");
    assert_eq!(place.ask("GET", at, "").1, changed, "a project file that is there is not made anew");
    assert_eq!(place.ask("PUT", at, "{}").0, 400);
    assert_eq!(place.ask("GET", at, "").1, changed);
    assert_eq!(place.ask("PUT", "/projects/other.project.ifcx", &changed).0, 404);
    assert_eq!(place.ask("PUT", "/projects/1234%20School/report.pdf", "%PDF new").0, 204);
    assert_eq!(place.ask("GET", "/projects/1234%20School/report.pdf", "").1, "%PDF new");
    assert_eq!(place.ask("PUT", "/projects/1234%20School/run.exe", "MZ").0, 400);
    assert_eq!(place.ask("PUT", "/index.html", "x").0, 405);
    let left = fs::read_dir(place.root.join("projects/1234 School")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".part")).count();
    assert_eq!(left, 0);
}

#[test]
fn whoever_sends_a_large_file_that_is_refused_hears_why() {
    let place = Place::new();
    place.project();
    place.ask("GET", "/projects/index.json", "");
    let large = "x".repeat(8 * 1024 * 1024);
    for _ in 0..5 {
        assert_eq!(place.ask("PUT", "/projects/1234%20School/run.exe", &large).0, 400);
        assert_eq!(place.ask("PUT", "/index.html", &large).0, 405);
    }
}

#[test]
fn files_put_in_the_folder_later_are_added_once() {
    let place = Place::new();
    place.project();
    let read = || -> Value {
        place.ask("GET", "/projects/index.json", "");
        serde_json::from_str(&place.ask("GET", "/projects/1234%20School.project.ifcx", "").1).unwrap()
    };
    let names = |file: &Value, of: &str, list: &str| -> Vec<String> { file["data"][0]["attributes"][of][list].as_array().unwrap().iter().map(|m| m["path"].as_str().unwrap().trim_start_matches("1234 School/").to_string()).collect() };
    let mut project = read();
    // one model is taken out on the page, and the page puts a report in the folder itself
    project["data"][0]["attributes"]["openaec::platform"]["models"] = json!([]);
    project["data"][0]["attributes"]["o3v::project"]["models"] = json!([]);
    project["data"][0]["attributes"]["openaec::platform"]["documents"][0] = json!({ "label": "Report", "path": "1234 School/report.pdf" });
    assert_eq!(place.ask("PUT", "/projects/1234%20School/report.pdf", "%PDF").0, 204);
    assert_eq!(place.ask("PUT", "/projects/1234%20School.project.ifcx", &project.to_string()).0, 204);
    fs::write(place.root.join("projects/1234 School/steel.ifc"), "ISO-10303-21;").unwrap();
    for _ in 0..2 {
        let project = read();
        assert_eq!(names(&project, "openaec::platform", "models"), ["steel.ifc"]);
        assert_eq!(names(&project, "o3v::project", "models"), ["steel.ifc"]);
        assert_eq!(names(&project, "openaec::platform", "documents"), ["report.pdf"]);
    }
}

#[test]
fn nothing_outside_the_folders_and_no_other_page_is_answered() {
    let place = Place::new();
    place.project();
    for path in ["/../secret.txt", "/%2e%2e/secret.txt", "/projects/..%2f..%2fsecret.txt", "/projects/%2e%2e/secret.txt", "/..%5csecret.txt", "/C:/Windows/win.ini", "/%zz"] {
        assert_eq!(place.ask("GET", path, "").0, 400, "{path}");
    }
    assert_eq!(place.ask_as("evil.example", "", "GET", "/", "").0, 403);
    assert_eq!(place.ask_as(place.host(), "Origin: http://evil.example\r\n", "PUT", "/projects/1234%20School/a.pdf", "x").0, 403);
    assert_eq!(place.ask_as(place.host(), &format!("Origin: http://{}\r\n", place.host()), "GET", "/", "").0, 200);
}

#[test]
fn a_connection_carries_more_than_one_request() {
    let place = Place::new();
    let mut stream = TcpStream::connect(place.host()).unwrap();
    let ask = format!("GET / HTTP/1.1\r\nHost: {}\r\n\r\n", place.host());
    write!(stream, "{ask}{ask}").unwrap();
    stream.shutdown(std::net::Shutdown::Write).unwrap();
    let mut said = String::new();
    stream.read_to_string(&mut said).unwrap();
    assert_eq!(said.matches("the page").count(), 2);
}

#[test]
fn days_are_those_of_the_calendar() {
    let at = |days: u64| day(SystemTime::UNIX_EPOCH + Duration::from_secs(days * 86_400));
    assert_eq!([at(0), at(19_782), at(20_810)], ["1970-01-01", "2024-02-29", "2026-12-23"]);
}

#[test]
fn a_project_file_as_the_page_writes_it_is_kept_and_gets_the_files_that_come_later() {
    for mark in ["o3v::project", "openaec::project"] {
        let place = Place::new();
        place.known();
        let mut file: Value = serde_json::from_str(&place.ask("GET", OF, "").1).unwrap();
        let attributes = file["data"][0]["attributes"].as_object_mut().unwrap();
        let project = attributes.remove("o3v::project").unwrap();
        attributes.insert(mark.into(), project);
        assert_eq!(place.ask("PUT", OF, &file.to_string()).0, 204, "{mark}");
        fs::write(place.root.join("projects/1234 School/steel.ifc"), "ISO-10303-21;").unwrap();
        place.ask("GET", "/projects/index.json", "");
        let file: Value = serde_json::from_str(&place.ask("GET", OF, "").1).unwrap();
        let attributes = &file["data"][0]["attributes"];
        assert_eq!(attributes[mark]["models"].as_array().unwrap().len(), 2, "{mark}");
        assert_eq!(["o3v::project", "openaec::project"].iter().filter(|m| !attributes[**m].is_null()).count(), 1, "one name for the project");
    }
}

#[test]
fn a_save_over_somebody_elses_is_refused_and_writes_nothing() {
    let place = Place::new();
    place.known();
    for path in [OF, MODEL] {
        let (mine, theirs) = if path == OF {
            let file = |n: u32| json!({ "data": [{ "attributes": { "o3v::project": { "n": n } } }] }).to_string();
            (file(1), file(2))
        } else {
            ("mine".to_string(), "theirs, longer".to_string())
        };
        let read = place.tag(path);
        let (status, head, _) = place.with(&format!("If-Match: {read}\r\n"), "PUT", path, &theirs);
        assert_eq!(status, 204);
        assert_eq!(header(&head, "ETag").unwrap(), place.tag(path), "a save says the new state");
        let (status, _, said) = place.with(&format!("If-Match: {read}\r\n"), "PUT", path, &mine);
        assert_eq!((status, serde_json::from_str::<Value>(&said).unwrap()["error_code"].clone()), (412, json!("changed")));
        assert_eq!(place.ask("GET", path, "").1, theirs);
    }
    // a new file under a name that is taken
    assert_eq!(place.with("If-None-Match: *\r\n", "PUT", MODEL, "x").0, 412);
    assert_eq!(place.with("If-None-Match: *\r\n", "PUT", "/projects/1234%20School/new.ifc", "x").0, 204);
    assert_eq!(place.with("If-Match: *\r\n", "PUT", "/projects/1234%20School/never.ifc", "x").0, 412, "there is no such file");
}

#[test]
fn many_who_save_at_once_lose_nothing() {
    let place = Place::new();
    place.known();
    std::thread::scope(|s| {
        for k in 0..6 {
            let place = &place;
            s.spawn(move || loop {
                let (_, head, body) = place.with("", "GET", OF, "");
                let mut file: Value = serde_json::from_str(&body).unwrap();
                file["data"][0]["attributes"][format!("mine::{k}")] = json!(k);
                match place.with(&format!("If-Match: {}\r\n", header(&head, "ETag").unwrap()), "PUT", OF, &file.to_string()).0 {
                    204 => return,
                    status => assert_eq!(status, 412),
                }
            });
        }
        // files that come into the folder meanwhile are written into the same project file
        for k in 0..6 {
            fs::write(place.root.join(format!("projects/1234 School/new {k}.ifc")), "ISO").unwrap();
            place.ask("GET", "/projects/index.json", "");
        }
    });
    let file: Value = serde_json::from_str(&place.ask("GET", OF, "").1).unwrap();
    let attributes = &file["data"][0]["attributes"];
    assert!((0..6).all(|k| attributes[format!("mine::{k}")] == k), "{attributes}");
    assert_eq!(attributes["openaec::platform"]["models"].as_array().unwrap().len(), 7);
}

#[test]
fn a_file_that_did_not_change_is_not_sent_again() {
    let place = Place::new();
    place.known();
    for path in ["/", OF, MODEL] {
        let known = format!("If-None-Match: {}\r\n", place.tag(path));
        let (status, _, body) = place.with(&known, "GET", path, "");
        assert_eq!((status, body.as_str()), (304, ""), "{path}");
    }
    let known = format!("If-None-Match: {}\r\n", place.tag(MODEL));
    place.ask("PUT", MODEL, "another");
    assert_eq!(place.with(&known, "GET", MODEL, "").2, "another");
}

#[test]
fn a_file_that_breaks_off_leaves_what_was_there() {
    let place = Place::new();
    place.known();
    let (status, _, _) = place.raw(&format!("PUT {MODEL} HTTP/1.1\r\nHost: {}\r\nContent-Length: 1000\r\n\r\nhalf", place.host()));
    assert_eq!(status, 400);
    // a file without its length would have been an empty one
    assert_eq!(place.raw(&format!("PUT {MODEL} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", place.host())).0, 411);
    assert_eq!(place.ask("GET", MODEL, "").1, "ISO-10303-21;");
    let folder = place.root.join("projects/1234 School");
    assert!(!fs::read_dir(&folder).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".part")));
    // what a computer that stopped left goes at the next start, unless another may be at it still
    let (old, new) = (folder.join(format!(".{}.part", uuid::Uuid::new_v4())), folder.join(format!(".{}.part", uuid::Uuid::new_v4())));
    fs::write(&new, "x").unwrap();
    fs::File::create(&old).unwrap().set_modified(SystemTime::now() - Duration::from_secs(3 * 86_400)).unwrap();
    let _again = std::mem::ManuallyDrop::new(place.served(|_| ()).unwrap());
    assert_eq!((old.exists(), new.exists()), (false, true));
}

#[test]
fn a_request_that_could_be_read_in_two_ways_is_refused() {
    let place = Place::new();
    let host = place.host();
    for head in [
        format!("GET / HTTP/1.1\r\nHost: {host}\r\nHost: {host}\r\n"),
        format!("GET / HTTP/1.1\r\nHost: {host}\r\nContent-Length: 1\r\nContent-Length: 2\r\n"),
        format!("GET / HTTP/1.1\r\nHost: {host}\r\nContent-Length: +1\r\n"),
        format!("PUT / HTTP/1.1\r\nHost: {host}\r\nTransfer-Encoding: chunked\r\n"),
        format!("GET / HTTP/1.1\r\nHost: {host}\r\nContent-Length : 1\r\n"),
        format!("GET / HTTP/1.1\r\nHost: {host}\r\nX: {}\r\n", "x".repeat(70_000)),
    ] {
        assert_eq!(place.raw(&format!("{head}\r\n")).0, 400, "{}", &head[..head.len().min(200)]);
    }
}

/// A folder under a second name; how depends on the system.
fn linked(at: &Path, to: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).unwrap();
    // (a junction, which needs no rights as a symbolic link does)
    #[cfg(windows)]
    assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(at).arg(to).output().unwrap().status.success());
}

#[test]
fn a_link_leads_nowhere_outside_the_projects_and_not_to_what_the_platform_keeps() {
    let place = Place::new();
    place.known();
    let projects = place.root.join("projects");
    fs::create_dir_all(place.root.join("outside")).unwrap();
    fs::write(place.root.join("outside/secret.ifc"), "secret").unwrap();
    // a project of which the folder is a link to elsewhere
    linked(&projects.join("2045 Away"), &place.root.join("outside"));
    fs::copy(projects.join("1234 School.project.ifcx"), projects.join("2045 Away.project.ifcx")).unwrap();
    linked(&projects.join("1234 School/more"), &projects.join(".platform"));
    fs::write(projects.join(".platform/kept.json"), "{}").unwrap();
    place.ask("GET", "/projects/index.json", "");
    assert_eq!(place.ask("GET", "/projects/2045%20Away/secret.ifc", "").0, 404);
    assert_eq!(place.ask("PUT", "/projects/2045%20Away/secret.ifc", "mine").0, 403);
    assert_eq!(place.ask("PUT", "/projects/2045%20Away/new.ifc", "mine").0, 403);
    assert_eq!(fs::read_to_string(place.root.join("outside/secret.ifc")).unwrap(), "secret");
    assert!(!place.root.join("outside/new.ifc").exists());
    assert_eq!(place.ask("GET", "/projects/1234%20School/more/kept.json", "").0, 404);
    assert_eq!(place.ask("GET", "/projects/.platform/kept.json", "").0, 400);
    // the short name Windows may have for that folder
    assert_eq!(place.ask("GET", "/projects/PLATFO~1/kept.json", "").0, 404);
}

#[test]
fn a_name_that_is_a_device_or_a_hidden_stream_is_no_file() {
    let place = Place::new();
    place.known();
    for name in ["nul.pdf", "CON.ifc", "com1.ifc", "LPT9.json", "aux", "model.ifc:more", "model.ifc::$DATA", "a%00.pdf", "a.pdf.", "a.pdf%20", "%2e%2e%2fx.pdf"] {
        assert_eq!(place.ask("PUT", &format!("/projects/1234%20School/{name}"), "x").0, 400, "{name}");
        assert_eq!(place.ask("GET", &format!("/projects/1234%20School/{name}"), "").0, 400, "{name}");
    }
    assert_eq!(place.ask("PUT", &format!("/projects/1234%20School/{}.pdf", "x".repeat(300)), "x").0, 400);
    // names that only look like one
    for name in ["console.pdf", "com10.ifc", "nulpunt.ifc"] {
        assert_eq!(place.ask("PUT", &format!("/projects/1234%20School/{name}"), "x").0, 204, "{name}");
    }
}

#[test]
fn a_project_that_cannot_be_read_does_not_hide_the_others() {
    let place = Place::new();
    place.project();
    let projects = place.root.join("projects");
    for (name, bytes) in [("1 Bytes", &b"\xff\xfe\x00"[..]), ("2 List", b"[]"), ("3 Text", br#"{"data":[{"attributes":{"o3v::project":{},"openaec::platform":"x"}}]}"#), ("4 Folder", br#"{"data":[{"attributes":{"o3v::project":"x","openaec::platform":{"folder":[]}}}]}"#)] {
        fs::create_dir_all(projects.join(name)).unwrap();
        fs::write(projects.join(name).join("a.ifc"), "ISO").unwrap();
        fs::write(projects.join(format!("{name}.project.ifcx")), bytes).unwrap();
        // and nothing asked of it stops the platform
        let status = place.json("POST", &format!("/api/projects/{}/status", name.replace(' ', "%20")), json!({ "path": format!("{name}/a.ifc"), "status": "Final" })).0;
        assert!((400..=500).contains(&status), "{name}: {status}");
    }
    let (status, index) = place.ask("GET", "/projects/index.json", "");
    assert_eq!((status, index.contains("1234 School")), (200, true));
}

#[test]
fn a_refusal_says_what_and_not_where() {
    let place = Place::new();
    place.known();
    fs::create_dir_all(place.root.join("projects/1234 School/folder.pdf")).unwrap();
    let folder = place.root.file_name().unwrap().to_str().unwrap();
    for (method, path, body) in [
        ("GET", "/none", ""),
        ("GET", "/projects/none/a.ifc", ""),
        ("PUT", "/projects/1234%20School/run.exe", "x"),
        ("PUT", "/projects/1234%20School/folder.pdf", "x"),
        ("DELETE", "/projects/1234%20School/folder.pdf", ""),
        ("DELETE", "/projects/1234%20School/none.pdf", ""),
        ("POST", "/api/users", "{"),
        ("GET", "/api/none", ""),
        ("PATCH", "/", ""),
    ] {
        let (status, _, said) = place.with("", method, path, body);
        assert!(status >= 400 && !said.contains(folder), "{method} {path}: {said}");
        let said: Value = serde_json::from_str(&said).unwrap();
        assert!(["error_code", "melding", "remedie"].iter().all(|k| said[k].as_str().is_some_and(|t| !t.is_empty())), "{said}");
    }
}

#[test]
fn no_flood_of_slow_connections_takes_the_platform_down() {
    let place = Place::new();
    let open: Vec<TcpStream> = (0..MOST_CONNECTIONS).map(|_| TcpStream::connect(place.host()).unwrap()).collect();
    let mut one_more = TcpStream::connect(place.host()).unwrap();
    let mut said = String::new();
    one_more.read_to_string(&mut said).unwrap();
    assert!(said.starts_with("HTTP/1.1 503"), "{said}");
    drop(open);
    // the places come free again
    let free = (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(20));
        TcpStream::connect(place.host()).is_ok_and(|mut s| {
            let mut said = String::new();
            write!(s, "GET / HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", place.host()).is_ok() && s.read_to_string(&mut said).is_ok() && said.starts_with("HTTP/1.1 200")
        })
    });
    assert!(free);
}

#[test]
fn who_sends_a_byte_now_and_then_is_cut_off() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mut slow = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let mut read = Timed::new(listener.accept().unwrap().0, Duration::from_millis(300));
    std::thread::spawn(move || while slow.write_all(b"x").is_ok() {
        std::thread::sleep(Duration::from_millis(50));
    });
    let begun = std::time::Instant::now();
    let mut got = Vec::new();
    assert!(read.read_to_end(&mut got).is_err());
    assert!(begun.elapsed() < Duration::from_secs(5) && !got.is_empty());
}

#[test]
fn a_file_refused_by_its_name_is_not_asked_for() {
    let place = Place::new();
    place.known();
    let ask = |name: &str| place.raw(&format!("PUT /projects/1234%20School/{name} HTTP/1.1\r\nHost: {}\r\nExpect: 100-continue\r\nConnection: close\r\nContent-Length: 4\r\n\r\ndata", place.host()));
    assert_eq!(ask("a.pdf").0, 100);
    assert_eq!(ask("a.exe").0, 400);
    assert_eq!(place.ask("GET", "/projects/1234%20School/a.pdf", "").1, "data");
}

#[test]
fn another_page_cannot_use_the_platform_nor_a_file_of_a_project() {
    let place = Place::new();
    place.known();
    // (a request for a picture or a script says no Origin)
    assert_eq!(place.with("Sec-Fetch-Site: cross-site\r\nSec-Fetch-Dest: iframe\r\n", "GET", "/", "").0, 403);
    assert_eq!(place.with("Sec-Fetch-Site: cross-site\r\nSec-Fetch-Dest: script\r\n", "GET", OF, "").0, 403);
    assert_eq!(place.with("Origin: null\r\n", "PUT", MODEL, "x").0, 403);
    assert_eq!(place.with("Sec-Fetch-Site: cross-site\r\nSec-Fetch-Dest: document\r\n", "GET", "/", "").0, 200, "a link to it");
    assert_eq!(place.with("Sec-Fetch-Site: same-origin\r\nSec-Fetch-Dest: empty\r\n", "GET", "/", "").0, 200);
    let policy = |path: &str| header(&place.with("", "GET", path, "").1, "Content-Security-Policy").unwrap();
    assert!(policy("/").contains("frame-ancestors 'self'") && !policy("/").contains("sandbox"));
    place.ask("PUT", "/projects/1234%20School/report.html", "<script>1</script>");
    let sandbox = policy("/projects/1234%20School/report.html");
    assert!(sandbox.contains("sandbox") && !sandbox.contains("allow-same-origin"));
}

#[test]
fn the_versions_of_a_file_say_who_and_when_and_can_come_back() {
    let place = Place::new();
    place.known();
    for text in ["second", "third one"] {
        assert_eq!(place.ask("PUT", MODEL, text).0, 204);
    }
    let versions = || place.json("GET", &format!("{API}/files/model.ifc/versions"), Value::Null).1["versions"].as_array().unwrap().clone();
    let all = versions();
    let read = |key: &str| all.iter().map(|v| v[key].clone()).collect::<Vec<_>>();
    assert_eq!(read("version"), [3, 2, 1]);
    assert_eq!(read("size"), [9, 6, 13]);
    assert_eq!(read("current"), [true, false, false]);
    assert!(all[0]["by"].is_string() && all[2]["by"].is_null(), "nobody knows who put the first in the folder: {all:?}");
    assert!(all.iter().all(|v| v["at"].as_str().is_some_and(|t| t.len() == 20 && t.ends_with('Z'))));
    let of = |n: u32| place.ask("GET", &format!("{API}/files/model.ifc/versions/{n}"), "");
    assert_eq!([of(1).1, of(2).1, of(3).1], ["ISO-10303-21;", "second", "third one"]);
    assert_eq!((of(9).0, place.ask("GET", &format!("{API}/files/model.ifc/versions/x"), "").0), (404, 404));
    assert_eq!(place.ask("POST", &format!("{API}/files/model.ifc/versions/1/restore"), "").0, 204);
    assert_eq!(place.ask("GET", MODEL, "").1, "ISO-10303-21;");
    assert_eq!(versions().len(), 4, "what was there is kept");
    // one changed beside the platform is a version of nobody
    fs::write(place.root.join("projects/1234 School/model.ifc"), "from another program").unwrap();
    assert!(versions()[0]["by"].is_null() && versions()[0]["version"] == 5);
    // and one taken away can be had back
    assert_eq!(place.ask("DELETE", MODEL, "").0, 204);
    assert_eq!(place.ask("GET", MODEL, "").0, 404);
    assert_eq!(place.ask("POST", &format!("{API}/files/model.ifc/versions/5/restore"), "").0, 204);
    assert_eq!(place.ask("GET", MODEL, "").1, "from another program");
    assert_eq!(versions()[0]["version"], 6);
    // the platform's own notes are in no project
    assert!(!place.ask("GET", "/projects/index.json", "").1.contains(".platform"));
}

#[test]
fn a_series_of_saves_keeps_the_project_as_it_was_before_it() {
    let place = Place::new();
    place.known();
    let first = place.ask("GET", OF, "").1;
    let mut file: Value = serde_json::from_str(&first).unwrap();
    for n in 0..10 {
        file["data"][0]["attributes"]["openaec::platform"]["drawings"] = json!([n]);
        assert_eq!(place.ask("PUT", OF, &file.to_string()).0, 204);
        // the same once more is no change
        assert_eq!(place.ask("PUT", OF, &file.to_string()).0, 204);
    }
    let versions = place.json("GET", &format!("{API}/versions"), Value::Null).1["versions"].as_array().unwrap().clone();
    assert_eq!(versions.len(), 2, "{versions:?}");
    let before = &versions[1]["version"];
    assert_eq!(place.ask("GET", &format!("{API}/versions/{before}"), "").1, first);
    assert_eq!(place.ask("POST", &format!("{API}/versions/{before}/restore"), "").0, 204);
    assert_eq!(place.ask("GET", OF, "").1, first);
}

#[test]
fn only_so_many_versions_are_kept() {
    let place = Place::new();
    place.known();
    for n in 0..30 {
        place.ask("PUT", MODEL, &format!("text {n}"));
    }
    let versions = place.json("GET", &format!("{API}/files/model.ifc/versions"), Value::Null).1["versions"].as_array().unwrap().clone();
    assert_eq!((versions.len(), &versions[0]["version"], &versions[20]["version"]), (21, &json!(31), &json!(11)));
}

#[test]
fn the_files_have_a_status_and_the_list_says_what_changed() {
    let place = Place::new();
    place.known();
    let files = || place.json("GET", &format!("{API}/files"), Value::Null).1["files"].as_array().unwrap().clone();
    let all = files();
    assert_eq!((all.len(), &all[0]["kind"], &all[0]["status"], &all[0]["size"]), (2, &json!("model"), &json!("Draft"), &json!(13)));
    for path in ["1234 School/model.ifc", "1234 School/plan a.pdf"] {
        assert_eq!(place.json("POST", &format!("{API}/status"), json!({ "path": path, "status": "Final" })).0, 200);
    }
    assert!(files().iter().all(|f| f["status"] == "Final"));
    let file: Value = serde_json::from_str(&place.ask("GET", OF, "").1).unwrap();
    assert_eq!(file["data"][0]["attributes"]["openaec::platform"]["models"][0]["versions"][0]["status"], "Final", "where the page reads it");
    assert_eq!(place.json("POST", &format!("{API}/status"), json!({ "path": "1234 School/none.pdf", "status": "Final" })).0, 409);
    assert_eq!(place.json("POST", &format!("{API}/status"), json!({ "path": "1234 School/model.ifc", "status": "Good" })).0, 422);
    let tag = place.tag(OF);
    place.json("POST", &format!("{API}/status"), json!({ "path": "1234 School/model.ifc", "status": "Superseded" }));
    let late = json!({ "path": "1234 School/model.ifc", "status": "Draft" }).to_string();
    assert_eq!(place.with(&format!("If-Match: {tag}\r\n"), "POST", &format!("{API}/status"), &late).0, 412);

    let (_, said) = place.json("GET", &format!("{API}/changes"), Value::Null);
    let changes = said["changes"].as_array().unwrap();
    assert_eq!(changes.iter().map(|c| c["what"].as_str().unwrap()).collect::<Vec<_>>(), ["status", "status", "status", "found"]);
    assert_eq!((&said["last"], &changes[0]["details"][0], &changes[0]["by"]), (&json!(4), &json!("1234 School/model.ifc: Final -> Superseded"), &place.json("GET", "/api/me", Value::Null).1["name"]));
    assert_eq!(place.json("GET", &format!("{API}/changes?after=3"), Value::Null).1["changes"].as_array().unwrap().len(), 1);
    assert_eq!(place.json("GET", &format!("{API}/changes?limit=2"), Value::Null).1["changes"].as_array().unwrap().len(), 2);
    assert_eq!(place.json("GET", &format!("{API}/changes?after=x"), Value::Null).0, 422);
}

#[test]
fn a_line_broken_off_in_the_list_does_not_take_the_others_with_it() {
    let place = Place::new();
    place.known();
    let list = place.root.join("projects/.platform/1234 School/changes.jsonl");
    let mut text = fs::read_to_string(&list).unwrap();
    text += "{\"n\": 2, \"at\": ";
    fs::write(&list, text).unwrap();
    place.ask("PUT", MODEL, "new");
    let (_, said) = place.json("GET", &format!("{API}/changes"), Value::Null);
    assert_eq!(said["changes"].as_array().unwrap().iter().map(|c| c["n"].clone()).collect::<Vec<_>>(), [2, 1]);
}

#[test]
fn a_save_of_the_project_says_what_it_changed() {
    let file = |models: Value, more: Value| json!({ "data": [{ "path": "p", "attributes": { "o3v::project": {}, "openaec::platform": { "models": models, "git": more } } }] });
    let model = |name: &str, status: &str| json!({ "path": name, "name": name, "versions": [{ "status": status }] });
    let before = file(json!([model("a", "Draft"), model("b", "Draft")]), Value::Null);
    let mut after = file(json!([model("a", "Final"), model("c", "Draft")]), json!({ "enabled": true }));
    after["data"].as_array_mut().unwrap().push(json!({ "path": "n", "attributes": {} }));
    assert_eq!(project::differences(&before, &after), ["model a: Draft -> Final", "model c: added", "model b: removed", "git: changed", "1 entries: added"]);
    assert!(project::differences(&after, &after).is_empty());
}

/// A place with a user of every role, and their keys.
fn with_users() -> (Place, [String; 3]) {
    let place = Place::new();
    place.known();
    let projects = place.root.join("projects");
    let admin = add_user(&projects, "The admin", Role::Admin).unwrap();
    let link = add_user(&projects, "A contributor", Role::Link).unwrap();
    let view = add_user(&projects, "A viewer", Role::View).unwrap();
    (place, [view, link, admin])
}

fn as_user(key: &str) -> String {
    format!("Authorization: Bearer {key}\r\n")
}

#[test]
fn every_address_is_held_to_its_role() {
    let p = "/api/projects/1234%20School";
    let id = "00000000-0000-4000-8000-000000000000";
    let project = |place: &Place| fs::read_to_string(place.root.join("projects/1234 School.project.ifcx")).unwrap();
    let fixed = |text: &'static str| Box::new(move |_: &Place| text.to_string()) as Box<dyn Fn(&Place) -> String>;
    let (everybody, view, link, admin) = (None, Some(Role::View), Some(Role::Link), Some(Role::Admin));
    let all: Vec<(&str, String, Option<Role>, Box<dyn Fn(&Place) -> String>)> = vec![
        ("GET", "/api/health".into(), everybody, fixed("")),
        ("POST", "/api/session".into(), everybody, fixed("{}")),
        ("DELETE", "/api/session".into(), everybody, fixed("")),
        ("GET", "/api/me".into(), view, fixed("")),
        ("GET", "/projects/index.json".into(), view, fixed("")),
        ("GET", MODEL.into(), view, fixed("")),
        ("HEAD", MODEL.into(), view, fixed("")),
        ("GET", OF.into(), view, fixed("")),
        ("GET", format!("{p}/files"), view, fixed("")),
        ("GET", format!("{p}/versions"), view, fixed("")),
        ("GET", format!("{p}/files/model.ifc/versions"), view, fixed("")),
        ("GET", format!("{p}/files/model.ifc/versions/1"), view, fixed("")),
        ("GET", format!("{p}/versions/1"), view, fixed("")),
        ("GET", format!("{p}/changes"), view, fixed("")),
        ("GET", format!("{p}/checks"), view, fixed("")),
        ("GET", format!("{p}/checks/{id}"), view, fixed("")),
        ("GET", format!("{p}/checks/{id}/report.json"), view, fixed("")),
        ("GET", "/".into(), view, fixed("")),
        ("GET", "/viewer/".into(), view, fixed("")),
        ("PATCH", MODEL.into(), view, fixed("")),
        ("GET", "/api/none".into(), view, fixed("")),
        ("PUT", MODEL.into(), link, fixed("new")),
        ("PUT", OF.into(), link, Box::new(project)),
        ("POST", format!("{p}/status"), link, fixed(r#"{"path":"1234 School/model.ifc","status":"Final"}"#)),
        ("POST", format!("{p}/files/model.ifc/versions/1/restore"), link, fixed("")),
        ("POST", format!("{p}/versions/1/restore"), link, fixed("")),
        ("POST", format!("{p}/checks"), link, fixed("{}")),
        ("DELETE", MODEL.into(), admin, fixed("")),
        ("GET", "/api/users".into(), admin, fixed("")),
        ("POST", "/api/users".into(), admin, fixed(r#"{"name":"Another","role":"view"}"#)),
        ("PUT", "/api/users/A%20viewer".into(), admin, fixed(r#"{"role":"link"}"#)),
        ("DELETE", "/api/users/A%20viewer".into(), admin, fixed("")),
    ];
    // (a new route does not compile here until it has a number, and fails until it is in the list)
    let number = |route: &Route| match route {
        Route::Health => 0,
        Route::SignIn => 1,
        Route::SignOut => 2,
        Route::Me => 3,
        Route::Index => 4,
        Route::Read(_) => 5,
        Route::Save(_) => 6,
        Route::Delete(_) => 7,
        Route::Files(_) => 8,
        Route::Status(_) => 9,
        Route::Versions(..) => 10,
        Route::Version(..) => 11,
        Route::Restore(..) => 12,
        Route::Changes(_) => 13,
        Route::Checks(_) => 14,
        Route::StartCheck(_) => 15,
        Route::Check(..) => 16,
        Route::CheckFile(..) => 17,
        Route::Users => 18,
        Route::AddUser => 19,
        Route::ChangeUser(_) => 20,
        Route::RemoveUser(_) => 21,
        Route::Page(_) => 22,
        Route::NotSo => 23,
        Route::Unknown => 24,
    };
    let mut seen = BTreeSet::new();
    for (method, path, needed, body) in &all {
        let parts = parts_of(path).unwrap();
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        seen.insert(number(&Route::of(method, &parts)));
        let (place, keys) = with_users();
        let ask = |more: &str| place.with(more, method, path, &body(&place)).0;
        // (signing in with no key is refused for the key and not for the address)
        let let_in = |status: u16| path == "/api/session" || ![401, 403].contains(&status);
        assert_eq!(let_in(ask("")), needed.is_none(), "{method} {path} by nobody");
        assert_eq!(let_in(ask(&as_user("wrong"))), needed.is_none(), "{method} {path} with a wrong key");
        for (role, key) in Role::ALL.into_iter().zip(&keys) {
            let status = ask(&as_user(key));
            assert_eq!(let_in(status), needed.is_none_or(|n| role >= n), "{method} {path} by {role:?}: {status}");
        }
    }
    assert_eq!(seen, (0..=24).collect::<BTreeSet<i32>>(), "every route is in the list");
}

#[test]
fn a_contributor_changes_no_more_of_a_project_than_the_page_offers() {
    let (place, [_, link, admin]) = with_users();
    let file: Value = serde_json::from_str(&place.with(&as_user(&link), "GET", OF, "").2).unwrap();
    let save = |key: &str, change: &dyn Fn(&mut Value)| {
        let mut file = file.clone();
        change(&mut file);
        place.with(&as_user(key), "PUT", OF, &file.to_string()).0
    };
    let platform = |file: &mut Value, name: &str, value: Value| file["data"][0]["attributes"]["openaec::platform"][name] = value;
    let admins: [&dyn Fn(&mut Value); 5] = [
        &|f| platform(f, "name", json!("Another")),
        &|f| platform(f, "extensions", json!(["x"])),
        &|f| platform(f, "git", json!({ "enabled": true })),
        &|f| f["data"][0]["attributes"]["openaec::platform"]["models"][0]["git"] = json!({ "enabled": true }),
        &|f| f["data"].as_array_mut().unwrap().push(json!({ "path": "a", "attributes": { "openaec::actor": { "kind": "person" } } })),
    ];
    for (k, change) in admins.iter().enumerate() {
        assert_eq!(save(&link, *change), 403, "{k}");
        assert_eq!(save(&admin, *change), 204, "{k}");
        assert_eq!(save(&admin, &|_| ()), 204);
    }
    assert_eq!(save(&link, &|f| platform(f, "documents", json!([]))), 204);
    assert_eq!(save(&link, &|f| platform(f, "client", json!(""))), 204, "an empty field is none");
}

#[test]
fn a_browser_signs_in_once_and_is_out_when_its_user_is() {
    let (place, [view, _, admin]) = with_users();
    let page = "Accept: text/html\r\n";
    let (status, _, form) = place.with(page, "GET", "/", "");
    assert_eq!((status, form.contains("name=\"key\""), form.contains("the page")), (401, true, false));
    assert_eq!(place.with(page, "POST", "/api/session", "key=wrong").0, 401);
    assert_eq!(place.with("", "POST", "/api/session", "{}").0, 401);
    assert_eq!(place.with("Origin: http://evil.example\r\n", "POST", "/api/session", &format!("key={view}")).0, 403);
    let (status, head, _) = place.with(page, "POST", "/api/session", &format!("key={view}"));
    let set = header(&head, "Set-Cookie").unwrap();
    assert_eq!((status, set.contains("HttpOnly") && set.contains("SameSite=Lax"), set.contains(&view)), (303, true, false));
    let cookie = format!("Cookie: other=1; {}\r\n", set.split(';').next().unwrap());
    assert_eq!(place.with(&cookie, "GET", "/", "").2, "the page");
    let me: Value = serde_json::from_str(&place.with(&cookie, "GET", "/api/me", "").2).unwrap();
    assert_eq!(me, json!({ "name": "A viewer", "role": "view", "rights": true, "gate": false }));
    assert_eq!(place.with(&cookie, "PUT", MODEL, "x").0, 403);
    // signed out, only this session is
    let other = header(&place.with("", "POST", "/api/session", &json!({ "key": view }).to_string()).1, "Set-Cookie").unwrap();
    let other = format!("Cookie: {}\r\n", other.split(';').next().unwrap());
    assert_eq!(place.with(&cookie, "DELETE", "/api/session", "").0, 204);
    assert_eq!((place.with(&cookie, "GET", "/", "").0, place.with(&other, "GET", "/", "").0), (401, 200));
    assert_eq!(place.with(&as_user(&admin), "DELETE", "/api/users/A%20viewer", "").0, 204);
    assert_eq!((place.with(&other, "GET", "/", "").0, place.with(&as_user(&view), "GET", "/", "").0), (401, 401));
}

#[test]
fn users_are_kept_without_their_keys_and_one_admin_remains() {
    let place = Place::new();
    place.known();
    let projects = place.root.join("projects");
    assert_eq!(place.json("GET", "/api/me", Value::Null).1["rights"], false);
    assert!(add_user(&projects, "First", Role::View).is_err(), "nobody could manage the users");
    assert_eq!(place.json("GET", "/api/me", Value::Null).0, 200);
    let (status, made) = place.json("POST", "/api/users", json!({ "name": "First", "role": "admin" }));
    let key = made["key"].as_str().unwrap().to_string();
    assert_eq!((status, key.len()), (201, 64));
    assert_eq!(place.json("GET", "/api/me", Value::Null).0, 401, "rights hold from the first user on");
    let kept = fs::read_to_string(projects.join(".platform/users.json")).unwrap();
    assert!(kept.contains("First") && !kept.contains(&key));
    let ask = |method: &str, path: &str, body: Value| place.with(&as_user(&key), method, path, &body.to_string()).0;
    assert_eq!(ask("POST", "/api/users", json!({ "name": "first", "role": "view" })), 409);
    assert_eq!(ask("POST", "/api/users", json!({ "name": "a/b", "role": "view" })), 422);
    assert_eq!(ask("POST", "/api/users", json!({ "name": "Second", "role": "king" })), 422);
    assert_eq!(ask("DELETE", "/api/users/First", Value::Null), 409);
    assert_eq!(ask("PUT", "/api/users/First", json!({ "role": "view" })), 409);
    assert_eq!(ask("PUT", "/api/users/Nobody", json!({ "role": "view" })), 404);
    // a list that is broken lets nobody in, rather than everybody
    fs::write(projects.join(".platform/users.json"), "{").unwrap();
    assert_eq!((ask("GET", "/", Value::Null), place.ask("GET", "/", "").0, place.ask("GET", "/api/health", "").0), (503, 503, 200));
}

#[test]
fn others_reach_it_by_its_address_and_only_with_users() {
    let place = Place::new();
    place.known();
    let address = |a: &'static str| move |s: &mut Settings| s.address = Some(a.into());
    assert!(place.served(address("https://bim.example.org")).is_err());
    let admin = add_user(&place.root.join("projects"), "The admin", Role::Admin).unwrap();
    assert!(place.served(address("bim.example.org")).is_err() && place.served(address("https://bim.example.org/x")).is_err());
    let shared = std::mem::ManuallyDrop::new(place.served(address("https://BIM.example.org/")).unwrap());
    let ask = |more: &str| shared.ask_as("bim.example.org", &format!("{}{more}", as_user(&admin)), "GET", "/", "").0;
    assert_eq!((ask(""), ask("Origin: https://bim.example.org\r\n"), ask("Origin: http://bim.example.org\r\n")), (200, 200, 403));
    assert_eq!(shared.ask_as("other.example.org", &as_user(&admin), "GET", "/", "").0, 403);
    let (_, head, _) = shared.raw(&format!("POST /api/session HTTP/1.1\r\nHost: bim.example.org\r\nConnection: close\r\nContent-Length: {}\r\n\r\nkey={admin}", admin.len() + 4));
    assert!(header(&head, "Set-Cookie").unwrap().contains("Secure"));
    // the list of users thrown away while it runs opens it to nobody
    fs::remove_file(place.root.join("projects/.platform/users.json")).unwrap();
    assert_eq!(ask(""), 503);
}

/// The report the suite writes for a rule that failed on many elements.
fn a_report() -> Value {
    let finding = |n: usize| json!({ "express_id": n, "global_id": format!("g{n}"), "entity_type": "IFCWALL", "facet": "", "status": "failed", "reason": "no name", "name": null, "storey": "Ground" });
    json!([{ "model": "model.ifc", "report": { "specifications": [
        { "name": "Names", "identifier": "SPS1", "status": "failed", "severity": "error", "applicable_count": 300, "passed_count": 0, "failed_count": 300, "reasons": [], "findings": (0..300).map(finding).collect::<Vec<_>>() },
        { "name": "Units", "identifier": null, "status": "passed", "severity": "warning", "applicable_count": 1, "passed_count": 1, "failed_count": 0, "reasons": [], "findings": [] },
    ] } }])
}

fn until_done(place: &Place, id: &str) -> Value {
    for _ in 0..500 {
        let (status, check) = place.json("GET", &format!("{API}/checks/{id}"), Value::Null);
        assert_eq!(status, 200);
        if check["state"] != "running" {
            return check;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the check does not end");
}

#[test]
fn a_model_is_checked_and_the_results_are_kept() {
    let first = Place::new();
    first.known();
    let run: Arc<Run> = Arc::new(|folder: &Path, asked: &Value| {
        let model = PathBuf::from(asked["path"].as_str().unwrap());
        if asked["rules"] == "Broken" {
            return Err(format!("{}: no such rules", model.display()));
        }
        assert!(model.starts_with(folder) && fs::read_to_string(&model).unwrap() == "ISO-10303-21;");
        fs::write(asked["reports"][0].as_str().unwrap(), a_report().to_string()).unwrap();
        fs::write(asked["issues"].as_str().unwrap(), "PK").unwrap();
        Ok(json!({ "total": 2, "passed": 1, "failed": 1, "errors": 1, "warnings": 0, "not_checkable": 0, "path": model }))
    });
    let place = std::mem::ManuallyDrop::new(first.served(|s| s.checks = Some(run)).unwrap());
    let checks = format!("{API}/checks");
    let (status, begun) = place.json("POST", &checks, json!({ "model": "1234 School/model.ifc" }));
    assert_eq!((status, &begun["version"]), (202, &json!(1)));
    let id = begun["id"].as_str().unwrap();
    let check = until_done(&place, id);
    assert_eq!((&check["state"], &check["failed"], &check["results"][0]["code"], &check["results"][0]["more"]), (&json!("done"), &json!(1), &json!("SPS1"), &json!(100)));
    assert_eq!(check["results"][0]["findings"][0], json!({ "global_id": "g0", "entity": "IFCWALL", "name": null, "storey": "Ground", "reason": "no name" }));
    assert!(!check.to_string().contains(place.root.file_name().unwrap().to_str().unwrap()));
    assert_eq!(place.ask("GET", &format!("{checks}/{id}/issues.bcfzip"), ""), (200, "PK".into()));
    assert_eq!(place.json("GET", &format!("{checks}/{id}/report.json"), Value::Null).1, a_report());
    assert!(!place.root.join("projects/.platform/1234 School/checks").join(id).join("model").exists());

    // one that goes wrong says why, and not where
    let (_, begun) = place.json("POST", &checks, json!({ "model": "1234 School/model.ifc", "rules": "Broken" }));
    let failed = until_done(&place, begun["id"].as_str().unwrap());
    assert_eq!((&failed["state"], &failed["error"]), (&json!("failed"), &json!("model.ifc: no such rules")));
    let (_, list) = place.json("GET", &checks, Value::Null);
    assert!(list["checks"].as_array().unwrap().len() == 2 && list["checks"][0].get("results").is_none());

    for (asked, status) in [
        (json!({}), 422),
        (json!({ "model": "1234 School/plan a.pdf" }), 422),
        (json!({ "model": "1234 School/none.ifc" }), 404),
        (json!({ "model": "../secret.txt" }), 422),
        (json!({ "model": "1234 School/.platform" }), 422),
        (json!({ "model": "1234 School/model.ifc", "reports": ["C:/x.html"] }), 422),
    ] {
        assert_eq!(place.json("POST", &checks, asked.clone()).0, status, "{asked}");
    }
    assert_eq!(place.ask("GET", &format!("{checks}/{id}/check.json"), "").0, 404);
    assert_eq!(first.json("POST", &checks, json!({ "model": "1234 School/model.ifc" })).0, 501, "without the suite");
}

#[test]
fn two_checks_run_at_a_time() {
    let first = Place::new();
    first.known();
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let wait = std::sync::Mutex::new(wait);
    let run: Arc<Run> = Arc::new(move |_: &Path, _: &Value| {
        let _ = wait.lock().unwrap().recv_timeout(Duration::from_secs(20));
        Err("stopped".into())
    });
    let place = std::mem::ManuallyDrop::new(first.served(|s| s.checks = Some(run)).unwrap());
    let start = || place.json("POST", &format!("{API}/checks"), json!({ "model": "1234 School/model.ifc" }));
    let (one, two) = (start(), start());
    assert_eq!((one.0, two.0, start().0), (202, 202, 503));
    go.send(()).unwrap();
    go.send(()).unwrap();
    until_done(&place, one.1["id"].as_str().unwrap());
    until_done(&place, two.1["id"].as_str().unwrap());
    // a place comes free just after its check is written down
    let third = (0..100).find_map(|_| {
        std::thread::sleep(Duration::from_millis(10));
        Some(start()).filter(|(status, _)| *status == 202)
    });
    drop(go);
    until_done(&place, third.unwrap().1["id"].as_str().unwrap());
}

#[test]
fn a_program_that_is_not_the_suite_fails_the_check_and_not_the_platform() {
    let folder = std::env::temp_dir().join(format!("bim-platform-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&folder).unwrap();
    // (this program of tests knows no such argument, and ends)
    let said = by_program(std::env::current_exe().unwrap())(&folder, &json!({}));
    let none = by_program(folder.join("none"))(&folder, &json!({}));
    let _ = fs::remove_dir_all(&folder);
    assert!(said.is_err() && none.is_err_and(|e| e.starts_with("the checks did not start")));
}

#[test]
fn a_web_server_before_the_platform_says_who_asks() {
    const WORD: &str = "0123456789abcdef0123456789abcdef";
    let place = Place::new();
    place.known();
    let projects = place.root.join("projects");
    let gated = |newcomers| place.served(|s| s.gate = Some(Gate::new(WORD, newcomers).unwrap())).map(std::mem::ManuallyDrop::new);
    assert!(gated(None).is_err(), "nobody could manage it");
    assert!(Gate::new("short", None).is_err());
    first_admin(&projects, "ann@example.org").unwrap();
    // "ann@example.org:<the word>" and the like, in base64
    let ann = "Authorization: Basic YW5uQGV4YW1wbGUub3JnOjAxMjM0NTY3ODlhYmNkZWYwMTIzNDU2Nzg5YWJjZGVm\r\n";
    let bob = "Authorization: Basic Ym9iQGV4YW1wbGUub3JnOjAxMjM0NTY3ODlhYmNkZWYwMTIzNDU2Nzg5YWJjZGVm\r\n";
    let wrong = "Authorization: Basic YW5uQGV4YW1wbGUub3JnOndyb25n\r\n";
    let (open, closed) = (gated(Some(Role::View)).unwrap(), gated(None).unwrap());
    let me = |more: &str| serde_json::from_str::<Value>(&open.with(more, "GET", "/api/me", "").2).unwrap();
    assert_eq!(me(ann), json!({ "name": "ann@example.org", "role": "admin", "rights": true, "gate": true }));
    assert_eq!(me(bob), json!({ "name": "bob@example.org", "role": "view", "rights": true, "gate": true }));
    assert_eq!((open.with(bob, "PUT", MODEL, "x").0, closed.with(bob, "GET", "/", "").0, closed.with(ann, "GET", "/", "").0), (403, 403, 200));
    // without the word it is nobody, and where no gate was asked for the word means nothing
    assert_eq!((open.with(wrong, "GET", "/", "").0, open.ask("GET", "/", "").0, place.with(ann, "GET", "/", "").0), (401, 401, 401));
    assert_eq!(open.with("Authorization: Basic %%%\r\n", "GET", "/", "").0, 401);
    // an admin gives somebody more, and that stays so when the platform starts again
    assert_eq!(open.with(ann, "POST", "/api/users", r#"{"name":"Bob@example.org","role":"link"}"#).0, 201);
    assert_eq!(open.with(bob, "PUT", MODEL, "x").0, 204);
    first_admin(&projects, "bob@example.org").unwrap();
    assert_eq!(me(bob)["role"], "link");
    let changes = open.with(ann, "GET", "/api/projects/1234%20School/changes", "").2;
    assert!(changes.contains("bob@example.org"), "{changes}");
}
