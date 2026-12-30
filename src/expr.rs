//! Expressions: reading what the user or Maxima writes, and writing them as text, LaTeX or for Maxima.
use crate::{eval::Quantity, units};
use std::{collections::HashSet, rc::Rc};

#[derive(Clone, Debug, PartialEq)]
pub enum Ex {
    /// Decimal text without a sign: 12, 0.5, 1.5e-7
    Num(Rc<str>),
    Sym(Rc<str>),
    Unit(Rc<str>),
    /// A variable that has a value: the number for quick work, the expression for exact work.
    Val(Rc<Quantity>, Rc<Ex>),
    Add(Rc<Ex>, Rc<Ex>),
    Sub(Rc<Ex>, Rc<Ex>),
    Mul(Rc<Ex>, Rc<Ex>),
    Div(Rc<Ex>, Rc<Ex>),
    Pow(Rc<Ex>, Rc<Ex>),
    Neg(Rc<Ex>),
    Fact(Rc<Ex>),
    Pct(Rc<Ex>),
    Call(Rc<str>, Vec<Ex>),
    Eq(Rc<Ex>, Rc<Ex>),
    List(Vec<Ex>),
    /// A value and the unit, or hex, bin, oct, to show it in.
    Conv(Rc<Ex>, Rc<Ex>),
}
use Ex::*;

pub fn num(s: impl Into<Rc<str>>) -> Ex {
    Num(s.into())
}
pub fn sym(s: impl Into<Rc<str>>) -> Ex {
    Sym(s.into())
}
pub fn call(name: &str, args: Vec<Ex>) -> Ex {
    Call(name.into(), args)
}

#[derive(Debug, PartialEq)]
pub enum Statement {
    Expr(Ex),
    Var(String, Ex),
    Fun(String, Vec<String>, Ex),
}
#[derive(Debug, PartialEq, Clone)]
pub enum Trouble {
    /// The user is likely still typing.
    Unfinished,
    Wrong(String),
}
pub struct Parsed {
    pub what: Statement,
    /// `1/2 x` was read as 1/(2 x), which is worth showing.
    pub doubtful: bool,
    /// Brackets at the end were added.
    pub unclosed: bool,
    /// Variables that hide a unit: `5 V` after `V = 3`.
    pub hidden: Vec<String>,
}

/// Functions of numbers, with aliases.
pub const PLAIN: &[&str] = &[
    "sin", "cos", "tan", "cot", "sec", "csc", "asin", "acos", "atan", "atan2", "sinh", "cosh", "tanh", "asinh", "acosh", "atanh", "sqrt",
    "cbrt", "root", "exp", "ln", "log", "log2", "abs", "sign", "floor", "ceil", "round", "min", "max", "mod", "gcd", "lcm", "nCr", "nPr",
    "gamma", "erf",
];
/// Functions that only Maxima answers.
pub const SYMBOLIC: &[&str] = &[
    "diff", "integrate", "solve", "nsolve", "limit", "sum", "product", "taylor", "factor", "expand", "simplify", "partfrac", "laplace",
    "ilt", "subst", "dsolve", "matrix", "determinant", "invert",
];
/// Functions of Maxima whose second argument is a name.
const WITH_NAME: &[&str] = &[
    "residue", "coeff", "ratcoef", "ratcoeff", "bothcoef", "hipow", "lopow", "powerseries", "tlimit", "antid", "antidiff", "risch", "nusum", "unsum", "ode2", "desolve", "realpart_of",
    "quotient", "remainder", "divide", "resultant", "bezout", "poly_discriminant", "find_root", "bf_find_root", "newton", "romberg", "quad_qag", "quad_qags", "quad_qagi", "quad_qawc", "quad_qawf",
    "quad_qawo", "quad_qaws", "fourier", "foursimp", "fourint", "changevar", "specint", "at", "pade", "jacobian", "hessian", "wronskian", "grobner_basis", "eliminate", "linsolve", "algsys", "trigrat_of", "makelist",
    "mnewton", "to_poly_solve", "ldefint", "lsum", "gosper", "pdiff", "minimize_lp", "facsum", "collectterms", "contrib_ode", "runge1", "rk", "grad", "div", "curl", "laplacian",
];
/// Whether Maxima has to work on this function.
pub fn symbolic(name: &str) -> bool {
    name != "quantity" && !PLAIN.contains(&name)
}
pub fn canonical(name: &str) -> &str {
    match name {
        "arcsin" => "asin",
        "arccos" => "acos",
        "arctan" | "atg" | "arctg" => "atan",
        "tg" => "tan",
        "ctg" => "cot",
        "sh" => "sinh",
        "ch" => "cosh",
        "lg" | "log10" => "log",
        "lb" => "log2",
        "int" | "∫" => "integrate",
        "lim" => "limit",
        "prod" => "product",
        "√" => "sqrt",
        "∑" => "sum",
        "∏" => "product",
        "∂" => "diff",
        "det" => "determinant",
        "inv" => "invert",
        "ceiling" => "ceil",
        "signum" | "sgn" => "sign",
        "ncr" | "binomial" => "nCr",
        "npr" => "nPr",
        "Γ" => "gamma",
        n => n,
    }
}
fn builtin(name: &str) -> bool {
    let n = canonical(name);
    PLAIN.contains(&n) || SYMBOLIC.contains(&n)
}

