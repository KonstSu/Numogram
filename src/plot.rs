//! Plots without a window: a formula becomes a small program for f64, sampled anew for every view.
use crate::{
    diagram::Diagram,
    eval::{self, No, Quantity, Shown},
    expr::Ex,
    num::{self, Num},
    units::{self, Dim, NONE},
};
use std::{f64::consts::PI, rc::Rc};

pub const MOST: usize = 5;

/// The program of a curve. Values are in SI units.
#[derive(Clone, Debug)]
pub enum Node {
    K(f64),
    /// A variable by its place.
    V(usize),
    /// Functions, and their names in serve.jl
    F(fn(f64) -> f64, &'static str, Box<Node>),
    G(fn(f64, f64) -> f64, &'static str, Box<Node>, Box<Node>),
}
use Node::*;
impl Node {
    pub fn at(&self, x: &[f64]) -> f64 {
        match self {
            K(v) => *v,
            V(i) => x[*i],
            F(f, _, a) => f(a.at(x)),
            G(f, _, a, b) => f(a.at(x), b.at(x)),
        }
    }
    /// The same for Julia; its numbers go to a list, so that the text does not depend on them.
    pub fn julia(&self, place: &dyn Fn(usize) -> String, numbers: &mut Vec<f64>) -> String {
        match self {
            K(v) => { numbers.push(*v); format!("p[{}]", numbers.len()) }
            V(i) => place(*i),
            F(_, n, a) => format!("q_{n}({})", a.julia(place, numbers)),
            G(_, n, a, b) => {
                let (a, b) = (a.julia(place, numbers), b.julia(place, numbers));
                if n.len() == 1 { format!("({a}{n}{b})") } else { format!("q_{n}({a},{b})") }
            }
        }
    }
    pub fn zero(&self) -> bool {
        matches!(self, K(v) if *v == 0.0)
    }
}
#[derive(Debug)]
pub struct Curve {
    pub name: Ex,
    source: Source,
}
#[derive(Debug)]
enum Source {
    Formula(Node),
    /// A signal of a diagram.
    Signal(Rc<Diagram>, usize),
}
impl Curve {
    pub fn at(&self, x: f64) -> f64 {
        match &self.source { Source::Formula(n) => n.at(&[x]), Source::Signal(d, i) => d.at(*i, x) }
    }
}
/// How the numbers of an axis are written: SI value / factor, then the unit.
#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    pub factor: f64,
    pub name: String,
}
/// x from, to; y from, to
pub type Window = [f64; 4];
#[derive(Debug)]
pub struct Plot {
    pub x: String,
    pub curves: Vec<Curve>,
    pub window: Window,
    dims: [Dim; 2],
    wished: [Option<Shown>; 2],
    /// The range was given in parts of π, or in degrees.
    pi: bool,
    degrees: bool,
    /// The curves are signals of a diagram.
    pub signals: bool,
}
/// Range of an axis as it was typed, with the values put in.
pub struct Range(pub Quantity, pub Quantity, pub Ex);

pub fn float(v: &Num) -> f64 {
    if v.is_nan() { return f64::NAN }
    if v.is_zero() { return 0.0 }
    if v.is_inf() { return if v.is_negative() { f64::NEG_INFINITY } else { f64::INFINITY } }
    let (neg, d, e) = num::decimal(v, 17);
    format!("{}{d}e{}", if neg { "-" } else { "" }, e + 1 - d.len() as i32).parse().unwrap_or(f64::NAN)
}

pub fn make(x: &str, curves: Vec<(Ex, Ex)>, xs: Option<Range>, ys: Option<Range>) -> Result<Plot, String> {
    let bounds = |r: &Range, axis: &str| -> Result<(f64, f64, Dim, Option<Shown>), String> {
        eval::same(&r.0, &r.1, "join").map_err(said)?;
        let (a, b) = (float(&r.0.v), float(&r.1.v));
        if !(a.is_finite() && b.is_finite()) || a == b { return Err(format!("The range of {axis} needs two different numbers")) }
        let dim = if r.0.dim == NONE { r.1.dim } else { r.0.dim };
        Ok((a.min(b), a.max(b), dim, r.1.shown.clone().or(r.0.shown.clone()).filter(|s| s.offset.is_none())))
    };
    let has = |name: &str| xs.as_ref().is_some_and(|r| r.2.any(&|e| matches!(e, Ex::Sym(s) | Ex::Unit(s) if &**s == name)));
    let (pi, degrees) = (has("π"), has("°") || has("deg"));
    let (x0, x1, xdim, xshown) = match &xs { Some(r) => bounds(r, x)?, None => (-10.0, 10.0, NONE, None) };
    let mut made: Vec<Curve> = vec![];
    let mut something = false;
    let (mut ydim, mut yshown) = (None, None);
    for (name, e) in curves {
        let (program, dim) = compile(&e, &[(x.to_string(), xdim)])?;
        if let Ex::Conv(_, u) = &e && let Ok(q) = eval::eval(u) { yshown = q.shown }
        if !program.zero() {
            something = true;
            match ydim {
                None => ydim = Some(dim),
                Some(d) if d != dim => return Err(said(clash(&d, &dim, "draw together"))),
                _ => {}
            }
        }
        made.push(Curve { name, source: Source::Formula(program) });
    }
    let mut ydim = ydim.unwrap_or(NONE);
    let (y0, y1) = match &ys {
        Some(r) => {
            let (a, b, dim, shown) = bounds(r, "y")?;
            if dim != ydim && something { return Err(said(clash(&dim, &ydim, "draw together"))) }
            ydim = dim;
            yshown = yshown.or(shown);
            (a, b)
        }
        None => fitting(&made, x0, x1),
    };
    Ok(Plot { x: x.into(), curves: made, window: [x0, x1, y0, y1], dims: [xdim, ydim], wished: [xshown, yshown], pi: pi && xdim == NONE, degrees, signals: false })
}
/// The course of signals that have one unit in common.
pub fn signals(d: &Rc<Diagram>, which: &[usize]) -> Plot {
    let curves: Vec<Curve> = which.iter().map(|i| Curve { name: d.signals[*i].shown(), source: Source::Signal(d.clone(), *i) }).collect();
    let (x0, x1) = d.span;
    let (y0, y1) = fitting(&curves, x0, x1);
    let ydim = which.iter().map(|i| d.signals[*i].dim).find(|d| *d != NONE).unwrap_or(NONE);
    Plot { x: d.time.clone(), curves, window: [x0, x1, y0, y1], dims: [d.tdim, ydim], wished: [d.tshown.clone(), None], pi: false, degrees: false, signals: true }
}
pub fn said(n: No) -> String {
    match n { No::Wrong(s) => s, No::NotReal => "This has no real value".into() }
}
pub fn clash(a: &Dim, b: &Dim, what: &str) -> No {
    let q = |d: &Dim| Quantity { v: num::int(1), dim: *d, shown: None };
    eval::same(&q(a), &q(b), what).err().unwrap_or(No::NotReal)
}

pub type C = Result<(Node, Dim), String>;
pub fn compile(e: &Ex, vars: &[(String, Dim)]) -> C {
    // A step is known only here, even that of a number.
    if !e.any(&|e| matches!(e, Ex::Sym(s) if vars.iter().any(|v| *v.0 == **s)) || matches!(e, Ex::Call(f, _) if &**f == "step")) {
        return match eval::eval(e) {
            Ok(q) => Ok((K(float(&q.v)), q.dim)),
            Err(No::NotReal) => Ok((K(f64::NAN), NONE)),
            Err(No::Wrong(s)) => Err(s),
        };
    }
    let go = |e: &Ex| compile(e, vars);
    let plain = |e: &Ex, what: &str| -> Result<Node, String> {
        let (a, d) = go(e)?;
        if d == NONE { Ok(a) } else { Err(format!("{what} needs a plain number, without a unit")) }
    };
    let g = |f: fn(f64, f64) -> f64, name: &'static str, a: Node, b: Node| G(f, name, Box::new(a), Box::new(b));
    let f = |f: fn(f64) -> f64, name: &'static str, a: Node| F(f, name, Box::new(a));
    let alike = |a: (Node, Dim), b: (Node, Dim), what: &str| -> Result<(Node, Node, Dim), String> {
        if a.1 != b.1 && !(a.0.zero() && a.1 == NONE) && !(b.0.zero() && b.1 == NONE) { return Err(said(clash(&a.1, &b.1, what))) }
        let d = if a.1 == NONE { b.1 } else { a.1 };
        Ok((a.0, b.0, d))
    };
    Ok(match e {
        Ex::Sym(s) => {
            let i = vars.iter().position(|v| *v.0 == **s).unwrap();
            (V(i), vars[i].1)
        }
        Ex::Neg(a) => { let (a, d) = go(a)?; (f(|a| -a, "neg", a), d) }
        Ex::Pct(a) => (f(|a| a / 100.0, "percent", plain(a, "%")?), NONE),
        Ex::Fact(a) => (f(|a| gamma(a + 1.0), "factorial", plain(a, "A factorial")?), NONE),
        Ex::Add(a, b) | Ex::Sub(a, b) => {
            let minus = matches!(e, Ex::Sub(..));
            if b.percent() {
                let (a, d) = go(a)?;
                return Ok((g(if minus { |a, b| a * (1.0 - b) } else { |a, b| a * (1.0 + b) }, if minus { "less" } else { "more" }, a, go(b)?.0), d));
            }
            let (a, b, d) = alike(go(a)?, go(b)?, if minus { "subtract" } else { "add" })?;
            (g(if minus { |a, b| a - b } else { |a, b| a + b }, if minus { "-" } else { "+" }, a, b), d)
        }
        Ex::Mul(a, b) => {
            // x °C
            if let Ex::Unit(u) = &**b && let Some(o) = units::offset(u) {
                let ((u, d), a) = (go(b)?, plain(a, "A temperature")?);
                return Ok((g(|a, b| a * b, "*", g(|a, b| a + b, "+", a, K(float(&num::parse(o)))), u), d));
            }
            let ((a, c), (b, d)) = (go(a)?, go(b)?);
            (g(|a, b| a * b, "*", a, b), std::array::from_fn(|i| c[i] + d[i]))
        }
        Ex::Div(a, b) => {
            let ((a, c), (b, d)) = (go(a)?, go(b)?);
            (g(|a, b| a / b, "/", a, b), std::array::from_fn(|i| c[i] - d[i]))
        }
        Ex::Pow(a, b) => {
            let ((a, d), b) = (go(a)?, plain(b, "An exponent")?);
            let d = match b { K(k) => power_of(&d, k)?, _ if d == NONE => d, _ => return Err("The base needs a plain number, without a unit".into()) };
            match b { K(2.0) => (f(|a| a * a, "square", a), d), b => (g(f64::powf, "pow", a, b), d) }
        }
        Ex::Conv(a, u) => {
            let a = go(a)?;
            if let Ex::Sym(_) = &**u { return Err("A curve cannot be drawn in this form".into()) }
            let u = eval::eval(u).map_err(said)?;
            if a.1 != u.dim { return Err(said(clash(&a.1, &u.dim, "convert between"))) }
            a
        }
        Ex::Eq(..) => return Err("Only y = f(x) can be drawn so far: write the right side alone".into()),
        Ex::List(_) => return Err("A list inside a formula cannot be drawn".into()),
        Ex::Call(name, a) => {
            let one = |h: fn(f64) -> f64, n: &'static str| -> C { Ok((f(h, n, plain(&a[0], name)?), NONE)) };
            match (&**name, a.len()) {
                ("quantity", 2) => return go(&Ex::Mul(Rc::new(a[0].clone()), Rc::new(a[1].clone()))),
                ("sqrt", 1) => { let (a, d) = go(&a[0])?; (f(f64::sqrt, "sqrt", a), power_of(&d, 0.5)?) }
                ("cbrt", 1) => { let (a, d) = go(&a[0])?; (f(f64::cbrt, "cbrt", a), power_of(&d, 1.0 / 3.0)?) }
                ("root", 2) => {
                    let (k, (b, d)) = (plain(&a[0], "root")?, go(&a[1])?);
                    let d = match k { K(k) => power_of(&d, 1.0 / k)?, _ if d == NONE => d, _ => return Err("This root of a unit is not possible".into()) };
                    (g(|k, v| if v < 0.0 && k % 2.0 != 0.0 && k.fract() == 0.0 { -(-v).powf(1.0 / k) } else { v.powf(1.0 / k) }, "root", k, b), d)
                }
                ("abs", 1) => { let (a, d) = go(&a[0])?; (f(f64::abs, "abs", a), d) }
                ("sign", 1) => (f(|v| if v == 0.0 { 0.0 } else { v.signum() }, "sign", go(&a[0])?.0), NONE),
                ("round", 2) => (g(|v, d| { let k = 10f64.powf(d); (v * k).round() / k }, "places", plain(&a[0], "round")?, plain(&a[1], "round")?), NONE),
                ("min" | "max", 1..) => {
                    let mut all = a.iter().map(go);
                    let mut best = all.next().unwrap()?;
                    for q in all {
                        let (l, r, d) = alike(best, q?, "compare")?;
                        best = (g(if &**name == "min" { |a, b| if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) } } else { |a, b| if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) } }, if &**name == "min" { "min" } else { "max" }, l, r), d);
                    }
                    best
                }
                ("mod", 2) => { let (l, r, d) = alike(go(&a[0])?, go(&a[1])?, "divide")?; (g(|a, b| a - b * (a / b).floor(), "mod", l, r), d) }
                ("atan2", 2) => { let (l, r, _) = alike(go(&a[0])?, go(&a[1])?, "compare")?; (g(f64::atan2, "atan2", l, r), NONE) }
                ("log", 2) => (g(|b, v| v.ln() / b.ln(), "logbase", plain(&a[0], "log")?, plain(&a[1], "log")?), NONE),
                // On from here: step(t - 2 s)
                ("step", 1) => (f(|v| if v.is_nan() { v } else if v >= 0.0 { 1.0 } else { 0.0 }, "step", go(&a[0])?.0), NONE),
                ("floor", 1) => one(f64::floor, "floor")?,
                ("ceil", 1) => one(f64::ceil, "ceil")?,
                ("round", 1) => one(f64::round, "round")?,
                ("trunc", 1) => one(f64::trunc, "trunc")?,
                ("frac", 1) => one(f64::fract, "frac")?,
                ("sin", 1) => one(f64::sin, "sin")?,
                ("cos", 1) => one(f64::cos, "cos")?,
                ("tan", 1) => one(f64::tan, "tan")?,
                ("cot", 1) => one(|v| 1.0 / v.tan(), "cot")?,
                ("sec", 1) => one(|v| 1.0 / v.cos(), "sec")?,
                ("csc", 1) => one(|v| 1.0 / v.sin(), "csc")?,
                ("asin", 1) => one(f64::asin, "asin")?,
                ("acos", 1) => one(f64::acos, "acos")?,
                ("atan", 1) => one(f64::atan, "atan")?,
                ("sinh", 1) => one(f64::sinh, "sinh")?,
                ("cosh", 1) => one(f64::cosh, "cosh")?,
                ("tanh", 1) => one(f64::tanh, "tanh")?,
                ("asinh", 1) => one(f64::asinh, "asinh")?,
                ("acosh", 1) => one(f64::acosh, "acosh")?,
                ("atanh", 1) => one(f64::atanh, "atanh")?,
                ("exp", 1) => one(f64::exp, "exp")?,
                ("ln", 1) => one(f64::ln, "ln")?,
                ("log", 1) => one(f64::log10, "log10")?,
                ("log2", 1) => one(f64::log2, "log2")?,
                ("gamma", 1) => one(gamma, "gamma")?,
                ("erf", 1) => one(erf, "erf")?,
                _ => return Err(format!("{name} cannot be drawn")),
            }
        }
        Ex::Num(_) | Ex::Unit(_) | Ex::Val(..) => unreachable!("has no name in it"),
    })
}
pub fn power_of(d: &Dim, k: f64) -> Result<Dim, String> {
    let mut out = NONE;
    for i in 0..9 {
        let v = d[i] as f64 * k;
        if (v - v.round()).abs() > 1e-9 { return Err("This power of a unit is not possible".into()) }
        out[i] = v.round() as i32;
    }
    Ok(out)
}
/// Lanczos, about 15 digits.
fn gamma(x: f64) -> f64 {
    if x <= 0.0 && x.fract() == 0.0 { return f64::NAN }
    if x < 0.5 { return PI / ((PI * x).sin() * gamma(1.0 - x)) }
    if x > 171.7 { return f64::INFINITY }
    const C: [f64; 9] = [0.999_999_999_999_809_9, 676.520_368_121_885_1, -1_259.139_216_722_402_8, 771.323_428_777_653_1, -176.615_029_162_140_6, 12.507_343_278_686_905, -0.138_571_095_265_720_12, 9.984_369_578_019_572e-6, 1.505_632_735_149_311_6e-7];
    let x = x - 1.0;
    let t = x + 7.5;
    let s = C[1..].iter().enumerate().fold(C[0], |s, (i, c)| s + c / (x + i as f64 + 1.0));
    // In two halves, or the power overflows before the exponential brings it back.
    let p = t.powf((x + 0.5) / 2.0);
    (2.0 * PI).sqrt() * p * (-t).exp() * p * s
}
fn erf(x: f64) -> f64 {
    let a = x.abs();
    if a > 6.0 { return x.signum() }
    if a < 2.5 {
        let (mut term, mut sum, mut k) = (x, x, 0.0);
        while term.abs() > 1e-17 * sum.abs() { k += 1.0; term *= -x * x / k; sum += term / (2.0 * k + 1.0) }
        return sum * 2.0 / PI.sqrt();
    }
    // Continued fraction of the complement
    let c = (1..=60).rev().fold(a, |c, k| a + k as f64 / 2.0 / c);
    x.signum() * (1.0 - (-a * a).exp() / PI.sqrt() / c)
}

