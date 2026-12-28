//! What is opened outside the app: a web page, or a new mail in the person's own mail program. The
//! app sends nothing itself.

pub use bim_docs::share::mail_of;

/// Opens `address` (a web page, or `mailto:` for a new mail) in the program this computer has for
/// it.
#[cfg(not(target_arch = "wasm32"))]
pub fn visit(address: &str) -> Result<(), String> {
    use std::process::Command;
    if crate::testing::active() {
        return Ok(());
    }
    #[cfg(windows)]
    let mut command = {
        let mut command = Command::new("rundll32");
        command.args(["url.dll,FileProtocolHandler", address]);
        command
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = Command::new("open");
        command.arg(address);
        command
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let mut command = {
        let mut command = Command::new("xdg-open");
        command.arg(address);
        command
    };
    command.spawn().map(|_| ()).map_err(|e| format!("{address}: {e}"))
}

#[cfg(target_arch = "wasm32")]
pub fn visit(_address: &str) -> Result<(), String> {
    Ok(())
}
