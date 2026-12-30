//! Numbers with about 95 digits: a thin layer over astro-float that also hides its rounding dust.
use astro_float::{BigFloat, Consts, Radix, RoundingMode};
use std::cell::RefCell;

pub type Num = BigFloat;
const P: usize = 320;
/// Results smaller than this part of their operands are rounding errors.
const DUST: i32 = 280;
const RM: RoundingMode = RoundingMode::ToEven;
thread_local!(static CC: RefCell<Consts> = RefCell::new(Consts::new().expect("memory for constants")));

fn cc<T>(f: impl FnOnce(&mut Consts) -> T) -> T {
    CC.with(|c| f(&mut c.borrow_mut()))
}
pub fn int(v: i64) -> Num {
    BigFloat::from_i64(v, P)
}
pub fn parse(s: &str) -> Num {
    cc(|c| BigFloat::parse(s, Radix::Dec, P, RM, c))
}
pub fn pi() -> Num {
    cc(|c| c.pi(P, RM))
}
pub fn e() -> Num {
    cc(|c| c.e(P, RM))
}
fn settle(r: Num, a: &Num, b: &Num) -> Num {
    match (r.exponent(), a.exponent().max(b.exponent())) {
        (Some(x), Some(m)) if !r.is_zero() && x < m - DUST => int(0),
        _ => r,
    }
}
pub fn add(a: &Num, b: &Num) -> Num {
    settle(a.add(b, P, RM), a, b)
}
pub fn sub(a: &Num, b: &Num) -> Num {
    settle(a.sub(b, P, RM), a, b)
}
pub fn mul(a: &Num, b: &Num) -> Num {
    a.mul(b, P, RM)
}
pub fn div(a: &Num, b: &Num) -> Num {
    a.div(b, P, RM)
}
pub fn less(a: &Num, b: &Num) -> bool {
    a.cmp(b).is_some_and(|c| c < 0)
}
/// The integer that `a` is, if only dust separates them.
pub fn whole(a: &Num) -> Option<Num> {
    let r = add(a, &parse("0.5")).floor();
    let d = sub(a, &r);
    (d.is_zero() || d.exponent().is_some_and(|x| x < a.exponent().unwrap_or(0).max(0) - DUST)).then_some(r)
}
pub fn to_i64(a: &Num) -> Option<i64> {
    let w = whole(a)?;
    let (neg, digits, exp) = decimal(&w, 20);
    if digits == "0" {
        return Some(0);
    }
    if !(0..18).contains(&exp) {
        return None;
    }
    let v: i64 = format!("{digits:0<width$}", width = exp as usize + 1).parse().ok()?;
    Some(if neg { -v } else { v })
}
/// Sign, digits without zeros at the end, and the power of ten of the first digit.
pub fn decimal(a: &Num, digits: usize) -> (bool, String, i32) {
    if a.is_zero() {
        return (false, "0".into(), 0);
    }
    let (sign, mut d, mut e) = cc(|c| a.convert_to_radix(Radix::Dec, RM, c)).expect("a finite number");
    let zeros = d.iter().take_while(|x| **x == 0).count();
    d.drain(..zeros);
    e -= zeros as i32;
    if d.len() > digits {
        let up = d[digits] >= 5;
        d.truncate(digits);
        if up {
            let mut i = digits;
            loop {
                if i == 0 {
                    d.insert(0, 1);
                    d.truncate(digits);
                    e += 1;
                    break;
                }
                i -= 1;
                if d[i] == 9 {
                    d[i] = 0;
                } else {
                    d[i] += 1;
                    break;
                }
            }
        }
    }
    while d.len() > 1 && d.last() == Some(&0) {
        d.pop();
    }
    (sign.is_negative(), d.iter().map(|x| (b'0' + x) as char).collect(), e - 1)
}
pub fn power(a: &Num, b: &Num) -> Option<Num> {
    if let Some(n) = to_i64(b).filter(|n| n.abs() < 1_000_000_000) {
        let r = a.powi(n.unsigned_abs() as usize, P, RM);
        return Some(if n < 0 { div(&int(1), &r) } else { r });
    }
    if a.is_negative() { None } else if a.is_zero() { Some(int(0)) } else { Some(cc(|c| a.pow(b, P, RM, c))) }
}
/// Functions of one real number; None where the result is not real.
pub fn function(name: &str, a: &Num) -> Option<Num> {
    let one = int(1);
    let out = less(&one, &a.abs());
    let clean = |r: Num| if r.exponent().is_some_and(|x| x < -DUST) { int(0) } else { r };
    Some(match name {
        "sqrt" => if a.is_negative() && !a.is_zero() { return None } else { a.sqrt(P, RM) },
        "cbrt" => a.cbrt(P, RM),
        "exp" => cc(|c| a.exp(P, RM, c)),
        "ln" | "log" | "log2" if a.is_negative() || a.is_zero() => return None,
        "ln" => cc(|c| a.ln(P, RM, c)),
        "log" => cc(|c| a.log10(P, RM, c)),
        "log2" => cc(|c| a.log2(P, RM, c)),
        "sin" => clean(cc(|c| a.sin(P, RM, c))),
        "cos" => clean(cc(|c| a.cos(P, RM, c))),
        "asin" | "acos" if out => return None,
        "asin" => cc(|c| a.asin(P, RM, c)),
        "acos" => cc(|c| a.acos(P, RM, c)),
        "atan" => cc(|c| a.atan(P, RM, c)),
        "sinh" => cc(|c| a.sinh(P, RM, c)),
        "cosh" => cc(|c| a.cosh(P, RM, c)),
        "tanh" => cc(|c| a.tanh(P, RM, c)),
        "asinh" => cc(|c| a.asinh(P, RM, c)),
        "acosh" if less(a, &one) => return None,
        "acosh" => cc(|c| a.acosh(P, RM, c)),
        "atanh" if !less(&a.abs(), &one) => return None,
        "atanh" => cc(|c| a.atanh(P, RM, c)),
        "abs" => a.abs(),
        "sign" => if a.is_zero() { int(0) } else if a.is_negative() { int(-1) } else { one },
        "trunc" => { let f = if a.is_negative() { function("ceil", a)? } else { function("floor", a)? }; f }
        "frac" => sub(a, &function("trunc", a)?),
        "floor" => whole(a).unwrap_or_else(|| a.floor()),
        "ceil" => whole(a).unwrap_or_else(|| a.ceil()),
        "round" => if a.is_negative() { sub(a, &parse("0.5")).ceil() } else { add(a, &parse("0.5")).floor() },
        "gamma" => gamma(a)?,
        "erf" => erf(a),
        _ => return None,
    })
}
fn erf(x: &Num) -> Num {
    if less(&int(12), &x.abs()) {
        return function("sign", x).unwrap();
    }
    let (sq, mut term, mut sum) = (mul(x, x), x.clone(), x.clone());
    for n in 1..2000 {
        term = div(&mul(&term, &sq), &int(-n));
        let t = div(&term, &int(2 * n + 1));
        sum = sum.add(&t, P, RM);
        if t.is_zero() || t.exponent().unwrap_or(0) < -(P as i32) {
            break;
        }
    }
    div(&mul(&int(2), &sum), &pi().sqrt(P, RM))
}
fn gamma(x: &Num) -> Option<Num> {
    if let Some(n) = to_i64(x) {
        if n <= 0 {
            return None;
        }
        if n < 3000 {
            return Some((2..n).fold(int(1), |r, k| mul(&r, &int(k))));
        }
    }
    if x.is_negative() {
        let s = function("sin", &mul(&pi(), x))?;
        return Some(div(&pi(), &mul(&s, &gamma(&sub(&int(1), x))?)));
    }
    // Stirling's series, after moving the argument up to where it converges.
    let (mut z, mut below) = (x.clone(), int(1));
    while less(&z, &int(110)) {
        below = mul(&below, &z);
        z = add(&z, &int(1));
    }
    let mut b = vec![int(1)];
    for m in 1..=60usize {
        let mut c = int(1);
        let mut s = int(0);
        for (k, bk) in b.iter().enumerate() {
            s = s.add(&mul(&c, bk), P, RM);
            c = div(&mul(&c, &int((m + 1 - k) as i64)), &int(k as i64 + 1));
        }
        b.push(if m > 1 && m % 2 == 1 { int(0) } else { div(&s, &int(-(m as i64 + 1))) });
    }
    let half = parse("0.5");
    let mut l = add(&sub(&mul(&sub(&z, &half), &function("ln", &z)?), &z), &mul(&half, &function("ln", &mul(&int(2), &pi()))?));
    let mut p = z.clone();
    for k in 1..=30i64 {
        l = l.add(&div(&b[2 * k as usize], &mul(&int(2 * k * (2 * k - 1)), &p)), P, RM);
        p = mul(&p, &mul(&z, &z));
    }
    Some(div(&function("exp", &l)?, &below))
}
