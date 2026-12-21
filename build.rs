//! Windows: the app icon and version info in the .exe.

mod build_number;

fn main() {
    println!("cargo:rerun-if-changed=assets/icons/icon.ico");
    // a dev build shows its own number (scripts/dev-number.ps1 gives it, in the environment)
    println!("cargo:rerun-if-env-changed=O3V_DEV_BUILD");
    if let Ok(number) = std::env::var("O3V_DEV_BUILD") {
        if !number.trim().is_empty() {
            println!("cargo:rustc-env=O3V_DEV_BUILD={}", number.trim());
        }
    }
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
