//! The letterhead of an office under the pages of a report: the first page of a PDF, drawn once
//! and used by every page that asks it by the name [`NAME`].

use bim_library::house::Letterhead;
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};

/// What a page calls it by, as a drawing among its resources.
pub(super) const NAME: &str = "Letterhead";

/// A letterhead that reads: its file, its first page and the room it leaves for the text.
pub(super) struct Paper {
    file: Document,
    page: ObjectId,
    /// The left, the top, the width and the height of the room, in points from the top left.
    pub frame: [f64; 4],
}

/// The value of `key` of a page, its own or that of the pages it is among.
fn inherited<'a>(file: &'a Document, page: ObjectId, key: &[u8]) -> Option<&'a Object> {
    let mut at = page;
    // (as deep as a tree of pages goes; one that turns back on itself ends too)
    for _ in 0..32 {
        let node = file.get_dictionary(at).ok()?;
        if let Ok(value) = node.get(key) {
            return Some(file.dereference(value).ok()?.1);
        }
        at = node.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

impl Paper {
    /// `letterhead` when its PDF reads and has a page; one with a password has none.
    pub fn of(letterhead: &Letterhead) -> Option<Self> {
        let bytes = crate::raster::of_data_uri(&letterhead.pdf)?;
        let file = Document::load_mem(&bytes).ok().filter(|file| !file.is_encrypted())?;
        let page = file.page_iter().next()?;
        Some(Self { file, page, frame: letterhead.frame })
    }

    /// `report` with the letterhead for its pages of `size` points; as it is when that fails.
    pub fn under(self, report: Vec<u8>, size: (f64, f64)) -> Vec<u8> {
        self.laid(&report, size).unwrap_or(report)
    }

    fn laid(mut self, report: &[u8], size: (f64, f64)) -> Option<Vec<u8>> {
        let mut out = Document::load_mem(report).ok()?;
        // its numbers go on after those of the report
        let content = self.file.get_page_content(self.page);
        self.file.renumber_objects_with(out.max_id + 1);
        self.page = self.file.page_iter().next()?;
        let resources = inherited(&self.file, self.page, b"Resources").cloned().unwrap_or_else(|| Object::Dictionary(Dictionary::new()));
        let edges: Vec<f64> = inherited(&self.file, self.page, b"MediaBox")?.as_array().ok()?.iter().filter_map(|v| Some(f64::from(self.file.dereference(v).ok()?.1.as_float().ok()?))).collect();
        let [x0, y0, x1, y1] = edges[..] else { return None };
        let (lo, wide, high) = ([x0.min(x1), y0.min(y1)], (x1 - x0).abs(), (y1 - y0).abs());
        if wide < 1.0 || high < 1.0 {
            return None;
        }
        // the page over the whole of the report's page
        let (sx, sy) = (size.0 / wide, size.1 / high);
        let real = |v: f64| Object::Real(v as f32);
        let form = dictionary! {
            "Type" => "XObject",
            "Subtype" => "Form",
            "BBox" => vec![real(lo[0]), real(lo[1]), real(lo[0] + wide), real(lo[1] + high)],
            "Matrix" => vec![real(sx), real(0.0), real(0.0), real(sy), real(-lo[0] * sx), real(-lo[1] * sy)],
            "Resources" => resources,
        };
        out.max_id = self.file.max_id;
        out.objects.append(&mut self.file.objects);
        let mut form = Stream::new(form, content);
        let _ = form.compress();
        let form = out.add_object(form);
        let pages: Vec<ObjectId> = out.page_iter().collect();
        for page in pages {
            let drawings = out.get_dictionary_mut(page).ok()?.get_mut(b"Resources").ok()?.as_dict_mut().ok()?.get_mut(b"XObject").ok()?.as_dict_mut().ok()?;
            drawings.set(NAME, form);
        }
        // the rest of its file: its other pages and what tells of them
        out.prune_objects();
        let mut bytes = Vec::new();
        out.save_to(&mut bytes).ok()?;
        Some(bytes)
    }
}
