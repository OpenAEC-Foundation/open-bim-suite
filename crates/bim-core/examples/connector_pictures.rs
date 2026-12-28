//! The pictures of every connector of the catalogue, as one raw RGBA sheet of `columns` wide, on a clear
//! ground (`crates/suite-app/assets/connectors.png` is this sheet of 10 columns of 96 pixels):
//!
//!   cargo run -p bim-core --example connector_pictures -- sheet.rgba [columns] [size]
//!
//! Prints the sheet's width and height; the connectors come in the catalogue's order.

use bim_core::connector::picture;
use bim_library::joint::catalogue;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(to) = args.first() else { return eprintln!("give the file to write") };
    let columns: usize = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(10);
    let size: usize = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(200);
    let all = catalogue();
    let pictures: Vec<Vec<u8>> = std::thread::scope(|scope| {
        let work: Vec<_> = (0..4).map(|t| scope.spawn(move || all.iter().skip(t).step_by(4).map(|e| picture(&e.joint, size).unwrap_or_else(|_| vec![255, 0, 0, 255].repeat(size * size))).collect::<Vec<_>>())).collect();
        let mut parts: Vec<_> = work.into_iter().map(|w| w.join().unwrap().into_iter()).collect();
        (0..all.len()).map(|k| parts[k % 4].next().unwrap()).collect()
    });
    let rows = all.len().div_ceil(columns);
    let (width, height) = (columns * size, rows * size);
    let mut sheet = vec![0u8; width * height * 4];
    for (k, picture) in pictures.iter().enumerate() {
        let (x0, y0) = (k % columns * size, k / columns * size);
        for y in 0..size {
            let (from, at) = (y * size * 4, ((y0 + y) * width + x0) * 4);
            sheet[at..at + size * 4].copy_from_slice(&picture[from..from + size * 4]);
        }
    }
    std::fs::write(to, sheet).expect("the sheet is written");
    println!("{width} {height}");
}
