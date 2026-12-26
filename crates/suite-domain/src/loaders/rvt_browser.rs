//! Which way of ordering its views a Revit file shows in its project browser.
//!
//! The document itself (stream `Global/Latest`, the graph of its `ADocument`) keeps it: its
//! `BrowserOrganizationTracking` names in `m_currentBrOrgFamilies` the browser organization in
//! use for each kind of list (`BrowserOrganization::m_type`: 0 the views, 1 the sheets, 3 the
//! schedules).

use rvt_core::graph::{Graph, Object, Value};
use rvt_model::FieldValue;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// The name of the browser organization of the views the file is left in; none when the file does
/// not say.
pub(super) fn shown(doc: &rvt_read::Document, path: &Path) -> Option<String> {
    let schema = &doc.object_store()?.schema;
    let tag = schema.tag("BrowserOrganizationTracking")?;
    let latest = rvt_core::strip_inserted(&stream(std::fs::File::open(path).ok()?, "Latest")?);
    let start = latest.windows(3).take(64).position(|w| w == [0x1f, 0x8b, 0x08])?;
    let body = super::bounds::unpack(flate2::read::GzDecoder::new(&latest[start..]), latest.len() as u64, "Revit").ok()?;
    let (graph, _) = Graph::decode_prefix(schema, &body).ok()?;
    let tracking = graph.objects.iter().find_map(|o| within(o, tag))?;
    tracking.get("m_currentBrOrgFamilies")?.as_list()?.iter().find_map(|id| {
        let o = doc.object(u64::try_from(id.element_id()?).ok()?)?;
        let of_views = o.class == "BrowserOrganization" && o.get("m_type").and_then(FieldValue::as_i64) == Some(0);
        of_views.then(|| o.path(&["m_symbolInfo", "m_name"]).and_then(FieldValue::as_str).map(str::to_string)).flatten()
    })
}

/// The object of class `tag` in an object or the values that lie in it.
fn within(o: &Object, tag: u16) -> Option<&Object> {
    fn value(v: &Value, tag: u16) -> Option<&Object> {
        match v {
            Value::Obj(o) => within(o, tag),
            Value::List(list) => list.iter().find_map(|v| value(v, tag)),
            _ => None,
        }
    }
    if o.class == tag { Some(o) } else { o.fields.iter().find_map(|(_, v)| value(v, tag)) }
}