/// Limits for y that show the curves: whole where they are bounded, their main part where they run off to infinity.
fn fitting(curves: &[Curve], x0: f64, x1: f64) -> (f64, f64) {
    const N: usize = 801;
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for c in curves {
        let x = |i: usize| x0 + (x1 - x0) * i as f64 / (N - 1) as f64;
        let y: Vec<f64> = (0..N).map(|i| c.at(x(i))).collect();
        let mut ends = [0.0; 2];
        let mut wild = false;
        let mut sorted: Vec<f64> = y.iter().copied().filter(|v| v.is_finite()).collect();
        if sorted.is_empty() { continue }
        sorted.sort_by(f64::total_cmp);
        let middle = sorted[sorted.len() / 2];
        for (side, end) in [(-1.0, 0), (1.0, 1)] {
            let Some(i) = (0..N).filter(|i| y[*i].is_finite()).max_by(|a, b| (side * y[*a]).total_cmp(&(side * y[*b]))) else { continue };
            // Looks closer around the outermost sample: a peak has an end, a pole has none.
            let (mut a, mut b, mut best) = (x(i.saturating_sub(1)), x((i + 1).min(N - 1)), y[i]);
            for _ in 0..24 {
                let p = |k: usize| a + (b - a) * k as f64 / 8.0;
                let Some(k) = (0..=8).filter(|k| c.at(p(*k)).is_finite()).max_by(|l, r| (side * c.at(p(*l))).total_cmp(&(side * c.at(p(*r))))) else { break };
                if side * c.at(p(k)) > side * best { best = c.at(p(k)) }
                (a, b) = (p(k.saturating_sub(1)), p((k + 1).min(8)));
            }
            if (best - middle).abs() > 4.0 * (y[i] - middle).abs() { wild = true }
            ends[end] = best;
        }
        if wild {
            let part = |q: f64| sorted[((sorted.len() - 1) as f64 * q) as usize];
            let (a, b) = (part(0.06), part(0.94));
            let more = (b - a) * 0.4;
            ends = [(a - more).max(ends[0]), (b + more).min(ends[1])];
        }
        low = low.min(ends[0]);
        high = high.max(ends[1]);
    }
    if low > high { return (-1.0, 1.0) }
    // Rounding noise of a constant is not a shape.
    if high - low <= 1e-12 * low.abs().max(high.abs()) {
        let d = if low == 0.0 { 1.0 } else { low.abs() * 0.5 };
        return (low - d, high + d);
    }
    let d = (high - low) * 0.07;
    (low - d, high + d)
}

