//! Diagrams: signals as lines of text, worked out over time and seen as blocks and wires.
//! Small systems are solved here, at once; stiff ones are work for Julia.
use crate::{
    eval::{self, Shown},
    expr::{Ex, call, num as n, sym},
    julia::{Reply, Task},
    plot::{self, Node, float},
    units::{Dim, NONE},
};
use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap},
    rc::Rc,
};

/// Functions that exist only inside a diagram: an integral over time, a transfer function, a step.
pub const OWN: [&str; 3] = ["accum", "tf", "step"];
const PRIME: &str = "_prime";
const MOST_STEPS: usize = 60_000;
const MOST_EVENTS: usize = 10_000;

/// One line of the body.
#[derive(Clone, Debug, PartialEq)]
pub enum Left {
    /// `y = …`
    Signal(String),
    /// `x'' = …` and how many times
    Rate(String, usize),
    /// `x'(0) = …`
    Start(String, usize),
}
/// Takes `x'' = f` apart: what stands left, and the right side in a form that the parser reads.
pub fn split(code: &str) -> Result<(Left, String), String> {
    let form = || "A line of a diagram gives a signal: y = …, x'' = … or x(0) = …".to_string();
    let (left, right) = code.split_once(['=', '≔']).ok_or_else(form)?;
    let left = left.trim().trim_end_matches(':').trim_end().replace('′', "'");
    let end = left.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(left.len());
    let (name, rest) = left.split_at(end);
    if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) { return Err(form()) }
    let primes = rest.chars().take_while(|c| *c == '\'').count();
    let after: String = rest[primes..].chars().filter(|c| !c.is_whitespace()).collect();
    let what = match (&*after, primes) {
        ("", 0) => Left::Signal(name.into()),
        ("", k) => Left::Rate(name.into(), k),
        ("(0)", k) => Left::Start(name.into(), k),
        _ => return Err(form()),
    };
    Ok((what, readable(right)))
}
/// `when h < 0: h' = -0.8 h', n = n + 1` taken apart, its formulas in a form that the parser reads.
#[derive(Clone, Debug, PartialEq)]
pub struct When {
    pub left: String,
    pub sign: char,
    pub right: String,
    /// What gets a new value
    pub sets: Vec<(Left, String)>,
}
pub fn is_when(code: &str) -> bool {
    code.trim_start().strip_prefix("when").is_some_and(|r| r.is_empty() || r.starts_with([' ', '(']))
}
pub fn when(code: &str) -> Result<When, String> {
    let form = || "Write when h < 0: h' = -0.8 h'".to_string();
    let (test, sets) = code.trim_start()[4..].split_once(':').ok_or_else(form)?;
    let at = test.find(['<', '>', '=', '≤', '≥']).ok_or_else(form)?;
    let c = test[at..].chars().next().unwrap();
    let (left, right) = (test[..at].trim(), test[at + c.len_utf8()..].trim_start_matches('=').trim());
    let sign = match c { '≤' => '<', '≥' => '>', c => c };
    // Commas between the sets; not those in brackets, nor a decimal one
    let s: Vec<char> = sets.chars().collect();
    let (mut parts, mut deep) = (vec![String::new()], 0);
    for (i, c) in s.iter().enumerate() {
        match c { '(' | '[' => deep += 1, ')' | ']' => deep -= 1, _ => {} }
        let decimal = i > 0 && s[i - 1].is_ascii_digit() && s.get(i + 1).is_some_and(char::is_ascii_digit);
        if *c == ',' && deep == 0 && !decimal { parts.push(String::new()) } else { parts.last_mut().unwrap().push(*c) }
    }
    let sets = parts.iter().map(|p| split(p).map_err(|_| form())).collect::<Result<Vec<_>, _>>()?;
    if left.is_empty() || right.is_empty() || sets.iter().any(|s| s.1.trim().is_empty() || matches!(s.0, Left::Start(..))) { return Err(form()) }
    Ok(When { left: readable(left), sign, right: readable(right), sets })
}
/// Its formulas once they were read; they come in the order of `When`: left, right, then each new value.
pub struct Event {
    pub at: usize,
    pub sign: char,
    pub parts: Vec<Ex>,
    pub targets: Vec<Left>,
}
pub fn typed_when(w: &When, parts: &[Ex], time: &str) -> Ex {
    let mut a = vec![pretty(&parts[0], time), sym(w.sign.to_string()), pretty(&parts[1], time)];
    a.extend(w.sets.iter().zip(&parts[2..]).map(|((l, _), e)| typed(l, e, time)));
    call("when", a)
}
/// int(e) is an integral over time here, and x' a signal.
pub fn readable(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let (mut out, mut i) = (String::new(), 0);
    while i < c.len() {
        if !(c[i].is_alphabetic() || c[i] == '_') || (i > 0 && c[i - 1].is_ascii_digit() && matches!(c[i], 'e' | 'E')) { out.push(c[i]); i += 1; continue }
        let from = i;
        while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') { i += 1 }
        let word: String = c[from..i].iter().collect();
        out += if ["int", "integrate"].contains(&&*word) { "accum" } else { &word };
        let k = c[i..].iter().take_while(|c| matches!(c, '\'' | '′')).count();
        if k > 0 { out += &format!("{PRIME}{k}"); i += k }
    }
    out
}
fn rate(name: &str, k: usize) -> String {
    if k == 0 { name.into() } else { format!("{name}{PRIME}{k}") }
}
/// The names that the lines of a body give a meaning.
pub fn names(lefts: &[Left]) -> Vec<String> {
    lefts.iter().flat_map(|l| match l {
        Left::Signal(x) => vec![x.clone()],
        Left::Rate(x, k) => (0..*k).map(|i| rate(x, i)).collect(),
        Left::Start(..) => vec![],
    }).collect()
}
/// A message with x'' in it instead of the name used inside
pub fn plainly(s: &str) -> String {
    let s = &s.replace("accum(", "int(");
    let mut parts = s.split(PRIME);
    let first = parts.next().unwrap_or("").to_string();
    parts.fold(first, |out, p| {
        let n = p.chars().take_while(char::is_ascii_digit).count();
        out + &"'".repeat(p[..n].parse().unwrap_or(1)) + &p[n..]
    })
}
/// For the eye: x'' and ∫ e dt
pub fn pretty(e: &Ex, time: &str) -> Ex {
    match e {
        Ex::Sym(s) => match s.split_once(PRIME) { Some((x, k)) => sym(format!("{x}{}", "'".repeat(k.parse().unwrap_or(1)))), None => e.clone() },
        Ex::Call(f, a) if &**f == "accum" => {
            let a: Vec<Ex> = a.iter().map(|a| pretty(a, time)).collect();
            if a.len() == 1 { call("integrate", vec![a[0].clone(), sym(time)]) } else { call("int", a) }
        }
        e => e.map(&mut |a| pretty(a, time)),
    }
}
pub fn typed(left: &Left, right: &Ex, time: &str) -> Ex {
    let l = match left {
        Left::Signal(x) => sym(x.as_str()),
        Left::Rate(x, k) => pretty(&sym(rate(x, *k)), time),
        Left::Start(x, k) => {
            let Ex::Sym(x) = pretty(&sym(rate(x, *k)), time) else { unreachable!() };
            call(&x, vec![n("0")])
        }
    };
    call("define", vec![l, pretty(right, time)])
}

/// A line that could be read: as it was typed, and with the values of the sheet put in.
pub struct Line {
    pub at: usize,
    pub left: Left,
    pub typed: Ex,
    pub right: Ex,
}
#[derive(Debug)]
pub struct Signal {
    pub name: String,
    pub dim: Dim,
    /// Its place among the values.
    place: usize,
}
impl Signal {
    pub fn shown(&self) -> Ex {
        pretty(&sym(self.name.as_str()), "")
    }
}
type Read = dyn Fn(&str, &[String]) -> Option<Ex>;
#[derive(Clone)]
pub struct Reader(pub Rc<Read>);
impl std::fmt::Debug for Reader {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str("Reader") }
}
#[derive(Debug)]
pub struct Diagram {
    pub time: String,
    pub tdim: Dim,
    pub tshown: Option<Shown>,
    pub span: (f64, f64),
    pub signals: Vec<Signal>,
    pub blocks: Vec<Block>,
    /// Reads a right side in its scope; the names are known besides.
    pub read: Reader,
    model: Model,
    run: Run,
    /// Whether Julia worked it out
    pub by_julia: bool,
    values: RefCell<Vec<f64>>,
}
impl PartialEq for Diagram {
    fn eq(&self, o: &Diagram) -> bool { std::ptr::eq(self, o) }
}

// ---- the system of equations