/// `t` and `s` in `laplace(f, t, s)`.
pub fn third_is_a_name(function: &str) -> bool {
    ["laplace", "ilt", "dsolve"].contains(&function)
}
/// Whether the second argument names a variable of the function itself.
pub fn binds(function: &str) -> bool {
    WITH_NAME.contains(&function) || SYMBOLIC.contains(&function) && !["factor", "expand", "simplify", "matrix", "determinant", "invert"].contains(&function)
}

pub trait Names {
    fn function(&self, name: &str) -> bool;
    fn variable(&self, name: &str) -> bool;
    /// A function that only Maxima knows.
    fn external(&self, _: &str) -> bool { false }
}

#[derive(Clone, Debug, PartialEq)]
enum T {
    Num(String),
    Id(String),
    Op(char),
    Arrow,
}
struct Token {
    t: T,
    space: bool,
}

fn lex(s: &str, maxima: bool) -> Result<Vec<Token>, Trouble> {
    let c: Vec<char> = s.chars().collect();
    let (mut i, mut depth, mut space) = (0, 0, false);
    let mut out: Vec<Token> = vec![];
    let mut open: Vec<char> = vec![];
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    while i < c.len() {
        let ch = c[i];
        let start = i;
        let t = if ch.is_whitespace() {
            i += 1;
            space = true;
            continue;
        } else if ch.is_ascii_digit() || (ch == '.' && digit(i + 1)) {
            let radix = match c.get(i + 1) { Some('x') => 16, Some('b') => 2, Some('o') => 8, _ => 10 };
            if ch == '0' && radix != 10 && !maxima && c.get(i + 2).is_some_and(|d| d.is_digit(radix)) {
                i += 2;
                while c.get(i).is_some_and(|d| d.is_digit(radix)) { i += 1 }
                let text: String = c[start + 2..i].iter().collect();
                T::Num(u128::from_str_radix(&text, radix).map_err(|_| Trouble::Wrong("This number is too long".into()))?.to_string())
            } else {
                let mut text = String::new();
                let mut point = false;
                loop {
                    if digit(i) {
                        text.push(c[i]);
                    } else if !point && (c.get(i) == Some(&'.') || (c.get(i) == Some(&',') && depth == 0 && !maxima && digit(i + 1))) {
                        point = true;
                        text.push('.');
                    } else {
                        break;
                    }
                    i += 1;
                }
                let sign = usize::from(matches!(c.get(i + 1), Some('+' | '-' | '−')));
                if matches!(c.get(i), Some('e' | 'E' | 'b')) && (c[i] != 'b' || maxima) && digit(i + 1 + sign) {
                    text.push('e');
                    i += 1;
                    if sign == 1 { if c[i] != '+' { text.push('-') } i += 1 }
                    while digit(i) { text.push(c[i]); i += 1 }
                }
                if text.starts_with('.') { text.insert(0, '0') }
                T::Num(text.trim_end_matches('.').to_string())
            }
        } else if ch.is_alphabetic() || ch == '_' || ch == '°' || (maxima && matches!(ch, '%' | '?')) || matches!(ch, 'µ' | '√' | '∞' | '∫' | '∑' | '∏' | '∂' | 'ℓ') {
            i += 1;
            if !matches!(ch, '√' | '∞' | '∫' | '∑' | '∏' | '∂') {
                while c.get(i).is_some_and(|d| d.is_alphanumeric() && !"²³¹⁰⁴⁵⁶⁷⁸⁹".contains(*d) || *d == '_' || matches!(*d, '∞' | '☉') && c[i - 1] == '_' || (maxima && *d == '%')) { i += 1 }
            }
            let name: String = c[start..i].iter().map(|c| match c { 'μ' => 'µ', '\u{2126}' => 'Ω', c => *c }).collect();
            // Greek mu alone is a name, in front of a unit it is micro: both are written µ here.
            T::Id(name)
        } else if let Some(d) = "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().position(|x| x == ch).or((ch == '⁻').then_some(10)) {
            let mut text = String::new();
            let mut d = Some(d);
            while let Some(v) = d {
                if v == 10 { text.push('-') } else { text.push((b'0' + v as u8) as char) }
                i += 1;
                d = c.get(i).and_then(|ch| "⁰¹²³⁴⁵⁶⁷⁸⁹⁻".chars().position(|x| x == *ch));
            }
            out.push(Token { t: T::Op('^'), space: false });
            if let Some(rest) = text.strip_prefix('-') {
                out.push(Token { t: T::Op('-'), space: false });
                text = rest.into();
            }
            T::Num(text)
        } else {
            i += 1;
            let next = c.get(i).copied();
            match ch {
                '-' | '−' if next == Some('>') => { i += 1; T::Arrow }
                '→' => T::Arrow,
                '*' if next == Some('*') => { i += 1; T::Op('^') }
                '=' if next == Some('=') => { i += 1; T::Op('=') }
                '×' | '·' | '⋅' | '*' => T::Op('*'),
                '÷' | '/' => T::Op('/'),
                '−' | '–' | '-' => T::Op('-'),
                // Rows of a matrix; elsewhere both separate arguments.
                ';' if open.last() == Some(&'[') => T::Op(';'),
                ';' | ',' => T::Op(','),
                '□' => return Err(Trouble::Unfinished),
                '(' | '[' => { depth += 1; open.push(ch); T::Op(ch) }
                ')' | ']' => { depth -= 1; open.pop(); T::Op(ch) }
                '+' | '^' | '!' | '%' | '=' => T::Op(ch),
                '\'' if maxima => continue,
                _ => return Err(Trouble::Wrong(format!("Unexpected “{ch}”"))),
            }
        };
        out.push(Token { t, space });
        space = false;
    }
    Ok(out)
}

