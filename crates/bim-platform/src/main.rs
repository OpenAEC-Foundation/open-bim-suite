//! The BIM platform on this computer, in the browser: serves its page and the projects and opens it.
//!
//!   open-bim-platform [--projects DIR] [--page DIR] [--port N] [--address URL] [--no-browser]
//!   open-bim-platform --gate [--admin NAME] [--newcomers view|link] ...
//!   open-bim-platform [--projects DIR] --add-user NAME --role view|link|admin

use bim_platform::{Gate, Role, Settings};
use std::path::PathBuf;

const USAGE: &str = "open-bim-platform [--projects DIR] [--page DIR] [--port N] [--address URL] [--no-browser]
open-bim-platform --gate [--admin NAME] [--newcomers view|link] ...
open-bim-platform [--projects DIR] --add-user NAME --role view|link|admin

A folder in the folder of projects is a project: put its models and PDFs in it.
Without users the person at this computer may do everything. --add-user adds one and prints the key;
the first is an admin, and from then on everybody signs in with a key.
--gate is for a web server before the platform that signs people in: it sends every request with
Authorization: Basic, the name of who asks and the word in OPEN_BIM_PLATFORM_GATE_KEY.";

fn main() {
    if let Err(why) = run() {
        eprintln!("open-bim-platform: {why}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let (mut projects, mut page, mut port, mut browser) = (None, None, None, true);
    let (mut address, mut user, mut role) = (None, None, None);
    let (mut gate, mut admin, mut newcomers) = (false, None, None);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--projects" => projects = Some(PathBuf::from(value()?)),
            "--page" => page = Some(PathBuf::from(value()?)),
            "--port" => port = Some(value()?.parse().map_err(|_| "--port needs a number".to_string())?),
            "--address" => address = Some(value()?),
            "--add-user" => user = Some(value()?),
            "--role" => role = Some(Role::parse(&value()?).ok_or("--role is view, link or admin")?),
            "--gate" => gate = true,
            "--admin" => admin = Some(value()?),
            "--newcomers" => newcomers = Some(Role::parse(&value()?).filter(|r| *r < Role::Admin).ok_or("--newcomers is view or link")?),
            "--no-browser" => browser = false,
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            _ => return Err(format!("unknown argument {arg} (see --help)")),
        }
    }
    let projects = projects.or_else(bim_platform::projects_folder).ok_or("no folder for the projects: give --projects DIR")?;
    if let Some(name) = user {
        let key = bim_platform::add_user(&projects, &name, role.ok_or("--add-user goes with --role view, link or admin")?)?;
        println!("The key of {name}, shown this once: {key}");
        return Ok(());
    }
    if role.is_some() {
        return Err("--role goes with --add-user".into());
    }
    if !gate && (admin.is_some() || newcomers.is_some()) {
        return Err("--admin and --newcomers go with --gate".into());
    }
    let page = page.or_else(bim_platform::page_beside_program).ok_or("the page is missing: it belongs in the folder `platform` beside this program")?;
    let checks = bim_platform::checker_beside_program().map(bim_platform::by_program);
    let gate = if gate {
        let word = std::env::var("OPEN_BIM_PLATFORM_GATE_KEY").map_err(|_| "--gate needs its word in OPEN_BIM_PLATFORM_GATE_KEY")?;
        Some(Gate::new(&word, newcomers)?)
    } else {
        None
    };
    if let Some(name) = admin {
        bim_platform::first_admin(&projects, &name)?;
    }
    let settings = Settings { checks, address, gate, ..Settings::new(page, projects.clone()) };
    let url = match port {
        Some(port) => bim_platform::serve_on(settings, port),
        None => bim_platform::serve(settings),
    }
    .map_err(|e| e.to_string())?;
    println!("Open BIM Platform: {url}\nProjects: {}\nClose this window, or press Ctrl+C, to stop.", projects.display());
    if browser {
        let opener = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        if let Err(e) = std::process::Command::new(opener).arg(&url).spawn() {
            eprintln!("open {url} in a browser ({e})");
        }
    }
    loop {
        std::thread::park();
    }
}
