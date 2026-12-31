//! Units: names, prefixes, and the choice of a unit for a result.
use crate::{
    money,
    num::{self, Num},
};

/// Powers of m, kg, s, A, K, mol, cd, bit and money, in twelfths, so that roots work.
pub type Dim = [i32; 9];
pub const NONE: Dim = [0; 9];
pub const MONEY: Dim = [0, 0, 0, 0, 0, 0, 0, 0, 12];
/// The unit in which a dimension is counted; for money the first currency of the sheet.
pub fn base(i: usize) -> &'static str {
    ["m", "kg", "s", "A", "K", "mol", "cd", "bit"].get(i).copied().unwrap_or_else(money::base)
}

pub struct Unit {
    pub factor: Num,
    pub dim: Dim,
}

/// Name, factor, dimension, takes prefixes, long name.
type Entry = (&'static str, &'static str, [i32; 8], bool, &'static str);
const TABLE: &[Entry] = &[
    ("m", "1", [1, 0, 0, 0, 0, 0, 0, 0], true, "meter"),
    ("g", "0.001", [0, 1, 0, 0, 0, 0, 0, 0], true, "gram"),
    ("s", "1", [0, 0, 1, 0, 0, 0, 0, 0], true, "second"),
    ("A", "1", [0, 0, 0, 1, 0, 0, 0, 0], true, "ampere"),
    ("K", "1", [0, 0, 0, 0, 1, 0, 0, 0], true, "kelvin"),
    ("mol", "1", [0, 0, 0, 0, 0, 1, 0, 0], true, "mole"),
    ("cd", "1", [0, 0, 0, 0, 0, 0, 1, 0], true, "candela"),
    ("bit", "1", [0, 0, 0, 0, 0, 0, 0, 1], true, "bit"),
    ("B", "8", [0, 0, 0, 0, 0, 0, 0, 1], true, "byte"),
    ("Hz", "1", [0, 0, -1, 0, 0, 0, 0, 0], true, "hertz"),
    ("W", "1", [2, 1, -3, 0, 0, 0, 0, 0], true, "watt"),
    ("V", "1", [2, 1, -3, -1, 0, 0, 0, 0], true, "volt"),
    ("N", "1", [1, 1, -2, 0, 0, 0, 0, 0], true, "newton"),
    ("Pa", "1", [-1, 1, -2, 0, 0, 0, 0, 0], true, "pascal"),
    ("J", "1", [2, 1, -2, 0, 0, 0, 0, 0], true, "joule"),
    ("C", "1", [0, 0, 1, 1, 0, 0, 0, 0], true, "coulomb"),
    ("F", "1", [-2, -1, 4, 2, 0, 0, 0, 0], true, "farad"),
    ("H", "1", [2, 1, -2, -2, 0, 0, 0, 0], true, "henry"),
    ("Ω", "1", [2, 1, -3, -2, 0, 0, 0, 0], true, "ohm"),
    ("S", "1", [-2, -1, 3, 2, 0, 0, 0, 0], true, "siemens"),
    ("T", "1", [0, 1, -2, -1, 0, 0, 0, 0], true, "tesla"),
    ("Wb", "1", [2, 1, -2, -1, 0, 0, 0, 0], true, "weber"),
    ("L", "0.001", [3, 0, 0, 0, 0, 0, 0, 0], true, "liter"),
    ("l", "0.001", [3, 0, 0, 0, 0, 0, 0, 0], true, ""),
    ("eV", "1.602176634e-19", [2, 1, -2, 0, 0, 0, 0, 0], true, ""),
    ("Wh", "3600", [2, 1, -2, 0, 0, 0, 0, 0], true, ""),
    ("bar", "100000", [-1, 1, -2, 0, 0, 0, 0, 0], true, ""),
    ("cal", "4.184", [2, 1, -2, 0, 0, 0, 0, 0], true, "calorie"),
    ("atm", "101325", [-1, 1, -2, 0, 0, 0, 0, 0], false, ""),
    ("psi", "6894.757293168361", [-1, 1, -2, 0, 0, 0, 0, 0], false, ""),
    ("min", "60", [0, 0, 1, 0, 0, 0, 0, 0], false, "minute"),
    ("h", "3600", [0, 0, 1, 0, 0, 0, 0, 0], false, "hour"),
    ("day", "86400", [0, 0, 1, 0, 0, 0, 0, 0], false, "days"),
    ("week", "604800", [0, 0, 1, 0, 0, 0, 0, 0], false, "weeks"),
    ("yr", "31557600", [0, 0, 1, 0, 0, 0, 0, 0], false, "year"),
    ("inch", "0.0254", [1, 0, 0, 0, 0, 0, 0, 0], false, ""),
    ("ft", "0.3048", [1, 0, 0, 0, 0, 0, 0, 0], false, "foot"),
    ("yd", "0.9144", [1, 0, 0, 0, 0, 0, 0, 0], false, "yard"),
    ("mi", "1609.344", [1, 0, 0, 0, 0, 0, 0, 0], false, "mile"),
    ("Å", "1e-10", [1, 0, 0, 0, 0, 0, 0, 0], false, "angstrom"),
    ("lb", "0.45359237", [0, 1, 0, 0, 0, 0, 0, 0], false, "pound"),
    ("oz", "0.028349523125", [0, 1, 0, 0, 0, 0, 0, 0], false, "ounce"),
    ("°C", "1", [0, 0, 0, 0, 1, 0, 0, 0], false, "celsius"),
    ("rad", "1", [0; 8], true, "radian"),
    ("ppm", "0.000001", [0; 8], false, ""),
];
const PREFIXES: &[(&str, i32)] = &[
    ("a", -18), ("f", -15), ("p", -12), ("n", -9), ("µ", -6), ("u", -6), ("m", -3), ("c", -2), ("d", -1),
    ("h", 2), ("k", 3), ("M", 6), ("G", 9), ("T", 12), ("P", 15),
];

fn twelfths(d: [i32; 8]) -> Dim {
    std::array::from_fn(|i| d.get(i).map_or(0, |x| x * 12))
}
/// `ohm`, `Ohm` and `Ω` are one unit; the first form is the one to show.
fn find(name: &str) -> Option<(&'static Entry, i32)> {
    let hit = |n: &str| TABLE.iter().find(|t| t.0 == n || (!t.4.is_empty() && t.4 == n) || (n == "Ohm" && t.0 == "Ω"));
    if let Some(t) = hit(name) {
        return Some((t, 0));
    }
    PREFIXES.iter().find_map(|(p, e)| {
        let t = hit(name.strip_prefix(p)?)?;
        (t.3 && t.4 != name).then_some((t, *e))
    })
}
pub fn known(name: &str) -> bool {
    name == "deg" || name == "°" || name == "°F" || find(name).is_some() || money::code(name).is_some()
}
#[cfg(test)]
pub fn other(name: &str) -> bool {
    find(name).is_none()
}
pub fn long_name(name: &str) -> &'static str {
    find(name).map_or_else(|| money::long_name(name), |(t, _)| t.4)
}
pub fn get(name: &str) -> Option<Unit> {
    if name == "deg" || name == "°" {
        return Some(Unit { factor: num::div(&num::pi(), &num::int(180)), dim: NONE });
    }
    if name == "°F" {
        return Some(Unit { factor: num::div(&num::int(5), &num::int(9)), dim: twelfths([0, 0, 0, 0, 1, 0, 0, 0]) });
    }
    let Some((t, e)) = find(name) else { return money::factor(name).map(|factor| Unit { factor, dim: MONEY }) };
    Some(Unit { factor: num::mul(&num::parse(t.1), &num::power(&num::int(10), &num::int(e as i64))?), dim: twelfths(t.2) })
}
/// Exact factor as Maxima writes it.
pub fn exact(name: &str) -> Option<(String, Dim)> {
    match name {
        "deg" | "°" => return Some(("(%pi/180)".into(), NONE)),
        "°F" => return Some(("(5/9)".into(), twelfths([0, 0, 0, 0, 1, 0, 0, 0]))),
        _ => {}
    }
    let Some((t, e)) = find(name) else { return money::exact(name).map(|f| (f, MONEY)) };
    Some((format!("({}*10^({e}))", crate::expr::rational(t.1)), twelfths(t.2)))
}
/// Shift of a temperature scale in its own degrees.
pub fn offset(name: &str) -> Option<&'static str> {
    match name {
        "°C" | "celsius" => Some("273.15"),
        "°F" => Some("459.67"),
        _ => None,
    }
}