/// The stream called `name` of a compound file, read by itself: a project is hundreds of
/// megabytes. None for one so small that it lies in the file's stream of small ones.
fn stream(mut file: impl Read + Seek, name: &str) -> Option<Vec<u8>> {
    const DIFAT: usize = 109;
    let u32_at = |b: &[u8], at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
    let length = file.seek(SeekFrom::End(0)).ok()?;
    let mut read = |at: u64, size: usize| -> Option<Vec<u8>> {
        let mut out = vec![0; size];
        file.seek(SeekFrom::Start(at)).ok()?;
        file.read_exact(&mut out).ok().map(|()| out)
    };
    let header = read(0, 512)?;
    if header[..8] != [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1] {
        return None;
    }
    let shift = u32::from(u16::from_le_bytes([header[0x1e], header[0x1f]]));
    let size = Some(1usize).filter(|_| (9..=12).contains(&shift))? << shift;
    let sectors = length / size as u64;
    let place = |sector: u32| (u64::from(sector) + 1) * size as u64;
    // where the parts of the table are that says which sector follows which: the first ones in
    // the header, the others in sectors that end with the number of the next
    let mut tables: Vec<u32> = (0..DIFAT).filter_map(|k| u32_at(&header, 0x4c + 4 * k)).collect();
    let mut more = u32_at(&header, 0x44)?;
    while u64::from(more) < sectors && (tables.len() as u64) <= sectors {
        let part = read(place(more), size)?;
        tables.extend((0..size / 4 - 1).filter_map(|k| u32_at(&part, 4 * k)));
        more = u32_at(&part, size - 4)?;
    }
    let mut table: (usize, Vec<u8>) = (usize::MAX, Vec::new());
    let mut chain = |mut sector: u32| -> Option<Vec<u8>> {
        let mut out = Vec::new();
        while u64::from(sector) < sectors {
            // (a chain that goes round is longer than the file)
            if out.len() as u64 > length {
                return None;
            }
            out.extend(read(place(sector), size)?);
            let (part, at) = (sector as usize / (size / 4), sector as usize % (size / 4));
            if table.0 != part {
                table = (part, read(place(*tables.get(part)?), size)?);
            }
            sector = u32_at(&table.1, 4 * at)?;
        }
        Some(out)
    };
    let name: Vec<u8> = name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    let entries = chain(u32_at(&header, 0x30)?)?;
    let entry = entries.chunks_exact(128).find(|e| e[66] == 2 && usize::from(e[64]) == name.len() && e[..64].starts_with(&name))?;
    let bytes = u32_at(entry, 120)?;
    if bytes < u32_at(&header, 0x38)? {
        return None;
    }
    let mut data = chain(u32_at(entry, 116)?)?;
    data.truncate(bytes as usize);
    (data.len() == bytes as usize).then_some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A compound file of sectors of 512 bytes: its table, its directory and a stream of 5000
    /// bytes whose sectors lie in the file from the last to the first.
    #[test]
    fn a_stream_is_found_by_its_name_and_followed_through_its_sectors() {
        const SECTORS: u32 = 10;
        let data: Vec<u8> = (0..5000u32).map(|k| (k * 7) as u8).collect();
        let mut header = vec![0u8; 512];
        header[..8].copy_from_slice(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
        header[0x1e] = 9;
        let mut put = |at: usize, v: u32| header[at..at + 4].copy_from_slice(&v.to_le_bytes());
        put(0x30, 1);
        put(0x38, 4096);
        put(0x44, u32::MAX - 1);
        put(0x4c, 0);
        (1..109).for_each(|k| put(0x4c + 4 * k, u32::MAX));
        // the table (sector 0), the directory (1), then the stream: 11, 10, ... 2
        let end = u32::MAX - 1;
        let mut table = vec![u32::MAX; 128];
        (table[0], table[1], table[2]) = (u32::MAX - 2, end, end);
        (3..SECTORS + 2).for_each(|k| table[k as usize] = k - 1);
        let mut directory = vec![0u8; 512];
        let name: Vec<u8> = "Latest\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
        directory[128..128 + name.len()].copy_from_slice(&name);
        (directory[128 + 64], directory[128 + 66]) = (name.len() as u8, 2);
        directory[128 + 116..128 + 120].copy_from_slice(&(SECTORS + 1).to_le_bytes());
        directory[128 + 120..128 + 124].copy_from_slice(&5000u32.to_le_bytes());
        let mut parts: Vec<Vec<u8>> = data.chunks(512).map(|c| [c, &vec![0; 512 - c.len()][..]].concat()).collect();
        parts.reverse();
        let file = [header, table.iter().flat_map(|v| v.to_le_bytes()).collect(), directory, parts.concat()].concat();
        let of = |file: &[u8], name: &str| stream(std::io::Cursor::new(file.to_vec()), name);
        assert_eq!(of(&file, "Latest").as_deref(), Some(&data[..]));
        assert!(of(&file, "Lates").is_none());
        // a chain that goes round, a file that is cut off
        let mut round = file.clone();
        round[512 + 4 * 2..512 + 4 * 3].copy_from_slice(&11u32.to_le_bytes());
        assert!(of(&round, "Latest").is_none());
        for at in (0..file.len() - 600).step_by(100) {
            assert!(of(&file[..at], "Latest").is_none());
        }
    }

    /// A project with browser organizations (`RVT_DRAWINGS`, read-only; skipped when absent), of
    /// which `RVT_BROWSER` is the one in use.
    #[test]
    fn the_browser_organization_in_use_is_read() {
        let (Some(path), Ok(name)) = (std::env::var_os("RVT_DRAWINGS"), std::env::var("RVT_BROWSER")) else {
            eprintln!("skipped: set RVT_DRAWINGS to a Revit project and RVT_BROWSER to the organization it shows");
            return;
        };
        let doc = rvt_read::Document::open(&path).expect("rvt");
        assert_eq!(shown(&doc, Path::new(&path)), Some(name));
    }
}