/// Values stand in one row: time, states, and what follows from them in the order of `algebra`.
#[derive(Debug, Default)]
struct Model {
    count: usize,
    states: Vec<(usize, Node)>,
    start: Vec<f64>,
    algebra: Vec<(usize, Node)>,
    jumps: Vec<Jump>,
}
/// An event: when `test` falls below 0, or for `both` passes it either way, states get new values.
#[derive(Debug)]
struct Jump {
    test: Node,
    both: bool,
    sets: Vec<(usize, Node)>,
    /// States that rest when the event comes again and again without end, as a ball at last; whether they become 0
    rest: Vec<(usize, bool)>,
    /// The signal that rests
    name: String,
}
impl Model {
    fn fill(&self, t: f64, x: &[f64], v: &mut [f64]) {
        v[0] = t;
        for ((i, _), x) in self.states.iter().zip(x) { v[*i] = *x }
        for (i, f) in &self.algebra { v[*i] = f.at(v) }
    }
    fn rates(&self, t: f64, x: &[f64], v: &mut [f64], out: &mut [f64]) {
        self.fill(t, x, v);
        for ((_, f), o) in self.states.iter().zip(out) { *o = f.at(v) }
    }
    fn task(&self, t0: f64, t1: f64) -> Task {
        let place = |i: usize| match self.states.iter().position(|s| s.0 == i) { _ if i == 0 => "t".into(), Some(k) => format!("u[{}]", k + 1), None => format!("a{i}") };
        let mut numbers = vec![];
        let mut code: Vec<String> = self.algebra.iter().map(|(i, f)| format!("a{i}={}", f.julia(&place, &mut numbers))).collect();
        for (k, (_, f)) in self.states.iter().enumerate() { code.push(format!("d[{}]={}", k + 1, f.julia(&place, &mut numbers))) }
        Task::new((t0, t1), &numbers, &self.start, &format!("(d,u,p,t)->begin {}; nothing end", code.join("; ")))
    }
}
#[derive(Debug, Default)]
struct Run {
    t: Vec<f64>,
    /// States and their rates, one step after the other.
    x: Vec<f64>,
    f: Vec<f64>,
    /// From when on something rests, and by which event
    rests: Vec<(f64, usize)>,
}
/// What is worked out with a memory of its own.
enum Part {
    Integral { input: Ex, start: Option<Ex> },
    Transfer { num: Vec<f64>, den: Vec<f64>, gain: Dim, input: Ex },
}
/// Takes integrals and transfer functions out of a formula; a name `#k` stays in their place.
/// `2 s` and `9.81 m/s^2` have seconds in them, except where s belongs to a transfer function.
fn seconds(e: &Ex) -> Ex {
    fn unit(e: &Ex) -> Option<Ex> {
        Some(match e {
            Ex::Sym(s) if &**s == "s" => Ex::Unit("s".into()),
            Ex::Unit(_) => e.clone(),
            Ex::Pow(a, k) => Ex::Pow(unit(a)?.into(), k.clone()),
            Ex::Mul(a, b) => Ex::Mul(unit(a)?.into(), unit(b)?.into()),
            Ex::Div(a, b) => Ex::Div(unit(a)?.into(), unit(b)?.into()),
            _ => return None,
        })
    }
    let quantity = |e: &Ex| if let Ex::Neg(e) = e { &**e } else { e }.literal().is_some();
    match e {
        Ex::Mul(a, b) | Ex::Div(a, b) if let (a, Some(u)) = (seconds(a), unit(b)) && (quantity(&a) || matches!((&a, e), (Ex::Num(_), Ex::Mul(..)))) => {
            if matches!(e, Ex::Mul(..)) { Ex::Mul(a.into(), u.into()) } else { Ex::Div(a.into(), u.into()) }
        }
        Ex::Call(f, a) if &**f == "tf" && a.len() == 2 => call("tf", vec![a[0].clone(), seconds(&a[1])]),
        e => e.map(&mut seconds),
    }
}
fn take_out(e: &Ex, line: usize, parts: &mut Vec<(usize, Part)>) -> Result<Ex, String> {
    let mut trouble = None;
    let mut go = |e: &Ex| take_out(e, line, parts).unwrap_or_else(|t| { trouble.get_or_insert(t); n("0") });
    let made = match e {
        Ex::Call(f, a) if &**f == "accum" => {
            if a.is_empty() || a.len() > 2 { return Err("Write int(u), or int(u, start)".into()) }
            Part::Integral { input: go(&a[0]), start: a.get(1).cloned() }
        }
        Ex::Call(f, a) if &**f == "tf" => {
            let [g, u] = &a[..] else { return Err("Write tf(G, u) with G in s, such as tf(1/(s + 1), u)".into()) };
            let (num, den, gain) = ratio(g)?;
            let (num, den) = (trimmed(num), trimmed(den));
            if den.is_empty() { return Err("Division by zero".into()) }
            if num.len() > den.len() { return Err("A transfer function needs at least as many powers of s below as above".into()) }
            Part::Transfer { num, den, gain, input: go(u) }
        }
        Ex::Call(f, a) if &**f == "diff" && a.len() < 3 => return Err("Write a derivative as x' = …, or smooth it: tf(s/(0.01 s + 1), u)".into()),
        e => {
            let r = e.map(&mut go);
            return trouble.map_or(Ok(r), Err);
        }
    };
    if let Some(t) = trouble { return Err(t) }
    parts.push((line, made));
    Ok(sym(format!("#{}", parts.len() - 1)))
}
fn trimmed(mut p: Vec<f64>) -> Vec<f64> {
    while p.last() == Some(&0.0) { p.pop(); }
    p
}
/// A formula in s as two polynomials, the lowest power first. s counts per second, with or without a unit.
fn ratio(e: &Ex) -> Result<(Vec<f64>, Vec<f64>, Dim), String> {
    let times = |a: &[f64], b: &[f64]| {
        let mut r = vec![0.0; (a.len() + b.len()).saturating_sub(1)];
        for (i, x) in a.iter().enumerate() { for (j, y) in b.iter().enumerate() { r[i + j] += x * y } }
        r
    };
    let no = || "A transfer function is a fraction of powers of s, such as 1/(s^2 + s + 1)".to_string();
    if !e.any(&|e| matches!(e, Ex::Sym(s) if &**s == "s")) {
        let q = eval::eval(e).map_err(plot::said)?;
        let mut d = q.dim;
        d[2] = 0;
        return Ok((vec![float(&q.v)], vec![1.0], d));
    }
    Ok(match e {
        Ex::Sym(_) => (vec![0.0, 1.0], vec![1.0], NONE),
        Ex::Neg(a) => { let (p, q, d) = ratio(a)?; (p.iter().map(|x| -x).collect(), q, d) }
        Ex::Add(a, b) | Ex::Sub(a, b) => {
            let ((p, q, d), (r, s, f)) = (ratio(a)?, ratio(b)?);
            if d != f { return Err(plot::said(plot::clash(&d, &f, "add"))) }
            let k = if matches!(e, Ex::Sub(..)) { -1.0 } else { 1.0 };
            let (l, r) = if q == s { (p, r) } else { (times(&p, &s), times(&r, &q)) };
            let sum = (0..l.len().max(r.len())).map(|i| l.get(i).unwrap_or(&0.0) + k * r.get(i).unwrap_or(&0.0)).collect();
            (sum, if q == s { q } else { times(&q, &s) }, d)
        }
        Ex::Mul(a, b) => { let ((p, q, d), (r, s, f)) = (ratio(a)?, ratio(b)?); (times(&p, &r), times(&q, &s), std::array::from_fn(|i| d[i] + f[i])) }
        Ex::Div(a, b) => { let ((p, q, d), (r, s, f)) = (ratio(a)?, ratio(b)?); (times(&p, &s), times(&q, &r), std::array::from_fn(|i| d[i] - f[i])) }
        Ex::Pow(a, k) => {
            let k = eval::eval(k).ok().and_then(|q| crate::num::to_i64(&q.v)).filter(|k| k.abs() <= 12).ok_or_else(no)?;
            let (p, q, d) = ratio(a)?;
            let (p, q) = if k < 0 { (q, p) } else { (p, q) };
            let up = |p: &[f64]| (0..k.abs()).fold(vec![1.0], |r, _| times(&r, p));
            (up(&p), up(&q), d.map(|x| x * k as i32))
        }
        _ => return Err(no()),
    })
}
/// The dimension of a formula as far as it is known; mistakes are found later, when it is compiled.
fn guess(e: &Ex, known: &HashMap<String, Option<Dim>>) -> Option<Dim> {
    if !e.any(&|e| matches!(e, Ex::Sym(s) if known.contains_key(&**s))) {
        return eval::eval(e).ok().filter(|q| q.dim != NONE || !q.v.is_zero()).map(|q| q.dim);
    }
    let go = |e: &Ex| guess(e, known);
    match e {
        Ex::Sym(s) => known[&**s],
        Ex::Neg(a) | Ex::Conv(a, _) => go(a),
        Ex::Add(a, b) | Ex::Sub(a, b) => go(a).or_else(|| go(b)),
        Ex::Mul(a, b) => { let (a, b) = (go(a)?, go(b)?); Some(std::array::from_fn(|i| a[i] + b[i])) }
        Ex::Div(a, b) => { let (a, b) = (go(a)?, go(b)?); Some(std::array::from_fn(|i| a[i] - b[i])) }
        Ex::Pow(a, k) => plot::power_of(&go(a)?, eval::eval(k).map_or(1.0, |q| float(&q.v))).ok(),
        Ex::Call(f, a) => match (&**f, a.len()) {
            ("sqrt", 1) => plot::power_of(&go(&a[0])?, 0.5).ok(),
            ("cbrt", 1) => plot::power_of(&go(&a[0])?, 1.0 / 3.0).ok(),
            ("abs" | "min" | "max" | "mod", _) => a.iter().find_map(go),
            _ => Some(NONE),
        },
        _ => Some(NONE),
    }
}