struct Parser<'a> {
    t: Vec<Token>,
    i: usize,
    names: &'a dyn Names,
    maxima: bool,
    bound: Vec<String>,
    doubtful: bool,
    unclosed: bool,
    hidden: Vec<String>,
}
type R = Result<Ex, Trouble>;

struct Nothing;
impl Names for Nothing {
    fn function(&self, _: &str) -> bool { false }
    fn variable(&self, _: &str) -> bool { false }
}

/// One line of the sheet.
pub fn parse(s: &str, names: &dyn Names) -> Result<Parsed, Trouble> {
    let mut p = Parser { t: lex(s, false)?, i: 0, names, maxima: false, bound: vec![], doubtful: false, unclosed: false, hidden: vec![] };
    if let Some(T::Op('*' | '/' | '^' | '+' | '!')) = p.t.first().map(|t| &t.t) {
        p.t.insert(0, Token { t: T::Id("ans".into()), space: false });
    }
    let what = p.statement()?;
    if let Some(t) = p.t.get(p.i) {
        return Err(Trouble::Wrong(match &t.t {
            T::Op(c) => format!("Unexpected “{c}”"),
            T::Num(n) => format!("An operator is missing before {n}"),
            T::Id(n) => format!("An operator is missing before {n}"),
            T::Arrow => "Only one conversion is possible".into(),
        }));
    }
    p.hidden.dedup();
    Ok(Parsed { what, doubtful: p.doubtful, unclosed: p.unclosed, hidden: p.hidden })
}
/// A result of Maxima; None if it holds something without a place here.
pub fn parse_maxima(s: &str) -> Option<Ex> {
    let mut p = Parser { t: lex(s, true).ok()?, i: 0, names: &Nothing, maxima: true, bound: vec![], doubtful: false, unclosed: false, hidden: vec![] };
    let e = p.equation().ok()?;
    (p.i == p.t.len() && !p.unclosed).then_some(e)
}

