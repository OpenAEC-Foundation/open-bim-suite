//! The managed environment (see `suite_domain::managed`), with what needs the interface.

pub use suite_domain::managed::*;
use openaec_ui::design::ThemeId;

/// `OPENAEC_THEMA`: `light`, `dark` or one of the viewer's own themes (as `--theme`).
pub fn theme() -> Option<ThemeId> {
    let value = std::env::var("OPENAEC_THEMA").ok().filter(|v| !v.trim().is_empty())?;
    let theme = crate::shell::theme_from_arg(value.trim());
    if theme.is_none() {
        eprintln!("OPENAEC_THEMA={value} is not a theme of the viewer; ignored");
    }
    theme
}
