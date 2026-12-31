//! Sliders: a line that gives a name a plain number can be changed by dragging. The number in the text is what changes.
use crate::sheet::{code, remark};
use std::collections::HashSet;

/// The number of a line `name = 4.7e3 kΩ`: where it stands (bytes), its digits with the sign, its power of ten as written.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub name: String,
    pub from: usize,
    pub to: usize,
    pub value: f64,
    /// `e3` behind it, which the slider leaves alone
    pub power: String,
}
/// Only finds the number; whether nothing but a unit follows is for the parser to say.
pub fn written(line: &str) -> Option<Written> {
    let text = &line[..remark(line).unwrap_or(line.len())];
    let eq = text.find('=')?;
    let name = text[..eq].trim_end_matches(':').trim();
    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || "_'".contains(c)) { return None }
    let from = eq + 1 + text[eq + 1..].len() - text[eq + 1..].trim_start().len();
    let rest = &text[from..];
    let sign = rest.len() - rest.trim_start_matches('-').len();
    if sign > 1 { return None }
    let digits = rest[sign..].find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len() - sign);
    let value = rest[..sign + digits].parse().ok()?;
    let to = from + sign + digits;
    let tail = &text[to..];
    let power = tail.strip_prefix(['e', 'E']).map_or(0, |t| {
        let sign = usize::from(t.starts_with(['-', '+']));
        let n = t[sign..].bytes().take_while(u8::is_ascii_digit).count();
        if n > 0 { 1 + sign + n } else { 0 }
    });
    Some(Written { name: name.into(), from, to, value, power: tail[..power].into() })
}
/// The range written after the line: `Kp = 2  # 0..10`
fn wished(line: &str) -> Option<(f64, f64)> {
    let r = line[remark(line)?..].trim_start_matches(['#', '/', ' ']);
    let (a, b) = r.split_once("..")?;
    let b = b.trim_start();
    let end = b.char_indices().find(|(i, c)| !(c.is_ascii_digit() || *c == '.' || *c == '-' && *i == 0)).map_or(b.len(), |c| c.0);
    let (a, b): (f64, f64) = (a.trim().parse().ok()?, b[..end].trim_end_matches('.').parse().ok()?);
    (a < b).then_some((a, b))
}
/// 1, 2 or 5 with zeros, not less than x
fn round_up(x: f64) -> f64 {
    let p = 10f64.powf(x.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|k| k * p).find(|v| *v >= x * (1.0 - 1e-9)).unwrap_or(10.0 * p)
}
pub fn range(line: &str, value: f64) -> (f64, f64) {
    if let Some(r) = wished(line) { return r }
    if value == 0.0 { return (-1.0, 1.0) }
    let top = round_up(2.0 * value.abs());
    (if value < 0.0 { -top } else { 0.0 }, top)
}
#[derive(Clone, Copy, PartialEq)]
pub enum Grain { Usual, Fine, Whole }
/// The number for a place between 0 and 1, with no more digits than a pixel is worth.
pub fn number(part: f64, (lo, hi): (f64, f64), pixels: f64, grain: Grain) -> String {
    let x = lo + (hi - lo) * part.clamp(0.0, 1.0);
    let step = match grain {
        Grain::Whole => 1.0,
        Grain::Usual => round_up((hi - lo) / pixels),
        Grain::Fine => round_up((hi - lo) / pixels / 10.0),
    };
    let x = ((x / step).round() * step).clamp(lo, hi);
    let places = (-(step.log10() + 1e-9).floor()).max(0.0) as usize;
    let s = format!("{x:.places$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    if s == "-0" { "0".into() } else { s.into() }
}
/// Words of a line, `2a` without its number
pub fn names(line: &str) -> impl Iterator<Item = &str> {
    code(line).split(|c: char| !c.is_alphanumeric() && c != '_').map(|w| w.trim_start_matches(|c: char| c.is_ascii_digit())).filter(|w| !w.is_empty())
}
/// For each line: whether a later one has its name in it. A slider that moves nothing would only be in the way.
pub fn useful(text: &str) -> Vec<bool> {
    let mut later: HashSet<&str> = HashSet::new();
    let mut all: Vec<bool> = text.split('\n').rev().map(|line| {
        let yes = written(line).is_some_and(|w| later.contains(&*w.name));
        later.extend(names(line));
        yes
    }).collect();
    all.reverse();
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers_in_lines() {
        let of = |s: &str| written(s).map(|w| (s[w.from..w.to].to_string(), w.value));
        assert_eq!(of("Kp = 2"), Some(("2".into(), 2.0)));
        assert_eq!(of("  θ_0=-4.70 kΩ # a = 3"), Some(("-4.70".into(), -4.7)));
        assert_eq!(of("c = 3e8 m/s"), Some(("3".into(), 3.0)));
        assert_eq!(["a = 3e-8 m", "a = 3 e", "a = 3eV"].map(|s| written(s).unwrap().power), ["e-8", "", ""]);
        for s in ["2 + 2", "f(x) = 2", "a = b", "# a = 2", "a = --2", "x^2 = 4", "a ="] { assert_eq!(of(s), None, "{s}") }
    }
    #[test]
    fn ranges() {
        assert_eq!(range("a = 2", 2.0), (0.0, 5.0));
        assert_eq!(range("a = 0.5", 0.5), (0.0, 1.0));
        assert_eq!(range("a = -3", -3.0), (-10.0, 10.0));
        assert_eq!(range("a = 2 V # -5..5 or so", 2.0), (-5.0, 5.0));
        assert_eq!(range("a = 2 // 1 .. 2.5.", 2.0), (1.0, 2.5));
        assert_eq!(range("a = 2 # see 3..1", 2.0), (0.0, 5.0));
    }
    #[test]
    fn digits() {
        assert_eq!(number(0.5, (0.0, 5.0), 150.0, Grain::Usual), "2.5");
        assert_eq!(number(0.333, (0.0, 5.0), 150.0, Grain::Usual), "1.65");
        assert_eq!(number(0.3333, (0.0, 5.0), 150.0, Grain::Fine), "1.665");
        assert_eq!(number(0.333, (0.0, 5.0), 150.0, Grain::Whole), "2");
        assert_eq!(number(0.4999, (-1.0, 1.0), 150.0, Grain::Usual), "0");
        assert_eq!(number(0.7, (0.0, 200000.0), 150.0, Grain::Usual), "140000");
        assert_eq!(number(2.0, (0.0, 0.002), 150.0, Grain::Usual), "0.002");
    }
    #[test]
    fn only_what_is_used() {
        assert_eq!(useful("a = 2\nb = 3\nplot(sin(2a x))\nc = 1 # b"), [true, false, false, false]);
    }
}
