use super::*;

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
        let url = serve_on(root.join("page"), root.join("projects"), 0).unwrap();
        Self { root, url }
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
        let folder = self.root.join("projects/2044 School");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("model.ifc"), "ISO-10303-21;").unwrap();
        fs::write(folder.join("plan a.pdf"), "%PDF").unwrap();
        fs::write(folder.join("notes.txt"), "no part of it").unwrap();
    }
}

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
    assert_eq!((status, serde_json::from_str::<Value>(&index).unwrap()), (200, json!({ "projects": ["2044 School.project.ifcx"] })));
    let project: Value = serde_json::from_str(&place.ask("GET", "/projects/2044%20School.project.ifcx", "").1).unwrap();
    let platform = &project["data"][0]["attributes"]["openaec::platform"];
    assert_eq!((&platform["number"], &platform["name"]), (&json!("2044"), &json!("School")));
    assert_eq!(platform["models"][0]["path"], "2044 School/model.ifc");
    assert_eq!(platform["documents"], json!([{ "label": "plan a (pdf)", "path": "2044 School/plan a.pdf" }]));
    assert_eq!(place.ask("GET", "/projects/2044%20School/model.ifc", ""), (200, "ISO-10303-21;".into()));
}

#[test]
fn a_project_file_is_kept_and_read_again() {
    let place = Place::new();
    place.project();
    place.ask("GET", "/projects/index.json", "");
    let at = "/projects/2044%20School.project.ifcx";
    let changed = json!({ "data": [{ "attributes": { "openaec::project": {}, "mine": 1 } }] }).to_string();
    assert_eq!(place.ask("PUT", at, &changed).0, 204);
    place.ask("GET", "/projects/index.json", "");
    assert_eq!(place.ask("GET", at, "").1, changed, "a project file that is there is not made anew");
    assert_eq!(place.ask("PUT", at, "{}").0, 400);
    assert_eq!(place.ask("GET", at, "").1, changed);
    assert_eq!(place.ask("PUT", "/projects/other.project.ifcx", &changed).0, 404);
    assert_eq!(place.ask("PUT", "/projects/2044%20School/report.pdf", "%PDF new").0, 204);
    assert_eq!(place.ask("GET", "/projects/2044%20School/report.pdf", "").1, "%PDF new");
    assert_eq!(place.ask("PUT", "/projects/2044%20School/run.exe", "MZ").0, 400);
    assert_eq!(place.ask("PUT", "/index.html", "x").0, 405);
    let left = fs::read_dir(place.root.join("projects/2044 School")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".part")).count();
    assert_eq!(left, 0);
}

#[test]
fn whoever_sends_a_large_file_that_is_refused_hears_why() {
    let place = Place::new();
    place.project();
    place.ask("GET", "/projects/index.json", "");
    let large = "x".repeat(8 * 1024 * 1024);
    for _ in 0..5 {
        assert_eq!(place.ask("PUT", "/projects/2044%20School/run.exe", &large).0, 400);
        assert_eq!(place.ask("PUT", "/index.html", &large).0, 405);
    }
}

#[test]
fn files_put_in_the_folder_later_are_added_once() {
    let place = Place::new();
    place.project();
    let read = || -> Value {
        place.ask("GET", "/projects/index.json", "");
        serde_json::from_str(&place.ask("GET", "/projects/2044%20School.project.ifcx", "").1).unwrap()
    };
    let names = |file: &Value, of: &str, list: &str| -> Vec<String> { file["data"][0]["attributes"][of][list].as_array().unwrap().iter().map(|m| m["path"].as_str().unwrap().trim_start_matches("2044 School/").to_string()).collect() };
    let mut project = read();
    // one model is taken out on the page, and the page puts a report in the folder itself
    project["data"][0]["attributes"]["openaec::platform"]["models"] = json!([]);
    project["data"][0]["attributes"]["openaec::project"]["models"] = json!([]);
    project["data"][0]["attributes"]["openaec::platform"]["documents"][0] = json!({ "label": "Report", "path": "2044 School/report.pdf" });
    assert_eq!(place.ask("PUT", "/projects/2044%20School/report.pdf", "%PDF").0, 204);
    assert_eq!(place.ask("PUT", "/projects/2044%20School.project.ifcx", &project.to_string()).0, 204);
    fs::write(place.root.join("projects/2044 School/steel.ifc"), "ISO-10303-21;").unwrap();
    for _ in 0..2 {
        let project = read();
        assert_eq!(names(&project, "openaec::platform", "models"), ["steel.ifc"]);
        assert_eq!(names(&project, "openaec::project", "models"), ["steel.ifc"]);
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
    assert_eq!(place.ask_as(place.host(), "Origin: http://evil.example\r\n", "PUT", "/projects/2044%20School/a.pdf", "x").0, 403);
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
    let at = |days: u64| day(std::time::UNIX_EPOCH + Duration::from_secs(days * 86_400));
    assert_eq!([at(0), at(19_782), at(20_810)], ["1970-01-01", "2024-02-29", "2026-12-23"]);
}