impl PartialEq for Plot {
    fn eq(&self, o: &Plot) -> bool { std::ptr::eq(self, o) }
}
impl Plot {
    pub fn trace_is_empty(&self, c: &Curve) -> bool {
        let [a, b, ..] = self.window;
        (0..=400).all(|i| !c.at(a + (b - a) * i as f64 / 400.0).is_finite())
    }
    /// The lines of a curve in a field of w × h points, y downwards. Gaps and jumps separate them.
    pub fn trace(&self, curve: usize, [x0, x1, y0, y1]: Window, w: f64, h: f64) -> Vec<Vec<(f64, f64)>> {
        let c = &self.curves[curve];
        let count = (w * 2.0).max(2.0) as usize;
        let at = |p: f64| c.at(x0 + (x1 - x0) * p / w);
        let row = |y: f64| ((y1 - y) / (y1 - y0) * h).clamp(-4.0 * h, 5.0 * h);
        let mut lines: Vec<Vec<(f64, f64)>> = vec![vec![]];
        let mut before: Option<(f64, f64)> = None;
        for i in 0..=count {
            let p = w * i as f64 / count as f64;
            let y = at(p);
            if let Some((q, z)) = before {
                match (z.is_finite(), y.is_finite()) {
                    (true, true) if (row(y) - row(z)).abs() > if self.signals { 0.5 } else { 6.0 } => {
                        // Steep, or a jump? A steep piece shrinks when it is halved.
                        let (mut a, mut b) = ((q, z), (p, y));
                        let whole = (y - z).abs();
                        let mut jump = true;
                        for _ in 0..40 {
                            let m = (a.0 + b.0) / 2.0;
                            if m <= a.0 || m >= b.0 { break }
                            let v = at(m);
                            if !v.is_finite() { break }
                            if (v - a.1).abs() > (b.1 - v).abs() { b = (m, v) } else { a = (m, v) }
                            if (b.1 - a.1).abs() < whole * 0.4 { jump = false; break }
                        }
                        if jump {
                            lines.last_mut().unwrap().push((a.0, row(a.1)));
                            // A signal that jumps is drawn as a stair, a pole of a function is a gap.
                            if self.signals { lines.last_mut().unwrap().push((b.0, row(b.1))) } else { lines.push(vec![(b.0, row(b.1))]) }
                        }
                    }
                    (true, false) | (false, true) => {
                        // Up to the edge of where the function exists
                        let (mut good, mut bad) = if z.is_finite() { ((q, z), p) } else { ((p, y), q) };
                        for _ in 0..40 {
                            let m = (good.0 + bad) / 2.0;
                            let v = at(m);
                            if v.is_finite() { good = (m, v) } else { bad = m }
                        }
                        if z.is_finite() { lines.last_mut().unwrap().push((good.0, row(good.1))); lines.push(vec![]) } else { lines.last_mut().unwrap().push((good.0, row(good.1))) }
                    }
                    _ => {}
                }
            }
            if y.is_finite() { lines.last_mut().unwrap().push((p, row(y))) }
            before = Some((p, y));
        }
        lines.retain(|l| l.len() > 1);
        lines
    }
    /// Unit for an axis (0: x, 1: y) in this window.
    pub fn unit(&self, axis: usize, w: &Window) -> Unit {
        if axis == 0 && self.degrees { return Unit { factor: PI / 180.0, name: "°".into() } }
        let dim = self.dims[axis];
        if dim == NONE { return Unit { factor: 1.0, name: String::new() } }
        let most = w[2 * axis].abs().max(w[2 * axis + 1].abs());
        let q = Quantity { v: num::parse(&format!("{most:e}")), dim, shown: self.wished[axis].clone() };
        match eval::show(&q, 15) {
            Ex::Call(_, l) if l.len() == 2 => Unit { factor: eval::eval(&l[0]).map_or(1.0, |v| most / float(&v.v)), name: l[1].text() },
            _ => Unit { factor: 1.0, name: String::new() },
        }
    }
    pub fn pi_ticks(&self, axis: usize) -> bool {
        axis == 0 && self.pi
    }
    /// k > 1 comes closer, around the point x, y. None where numbers have no more digits to give.
    pub fn zoomed(w: &Window, x: f64, y: f64, kx: f64, ky: f64) -> Option<Window> {
        let r = [x + (w[0] - x) / kx, x + (w[1] - x) / kx, y + (w[2] - y) / ky, y + (w[3] - y) / ky];
        let fine = |a: f64, b: f64| b - a > a.abs().max(b.abs()) * 1e-11 && b - a > 1e-280 && b - a < 1e280;
        (r.iter().all(|v| v.is_finite()) && fine(r[0], r[1]) && fine(r[2], r[3])).then_some(r)
    }
    /// The window as arguments of `plot`.
    pub fn arguments(&self, w: &Window) -> String {
        let side = |axis: usize, name: &str| {
            let u = self.unit(axis, w);
            let (a, b) = (w[2 * axis] / u.factor, w[2 * axis + 1] / u.factor);
            let gap = if ["", "°"].contains(&&*u.name) { "" } else { " " };
            let t = |v| format!("{}{gap}{}", written(v, (b - a) / 2000.0), u.name);
            format!("{name} = {}..{}", t(a), t(b))
        };
        format!("{}, {}", side(0, &self.x), side(1, "y"))
    }
    /// For the terminal.
    pub fn text(&self) -> String {
        format!("plot: {}", self.arguments(&self.window))
    }
}

