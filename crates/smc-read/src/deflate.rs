//! Parallel inflation for the single large entry in a coordination archive.
//! Keep the object stream ordered and verify the checksum before publication.
use crate::stream::{Data, Preview};
use rapidgzip_core::{Decoder, Format, ReadAt};
use std::io::{self, Read};

struct Window<R> {
    source: R,
    start: u64,
    length: u64,
}

impl<R: ReadAt> ReadAt for Window<R> {
    fn len(&self) -> io::Result<u64> {
        Ok(self.length)
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.length.saturating_sub(offset).min(buf.len() as u64) as usize;
        if n == 0 {
            return Ok(0);
        }
        self.source.read_at(self.start + offset, &mut buf[..n])
    }
}

struct Checked<R> {
    reader: R,
    crc: crc32fast::Hasher,
}

impl<R: Read> Read for Checked<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.reader.read(buf)?;
        self.crc.update(&buf[..n]);
        Ok(n)
    }
}

pub struct Entry {
    pub start: u64,
    pub compressed: u64,
    pub size: u64,
    pub crc32: u32,
}

impl Entry {
    pub fn decode<R: ReadAt + 'static>(&self, source: R, workers: usize, preview: Option<Preview>) -> Result<Data, String> {
        let len = source.len().map_err(|e| e.to_string())?;
        if self.start > len || self.compressed > len - self.start {
            return Err("The compressed model extends past the end of the archive".into());
        }
        let bytes = Window {
            source,
            start: self.start,
            length: self.compressed,
        };
        let decoder = Decoder::builder()
            .format(Format::RawDeflate)
            .expected_uncompressed_size(Some(self.size))
            .decoder_threads(workers)
            .build()
            .map_err(|e| e.to_string())?;
        let reader = decoder.reader(bytes).map_err(|e| e.to_string())?;
        let mut input = Checked {
            reader,
            crc: crc32fast::Hasher::new(),
        };
        let data = crate::decode_with_preview(&mut input, preview)?;
        let report = input.reader.finish().map_err(|e| e.to_string())?;
        if report.decompressed_bytes != self.size || data.bytes != self.size || input.crc.finalize() != self.crc32 {
            return Err("The coordination archive failed its size or checksum check".into());
        }
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_deflate_checks_size_offsets_and_crc() {
        let raw = [0xac, 0xed, 0, 5, 0x70];
        // Last uncompressed DEFLATE block, with unrelated data on either side.
        let mut bytes = vec![42, 43, 1, 5, 0, 250, 255];
        bytes.extend(raw);
        bytes.push(44);
        let mut entry = Entry {
            start: 2,
            compressed: 10,
            size: 5,
            crc32: crc32fast::hash(&raw),
        };
        let data = entry.decode(bytes.clone(), 2, None).unwrap();
        assert_eq!(data.tops, [crate::stream::V::Null]);
        entry.crc32 ^= 1;
        assert!(entry.decode(bytes.clone(), 2, None).is_err());
        entry.crc32 ^= 1;
        entry.size = 4;
        assert!(entry.decode(bytes.clone(), 2, None).is_err());
        entry.start = u64::MAX;
        assert!(entry.decode(bytes, 2, None).is_err());
    }
}
