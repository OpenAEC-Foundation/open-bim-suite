//! The house style chosen for every OpenAEC tool on this computer: a folder with a `brand.yaml`,
//! a logo and typefaces, named in `actief.json` in the folder the tools share. Any of them can
//! choose it (one fetched with the OpenAEC account is such a folder too), and a new project here
//! starts with it. Without one a project starts with the style kept in the suite, else its own.
//!
//! The folder and the file are those of `openaec-huisstijl` of the OpenAEC Blueprint.

use crate::app::App;
use bim_library::house::HouseStyle;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long a new project waits for the folder: it can lie on a drive that is not there.
const WAIT: Duration = Duration::from_millis(1500);

/// The choice as this project knows it.
#[derive(Debug, Clone, Default)]
pub struct SharedHouse {
    /// The folder the tools share; none in the browser and in a test.
    pub root: Option<PathBuf>,
    /// The style chosen, with its folder.
    pub style: Option<(PathBuf, HouseStyle)>,
}

/// The folder of the house styles the OpenAEC tools share: `OPENAEC_HUISSTIJL_DIR`, else in the
/// user's cache folder.
#[cfg(not(target_arch = "wasm32"))]
fn shared_root() -> Option<PathBuf> {
    // a test starts as a first run: it does not take over what the person chose on this machine
    if crate::testing::active() {
        return None;
    }
    let of = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(dir) = of("OPENAEC_HUISSTIJL_DIR") {
        return Some(dir);
    }
    if cfg!(windows) {
        Some(of("LOCALAPPDATA")?.join("OpenAEC").join("huisstijl"))
    } else if cfg!(target_os = "macos") {
        Some(of("HOME")?.join("Library/Caches/OpenAEC/huisstijl"))
    } else {
        Some(of("XDG_CACHE_HOME").or_else(|| Some(of("HOME")?.join(".cache")))?.join("openaec").join("huisstijl"))
    }
}

#[cfg(target_arch = "wasm32")]
fn shared_root() -> Option<PathBuf> {
    None
}

/// `yaml` of file `path` with the logo it names in it, as a data URI; without one it can take (a
/// PNG, a JPEG or an SVG of at most 4 MB) as it is.
pub fn with_logo(yaml: String, path: &Path) -> String {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let logo = bim_library::house::brand_value(&yaml, "logos", "main").and_then(|name| {
        let kind = match name.rsplit('.').next()?.to_ascii_lowercase().as_str() {
            "png" => "png",
            "jpg" | "jpeg" => "jpeg",
            "svg" => "svg+xml",
            _ => return None,
        };
        let bytes = std::fs::read(path.parent()?.join(&name)).ok().filter(|bytes| bytes.len() <= 4 << 20)?;
        Some((name, format!("data:image/{kind};base64,{}", STANDARD.encode(bytes))))
    });
    match logo {
        Some((name, uri)) => yaml.replacen(&name, &uri, 1),
        None => yaml,
    }
}

/// `yaml` of file `path` with the letterhead it names in it, as a data URI; without one in the same
/// folder or under it (a PDF of at most 4 MB) as it is.
pub fn with_letterhead(yaml: String, path: &Path) -> String {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let read = || {
        let (name, _) = bim_library::house::letterhead_named(&yaml).filter(|(name, _)| beside(name))?;
        let file = path.parent()?.join(name);
        let small = file.metadata().is_ok_and(|about| about.is_file() && about.len() <= 4 << 20);
        let bytes = small.then(|| std::fs::read(file).ok()).flatten().filter(|bytes| bytes.starts_with(b"%PDF"))?;
        Some(format!("data:application/pdf;base64,{}", STANDARD.encode(bytes)))
    };
    match read() {
        Some(pdf) => bim_library::house::with_letterhead(&yaml, &pdf),
        None => yaml,
    }
}

