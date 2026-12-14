//! Windows: the app icon and version info in the .exe.

mod build_number;

fn main() {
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
