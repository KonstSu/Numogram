//! Completion: what may follow the letters before the cursor.
use crate::catalog::{self, Function};

#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    /// What goes into the sheet, with □ for the places to fill.
    pub insert: String,
    pub show: String,
    pub about: String,
    pub kind: &'static str,
}
/// The word before the cursor: where it starts, in characters, and whether a number stands before it.
pub fn word(before: &str) -> Option<(usize, String, bool)> {
    if crate::sheet::remark(before).is_some() { return None }
    let c: Vec<char> = before.chars().collect();
    let mut i = c.len();
    while i > 0 && (c[i - 1].is_alphanumeric() || c[i - 1] == '_') { i -= 1 }
    if i > 0 && c[i - 1] == '\\' { i -= 1 }
    // 5k: the digits are no part of the word
    while i < c.len() && c[i].is_ascii_digit() { i += 1 }
    if i == c.len() { return None }
    let number = c[..i].iter().rev().find(|c| **c != ' ').is_some_and(char::is_ascii_digit) && {
        let t: String = c[..i].iter().collect();
        let n = t.trim_end().rsplit(|c: char| !c.is_alphanumeric() && c != '.' && c != '_').next().unwrap_or("").to_string();
        n.starts_with(|c: char| c.is_ascii_digit())
    };
    Some((i, c[i..].iter().collect(), number))
}
/// `residue(expr, z, z_0)` as `residue(□, □, □)`
pub fn with_places(call: &str) -> String {
    let own = catalog::TEMPLATES.iter().flat_map(|g| g.1).chain(catalog::COMMANDS).map(|t| t.0);
    let Some((name, rest)) = call.split_once('(') else { return call.into() };
    if let Some(t) = own.filter(|t| t.split('(').next() == Some(name)).next() { return t.into() }
    let inner = rest.rsplit_once(')').map_or(rest, |r| r.0);
    let mut depth = 0;
    let mut n = usize::from(!inner.trim().is_empty());
    for c in inner.chars() {
        match c { '(' | '[' | '{' => depth += 1, ')' | ']' | '}' => depth -= 1, ',' if depth == 0 => n += 1, _ => {} }
    }
    if inner.contains("...") || inner.contains('…') { n = n.min(1) }
    format!("{name}({})", vec!["□"; n].join(", "))
}
pub fn find(word: &str, after_number: bool, own_names: &[String], functions: &[Function]) -> Vec<Suggestion> {
    let mut found: Vec<(u32, Suggestion)> = vec![];
    let (letter, w) = match word.strip_prefix('\\') { Some(w) => (true, w), None => (false, word) };
    let low = w.to_lowercase();
    let mut add = |rank: u32, insert: String, show: String, about: &str, kind: &'static str| {
        let length = show.split('(').next().unwrap().chars().count().min(99) as u32;
        if insert != word { found.push((rank * 100 + length, Suggestion { insert, show, about: about.into(), kind })) }
    };
    // Exact case first, then without it; how well a name fits
    let fits = |name: &str| if name.starts_with(w) { Some(0) } else if name.to_lowercase().starts_with(&low) { Some(3) } else { None };
    if letter || w.chars().count() >= 2 {
        for (g, n) in catalog::GREEK { if let Some(r) = fits(n) { add(if letter { 1 } else { 4 } + r, g.to_string(), g.to_string(), n, "letter") } }
    }
    if letter {
        for (g, n) in catalog::SIGNS { if let Some(r) = fits(n) { add(2 + r, g.to_string(), g.to_string(), n, "sign") } }
    }
    if after_number && !letter {
        for (group, units) in catalog::UNITS.iter().filter(|g| g.0 != "MONEY") {
            for u in *units { if u.starts_with(w) || (w == "u" && u.starts_with('µ')) || (w == "o" && *u == "Ω") { add(if *u == w { 0 } else { 1 }, u.to_string(), u.to_string(), &group.to_lowercase(), "unit") } }
        }
        // eu finds EUR; one small letter is rather the beginning of m or km
        if w.len() > 1 || w.chars().all(char::is_uppercase) {
            for c in crate::money::all().filter(|c| c.starts_with(&w.to_uppercase())) { add(2, c.into(), c.into(), crate::money::long_name(c), "currency") }
        }
    }
    if letter || w.chars().count() < 2 { return ranked(found) }
    for n in own_names { if let Some(r) = fits(n) { add(r, n.clone(), n.clone(), "from this sheet", "yours") } }
    for (_, all) in catalog::CONSTANTS {
        for (n, others, _, about) in *all {
            let r = std::iter::once(n).chain(others.iter()).filter_map(|n| fits(n)).min();
            // boltz finds k_B
            let r = r.or_else(|| (w.len() > 3 && about.to_lowercase().split(' ').any(|a| a.starts_with(&low))).then_some(4));
            if let Some(r) = r { add(2 + r, n.to_string(), n.to_string(), about, "constant") }
        }
    }
    for f in functions {
        // integrate is found, too: it is called int here
        let other = crate::expr::canonical(&f.name);
        if let Some(r) = fits(&f.name).or_else(|| if other != f.name { fits(other) } else { None }) {
            let maxima = f.group != "Numogram";
            add(if maxima { 5 } else { 1 } + r, with_places(&f.call), f.call.clone(), &f.about, if maxima { "maxima" } else { "function" });
        }
    }
    ranked(found)
}
fn ranked(mut found: Vec<(u32, Suggestion)>) -> Vec<Suggestion> {
    // Equal ones stay in the order of the catalogue.
    found.sort_by_key(|f| f.0);
    let mut out: Vec<Suggestion> = vec![];
    for (_, s) in found { if !out.iter().any(|o| o.insert == s.insert) { out.push(s) } }
    out.truncate(80);
    out
}
/// The function whose brackets hold the cursor, and which argument it is in.
pub fn inside_call(before: &str) -> Option<(String, usize)> {
    let c: Vec<char> = before.chars().collect();
    let (mut depth, mut arg) = (0, 0);
    for i in (0..c.len()).rev() {
        match c[i] {
            ')' | ']' => depth += 1,
            '[' if depth > 0 => depth -= 1,
            '[' => arg = 0,
            ',' | ';' if depth == 0 => arg += 1,
            '(' if depth > 0 => depth -= 1,
            '(' => {
                let mut j = i;
                while j > 0 && (c[j - 1].is_alphanumeric() || c[j - 1] == '_') { j -= 1 }
                if j < i { return Some((c[j..i].iter().collect(), arg)) }
                arg = 0;
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words() {
        assert_eq!(word("2 + inte"), Some((4, "inte".into(), false)));
        assert_eq!(word("4.7 k"), Some((4, "k".into(), true)));
        assert_eq!(word("4.7k"), Some((3, "k".into(), true)));
        assert_eq!(word("x2 k"), Some((3, "k".into(), false)));
        assert_eq!(word("a + \\al"), Some((4, "\\al".into(), false)));
        assert_eq!(word("5 "), None);
        assert_eq!(word("# integ"), None);
    }
    #[test]
    fn finds() {
        let first = |w: &str, n: bool| find(w, n, &["integral_of_mine".into()], &catalog::own()).first().map(|s| s.insert.clone()).unwrap_or_default();
        assert_eq!(first("inte", false), "integral_of_mine");
        assert_eq!(first("integrat", false), "int(□, x)");
        assert_eq!(first("\\al", false), "α");
        assert_eq!(first("\\Om", false), "Ω");
        assert_eq!(first("boltz", false), "k_B");
        assert_eq!(first("k", true), "km");
        assert_eq!(first("hba", false), "ħ");
        assert_eq!(with_places("residue(expr, z, z_0)"), "residue(□, □, □)");
        assert_eq!(with_places("mean(x)"), "mean(□)");
        assert_eq!(inside_call("2 + solve(x^2 = (1+2), "), Some(("solve".into(), 1)));
        assert_eq!(inside_call("sin(2) + "), None);
    }
}
