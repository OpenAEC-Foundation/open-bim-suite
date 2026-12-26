//! The container of the file: its items and groups, and the records read from them with their
//! associations.

use super::*;

pub(super) fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

pub(super) fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

pub(super) fn i32_at(b: &[u8], at: usize) -> Option<i32> {
    u32_at(b, at).map(|v| v as i32)
}

pub(super) fn f64_at(b: &[u8], at: usize) -> Option<f64> {
    Some(f64::from_le_bytes(b.get(at..at.checked_add(8)?)?.try_into().ok()?))
}

pub(super) fn guid_at(b: &[u8], at: usize) -> Option<Guid> {
    b.get(at..at.checked_add(16)?)?.try_into().ok()
}

/// `n` bytes at `at`, when they are all there.
pub(super) fn bytes_at(b: &[u8], at: usize, n: usize) -> Option<&[u8]> {
    b.get(at..at.checked_add(n)?)
}

pub(super) fn hex(g: &Guid) -> String {
    g.iter().map(|b| format!("{b:02x}")).collect()
}

/// An element record (wall, slab, column or beam): its identity, story and data.
pub(super) struct Record {
    pub(super) guid: Guid,
    pub(super) story: Option<Guid>,
    /// Walls and columns: the link object of a top linked to a story (§8.3, §8.5).
    pub(super) top_link: Option<Guid>,
    /// Columns and beams: the segment that leads to the cross-section (§8.7).
    pub(super) segment: Option<Guid>,
    /// Walls: their windows and doors (§8.9); railings: their segments (§8.15).
    pub(super) openings: Vec<Guid>,
    /// Meshes: their triangulation cache (§8.11); morphs: their body (§8.16.3); stairs: their
    /// scheme (§8.14); railings: their cache with the bounding box (§8.15).
    pub(super) cache: Option<Guid>,
    pub(super) data: Vec<u8>,
}

/// §8.7: the cross-section of a column or beam.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Section {
    /// Width b and depth d (of a beam: its height).
    Rect(f64, f64),
    /// Diameters b and d.
    Round(f64, f64),
    /// An own 2D profile (§8.13): the profile object it refers to.
    Profile(Option<Guid>),
    /// Data that does not read as a section.
    Unreadable,
}

/// §8.7: a rectangular or round section: b and d at 40 (data[0] = 0x82) or 52 (0x83), both
/// between 0 and 50 m.
pub(super) fn section(class: Guid, data: &[u8]) -> Section {
    let at = match data.first() {
        Some(0x82) => 40,
        Some(0x83) => 52,
        _ => return Section::Unreadable,
    };
    let (Some(b), Some(d)) = (f64_at(data, at), f64_at(data, at + 8)) else { return Section::Unreadable };
    let size = 0.0..50.0;
    if !(size.contains(&b) && size.contains(&d) && b > 0.0 && d > 0.0) {
        return Section::Unreadable;
    }
    if class == SECTION_ROUND {
        Section::Round(b, d)
    } else {
        Section::Rect(b, d)
    }
}