impl Parser<'_> {
    fn peek(&self) -> Option<&T> {
        self.t.get(self.i).map(|t| &t.t)
    }
    fn is(&self, c: char) -> bool {
        self.peek() == Some(&T::Op(c))
    }
    fn eat(&mut self, c: char) -> bool {
        let yes = self.is(c);
        self.i += usize::from(yes);
        yes
    }
    fn close(&mut self, c: char) -> Result<(), Trouble> {
        if self.eat(c) {
            Ok(())
        } else if self.i == self.t.len() {
            self.unclosed = true;
            Ok(())
        } else {
            Err(Trouble::Wrong(format!("“{c}” is missing")))
        }
    }
    fn id(&self, at: usize) -> Option<&str> {
        match self.t.get(at).map(|t| &t.t) { Some(T::Id(s)) => Some(s), _ => None }
    }
    fn op(&self, at: usize, c: char) -> bool {
        self.t.get(at).is_some_and(|t| t.t == T::Op(c))
    }
    fn conversion(&self) -> bool {
        match self.peek() {
            Some(T::Arrow) => true,
            Some(T::Id(s)) => (s == "to" || s == "in") && !self.maxima && self.i > 0 && !self.names.variable(s),
            _ => false,
        }
    }
    fn is_function(&self, n: &str) -> bool {
        !self.bound.iter().any(|b| b == n) && (self.names.function(n) || (builtin(n) && !self.names.variable(n)))
    }

    fn statement(&mut self) -> Result<Statement, Trouble> {
        if let Some(name) = self.id(0).map(str::to_string) {
            let taken = || Trouble::Wrong(format!("{name} already has a meaning"));
            let reserved = builtin(&name) || ["ans", "to", "in", "inf", "∞"].contains(&&*name);
            if self.op(1, '=') {
                if reserved { return Err(taken()) }
                self.i = 2;
                return Ok(Statement::Var(name, self.whole()?));
            }
            if self.op(1, '(') {
                let mut params = vec![];
                let mut i = 2;
                while let Some(p) = self.id(i) {
                    params.push(p.to_string());
                    i += 1;
                    if self.op(i, ',') { i += 1 } else { break }
                }
                if !params.is_empty() && self.op(i, ')') && self.op(i + 1, '=') && !builtin(&name) {
                    self.i = i + 2;
                    self.bound = params.clone();
                    return Ok(Statement::Fun(name, params, self.whole()?));
                }
            }
        }
        self.whole().map(Statement::Expr)
    }
    fn whole(&mut self) -> R {
        let mut e = self.equation()?;
        if self.conversion() {
            self.i += 1;
            let Some(first) = self.peek() else { return Err(Trouble::Unfinished) };
            if let T::Id(s) = first && ["hex", "bin", "oct"].contains(&&**s) {
                let to = sym(&**s);
                self.i += 1;
                return Ok(Conv(e.into(), to.into()));
            }
            let u = self.unit_expression()?;
            e = Conv(e.into(), u.into());
        }
        Ok(e)
    }
    /// The target of a conversion: only units.
    fn unit_expression(&mut self) -> R {
        let mut e: Option<Ex> = None;
        let mut divide = false;
        loop {
            let f = match self.peek() {
                Some(T::Id(n)) if units::known(n) => {
                    let u = Unit(n.as_str().into());
                    self.i += 1;
                    self.exponent(u)?
                }
                Some(T::Id(n)) => return Err(Trouble::Wrong(format!("{n} is not a unit"))),
                None => return Err(Trouble::Unfinished),
                _ => return Err(Trouble::Wrong("A unit is expected here".into())),
            };
            e = Some(match e { None => f, Some(a) if divide => Div(a.into(), f.into()), Some(a) => Mul(a.into(), f.into()) });
            divide = self.is('/');
            if !(self.eat('/') || self.eat('*') || matches!(self.peek(), Some(T::Id(_)))) {
                return Ok(e.unwrap());
            }
        }
    }
    fn equation(&mut self) -> R {
        let a = self.sum()?;
        if self.eat('=') { Ok(Eq(a.into(), self.sum()?.into())) } else { Ok(a) }
    }
    fn sum(&mut self) -> R {
        let mut a = self.product()?;
        loop {
            if self.eat('+') {
                a = Add(a.into(), self.product()?.into());
            } else if self.eat('-') {
                a = Sub(a.into(), self.product()?.into());
            } else {
                return Ok(a);
            }
        }
    }
    fn product(&mut self) -> R {
        let mut a = self.unary()?;
        loop {
            if self.eat('*') {
                a = Mul(a.into(), self.unary()?.into());
            } else if self.eat('/') {
                let from = self.i;
                let b = self.unary()?;
                // A quantity such as 2 m reads as one thing; a bracket ends the doubt.
                if let Mul(x, y) = &b && !self.op(from, '(') && !matches!((&**x, &**y), (_, Unit(_))) {
                    self.doubtful |= !self.maxima;
                }
                a = Div(a.into(), b.into());
            } else {
                return Ok(a);
            }
        }
    }
    fn unary(&mut self) -> R {
        if self.eat('-') { return Ok(Neg(self.unary()?.into())) }
        if self.eat('+') { return self.unary() }
        self.chain(true)
    }
    /// Factors side by side, which bind more tightly than a fraction bar.
    fn chain(&mut self, functions: bool) -> R {
        let mut a = self.power()?;
        while !self.maxima && !self.conversion() {
            match self.peek() {
                Some(T::Id(n)) if functions || !self.is_function(n) => {}
                Some(T::Op('(' | '[')) => {}
                // k_B 300 K, but not 2 3
                Some(T::Num(_)) if !matches!(self.t[self.i - 1].t, T::Num(_)) && self.t[self.i].space => {}
                _ => break,
            }
            a = Mul(a.into(), self.power()?.into());
        }
        Ok(a)
    }
    fn power(&mut self) -> R {
        let base = self.primary()?;
        self.exponent(base)
    }
    fn exponent(&mut self, mut base: Ex) -> R {
        loop {
            if self.eat('!') {
                base = Fact(base.into());
            } else if !self.maxima && self.eat('%') {
                base = Pct(base.into());
            } else {
                break;
            }
        }
        if self.eat('^') { Ok(Pow(base.into(), self.raised()?.into())) } else { Ok(base) }
    }
    fn raised(&mut self) -> R {
        if self.eat('-') { return Ok(Neg(self.raised()?.into())) }
        self.power()
    }
    /// Units right after a number: `5 m/s^2` is one quantity.
    fn units_after(&mut self, mut e: Ex) -> R {
        let mut divide = false;
        loop {
            let Some(n) = self.id(self.i).filter(|n| units::known(n) && !self.bound.iter().any(|b| b == n)).map(str::to_string) else { return Ok(e) };
            if self.conversion() { return Ok(e) }
            if self.names.variable(&n) {
                self.hidden.push(n);
                return Ok(e);
            }
            self.i += 1;
            let mut u = Unit(n.as_str().into());
            if self.is('^') { u = self.exponent(u)? }
            e = if divide { Div(e.into(), u.into()) } else { Mul(e.into(), u.into()) };
            // An operator without spaces and a unit behind it continue the quantity.
            let tight = |at: usize| self.t.get(at).is_some_and(|t| !t.space);
            divide = self.is('/');
            if (divide || self.is('*')) && tight(self.i) && tight(self.i + 1) && self.id(self.i + 1).is_some_and(|n| units::known(n) && !self.names.variable(n) && !self.bound.iter().any(|b| b == n)) {
                self.i += 1;
            } else {
                divide = false;
            }
        }
    }
    /// Names that the function at the cursor uses for itself: `x` in `diff(m x, x)`.
    fn own_names(&self, function: &str) -> Vec<String> {
        let (mut depth, mut arg, mut i, mut found) = (0, 0, self.i, vec![]);
        while let Some(t) = self.t.get(i) {
            match &t.t {
                T::Op('(' | '[') => depth += 1,
                T::Op(')' | ']') => { depth -= 1; if depth == 0 { break } }
                T::Op(',') if depth == 1 => arg += 1,
                T::Id(n) if arg == 1 || (arg == 2 && third_is_a_name(function)) => found.push(n.clone()),
                _ => {}
            }
            i += 1;
        }
        found
    }
    fn primary(&mut self) -> R {
        let Some(t) = self.t.get(self.i) else { return Err(Trouble::Unfinished) };
        let t = t.t.clone();
        self.i += 1;
        match t {
            T::Num(n) => {
                let e = num(n);
                if self.maxima { Ok(e) } else { self.units_after(e) }
            }
            T::Op('(') => {
                let e = self.equation()?;
                self.close(')')?;
                Ok(e)
            }
            T::Op('[') => {
                self.list()
            }
            T::Id(n) if self.maxima => {
                if self.eat('(') {
                    let a = self.arguments(')')?;
                    return Ok(from_maxima(&n, a));
                }
                Ok(match &*n {
                    "%pi" => sym("π"),
                    "%e" => sym("e"),
                    "%i" => sym("i"),
                    "inf" | "infinity" => sym("∞"),
                    "minf" => Neg(sym("∞").into()),
                    "if" | "then" | "else" | "lambda" | "do" => return Err(Trouble::Unfinished),
                    _ => match (n.strip_prefix("v_"), n.strip_prefix("u_")) {
                        (Some(v), _) => sym(decode(v)),
                        (_, Some(u)) => Unit(u.into()),
                        _ => sym(n.replace("%c", "C_").replace(['%', '?'], "").trim_end_matches('_')),
                    },
                })
            }
            T::Id(n) => {
                if self.is_function(&n) || (self.is('(') && self.names.external(&n) && !self.names.variable(&n) && !self.bound.contains(&n)) { return self.function(&n) }
                if self.is('(') && !self.names.variable(&n) && !self.bound.iter().any(|b| *b == n) && n.chars().count() > 1 && !["pi", "ans"].contains(&&*n) {
                    return Err(Trouble::Wrong(format!("Unknown function {n}")));
                }
                Ok(sym(match &*n { "pi" | "Pi" => "π", "inf" | "infinity" => "∞", _ => &n }))
            }
            T::Op(c) => Err(Trouble::Wrong(format!("Unexpected “{c}”"))),
            T::Arrow => Err(Trouble::Wrong("A value is missing before the conversion".into())),
        }
    }
    /// `[a, b]` is a list, `[a, b; c, d]` a matrix.
    fn list(&mut self) -> R {
        let (mut rows, mut row) = (vec![], vec![]);
        if self.eat(']') { return Ok(List(row)) }
        loop {
            row.push(self.equation()?);
            if self.eat(',') { continue }
            if self.eat(';') {
                rows.push(std::mem::take(&mut row));
                // [1, 2;] is a matrix of one row
                if self.is(']') { break }
                continue;
            }
            break;
        }
        self.close(']')?;
        if rows.is_empty() { return Ok(List(row)) }
        if !row.is_empty() { rows.push(row) }
        if rows.iter().any(|r| r.len() != rows[0].len()) { return Err(Trouble::Wrong("The rows of this matrix differ in length".into())) }
        Ok(call("matrix", rows.into_iter().map(List).collect()))
    }
    fn arguments(&mut self, end: char) -> Result<Vec<Ex>, Trouble> {
        let mut a = vec![];
        if self.eat(end) { return Ok(a) }
        loop {
            a.push(self.equation()?);
            if !self.eat(',') { break }
        }
        self.close(end)?;
        Ok(a)
    }
    fn function(&mut self, n: &str) -> R {
        let own = self.names.function(n);
        let name = if own { n } else { canonical(n) }.to_string();
        // sin^2 x
        let raised = if self.is('^') { self.i += 1; Some(self.raised()?) } else { None };
        if raised.as_ref().is_some_and(|r| matches!(r, Neg(_))) {
            return Err(Trouble::Wrong(format!("Write a{name}(x) or 1/{name}(x)")));
        }
        let args = if self.is('(') {
            let before = self.bound.len();
            if binds(&name) { let new = self.own_names(&name); self.bound.extend(new) }
            self.i += 1;
            let a = self.arguments(')');
            self.bound.truncate(before);
            a?
        } else if self.i == self.t.len() {
            return Err(Trouble::Unfinished);
        } else {
            if name == "sqrt" { vec![self.power()?] } else { vec![self.chain(false)?] }
        };
        let mut args = args;
        let (least, form) = match &*name {
            "integrate" => (2, "integrate(f, x)"),
            "diff" => (2, "diff(f, x)"),
            "limit" => (3, "limit(f, x, a)"),
            "sum" => (4, "sum(f, k, from, to)"),
            "product" => (4, "product(f, k, from, to)"),
            "taylor" => (4, "taylor(f, x, a, n)"),
            _ => (0, ""),
        };
        if !own && args.len() < least {
            // integrate(sin(x)): only one name can be meant
            let free = args[0].free();
            match free.iter().next() {
                Some(x) if least == 2 && free.len() == 1 => { let x = sym(&**x); args.push(x) }
                _ if self.unclosed && self.i == self.t.len() => return Err(Trouble::Unfinished),
                _ => return Err(Trouble::Wrong(format!("Write {form}"))),
            }
        }
        let e = Call(name.as_str().into(), args);
        Ok(match raised { Some(r) => Pow(e.into(), r.into()), None => e })
    }
}