/// A number rounded to what matters at this step, in a form that can be typed.
pub fn written(v: f64, step: f64) -> String {
    let places = (-step.abs().log10().floor()).clamp(-300.0, 300.0) as i32;
    let size = v.abs().max(step.abs());
    if (1e-4..1e7).contains(&size) {
        let s = format!("{v:.*}", places.clamp(0, 15) as usize);
        let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
        return if s == "-0" { "0".into() } else { s.into() };
    }
    let digits = (size.log10().floor() as i32 + places).clamp(0, 15) as usize;
    let s = format!("{v:.digits$e}");
    let (m, e) = s.split_once('e').unwrap();
    let m = if m.contains('.') { m.trim_end_matches('0').trim_end_matches('.') } else { m };
    if ["0", "-0"].contains(&m) { "0".into() } else { format!("{m}e{e}") }
}
/// The same for the eye: 1.5·10⁻⁷, with a real minus.
pub fn readable(v: f64, step: f64) -> String {
    let s = written(v, step);
    match s.split_once('e') { Some((m, e)) => format!("{}{}", m.replace('-', "−"), ten(e.parse().unwrap())), None => s.replace('-', "−") }
}
fn ten(e: i32) -> String {
    let up = |c: char| match c { '-' => '⁻', '1' => '¹', '2' => '²', '3' => '³', c => char::from_u32('⁰' as u32 + c as u32 - '0' as u32).unwrap() };
    format!("·10{}", e.to_string().chars().map(up).collect::<String>())
}