/// Parts of a unit to show: name and power in twelfths. The first may take a prefix.
pub fn choose(dim: &Dim) -> (Vec<(&'static str, i32)>, bool) {
    let name = base;
    let used: Vec<usize> = (0..9).filter(|i| dim[*i] != 0).collect();
    if let [i] = used[..] && dim[i] == 12 {
        return if i == 1 { (vec![("g", 12)], true) } else { (vec![(name(i), 12)], i != 4 && i != 8) };
    }
    let mut parts: Vec<_> = used.iter().map(|i| (name(*i), dim[*i])).collect();
    parts.sort_by_key(|p| p.1 < 0);
    let sum = dim.iter().map(|x| x.abs()).sum::<i32>();
    let mut cost = if dim[1] == 0 { sum } else { sum * 3 / 2 };
    let mut named = false;
    if dim[1] == 0 && used.iter().all(|i| *i == 0 || *i == 2) {
        // Lengths and times read best as they are, only a plain 1/s is a frequency.
        cost = if dim[0] == 0 && dim[2] == -12 { 99 } else { 0 };
    }
    for t in TABLE[9..22].iter() {
        for sign in [1, -1] {
            let rest: Vec<i32> = (0..9).map(|i| dim[i] - sign * t.2.get(i).unwrap_or(&0) * 12).collect();
            if rest[1] != 0 || rest[2].abs() > 12 { continue }
            let c = 12 + rest.iter().map(|r| r.abs()).sum::<i32>() + if sign < 0 { 6 } else { 0 };
            if c >= cost { continue }
            cost = c;
            named = sign > 0;
            parts = vec![(t.0, 12 * sign)];
            // Noise densities: V/√Hz instead of V·s^½
            parts.extend((0..9).filter(|i| rest[*i] != 0).map(|i| if i == 2 && rest[2] == 6 { ("Hz", -6) } else { (name(i), rest[i]) }));
            parts.sort_by_key(|p| p.1 < 0);
        }
    }
    (parts, named)
}
/// The prefix that brings a value between 1 and 1000; none if it is out of reach.
pub fn prefix(power: i32, unit: &str) -> (&'static str, i32) {
    let e = power.div_euclid(3) * 3;
    let top = match unit { "s" => 0, "m" => 3, _ => 12 };
    if e < -15 || e > top + 3 { return ("", 0) }
    let e = e.min(top);
    (["f", "p", "n", "µ", "m", "", "k", "M", "G", "T"][((e + 15) / 3) as usize], e)
}
