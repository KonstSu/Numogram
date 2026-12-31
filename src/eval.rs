//! Numbers with units: the quick path, which needs no Maxima.
use crate::{
    expr::{Ex, call, num as n, sym},
    num::{self, Num},
    units::{self, Dim, NONE},
};
use std::rc::Rc;

/// A unit that the user asked for or typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub label: Rc<Ex>,
    pub factor: Num,
    pub offset: Option<&'static str>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Quantity {
    pub v: Num,
    pub dim: Dim,
    pub shown: Option<Shown>,
}
#[derive(Debug, PartialEq)]
pub enum No {
    /// There is no real number; Maxima may know a complex one.
    NotReal,
    Wrong(String),
}
type Q = Result<Quantity, No>;
fn wrong<T>(s: impl Into<String>) -> Result<T, No> {
    Err(No::Wrong(s.into()))
}
fn plain(v: Num) -> Quantity {
    Quantity { v, dim: NONE, shown: None }
}
fn checked(q: Quantity) -> Q {
    if q.v.is_nan() { wrong("This has no value") } else if q.v.is_inf() { wrong("This is too large") } else { Ok(q) }
}
pub fn same(a: &Quantity, b: &Quantity, what: &str) -> Result<(), No> {
    if a.dim == b.dim || (a.v.is_zero() && a.dim == NONE) || (b.v.is_zero() && b.dim == NONE) { return Ok(()) }
    let name = |d: &Dim| if *d == NONE { "a plain number".into() } else { unit_ex(&units::choose(d).0, "").map_or("?".into(), |e| e.text()) };
    wrong(format!("Cannot {what} {} and {}", name(&a.dim), name(&b.dim)))
}
fn no_unit(q: &Quantity, what: &str) -> Result<(), No> {
    if q.dim == NONE { Ok(()) } else { wrong(format!("{what} needs a plain number, without a unit")) }
}

/// Value of a unit such as km/h.
fn unit_value(e: &Ex) -> Q {
    eval(e).map(|q| Quantity { shown: None, ..q })
}