pub struct Ticks {
    /// Place from 0 to 1 along the axis, and the text.
    pub at: Vec<(f64, String)>,
    /// A power of ten taken out of all of them.
    pub power: String,
}
/// Round steps, as many as fit when a letter takes `letter` of `length`; 0 for labels above each other.
pub fn ticks(from: f64, to: f64, length: f64, letter: f64, pi: bool) -> Ticks {
    let span = to - from;
    let fits = |step: f64, at: &[(f64, String)]| {
        let widest = at.iter().map(|t| t.1.chars().count()).max().unwrap_or(0) as f64;
        step / span * length >= if letter > 0.0 { (widest * letter + 18.0).max(44.0) } else { 34.0 }
    };
    if pi {
        for (up, down) in [(1, 12), (1, 6), (1, 4), (1, 2), (1, 1), (2, 1), (5, 1), (10, 1), (20, 1), (50, 1)] {
            let step = PI * up as f64 / down as f64;
            let (a, b) = ((from / step - 1e-9).ceil() as i64, (to / step + 1e-9).floor() as i64);
            if b - a > 60 { continue }
            let at: Vec<_> = (a..=b).map(|k| ((k as f64 * step - from) / span, part_of_pi(k * up, down))).collect();
            if fits(step, &at) {
                if at.len() < 3 { break }
                return Ticks { at, power: String::new() };
            }
        }
    }
    let most = from.abs().max(to.abs());
    let e = most.log10().floor() as i32;
    let e = if (-3..6).contains(&e) { 0 } else { e };
    let scale = 10f64.powi(e);
    let mut last = Ticks { at: vec![], power: String::new() };
    for count in (1..=12).rev() {
        let raw = span / count as f64;
        let base = 10f64.powf(raw.log10().floor());
        let step = [1.0, 2.0, 5.0, 10.0].iter().map(|k| k * base).find(|s| *s >= raw * 0.999).unwrap_or(raw);
        let places = (-(step / scale).log10() - 1e-9).ceil().clamp(0.0, 15.0) as usize;
        let (a, b) = ((from / step - 1e-9).ceil(), (to / step + 1e-9).floor());
        let at: Vec<_> = (0..=(b - a).max(0.0) as usize).map(|i| {
            let k = a + i as f64;
            let s = format!("{:.places$}", k * step / scale + 0.0);
            ((k * step - from) / span, s.replace('-', "−"))
        }).collect();
        let good = fits(step, &at);
        last = Ticks { at, power: if e == 0 { String::new() } else { ten(e) } };
        if good { break }
    }
    last
}
fn part_of_pi(up: i64, down: i64) -> String {
    let (mut a, mut b) = (up.abs(), down);
    while b != 0 { (a, b) = (b, a % b) }
    let (up, down) = (up / a.max(1), down / a.max(1));
    if up == 0 { return "0".into() }
    let k = if up.abs() == 1 { String::new() } else { up.abs().to_string() };
    format!("{}{k}π{}", if up < 0 { "−" } else { "" }, if down == 1 { String::new() } else { format!("/{down}") })
}

