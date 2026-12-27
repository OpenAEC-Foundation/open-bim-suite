//! The text of an XML file in the encoding it is written in: UTF-8, UTF-16 (by its first bytes)
//! or, where its first line says so, one byte a letter (ISO 8859-1, Windows 1252).

use std::borrow::Cow;

/// The letters of Windows 1252 from 0x80 on where it differs from ISO 8859-1.
const WINDOWS: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

pub(super) fn text<'a>(data: &'a [u8], format: &str) -> Result<Cow<'a, str>, String> {
    if let Some(wide) = data.strip_prefix(b"\xff\xfe").map(|d| (d, false)).or_else(|| data.strip_prefix(b"\xfe\xff").map(|d| (d, true))) {
        let units: Vec<u16> = wide.0.chunks_exact(2).map(|b| if wide.1 { u16::from_be_bytes([b[0], b[1]]) } else { u16::from_le_bytes([b[0], b[1]]) }).collect();
        return Ok(Cow::Owned(String::from_utf16_lossy(&units)));
    }
    let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
    let why = match std::str::from_utf8(data) {
        Ok(text) => return Ok(Cow::Borrowed(text)),
        Err(why) => why,
    };
    // the declaration itself is plain letters in each of these
    let head = String::from_utf8_lossy(&data[..data.len().min(200)]).to_ascii_lowercase();
    let head = head.split("?>").next().unwrap_or_default();
    if ["iso-8859-1", "latin1", "windows-1252", "cp1252", "us-ascii"].iter().any(|name| head.contains(name)) {
        return Ok(Cow::Owned(data.iter().map(|&b| if (0x80..0xa0).contains(&b) { WINDOWS[usize::from(b - 0x80)] } else { char::from(b) }).collect()));
    }
    Err(format!("{format}: the file is not UTF-8 XML (byte {} is not)", why.valid_up_to()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_xml_file_is_read_in_the_encoding_it_says() {
        let words = "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><a b=\"Zoë – 5 m²\"/>";
        assert_eq!(text(words.as_bytes(), "XML").unwrap(), words);
        assert_eq!(text(format!("\u{feff}{words}").as_bytes(), "XML").unwrap(), words);
        // a byte a letter: the dash is one of Windows
        let bytes: Vec<u8> = words.chars().map(|c| if c == '–' { 0x96 } else { c as u8 }).collect();
        assert_eq!(text(&bytes, "XML").unwrap(), words);
        for big in [false, true] {
            let mut wide = if big { vec![0xfe, 0xff] } else { vec![0xff, 0xfe] };
            wide.extend(words.encode_utf16().flat_map(|u| if big { u.to_be_bytes() } else { u.to_le_bytes() }));
            assert_eq!(text(&wide, "XML").unwrap(), words);
        }
        // one that says nothing and is not UTF-8 is refused, not guessed
        assert!(text(b"<a b=\"\xeb\"/>", "XML").unwrap_err().contains("XML: the file is not UTF-8"));
    }
}
