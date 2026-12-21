//! One local build number per change to the suite's sources.
use std::collections::hash_map::DefaultHasher;
use std::fs::{self, OpenOptions};
use std::hash::{Hash, Hasher};
use std::io::{self, Read, Seek, Write};
use std::path::Path;

fn hash_tree(path: &Path, hash: &mut impl Hasher) -> io::Result<()> {
    path.hash(hash);
    if path.is_file() {
        fs::read(path)?.hash(hash);
    } else {
        let mut children = fs::read_dir(path)?.collect::<Result<Vec<_>, _>>()?;
        children.sort_by_key(|e| e.file_name());
        for child in children {
            if !child.file_type()?.is_symlink() && child.file_name() != "target" {
                hash_tree(&child.path(), hash)?;
            }
        }
    }
    Ok(())
}

fn next(path: &Path, version: &str, fingerprint: u64) -> io::Result<u16> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.lock()?;
    let mut state = String::new();
    file.read_to_string(&mut state)?;
    let mut fields = state.split_whitespace();
    let mut number = 1u16;
    if fields.next() == Some(version) {
        let previous = fields
            .next()
            .and_then(|n| n.parse::<u16>().ok())
            .expect("Invalid build counter");
        if fields.next() == Some(&fingerprint.to_string()) {
            return Ok(previous);
        }
        number = previous
            .checked_add(1)
            .expect("Increase the package version before building again");
    }
    file.rewind()?;
    write!(file, "{version} {number} {fingerprint}")?;
    let len = file.stream_position()?;
    file.set_len(len)?;
    Ok(number)
}

pub fn current(version: &str) -> io::Result<u16> {
    let mut hash = DefaultHasher::new();
    for input in [
        "build.rs",
        "build_number.rs",
        "Cargo.toml",
        "Cargo.lock",
        "src",
        "crates",
        "locales",
        "assets",
        "vendor/openaec-ui",
        "web/platform/src",
        "web/platform/tools/supercloud/sync.py",
        "web/platform/tools/supercloud/client.py",
        "web/platform/tools/supercloud/portal.py",
        "web/platform/tools/supercloud/storage.py",
        "web/platform/tools/supercloud/archive.py",
        "web/platform/index.html",
        "web/platform/package.json",
        "web/platform/vite.config.js",
    ] {
        println!("cargo:rerun-if-changed={input}");
        hash_tree(Path::new(input), &mut hash)?;
    }
    fs::create_dir_all("target")?;
    next(Path::new("target/.open-bim-build"), version, hash.finish())
}

#[test]
fn increments_only_for_a_changed_tree() {
    let dir = std::env::temp_dir().join(format!("suite-number-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("source");
    let counter = dir.join("counter");
    let run = |source| {
        fs::write(&file, source).unwrap();
        let mut hash = DefaultHasher::new();
        hash_tree(&file, &mut hash).unwrap();
        next(&counter, "2026.1.1", hash.finish()).unwrap()
    };
    assert_eq!([run("a"), run("a"), run("b"), run("a")], [1, 1, 2, 3]);
    assert_eq!(next(&counter, "2026.1.2", 0).unwrap(), 1);
    fs::remove_file(file).unwrap();
    fs::remove_file(counter).unwrap();
    fs::remove_dir(dir).unwrap();
}
