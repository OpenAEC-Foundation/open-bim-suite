//! Windows: the app icon and version info in the .exe.

mod build_number;

/// Puts `WebView2Loader.dll` beside the programs. A GNU build cannot link the static form of it,
/// as the MSVC build of a release does, and a program that misses it does not start at all.
fn web_view_loader() -> Result<(), String> {
    let var = |name: &str| std::env::var(name).map_err(|_| format!("{name} is not set"));
    let folder = match var("CARGO_CFG_TARGET_ARCH")?.as_str() {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        _ => "x86",
    };
    let lock = std::fs::read_to_string("Cargo.lock").map_err(|e| format!("Cargo.lock: {e}"))?;
    let version = lock
        .split("[[package]]")
        .find(|p| p.contains("name = \"webview2-com-sys\""))
        .and_then(|p| p.split("version = \"").nth(1)?.split('"').next())
        .ok_or("webview2-com-sys is not in Cargo.lock")?;
    let home = var("CARGO_HOME").or_else(|_| var("USERPROFILE").map(|h| format!("{h}/.cargo")))?;
    let from = std::fs::read_dir(format!("{home}/registry/src"))
        .map_err(|e| format!("{home}/registry/src: {e}"))?
        .flatten()
        .map(|d| d.path().join(format!("webview2-com-sys-{version}/{folder}/WebView2Loader.dll")))
        .find(|p| p.is_file())
        .ok_or_else(|| format!("webview2-com-sys {version} is not in {home}/registry/src"))?;
    // <target>/<profile>/build/<package>/out
    let out = std::path::PathBuf::from(var("OUT_DIR")?);
    let to = out.ancestors().nth(3).ok_or("OUT_DIR has no profile folder")?.join("WebView2Loader.dll");
    // put back when somebody cleaned it away; left alone when it is there, as a program may hold it
    println!("cargo:rerun-if-changed={}", to.display());
    println!("cargo:rerun-if-changed=Cargo.lock");
    let size = |p: &std::path::Path| std::fs::metadata(p).map(|m| m.len()).ok();
    if size(&to) != size(&from) {
        std::fs::copy(&from, &to).map_err(|e| format!("{}: {e}", to.display()))?;
    }
    Ok(())
}

fn main() {
    println!("cargo:rerun-if-changed=assets/icons/icon.ico");
    // An 8 MiB main stack on Windows (the default is 1 or 2 MiB), as the tests and the web build
    // have: laying out the whole interface in a debug build needs more than the default.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg-bins=/STACK:8388608");
        } else {
            println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608");
            if std::env::var_os("CARGO_FEATURE_PLANNER").is_some() {
                if let Err(e) = web_view_loader() {
                    println!("cargo:warning=WebView2Loader.dll is not beside the programs, which do not start without it: {e}");
                }
            }
        }
    }
    let base = env!("CARGO_PKG_VERSION");
    let build = build_number::current(base).expect("Cannot determine the local build number");
    let version = format!("{base}.{build}");
    println!("cargo:rustc-env=O3V_BUILD_VERSION={version}");
    // the window names the branch a build comes from, but for main: a number alone is main's
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git").args(args).output().ok().filter(|o| o.status.success())?;
        Some(String::from_utf8(out.stdout).ok()?.trim().to_string()).filter(|s| !s.is_empty())
    };
    if let Some(head) = git(&["rev-parse", "--git-path", "HEAD"]) {
        println!("cargo:rerun-if-changed={head}");
    }
    let shown = match git(&["rev-parse", "--abbrev-ref", "HEAD"]) {
        Some(branch) if branch != "main" && branch != "HEAD" => format!("{version} ({branch})"),
        _ => version.clone(),
    };
    println!("cargo:rustc-env=O3V_SHOWN_VERSION={shown}");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let packed = version.split('.').fold(0u64, |v, n| {
            (v << 16) | u64::from(n.parse::<u16>().unwrap())
        });
        let mut res = winresource::WindowsResource::new();
        res.set("FileVersion", &version)
            .set("ProductVersion", &version)
            .set_version_info(winresource::VersionInfo::FILEVERSION, packed)
            .set_version_info(winresource::VersionInfo::PRODUCTVERSION, packed);
        res.set_icon("assets/icons/icon.ico")
            .set("ProductName", "Open BIM Suite")
            .set("FileDescription", "Open BIM Suite");
        if let Err(e) = res.compile() {
            println!("cargo:warning=no icon in the .exe: {e}");
        }
    }
}