pub fn eval(e: &Ex) -> Q {
    match e {
        Ex::Num(s) => checked(plain(num::parse(s))),
        Ex::Sym(s) => match &**s {
            "π" => Ok(plain(num::pi())),
            "e" => Ok(plain(num::e())),
            "i" => Err(No::NotReal),
            "∞" => wrong("Infinity works only in limits, sums and integrals"),
            s => wrong(format!("{s} has no value")),
        },
        Ex::Unit(u) => {
            let Some(x) = units::get(u) else { return wrong(if crate::money::code(u).is_some() { "The source has no rate for this currency".into() } else { format!("{u} is not a unit") }) };
            let shown = (x.dim != NONE).then(|| Shown { label: Rc::new(e.clone()), factor: x.factor.clone(), offset: units::offset(u) });
            Ok(Quantity { v: x.factor, dim: x.dim, shown })
        }
        Ex::Val(q, _) => Ok((**q).clone()),
        Ex::Neg(a) => {
            let q = eval(a)?;
            // −5 °C is below zero, not the opposite of 5 °C
            if let Some(Shown { factor, offset: Some(o), .. }) = &q.shown && matches!(&**a, Ex::Mul(..)) {
                let zero = num::mul(&num::parse(o), factor);
                return Ok(Quantity { v: num::sub(&num::mul(&zero, &num::int(2)), &q.v), ..q });
            }
            Ok(Quantity { v: q.v.neg(), ..q })
        }
        Ex::Pct(a) => {
            let q = eval(a)?;
            Ok(Quantity { v: num::div(&q.v, &num::int(100)), ..q })
        }
        Ex::Fact(a) => {
            let q = eval(a)?;
            no_unit(&q, "A factorial")?;
            if num::less(&num::int(100_000), &q.v) { return wrong("This is too large") }
            num::function("gamma", &num::add(&q.v, &num::int(1))).map_or(wrong("There is no such factorial"), |v| checked(plain(v)))
        }
        Ex::Add(a, b) | Ex::Sub(a, b) => {
            let minus = matches!(e, Ex::Sub(..));
            if b.percent() {
                let (a, b) = (eval(a)?, eval(b)?);
                let part = if minus { num::sub(&num::int(1), &b.v) } else { num::add(&num::int(1), &b.v) };
                return checked(Quantity { v: num::mul(&a.v, &part), ..a });
            }
            let (a, b) = (eval(a)?, eval(b)?);
            same(&a, &b, if minus { "subtract" } else { "add" })?;
            let v = if minus { num::sub(&a.v, &b.v) } else { num::add(&a.v, &b.v) };
            let dim = if a.dim == NONE { b.dim } else { a.dim };
            let shown = a.shown.or(b.shown.clone());
            // The difference of two temperatures is not a temperature.
            let shown = if minus && b.shown.is_some_and(|s| s.offset.is_some()) { None } else { shown };
            checked(Quantity { v, dim, shown })
        }
        Ex::Mul(a, b) => {
            if let Ex::Unit(u) = &**b && let Some(o) = units::offset(u) {
                let (a, u) = (eval(a)?, eval(b)?);
                no_unit(&a, "A temperature")?;
                return checked(Quantity { v: num::mul(&num::add(&a.v, &num::parse(o)), &u.v), ..u });
            }
            let (a, b) = (eval(a)?, eval(b)?);
            let dim: Dim = std::array::from_fn(|i| a.dim[i] + b.dim[i]);
            let shown = if b.dim == NONE { a.shown } else if a.dim == NONE { b.shown } else if dim == units::MONEY {
                // 8 h of 20 USD/h are dollars
                a.shown.iter().chain(&b.shown).find_map(|s| crate::money::unit_in(&s.label)).and_then(|u| eval(&u).ok()?.shown)
            } else { None };
            checked(Quantity { v: num::mul(&a.v, &b.v), dim, shown: shown.filter(|s| s.offset.is_none()) })
        }
        Ex::Div(a, b) => {
            let (a, b) = (eval(a)?, eval(b)?);
            if b.v.is_zero() { return wrong("Division by zero") }
            let shown = match (a.shown, b.shown) {
                (s, _) if b.dim == NONE => s,
                // 20 EUR/h stays a wage by the hour
                (Some(m), Some(t)) if a.dim == units::MONEY && b.dim[8] == 0 => Some(Shown { label: Rc::new(Ex::Div(m.label, t.label)), factor: num::div(&m.factor, &t.factor), offset: None }),
                _ => None,
            };
            checked(Quantity { v: num::div(&a.v, &b.v), dim: std::array::from_fn(|i| a.dim[i] - b.dim[i]), shown: shown.filter(|s| s.offset.is_none()) })
        }
        Ex::Pow(a, b) => {
            let (a, b) = (eval(a)?, eval(b)?);
            no_unit(&b, "An exponent")?;
            raise(a, &b.v)
        }
        Ex::Conv(a, u) => {
            let q = eval(a)?;
            if let Ex::Sym(_) = &**u { return Ok(q) }
            let to = unit_value(u)?;
            if q.dim != to.dim { same(&q, &to, "convert between")?; return wrong("These units do not match") }
            let offset = match &**u { Ex::Unit(n) => units::offset(n), _ => None };
            Ok(Quantity { shown: Some(Shown { label: u.clone(), factor: to.v, offset }), ..q })
        }
        Ex::Eq(..) => wrong("An equation: use solve(…, x)"),
        Ex::List(_) => wrong("A list works only inside solve"),
        Ex::Call(name, args) => function(name, args),
    }
}
fn raise(a: Quantity, b: &Num) -> Q {
    if a.v.is_zero() && b.is_negative() { return wrong("Division by zero") }
    let mut dim = NONE;
    for i in 0..9 {
        if a.dim[i] != 0 {
            let Some(d) = num::to_i64(&num::mul(&num::int(a.dim[i] as i64), b)) else { return wrong("This power of a unit is not possible") };
            dim[i] = d as i32;
        }
    }
    let one = num::sub(b, &num::int(1)).is_zero();
    num::power(&a.v, b).map_or(Err(No::NotReal), |v| checked(Quantity { v, dim, shown: a.shown.filter(|_| one) }))
}
fn function(name: &str, args: &[Ex]) -> Q {
    let a: Vec<Quantity> = args.iter().map(eval).collect::<Result<_, _>>()?;
    let real = |v: Option<Num>| v.map_or(Err(No::NotReal), |v| checked(plain(v)));
    let one = |f: &str| num::function(f, &a[0].v);
    let whole = |i: usize| num::to_i64(&a[i].v).filter(|_| a[i].dim == NONE).ok_or(No::Wrong(format!("{name} needs whole numbers")));
    match (name, a.len()) {
        ("sqrt", 1) => raise_root(&a[0], 2),
        ("cbrt", 1) => raise_root(&a[0], 3),
        ("root", 2) => {
            no_unit(&a[0], "root")?;
            match num::to_i64(&a[0].v) {
                Some(k) if k > 0 && k <= i32::MAX as i64 => raise_root(&a[1], k),
                _ if a[0].v.is_zero() => wrong("Division by zero"),
                _ => raise(a[1].clone(), &num::div(&num::int(1), &a[0].v)),
            }
        }
        ("abs", 1) => Ok(Quantity { v: a[0].v.abs(), ..a[0].clone() }),
        ("sign", 1) => real(one("sign")),
        ("floor" | "ceil" | "round" | "trunc", 1) => {
            // In the unit that was typed: round(5.4 km) is 5 km
            let f = a[0].shown.as_ref().map_or(num::int(1), |s| s.factor.clone());
            let v = num::function(name, &num::div(&a[0].v, &f)).ok_or(No::NotReal)?;
            Ok(Quantity { v: num::mul(&v, &f), ..a[0].clone() })
        }
        ("frac", 1) => real(one("frac")),
        ("round", 2) => {
            let f = num::power(&num::int(10), &num::int(Some(whole(1)?).filter(|d| d.abs() <= 60).ok_or(No::Wrong("round works with up to 60 digits".into()))?)).unwrap();
            let v = num::function("round", &num::mul(&a[0].v, &f)).unwrap();
            Ok(Quantity { v: num::div(&v, &f), ..a[0].clone() })
        }
        ("min" | "max", 1..) => {
            let mut best = a[0].clone();
            for q in &a[1..] {
                same(&best, q, "compare")?;
                if num::less(&q.v, &best.v) == (name == "min") { best = q.clone() }
            }
            Ok(best)
        }
        ("mod", 2) => {
            same(&a[0], &a[1], "divide")?;
            if a[1].v.is_zero() { return wrong("Division by zero") }
            let q = num::function("floor", &num::div(&a[0].v, &a[1].v)).unwrap();
            Ok(Quantity { v: num::sub(&a[0].v, &num::mul(&q, &a[1].v)), ..a[0].clone() })
        }
        ("atan2", 2) => {
            same(&a[0], &a[1], "compare")?;
            let (y, x) = (&a[0].v, &a[1].v);
            if x.is_zero() && y.is_zero() { return wrong("This angle has no value") }
            let half = num::div(&num::pi(), &num::int(2));
            Ok(plain(if x.is_zero() {
                if y.is_negative() { half.neg() } else { half }
            } else {
                let t = num::function("atan", &num::div(y, x)).unwrap();
                if !x.is_negative() { t } else if y.is_negative() { num::sub(&t, &num::pi()) } else { num::add(&t, &num::pi()) }
            }))
        }
        ("gcd" | "lcm", 2..) => {
            let mut r = whole(0)?.unsigned_abs() as u128;
            for i in 1..a.len() {
                let b = whole(i)?.unsigned_abs() as u128;
                let (mut x, mut y) = (r, b);
                while y != 0 { (x, y) = (y, x % y) }
                r = if name == "gcd" { x } else if x == 0 { 0 } else { (r / x).checked_mul(b).ok_or(No::Wrong("This is too large".into()))? };
            }
            Ok(plain(num::parse(&r.to_string())))
        }
        ("nCr" | "nPr", 2) => {
            let (m, k) = (whole(0)?, whole(1)?);
            if m < 0 || k < 0 { return wrong(format!("{name} needs positive numbers")) }
            if k > m { return Ok(plain(num::int(0))) }
            if m > 100_000 { return wrong("This is too large") }
            let k = if name == "nCr" { k.min(m - k) } else { k };
            let mut r = num::int(1);
            for j in 1..=k {
                r = num::mul(&r, &num::int(m - k + j));
                if name == "nCr" { r = num::div(&r, &num::int(j)) }
            }
            checked(plain(num::whole(&r).unwrap_or(r)))
        }
        ("log", 2) => {
            no_unit(&a[0], "log")?;
            no_unit(&a[1], "log")?;
            let (b, x) = (num::function("ln", &a[0].v).ok_or(No::NotReal)?, num::function("ln", &a[1].v).ok_or(No::NotReal)?);
            if b.is_zero() { wrong("Division by zero") } else { checked(plain(num::div(&x, &b))) }
        }
        ("ln" | "log" | "log2", 1) if a[0].v.is_zero() => wrong("The logarithm of zero is infinite"),
        // An angle this large holds no digits after the point.
        ("sin" | "cos" | "tan" | "cot" | "sec" | "csc", 1) if a[0].v.exponent().is_some_and(|x| x > 180) => wrong(format!("This angle is too large for {name}")),
        ("tan" | "cot" | "sec" | "csc", 1) => {
            no_unit(&a[0], name)?;
            let (s, c) = (one("sin").unwrap(), one("cos").unwrap());
            let (x, y) = match name { "tan" => (s, c), "cot" => (c, s), "sec" => (num::int(1), c), _ => (num::int(1), s) };
            if y.is_zero() { wrong(format!("{name} is infinite here")) } else { checked(plain(num::div(&x, &y))) }
        }
        ("gamma", 1) if num::to_i64(&a[0].v).is_some_and(|v| v <= 0) => wrong("gamma is infinite here"),
        ("sin" | "cos" | "asin" | "acos" | "atan" | "sinh" | "cosh" | "tanh" | "asinh" | "acosh" | "atanh" | "exp" | "ln" | "log" | "log2" | "gamma" | "erf", 1) => {
            no_unit(&a[0], name)?;
            if name == "gamma" && num::less(&num::int(100_000), &a[0].v) { return wrong("This is too large") }
            real(one(name))
        }
        _ => wrong(if crate::expr::PLAIN.contains(&name) { format!("{name} takes a different number of values") } else { format!("{name} is work for Maxima") }),
    }
}
fn raise_root(a: &Quantity, k: i64) -> Q {
    let mut dim = NONE;
    for i in 0..9 {
        if a.dim[i] as i64 % k != 0 { return wrong("This root of a unit is not possible") }
        dim[i] = a.dim[i] / k as i32;
    }
    let negative = a.v.is_negative() && !a.v.is_zero();
    let v = match k {
        1 => Some(a.v.clone()),
        2 => num::function("sqrt", &a.v),
        3 => num::function("cbrt", &a.v),
        _ if negative && k % 2 == 1 => num::power(&a.v.abs(), &num::div(&num::int(1), &num::int(k))).map(|v| v.neg()),
        _ if negative => None,
        _ => num::power(&a.v, &num::div(&num::int(1), &num::int(k))),
    };
    v.map_or(Err(No::NotReal), |v| checked(Quantity { v, dim, shown: None }))
}