/// What the reader keeps of the file: the records of the classes it uses.
#[derive(Default)]
pub(super) struct Records {
    /// Story: name and index (0 the ground floor, negative below).
    pub(super) stories: HashMap<Guid, (String, i16)>,
    /// Story levels: the targets of their 0x12 associations and the elevation (m).
    pub(super) levels: Vec<(Vec<Guid>, f64)>,
    /// Link objects (§8.3): the targets of their story association.
    pub(super) top_links: HashMap<Guid, Vec<Guid>>,
    pub(super) walls: Vec<Record>,
    pub(super) slabs: Vec<Record>,
    pub(super) columns: Vec<Record>,
    pub(super) beams: Vec<Record>,
    pub(super) roofs: Vec<Record>,
    /// Windows and doors (§8.9): whether a door, and the data.
    pub(super) openings: HashMap<Guid, (bool, Vec<u8>)>,
    /// Column and beam segments (§8.7): the first target of their section association.
    pub(super) segments: HashMap<Guid, Option<Guid>>,
    pub(super) sections: HashMap<Guid, Section>,
    /// Elements skipped before conversion: data larger than [`MAX_ELEMENT_DATA`].
    pub(super) walls_too_large: usize,
    pub(super) slabs_too_large: usize,
    pub(super) columns_too_large: usize,
    pub(super) beams_too_large: usize,
    pub(super) roofs_too_large: usize,
    /// Placed library objects (§8.10): those with a story association; the others are 2D symbols.
    pub(super) objects: Vec<ObjectRecord>,
    pub(super) objects_too_large: usize,
    /// Meshes (§8.11) and zones (§8.12).
    pub(super) meshes: Vec<Record>,
    pub(super) zones: Vec<Record>,
    pub(super) meshes_too_large: usize,
    pub(super) zones_too_large: usize,
    /// Triangulation caches of meshes, read as they come (`None`: one that does not read).
    pub(super) mesh_caches: HashMap<Guid, Option<MeshCache>>,
    /// Profile objects (§8.13), read as they come (`None`: a header that does not read).
    pub(super) profiles: HashMap<Guid, Option<ProfileShape>>,
    /// Morphs (§8.16.3) and their bodies, read as they come (`None`: one that does not read);
    /// several morphs may share a body.
    pub(super) morphs: Vec<Record>,
    pub(super) morphs_too_large: usize,
    pub(super) bodies: HashMap<Guid, Option<Body>>,
    /// Stairs (§8.14) and their schemes, read as they come (`None`: one that does not read).
    pub(super) stairs: Vec<Record>,
    pub(super) stairs_too_large: usize,
    pub(super) schemes: HashMap<Guid, Option<StairScheme>>,
    /// Railings (§8.15); their segments (the cache each refers to), the segment caches (`None`:
    /// one that does not read) and the railing caches (the bounding box).
    pub(super) railings: Vec<Record>,
    pub(super) railings_too_large: usize,
    pub(super) railing_segments: HashMap<Guid, Option<Guid>>,
    pub(super) segment_caches: HashMap<Guid, Option<SegmentLines>>,
    pub(super) railing_boxes: HashMap<Guid, Option<[f64; 6]>>,
    /// §8.10, by identity, only what the objects need (a parameter block runs to ~80 kB, and a
    /// large project has thousands): of an outline cache its bounds (when they read) and its
    /// (x, y) bytes; of a library reference its parameter block and name; of a parameter block
    /// its ZZYZX.
    pub(super) outlines: HashMap<Guid, Outline>,
    pub(super) libraries: HashMap<Guid, (Option<Guid>, Option<String>)>,
    pub(super) parameters: HashMap<Guid, ObjectParameters>,
    pub(super) part_keys: HashMap<Guid, gdl::Key>,
    pub(super) mappings: HashMap<Guid, gdl::Matrix>,
    pub(super) scripts: HashMap<gdl::Key, Body>,
    pub(super) script_bytes: usize,
    /// Layouts: their name, number and master layout.
    pub(super) layouts: Vec<Layout>,
    /// What is drawn on layouts and masters, by the layout or master it names.
    pub(super) layout_parts: Vec<(Guid, LayoutPart)>,
    /// The sources of drawings (the view each shows) and the names of views.
    pub(super) drawing_views: HashMap<Guid, Guid>,
    pub(super) view_names: HashMap<Guid, String>,
    /// Blocks of the classes above whose payload could not be decoded, blocks larger than
    /// [`MAX_BLOCK`] and group chunks that did not decompress.
    pub(super) damaged: usize,
}

/// A placed library object (§8.10).
pub(super) struct ObjectRecord {
    pub(super) guid: Guid,
    pub(super) story: Guid,
    /// The 2D outline cache and the library reference, the first target of each association.
    pub(super) outline: Option<Guid>,
    pub(super) library: Option<Guid>,
    pub(super) data: Vec<u8>,
}

/// §8.10: what the reader keeps of an outline cache.
pub(super) struct Outline {
    /// xmin, xmax, ymin, ymax, when they read.
    pub(super) bounds: Option<[f64; 4]>,
    /// The object's (x, y), as bytes to find in the object's data.
    pub(super) xy: [u8; 16],
}

/// Reads the file as a stream, in one pass: projects run to hundreds of MB, mostly library content.
pub(super) fn read_source(source: &Source) -> Result<Records, String> {
    match source {
        Source::File(path) => {
            let file = std::fs::File::open(path).map_err(|e| format!("Cannot read {}: {e}", source.name()))?;
            read(BufReader::with_capacity(1 << 20, file), source.len())
        }
        Source::Bytes { data, .. } => read(Cursor::new(data.as_slice()), data.len() as u64),
    }
}

pub(super) fn read_exact(r: &mut impl Read, buf: &mut [u8], at: u64) -> Result<(), String> {
    r.read_exact(buf).map_err(|e| format!("Archicad: cannot read at offset {at}: {e}"))
}

