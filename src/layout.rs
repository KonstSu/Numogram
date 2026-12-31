//! Formulas as boxes with a baseline: fractions, roots, powers, integrals.
use crate::expr::{Ex, num, starts_with_digit, sym};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    Roman,
    /// Names; the only one in another font, the rest differ in colour.
    Italic,
    Function,
    Unit,
    Sign,
}
#[derive(Clone, Debug)]
pub enum Mark {
    /// Text with its baseline at y.
    Text(String, Style, f64),
    /// Connected points and the width of the pen.
    Line(Vec<(f64, f64)>, f64),
    /// From, control point, to.
    Curve([(f64, f64); 3], f64),
}
#[derive(Clone, Debug, Default)]
pub struct Block {
    pub width: f64,
    /// Above and below the baseline.
    pub up: f64,
    pub down: f64,
    /// Marks at x and y, y grows downwards from the baseline.
    pub marks: Vec<(f64, f64, Mark)>,
}
pub trait Measure {
    fn width(&self, text: &str, style: Style, size: f64) -> f64;
}

impl Block {
    fn put(&mut self, b: Block, x: f64, y: f64) {
        self.width = self.width.max(x + b.width);
        self.up = self.up.max(b.up - y);
        self.down = self.down.max(b.down + y);
        self.marks.extend(b.marks.into_iter().map(|(mx, my, m)| (mx + x, my + y, m)));
    }
    fn then(mut self, b: Block, gap: f64) -> Block {
        let x = self.width + gap;
        self.put(b, x, 0.0);
        self
    }
    pub fn height(&self) -> f64 {
        self.up + self.down
    }
}

