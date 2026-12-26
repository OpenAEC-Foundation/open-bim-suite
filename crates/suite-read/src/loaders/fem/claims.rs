//! What a mesh or an input deck claims beside what is in it: a range from one to a billion, or a
//! grid of a thousand million points, is a line of text, and is written out or walked through by
//! the readers. Asked before they start.

use std::collections::HashMap;

/// Refuses a file whose numbers claim far more than such a file holds.
pub(super) fn check(name: &str, data: &[u8]) -> Result<(), String> {
    let extension = name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_lowercase());
    let of = |known: &[&str]| known.contains(&extension.as_str());
    let packed = data.trim_ascii_start().starts_with(b"<");
    let claimed = if of(fem_read::INP) {
        sets(&String::from_utf8_lossy(data))
    } else if of(fem_read::BDF) {
        supports(&String::from_utf8_lossy(data))
    } else if of(fem_read::MSH) {
        blocks(data)
    } else if of(fem_read::VTK) {
        if packed { extents(data) } else { dimensions(data) }
    } else {
        0
    };
    // the numbers of a grid in XML may be packed; a set names an element in a few characters
    let real = (data.len() as u64).saturating_mul(if packed { 1000 } else { 10 }).saturating_add(1_000_000);
    if claimed > real || crate::memory::shortage(claimed.saturating_mul(48)).is_some() {
        return Err(format!("the file claims {claimed} nodes, elements or points, far more than it holds; it is damaged"));
    }
    Ok(())
}

/// The members of the sets of an input deck: named one by one, as a range (`GENERATE`), or as
/// another set.
fn sets(text: &str) -> u64 {
    let mut members: HashMap<String, u64> = HashMap::new();
    let (mut set, mut range) = (None, false);
    let mut sum = 0u64;
    for line in text.lines().map(str::trim) {
        if line.starts_with("**") {
            continue;
        }
        if line.starts_with('*') {
            let line = line.to_ascii_uppercase();
            range = line.contains("GENERATE");
            // `*NSET, NSET=name`
            set = ["*NSET", "*ELSET"].into_iter().find(|kind| line.starts_with(kind)).map(|kind| {
                let name = line.split(',').filter_map(|word| word.split_once('=')).find(|(key, _)| key.trim() == &kind[1..]);
                format!("{kind} {}", name.map_or("", |(_, name)| name.trim()))
            });
            continue;
        }
        let Some(set) = &set else { continue };
        let kind = set.split(' ').next().unwrap_or_default();
        let more = if range {
            let v: Vec<i64> = line.split(',').filter_map(|w| w.trim().parse().ok()).collect();
            match v[..] {
                [a, z, ref rest @ ..] if z >= a => a.abs_diff(z) / rest.first().copied().unwrap_or(1).max(1) as u64 + 1,
                _ => 0,
            }
        } else {
            line.split(',').map(str::trim).filter(|w| !w.is_empty()).fold(0u64, |n, w| {
                n.saturating_add(members.get(&format!("{kind} {}", w.to_ascii_uppercase())).copied().unwrap_or(1))
            })
        };
        let known = members.entry(set.clone()).or_default();
        *known = known.saturating_add(more);
        sum = sum.saturating_add(more);
    }
    sum
}

/// The nodes the supports of bulk data name as a range (`SPC1,1,123,1,THRU,1000`).
fn supports(text: &str) -> u64 {
    let mut support = false;
    let mut sum = 0u64;
    for line in text.lines() {
        // a line that does not begin with a name goes on with the card before it
        if line.starts_with(|c: char| c.is_ascii_alphabetic()) {
            support = line.get(..4).is_some_and(|card| card.eq_ignore_ascii_case("SPC1"));
        }
        let Some(at) = line.to_ascii_uppercase().find("THRU").filter(|_| support) else { continue };
        let digits = |b: &u8| b.is_ascii_digit();
        let number = |bytes: Vec<u8>| String::from_utf8(bytes).ok().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let last = number(line.as_bytes()[at + 4..].iter().skip_while(|b| !digits(b)).take_while(|b| digits(b)).copied().collect());
        // (fields of eight characters may touch the one before)
        let mut first: Vec<u8> = line.as_bytes()[..at].iter().rev().skip_while(|b| !digits(b)).take_while(|b| digits(b)).take(8).copied().collect();
        first.reverse();
        sum = sum.saturating_add(last.saturating_sub(number(first)));
    }
    sum
}