pub(super) fn skip(r: &mut impl Read, n: u64, at: u64) -> Result<(), String> {
    let skipped = std::io::copy(&mut r.by_ref().take(n), &mut std::io::sink()).map_err(|e| format!("Archicad: cannot read at offset {at}: {e}"))?;
    if skipped == n {
        Ok(())
    } else {
        Err(format!("Archicad: the file ends inside the item at offset {at}"))
    }
}

/// §1–§2: the signature, then the items of the outer layer up to the end of the file.
pub(super) fn read(mut r: impl Read, len: u64) -> Result<Records, String> {
    let mut head = [0u8; 32];
    if r.read_exact(&mut head).is_err() || &head[..8] != SIGNATURE {
        // §10: before Archicad 17 the files were of another format
        return Err(if [b"MM", b"WW", b"mm"].iter().any(|s| head.starts_with(*s)) {
            "Archicad: files from before Archicad 17 are not supported".into()
        } else {
            "Archicad: not an Archicad project or archive (no ROF FDB signature)".into()
        });
    }
    let mut records = Records::default();
    let mut o = 32u64;
    let mut item = [0u8; 16];
    while len - o >= 16 {
        read_exact(&mut r, &mut item, o)?;
        if item[..2] == *b"BL" {
            let size = block_size(&item, o)?;
            if size > len - o {
                return Err(format!("Archicad: the block at offset {o} runs past the end of the file"));
            }
            if wanted(&item) && size <= MAX_BLOCK {
                let mut block = vec![0u8; size as usize];
                block[..16].copy_from_slice(&item);
                read_exact(&mut r, &mut block[16..], o)?;
                records.block(&block);
            } else {
                records.damaged += usize::from(wanted(&item));
                skip(&mut r, size - 16, o)?;
            }
            o += size;
        } else if item == [0; 16] {
            o += 16;
        } else if item == GROUP {
            o = read_group(&mut r, o + 16, len, &mut records)?;
        } else {
            return Err(format!("Archicad: unknown item at offset {o}"));
        }
    }
    Ok(records)
}

/// The length of a block from its first 16 bytes (§3).
pub(super) fn block_size(item: &[u8], at: u64) -> Result<u64, String> {
    match u32_at(item, 2) {
        Some(0) | None => Err(format!("Archicad: block without length at offset {at}")),
        Some(units) => Ok(u64::from(units) * 16),
    }
}

/// Whether a block may hold a record the reader uses: not free, and with a payload (§3).
pub(super) fn wanted(item: &[u8]) -> bool {
    u16_at(item, 6) != Some(FREE_BLOCK) && matches!(item[10], 0x84..=0x86)
}

/// §2.1: a compressed group, from just after its magic; returns the offset after it. The group is
/// decompressed chunk by chunk and each block handled once it is complete.
pub(super) fn read_group(r: &mut impl Read, mut o: u64, len: u64, records: &mut Records) -> Result<u64, String> {
    let start = o - 16;
    let mut head = [0u8; 16];
    read_exact(r, &mut head, o)?;
    o += 16;
    let decoded = u64::from_le_bytes(head[..8].try_into().unwrap());
    let chunks = u64::from_le_bytes(head[8..].try_into().unwrap());
    let mut stream = GroupStream { size: decoded, ..GroupStream::default() };
    let mut damaged = false;
    for _ in 0..chunks {
        let mut n = [0u8; 4];
        read_exact(r, &mut n, o)?;
        o += 4;
        let n = u64::from(u32::from_le_bytes(n));
        if n > len.saturating_sub(o) {
            return Err(format!("Archicad: the group at offset {start} runs past the end of the file"));
        }
        if damaged || n > u64::from(MAX_GROUP_CHUNK) {
            records.damaged += usize::from(!damaged);
            damaged = true;
            skip(r, n, o)?;
            o += n;
            continue;
        }
        let mut chunk = vec![0u8; n as usize];
        read_exact(r, &mut chunk, o)?;
        o += n;
        // a damaged chunk breaks the rest of its group, not the file
        match quicklz::decompress(&mut Cursor::new(&chunk[..]), MAX_GROUP_CHUNK) {
            Ok(out) => stream.feed(&out, records).map_err(|e| format!("{e} (group at offset {start})"))?,
            Err(_) => {
                damaged = true;
                records.damaged += 1;
            }
        }
    }
    let mut pad = [0u8; 2];
    read_exact(r, &mut pad, o)?;
    o += 2;
    let pad = u64::from(u16::from_le_bytes(pad));
    if pad > len.saturating_sub(o) {
        return Err(format!("Archicad: the group at offset {start} runs past the end of the file"));
    }
    skip(r, pad, o)?;
    Ok(o + pad)
}