/// The line with other ranges: `plot(f, …)` keeps f as it was typed.
pub fn with_arguments(line: &str, arguments: &str) -> Option<String> {
    let start = line.find("plot")?;
    let open = start + line[start..].find('(')?;
    let (mut depth, mut first, mut close) = (0, None, None);
    for (i, c) in line[open..].char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => { depth -= 1; if depth == 0 { close = Some(open + i); break } }
            ',' if depth == 1 && first.is_none() => first = Some(open + i),
            _ => {}
        }
    }
    let code = crate::sheet::remark(line).unwrap_or(line.len());
    let close = close.unwrap_or(line[..code].trim_end().len());
    let first = first.unwrap_or(close);
    Some(format!("{}, {arguments}){}", line[..first].trim_end(), line.get(close + 1..).unwrap_or("")))
}
/// The parts of `plot(…)`: formulas, name of x, range of x, range of y.
pub struct Asked {
    pub curves: Vec<Ex>,
    pub x: Option<String>,
    pub xs: Option<(Ex, Ex)>,
    pub ys: Option<(Ex, Ex)>,
}
pub fn asked(a: &[Ex]) -> Result<Asked, String> {
    let form = || "Write plot(f, x = a..b), or plot((f, g), x = a..b, y = c..d)".to_string();
    let pair = |e: &Ex| match e { Ex::Call(n, l) if &**n == "range" && l.len() == 2 => Some((l[0].clone(), l[1].clone())), _ => None };
    let first = a.first().ok_or_else(form)?;
    let curves = match first { Ex::List(l) => l.clone(), e => vec![e.clone()] };
    if curves.is_empty() { return Err(form()) }
    if curves.len() > MOST { return Err(format!("At most {MOST} curves in one plot")) }
    let mut out = Asked { curves, x: None, xs: None, ys: None };
    match &a[1..] {
        // As Maxima has it: plot(f, x, 0, 1)
        [Ex::Sym(x), from, to] if pair(from).is_none() && !matches!(from, Ex::Eq(..)) => {
            out.x = Some(x.to_string());
            out.xs = Some((from.clone(), to.clone()));
        }
        rest => for e in rest {
            match e {
                Ex::Sym(x) if out.x.is_none() => out.x = Some(x.to_string()),
                Ex::Eq(x, r) if matches!(**x, Ex::Sym(_)) => {
                    let r = Some(pair(r).ok_or_else(form)?);
                    if out.x.is_none() { out.x = Some(x.text()); out.xs = r } else if out.ys.is_none() { out.ys = r } else { return Err(form()) }
                }
                e => match pair(e) { Some(r) if out.xs.is_none() => out.xs = Some(r), Some(r) if out.ys.is_none() => out.ys = Some(r), _ => return Err(form()) },
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn of(line: &str) -> Rc<Plot> {
        let s = crate::sheet::Sheet { digits: 12, ..Default::default() };
        match s.run(line).0.pop().unwrap().view { crate::sheet::View::Plot(p) => p, v => panic!("{line}: {v:?}") }
    }
    #[test]
    fn values() {
        // The quick program must agree with the 95 digits of the calculator.
        for f in ["sin(x)^2 + cos(3x)/x", "gamma(x)", "erf(x/2)", "erf(-x)", "x!", "root(3, -x)", "x^2.5 - 10%", "mod(-x, 0.7)", "log(3, x) + lg(x) + lb(x)", "atan2(-1, x)", "min(x, 2) + max(1, x, 3)", "round(x, 1) + trunc(-x) + frac(x)", "|x - 2| e^-x", "cbrt(x) + sqrt(x)", "sec(x) + csc(x) + cot(x)", "asinh(x) + atan(x) + tanh(x)", "2^x", "ceil(x) - floor(x) + sign(-x)"] {
            let p = of(&format!("plot({f}, x = 0..5)"));
            for x in ["0.3", "1.7", "2.9", "4.6"] {
                let s = crate::sheet::Sheet { digits: 20, ..Default::default() };
                let want: f64 = s.run(&format!("x = {x}\n{f}")).0[1].text().unwrap().parse().unwrap();
                let got = p.curves[0].at(x.parse().unwrap());
                assert!((got - want).abs() <= 1e-12 * want.abs().max(1.0), "{f} at {x}: {got} {want}");
            }
        }
    }
    #[test]
    fn windows() {
        let y = |l: &str| { let w = of(l).window; (w[2], w[3]) };
        let near = |a: (f64, f64), b: (f64, f64)| assert!((a.0 - b.0).abs() < 0.02 && (a.1 - b.1).abs() < 0.02, "{a:?} {b:?}");
        near(y("plot(sin(x), x = 0..2π)"), (-1.14, 1.14));
        near(y("plot(3, x)"), (1.5, 4.5));
        near(y("plot(x, x = 0..1, y = -2..2)"), (-2.0, 2.0));
        // A narrow peak is shown whole, a pole is not.
        near(y("plot(exp(-1000 (x - 0.0033)^2), x)"), (-0.07, 1.07));
        let t = y("plot(tan(x), x = 0..10)");
        assert!(t.1 < 30.0 && t.0 > -30.0, "{t:?}");
        let t = y("plot(1/x, x)");
        assert!(t.1 < 3.0 && t.1 > 0.5, "{t:?}");
        assert_eq!(y("plot(sqrt(-1 - x^2), x)"), (-1.0, 1.0));
    }
    #[test]
    fn lines() {
        let parts = |l: &str| { let p = of(l); p.trace(0, p.window, 600.0, 300.0).len() };
        assert_eq!(parts("plot(sin(x), x = 0..2π)"), 1);
        assert_eq!(parts("plot(tan(x), x = 0..10)"), 4);
        assert_eq!(parts("plot(1/x, x)"), 2);
        assert_eq!(parts("plot(floor(x), x = 0.5..3.5)"), 4);
        assert_eq!(parts("plot(tanh(5000 x), x)"), 1);
        assert_eq!(parts("plot(sqrt(x^2 - 1), x)"), 2);
        // The curve begins where the function begins.
        let p = of("plot(sqrt(x), x = -1..1)");
        assert!((p.trace(0, p.window, 600.0, 300.0)[0][0].0 - 300.0).abs() < 1e-6);
    }
    #[test]
    fn axes() {
        let t = |a, b, l, w, pi| ticks(a, b, l, w, pi).at.into_iter().map(|t| t.1).collect::<Vec<_>>().join(" ");
        assert_eq!(t(0.0, 2.0 * PI, 600.0, 7.0, true), "0 π/4 π/2 3π/4 π 5π/4 3π/2 7π/4 2π");
        assert_eq!(t(-1.0, 1.0, 200.0, 0.0, false), "−1.0 −0.5 0.0 0.5 1.0");
        assert_eq!(t(0.0, 10.0, 600.0, 7.0, false), "0 1 2 3 4 5 6 7 8 9 10");
        let k = ticks(0.0, 3e8, 300.0, 0.0, false);
        assert_eq!((k.power.as_str(), k.at[1].1.as_str()), ("·10⁸", "0.5"));
        let p = of("plot(230 V sqrt(2) sin(2π 50 Hz t), t = 0 s..40 ms)");
        assert_eq!((p.unit(0, &p.window).name, p.unit(1, &p.window).name), ("ms".into(), "V".into()));
        assert!((p.unit(0, &p.window).factor - 1e-3).abs() < 1e-12);
        assert_eq!(p.unit(0, &of("plot(sin(x), x = 0..360°)").window).name, "ms");
        assert_eq!(of("plot(sin(x), x = 0..360°)").unit(0, &[0.0; 4]).name, "°");
    }
    #[test]
    fn written_back() {
        assert_eq!(with_arguments("plot((sin(x), x^2), x = 0..1)  # two", "x = 1..2, y = 0..3").unwrap(), "plot((sin(x), x^2), x = 1..2, y = 0..3)  # two");
        assert_eq!(with_arguments("plot(sin(x)", "x = 1..2").unwrap(), "plot(sin(x), x = 1..2)");
        for l in ["plot(sin(x), x = 0..2π)", "plot(5 V exp(-t/(2 ms)), t = 0 s..10 ms)", "plot(1e-9 x, x = 0..1e9)", "plot(sin(x), x = 0..90°)"] {
            let p = of(l);
            let w = Plot::zoomed(&p.window, p.window[1] * 0.3, 0.0, 7.0, 3.0).unwrap();
            let q = of(&with_arguments(l, &p.arguments(&w)).unwrap());
            for i in 0..4 { assert!((q.window[i] - w[i]).abs() <= (w[i | 1] - w[i & 2]) * 1e-3, "{l}: {:?} {w:?}", q.window) }
        }
        let mut w = [0.0, 1.0, 0.0, 1.0];
        while let Some(n) = Plot::zoomed(&w, 0.5, 0.5, 2.0, 2.0) { w = n }
        assert!(w[1] - w[0] > 1e-12);
    }
}