pub struct Layout<'a> {
    pub m: &'a dyn Measure,
}
impl Layout<'_> {
    pub fn text(&self, s: &str, style: Style, size: f64) -> Block {
        Block { width: self.m.width(s, style, size), up: size * 0.72, down: size * 0.22, marks: vec![(0.0, 0.0, Mark::Text(s.into(), style, size))] }
    }
    fn roman(&self, s: &str, size: f64) -> Block {
        self.text(s, Style::Roman, size)
    }
    fn sign_text(&self, s: &str, size: f64) -> Block {
        self.text(s, Style::Sign, size)
    }
    fn name(&self, s: &str, size: f64) -> Block {
        if matches!(s, "π" | "∞" | "…" | "ħ") || s.starts_with(|c: char| c.is_ascii_digit() || c == '-') { return self.roman(s, size) }
        if s == "□" {
            let (w, h) = (size * 0.5, size * 0.62);
            return Block { width: w + size * 0.12, up: h, down: size * 0.05, marks: vec![(size * 0.06, 0.0, Mark::Line(vec![(0.0, 0.0), (w, 0.0), (w, -h), (0.0, -h), (0.0, 0.0)], size * 0.05))] };
        }
        // R_1 and R1
        let digits = s.len() - s.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let (a, b) = s.split_once('_').filter(|(a, b)| !a.is_empty() && !b.is_empty()).unwrap_or(s.split_at(s.len() - digits));
        let style = if matches!(a, "e" | "i") && b.is_empty() { Style::Roman } else { Style::Italic };
        let mut r = self.text(greek(a), style, size);
        if !b.is_empty() {
            let x = r.width + size * 0.04;
            r.put(self.roman(b, size * 0.68), x, size * 0.2);
        }
        r
    }
    fn bracket(&self, inner: Block, size: f64) -> Block {
        let (up, down) = (inner.up + size * 0.06, inner.down + size * 0.06);
        if up + down < size * 1.35 {
            return self.sign_text("(", size).then(inner, 0.0).then(self.sign_text(")", size), 0.0);
        }
        let w = size * 0.26;
        let bow = |a: f64, b: f64| Block { width: w, up, down, marks: vec![(0.0, 0.0, Mark::Curve([(a, -up), (b, (down - up) / 2.0), (a, down)], size * 0.06))] };
        bow(w * 0.9, -w * 0.5).then(inner, size * 0.04).then(bow(w * 0.1, w * 1.5), size * 0.04)
    }
    fn level(e: &Ex) -> u8 {
        match e {
            Ex::Eq(..) | Ex::List(_) | Ex::Conv(..) => 0,
            Ex::Add(..) | Ex::Sub(..) | Ex::Neg(_) => 1,
            Ex::Mul(..) => 2,
            Ex::Call(n, _) if matches!(&**n, "integrate" | "sum" | "product" | "limit" | "diff" | "quantity") => 2,
            Ex::Div(..) => 3,
            Ex::Pow(..) => 4,
            Ex::Call(n, _) if &**n == "exp" => 4,
            _ => 5,
        }
    }
    fn at_least(&self, e: &Ex, level: u8, size: f64) -> Block {
        let b = self.lay(e, size);
        if Self::level(e) < level { self.bracket(b, size) } else { b }
    }
    fn raised(&self, mut base: Block, x: &Ex, size: f64) -> Block {
        let p = self.lay(x, (size * 0.7).max(9.0));
        let y = -(base.up - size * 0.3).max(size * 0.38) - (p.down - size * 0.16).max(0.0);
        let at = base.width + size * 0.05;
        base.put(p, at, y);
        base
    }
    /// A large sign with its limits above and below.
    fn sign(&self, s: &str, above: Option<&Ex>, below: Option<&Ex>, size: f64) -> Block {
        let big = size * 1.55;
        let mut g = self.text(s, Style::Function, big);
        (g.up, g.down) = (size * 1.05, size * 0.4);
        g.marks[0].1 = size * 0.12;
        let small = size * 0.66;
        let (a, b) = (above.map(|e| self.lay(e, small)), below.map(|e| self.lay(e, small)));
        let w = [g.width, a.as_ref().map_or(0.0, |a| a.width), b.as_ref().map_or(0.0, |b| b.width)].into_iter().fold(0.0, f64::max);
        let mut r = Block::default();
        let (up, down) = (g.up, g.down);
        let x = (w - g.width) / 2.0;
        r.put(g, x, 0.0);
        if let Some(a) = a { let (x, y) = ((w - a.width) / 2.0, -up - a.down - size * 0.05); r.put(a, x, y) }
        if let Some(b) = b { let (x, y) = ((w - b.width) / 2.0, down + b.up + size * 0.05); r.put(b, x, y) }
        r.width = w;
        r
    }
    fn row(&self, items: impl IntoIterator<Item = Block>, gap: f64) -> Block {
        items.into_iter().reduce(|a, b| a.then(b, gap)).unwrap_or_default()
    }
    pub fn lay(&self, e: &Ex, size: f64) -> Block {
        let op = |s: &str, a: Block, b: Block, gap: f64| a.then(self.sign_text(s, size), size * gap).then(b, size * gap);
        if let Some((n, u)) = e.literal() { return self.call("quantity", &[n, u], size) }
        match e {
            Ex::Num(s) => {
                if let Some((m, x)) = s.split_once('e') {
                    let x = x.strip_prefix('-').map_or_else(|| num(x), |x| Ex::Neg(Rc::new(num(x))));
                    return self.lay(&Ex::Mul(Rc::new(num(m)), Rc::new(Ex::Pow(Rc::new(num("10")), Rc::new(x)))), size);
                }
                self.roman(&grouped(s), size)
            }
            Ex::Sym(s) => self.name(s, size),
            Ex::Unit(s) => self.text(s, Style::Unit, size),
            Ex::Val(_, e) => self.lay(e, size),
            Ex::Add(a, b) => op("+", self.lay(a, size), self.at_least(b, 1, size), 0.22),
            Ex::Sub(a, b) => op("−", self.lay(a, size), self.at_least(b, 2, size), 0.22),
            Ex::Neg(a) => self.roman("−", size).then(self.at_least(a, 2, size), size * 0.05),
            Ex::Mul(a, b) => {
                let (x, y) = (self.at_least(a, 2, size), self.at_least(b, 2, size));
                if starts_with_digit(b) || (matches!(**a, Ex::Unit(_)) && matches!(**b, Ex::Unit(_))) { op("·", x, y, 0.12) } else { x.then(y, size * 0.17) }
            }
            Ex::Div(a, b) => {
                let small = if size > 13.0 { size * 0.92 } else { size };
                let (a, b) = (self.lay(a, small), self.lay(b, small));
                let w = a.width.max(b.width) + size * 0.3;
                let axis = -size * 0.26;
                let mut r = Block { width: w, ..Default::default() };
                let (xa, ya) = ((w - a.width) / 2.0, axis - a.down - size * 0.1);
                let (xb, yb) = ((w - b.width) / 2.0, axis + b.up + size * 0.14);
                r.put(a, xa, ya);
                r.put(b, xb, yb);
                r.marks.push((0.0, axis, Mark::Line(vec![(size * 0.05, 0.0), (w - size * 0.05, 0.0)], size * 0.055)));
                r
            }
            Ex::Pow(a, x) => {
                if let (Ex::Call(n, args), Ex::Num(_)) = (&**a, &**x) && args.len() == 1 && PLAIN_NAMES.contains(&&**n) {
                    let f = self.raised(self.text(n, Style::Function, size), x, size);
                    return self.applied(f, &args[0], size);
                }
                self.raised(self.at_least(a, 5, size), x, size)
            }
            Ex::Fact(a) => self.at_least(a, 5, size).then(self.roman("!", size), 0.0),
            Ex::Pct(a) => self.at_least(a, 5, size).then(self.roman("%", size), 0.0),
            Ex::Eq(a, b) => op("=", self.lay(a, size), self.lay(b, size), 0.28),
            Ex::Conv(a, b) => op("→", self.lay(a, size), match &**b { Ex::Sym(s) => self.text(s, Style::Unit, size), b => self.unit(b, size) }, 0.3),
            Ex::List(l) => {
                let nested = l.iter().any(|e| matches!(e, Ex::List(_)));
                self.row(l.iter().map(|e| if nested { self.bracket(self.lay(e, size), size) } else { self.lay(e, size) }.then(Block::default(), 0.0)), size * 1.1)
            }
            Ex::Call(n, a) => self.call(n, a, size),
        }
    }
    fn applied(&self, f: Block, arg: &Ex, size: f64) -> Block {
        if matches!(arg, Ex::Sym(_) | Ex::Num(_)) { f.then(self.lay(arg, size), size * 0.17) } else { f.then(self.bracket(self.lay(arg, size), size), 0.0) }
    }
    fn call(&self, n: &str, a: &[Ex], size: f64) -> Block {
        match (n, a.len()) {
            ("quantity", 2) => {
                let gap = if matches!(&a[1], Ex::Unit(u) if &**u == "°") { 0.0 } else { size * 0.2 };
                self.at_least(&a[0], 1, size).then(self.unit(&a[1], size), gap)
            }
            ("define", 2) => self.lay(&a[0], size).then(self.sign_text("≔", size), size * 0.28).then(self.lay(&a[1], size), size * 0.28),
            ("every", 2..) => {
                let mut b = self.text("every", Style::Function, size).then(self.lay(&a[0], size), size * 0.35).then(self.sign_text(":", size), size * 0.1);
                for (i, s) in a[1..].iter().enumerate() {
                    if i > 0 { b = b.then(self.sign_text(",", size), size * 0.05) }
                    b = b.then(self.lay(s, size), size * 0.4);
                }
                b
            }
            // when h < 0: h' ≔ …
            ("when", 4..) if let Ex::Sym(sign) = &a[1] => {
                let gap = size * 0.28;
                let mut b = self.text("when", Style::Function, size).then(self.lay(&a[0], size), size * 0.35).then(self.sign_text(sign, size), gap).then(self.lay(&a[2], size), gap).then(self.sign_text(":", size), size * 0.1);
                for (i, s) in a[3..].iter().enumerate() {
                    if i > 0 { b = b.then(self.sign_text(",", size), size * 0.05) }
                    b = b.then(self.lay(s, size), size * 0.4);
                }
                b
            }
            ("matrix", _) => self.matrix(a, size),
            ("exact" | "decimal", 1) => self.lay(&a[0], size).then(self.sign_text("→", size), size * 0.3).then(self.text(n, Style::Unit, size), size * 0.3),
            ("mod", 2) => self.at_least(&a[0], 3, size).then(self.text("mod", Style::Function, size), size * 0.28).then(self.at_least(&a[1], 3, size), size * 0.28),
            // f |x = a
            ("subst", 3) => {
                let f = self.at_least(&a[0], 2, size);
                let at = self.lay(&Ex::Eq(Rc::new(a[1].clone()), Rc::new(a[2].clone())), (size * 0.7).max(9.0));
                let (up, down) = (f.up.max(size * 0.75), f.down.max(size * 0.3) + size * 0.1);
                let x = f.width + size * 0.14;
                let mut b = f;
                let bar = Block { width: size * 0.06, up, down, marks: vec![(0.0, 0.0, Mark::Line(vec![(0.0, -up), (0.0, down)], size * 0.05))] };
                b.put(bar, x, 0.0);
                b.put(at, x + size * 0.12, down);
                b
            }
            // Curves are a list with brackets here; elsewhere lists are solutions side by side.
            ("plot" | "diagram", 1..) if matches!(&a[0], Ex::List(_)) => {
                let mut a = a.to_vec();
                if let Ex::List(l) = &a[0] { a[0] = crate::expr::call("", l.clone()) }
                self.call(n, &a, size)
            }
            ("range", 2) => self.lay(&a[0], size).then(self.sign_text("..", size), size * 0.12).then(self.lay(&a[1], size), size * 0.12),
            // ISO 80000-2: lg to 10, lb to 2, log only with its base
            ("log", 1) => self.applied(self.text("lg", Style::Function, size), &a[0], size),
            ("log2", 1) => self.applied(self.text("lb", Style::Function, size), &a[0], size),
            ("log", 2) => {
                let mut f = self.text("log", Style::Function, size);
                let base = self.lay(&a[0], (size * 0.7).max(9.0));
                let w = f.width;
                f.put(base, w, size * 0.22);
                self.applied(f, &a[1], size)
            }
            ("determinant", 1) if matches!(&a[0], Ex::Call(n, _) if &**n == "matrix") => self.text("det", Style::Function, size).then(self.lay(&a[0], size), size * 0.12),
            ("determinant", 1) => self.applied(self.text("det", Style::Function, size), &a[0], size),
            ("invert", 1) => self.lay(&Ex::Pow(Rc::new(a[0].clone()), Rc::new(Ex::Neg(Rc::new(num("1"))))), size),
            ("transpose", 1) => self.raised(self.at_least(&a[0], 5, size), &Ex::Unit("T".into()), size),
            ("sqrt", 1) => self.root(&a[0], None, size),
            ("cbrt", 1) => self.root(&a[0], Some(&num("3")), size),
            ("root", 2) => self.root(&a[1], Some(&a[0]), size),
            ("exp", 1) => self.raised(self.roman("e", size), &a[0], size),
            ("abs", 1) => {
                let b = self.lay(&a[0], size);
                let bar = Block { width: size * 0.12, up: b.up, down: b.down, marks: vec![(size * 0.06, 0.0, Mark::Line(vec![(0.0, -b.up), (0.0, b.down)], size * 0.055))] };
                bar.clone().then(b, size * 0.05).then(bar, size * 0.05)
            }
            ("integrate", 2 | 4) => {
                let mut s = self.text("∫", Style::Function, size * 1.75);
                (s.up, s.down) = (size * 1.25, size * 0.62);
                s.marks[0].1 = size * 0.2;
                if a.len() == 4 {
                    let small = size * 0.66;
                    let w = s.width;
                    s.put(self.lay(&a[3], small), w + size * 0.05, -size * 0.95);
                    s.put(self.lay(&a[2], small), w - size * 0.15, size * 0.55);
                }
                s.then(self.at_least(&a[0], 2, size), size * 0.15).then(self.roman("d", size), size * 0.2).then(self.lay(&a[1], size), size * 0.02)
            }
            ("diff", 2 | 3) => {
                let d = |x: Option<&Ex>, of: Option<&Ex>| {
                    let mut b = self.roman("d", size * 0.92);
                    if let Some(v) = of { b = b.then(self.lay(v, size * 0.92), size * 0.02) }
                    match x { Some(x) if *x != num("1") => self.raised(b, x, size * 0.92), _ => b }
                };
                let (top, low) = (d(a.get(2), None), d(a.get(2), Some(&a[1])));
                let w = top.width.max(low.width) + size * 0.2;
                let axis = -size * 0.26;
                let mut r = Block { width: w, ..Default::default() };
                let (xa, ya, xb, yb) = ((w - top.width) / 2.0, axis - top.down - size * 0.08, (w - low.width) / 2.0, axis + low.up + size * 0.12);
                r.put(top, xa, ya);
                r.put(low, xb, yb);
                r.marks.push((0.0, axis, Mark::Line(vec![(0.0, 0.0), (w, 0.0)], size * 0.055)));
                r.then(self.at_least(&a[0], 2, size), size * 0.17)
            }
            ("sum" | "product", 4) => {
                let from = Ex::Eq(Rc::new(a[1].clone()), Rc::new(a[2].clone()));
                self.sign(if n == "sum" { "∑" } else { "∏" }, Some(&a[3]), Some(&from), size).then(self.at_least(&a[0], 2, size), size * 0.17)
            }
            ("limit", 3 | 4) => {
                let small = size * 0.66;
                let mut to = self.lay(&a[1], small).then(self.roman("→", small), size * 0.08).then(self.lay(&a[2], small), size * 0.08);
                if let Some(side) = a.get(3) { to = self.raised(to, &sym(if *side == sym("left") { "−" } else { "+" }), small) }
                let l = self.text("lim", Style::Function, size);
                let w = l.width.max(to.width);
                let mut r = Block { width: w, ..Default::default() };
                let (xl, xt, y) = ((w - l.width) / 2.0, (w - to.width) / 2.0, l.down + to.up);
                r.put(l, xl, 0.0);
                r.put(to, xt, y);
                r.then(self.at_least(&a[0], 2, size), size * 0.17)
            }
            (_, 1) if PLAIN_NAMES.contains(&n) => self.applied(self.text(n, Style::Function, size), &a[0], size),
            _ => {
                let mut inner = Block::default();
                for (i, e) in a.iter().enumerate() {
                    if i > 0 { inner = inner.then(self.roman(",", size), 0.0) }
                    inner = inner.then(self.lay(e, size), if i > 0 { size * 0.2 } else { 0.0 });
                }
                let name = if n.chars().count() == 1 { self.name(n, size) } else { self.text(n, Style::Function, size) };
                name.then(self.bracket(inner, size), 0.0)
            }
        }
    }
    /// Units stay on the line: m/s, and J K⁻¹ mol⁻¹ from two below the bar on.
    fn unit(&self, e: &Ex, size: f64) -> Block {
        fn parts(e: &Ex, below: bool, out: &mut Vec<(Ex, bool)>) {
            match e {
                Ex::Mul(a, b) => { parts(a, below, out); parts(b, below, out) }
                Ex::Div(a, b) => { parts(a, below, out); parts(b, !below, out) }
                e => out.push((e.clone(), below)),
            }
        }
        let mut all = vec![];
        parts(e, false, &mut all);
        let one = all.iter().filter(|p| p.1).count() == 1;
        let mut r = Block::default();
        for (i, (u, below)) in all.iter().enumerate() {
            let b = match (u, below) {
                (Ex::Pow(a, x), true) if !one => self.lay(&Ex::Pow(a.clone(), Rc::new(Ex::Neg(x.clone()))), size),
                (u, true) if !one => self.lay(&Ex::Pow(Rc::new(u.clone()), Rc::new(Ex::Neg(Rc::new(num("1"))))), size),
                (u, _) => self.lay(u, size),
            };
            if *below && one { r = r.then(self.text("/", Style::Unit, size), size * 0.02).then(b, size * 0.02) } else { r = r.then(b, if i > 0 { size * 0.16 } else { 0.0 }) }
        }
        r
    }
    fn matrix(&self, rows: &[Ex], size: f64) -> Block {
        let cells: Vec<Vec<Block>> = rows.iter().map(|r| r.parts().iter().map(|e| self.lay(e, size)).collect()).collect();
        let columns = cells.iter().map(Vec::len).max().unwrap_or(0);
        let wide: Vec<f64> = (0..columns).map(|c| cells.iter().filter_map(|r| r.get(c)).map(|b| b.width).fold(0.0, f64::max)).collect();
        let (gap, line) = (size * 0.8, size * 0.35);
        let high: Vec<(f64, f64)> = cells.iter().map(|r| (r.iter().map(|b| b.up).fold(size * 0.7, f64::max), r.iter().map(|b| b.down).fold(size * 0.2, f64::max))).collect();
        let total = high.iter().map(|h| h.0 + h.1).sum::<f64>() + line * (high.len().max(1) - 1) as f64;
        let mut y = -size * 0.26 - total / 2.0;
        let (top, edge) = (y - size * 0.12, size * 0.3);
        let mut r = Block::default();
        for (row, (up, down)) in cells.into_iter().zip(high) {
            let mut x = edge;
            for (c, b) in row.into_iter().enumerate() {
                let at = x + (wide[c] - b.width) / 2.0;
                r.put(b, at, y + up);
                x += wide[c] + gap;
            }
            y += up + down + line;
        }
        let bottom = y - line + size * 0.12;
        let w = edge * 2.0 + wide.iter().sum::<f64>() + gap * (columns.max(1) - 1) as f64;
        let (a, b, k, pen) = (size * 0.08, w - size * 0.08, size * 0.13, size * 0.055);
        r.marks.push((0.0, 0.0, Mark::Line(vec![(a + k, top), (a, top), (a, bottom), (a + k, bottom)], pen)));
        r.marks.push((0.0, 0.0, Mark::Line(vec![(b - k, top), (b, top), (b, bottom), (b - k, bottom)], pen)));
        Block { width: w, up: -top, down: bottom, marks: r.marks }
    }
    fn root(&self, e: &Ex, index: Option<&Ex>, size: f64) -> Block {
        let b = self.lay(e, size);
        let (up, down) = (b.up + size * 0.16, b.down);
        let pen = size * 0.055;
        let index = index.map(|i| self.lay(i, size * 0.55));
        let x0 = index.as_ref().map_or(0.0, |i| (i.width - size * 0.2).max(0.0));
        let w = size * 0.5;
        let mut r = Block { width: x0 + w + b.width + size * 0.1, up: up + pen, down, marks: vec![] };
        let right = r.width;
        r.marks.push((0.0, 0.0, Mark::Line(vec![(x0, -size * 0.22), (x0 + size * 0.12, -size * 0.3), (x0 + size * 0.27, down), (x0 + w * 0.86, -up), (right, -up)], pen)));
        r.put(b, x0 + w, 0.0);
        if let Some(i) = index { r.put(i, 0.0, -size * 0.42) }
        r.width = right;
        r
    }
}
const PLAIN_NAMES: &[&str] = &["sin", "cos", "tan", "cot", "sec", "csc", "asin", "acos", "atan", "sinh", "cosh", "tanh", "asinh", "acosh", "atanh", "ln", "log", "erf"];

/// 1234567.5 as 1 234 567.5
fn grouped(s: &str) -> String {
    let (a, b) = s.split_once('.').map_or((s, None), |(a, b)| (a, Some(b)));
    let mut out = String::new();
    for (i, c) in a.chars().enumerate() {
        if i > 0 && a.len() > 4 && (a.len() - i) % 3 == 0 { out.push('\u{2009}') }
        out.push(c);
    }
    if let Some(b) = b { out += "."; out += b }
    out
}
fn greek(s: &str) -> &str {
    match s {
        "alpha" => "α", "beta" => "β", "gamma" => "γ", "delta" => "δ", "epsilon" | "eps" => "ε", "zeta" => "ζ", "eta" => "η", "theta" => "θ", "kappa" => "κ",
        "lambda" => "λ", "mu" | "µ" => "μ", "nu" => "ν", "xi" => "ξ", "rho" => "ρ", "sigma" => "σ", "tau" => "τ", "phi" => "φ", "chi" => "χ", "psi" => "ψ",
        "omega" => "ω", "Delta" => "Δ", "Sigma" => "Σ", "Phi" => "Φ", "Psi" => "Ψ", "Omega" => "Ω", s => s,
    }
}
