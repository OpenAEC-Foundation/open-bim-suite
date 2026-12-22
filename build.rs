//! Windows: the app icon and version info in the .exe.

mod build_number;

fn main() {
    println!("cargo:rerun-if-changed=assets/icons/icon.ico");
    // An 8 MiB main stack on Windows (the default is 1 or 2 MiB), as the tests and the web build
    // have: laying out the whole interface in a debug build needs more than the default.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg-bins=/STACK:8388608");
        } else {
            println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608");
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
