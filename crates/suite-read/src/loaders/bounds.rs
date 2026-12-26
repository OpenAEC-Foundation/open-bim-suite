//! The limits a damaged or hostile file runs into in every reader: how large something packed may
//! become, and how often parts may be placed. A real file stays far below them.

use std::io::Read;

/// What is unpacked at once.
const BLOCK: usize = 1 << 20;

/// Something packed may become this much larger than it is in the file ...
const RATIO: u64 = 250;
/// ... once it is larger than this: text that repeats itself packs well.
const FREELY: u64 = if cfg!(test) { 16 << 20 } else { 256 << 20 };

/// Unpacks `reader`, which takes its bytes from `packed` bytes of the file. The error is in words,
/// with `what` in front.
pub(super) fn unpack(reader: impl Read, packed: u64, what: &str) -> Result<Vec<u8>, String> {
    unpack_at_most(reader, packed, u64::MAX, what)
}

/// As [`unpack`], and no more than `most` bytes.
pub(super) fn unpack_at_most(reader: impl Read, packed: u64, most: u64, what: &str) -> Result<Vec<u8>, String> {
    let mut reader = reader.take(most);
    let allowed = packed.saturating_mul(RATIO).max(FREELY);
    let mut out = Vec::new();
    loop {
        let before = out.len();
        // a vector grows by copying itself into one of twice the size
        if before == out.capacity() || out.capacity() - before < BLOCK {
            let grown = (2 * out.capacity()).max(BLOCK);
            if crate::memory::shortage(grown as u64).is_some() || out.try_reserve_exact(grown - before).is_err() {
                return Err(format!("{what}: not enough free memory to unpack the file"));
            }
        }
        reader.by_ref().take(BLOCK as u64).read_to_end(&mut out).map_err(|e| format!("{what}: cannot unpack the file: {e}"))?;
        if out.len() == before {
            out.shrink_to_fit();
            return Ok(out);
        }
        if out.len() as u64 > allowed {
            return Err(format!("{what}: the file unpacks to far more than a real one does; it is damaged"));
        }
    }
}

/// Unpacks a file of a zip archive.
pub(super) fn unzip<R: Read>(file: zip::read::ZipFile<'_, R>, what: &str) -> Result<Vec<u8>, String> {
    let packed = file.compressed_size();
    unpack(file, packed, what)
}

/// Parts of a text that lie deeper within each other than this no real file has. The parsers call
/// themselves for every step, and a program that runs out of stack is gone.
const DEEPEST: usize = 256;

fn too_deep(what: &str) -> String {
    format!("{what}: the parts of the file lie more than {DEEPEST} deep within each other; it is damaged")
}

/// Refuses an XML text whose elements lie too deep within each other. Asked before it is parsed.
pub(super) fn nesting(text: &str, what: &str) -> Result<(), String> {
    let (mut at, mut depth) = (0, 0usize);
    while let Some(open) = text[at..].find('<') {
        at += open + 1;
        let rest = &text[at..];
        let past = |end: &str| rest.find(end).map_or(text.len(), |k| at + k + end.len());
        if rest.starts_with("!--") {
            at = past("-->");
        } else if rest.starts_with("![CDATA[") {
            at = past("]]>");
        } else if rest.starts_with(['!', '?']) {
            at = past(">");
        } else if rest.starts_with('/') {
            depth = depth.saturating_sub(1);
        } else {
            // the end of the tag: a > within a value is not
            let (mut quote, mut last) = (None, 0);
            let end = rest.bytes().position(|b| {
                match quote {
                    Some(q) => quote = Some(q).filter(|q| *q != b),
                    None if matches!(b, b'"' | b'\'') => quote = Some(b),
                    None if b == b'>' => return true,
                    None => last = b,
                }
                false
            });
            at += end.unwrap_or(rest.len());
            depth += usize::from(last != b'/');
            if depth > DEEPEST {
                return Err(too_deep(what));
            }
        }
    }
    Ok(())
}