fn from_maxima(n: &str, a: Vec<Ex>) -> Ex {
    let name = match n {
        "log" => "ln",
        "ceiling" => "ceil",
        "signum" => "sign",
        "binomial" => "nCr",
        "gamma_incomplete" => "Γ",
        n => n.strip_prefix("v_").unwrap_or(n),
    };
    call(name, a)
}

/// Names travel as v_…, letters outside ASCII as their numbers.
fn encode(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c.to_string() } else { format!("__{:x}__", c as u32) }).collect()
}
pub fn decode(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("__") {
        let tail = &rest[i + 2..];
        let Some((c, j)) = tail.find("__").and_then(|j| Some((char::from_u32(u32::from_str_radix(&tail[..j], 16).ok()?)?, j))) else { break };
        out += &rest[..i];
        out.push(c);
        rest = &tail[j + 2..];
    }
    out + rest
}
/// 4.7 as 47/10, so that Maxima works exactly.
pub fn rational(s: &str) -> String {
    let (m, e) = s.split_once('e').unwrap_or((s, "0"));
    let (a, b) = m.split_once('.').unwrap_or((m, ""));
    let e = e.parse::<i64>().unwrap_or(0) - b.len() as i64;
    let digits = format!("{a}{b}");
    let digits = digits.trim_start_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    match e { 0 => digits.into(), e if e > 0 => format!("({digits}*10^{e})"), e => format!("({digits}/10^{})", -e) }
}
fn dimension(d: &units::Dim) -> String {
    d.iter().zip(units::BASE).filter(|(p, _)| **p != 0).map(|(p, n)| format!("*u_{n}^({p}/12)")).collect()
}