/// The decompressed bytes of a group, parsed into blocks as they come in (§2.1): only the part of
/// a block not yet complete is kept.
#[derive(Default)]
pub(super) struct GroupStream {
    /// The decoded size of the group.
    pub(super) size: u64,
    /// Decoded bytes handled so far (items done, plus the start of `buf`).
    pub(super) done: u64,
    pub(super) buf: Vec<u8>,
    /// Bytes of a block that is not needed, still to come.
    pub(super) skip: u64,
}

impl GroupStream {
    pub(super) fn feed(&mut self, bytes: &[u8], records: &mut Records) -> Result<(), String> {
        self.buf.extend_from_slice(bytes);
        let mut at = 0usize;
        loop {
            if self.skip > 0 {
                let k = self.skip.min((self.buf.len() - at) as u64);
                at += k as usize;
                self.done += k;
                self.skip -= k;
                if self.skip > 0 {
                    break;
                }
            }
            let item = &self.buf[at..];
            if item.len() < 16 {
                break;
            }
            if item[..2] == *b"BL" {
                let size = block_size(item, self.done)?;
                if size > self.size - self.done.min(self.size) {
                    return Err(format!("Archicad: block at {} runs past the end of its group", self.done));
                }
                // not needed, or too large to keep: let it stream past
                if !wanted(item) || size > MAX_BLOCK {
                    records.damaged += usize::from(wanted(item));
                    self.skip = size;
                    continue;
                }
                if (item.len() as u64) < size {
                    break;
                }
                records.block(&item[..size as usize]);
                at += size as usize;
                self.done += size;
            } else if item[..16] == [0; 16] {
                at += 16;
                self.done += 16;
            } else {
                return Err(format!("Archicad: unknown item at {} in a compressed group", self.done));
            }
        }
        self.buf.drain(..at);
        Ok(())
    }
}

impl Records {
    /// §3–§4: one block, kept when it is a record of a class the reader uses.
    pub(super) fn block(&mut self, b: &[u8]) {
        let Some(object) = guid_at(b, 11) else { return };
        let classes = [
            MESH, MESH_CACHE, ZONE, PROFILE, MORPH, MORPH_BODY, STAIR, STAIR_SCHEME, RAILING, RAILING_SEGMENT, SEGMENT_CACHE, RAILING_CACHE,
            WALL, SLAB, STORY, STORY_LEVEL, LINK, COLUMN, BEAM, ROOF, WINDOW, DOOR, OBJECT, OUTLINE, LIBRARY, PARAMETERS, COLUMN_SEGMENT,
            BEAM_SEGMENT, SECTION_RECT, SECTION_ROUND, SECTION_PROFILE, LAYOUT, LINE_2D, POLYLINE_2D, TEXT_2D, DRAWING,
            DRAWING_SOURCE, VIEW, EMBEDDED_PART, ARCHIVE_PART,
        ];
        match payload(b, |class| classes.contains(class)) {
            Payload::Data(p) => self.record(object, &p),
            Payload::Damaged => self.damaged += 1,
            Payload::Other => {}
        }
    }

