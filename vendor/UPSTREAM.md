# Vendored crates

SKP, Tekla and PLY readers are standalone Git dependencies in Cargo.toml.
The viewer's scene model and clipping code live in the app itself.

`openaec-ui/` is a snapshot of `crates/openaec-ui` from
[OpenAEC Blueprint](https://github.com/OpenAEC-Foundation/OpenAEC-Blueprint) (the Style Repo under
its new name), commit `5e4b0f3` (November 2026, crate version 2026.45.0, iced 0.14). Blueprint is
the source of truth; Open Pointcloud Studio carries a snapshot the same way. Local changes, for
the web build (wasm32): `thread-pool` only off the web (`Cargo.toml`), and no minimize / maximize
/ close in the title bar in the browser (`src/shell.rs`); and nine more languages in `Language`
(`src/locale.rs`: German, French, Spanish, Italian, Portuguese, Polish, Swedish, Turkish and
Hungarian):
`text(nl, en)` looks those up by the English text in a catalogue the app installs with
`install_catalogue`, falling back to English (the viewer's catalogues are `locales/*.json`, read
by `src/i18n.rs`). Blueprint should take the same change, so other OpenAEC tools get the
languages too. To update, copy the crate again from Blueprint, run its
`scripts/check_portable_ui.py` there first, and reapply the local changes. Preserve the accessible
button and menu adapters in `src/design/a11y/`, the corresponding operations
in `a11y.rs`, the localized title bar in `chrome.rs`, and the named select and the document tabs
whose title stays on one line in `widgets.rs`, and the text field there that copies its placeholder
and value (it does not borrow them, so a pane kept between draws can use it). The desktop GUI commands
and the suite smoke test depend on these adapters. Added here and meant for Blueprint too: the bar of
choices with a sliding thumb (`src/design/choice.rs`, `choice_bar` in `widgets.rs`: the tabs of a
side panel and a choice among a few settings), the title over a group of rows (`section_title`) and
a slider that says what it sets (`slider_named`), a row of a list that a click picks (`list_row`, and `row_style` for a row that holds more than words), the
style of a small button that stays on (`chip_style`), a text
field that sends at Enter (`text_field_submit`), a button that copies its label as the text field
does, the rows of a side panel (`src/design/rows.rs`: `value_row`, `control_row`, `select_row`,
`text_row`, `slider_row`, `toggle_chip`, `content_row`, `entry_row`, `expander`, `fold_button`, `note` and `empty_note`), and controls whose name stands
beside them rather than in them (`button_named`, `text_field_named`, `select_of`). The tick, the
switch and the property row copy their label, and `glyph` also colours a source drawn in black.
Licenses: see `openaec-ui/LICENSE.md` and `openaec-ui/NOTICE.md`.

`vertex/` holds the Vertex BD / BTL reader as compiled shared libraries (`vertex.dll`,
`libvertex.so`, `libvertex.dylib`) from a release of the private OpenAEC repository `vertex.dll`;
its source and sample projects stay there. The viewer loads the library at run time and the
installers ship it next to the program. To update: `scripts/update-vertex.sh <tag>`; the version
and checksums are in `vertex/README.md` and `vertex/SHA256SUMS`.