impl Ex {
    /// Direct parts.
    pub fn parts(&self) -> Vec<&Ex> {
        match self {
            Num(_) | Sym(_) | Unit(_) | Val(..) => vec![],
            Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Pow(a, b) | Eq(a, b) | Conv(a, b) => vec![a, b],
            Neg(a) | Fact(a) | Pct(a) => vec![a],
            Call(_, l) | List(l) => l.iter().collect(),
        }
    }
    pub fn map(&self, f: &mut dyn FnMut(&Ex) -> Ex) -> Ex {
        let mut g = |e: &Rc<Ex>| Rc::new(f(e));
        match self {
            Num(_) | Sym(_) | Unit(_) | Val(..) => self.clone(),
            Add(a, b) => Add(g(a), g(b)),
            Sub(a, b) => Sub(g(a), g(b)),
            Mul(a, b) => Mul(g(a), g(b)),
            Div(a, b) => Div(g(a), g(b)),
            Pow(a, b) => Pow(g(a), g(b)),
            Eq(a, b) => Eq(g(a), g(b)),
            Conv(a, b) => Conv(g(a), b.clone()),
            Neg(a) => Neg(g(a)),
            Fact(a) => Fact(g(a)),
            Pct(a) => Pct(g(a)),
            Call(n, l) => Call(n.clone(), l.iter().map(f).collect()),
            List(l) => List(l.iter().map(f).collect()),
        }
    }
    pub fn each<'a>(&'a self, f: &mut dyn FnMut(&'a Ex)) {
        f(self);
        self.parts().into_iter().for_each(|p| p.each(f));
    }
    pub fn any(&self, f: &dyn Fn(&Ex) -> bool) -> bool {
        f(self) || self.parts().iter().any(|p| p.any(f))
    }
    /// Number of parts, counted up to a limit; values count with what stands behind them.
    pub fn size(&self, limit: usize) -> usize {
        let mut n = 1;
        if let Val(_, e) = self { n += e.size(limit) }
        for p in self.parts() {
            if n > limit { break }
            n += p.size(limit - n.min(limit));
        }
        n
    }
    /// Names without a value, in order. Those that a function uses for itself do not count.
    pub fn free(&self) -> HashSet<Rc<str>> {
        let mut out = HashSet::new();
        self.collect(&mut out);
        out
    }
    fn collect(&self, out: &mut HashSet<Rc<str>>) {
        match self {
            Sym(s) if !["π", "e", "i", "∞"].contains(&&**s) => drop(out.insert(s.clone())),
            // The target of a conversion is no name: hex
            Conv(a, _) => a.collect(out),
            _ => self.parts().iter().for_each(|p| p.collect(out)),
        }
    }

