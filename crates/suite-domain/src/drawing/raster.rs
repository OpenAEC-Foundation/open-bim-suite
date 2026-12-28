//! An embedded drawing image and the rectangle it occupies, in drawing coordinates.
use base64::{engine::general_purpose::STANDARD, Engine};
use iced::{
    widget::{canvas, image::Handle},
    Point, Rectangle, Size,
};
use image::ImageFormat;
use serde_json::{json, Value};
use std::{io::Cursor, sync::Arc};

#[derive(Clone, Debug)]
pub struct PlacedImage {
    pub bounds: [[f64; 2]; 2],
    pub clip: [[f64; 2]; 2],
    pub bytes: Arc<[u8]>,
    pub format: ImageFormat,
    pub pixels: [u32; 2],
    tiles: Arc<Vec<([u32; 4], Handle)>>,
}

impl PartialEq for PlacedImage {
    fn eq(&self, rhs: &Self) -> bool {
        self.bounds == rhs.bounds && self.clip == rhs.clip && self.bytes == rhs.bytes
    }
}

/// How many pixels an SVG logo gets along its longest side on a drawing: sharp in a title block
/// that is printed.
const LOGO_PIXELS: f32 = 2048.0;

/// An SVG as pixels, `longest` of them along its longest side; none when it does not read. Its
/// texts are set in the suite's typefaces, and a picture outside the file is not fetched.
pub fn svg_pixels(bytes: &[u8], longest: f32) -> Option<image::RgbaImage> {
    use resvg::{tiny_skia, usvg};
    let mut options = usvg::Options::default();
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    for font in openaec_ui::fonts::FILES {
        options.fontdb_mut().load_font_data(font.to_vec());
    }
    let tree = usvg::Tree::from_data(bytes, &options).ok()?;
    let size = tree.size();
    let scale = longest / size.width().max(size.height()).max(1.0);
    let across = |v: f32| (v * scale).round().max(1.0) as u32;
    let (w, h) = (across(size.width()), across(size.height()));
    let mut pixmap = tiny_skia::Pixmap::new(w, h)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    let pixels = pixmap.pixels().iter().flat_map(|px| { let c = px.demultiply(); [c.red(), c.green(), c.blue(), c.alpha()] }).collect();
    image::RgbaImage::from_raw(w, h, pixels)
}

/// The logo of a house style, a data URI of a PNG, a JPEG or an SVG, as an image to place on a
/// drawing: an SVG as pixels.
pub fn logo_image(uri: &str) -> Option<PlacedImage> {
    if uri.len() > 44 * 1024 * 1024 {
        return None;
    }
    let bytes = of_data_uri(uri)?;
    let bytes = if uri.starts_with("data:image/svg+xml") {
        let mut png = Vec::new();
        svg_pixels(&bytes, LOGO_PIXELS)?.write_to(&mut Cursor::new(&mut png), ImageFormat::Png).ok()?;
        png
    } else {
        bytes
    };
    PlacedImage::new(bytes, [[0.0, 0.0], [1.0, 1.0]]).ok()
}

/// A PNG, a JPEG or an SVG as the data URI a house style keeps its logo in; why not when it is
/// none of these.
pub fn data_uri(bytes: &[u8]) -> Result<String, String> {
    if image::guess_format(bytes).is_err() && svg_pixels(bytes, 16.0).is_some() {
        return Ok(format!("data:image/svg+xml;base64,{}", STANDARD.encode(bytes)));
    }
    PlacedImage::new(bytes.to_vec(), [[0.0, 0.0], [1.0, 1.0]])?;
    let kind = if matches!(image::guess_format(bytes), Ok(ImageFormat::Jpeg)) { "jpeg" } else { "png" };
    Ok(format!("data:image/{kind};base64,{}", STANDARD.encode(bytes)))
}

/// The bytes a data URI holds, written in base64 or as they are (as an SVG may be); none when it
/// is no data URI or does not read.
pub fn of_data_uri(uri: &str) -> Option<Vec<u8>> {
    let (head, data) = uri.strip_prefix("data:")?.split_once(',')?;
    if head.ends_with(";base64") {
        return STANDARD.decode(data.trim()).ok();
    }
    let (mut out, mut rest) = (Vec::with_capacity(data.len()), data.as_bytes());
    while let Some((&byte, after)) = rest.split_first() {
        let coded = (byte == b'%').then(|| after.get(..2)).flatten().and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        out.push(coded.unwrap_or(byte));
        rest = if coded.is_some() { &after[2..] } else { after };
    }
    Some(out)
}

impl PlacedImage {
    pub fn sheet_background(presentation: &Value, paper: [f64; 2]) -> Option<Self> {
        let source = presentation.get("image")?.as_str()?;
        if source.len() > 45_000_000 { return None; }
        Self::new(STANDARD.decode(source).ok()?, [[0.,0.],paper]).ok()
    }

