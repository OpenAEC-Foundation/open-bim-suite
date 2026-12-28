//! The one large entry of a coordination file, inflated on several threads at once. The stream
//! is still read in its order; its length and checksum are held to what the zip says of it.

use super::stream::{Data, Preview, Reader};
use rapidgzip_core::{Decoder, Format, ReadAt};
use std::io::{self, Read};

/// A part of a file.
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

/// What is read, with its checksum.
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

/// Where a deflated entry lies in its file, and what the zip says of it.
pub struct Entry {
    pub start: u64,
    pub compressed: u64,
    pub size: u64,
    pub crc32: u32,
}

impl Entry {
    /// Reads the stream of the entry, inflated on `workers` threads.
    pub fn decode<R: ReadAt + 'static>(&self, source: R, workers: usize, preview: Option<Preview>) -> Result<Data, String> {
        let len = source.len().map_err(|e| e.to_string())?;
        if self.start > len || self.compressed > len - self.start {
            return Err("The compressed model runs on past the end of the file".into());
        }
        let decoder = Decoder::builder()
            .format(Format::RawDeflate)
            .expected_uncompressed_size(Some(self.size))
            .decoder_threads(workers)
            .build()
            .map_err(|e| e.to_string())?;
        let reader = decoder.reader(Window { source, start: self.start, length: self.compressed }).map_err(|e| e.to_string())?;
        let mut input = Checked { reader, crc: crc32fast::Hasher::new() };
        let mut stream = Reader::new(&mut input);
        stream.on_elements = preview;
        let data = stream.run()?;
        let report = input.reader.finish().map_err(|e| e.to_string())?;
        if report.decompressed_bytes != self.size || data.bytes != self.size || input.crc.finalize() != self.crc32 {
            return Err("The model in the file is not of the length or checksum the file says".into());
        }
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loaders::smc::stream::V;

    #[test]
    fn an_entry_is_held_to_its_place_length_and_checksum() {
        // a stream of one empty value, in a deflate block as it is, between bytes of others
        let raw = [0xac, 0xed, 0, 5, 0x70];
        let mut bytes = vec![42, 43, 1, 5, 0, 250, 255];
        bytes.extend(raw);
        bytes.push(44);
        let mut entry = Entry { start: 2, compressed: 10, size: 5, crc32: crc32fast::hash(&raw) };
        assert_eq!(entry.decode(bytes.clone(), 2, None).unwrap().tops, [V::Null]);
        entry.crc32 ^= 1;
        assert!(entry.decode(bytes.clone(), 2, None).is_err());
        entry.crc32 ^= 1;
        entry.size = 4;
        assert!(entry.decode(bytes.clone(), 2, None).is_err());
        entry.start = u64::MAX;
        assert!(entry.decode(bytes, 2, None).is_err());
    }
}
