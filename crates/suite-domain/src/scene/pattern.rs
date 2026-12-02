//! Patterns with wildcards, as rules and lists of names use them.

/// Whether `value` fits `pattern` as a whole, any case: `*` stands for any text, `?` for one
/// character, `|` between choices (`true|.t.|1`); an empty pattern takes anything.
pub fn fits(pattern: &str, value: &str) -> bool {
    if pattern.contains('|') {
        return pattern.split('|').any(|choice| !choice.trim().is_empty() && fits(choice, value));
    }
    let pattern: Vec<char> = pattern.trim().to_lowercase().chars().collect();
    let value: Vec<char> = value.trim().to_lowercase().chars().collect();
    if pattern.is_empty() {
        return true;
    }
    // the usual walk with one place to go back to after the last star
    let (mut p, mut v, mut star, mut mark) = (0, 0, None, 0);
    while v < value.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == value[v]) {
            p += 1;
            v += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            mark = v;
            p += 1;
        } else if let Some(s) = star {
            p = s + 1;
            mark += 1;
            v = mark;
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}