    pub fn maxima(&self) -> String {
        let bin = |a: &Ex, o: &str, b: &Ex| format!("({}{o}{})", a.maxima(), b.maxima());
        match self {
            Num(s) => rational(s),
            Sym(s) => match &**s {
                "π" => "%pi".into(),
                "e" => "%e".into(),
                "i" => "%i".into(),
                "∞" => "inf".into(),
                s => format!("v_{}", encode(s)),
            },
            Unit(u) => {
                let (f, d) = units::exact(u).unwrap_or(("1".into(), units::NONE));
                format!("({f}{})", dimension(&d))
            }
            Val(q, e) if e.size(300) > 300 => {
                let (neg, d, x) = crate::num::decimal(&q.v, 60);
                format!("({}{}{})", if neg { "-" } else { "" }, rational(&format!("{d}e{}", x - d.len() as i32 + 1)), dimension(&q.dim))
            }
            Val(_, e) => e.maxima(),
            Add(a, b) if b.percent() => format!("({}*(1+{}))", a.maxima(), b.maxima()),
            Sub(a, b) if b.percent() => format!("({}*(1-{}))", a.maxima(), b.maxima()),
            Add(a, b) => bin(a, "+", b),
            Sub(a, b) => bin(a, "-", b),
            Mul(a, b) if a.is_matrix() && b.is_matrix() => bin(a, " . ", b),
            Pow(a, b) if a.is_matrix() => bin(a, "^^", b),
            Mul(a, b) => match &**b {
                Unit(u) if units::offset(u).is_some() => {
                    let (f, d) = units::exact(u).unwrap();
                    format!("(({}+{})*{f}{})", a.maxima(), rational(units::offset(u).unwrap()), dimension(&d))
                }
                _ => bin(a, "*", b),
            },
            Div(a, b) => bin(a, "/", b),
            Pow(a, b) => bin(a, "^", b),
            Eq(a, b) => bin(a, "=", b),
            Conv(a, _) => a.maxima(),
            Neg(a) => format!("(-{})", a.maxima()),
            Fact(a) => format!("({}!)", a.maxima()),
            Pct(a) => format!("({}/100)", a.maxima()),
            List(l) => format!("[{}]", l.iter().map(Ex::maxima).collect::<Vec<_>>().join(",")),
            Call(n, l) => {
                let a: Vec<String> = l.iter().map(Ex::maxima).collect();
                let all = a.join(",");
                match (&**n, a.len()) {
                    ("ln", 1) => format!("log({all})"),
                    ("log", 1) => format!("(log({all})/log(10))"),
                    ("log", 2) => format!("(log({})/log({}))", a[1], a[0]),
                    ("log2", 1) => format!("(log({all})/log(2))"),
                    ("cbrt", 1) => format!("({all}^(1/3))"),
                    ("root", 2) => format!("({}^(1/{}))", a[1], a[0]),
                    ("ceil", 1) => format!("ceiling({all})"),
                    ("sign", 1) => format!("signum({all})"),
                    ("nCr", 2) => format!("binomial({all})"),
                    ("nPr", 2) => format!("({}!/({}-{})!)", a[0], a[0], a[1]),
                    ("integrate", 4) => format!("cc_int({all})"),
                    ("integrate", 2) => format!("cc_tidy(integrate({all}))"),
                    ("solve", _) => format!("cc_solve({all})"),
                    ("nsolve", 4) => format!("cc_nsolve({all})"),
                    ("sum", 4) => format!("ev(sum({all}),simpsum)"),
                    ("simplify", 1) => format!("cc_simp({all})"),
                    ("subst", 3) => format!("subst({},{},{})", a[2], a[1], a[0]),
                    ("limit", 4) => format!("limit({},{},{},{})", a[0], a[1], a[2], if l[3] == sym("left") { "minus" } else { "plus" }),
                    ("dsolve", 3) => format!("ode2({},{},{})", all_nouns(&l[0]), a[1], a[2]),
                    _ => format!("{n}({all})"),
                }
            }
        }
    }

