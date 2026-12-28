//! The picture of a connection type: what the kernel makes of it on an example.

use super::joined::{kind, line};
use bim_library::connection::{ConnectionType, Family, Recipe};
use bim_library::joint::{self, Material};
use iced::widget::image::Handle;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, OnceLock};

/// The pictures of the catalogue of connectors in its order, this many beside each other, of this
/// many pixels (made with `cargo run -p bim-core --example connector_pictures`).
const SHEET: &[u8] = include_bytes!("../../assets/connectors.png");
const COLUMNS: u32 = 10;
/// How many pixels wide the picture of a type is made.
const PICTURE: u32 = 96;

/// The picture of each connector of the catalogue.
fn sheet() -> &'static [Handle] {
    static READ: OnceLock<Vec<Handle>> = OnceLock::new();
    READ.get_or_init(|| {
        let Ok(sheet) = image::load_from_memory(SHEET) else { return Vec::new() };
        let sheet = sheet.into_rgba8();
        (0..joint::catalogue().len() as u32)
            .map(|k| {
                let one = image::imageops::crop_imm(&sheet, k % COLUMNS * PICTURE, k / COLUMNS * PICTURE, PICTURE, PICTURE).to_image();
                Handle::from_rgba(PICTURE, PICTURE, one.into_raw())
            })
            .collect()
    })
}

/// The picture of type `t` as the kernel makes it, made once for each recipe; none where it
/// cannot be made. A connector as the catalogue has it has its picture there.
pub fn picture(t: &ConnectionType) -> Option<Handle> {
    if let Recipe::Joint(j) = t.recipe {
        if let Some(kept) = joint::catalogue().iter().position(|e| e.joint == j).and_then(|k| sheet().get(k)) {
            return Some(kept.clone());
        }
    }
    static MADE: LazyLock<Mutex<HashMap<String, Option<Handle>>>> = LazyLock::new(Mutex::default);
    let of = match t.family {
        Family::Timber | Family::TimberFrame | Family::Finish => Material::Timber,
        Family::Concrete | Family::Masonry => Material::Precast,
        Family::Steel | Family::Planar | Family::Services => Material::Steel,
    };
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    // (sizes that are typed make a picture each)
    if made.len() > 500 {
        made.clear();
    }
    made.entry(format!("{of:?} {:?} {:?}", t.recipe, t.steps))
        .or_insert_with(|| {
            let side = PICTURE as usize;
            let pixels = if t.recipe == Recipe::Steps { bim_core::picture::of_steps(&t.steps, of, side) } else { bim_core::picture::connection(&kind(&t.recipe), line(&t.recipe), of, side) }.ok()??;
            Some(Handle::from_rgba(PICTURE, PICTURE, pixels))
        })
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sheet_holds_the_picture_of_every_connector() {
        let kept = image::load_from_memory(SHEET).unwrap().into_rgba8();
        let all = joint::catalogue();
        assert_eq!(kept.dimensions(), (COLUMNS * PICTURE, (all.len() as u32).div_ceil(COLUMNS) * PICTURE));
        assert_eq!(sheet().len(), all.len());
        // some of them made again: the sheet is of the catalogue as it is now
        for k in (0..all.len()).step_by(23) {
            let now = bim_core::connector::picture(&all[k].joint, PICTURE as usize).unwrap();
            let kept = image::imageops::crop_imm(&kept, k as u32 % COLUMNS * PICTURE, k as u32 / COLUMNS * PICTURE, PICTURE, PICTURE).to_image().into_raw();
            let off = now.iter().zip(&kept).filter(|(a, b)| a.abs_diff(**b) > 24).count();
            assert!(off < now.len() / 100, "{}: {off} of {} differ: make the sheet again", all[k].key, now.len());
        }
    }
}
