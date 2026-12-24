//! The BIM platform on this computer, in the browser: serves its page and the projects and opens it.
//!
//!   open-bim-platform [--projects DIR] [--page DIR] [--port N] [--no-browser]

use std::path::PathBuf;

fn main() {
    if let Err(why) = run() {
        eprintln!("open-bim-platform: {why}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let (mut projects, mut page, mut port, mut browser) = (None, None, None, true);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--projects" => projects = Some(PathBuf::from(value()?)),
            "--page" => page = Some(PathBuf::from(value()?)),
            "--port" => port = Some(value()?.parse().map_err(|_| "--port needs a number".to_string())?),
            "--no-browser" => browser = false,
            "--help" | "-h" => {
                println!("open-bim-platform [--projects DIR] [--page DIR] [--port N] [--no-browser]\n\nA folder in the folder of projects is a project: put its models and PDFs in it.");
                return Ok(());
            }
            _ => return Err(format!("unknown argument {arg} (see --help)")),
        }
    }
    let page = page.or_else(bim_platform::page_beside_program).ok_or("the page is missing: it belongs in the folder `platform` beside this program")?;
    let projects = projects.or_else(bim_platform::projects_folder).ok_or("no folder for the projects: give --projects DIR")?;
    let url = match port {
        Some(port) => bim_platform::serve_on(page, projects.clone(), port),
        None => bim_platform::serve(page, projects.clone()),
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