/// The largest count a mesh file of version 4 in text has for a block that it does not have the
/// lines for (the reader goes on counting past the end); a block is a line of four numbers and
/// then its nodes (their numbers, then their places) or its elements.
fn blocks(data: &[u8]) -> u64 {
    let text = String::from_utf8_lossy(data);
    let mut lines = text.lines();
    let numbers = |line: Option<&str>| -> Vec<u64> { line.unwrap_or_default().split_whitespace().filter_map(|w| w.parse::<f64>().ok()).map(|v| v as u64).collect() };
    let there = text.lines().count() as u64;
    let mut most = 0;
    while let Some(line) = lines.next() {
        let each = match line.trim() {
            "$MeshFormat" => {
                let format = lines.next().unwrap_or_default();
                let mut words = format.split_whitespace();
                let version = words.next().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
                if version < 4.0 || words.next() == Some("1") {
                    return 0;
                }
                continue;
            }
            "$Entities" => {
                most = numbers(lines.next()).into_iter().fold(most, u64::max);
                continue;
            }
            "$Nodes" => 2,
            "$Elements" => 1,
            _ => continue,
        };
        let count = numbers(lines.next()).first().copied().unwrap_or(0);
        most = most.max(count);
        for _ in 0..count.min(there) {
            let Some(head) = lines.next() else { break };
            let n = numbers(Some(head)).get(3).copied().unwrap_or(0);
            most = most.max(n);
            let skip = n.saturating_mul(each).min(there) as usize;
            if skip > 0 {
                lines.nth(skip - 1);
            }
        }
    }
    most
}

/// The points of a grid by its `DIMENSIONS`, which stand in the text before the data.
fn dimensions(data: &[u8]) -> u64 {
    let head = String::from_utf8_lossy(&data[..data.len().min(1 << 16)]);
    let mut words = head.split_ascii_whitespace().skip_while(|w| !w.eq_ignore_ascii_case("DIMENSIONS")).skip(1);
    let mut points = 1u64;
    for _ in 0..3 {
        let Some(n) = words.next().and_then(|w| w.parse::<u64>().ok()) else { return 0 };
        points = points.saturating_mul(n);
    }
    points
}

/// The points of the largest `Extent` (or `WholeExtent`): from and to along each of three axes.
fn extents(data: &[u8]) -> u64 {
    let text = String::from_utf8_lossy(data);
    text.match_indices("Extent=").map(|(at, name)| {
        let value = text[at + name.len()..].split(['"', '\'']).nth(1).unwrap_or_default();
        let v: Vec<i64> = value.split_whitespace().filter_map(|w| w.parse().ok()).collect();
        v.chunks_exact(2).map(|e| if e[1] >= e[0] { e[0].abs_diff(e[1]).saturating_add(1) } else { 0 }).fold(u64::from(v.len() == 6), u64::saturating_mul)
    }).max().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_file_claims_is_counted_as_the_readers_write_it_out() {
        let deck = "*NODE, NSET=ALL\n1,0,0,0\n*NSET, NSET=A, GENERATE\n1, 1000, 1\n2001, 3000, 10\n*NSET, NSET=B\nA, a, 7\n*ELSET, ELSET=A\n1, 2\n";
        assert_eq!(sets(deck), 1100 + 2201 + 2);
        assert_eq!(supports("SET 1 = 1 THRU 99999999\nSPC1,1,123,1,THRU,1001\nSPC1    1       123456  10000001THRU    10000011\n+,5,THRU,7\n"), 1000 + 10 + 2);
        assert_eq!(dimensions(b"# vtk DataFile Version 3.0\nx\nASCII\nDATASET STRUCTURED_POINTS\nDIMENSIONS 3 4 5\n"), 60);
        assert_eq!(extents(br#"<VTKFile><ImageData WholeExtent="0 9 0 9 0 0"><Piece Extent="0 4 0 9 0 0"/>"#), 100);
        // two nodes in one block; the elements of a block are a line each
        let mesh = "$MeshFormat\n4.1 0 8\n$EndMeshFormat\n$Nodes\n1 2 1 2\n2 1 0 2\n1\n2\n0 0 0\n1 0 0\n$EndNodes\n$Elements\n1 7 1 7\n1 1 1 7\n1 1 2\n$EndElements\n";
        assert_eq!(blocks(mesh.as_bytes()), 7);
        assert_eq!(blocks(mesh.replace("4.1 0", "2.2 0").as_bytes()), 0);
        assert!(check("a.inp", deck.as_bytes()).is_ok() && check("a.inp", b"*NSET, NSET=A, GENERATE\n1,900000000000\n").unwrap_err().contains("damaged"));
    }
}