pub struct Asked {
    pub time: String,
    pub from: eval::Quantity,
    pub to: eval::Quantity,
}
/// Works the lines out. A mistake comes with the line it is in.
/// Why there is no diagram: the line and what is wrong there, or what Julia has to do first.
pub enum Halt {
    Wrong(usize, String),
    Julia(usize, Task),
}
impl std::convert::From<(usize, String)> for Halt {
    fn from(e: (usize, String)) -> Halt { Halt::Wrong(e.0, e.1) }
}
pub fn make(asked: &Asked, lines: &[Line], events: &[Event], read: Reader, julia: &dyn Fn(&Task) -> Option<Reply>) -> Result<Diagram, Halt> {
    let last = lines.last().map_or(0, |l| l.at);
    let (t0, t1) = (float(&asked.from.v), float(&asked.to.v));
    eval::same(&asked.from, &asked.to, "join").map_err(|e| (last, plot::said(e)))?;
    if !(t0.is_finite() && t1.is_finite() && t0 < t1) { return Err((last, "Time needs a beginning and a later end: t = 0..20 s".into()).into()) }
    let tdim = if asked.from.dim == NONE { asked.to.dim } else { asked.from.dim };

    // Every name once, and only states have a beginning.
    let mut seen: HashMap<String, usize> = HashMap::new();
    for l in lines {
        for x in names(std::slice::from_ref(&l.left)) {
            if x == asked.time { return Err((l.at, format!("{x} is the time here")).into()) }
            if seen.insert(x.clone(), l.at).is_some() { return Err((l.at, format!("{x} has a meaning already")).into()) }
        }
    }
    let mut parts: Vec<(usize, Part)> = vec![];
    let mut starts: HashMap<String, (usize, Ex)> = HashMap::new();
    // Name, line, formula: what follows from others, and what grows at a rate
    let mut follows: Vec<(String, usize, Ex)> = vec![];
    let mut grows: Vec<(String, usize, Ex)> = vec![];
    let own_s = seen.contains_key("s");
    for l in lines {
        let right = if own_s { l.right.clone() } else { seconds(&l.right) };
        match &l.left {
            Left::Start(x, k) => {
                let x = rate(x, *k);
                if !lines.iter().any(|o| matches!(&o.left, Left::Rate(y, m) if (0..*m).any(|i| rate(y, i) == x))) {
                    return Err((l.at, "Only a signal given by its rate has a beginning: x' = …".into()).into());
                }
                starts.insert(x, (l.at, right));
            }
            Left::Signal(x) => { let e = take_out(&right, l.at, &mut parts).map_err(|e| (l.at, e))?; follows.push((x.clone(), l.at, e)) }
            Left::Rate(x, k) => {
                let e = take_out(&right, l.at, &mut parts).map_err(|e| (l.at, e))?;
                for i in 0..*k { grows.push((rate(x, i), l.at, if i + 1 == *k { e.clone() } else { sym(rate(x, i + 1)) })) }
            }
        }
    }
    let mut tests: Vec<(usize, Vec<Ex>)> = vec![];
    for e in events {
        let all = e.parts.iter().map(|p| take_out(&if own_s { p.clone() } else { seconds(p) }, e.at, &mut parts)).collect::<Result<_, _>>().map_err(|m| (e.at, m))?;
        tests.push((e.at, all));
    }
    for (i, (at, p)) in parts.iter().enumerate() {
        if let Part::Integral { input, start } = p {
            grows.push((format!("#{i}"), *at, input.clone()));
            if let Some(s) = start { starts.insert(format!("#{i}"), (*at, s.clone())); }
        }
    }

    // Units go round the loops until nothing new comes out.
    let per_time = |d: Dim, k: i32| -> Dim { std::array::from_fn(|i| d[i] + k * tdim[i]) };
    let mut known: HashMap<String, Option<Dim>> = HashMap::from([(asked.time.clone(), Some(tdim))]);
    for f in follows.iter().chain(&grows) { known.insert(f.0.clone(), None); }
    for (i, (_, p)) in parts.iter().enumerate() { if matches!(p, Part::Transfer { .. }) { known.insert(format!("#{i}"), None); } }
    loop {
        let mut news = vec![];
        for (x, _, e) in &follows { if known[x].is_none() && let Some(d) = guess(e, &known) { news.push((x.clone(), d)) } }
        for (x, _, e) in &grows {
            if known[x].is_some() { continue }
            let start = starts.get(x).and_then(|s| guess(&s.1, &known));
            if let Some(d) = start.or_else(|| guess(e, &known).map(|d| per_time(d, 1))) { news.push((x.clone(), d)) }
        }
        for (i, (_, p)) in parts.iter().enumerate() {
            if let Part::Transfer { gain, input, .. } = p && known[&format!("#{i}")].is_none() && let Some(d) = guess(input, &known) { news.push((format!("#{i}"), std::array::from_fn(|k| d[k] + gain[k]))) }
        }
        if news.is_empty() {
            // Nothing in the loop has a unit: then its first state has none.
            let Some(x) = grows.iter().chain(&follows).map(|g| g.0.clone()).chain((0..parts.len()).map(|i| format!("#{i}"))).find(|x| known.get(x) == Some(&None)) else { break };
            news.push((x, NONE));
        }
        for (x, d) in news { known.insert(x, Some(d)); }
    }

    // A place for every value
    let mut vars: Vec<(String, Dim)> = vec![(asked.time.clone(), tdim)];
    for (x, ..) in grows.iter().chain(&follows) { vars.push((x.clone(), known[x].unwrap())) }
    for (i, (_, p)) in parts.iter().enumerate() { if matches!(p, Part::Transfer { .. }) { let x = format!("#{i}"); vars.push((x.clone(), known[&x].unwrap())) } }
    let place = |x: &str| vars.iter().position(|v| v.0 == x).unwrap();
    let fits = |at: usize, node: Node, d: Dim, want: Dim| if d == want || (node.zero() && d == NONE) { Ok(node) } else { Err((at, plot::said(plot::clash(&want, &d, "join")))) };
    let mut model = Model { count: vars.len(), ..Default::default() };
    // What follows, with the names it needs first
    let mut open: Vec<(String, usize, Node, BTreeSet<String>)> = vec![];
    let used = |e: &Ex| {
        let mut s = BTreeSet::new();
        e.each(&mut |e| if let Ex::Sym(x) = e { s.insert(x.to_string()); });
        s
    };
    for (x, at, e) in &grows {
        let (node, d) = plot::compile(e, &vars).map_err(|e| (*at, e))?;
        let want = per_time(known[x].unwrap(), -1);
        model.states.push((place(x), fits(*at, node, d, want)?));
        model.start.push(match starts.get(x) {
            None => 0.0,
            Some((at, s)) => match plot::compile(s, &[]).map_err(|e| (*at, e))? {
                (Node::K(v), d) => { fits(*at, Node::K(v), d, known[x].unwrap())?; v }
                _ => return Err((*at, "A beginning is a number".into()).into()),
            },
        });
    }
    for (x, at, e) in &follows {
        let (node, d) = plot::compile(e, &vars).map_err(|e| (*at, e))?;
        open.push((x.clone(), *at, fits(*at, node, d, known[x].unwrap())?, used(e)));
    }
    let g = |f: fn(f64, f64) -> f64, name: &'static str, a: Node, b: Node| Node::G(f, name, Box::new(a), Box::new(b));
    for (i, (at, p)) in parts.iter().enumerate() {
        let Part::Transfer { num, den, input, .. } = p else { continue };
        let u = plot::compile(input, &vars).map_err(|e| (*at, e))?.0;
        // Controllable form: a chain of integrators
        let k = den.len() - 1;
        let lead = den[k];
        let a: Vec<f64> = den[..k].iter().map(|v| v / lead).collect();
        let b = |i: usize| num.get(i).unwrap_or(&0.0) / lead;
        let through = b(k);
        let first = model.count;
        let state = |i: usize| Node::V(first + i);
        let times = |k: f64, x: Node| g(|a, b| a * b, "*", Node::K(k), x);
        let sum = |a: Node, b: Node| g(|a, b| a + b, "+", a, b);
        for i in 0..k {
            let f = if i + 1 < k { state(i + 1) } else { (0..k).filter(|j| a[*j] != 0.0).fold(u.clone(), |s, j| sum(s, times(-a[j], state(j)))) };
            model.states.push((first + i, f));
            model.start.push(0.0);
        }
        model.count += k;
        let mut out = if through != 0.0 { times(through, u) } else { Node::K(0.0) };
        for j in 0..k { let c = b(j) - a[j] * through; if c != 0.0 { out = sum(out, times(c, state(j))) } }
        open.push((format!("#{i}"), *at, out, if through != 0.0 { used(input) } else { BTreeSet::new() }));
    }
    while !open.is_empty() {
        let waits = |names: &BTreeSet<String>| open.iter().any(|o| names.contains(&o.0));
        let Some(i) = open.iter().position(|o| !waits(&o.3)) else {
            // Round and round until a name comes twice
            let mut way = vec![open[0].0.clone()];
            loop {
                let now = open.iter().find(|o| o.0 == *way.last().unwrap()).unwrap();
                let next = open.iter().find(|o| now.3.contains(&o.0)).unwrap().0.clone();
                let again = way.iter().position(|w| *w == next);
                way.push(next);
                if let Some(k) = again { way.drain(..k); break }
            }
            let at = open.iter().find(|o| o.0 == way[0]).unwrap().1;
            way.retain(|w| !w.starts_with('#'));
            way.reverse();
            return Err((at, format!("This loop has no memory: {}. An int or a tf in it gives it one", way.join(" → "))).into());
        };
        let (x, _, node, _) = open.remove(i);
        model.algebra.push((place(&x), node));
    }
    for (e, (at, parts)) in events.iter().zip(&tests) {
        let at = *at;
        let node = |e: &Ex| plot::compile(e, &vars).map_err(|e| (at, e));
        let ((a, da), (b, db)) = (node(&parts[0])?, node(&parts[1])?);
        let (a, b) = if da == NONE && a.zero() { (a, b) } else { (a, fits(at, b, db, da)?) };
        let test = if e.sign == '>' { g(|a, b| a - b, "-", b, a) } else { g(|a, b| a - b, "-", a, b) };
        let state = |x: &str| grows.iter().position(|s| s.0 == x);
        // A signal and all its rates rest together.
        let family = |x: &str| -> Vec<usize> { let base = x.split(PRIME).next().unwrap(); grows.iter().enumerate().filter(|(_, s)| s.0.split(PRIME).next() == Some(base)).map(|s| s.0).collect() };
        let mut sets = vec![];
        let mut rest = BTreeSet::new();
        for (l, new) in e.targets.iter().zip(&parts[2..]) {
            let x = match l { Left::Signal(x) => x.clone(), Left::Rate(x, k) | Left::Start(x, k) => rate(x, *k) };
            let i = state(&x).ok_or_else(|| (at, format!("Only a signal given by its rate can jump: {x}{PRIME}1 = …, 0 if it is constant between the events")))?;
            let (n, d) = node(new)?;
            sets.push((i, fits(at, n, d, known[&x].unwrap())?));
            rest.extend(family(&x));
        }
        for x in used(&parts[0]).iter().chain(&used(&parts[1])) { rest.extend(family(x)); }
        let rest: Vec<(usize, bool)> = rest.into_iter().map(|i| (i, grows[i].0.contains(PRIME))).collect();
        let name = rest.iter().find(|r| !r.1 && !grows[r.0].0.starts_with('#')).map_or(String::new(), |r| grows[r.0].0.clone());
        model.jumps.push(Jump { test, both: e.sign == '=', sets, rest, name });
    }
    let (run, by_julia) = match solve(&model, t0, t1).map_err(|e| (last, e))? {
        Some(r) => (r, false),
        None if !model.jumps.is_empty() => return Err((last, "Parts of this system are far faster than others: Julia solves such, but not yet with events".into()).into()),
        None => {
            let task = model.task(t0, t1);
            match julia(&task) {
                Some(r) => { let c = r.map_err(|e| (last, e))?; (Run { t: c.t, x: c.x, f: c.f, rests: vec![] }, true) }
                None => return Err(Halt::Julia(last, task)),
            }
        }
    };
    let signals: Vec<Signal> = lines.iter().flat_map(|l| names(std::slice::from_ref(&l.left))).map(|x| Signal { dim: known[&x].unwrap(), place: place(&x), name: x }).collect();
    let blocks = blocks(lines, &signals, &asked.time);
    Ok(Diagram { time: asked.time.clone(), tdim, tshown: asked.to.shown.clone(), span: (t0, t1), signals, blocks, read, values: RefCell::new(vec![0.0; model.count]), model, run, by_julia })
}