    /// In `200 - 10%` the percentage is a part of the 200.
    pub fn percent(&self) -> bool {
        match self {
            Pct(_) => true,
            Neg(a) => a.percent(),
            _ => false,
        }
    }
    /// `5 km/h` as 5 and km/h.
    pub fn literal(&self) -> Option<(Ex, Ex)> {
        fn unit(e: &Ex) -> bool {
            match e { Unit(_) => true, Pow(a, _) => unit(a), Mul(a, b) | Div(a, b) => unit(a) && unit(b), _ => false }
        }
        match self {
            Mul(a, b) if unit(b) => Some(match a.literal() { Some((n, u)) => (n, Mul(u.into(), b.clone())), None if matches!(**a, Num(_)) => ((**a).clone(), (**b).clone()), None => return None }),
            Div(a, b) if unit(b) => a.literal().map(|(n, u)| (n, Div(u.into(), b.clone()))),
            _ => None,
        }
    }
    pub fn is_matrix(&self) -> bool {
        match self {
            Call(n, a) => match &**n {
                "matrix" | "invert" | "invert_by_lu" | "ident" | "zeromatrix" | "diagmatrix" | "genmatrix" | "hilbert_matrix" | "jacobian" | "hessian" | "wronskian" => true,
                "transpose" | "adjoint" | "echelon" | "triangularize" | "simplify" | "expand" | "ratsimp" | "ctranspose" | "matrixexp" | "mat_function" => a.first().is_some_and(Ex::is_matrix),
                _ => false,
            },
            Add(a, b) | Sub(a, b) | Mul(a, b) => a.is_matrix() || b.is_matrix(),
            Div(a, _) | Pow(a, _) | Neg(a) => a.is_matrix(),
            Val(_, a) => a.is_matrix(),
            _ => false,
        }
    }
    fn level(&self) -> u8 {
        match self {
            Eq(..) | Conv(..) => 0,
            Add(..) | Sub(..) | Neg(_) => 1,
            Mul(..) | Div(..) => 2,
            Pow(..) => 3,
            Num(s) if s.contains('e') => 2,
            Fact(_) | Pct(_) => 4,
            _ => 5,
        }
    }
    /// Plain text that can be typed in again.
    pub fn text(&self) -> String {
        let p = |e: &Ex, level: u8| if e.level() < level { format!("({})", e.text()) } else { e.text() };
        match self {
            Num(s) | Sym(s) | Unit(s) => s.to_string(),
            Val(_, e) => e.text(),
            Add(a, b) => format!("{} + {}", p(a, 1), p(b, 1)),
            Sub(a, b) => format!("{} - {}", p(a, 1), p(b, 2)),
            Mul(a, b) if matches!(**b, Unit(_)) => format!("{} {}", p(a, 2), b.text()),
            Mul(m, x) if matches!((&**m, &**x), (Num(_), Pow(t, _)) if **t == num("10")) => {
                let Pow(_, x) = &**x else { unreachable!() };
                format!("{}e{}", m.text(), x.text())
            }
            Mul(a, b) => format!("{}*{}", p(a, 2), p(b, 2)),
            Div(a, b) => format!("{}/{}", p(a, 2), p(b, 3)),
            Pow(a, b) => format!("{}^{}", p(a, 4), if let Neg(n) = &**b { format!("-{}", p(n, 4)) } else { p(b, 4) }),
            Neg(a) => format!("-{}", p(a, 2)),
            Fact(a) => format!("{}!", p(a, 5)),
            Pct(a) => format!("{}%", p(a, 5)),
            Eq(a, b) => format!("{} = {}", a.text(), b.text()),
            Conv(a, b) => format!("{} -> {}", a.text(), b.text()),
            // How a value and its unit travel to the screen.
            Call(n, l) if &**n == "quantity" => format!("{} {}", l[0].text(), l[1].text()),
            Call(n, l) if &**n == "matrix" => {
                let row = |r: &Ex| r.parts().iter().map(|e| e.text()).collect::<Vec<_>>().join(", ");
                format!("[{}{}]", l.iter().map(row).collect::<Vec<_>>().join("; "), if l.len() == 1 { ";" } else { "" })
            }
            Call(n, l) => format!("{n}({})", l.iter().map(Ex::text).collect::<Vec<_>>().join(", ")),
            List(l) => format!("[{}]", l.iter().map(Ex::text).collect::<Vec<_>>().join(", ")),
        }
    }
    pub fn latex(&self) -> String {
        let p = |e: &Ex, level: u8| if e.level() < level { format!("\\left({}\\right)", e.latex()) } else { e.latex() };
        match self {
            Num(s) => s.to_string(),
            Sym(s) => match &**s { "π" => "\\pi ".into(), "∞" => "\\infty ".into(), s => name_latex(s) },
            Unit(s) => format!("\\,\\mathrm{{{}}}", s.replace('µ', "\\mu ").replace('Ω', "\\Omega ").replace('°', "^\\circ ")),
            Val(_, e) => e.latex(),
            Add(a, b) => format!("{}+{}", p(a, 1), p(b, 1)),
            Sub(a, b) => format!("{}-{}", p(a, 1), p(b, 2)),
            Mul(a, b) => format!("{}{}{}", p(a, 2), if starts_with_digit(b) { " \\cdot " } else { " " }, p(b, 2)),
            Div(a, b) => format!("\\frac{{{}}}{{{}}}", a.latex(), b.latex()),
            Pow(a, b) => format!("{{{}}}^{{{}}}", p(a, 4), b.latex()),
            Neg(a) => format!("-{}", p(a, 2)),
            Fact(a) => format!("{}!", p(a, 5)),
            Pct(a) => format!("{}\\%", p(a, 5)),
            Eq(a, b) => format!("{}={}", a.latex(), b.latex()),
            Conv(a, _) => a.latex(),
            List(l) => l.iter().map(Ex::latex).collect::<Vec<_>>().join(",\\quad "),
            Call(n, l) => {
                let a: Vec<String> = l.iter().map(Ex::latex).collect();
                match (&**n, a.len()) {
                    ("sqrt", 1) => format!("\\sqrt{{{}}}", a[0]),
                    ("abs", 1) => format!("\\left|{}\\right|", a[0]),
                    ("exp", 1) => format!("e^{{{}}}", a[0]),
                    ("quantity", 2) => format!("{}{}", a[0], a[1]),
                    ("matrix", _) => format!("\\begin{{pmatrix}}{}\\end{{pmatrix}}", l.iter().map(|r| r.parts().iter().map(|e| e.latex()).collect::<Vec<_>>().join(" & ")).collect::<Vec<_>>().join(" \\\\ ")),
                    ("integrate", 2) => format!("\\int {}\\,d{}", p(&l[0], 2), a[1]),
                    ("integrate", 4) => format!("\\int_{{{}}}^{{{}}} {}\\,d{}", a[2], a[3], p(&l[0], 2), a[1]),
                    ("diff", 2) => format!("\\frac{{d}}{{d{}}}{}", a[1], p(&l[0], 2)),
                    ("diff", 3) => format!("\\frac{{d^{{{0}}}}}{{d{1}^{{{0}}}}}{2}", a[2], a[1], p(&l[0], 2)),
                    ("sum" | "product", 4) => format!("\\{}_{{{}={}}}^{{{}}} {}", if &**n == "sum" { "sum" } else { "prod" }, a[1], a[2], a[3], p(&l[0], 2)),
                    ("limit", 3..) => format!("\\lim_{{{}\\to {}}} {}", a[1], a[2], p(&l[0], 2)),
                    (n, _) => format!("\\operatorname{{{n}}}\\left({}\\right)", a.join(",")),
                }
            }
        }
    }
}
pub fn starts_with_digit(e: &Ex) -> bool {
    match e {
        Num(_) | Val(..) => true,
        Mul(a, _) | Pow(a, _) | Fact(a) | Pct(a) => starts_with_digit(a),
        Div(..) => false,
        _ => false,
    }
}
fn name_latex(s: &str) -> String {
    let (a, b) = s.split_once('_').unwrap_or((s, ""));
    let a = if a.chars().count() > 1 { format!("\\mathit{{{a}}}") } else { a.to_string() };
    if b.is_empty() { a } else { format!("{a}_{{{b}}}") }
}
/// Derivatives in a differential equation must not be worked out.
fn all_nouns(e: &Ex) -> String {
    e.maxima().replace("diff(", "'diff(")
}