    /// §4: an object record of a class the reader uses.
    pub(super) fn record(&mut self, object: Guid, p: &[u8]) {
        let Some((class, data, assoc)) = record_parts(p) else { return };
        let links = links(assoc);
        match class {
            OBJECT => {
                // §8.10: placed objects have a story; the others are 2D symbols and not counted
                let Some(story) = links.iter().find(|l| l.0 == 0x12 && l.1 == ON_STORY).map(|l| l.2) else { return };
                if data.len() > MAX_ELEMENT_DATA {
                    self.objects_too_large += 1;
                    return;
                }
                let first = |assoc: Guid| links.iter().find(|l| l.1 == assoc).map(|l| l.2);
                let (outline, library) = (first(OBJECT_OUTLINE), first(OBJECT_LIBRARY));
                self.objects.push(ObjectRecord { guid: object, story, outline, library, data: data.to_vec() });
            }
            WALL | SLAB | COLUMN | BEAM | ROOF | MESH | ZONE | MORPH | STAIR | RAILING => {
                let first = |assoc: Guid, op: &[u8]| links.iter().find(|l| op.contains(&l.0) && l.1 == assoc).map(|l| l.2);
                let story = first(ON_STORY, &[0x12]);
                let (top_link, segment) = match class {
                    WALL => (first(TOP_LINK, &[0x11, 0x12]), None),
                    COLUMN => (first(COLUMN_TOP_LINK, &[0x11, 0x12]), first(COLUMN_SEGMENT_LINK, &[0x11, 0x12])),
                    BEAM => (None, first(BEAM_SEGMENT_LINK, &[0x11, 0x12])),
                    ZONE => (first(ZONE_TOP_LINK, &[0x11, 0x12]), None),
                    _ => (None, None),
                };
                let cache = match class {
                    MESH => first(MESH_CACHE_LINK, &[0x11, 0x12]),
                    MORPH => first(MORPH_BODY_LINK, &[0x11, 0x12]),
                    STAIR => first(STAIR_SCHEME_LINK, &[0x11, 0x12]),
                    RAILING => first(RAILING_CACHE_LINK, &[0x11, 0x12]),
                    _ => None,
                };
                let (list, too_large) = match class {
                    WALL => (&mut self.walls, &mut self.walls_too_large),
                    SLAB => (&mut self.slabs, &mut self.slabs_too_large),
                    COLUMN => (&mut self.columns, &mut self.columns_too_large),
                    BEAM => (&mut self.beams, &mut self.beams_too_large),
                    MESH => (&mut self.meshes, &mut self.meshes_too_large),
                    ZONE => (&mut self.zones, &mut self.zones_too_large),
                    MORPH => (&mut self.morphs, &mut self.morphs_too_large),
                    STAIR => (&mut self.stairs, &mut self.stairs_too_large),
                    RAILING => (&mut self.railings, &mut self.railings_too_large),
                    _ => (&mut self.roofs, &mut self.roofs_too_large),
                };
                if data.len() > MAX_ELEMENT_DATA {
                    *too_large += 1;
                    return;
                }
                // §8.9: the windows and doors of a wall, any op, every target
                let openings = match class {
                    WALL => links.iter().filter(|l| l.1 == WALL_WINDOWS || l.1 == WALL_DOORS).map(|l| l.2).collect(),
                    // §8.15: the segments of a railing, in order along it (an item with n targets)
                    RAILING => links.iter().filter(|l| (l.0 == 0x01 || l.0 == 0x02) && l.1 == RAILING_SEGMENTS).map(|l| l.2).collect(),
                    _ => Vec::new(),
                };
                list.push(Record { guid: object, story, top_link, segment, openings, cache, data: data.to_vec() });
            }
            MESH_CACHE => {
                self.mesh_caches.insert(object, mesh_cache(data));
            }
            WINDOW | DOOR => {
                if data.len() <= MAX_ELEMENT_DATA {
                    self.openings.insert(object, (class == DOOR, data.to_vec()));
                }
            }
            COLUMN_SEGMENT | BEAM_SEGMENT => {
                // §8.7: the first target; the op is not given, any is taken
                self.segments.insert(object, links.iter().find(|l| l.1 == SECTION_LINK).map(|l| l.2));
            }
            SECTION_RECT | SECTION_ROUND => {
                self.sections.insert(object, section(class, data));
            }
            SECTION_PROFILE => {
                // §8.13: the profile object, the first target
                let profile = links.iter().find(|l| (l.0 == 0x11 || l.0 == 0x12) && l.1 == PROFILE_LINK).map(|l| l.2);
                self.sections.insert(object, Section::Profile(profile));
            }
            STAIR_SCHEME => {
                self.schemes.insert(object, stair_scheme(data));
            }
            RAILING_SEGMENT => {
                self.railing_segments.insert(object, links.iter().find(|l| (l.0 == 0x11 || l.0 == 0x12) && l.1 == SEGMENT_CACHE_LINK).map(|l| l.2));
            }
            SEGMENT_CACHE => {
                self.segment_caches.insert(object, segment_lines(data));
            }
            RAILING_CACHE => {
                self.railing_boxes.insert(object, railing_box(data));
            }
            MORPH_BODY => {
                // the cap of the other elements (the largest body in the samples: 290 kB); a larger
                // one counts as a morph without a body that reads
                let body = if data.len() <= MAX_ELEMENT_DATA { morph_body(data) } else { None };
                self.bodies.insert(object, body);
            }
            PROFILE => {
                if data.len() <= MAX_ELEMENT_DATA {
                    self.profiles.insert(object, profile_shape(data));
                }
            }
            LAYOUT => {
                // 20 bytes, the name, 2 bytes, the number; its master layout 50 bytes from the end
                let Some((name, after)) = text_at(data, 20) else { return };
                let number = text_at(data, after + 2).map_or(String::new(), |(number, _)| number);
                let master = data.len().checked_sub(50).and_then(|at| guid_at(data, at));
                self.layouts.push(Layout { guid: object, name, number, master });
            }
            LINE_2D | POLYLINE_2D | TEXT_2D | DRAWING => {
                // only what is drawn on a layout or a master: the same classes draw on the plans
                let Some(on) = links.iter().find(|l| l.0 == 0x12 && l.1 == ON_LAYOUT).map(|l| l.2) else { return };
                if data.len() > MAX_ELEMENT_DATA || self.layout_parts.len() >= MAX_LAYOUT_PARTS {
                    return;
                }
                let part = match class {
                    LINE_2D => layout_line(data),
                    POLYLINE_2D => find_polygon(data).filter(|p| p.contours.iter().flatten().flatten().all(on_paper)).map(|p| LayoutPart::Outline(p.contours)).or_else(|| layout_box(data)),
                    TEXT_2D => layout_text(data),
                    _ => find_polygon(data).filter(|p| p.contours.iter().flatten().flatten().all(on_paper)).map(|p| LayoutPart::Drawing { outline: p.contours, source: links.iter().find(|l| l.1 == DRAWING_SOURCE_LINK).map(|l| l.2) }),
                };
                if let Some(part) = part {
                    self.layout_parts.push((on, part));
                }
            }
            DRAWING_SOURCE => {
                if let Some(view) = links.iter().find(|l| l.1 == SOURCE_VIEW_LINK).map(|l| l.2) {
                    self.drawing_views.insert(object, view);
                }
            }
            VIEW => {
                if let Some((name, _)) = text_at(data, 31) {
                    self.view_names.insert(object, name);
                }
            }
            STORY => {
                // §6: 10 bytes, u32 n, n UTF-16LE units of name, i16 index
                let Some(n) = u32_at(data, 10).map(|n| n as usize) else { return };
                let Some(name) = n.checked_mul(2).and_then(|b| data.get(14..14 + b)) else { return };
                let Some(index) = u16_at(data, 14 + 2 * n).map(|i| i as i16) else { return };
                let units: Vec<u16> = name.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                self.stories.insert(object, (String::from_utf16_lossy(&units), index));
            }
            // §8.10: only what the objects need, not the records themselves
            OUTLINE => {
                if let Some(xy) = data.get(75..91).and_then(|xy| xy.try_into().ok()) {
                    self.outlines.insert(object, Outline { bounds: object_outline(data), xy });
                }
            }
            EMBEDDED_PART | ARCHIVE_PART => {
                if let Some((key, text)) = gdl::script(data) {
                    if self.script_bytes + text.len() <= 32 << 20 && !self.scripts.contains_key(&key) {
                        if let Some(body) = gdl::parse(text) {
                            self.script_bytes += text.len();
                            self.scripts.insert(key, body);
                        }
                    }
                }
            }
            LIBRARY => {
                if let Some(key) = data.get(12..44).and_then(|b| b.try_into().ok()) {
                    self.part_keys.insert(object, key);
                }
                let parameters = links.iter().find(|l| l.1 == LIBRARY_PARAMETERS).map(|l| l.2);
                self.libraries.insert(object, (parameters, library_name(data)));
            }
            PARAMETERS => {
                if let Some(m) = gdl::mapping(data) {
                    self.mappings.insert(object, m);
                }
                self.parameters.insert(object, object_parameters(data));
            }
            LINK => {
                // §8.3: the op of this association is not given; any is taken (also below)
                let targets = links.iter().filter(|l| l.1 == LINK_STORY).map(|l| l.2).collect();
                self.top_links.insert(object, targets);
            }
            _ => {
                // §6: the level is the last f64 of the data; the story is a 0x12 target
                let Some(z) = data.len().checked_sub(8).and_then(|at| f64_at(data, at)).filter(|z| z.is_finite()) else { return };
                self.levels.push((links.into_iter().filter(|l| l.0 == 0x12).map(|l| l.2).collect(), z));
            }
        }
    }
}