    pub fn new(bytes: Vec<u8>, bounds: [[f64; 2]; 2]) -> Result<Self, String> {
        if !valid(bounds) || bytes.len() > 32 * 1024 * 1024 {
            return Err("Invalid drawing image bounds or byte count".into());
        }
        let format = image::guess_format(&bytes).map_err(|e| e.to_string())?;
        if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg) {
            return Err("Drawing images must be JPEG or PNG".into());
        }
        let (w, h) = image::ImageReader::with_format(Cursor::new(&bytes), format)
            .into_dimensions()
            .map_err(|e| e.to_string())?;
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 32_000_000 {
            return Err("Invalid drawing image dimensions".into());
        }
        let decoded =
            image::load_from_memory_with_format(&bytes, format).map_err(|e| e.to_string())?;
        if format == ImageFormat::Jpeg && decoded.color() != image::ColorType::Rgb8 {
            return Err("A drawing JPEG must contain RGB colour".into());
        }
        // Individual canvas uploads fit in the synchronous texture budget, including
        // in the renderer used for a single printed-sheet preview frame.
        let pixels = decoded.into_rgba8();
        let mut tiles = Vec::new();
        for y in (0..h).step_by(512) {
            for x in (0..w).step_by(512) {
                let tw = (w - x).min(512);
                let th = (h - y).min(512);
                let tile = image::imageops::crop_imm(&pixels, x, y, tw, th).to_image();
                tiles.push(([x, y, tw, th], Handle::from_rgba(tw, th, tile.into_raw())));
            }
        }
        Ok(Self {
            bounds,
            clip: bounds,
            bytes: bytes.into(),
            format,
            pixels: [w, h],
            tiles: Arc::new(tiles),
        })
    }

    pub fn placed(
        &self,
        crop: Option<([f64; 2], [f64; 2])>,
        to: impl Fn([f64; 2]) -> [f64; 2],
    ) -> Option<Self> {
        let [mut lo, mut hi] = self.clip;
        if let Some((a, b)) = crop {
            for k in 0..2 {
                lo[k] = lo[k].max(a[k]);
                hi[k] = hi[k].min(b[k]);
            }
        }
        valid([lo, hi]).then(|| Self {
            bounds: self.bounds.map(&to),
            clip: [to(lo), to(hi)],
            ..self.clone()
        })
    }

    pub fn draw(&self, frame: &mut canvas::Frame, on: impl Fn([f64; 2]) -> Option<Point>) {
        let rect = |[lo, hi]: [[f64; 2]; 2]| {
            let a = on([lo[0], hi[1]])?;
            let b = on([hi[0], lo[1]])?;
            (b.x > a.x && b.y > a.y).then(|| Rectangle::new(a, Size::new(b.x - a.x, b.y - a.y)))
        };
        if let (Some(bounds), Some(clip)) = (rect(self.bounds), rect(self.clip)) {
            frame.with_clip(clip, |f| {
                let dx = bounds.width / self.pixels[0] as f32;
                let dy = bounds.height / self.pixels[1] as f32;
                for &([x, y, w, h], ref handle) in self.tiles.iter() {
                    let tile = Rectangle::new(Point::new(bounds.x + x as f32 * dx, bounds.y + y as f32 * dy), Size::new(w as f32 * dx, h as f32 * dy));
                    if tile.intersects(&clip) { f.draw_image(tile, canvas::Image::new(handle.clone())); }
                }
            });
        }
    }

    /// The images of a view in an IFCX file (`images`: each its bytes in base64 and its bounds);
    /// one that cannot be read is left out.
    pub fn read_all(v: Option<&Value>) -> Vec<Self> {
        v.and_then(Value::as_array).into_iter().flatten().filter_map(|i| {
            let encoded = i.get("image")?.as_str().filter(|s| s.len() <= 44 * 1024 * 1024)?;
            let bounds = serde_json::from_value(i.get("bounds")?.clone()).ok()?;
            Self::new(STANDARD.decode(encoded).ok()?, bounds).ok()
        }).collect()
    }

    /// Whether drawing point `q` lies on it.
    pub fn contains(&self, q: [f64; 2]) -> bool {
        (0..2).all(|k| q[k] >= self.bounds[0][k] && q[k] <= self.bounds[1][k])
    }

    pub fn encoded(&self) -> String {
        STANDARD.encode(&self.bytes)
    }
}

fn valid([lo, hi]: [[f64; 2]; 2]) -> bool {
    (0..2).all(|k| lo[k].is_finite() && hi[k].is_finite() && hi[k] > lo[k])
}

/// Registration of a north-up image relative to the drawing origin, in RD New metres.
#[derive(Clone, Debug, PartialEq)]
pub struct OrthoPhoto {
    pub image: PlacedImage,
    pub rd_origin: [f64; 2],
    pub source: String,
}

impl OrthoPhoto {
    pub fn read(v: &Value) -> Option<Self> {
        if v.get("crs")?.as_str()? != "EPSG:28992" || v.get("rd_unit")?.as_str()? != "metre" {
            return None;
        }
        let rd_origin: [f64; 2] = serde_json::from_value(v.get("rd_origin")?.clone()).ok()?;
        if !bim_gis::rd::Rd::new(rd_origin[0], rd_origin[1]).valid() {
            return None;
        }
        let encoded = v.get("image")?.as_str()?;
        if encoded.len() > 44 * 1024 * 1024 {
            return None;
        }
        let bounds = serde_json::from_value(v.get("bounds")?.clone()).ok()?;
        let image = PlacedImage::new(STANDARD.decode(encoded).ok()?, bounds).ok()?;
        Some(Self {
            image,
            rd_origin,
            source: v.get("source")?.as_str()?.to_owned(),
        })
    }

    pub fn write(&self, v: &mut Value) {
        for (k, value) in [
            ("image", json!(self.image.encoded())),
            ("bounds", json!(self.image.bounds)),
            ("crs", json!("EPSG:28992")),
            ("rd_origin", json!(self.rd_origin)),
            ("rd_unit", json!("metre")),
            ("source", json!(self.source)),
        ] {
            v[k] = value;
        }
    }
}

/// A separate canvas layer keeps vector annotations above the image batch.
pub struct Backdrop<F>(pub F);

impl<Message, F: Fn(&mut canvas::Frame, Rectangle)> canvas::Program<Message> for Backdrop<F> {
    type State = ();

    fn draw(&self, _: &(), renderer: &iced::Renderer, _: &iced::Theme, bounds: Rectangle, _: iced::mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("Backdrop");
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        (self.0)(&mut frame, bounds);
        vec![frame.into_geometry()]
    }
}