/// A number the way it is shown: 1234.5 or 1.2345·10^12.
pub fn number(v: &Num, digits: usize) -> Ex {
    let exact = num::whole(v).filter(|w| !w.is_zero() && num::less(&w.abs(), &num::parse("1e40")));
    let (mut neg, mut d, mut e) = num::decimal(v, if exact.is_some() { 40.max(digits) } else { digits });
    // 2^100 is worth all its digits, 6.02e23 is not worth its zeros.
    let exact = exact.filter(|_| e < 15 || d.len() as i32 + 6 > e);
    if exact.is_none() { (neg, d, e) = num::decimal(v, digits) }
    let e10 = |m: String| Ex::Mul(Rc::new(n(m)), Rc::new(Ex::Pow(Rc::new(n("10")), Rc::new(if e < 0 { Ex::Neg(Rc::new(n((-e).to_string()))) } else { n(e.to_string()) }))));
    let r = if exact.is_some() || (-5..digits.clamp(10, 15) as i32).contains(&e) {
        n(if e < 0 {
            format!("0.{}{d}", "0".repeat((-e - 1) as usize))
        } else if d.len() as i32 > e + 1 {
            format!("{}.{}", &d[..e as usize + 1], &d[e as usize + 1..])
        } else {
            format!("{d}{}", "0".repeat((e + 1) as usize - d.len()))
        })
    } else {
        e10(if d.len() > 1 { format!("{}.{}", &d[..1], &d[1..]) } else { d })
    };
    if neg { Ex::Neg(Rc::new(r)) } else { r }
}
fn unit_ex(parts: &[(&'static str, i32)], prefix: &str) -> Option<Ex> {
    let mut e: Option<Ex> = None;
    let mut first = true;
    for (name, p) in parts {
        let u = Ex::Unit(if first { format!("{prefix}{name}") } else { name.to_string() }.into());
        let below = *p < 0 && e.is_some();
        let k = if below { -p } else { *p };
        let f = match k {
            12 => u,
            6 => call("sqrt", vec![u]),
            k if k % 12 == 0 => Ex::Pow(Rc::new(u), Rc::new(small(k / 12))),
            k => Ex::Pow(Rc::new(u), Rc::new(Ex::Div(Rc::new(small(k)), Rc::new(n("12"))))),
        };
        e = Some(match e { None => f, Some(a) if below => Ex::Div(Rc::new(a), Rc::new(f)), Some(a) => Ex::Mul(Rc::new(a), Rc::new(f)) });
        first = false;
    }
    e
}
fn small(k: i32) -> Ex {
    if k < 0 { Ex::Neg(Rc::new(n((-k).to_string()))) } else { n(k.to_string()) }
}
/// Puts a number and its unit side by side.
fn beside(v: Ex, unit: Ex) -> Ex {
    call("quantity", vec![v, unit])
}
pub fn show(q: &Quantity, digits: usize) -> Ex {
    if let Some(s) = &q.shown {
        let mut v = num::div(&q.v, &s.factor);
        if let Some(o) = s.offset { v = num::sub(&v, &num::parse(o)) }
        return beside(number(&v, digits), (*s.label).clone());
    }
    if q.dim == NONE { return number(&q.v, digits) }
    let (parts, takes) = units::choose(&q.dim);
    // The kilogram has its prefix built in.
    let gram = parts[0].0 == "g";
    let v = if gram { num::mul(&q.v, &num::int(1000)) } else { q.v.clone() };
    if !takes || v.is_zero() { return beside(number(&v, digits), unit_ex(&parts, "").unwrap()) }
    let (p, e) = units::prefix(num::decimal(&v, digits).2, parts[0].0);
    beside(number(&num::div(&v, &num::power(&num::int(10), &num::int(e as i64)).unwrap()), digits), unit_ex(&parts, p).unwrap())
}
/// Hexadecimal, binary and octal.
pub fn radix(q: &Quantity, to: &str) -> Result<Ex, No> {
    let v = num::to_i64(&q.v).filter(|_| q.dim == NONE).ok_or(No::Wrong(format!("Only whole numbers can be shown as {to}")))?;
    let (s, v) = (if v < 0 { "-" } else { "" }, v.unsigned_abs());
    Ok(sym(match to { "hex" => format!("{s}0x{v:X}"), "bin" => format!("{s}0b{v:b}"), _ => format!("{s}0o{v:o}") }))
}