/// Between two points of a run: a cubic with their values and rates.
fn between(a: f64, da: f64, b: f64, db: f64, h: f64, p: f64) -> f64 {
    let q = 1.0 - p;
    a * (1.0 + 2.0 * p) * q * q + da * h * p * q * q + b * p * p * (3.0 - 2.0 * p) + db * h * p * p * (p - 1.0)
}
struct Step<'a> { t: f64, h: f64, x: &'a [f64], f: &'a [f64], y: &'a [f64], g: &'a [f64] }
impl Step<'_> {
    fn at(&self, p: f64) -> Vec<f64> {
        (0..self.x.len()).map(|i| between(self.x[i], self.f[i], self.y[i], self.g[i], self.h, p)).collect()
    }
}
/// What is known about an event on the way.
struct Watch {
    /// The side its test is on: below 0 or not
    below: bool,
    /// Its new values sent it back where it came from, and it has not arrived there yet.
    turned: bool,
    last: f64,
    gap: f64,
    off: bool,
}
/// An event that was found: its time, the state just before it if it differs, and the one after.
struct Found {
    t: f64,
    before: Option<Vec<f64>>,
    after: Vec<f64>,
}
struct Events<'a> {
    m: &'a Model,
    span: f64,
    watch: Vec<Watch>,
    resting: Vec<bool>,
    /// From when on something rests, and by which event
    rests: Vec<(f64, usize)>,
    count: usize,
    /// After an event the next may follow soon: steps begin small.
    soon: f64,
}
impl<'a> Events<'a> {
    fn new(m: &'a Model, t0: f64, span: f64, v: &[f64]) -> Events<'a> {
        let watch = m.jumps.iter().map(|j| Watch { below: j.test.at(v) < 0.0, turned: false, last: t0, gap: f64::INFINITY, off: false }).collect();
        Events { m, span, watch, resting: vec![false; m.states.len()], rests: vec![], count: 0, soon: f64::INFINITY }
    }
    fn hold(&self, rates: &mut [f64]) {
        for (r, f) in self.resting.iter().zip(rates) { if *r { *f = 0.0 } }
    }
    fn test(&self, j: usize, t: f64, x: &[f64], v: &mut [f64]) -> f64 {
        self.m.fill(t, x, v);
        self.m.jumps[j].test.at(v)
    }
    /// Change of a test in a short time d.
    fn slope(&self, j: usize, t: f64, x: &[f64], d: f64, v: &mut [f64]) -> f64 {
        let mut f = vec![0.0; x.len()];
        self.m.rates(t, x, v, &mut f);
        self.hold(&mut f);
        let here = self.m.jumps[j].test.at(v);
        let next: Vec<f64> = x.iter().zip(&f).map(|(x, f)| x + f * d).collect();
        self.test(j, t + d, &next, v) - here
    }
    fn rest(&mut self, j: usize, t: f64, x: &mut [f64]) {
        for (i, zero) in &self.m.jumps[j].rest {
            self.resting[*i] = true;
            if *zero { x[*i] = 0.0 }
        }
        (self.watch[j].off, self.watch[j].turned) = (true, false);
        self.rests.push((t, j));
    }
    /// Looks for an event in an accepted step.
    fn look(&mut self, s: &Step, v: &mut [f64]) -> Result<Option<Found>, String> {
        let mut from = 0.0;
        let mut found: Option<f64> = None;
        for p in [0.25, 0.5, 0.75, 1.0] {
            let x = s.at(p);
            for j in 0..self.watch.len() {
                if self.watch[j].off { continue }
                let g = self.test(j, s.t + p * s.h, &x, v);
                if g.is_nan() { continue }
                let (below, was) = (g < 0.0, self.watch[j].below);
                if self.watch[j].turned { if below == was { self.watch[j].turned = false } continue }
                if below == was { continue }
                if !below && !self.m.jumps[j].both { self.watch[j].below = below; continue }
                let (mut a, mut b) = (from, p);
                for _ in 0..60 {
                    let c = (a + b) / 2.0;
                    if c <= a || c >= b { break }
                    if (self.test(j, s.t + c * s.h, &s.at(c), v) < 0.0) == was { a = c } else { b = c }
                }
                found = Some(found.map_or(b, |f| f.min(b)));
            }
            if found.is_some() { break }
            from = p;
        }
        let Some(p) = found else {
            self.soon *= 2.0;
            // Sent back, but it never got there: too weak to leave. It lies still.
            let Some(j) = (0..self.watch.len()).find(|j| self.watch[*j].turned) else { return Ok(None) };
            let mut after = s.x.to_vec();
            self.rest(j, s.t, &mut after);
            return Ok(Some(Found { t: s.t, before: None, after }));
        };
        self.count += 1;
        if self.count > MOST_EVENTS { return Err(format!("More than {MOST_EVENTS} events")) }
        let t = s.t + p * s.h;
        let before = s.at(p);
        let mut x = before.clone();
        let mut done = vec![false; self.watch.len()];
        self.soon = f64::INFINITY;
        let d = s.h * 1e-3;
        // The new values of one event can set off another.
        loop {
            let now: Vec<usize> = (0..self.watch.len()).filter(|j| {
                let w = &self.watch[*j];
                if done[*j] || w.off || w.turned { return false }
                let below = self.test(*j, t, &x, v) < 0.0;
                below != w.below && (below || self.m.jumps[*j].both)
            }).collect();
            if now.is_empty() { break }
            let slopes: Vec<f64> = now.iter().map(|j| self.slope(*j, t, &x, d, v)).collect();
            self.m.fill(t, &x, v);
            let new: Vec<(usize, f64)> = now.iter().flat_map(|j| self.m.jumps[*j].sets.iter().map(|(i, n)| (*i, n.at(v)))).collect();
            if new.iter().any(|n| !n.1.is_finite()) { return Err("An event gives a signal no value".into()) }
            for (i, value) in new { if !self.resting[i] { x[i] = value } }
            for (j, slope) in now.into_iter().zip(slopes) {
                done[j] = true;
                let back = self.slope(j, t, &x, d, v) * slope <= 0.0;
                let below = self.test(j, t, &x, v) < 0.0;
                let gap = t - self.watch[j].last;
                let w = &mut self.watch[j];
                w.turned = back && below != w.below;
                if !back { w.below = below }
                let endless = gap < 1e-6 * self.span && w.gap < 1e-4 * self.span;
                (w.last, w.gap) = (t, gap);
                self.soon = self.soon.min((gap / 32.0).max(1e-12 * self.span));
                if endless { self.rest(j, t, &mut x) }
            }
        }
        for j in 0..self.watch.len() {
            if !done[j] && !self.watch[j].turned { self.watch[j].below = self.test(j, t, &x, v) < 0.0 }
        }
        Ok(Some(Found { t, before: Some(before), after: x }))
    }
}
/// Dormand and Prince, 5th order with the 4th as a check of every step. Nothing if the system is stiff.
fn solve(m: &Model, t0: f64, t1: f64) -> Result<Option<Run>, String> {
    const C: [f64; 7] = [0.0, 0.2, 0.3, 0.8, 8.0 / 9.0, 1.0, 1.0];
    const A: [&[f64]; 7] = [
        &[], &[0.2], &[3.0 / 40.0, 9.0 / 40.0], &[44.0 / 45.0, -56.0 / 15.0, 32.0 / 9.0],
        &[19372.0 / 6561.0, -25360.0 / 2187.0, 64448.0 / 6561.0, -212.0 / 729.0],
        &[9017.0 / 3168.0, -355.0 / 33.0, 46732.0 / 5247.0, 49.0 / 176.0, -5103.0 / 18656.0],
        &[35.0 / 384.0, 0.0, 500.0 / 1113.0, 125.0 / 192.0, -2187.0 / 6784.0, 11.0 / 84.0],
    ];
    const E: [f64; 7] = [71.0 / 57600.0, 0.0, -71.0 / 16695.0, 71.0 / 1920.0, -17253.0 / 339200.0, 22.0 / 525.0, -1.0 / 40.0];
    const EXACT: f64 = 1e-7;
    let k = m.states.len();
    let mut v = vec![0.0; m.count];
    let mut x = m.start.clone();
    let mut f = vec![vec![0.0; k]; 7];
    m.rates(t0, &x, &mut v, &mut f[0]);
    let mut run = Run { t: vec![t0], x: x.clone(), f: f[0].clone(), rests: vec![] };
    if k == 0 { run.t.push(t1); return Ok(Some(run)) }
    if f[0].iter().any(|f| !f.is_finite()) { return Err("A rate has no value at the beginning".into()) }
    let span = t1 - t0;
    let (mut t, mut h) = (t0, span * 1e-4);
    let mut size: Vec<f64> = x.iter().map(|x| x.abs()).collect();
    let mut y = vec![0.0; k];
    let (mut steps, mut held) = (0, 0);
    let mut events = Events::new(m, t0, span, &v);
    while t < t1 {
        steps += 1;
        if steps > MOST_STEPS { return Ok(None) }
        // The last step must not leave a splinter.
        h = h.min(span / 300.0).min(events.soon);
        if t + 1.01 * h >= t1 { h = t1 - t }
        for s in 1..7 {
            for i in 0..k { y[i] = x[i] + h * A[s].iter().zip(&f).map(|(a, f)| a * f[i]).sum::<f64>() }
            let (_, now) = f.split_at_mut(s);
            m.rates(t + C[s] * h, &y, &mut v, &mut now[0]);
            events.hold(&mut now[0]);
        }
        // y is the new state now, f[6] its rate.
        let miss = (0..k).map(|i| {
            let e = h * E.iter().zip(&f).map(|(e, f)| e * f[i]).sum::<f64>();
            (e / (EXACT * size[i].max(y[i].abs()) + 1e-300)).powi(2)
        }).sum::<f64>();
        let miss = (miss / k as f64).sqrt();
        // A jump of a rate cannot be stepped around: a tiny step across it does no harm, unlike one towards infinity.
        let tiny = h < span * 1e-12 && (0..k).all(|i| size[i] == 0.0 || (y[i] - x[i]).abs() <= 1e-6 * size[i]);
        if miss.is_finite() && (miss <= 1.0 || tiny) && f[6].iter().chain(&y).all(|v| v.is_finite()) {
            // Whether the step is held down by a part that has long died away (Hairer, Nørsett, Wanner), and the way is still far
            let (a, b) = (0..k).fold((0.0, 0.0), |s, i| {
                let w = 1.0 / (size[i].max(y[i].abs()) + 1e-300);
                let before = x[i] + h * A[5].iter().zip(&f).map(|(a, f)| a * f[i]).sum::<f64>();
                (s.0 + ((f[6][i] - f[5][i]) * w).powi(2), s.1 + ((y[i] - before) * w).powi(2))
            });
            held = if b > 0.0 && h * (a / b).sqrt() > 3.25 { held + 1 } else if held > 0 && steps % 6 == 0 { held - 1 } else { held };
            if held > 40 && (t1 - t) / h > 8000.0 { return Ok(None) }
            if !m.jumps.is_empty() && let Some(e) = events.look(&Step { t, h, x: &x, f: &f[0], y: &y, g: &f[6] }, &mut v)? {
                t = e.t;
                for s in e.before.into_iter().chain([e.after]) {
                    x = s;
                    m.rates(t, &x, &mut v, &mut f[0]);
                    events.hold(&mut f[0]);
                    run.t.push(t);
                    run.x.extend(&x);
                    run.f.extend(&f[0]);
                }
                for i in 0..k { size[i] = size[i].max(x[i].abs()) }
                run.rests = events.rests.clone();
                held = 0;
                continue;
            }
            t = if h == t1 - t { t1 } else { t + h };
            std::mem::swap(&mut x, &mut y);
            f.swap(0, 6);
            for i in 0..k { size[i] = size[i].max(x[i].abs()) }
            run.t.push(t);
            run.x.extend(&x);
            run.f.extend(&f[0]);
        } else if h < span * 1e-13 {
            // Stuck where it began: that is no infinity yet, Julia may know better.
            if t - t0 < 1e-6 * span { return Ok(None) }
            // It runs off to infinity: what came before is still true.
            break;
        }
        h *= if tiny { 5.0 } else if miss.is_finite() { (0.9 * miss.max(1e-10).powf(-0.2)).clamp(0.2, 5.0) } else { 0.2 };
    }
    Ok(Some(run))
}
impl Diagram {
    /// Signals that lie still after endless events, and from when on
    pub fn rests(&self) -> Vec<(f64, String)> {
        self.run.rests.iter().map(|(t, j)| (*t, self.model.jumps[*j].name.clone())).collect()
    }
    /// The end of what could be worked out, if that is before the end asked for.
    pub fn stops(&self) -> Option<f64> {
        self.run.t.last().copied().filter(|t| *t < self.span.1)
    }
    /// Value of a signal at a time.
    pub fn at(&self, signal: usize, t: f64) -> f64 {
        let r = &self.run;
        if !(t >= r.t[0] && t <= *r.t.last().unwrap()) { return f64::NAN }
        let mut v = self.values.borrow_mut();
        let k = self.model.states.len();
        let i = r.t.partition_point(|a| *a <= t).clamp(1, r.t.len().max(2) - 1) - 1;
        let mut x = vec![0.0; k];
        if k > 0 && r.t.len() > 1 {
            let h = r.t[i + 1] - r.t[i];
            let p = if h > 0.0 { (t - r.t[i]) / h } else { 1.0 };
            let (a, b) = (i * k, (i + 1) * k);
            for j in 0..k {
                x[j] = between(r.x[a + j], r.f[a + j], r.x[b + j], r.f[b + j], h, p);
            }
        }
        self.model.fill(t, &x, &mut v);
        v[self.signals[signal].place]
    }
    /// The signals to draw: those asked for, or the last one and what can stand beside it.
    pub fn chosen(&self, wish: &[String]) -> Result<Vec<usize>, String> {
        if wish.is_empty() {
            let last = self.signals.len() - 1;
            let last = (0..=last).rev().find(|i| !self.signals[*i].name.contains(PRIME)).unwrap_or(last);
            let others = (0..self.signals.len()).filter(|i| *i != last && self.signals[*i].dim == self.signals[last].dim && !self.signals[*i].name.contains(PRIME));
            return Ok(std::iter::once(last).chain(others).take(plot::MOST).collect());
        }
        let found: Vec<usize> = wish.iter().map(|w| self.signals.iter().position(|s| s.name == *w).ok_or(format!("{w} is no signal of this diagram"))).collect::<Result<_, _>>()?;
        if let Some(o) = found.iter().find(|i| self.signals[**i].dim != self.signals[found[0]].dim) { return Err(plot::said(plot::clash(&self.signals[found[0]].dim, &self.signals[*o].dim, "draw together"))) }
        Ok(found)
    }
    /// For the terminal: where the signals end.
    /// A name for a block that lasts while others come and go: its signal, or what it is and in the line of which signal
    pub fn key(&self, i: usize) -> String {
        let b = &self.blocks;
        let name = |s: usize| plainly(&self.signals[s].name);
        if let Some(s) = b[i].signal { return name(s) }
        let is = |b: &Block| match &b.kind {
            Kind::Sum => "Σ".into(),
            Kind::Times => "×".into(),
            // Numbers get changed; names stay.
            Kind::Source(e) | Kind::Pass(e) => match e { Ex::Sym(s) => s.to_string(), Ex::Num(_) => "k".into(), _ => "f".into() },
        };
        let (line, what) = (b[i..].iter().find_map(|b| b.signal), is(&b[i]));
        let before = b[..i].iter().rev().take_while(|b| b.signal.is_none()).filter(|b| is(b) == what).count();
        format!("{}:{what}{}", line.map_or(String::new(), name), if before > 0 { (before + 1).to_string() } else { String::new() })
    }
    pub fn text(&self) -> String {
        let end = *self.run.t.last().unwrap();
        let of = |v: f64, dim: Dim| eval::show(&eval::Quantity { v: crate::num::parse(&format!("{v:e}")), dim, shown: None }, 5).text();
        let all: Vec<String> = self.signals.iter().enumerate().map(|(i, s)| format!("{} = {}", s.shown().text(), of(self.at(i, end), s.dim))).collect();
        format!("diagram: {} blocks; {} = {}: {}", self.blocks.len(), self.time, of(end, self.tdim), all.join(", "))
    }
}

// ---- blocks and wires

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// A formula without a signal in it.
    Source(Ex),
    Sum,
    Times,
    /// A formula that one signal goes through: a factor, a transfer function, ∫, sin
    Pass(Ex),
}
#[derive(Clone, Debug)]
pub struct Block {
    pub kind: Kind,
    /// The block whose output comes in, and whether it is taken away.
    pub inputs: Vec<(usize, bool)>,
    /// The signal that comes out, if it has a name.
    pub signal: Option<usize>,
    /// Where it stands in the text; an integral that x' = … implies stands nowhere.
    pub spot: Option<Spot>,
    /// What to change in it: a factor, a transfer function
    pub label: Option<Spot>,
    /// Where each input stands. None: it stands more than once, or deep inside.
    pub ports: Vec<Option<Spot>>,
}
/// A part of the right side of a line.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    /// Line of the body, from 0
    pub row: usize,
    /// Which part of which part
    pub path: Vec<u8>,
    /// A minus this deep inside, always leftmost, is drawn as a sign at the sum and does not belong to the value.
    pub minus: Option<usize>,
}
#[derive(Clone)]
enum From {
    Block(usize),
    Signal(String),
}
/// A product without the minus in front of it, and how deep that stood
pub fn positive(e: &Ex) -> Option<(Ex, usize)> {
    let inner = |a: &Ex| match a { Ex::Neg(a) => Some(((**a).clone(), 1)), a => positive(a).map(|(e, k)| (e, k + 1)) };
    match e {
        Ex::Mul(a, b) => inner(a).map(|(a, k)| (Ex::Mul(Rc::new(a), b.clone()), k)),
        Ex::Div(a, b) => inner(a).map(|(a, k)| (Ex::Div(Rc::new(a), b.clone()), k)),
        _ => None,
    }
}
struct Builder<'a> {
    signals: &'a [Signal],
    time: &'a str,
    made: Vec<Made>,
    row: usize,
    hidden: Vec<Vec<u8>>,
}
struct Made {
    kind: Kind,
    inputs: Vec<(From, bool)>,
    signal: Option<usize>,
    spot: Option<Spot>,
    label: Option<Spot>,
    ports: Vec<Option<Spot>>,
}
impl Builder<'_> {
    fn add(&mut self, kind: Kind, inputs: Vec<(From, bool)>, at: Option<&[u8]>, ports: Vec<Option<Vec<u8>>>) -> From {
        let ports = ports.into_iter().map(|p| p.map(|p| self.spot(&p))).collect();
        let spot = at.map(|p| self.spot(p));
        self.made.push(Made { kind, inputs, signal: None, label: spot.clone(), spot, ports });
        From::Block(self.made.len() - 1)
    }
    fn spot(&self, path: &[u8]) -> Spot {
        let minus = self.hidden.iter().find(|h| h.starts_with(path)).map(|h| h.len() - path.len());
        Spot { row: self.row, path: path.to_vec(), minus }
    }
    /// The way to a part, past a minus that was taken away.
    fn part(&self, at: &[u8], i: u8) -> Vec<u8> {
        let mut p = at.to_vec();
        p.push(i);
        if self.hidden.contains(&p) { p.push(0) }
        p
    }
    fn within(&self, e: &Ex) -> Vec<String> {
        let mut found = vec![];
        e.each(&mut |e| if let Ex::Sym(s) = e && self.signals.iter().any(|x| *x.name == **s) && !found.contains(&s.to_string()) { found.push(s.to_string()) });
        found
    }
    fn terms(&mut self, e: &Ex, at: &[u8], minus: bool, out: &mut Vec<((From, bool), Option<Vec<u8>>)>) {
        match e {
            Ex::Add(a, b) => { self.terms(a, &self.part(at, 0), minus, out); self.terms(b, &self.part(at, 1), minus, out) }
            Ex::Sub(a, b) => { self.terms(a, &self.part(at, 0), minus, out); self.terms(b, &self.part(at, 1), !minus, out) }
            Ex::Neg(a) => self.terms(a, &self.part(at, 0), !minus, out),
            // −g sin θ/l is taken away, and needs no block for its sign.
            e if let Some((e, deep)) = positive(e) => {
                self.hidden.push([at, &vec![0; deep]].concat());
                self.terms(&e, at, !minus, out)
            }
            e => { let f = self.build(e, at); out.push(((f, minus), Some(at.to_vec()))) }
        }
    }
    fn build(&mut self, e: &Ex, at: &[u8]) -> From {
        let grows = |e: &Ex| e.any(&|e| matches!(e, Ex::Call(f, _) if ["accum", "tf"].contains(&&**f)));
        // A 0 that waits for a wire: 0 + 0, 2*0, sin(0)
        let open = match e { Ex::Add(a, b) | Ex::Mul(a, b) => **a == n("0") || **b == n("0"), Ex::Call(_, a) => a.len() == 1 && a[0] == n("0"), _ => false };
        if self.within(e).is_empty() && !grows(e) && !open { return self.add(Kind::Source(pretty(e, self.time)), vec![], Some(at), vec![]) }
        let quiet = |s: &Self, e: &Ex| s.within(e).is_empty() && !grows(e) && !e.any(&|e| *e == sym(s.time));
        // The part that goes in, and the part that is the number to change
        let through = |s: &mut Self, label: Ex, inner: &Ex, i: u8, change: Option<u8>| {
            let p = s.part(at, i);
            let from = s.build(inner, &p);
            let made = s.add(Kind::Pass(label), vec![(from, false)], Some(at), vec![Some(p)]);
            if let Some(c) = change { let c = s.spot(&s.part(at, c)); s.made.last_mut().unwrap().label = Some(c) }
            made
        };
        match e {
            Ex::Sym(s) => From::Signal(s.to_string()),
            Ex::Add(a, b) | Ex::Sub(a, b) if !b.percent() || matches!((&**a, &**b), (Ex::Sym(_), Ex::Sym(_))) => {
                let mut t = vec![];
                self.terms(e, at, false, &mut t);
                let (inputs, ports) = t.into_iter().unzip();
                self.add(Kind::Sum, inputs, Some(at), ports)
            }
            Ex::Neg(a) => through(self, Ex::Neg(Rc::new(n("1"))), a, 0, None),
            Ex::Mul(a, b) if quiet(self, a) && **a != n("0") => through(self, pretty(a, self.time), b, 1, Some(0)),
            Ex::Mul(a, b) if quiet(self, b) && **b != n("0") => through(self, pretty(b, self.time), a, 0, Some(1)),
            Ex::Mul(a, b) => {
                let (p, q) = (self.part(at, 0), self.part(at, 1));
                let i = vec![(self.build(a, &p), false), (self.build(b, &q), false)];
                self.add(Kind::Times, i, Some(at), vec![Some(p), Some(q)])
            }
            Ex::Div(a, b) if quiet(self, b) => through(self, Ex::Div(Rc::new(n("1")), Rc::new(pretty(b, self.time))), a, 0, Some(1)),
            Ex::Call(f, a) if &**f == "accum" => through(self, sym("∫"), &a[0], 0, None),
            Ex::Call(f, a) if &**f == "tf" && a.len() == 2 => through(self, pretty(&a[0], self.time), &a[1], 1, Some(0)),
            // One value goes in, whatever it is made of.
            Ex::Call(f, a) if a.len() == 1 => through(self, sym(&**f), &a[0], 0, None),
            e => {
                let i: Vec<_> = self.within(e).into_iter().map(|s| (From::Signal(s), false)).collect();
                let ports = vec![None; i.len()];
                self.add(Kind::Pass(pretty(e, self.time)), i, Some(at), ports)
            }
        }
    }
}
fn blocks(lines: &[Line], signals: &[Signal], time: &str) -> Vec<Block> {
    let mut b = Builder { signals, time, made: vec![], row: 0, hidden: vec![] };
    let mut outputs: HashMap<String, usize> = HashMap::new();
    let number = |x: &str| signals.iter().position(|s| s.name == x);
    for l in lines {
        let (name, steps) = match &l.left { Left::Signal(x) => (x, 0), Left::Rate(x, k) => (x, *k), Left::Start(..) => continue };
        b.row = l.at - 1;
        b.hidden.clear();
        let mut out = b.build(&l.typed, &[]);
        for i in (0..steps).rev() {
            // Only the first of them takes in what stands in the line.
            out = b.add(Kind::Pass(sym("∫")), vec![(out, false)], None, vec![(i + 1 == steps).then(Vec::new)]);
            let From::Block(k) = out else { unreachable!() };
            b.made[k].signal = number(&rate(name, i));
            outputs.insert(rate(name, i), k);
        }
        if steps == 0 {
            // y = u: a wire with a second name
            if let From::Signal(_) = out { out = b.add(Kind::Pass(n("1")), vec![(out, false)], None, vec![Some(vec![])]) }
            let From::Block(k) = out else { unreachable!() };
            b.made[k].signal = number(name);
            outputs.insert(name.clone(), k);
        }
    }
    b.made.into_iter().map(|m| Block { kind: m.kind, signal: m.signal, spot: m.spot, label: m.label, ports: m.ports, inputs: m.inputs.into_iter().map(|(f, minus)| (match f { From::Block(k) => k, From::Signal(s) => outputs[&s] }, minus)).collect() }).collect()
}