/// As [`nesting`], of a text with braces and brackets (USDA).
pub(super) fn braces(text: &[u8], what: &str) -> Result<(), String> {
    let (mut at, mut depth) = (0, 0usize);
    while let Some(&b) = text.get(at) {
        at += 1;
        // past the end of what is quoted, or of a remark
        let mut skip = |end: u8| while let Some(&b) = text.get(at) {
            at += if b == b'\\' && end != b'\n' { 2 } else { 1 };
            if b == end {
                break;
            }
        };
        match b {
            b'"' | b'\'' => skip(b),
            b'#' => skip(b'\n'),
            b'{' | b'[' | b'(' => depth += 1,
            b'}' | b']' | b')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth > DEEPEST {
            return Err(too_deep(what));
        }
    }
    Ok(())
}

/// Counts what a file places: a part that holds a part twice, which holds another twice, is a
/// billion parts after thirty steps, and a part that holds itself never ends.
#[derive(Default)]
pub(super) struct Placed {
    parts: usize,
    triangles: usize,
    refused: bool,
}

const MOST_PARTS: usize = if cfg!(test) { 200_000 } else { 5_000_000 };
const MOST_TRIANGLES: usize = if cfg!(test) { 2_000_000 } else { 150_000_000 };

impl Placed {
    /// One more part; false when there have been too many.
    #[must_use]
    pub fn part(&mut self) -> bool {
        self.parts += 1;
        self.refused |= self.parts > MOST_PARTS;
        !self.refused
    }

    /// `n` more triangles; false when there are too many, or no memory for them.
    #[must_use]
    pub fn triangles(&mut self, n: usize) -> bool {
        self.triangles = self.triangles.saturating_add(n);
        self.refused |= self.triangles > MOST_TRIANGLES || crate::memory::shortage(crate::memory::mesh_bytes(n as u64)).is_some();
        !self.refused
    }

    /// Whether so many parts and triangles, counted beforehand, can be shown.
    pub fn fits(parts: u64, triangles: u64) -> bool {
        parts <= MOST_PARTS as u64 && triangles <= MOST_TRIANGLES as u64
    }

    /// Whether the file placed more than fits: what was made of it is not whole.
    pub fn too_many(&self) -> bool {
        self.refused
    }

    /// What is said then.
    pub fn refusal(what: &str) -> String {
        format!("{what}: the file places its parts more often than can be shown; it is damaged, or its parts hold each other")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gzip(data: &[u8]) -> Vec<u8> {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        std::io::Write::write_all(&mut gz, data).unwrap();
        gz.finish().unwrap()
    }

    #[test]
    fn what_is_packed_comes_out_whole_and_what_grows_without_end_is_refused() {
        let text: Vec<u8> = (0..3_000_000u32).flat_map(u32::to_le_bytes).collect();
        let packed = gzip(&text);
        assert!(unpack(flate2::read::GzDecoder::new(&packed[..]), packed.len() as u64, "X").unwrap() == text);
        assert_eq!(unpack_at_most(&text[..], 1, 10, "X").unwrap(), &text[..10]);
        // 40 MB of zeros in 40 KB
        let bomb = gzip(&vec![0; 40 << 20]);
        let why = unpack(flate2::read::GzDecoder::new(&bomb[..]), bomb.len() as u64, "X").unwrap_err();
        assert!(why.starts_with("X: ") && why.contains("far more"), "{why}");
    }

    #[test]
    fn parts_too_deep_within_each_other_are_refused_and_no_others() {
        let deep = |n: usize| format!("<?xml version=\"1.0\"?><!-- <a><a> --><r>{}<b c='/>'><![CDATA[<a><a>]]></b>{}</r>", "<a x=\"1>0\">".repeat(n), "</a>".repeat(n));
        assert!(nesting(&deep(DEEPEST - 2), "X").is_ok());
        assert!(nesting(&deep(DEEPEST), "X").unwrap_err().starts_with("X: "));
        assert!(nesting(&format!("<r>{}</r>", "<a/><b x=\"/\" /><c></c>".repeat(1000)), "X").is_ok());
        assert!(nesting("<", "X").is_ok() && nesting("<a", "X").is_ok() && nesting("<!--", "X").is_ok());
        let deep = |n: usize| format!("#usda 1.0 {{{{\n{}\"{{[(\\\"{{\"{}", "def \"a\" {".repeat(n), "}".repeat(n));
        assert!(braces(deep(DEEPEST).as_bytes(), "X").is_ok() && braces(deep(DEEPEST + 1).as_bytes(), "X").is_err());
        assert!(braces(b"\"", "X").is_ok() && braces(b"'\\", "X").is_ok());
    }
}
