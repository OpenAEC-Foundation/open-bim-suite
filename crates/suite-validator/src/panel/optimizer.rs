//! Optimize an IFC source on disk without re-exporting the tessellated scene.
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

#[easy_ext::ext(OptimizerExt)]
pub impl super::App {
    fn optimizer_source(&self) -> Option<std::path::PathBuf> {
        let i = if self.models.len() == 1 {
            0
        } else {
            self.picked_model?
        };
        let path = &self.models.get(i)?.model.path;
        path.extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("ifc"))
            .then(|| path.clone())
    }
}

/// Only remove whitespace next to STEP delimiters. Keep record boundaries,
/// comments, quoted values, binary strings and every reference intact.
fn compact(input: &[u8]) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::with_capacity(input.len());
    let mut i = 0;
    let delimiter = |b: u8| matches!(b, b'=' | b',' | b'(' | b')' | b';');
    while i < input.len() {
        let c = input[i];
        if matches!(c, b'\'' | b'"') {
            let start = i;
            i += 1;
            loop {
                let b = *input.get(i).ok_or("unfinished IFC string")?;
                i += 1;
                if b == c {
                    if input.get(i) != Some(&c) {
                        break;
                    }
                    i += 1;
                }
            }
            bytes.extend_from_slice(&input[start..i]);
        } else if input[i..].starts_with(b"/*") {
            let n = input[i + 2..]
                .windows(2)
                .position(|w| w == b"*/")
                .ok_or("unfinished IFC comment")?
                + 4;
            bytes.extend_from_slice(&input[i..i + n]);
            i += n;
        } else if c.is_ascii_whitespace() {
            let start = i;
            while i < input.len() && input[i].is_ascii_whitespace() {
                i += 1;
            }
            if let (Some(&last), Some(&next)) = (bytes.last(), input.get(i)) {
                if last == b';' && input[start..i].contains(&b'\n') {
                    bytes.push(b'\n');
                } else if !delimiter(last) && !delimiter(next) {
                    bytes.push(b' ');
                }
            }
        } else {
            bytes.push(c);
            i += 1;
        }
    }
    Ok(bytes)
}

pub fn optimize(source: &Path, out: &Path) -> Result<(u64, u64), String> {
    if !source
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("ifc"))
    {
        return Err("Expected an .ifc source".into());
    }
    let data = fs::read(source).map_err(|e| e.to_string())?;
    let input = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data);
    let input = &input[input.iter().take_while(|c| c.is_ascii_whitespace()).count()..];
    if !input.starts_with(b"ISO-10303-21;")
        || !input.windows(16).any(|s| s == b"END-ISO-10303-21")
        || !input.windows(3).any(|s| s.eq_ignore_ascii_case(b"IFC"))
    {
        return Err("Not a complete IFC STEP file".into());
    }
    let zip = match out
        .extension()
        .and_then(|x| x.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("ifczip") => true,
        Some("ifc") => false,
        _ => return Err("Expected .ifc or .ifczip".into()),
    };
    let body = if zip {
        None
    } else {
        if input
            .windows(10)
            .any(|w| w.eq_ignore_ascii_case(b"SIGNATURE;"))
        {
            return Err("Use IFCZIP to preserve a digital signature".into());
        }
        Some(compact(input)?)
    };
    let mut file = fs::File::create_new(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let result = (|| -> io::Result<u64> {
        if let Some(bytes) = body {
            file.write_all(&bytes)?;
        } else {
            let mut writer = zip::ZipWriter::new(&mut file);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            writer.start_file(source.file_name().unwrap().to_string_lossy(), options)?;
            writer.write_all(&data)?;
            writer.finish()?;
        }
        file.flush()?;
        Ok(file.metadata()?.len())
    })();
    drop(file);
    if result.is_err() {
        let _ = fs::remove_file(out);
    }
    result
        .map(|size| (data.len() as u64, size))
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_removes_trivia() {
        let raw = b" #12 = IFCX( 'A  '' B = ( ,', /* a   b */ #23, 1.0E-2, \"01AA\" );\r\n #23 = IFCY( );";
        assert_eq!(
            super::compact(raw).unwrap(),
            b"#12=IFCX('A  '' B = ( ,',/* a   b */ #23,1.0E-2,\"01AA\");\n#23=IFCY();"
        );
        assert!(super::compact(b"'open").is_err());
        assert!(super::compact(b"/*open").is_err());
    }
}