#[cfg(test)]
mod tests {
    use crate::sheet::{Sheet, View};
    use std::rc::Rc;
    fn view(text: &str) -> View {
        let s = Sheet { digits: 12, ..Default::default() };
        s.run(text).0.into_iter().map(|r| r.view).find(|v| *v != View::Empty && !matches!(v, View::Value(_))).unwrap()
    }
    fn of(text: &str) -> Rc<super::Diagram> {
        match view(text) { View::Diagram(d, _) => d, v => panic!("{text}: {v:?}") }
    }
    fn near(d: &super::Diagram, name: &str, exact: impl Fn(f64) -> f64) {
        let i = d.signals.iter().position(|s| s.name == name).unwrap();
        for k in 0..=97 {
            let t = d.span.0 + (d.span.1 - d.span.0) * k as f64 / 97.0;
            assert!((d.at(i, t) - exact(t)).abs() < 2e-6 * exact(t).abs().max(1.0), "{name}({t}) = {} and not {}", d.at(i, t), exact(t));
        }
    }
    #[test]
    fn known_solutions() {
        near(&of("diagram(t = 0..10)\n  x' = -x\n  x(0) = 1"), "x", |t| (-t).exp());
        near(&of("k = 4\ndiagram(t = 0..20)\n  x'' = -k x\n  x(0) = 1\n  v = x'"), "v", |t| -2.0 * (2.0 * t).sin());
        // A loop through an integrator, a transfer function with a zero, one that lets its input through
        near(&of("diagram(t = 0..5)\n  e = 1 - y\n  y = 3 int(e)"), "y", |t| 1.0 - (-3.0 * t).exp());
        near(&of("diagram(t = 0..12)\n  y = tf(1/(s^2 + s + 1), 1)"), "y", |t| { let w = 0.75f64.sqrt(); 1.0 - (-t / 2.0).exp() * ((w * t).cos() + 0.5 / w * (w * t).sin()) });
        near(&of("diagram(t = 0..5)\n  y = tf((2 s + 1)/(s + 1), 1)"), "y", |t| 1.0 + (-t).exp());
        near(&of("diagram(t = 0..4)\n  y = tf(1/((s + 1)(s + 2)), 1)"), "y", |t| 0.5 - (-t).exp() + 0.5 * (-2.0 * t).exp());
        near(&of("diagram(t = 0..5)\n  y = int(sin t, 2)"), "y", |t| 3.0 - t.cos());
        near(&of("diagram(t = 0..5)\n  y = int(step(t - 2))"), "y", |t| (t - 2.0).max(0.0));
        near(&of("f(x) = x^2 + 1\ndiagram(t = 0..1.5)\n  y' = f(y)"), "y", f64::tan);
        // No states at all
        near(&of("diagram(t = 0..5)\n  y = 2 u\n  u = sin t"), "y", |t| 2.0 * t.sin());
    }
    #[test]
    fn with_units() {
        let d = of("R = 1 kΩ\nC = 1 µF\ndiagram(t = 0 s..5 ms)\n  i = (5 V - u)/R\n  u = int(i)/C");
        near(&d, "u", |t| 5.0 * (1.0 - (-t / 1e-3).exp()));
        assert_eq!(d.text(), "diagram: 5 blocks; t = 5 ms: i = 33.69 µA, u = 4.9663 V");
        let d = of("g = 9.81 m/s^2\nl = 1 m\ndiagram(t = 0..10 s)\n  θ'' = -g/l sin θ\n  θ(0) = 30°\n  v = l θ'");
        assert!(d.text().contains("m/s"), "{}", d.text());
    }
    /// Height of a ball let fall from 1 m, exactly
    fn ball(e: f64, t: f64) -> f64 {
        let g = 9.81;
        let (mut from, mut v) = ((2.0f64 / g).sqrt(), (2.0 * g).sqrt() * e);
        if t < from { return 1.0 - g * t * t / 2.0 }
        for _ in 0..400 {
            let long = 2.0 * v / g;
            if t < from + long { let s = t - from; return v * s - g * s * s / 2.0 }
            from += long;
            v *= e;
        }
        0.0
    }
    #[test]
    fn events() {
        for e in [0.95, 0.8, 0.5, 0.2, 0.05, 0.001] {
            for test in ["h < 0", "h = 0", "0 > h", "h <= 0"] {
                let d = of(&format!("diagram(t = 0..5)\n  h'' = -9.81\n  h(0) = 1\n  when {test}: h' = -{e} h'"));
                near(&d, "h", |t| ball(e, t));
                let end = (2.0f64 / 9.81).sqrt() * (1.0 + e) / (1.0 - e);
                if end < 5.0 { assert!(d.rests().len() == 1 && (d.rests()[0].0 - end).abs() < 2e-3 && d.rests()[0].1 == "h", "{e} {test}: {:?} {end}", d.rests()) } else { assert!(d.rests().is_empty()) }
            }
        }
        // It falls and stays
        near(&of("diagram(t = 0..5)\n  h'' = -9.81\n  h(0) = 1\n  when h < 0: h' = 0"), "h", |t| ball(0.0, t));
        // With units, and two values at once: the old ones count
        let d = of("g = 9.81 m/s^2\ndiagram(t = 0..3 s)\n  h' = v\n  v' = -g\n  h(0) = 1 m\n  n' = 0 Hz\n  when h < 0 m: v = -0,9 v, n = n + 1");
        near(&d, "h", |t| ball(0.9, t));
        near(&d, "n", |t| { let mut n = 0.0; let (mut at, mut v) = ((2.0f64 / 9.81).sqrt(), (2.0f64 * 9.81).sqrt()); while at < t { n += 1.0; v *= 0.9; at += 2.0 * v / 9.81 } n });
        near(&of("diagram(t = 0..5)\n  x' = 1\n  y' = 0\n  y(0) = 5\n  when t > 2: x = y, y = x"), "x", |t| if t < 2.0 { t } else { 3.0 + t });
        // A saw, a clock that counts, a switch with two thresholds
        near(&of("diagram(t = 0..5)\n  x' = 1\n  when x > 0.7: x = 0"), "x", |t| t % 0.7);
        near(&of("diagram(t = 0..9)\n  x' = cos t\n  n' = 0\n  when x = 0.5: n = n + 1"), "n", |t| [0.5235987756, 2.6179938780, 6.8067840828, 8.9011791852].iter().filter(|a| **a < t).count() as f64);
        near(&of("diagram(t = 0..9)\n  x' = cos t\n  n' = 0\n  when x > 0.5: n = n + 1"), "n", |t| [0.5235987756, 6.8067840828].iter().filter(|a| **a < t).count() as f64);
        let d = of("diagram(t = 0..20)\n  T' = 2 on - 0.1 T\n  on' = 0\n  on(0) = 1\n  when T > 12: on = 0\n  when T < 9: on = 1");
        assert!(d.rests().is_empty());
        let i = d.signals.iter().position(|s| s.name == "T").unwrap();
        assert!((400..2000).all(|k| (9.0 - 1e-4..12.0 + 1e-4).contains(&d.at(i, 9.2 + k as f64 * 0.0054))));
        // One event sets off another: y falls below 0 by the jump of x
        near(&of("diagram(t = 0..3)\n  x' = 1\n  n' = 0\n  when x > 1: x = -5\n  when x < -4: n = 7"), "n", |t| if t < 1.0 { 0.0 } else { 7.0 });
        for (text, want) in [
            ("when h < 0", "Write when h < 0: h' = -0.8 h'"), ("when h < 0: 5", "Write when h < 0: h' = -0.8 h'"),
            ("when h < 0: y = 1", "Only a signal given by its rate can jump: y' = …, 0 if it is constant between the events"),
            ("when h < 0: h = q", "q has no value"), ("when h < 1 m: h = 1", "Cannot join a plain number and m"),
        ] {
            match view(&format!("diagram(t = 0..5)\n  h' = -1\n  y = h\n  {text}")) { View::Error(e, _) => assert_eq!(e, want, "{text}"), v => panic!("{text}: {v:?}") }
        }
    }
    #[test]
    fn seconds_or_s() {
        near(&of("diagram(t = 0..4 s)\n  v = step(t - 2 s)"), "v", |t| if t < 2.0 { 0.0 } else { 1.0 });
        near(&of("diagram(t = 0..4 s)\n  v = tf(1/(1 + 2s), cos(t/(1 s)) 0 + 1)"), "v", |t| 1.0 - (-t / 2.0).exp());
        near(&of("diagram(h, t = 0..4 s)\n  h'' = -9.81 m/s^2\n  h'(0) = 3 m/s\n  h(0) = 2 m s / (1 s)"), "h", |t| 2.0 + 3.0 * t - 9.81 * t * t / 2.0);
        near(&of("diagram(t = 0..4)\n  s = 3 + t\n  v = 2 s"), "v", |t| 6.0 + 2.0 * t);
    }
    #[test]
    fn mistakes() {
        for (text, want) in [
            ("diagram(t = 0..5)\n  y = 1 - y", "This loop has no memory: y → y. An int or a tf in it gives it one"),
            ("diagram(t = 0..5)\n  e = 1 - y\n  y = 2 e", "This loop has no memory: e → y → e. An int or a tf in it gives it one"),
            ("diagram(t = 0..5 s)\n  y = 5 V + int(1 V)", "Cannot add V and Wb"),
            ("diagram(t = 0..5)\n  y = q + 1", "q has no value"),
            ("diagram(t = 0..5)\n  y = tf(s^2/(s + 1), 1)", "A transfer function needs at least as many powers of s below as above"),
            ("diagram(t = 0..5)\n  y = 1\n  y = 2", "y has a meaning already"),
            ("diagram(t = 0..5)", "Its signals stand below, each line indented: y = int(1 - y)"),
            ("diagram(z, t = 0..5)\n  y = 1", "z is no signal of this diagram"),
            ("d = diagram(t = 0..5)\n  y = 1\nd + 1", ""), ("diagram((x, x'), t = 0..5)\n  x'' = -x", ""), ("diagram((x, x'), t = 0..5 s)\n  x' = 1 V", "x' is no signal of this diagram"),
        ] {
            match view(text) { View::Error(e, _) => assert_eq!(e, want, "{text}"), View::Diagram(..) if want.is_empty() => {}, v => panic!("{text}: {v:?}") }
        }
        // The solution ends where it runs off.
        let d = of("diagram(t = 0..2)\n  y' = y^2\n  y(0) = 1");
        assert!((d.stops().unwrap() - 1.0).abs() < 1e-3);
        // Fast and slow at once is work for Julia, and is said, not guessed.
        assert!(matches!(view(STIFF[0].0), View::Error(e, _) if e.contains("work for Julia")));
    }
    const STIFF: [(&str, &str, f64, f64); 4] = [
        ("diagram(t = 0..1)\n  x' = -1e7 (x - cos t)", "x", 1.0, 0.5403023899),
        // Robertson's reaction; van der Pol; the values are those of a run with 1e-12
        ("diagram(t = 0..1e5)\n  a' = -0.04 a + 1e4 b c\n  b' = 0.04 a - 1e4 b c - 3e7 b^2\n  c' = 3e7 b^2\n  a(0) = 1", "a", 1e5, 0.0178659205),
        ("diagram(t = 0..200)\n  x'' = 100 (1 - x^2) x' - x\n  x(0) = 2", "x", 0.0, 2.0),
        ("R = 1 Ω\nC = 1 nF\ndiagram(t = 0..1 s)\n  v = tf(1/(1 + s R C * 1 Hz), 5 V cos(t/(1 s)))", "v", 0.5, 4.38791280945),
    ];
    /// NUMOGRAM_JULIA=folder cargo test --release with_julia -- --ignored --nocapture
    #[test]
    #[ignore]
    fn with_julia() {
        use crate::julia::{Julia, State, set_up, state};
        let folder = std::path::PathBuf::from(std::env::var("NUMOGRAM_JULIA").expect("a folder for Julia"));
        if state(&folder) != State::Ready { set_up(&folder).unwrap() }
        let (tell, told) = std::sync::mpsc::channel();
        let julia = Julia::new(folder, move |t, r| drop(tell.send((t, r))));
        let run = |text: &str| {
            let t = std::time::Instant::now();
            let mut s = Sheet { digits: 12, julia: State::Ready, ..Default::default() };
            let rows = s.run(text).0;
            let quick = t.elapsed();
            let tasks = s.tasks.borrow().clone();
            assert_eq!(tasks.len(), 1, "not stiff: {text} {:?}", rows.iter().map(|r| &r.view).collect::<Vec<_>>());
            julia.want(tasks.iter().cloned().collect());
            julia.ask(tasks[0].clone());
            let (task, reply) = told.recv().unwrap();
            println!("{:.1} ms until refused, {:.0} ms in all, {:?} points", quick.as_secs_f64() * 1e3, t.elapsed().as_secs_f64() * 1e3, reply.as_ref().map(|c| c.t.len()));
            s.courses.insert(task, reply);
            match s.run(text).0.into_iter().find(|r| !matches!(r.view, View::Empty | View::Value(_))).unwrap().view { View::Diagram(d, _) => d, v => panic!("{text}: {v:?}") }
        };
        for (text, name, at, want) in STIFF {
            for _ in 0..2 {
                let d = run(text);
                let i = d.signals.iter().position(|s| s.name == name).unwrap();
                assert!((d.at(i, at) - want).abs() < 2e-6 * want.abs(), "{text}: {} {want}", d.at(i, at));
            }
        }
        // Between the steps too, and every function as it is here: x keeps close to f.
        for f in ["sin(3t)", "cos t", "tan(t/2)", "asin(t/3)", "acos(t/3)", "atan(t)", "sinh t", "cosh t", "tanh t", "asinh t", "acosh(2 + t)", "atanh(t/3)", "exp(-t)", "ln(1 + t)", "log(1 + t)", "log2(1 + t)", "sqrt(1 + t)", "cbrt(1 + t)",
            "abs(t - 1)", "gamma(1 + t)", "erf t", "(1 + t)^1.7", "2^t", "t^2", "(1 + t)/(2 + t) - t", "root(3, 1 + t)", "min(t, 1)", "max(t, 1)", "atan2(t, 2)", "log(3, 1 + t)", "cot(1 + t/2)", "sec(t/2)", "csc(1 + t/2)", "(1 + t)!", "step(t - 1)", "sign(t - 1)", "floor(t)", "round(t)", "mod(t, 1.5)"] {
            let d = run(&format!("diagram(t = 0..2)\n  y = {f}\n  x' = -1e6 (x - y)"));
            let (x, y) = (d.signals.iter().position(|s| s.name == "x").unwrap(), d.signals.iter().position(|s| s.name == "y").unwrap());
            let worst = (1..400).map(|i| i as f64 * 0.005 + 0.0011).filter(|t| *t < 1.998).map(|t| (d.at(x, t) - d.at(y, t)).abs()).fold(0.0, f64::max);
            assert!(worst < 2e-4, "{f}: {worst}");
        }
        julia.quit();
    }
    #[test]
    fn as_blocks() {
        let d = of("Kp = 2\ndiagram(t = 0..5)\n  e = 1 - y\n  u = Kp e + 0.5 int(e)\n  y = tf(1/(s^2 + s + 1), u)");
        let all: Vec<String> = d.blocks.iter().map(|b| format!("{}{:?}", match &b.kind { super::Kind::Source(e) | super::Kind::Pass(e) => e.text(), k => format!("{k:?}") }, b.inputs.iter().map(|i| i.0).collect::<Vec<_>>())).collect();
        assert_eq!(all.join(" "), "1[] Sum[0, 6] Kp[1] ∫[1] 0.5[3] Sum[2, 4] 1/(s^2 + s + 1)[5]");
        assert!(d.blocks[1].inputs[1].1 && !d.blocks[1].inputs[0].1);
    }
    /// cargo test --release solving -- --ignored --nocapture
    #[test]
    #[ignore]
    fn solving() {
        for text in ["diagram(t = 0..20)\n  e = 1 - y\n  u = 2 e + 0.5 int(e)\n  y = tf(1/(s^2 + s + 1), u)", "diagram(t = 0..100)\n  x'' = 3 (1 - x^2) x' - x\n  x(0) = 1", "diagram(t = 0..1)\n  x' = -1e5 (x - cos t)"] {
            let t = std::time::Instant::now();
            let d = of(text);
            println!("{:.2} ms, {} steps", t.elapsed().as_secs_f64() * 1e3, d.run.t.len());
        }
    }
}