/// Whether `name` is of a file in the folder itself or under it.
fn beside(name: &str) -> bool {
    use std::path::Component;
    Path::new(name).components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// The house style of folder `dir`. An office the suite keeps a style of (`kept`) has that one
/// whole, with the title block and the pens it was given here, on the letterhead of the folder where
/// it has none; any other starts from the suite's.
pub fn style_in(dir: &Path, kept: &[HouseStyle]) -> Result<HouseStyle, String> {
    let file = dir.join("brand.yaml");
    let bad = |why: String| format!("{}: {why}", file.display());
    let size = file.metadata().map_err(|why| bad(why.to_string()))?.len();
    if size > 8 << 20 {
        return Err(bad("too large".into()));
    }
    let text = std::fs::read_to_string(&file).map_err(|why| bad(why.to_string()))?;
    let value = |section: &str, key: &str| bim_library::house::brand_value(&text, section, key);
    let name = value("brand", "name").ok_or_else(|| bad("no name in it".into()))?;
    let slug = |text: &str| text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-");
    let key = value("brand", "slug").map(|s| slug(&s)).filter(|s| !s.is_empty()).unwrap_or_else(|| slug(&name));
    if let Some(own) = kept.iter().find(|s| key == s.key || key.starts_with(&format!("{}-", s.key))) {
        let mut own = own.clone();
        if own.letterhead.is_none() {
            let mut read = HouseStyle::starter();
            own.letterhead = read.take_brand(&with_letterhead(text, &file)).ok().and(read.letterhead);
        }
        return Ok(own);
    }
    let inside = value("logos", "main").is_none_or(|logo| beside(&logo));
    let mut style = HouseStyle::starter();
    let known = value("brand", "slug").is_some();
    style.take_brand(&with_letterhead(if inside { with_logo(text, &file) } else { text }, &file)).map_err(|why| bad(why.to_string()))?;
    if !known && !key.is_empty() {
        style.key = key;
    }
    Ok(style)
}

/// The folder chosen, when it is still there.
fn chosen(root: &Path) -> Option<PathBuf> {
    let choice: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join("actief.json")).ok()?).ok()?;
    let dir = PathBuf::from(choice["dir"].as_str()?);
    dir.join("brand.yaml").is_file().then_some(dir)
}

impl SharedHouse {
    /// The folder the tools share, with nothing read of it yet.
    pub fn new() -> Self {
        Self { root: shared_root(), style: None }
    }

    /// Reads the choice anew: another tool can have made one, or the office changed its folder.
    pub fn look(&mut self, kept: &[HouseStyle]) {
        let Some(root) = self.root.clone().filter(|root| root.join("actief.json").is_file()) else {
            self.style = None;
            return;
        };
        let (kept, (send, read)) = (kept.to_vec(), std::sync::mpsc::channel());
        std::thread::spawn(move || {
            let _ = send.send(chosen(&root).and_then(|dir| style_in(&dir, &kept).ok().map(|style| (dir, style))));
        });
        self.style = read.recv_timeout(WAIT).ok().flatten();
    }

    /// Chooses folder `dir` for every tool.
    pub fn choose(&mut self, dir: &Path, kept: &[HouseStyle]) -> Result<(), String> {
        let style = style_in(dir, kept)?;
        let root = self.root.as_ref().ok_or("no folder to keep the choice in")?;
        std::fs::create_dir_all(root).map_err(|why| why.to_string())?;
        let choice = serde_json::json!({ "dir": dir });
        std::fs::write(root.join("actief.json"), serde_json::to_vec_pretty(&choice).unwrap_or_default()).map_err(|why| why.to_string())?;
        self.style = Some((dir.to_path_buf(), style));
        Ok(())
    }

    /// No tool has an office's style any more; the folder itself stays.
    pub fn leave(&mut self) -> Result<(), String> {
        self.style = None;
        match self.root.as_ref().map(|root| std::fs::remove_file(root.join("actief.json"))) {
            Some(Err(why)) if why.kind() != std::io::ErrorKind::NotFound => Err(why.to_string()),
            _ => Ok(()),
        }
    }
}

impl App {
    /// The house style a new project starts with: the one chosen for every OpenAEC tool, else
    /// the one kept last in the suite, else the suite's own.
    pub fn first_house(&self) -> HouseStyle {
        match &self.shared_house.style {
            Some((_, style)) => style.clone(),
            None => crate::app::kinds::library::house::first_style(self.house_styles.clone()),
        }
    }
}
