//! A source archive is a conversion of an explicit input file. Normal project
//! saves never embed the source binary or follow paths contained in the document.
use base64::{engine::general_purpose::STANDARD, Engine};
use sha2::{Digest, Sha256};
use std::io;
use std::path::Path;

pub const PROFILE: &str = "openaec.source/1";

pub fn fingerprint(file: &Path) -> Result<String, String> {
    let mut digest = Sha256::new();
    let mut input = std::fs::File::open(file).map_err(|e| e.to_string())?;
    io::copy(&mut input, &mut digest).map_err(|e| e.to_string())?;
    Ok(format!("{:x}", digest.finalize()))
}

/// The SHA-256 of `bytes`, in small hexadecimal letters.
pub fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn is_archive(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.to_ascii_lowercase().ends_with(".source.ifcx"))
}

fn extension(path: &Path) -> String {
    path.extension().and_then(|s| s.to_str()).unwrap_or_default().to_ascii_lowercase()
}

pub fn pack(file: &Path, out: &Path) -> Result<(), String> {
    let format = extension(file);
    if !matches!(format.as_str(), "rvt" | "rfa") || !is_archive(out) {
        return Err("Expected an RVT or RFA input and a .source.ifcx output".into());
    }
    let hash = fingerprint(file)?;
    let mut model = crate::loaders::load(file)?;
    model.complete();
    let document = crate::document::Document::from_model(&model);
    let name = out.file_name().unwrap_or_default().to_string_lossy();
    let mut value = super::ifcx::write_value(&model, &document, &name, false);
    value["header"]["profile"] = PROFILE.into();
    // The payload is separate from the graph. Model readers can skip it.
    super::write_file(out, false, |w| {
        let map = value.as_object().unwrap();
        w.write_all(b"{")?;
        for (key, v) in map {
            serde_json::to_writer(&mut *w, key)?;
            w.write_all(b":")?;
            serde_json::to_writer(&mut *w, v)?;
            w.write_all(b",")?;
        }
        let mut input = std::fs::File::open(file)?;
        write!(w, r#""sourceArchive":{{"version":1,"format":"{format}","sha256":"{hash}","encoding":"base64","data":""#)?;
        let mut encoder = base64::write::EncoderWriter::new(&mut *w, &STANDARD);
        io::copy(&mut input, &mut encoder)?;
        encoder.finish()?;
        drop(encoder);
        w.write_all(b"\"}}")?;
        if fingerprint(file).as_deref() != Ok(hash.as_str()) {
            return Err(io::Error::other("Source changed during conversion"));
        }
        Ok(())
    }).map_err(|e| e.to_string())
}

#[derive(serde::Deserialize)]
struct Archive {
    #[serde(rename = "sourceArchive")]
    source: Payload,
}
#[derive(serde::Deserialize)]
struct Payload {
    version: u32,
    format: String,
    encoding: String,
    sha256: String,
    data: String,
}

/// Only an explicitly chosen new file can be written. Never execute embedded content.
pub fn unpack(archive: &Path, out: &Path) -> Result<(), String> {
    let Archive { source } = serde_json::from_slice(&std::fs::read(archive).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if source.version != 1 || source.encoding != "base64" || !matches!(source.format.as_str(), "rvt" | "rfa") || source.format != extension(out) {
        return Err("Choose a new file with the original extension (.rvt or .rfa)".into());
    }
    let bytes = STANDARD.decode(source.data).map_err(|e| e.to_string())?;
    if format!("{:x}", Sha256::digest(&bytes)) != source.sha256 {
        return Err("Invalid source checksum".into());
    }
    super::write_file(out, false, |w| w.write_all(&bytes)).map_err(|e| e.to_string())
}
