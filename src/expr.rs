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
    "gamma", "erf", "trunc", "frac",
];
/// Functions that only Maxima answers.
pub const SYMBOLIC: &[&str] = &[
    "diff", "integrate", "solve", "nsolve", "limit", "sum", "product", "taylor", "factor", "expand", "simplify", "partfrac", "laplace",
    "ilt", "subst", "dsolve", "matrix", "determinant", "invert", "index", "range", "exact", "decimal", "std_p", "var_p", "plot",
];
/// Functions of Maxima whose second argument is a name.
const WITH_NAME: &[&str] = &[
    "residue", "coeff", "ratcoef", "ratcoeff", "bothcoef", "hipow", "lopow", "powerseries", "tlimit", "antid", "antidiff", "risch", "nusum", "unsum", "desolve", "realpart_of",
    "quotient", "remainder", "divide", "resultant", "bezout", "poly_discriminant", "bf_find_root", "newton", "romberg", "quad_qag", "quad_qags", "quad_qagi", "quad_qawc", "quad_qawf",
    "quad_qawo", "quad_qaws", "fourier", "foursimp", "fourint", "changevar", "specint", "pade", "jacobian", "hessian", "wronskian", "grobner_basis", "eliminate", "linsolve", "algsys", "trigrat_of", "makelist",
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
        // Names of Maple and Maxima for the same things
        "subs" | "eval" | "at" => "subst",
        "fsolve" | "find_root" => "nsolve",
        "ode2" => "dsolve",
        "series" => "taylor",
        "seq" => "makelist",
        "evalf" | "float" => "decimal",
        "truncate" => "trunc",
        "infinity" => "inf",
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
    WITH_NAME.contains(&function) || SYMBOLIC.contains(&function) && !["factor", "expand", "simplify", "matrix", "determinant", "invert", "index", "range", "exact", "decimal", "std_p", "var_p"].contains(&function)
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
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    while i < c.len() {
        let ch = c[i];
        let start = i;
        let t = if ch.is_whitespace() {
            i += 1;
            space = true;
            continue;
        } else if ch.is_ascii_digit() || (ch == '.' && digit(i + 1) && (i == 0 || c[i - 1] != '.')) {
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
                    } else if !point && (c.get(i) == Some(&'.') && c.get(i + 1) != Some(&'.') || (c.get(i) == Some(&',') && depth == 0 && !maxima && digit(i + 1))) {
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
                while c.get(i).is_some_and(|d| d.is_alphanumeric() && !"²³¹⁰⁴⁵⁶⁷⁸⁹".contains(*d) || (*d == '_' && !(!maxima && big_sign(&c[start..i]))) || matches!(*d, '∞' | '☉') && c[i - 1] == '_' || (maxima && *d == '%')) { i += 1 }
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
                '.' if next == Some('.') => {
                    i += 1;
                    if c.get(i) == Some(&'.') { i += 1 }
                    T::Op('…')
                }
                '…' => T::Op('…'),
                // Maple and Maxima give a name its value with := or :
                ':' if !maxima => { i += usize::from(next == Some('=')); T::Op('=') }
                '≔' => T::Op('='),
                // x$2 is Maple's, 100 $ is money
                '$' if !maxima && next.is_none_or(|n| !n.is_ascii_digit()) && matches!(out.last().map(|t| &t.t), Some(T::Num(_) | T::Arrow)) => T::Id("USD".into()),
                '|' | '$' | '\'' | '′' if !maxima => T::Op(if ch == '′' { '\'' } else { ch }),
                '%' if !maxima && constant_of_maxima(&c[i..]) && (space || out.last().is_none_or(|t| matches!(t.t, T::Op(o) if !matches!(o, ')' | ']' | '!' | '%')) || t.t == T::Arrow)) => {
                    let n = c[i..].iter().take_while(|c| c.is_alphabetic()).count();
                    i += n;
                    T::Id(match c[start + 1] { 'p' if n == 2 => "π".into(), 'p' => "φ_g".into(), 'g' => "γ_E".into(), c => c.to_string() })
                }
                '→' => T::Arrow,
                c if crate::money::sign(c).is_some() => T::Id(crate::money::sign(c).unwrap().into()),
                '*' if next == Some('*') => { i += 1; T::Op('^') }
                '=' if next == Some('=') => { i += 1; T::Op('=') }
                '×' | '·' | '⋅' | '*' => T::Op('*'),
                '÷' | '/' => T::Op('/'),
                '−' | '–' | '-' => T::Op('-'),
                ';' if maxima => T::Op(','),
                ';' | ',' => T::Op(ch),
                '□' => return Err(Trouble::Unfinished),
                '(' | '[' | '{' => { depth += 1; T::Op(if ch == '{' { '[' } else { ch }) }
                ')' | ']' | '}' => { depth -= 1; T::Op(if ch == '}' { ']' } else { ch }) }
                '+' | '^' | '!' | '%' | '=' => T::Op(ch),
                '\'' if maxima => continue,
                _ => return Err(Trouble::Wrong(format!("Unexpected “{ch}”"))),
            }
        };
        out.push(Token { t, space });
        space = false;
    }
    // Lines of Maple and Maxima end with a sign.
    while !maxima && out.len() > 1 && matches!(out.last().unwrap().t, T::Op(';' | '$')) { out.pop(); }
    Ok(out)
}
/// `int_0^1`: the name ends before the limit.
fn big_sign(c: &[char]) -> bool {
    ["int", "sum", "prod", "product", "lim", "integrate", "limit"].iter().any(|n| n.chars().eq(c.iter().copied()))
}
fn constant_of_maxima(c: &[char]) -> bool {
    let w: String = c.iter().take_while(|c| c.is_alphanumeric() || **c == '_').collect();
    ["pi", "e", "i", "phi", "gamma"].contains(&&*w)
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
    /// Open | signs: the next one closes.
    bars: usize,
    /// The function that `dsolve(…, y(x))` looks for, and its variable.
    unknown: Option<(String, String)>,
}
type R = Result<Ex, Trouble>;

struct Nothing;
impl Names for Nothing {
    fn function(&self, _: &str) -> bool { false }
    fn variable(&self, _: &str) -> bool { false }
}

/// One line of the sheet.
pub fn parse(s: &str, names: &dyn Names) -> Result<Parsed, Trouble> {
    let mut p = Parser { t: lex(s, false)?, i: 0, names, maxima: false, bound: vec![], doubtful: false, unclosed: false, hidden: vec![], bars: 0, unknown: None };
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
    let mut p = Parser { t: lex(s, true).ok()?, i: 0, names: &Nothing, maxima: true, bound: vec![], doubtful: false, unclosed: false, hidden: vec![], bars: 0, unknown: None };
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
                    if self.op(i, ',') || self.op(i, ';') { i += 1 } else { break }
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
            // The form of an answer: 1/3 -> exact, x^2 - 1 -> factor
            if let T::Id(s) = first && ["exact", "decimal", "factor", "expand", "simplify"].contains(&&**s) {
                let name = s.clone();
                self.i += 1;
                return Ok(call(&name, vec![e]));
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
        let a = self.ranged()?;
        if self.eat('=') { Ok(Eq(a.into(), self.ranged()?.into())) } else { Ok(a) }
    }
    /// `0..1`
    fn ranged(&mut self) -> R {
        let a = self.sum()?;
        if self.eat('…') { Ok(call("range", vec![a, self.sum()?])) } else { Ok(a) }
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
            } else if self.infix_mod() {
                self.i += 1;
                a = call("mod", vec![a, self.unary()?]);
            } else {
                return Ok(a);
            }
        }
    }
    fn infix_mod(&self) -> bool {
        !self.maxima && self.id(self.i) == Some("mod") && !self.names.variable("mod")
    }
    fn unary(&mut self) -> R {
        if self.eat('-') { return Ok(Neg(self.unary()?.into())) }
        if self.eat('+') { return self.unary() }
        self.chain(true)
    }
    /// Factors side by side, which bind more tightly than a fraction bar.
    fn chain(&mut self, functions: bool) -> R {
        let mut a = self.power()?;
        while !self.maxima && !self.conversion() && !self.infix_mod() {
            match self.peek() {
                Some(T::Id(n)) if functions || !self.is_function(n) => {}
                Some(T::Op('(' | '[')) => {}
                Some(T::Op('|')) if self.bars == 0 => {}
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
        let (mut depth, mut arg, mut i, mut found, mut value) = (0, 0, self.i, vec![], false);
        while let Some(t) = self.t.get(i) {
            match &t.t {
                T::Op('(' | '[') => depth += 1,
                T::Op(')' | ']') => { depth -= 1; if depth == 0 { break } }
                T::Op(',' | ';') if depth == 1 => { arg += 1; value = false }
                // Behind x = and x -> stand values.
                T::Op('=' | '…' | '$') | T::Arrow => value = true,
                T::Id(_) if value => {}
                T::Id(n) if function == "subst" && arg == 0 && self.op(i + 1, '=') => found.push(n.clone()),
                T::Id(n) if (function == "diff" && arg > 1) || arg == 1 || (arg == 2 && third_is_a_name(function)) => found.push(n.clone()),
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
                if self.maxima {
                    let e = self.equation()?;
                    self.close(')')?;
                    return Ok(e);
                }
                let bars = std::mem::take(&mut self.bars);
                let e = self.list(')');
                self.bars = bars;
                e
            }
            T::Op('[') => {
                let bars = std::mem::take(&mut self.bars);
                let e = self.list(']');
                self.bars = bars;
                e
            }
            T::Op('|') => {
                self.bars += 1;
                let e = self.equation();
                self.bars -= 1;
                let e = e?;
                // Never closed by itself: -5 | 3 is a bitwise or elsewhere, not a product.
                if !self.eat('|') { return Err(if self.i == self.t.len() { Trouble::Unfinished } else { Trouble::Wrong("“|” is missing".into()) }) }
                Ok(call("abs", vec![e]))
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
                if let Some((y, x)) = self.unknown.clone() && y == n {
                    let mut times = 0;
                    while self.eat('\'') { times += 1 }
                    if self.is('(') && self.id(self.i + 1) == Some(&x) && self.op(self.i + 2, ')') { self.i += 3 }
                    return Ok(match times { 0 => sym(y), 1 => call("diff", vec![sym(y), sym(x)]), n => call("diff", vec![sym(y), sym(x), num(n.to_string())]) });
                }
                if self.is('\'') { return Err(Trouble::Wrong(format!("{n}' works in dsolve({n}' = …, {n}(x)); else write diff"))) }
                if let Some(e) = self.derivative(&n)? { return Ok(e) }
                if self.is('[') && !self.t[self.i].space && self.names.variable(&n) {
                    self.i += 1;
                    let mut a = vec![sym(n)];
                    a.extend(self.arguments(']')?);
                    return Ok(call("index", a));
                }
                if self.is_function(&n) || (self.is('(') && self.names.external(canonical(&n)) && !self.names.variable(&n) && !self.bound.contains(&n)) { return self.function(&n) }
                if self.is('(') && !self.names.variable(&n) && !self.bound.iter().any(|b| *b == n) && n.chars().count() > 1 && !["pi", "ans"].contains(&&*n) {
                    return Err(Trouble::Wrong(format!("Unknown function {n}")));
                }
                Ok(sym(match &*n { "pi" | "Pi" => "π", "inf" | "infinity" => "∞", _ => &n }))
            }
            T::Op(c) => Err(Trouble::Wrong(format!("Unexpected “{c}”"))),
            T::Arrow => Err(Trouble::Wrong("A value is missing before the conversion".into())),
        }
    }
    /// `(a, b)` is a list, `(a, b; c, d)` a matrix, `(1..5)` counts; square brackets do the same.
    fn list(&mut self, end: char) -> R {
        let (mut rows, mut row) = (vec![], vec![]);
        if end == ']' && self.eat(']') { return Ok(List(row)) }
        let mut commas = end == ']';
        loop {
            row.push(self.equation()?);
            if self.eat(',') { commas = true; continue }
            if self.eat(';') {
                rows.push(std::mem::take(&mut row));
                // [1, 2;] is a matrix of one row
                if self.is(end) { break }
                continue;
            }
            break;
        }
        self.close(end)?;
        if rows.is_empty() {
            if let [Call(n, r)] = &row[..] && &**n == "range" && let [Num(a), Num(b)] = &r[..] && let (Ok(a), Ok(b)) = (a.parse::<i64>(), b.parse::<i64>()) {
                if b - a > 10_000 { return Err(Trouble::Wrong("This list is too long".into())) }
                return Ok(List((a..=b).map(|n| num(n.to_string())).collect()));
            }
            return Ok(if commas { List(row) } else { row.pop().unwrap() });
        }
        if !row.is_empty() { rows.push(row) }
        if rows.iter().any(|r| r.len() != rows[0].len()) { return Err(Trouble::Wrong("The rows of this matrix differ in length".into())) }
        Ok(call("matrix", rows.into_iter().map(List).collect()))
    }
    fn arguments(&mut self, end: char) -> Result<Vec<Ex>, Trouble> {
        let mut a = vec![];
        if self.eat(end) { return Ok(a) }
        let bars = std::mem::take(&mut self.bars);
        // det(1, 2; 3, 4): both signs together make a matrix, alone each separates arguments.
        let (mut rows, mut commas) = (vec![], 0);
        loop {
            let mut e = self.equation()?;
            // limit(f, x -> 0), diff(f, x$2)
            if !self.maxima && self.peek() == Some(&T::Arrow) && matches!(e, Sym(_)) {
                self.i += 1;
                e = Eq(e.into(), self.sum()?.into());
            } else if self.eat('$') {
                e = call("times", vec![e, self.primary()?]);
            }
            a.push(e);
            if self.eat(',') { commas += 1 } else if self.eat(';') { rows.push(a.len()) } else { break }
        }
        self.bars = bars;
        self.close(end)?;
        if commas > 0 && !rows.is_empty() {
            rows.push(a.len());
            let mut from = 0;
            let rows: Vec<Ex> = rows.into_iter().map(|to| { let r = List(a[from..to].to_vec()); from = to; r }).collect();
            if rows.iter().any(|r| r.parts().len() != rows[0].parts().len()) { return Err(Trouble::Wrong("The rows of this matrix differ in length".into())) }
            return Ok(vec![call("matrix", rows)]);
        }
        Ok(a)
    }
    /// `d/dx f` and `d^2/dx^2 f`; reaches as far as a product.
    fn derivative(&mut self, n: &str) -> Result<Option<Ex>, Trouble> {
        if n != "d" || self.names.variable("d") { return Ok(None) }
        let power = |at: usize| match self.t.get(at + 1).map(|t| &t.t) { Some(T::Num(n)) if self.op(at, '^') => Some(n.clone()), _ => None };
        let times = power(self.i);
        let at = self.i + if times.is_some() { 2 } else { 0 };
        if !self.op(at, '/') { return Ok(None) }
        let Some(x) = self.id(at + 1).and_then(|x| x.strip_prefix('d')).filter(|x| !x.is_empty() && !self.names.variable(&format!("d{x}"))).map(str::to_string) else { return Ok(None) };
        if power(at + 2) != times { return Ok(None) }
        self.i = at + 2 + if times.is_some() { 2 } else { 0 };
        if self.i == self.t.len() { return Err(Trouble::Unfinished) }
        self.bound.push(x.clone());
        let f = self.product();
        self.bound.pop();
        let mut a = vec![f?, sym(x)];
        if let Some(n) = times { a.push(num(n)) }
        Ok(Some(call("diff", a)))
    }
    /// Where `dx` stands that ends an integral without brackets around its arguments.
    fn differential(&self) -> Option<(usize, usize, String)> {
        let mut depth = 0;
        for i in self.i..self.t.len() {
            match &self.t[i].t {
                T::Op('(' | '[') => depth += 1,
                T::Op(')' | ']') => { depth -= 1; if depth < 0 { return None } }
                T::Op(',') if depth == 0 => return None,
                T::Id(d) if depth == 0 && i > self.i => {
                    if d == "d" && let Some(x) = self.id(i + 1) { return Some((i, i + 2, x.into())) }
                    if let Some(x) = d.strip_prefix('d') && !x.is_empty() && !units::known(d) && !self.names.variable(d) && !builtin(d) && !self.op(i - 1, '/') { return Some((i, i + 1, x.into())) }
                }
                _ => {}
            }
        }
        None
    }
    /// A limit behind _ or ^: a number, a name, or more in brackets.
    fn small(&mut self) -> R {
        if self.eat('-') { return Ok(Neg(self.small()?.into())) }
        self.primary()
    }
    /// `int_0^1 f dx`, `sum_(k=1)^n f`, `lim_(x->0) f`
    fn as_on_paper(&mut self, name: &str) -> Result<Option<Ex>, Trouble> {
        let low = self.op(self.i, '_') || self.id(self.i).is_some_and(|n| n.starts_with('_'));
        if self.maxima || !["integrate", "sum", "product", "limit"].contains(&name) || !(low || name == "integrate" && self.differential().is_some()) { return Ok(None) }
        let mut a = vec![];
        let mut x = None;
        if low {
            // The sign and its limit are one name for the lexer: _0 behind ∫
            if let Some(n) = self.id(self.i).map(|n| n[1..].to_string()) {
                if n.is_empty() { self.i += 1 } else { self.t[self.i].t = if n.starts_with(|c: char| c.is_ascii_digit()) { T::Num(n) } else { T::Id(n) } }
            } else {
                self.i += 1;
            }
            if name == "limit" {
                if !self.eat('(') { return Err(Trouble::Wrong("Write lim_(x->a) f".into())) }
                let Some(n) = self.id(self.i).map(str::to_string) else { return Err(Trouble::Unfinished) };
                self.i += 1;
                if self.peek() != Some(&T::Arrow) && !self.is('=') { return Err(Trouble::Unfinished) }
                self.i += 1;
                // 0+ and 0-: from one side
                let close = (self.i..self.t.len()).scan(0, |d, i| { if self.op(i, '(') { *d += 1 } if self.op(i, ')') { *d -= 1 } Some((i, *d)) }).find(|x| x.1 < 0).map(|x| x.0).ok_or(Trouble::Unfinished)?;
                let side = if self.op(close - 1, '+') { Some("right") } else if self.op(close - 1, '-') { Some("left") } else { None };
                if side.is_some() { self.t.remove(close - 1); }
                a.push(self.sum()?);
                self.close(')')?;
                a.extend(side.map(sym));
                x = Some(n);
            } else {
                match self.small()? {
                    Eq(n, from) if name != "integrate" && matches!(*n, Sym(_)) => { let Sym(n) = &*n else { unreachable!() }; x = Some(n.to_string()); a.push((*from).clone()) }
                    from if name == "integrate" => a.push(from),
                    _ => return Err(Trouble::Wrong(format!("Write {}_(k=1)^n f", if name == "sum" { "sum" } else { "prod" }))),
                }
                if !self.eat('^') { return Err(if self.i == self.t.len() { Trouble::Unfinished } else { Trouble::Wrong("The upper limit is missing: ^".into()) }) }
                a.push(self.small()?);
            }
        }
        if self.i == self.t.len() { return Err(Trouble::Unfinished) }
        let body = if name == "integrate" {
            let Some((at, next, n)) = self.differential() else { return Err(if self.i == self.t.len() { Trouble::Unfinished } else { Trouble::Wrong("dx is missing at the end".into()) }) };
            let rest = self.t.split_off(at);
            self.bound.push(n.clone());
            let body = self.equation();
            self.bound.pop();
            if body.is_ok() && self.i < at { return Err(Trouble::Wrong("Something is wrong before the dx".into())) }
            self.t.extend(rest);
            self.i = next;
            x = Some(n);
            body?
        } else {
            self.bound.extend(x.clone());
            let body = self.product();
            self.bound.pop();
            body?
        };
        let mut all = vec![body, sym(x.unwrap())];
        all.extend(a);
        Ok(Some(call(name, all)))
    }
    /// `dsolve(…, y(x))`: y and x, seen before the equation is read.
    fn look_for(&self) -> Option<(String, String)> {
        let mut depth = 0;
        for i in self.i..self.t.len() {
            match &self.t[i].t {
                T::Op('(' | '[') => depth += 1,
                T::Op(')' | ']') => { depth -= 1; if depth == 0 { return None } }
                T::Op(',') if depth == 1 => {
                    let y = self.id(i + 1)?.to_string();
                    return Some((y, self.id(if self.op(i + 2, '(') || self.op(i + 2, ',') { i + 3 } else { return None })?.to_string()));
                }
                _ => {}
            }
        }
        None
    }
    fn function(&mut self, n: &str) -> R {
        let own = self.names.function(n);
        let name = if own { n } else { canonical(n) }.to_string();
        if !own && let Some(e) = self.as_on_paper(&name)? { return Ok(e) }
        // sin^2 x
        let raised = if self.is('^') { self.i += 1; Some(self.raised()?) } else { None };
        if raised.as_ref().is_some_and(|r| matches!(r, Neg(_))) {
            return Err(Trouble::Wrong(format!("Write a{name}(x) or 1/{name}(x)")));
        }
        let args = if self.is('(') {
            let before = self.bound.len();
            if binds(&name) { let new = self.own_names(&name); self.bound.extend(new) }
            let outer = self.unknown.clone();
            if !own && name == "dsolve" { self.unknown = self.look_for() }
            self.i += 1;
            let mut a = self.arguments(')');
            if !own && name == "dsolve" && let (Ok(a), Some((_, x))) = (&mut a, &self.unknown) && a.len() == 2 { a.push(sym(x.as_str())) }
            self.unknown = outer;
            self.bound.truncate(before);
            a?
        } else if self.i == self.t.len() {
            return Err(Trouble::Unfinished);
        } else {
            if name == "sqrt" { vec![self.power()?] } else { vec![self.chain(false)?] }
        };
        let mut args = if own { args } else { ordered(&name, args)? };
        let (least, form) = match &*name {
            "integrate" => (2, "int(f, x)"),
            "diff" => (2, "diff(f, x)"),
            "limit" => (3, "limit(f, x = a)"),
            "sum" => (4, "sum(f, k = 1..n)"),
            "product" => (4, "product(f, k = 1..n)"),
            "taylor" => (4, "taylor(f, x = a, n)"),
            "nsolve" => (4, "nsolve(equation, x = a..b)"),
            "subst" => (3, "subs(x = a, f)"),
            _ => (0, ""),
        };
        if !own && args.len() < least {
            // integrate(sin(x)): only one name can be meant
            let Some(first) = args.first() else { return Err(Trouble::Unfinished) };
            let free = first.free();
            match free.iter().next() {
                Some(x) if least == 2 && free.len() == 1 => { let x = sym(&**x); args.push(x) }
                _ if self.unclosed && self.i == self.t.len() => return Err(Trouble::Unfinished),
                _ => return Err(Trouble::Wrong(format!("Write {form}"))),
            }
        }
        if name == "diff" && !own && args.len() > 2 && args[2..].iter().any(|a| !matches!(a, Num(_))) {
            // diff(f, x, y), diff(f, x$2, y): one after the other
            let mut e = args[0].clone();
            let mut i = 1;
            while i < args.len() {
                let n = args.get(i + 1).filter(|n| matches!(n, Num(_)));
                i += if n.is_some() { 2 } else { 1 };
                let at = i - if n.is_some() { 2 } else { 1 };
                e = call("diff", [Some(&e), args.get(at), n].into_iter().flatten().cloned().collect());
            }
            return Ok(e);
        }
        let e = Call(name.as_str().into(), args);
        Ok(match raised { Some(r) => Pow(e.into(), r.into()), None => e })
    }
}

/// Brings the ways of Maple into the one order used inside: f, x, a, b.
fn ordered(name: &str, a: Vec<Ex>) -> Result<Vec<Ex>, Trouble> {
    let mut out: Vec<Ex> = vec![];
    match name {
        "integrate" | "sum" | "product" | "makelist" | "nsolve" | "limit" | "taylor" => {
            for (i, e) in a.into_iter().enumerate() {
                match e {
                    Eq(x, r) if i > 0 => {
                        out.push((*x).clone());
                        match &*r { Call(n, l) if &**n == "range" => out.extend(l.iter().cloned()), r => out.push(r.clone()) }
                    }
                    Call(n, l) if i > 0 && &*n == "range" => out.extend(l),
                    e => out.push(e),
                }
            }
            // A name that is e or i outside is a plain name here.
            let taken = match out.get(1) { Some(Sym(s)) if ["i", "e"].contains(&&**s) => Some(s.clone()), _ => None };
            if let Some(s) = taken {
                fn put(e: &Ex, from: &str, to: &Ex) -> Ex { match e { Sym(s) if &**s == from => to.clone(), e => e.map(&mut |e| put(e, from, to)) } }
                let to = sym(if &*s == "i" { "𝑖" } else { "𝑒" });
                for e in &mut out[..2] { *e = put(e, &s, &to) }
            }
        }
        "diff" => for e in a { match e { Call(n, l) if &*n == "times" => out.extend(l), e => out.push(e) } },
        "subst" => {
            // subs(x = 3, f), eval(f, x = 3), eval(f, (x = 1, y = 2))
            let pairs = |e: &Ex| -> Option<Vec<(Ex, Ex)>> {
                let one = |e: &Ex| match e { Eq(x, v) if matches!(**x, Sym(_)) => Some(((**x).clone(), (**v).clone())), _ => None };
                match e { List(l) => l.iter().map(one).collect(), e => one(e).map(|p| vec![p]) }
            };
            if let [first, second] = &a[..] {
                let Some((f, p)) = pairs(first).map(|p| (second, p)).or_else(|| pairs(second).map(|p| (first, p))) else { return Err(Trouble::Wrong("Write subs(x = a, f)".into())) };
                let mut e = f.clone();
                let last = p.len().saturating_sub(1);
                for (i, (x, v)) in p.into_iter().enumerate() { if i < last { e = call("subst", vec![e, x, v]) } else { return Ok(vec![e, x, v]) } }
                return Err(Trouble::Wrong("Write subs(x = a, f)".into()));
            }
            // Maxima has it the other way round: subst(3, x, x^2)
            let turned = matches!(&a[..], [v, Sym(x), f] if !v.free().contains(x) && f.free().contains(x));
            out = a;
            if turned { out.swap(0, 2) }
        }
        // mean(1, 2, 3) as well as mean((1, 2, 3))
        "mean" | "median" | "std" | "var" | "std_p" | "var_p" if a.len() > 1 => out.push(List(a)),
        _ => out = a,
    }
    Ok(out)
}

fn from_maxima(n: &str, a: Vec<Ex>) -> Ex {
    let name = match n {
        "log" => "ln",
        "ceiling" => "ceil",
        "truncate" => "trunc",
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
    d.iter().enumerate().filter(|(_, p)| **p != 0).map(|(i, p)| format!("*u_{}^({p}/12)", units::base(i))).collect()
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
                    ("trunc", 1) => format!("truncate({all})"),
                    ("frac", 1) => format!("(({all})-truncate({all}))"),
                    ("std" | "var", 1) => format!("{n}1({all})"),
                    ("std_p" | "var_p", 1) => format!("{}({all})", &n[..3]),
                    ("exact", 1) => format!("cc_simp({all})"),
                    ("decimal", 1) => format!("float({all})"),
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
            Call(n, l) if &**n == "range" && l.len() == 2 => format!("{}..{}", p(&l[0], 1), p(&l[1], 1)),
            Call(n, l) if &**n == "index" && l.len() > 1 => format!("{}[{}]", l[0].text(), l[1..].iter().map(|e| e.text()).collect::<Vec<_>>().join(", ")),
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
        if let Some((n, u)) = self.literal() { return format!("{}\\,{}", n.latex(), u.latex()) }
        match self {
            Num(s) => match s.split_once('e') {
                Some(("1", e)) => format!("10^{{{e}}}"),
                Some((m, e)) => format!("{m}\\cdot 10^{{{e}}}"),
                None => s.to_string(),
            },
            Sym(s) => name_latex(s),
            Unit(s) => format!("\\mathrm{{{}}}", s.replace(['µ', 'μ'], "\\mu ").replace('Ω', "\\Omega").replace('°', "^\\circ ").replace('Å', "\\text{Å}")),
            Val(_, e) => e.latex(),
            Add(a, b) => format!("{}+{}", p(a, 1), p(b, 1)),
            Sub(a, b) => format!("{}-{}", p(a, 1), p(b, 2)),
            Mul(a, b) if matches!(**b, Unit(_)) => format!("{}\\,{}", p(a, 2), b.latex()),
            Mul(a, b) => format!("{}{}{}", p(a, 2), if starts_with_digit(b) { " \\cdot " } else { "\\, " }, p(b, 2)),
            Div(a, b) => format!("\\frac{{{}}}{{{}}}", a.latex(), b.latex()),
            Pow(a, b) => match &**a {
                // sin² x as on the screen
                Call(n, l) if l.len() == 1 && LATEX_FUNCTIONS.contains(&&**n) && !matches!(**b, Neg(_)) => format!("\\{n}^{{{}}}\\left({}\\right)", b.latex(), l[0].latex()),
                Call(..) => format!("{{\\left({}\\right)}}^{{{}}}", a.latex(), b.latex()),
                _ => format!("{{{}}}^{{{}}}", p(a, 4), b.latex()),
            },
            Neg(a) => format!("-{}", p(a, 2)),
            Fact(a) => format!("{}!", p(a, 5)),
            Pct(a) => format!("{}\\%", p(a, 5)),
            Eq(a, b) => format!("{}={}", a.latex(), b.latex()),
            Conv(a, u) => format!("{} \\;\\to\\; {}", a.latex(), match &**u { Sym(s) => format!("\\mathrm{{{s}}}"), u => u.latex() }),
            List(l) => l.iter().map(Ex::latex).collect::<Vec<_>>().join(",\\quad "),
            Call(n, l) => {
                let a: Vec<String> = l.iter().map(Ex::latex).collect();
                match (&**n, a.len()) {
                    ("define", 2) => format!("{} := {}", a[0], a[1]),
                    ("every", 2..) => format!("\\text{{every }}{}\\colon\\; {}", a[0], a[1..].join(",\\; ")),
                    ("when", 4..) => format!("\\text{{when }}{} {} {}\\colon\\; {}", a[0], a[1], a[2], a[3..].join(",\\; ")),
                    ("sqrt", 1) => format!("\\sqrt{{{}}}", a[0]),
                    ("cbrt", 1) => format!("\\sqrt[3]{{{}}}", a[0]),
                    ("root", 2) => format!("\\sqrt[{}]{{{}}}", a[0], a[1]),
                    ("abs", 1) => format!("\\left|{}\\right|", a[0]),
                    ("floor", 1) => format!("\\left\\lfloor {}\\right\\rfloor", a[0]),
                    ("ceil", 1) => format!("\\left\\lceil {}\\right\\rceil", a[0]),
                    ("exp", 1) => format!("e^{{{}}}", a[0]),
                    ("asin" | "acos" | "atan", 1) => format!("\\arc{}\\left({}\\right)", &n[1..], a[0]),
                    ("log", 2) => format!("\\log_{{{}}}\\left({}\\right)", a[0], a[1]),
                    ("log", 1) => format!("\\lg\\left({}\\right)", a[0]),
                    ("log2", 1) => format!("\\log_{{2}}\\left({}\\right)", a[0]),
                    ("gamma", 1) => format!("\\Gamma\\left({}\\right)", a[0]),
                    ("nCr", 2) => format!("\\binom{{{}}}{{{}}}", a[0], a[1]),
                    ("mod", 2) => format!("{} \\bmod {}", p(&l[0], 3), p(&l[1], 3)),
                    ("quantity", 2) => format!("{}\\,{}", a[0], a[1]),
                    ("exact" | "decimal", 1) => format!("{} \\;\\to\\; \\text{{{n}}}", a[0]),
                    ("range", 2) => format!("{} \\ldots {}", a[0], a[1]),
                    ("index", 2..) => format!("{{{}}}_{{{}}}", a[0], a[1..].join(",")),
                    ("subst", 3) => format!("\\left.{}\\right|_{{{}={}}}", p(&l[0], 2), a[1], a[2]),
                    ("determinant", 1) => format!("\\det {}", if l[0].is_matrix() { a[0].clone() } else { p(&l[0], 4) }),
                    ("invert", 1) => format!("{{{}}}^{{-1}}", p(&l[0], 4)),
                    ("transpose", 1) => format!("{{{}}}^{{\\mathsf{{T}}}}", p(&l[0], 4)),
                    ("matrix", _) => format!("\\begin{{pmatrix}}{}\\end{{pmatrix}}", l.iter().map(|r| r.parts().iter().map(|e| e.latex()).collect::<Vec<_>>().join(" & ")).collect::<Vec<_>>().join(" \\\\ ")),
                    ("integrate", 2) => format!("\\int {}\\,d{}", p(&l[0], 2), a[1]),
                    ("integrate", 4) => format!("\\int_{{{}}}^{{{}}} {}\\,d{}", a[2], a[3], p(&l[0], 2), a[1]),
                    ("diff", 2) => format!("\\frac{{d}}{{d{}}}{}", a[1], p(&l[0], 2)),
                    ("diff", 3) => format!("\\frac{{d^{{{0}}}}}{{d{1}^{{{0}}}}}{2}", a[2], a[1], p(&l[0], 2)),
                    ("sum" | "product", 4) => format!("\\{}_{{{}={}}}^{{{}}} {}", if &**n == "sum" { "sum" } else { "prod" }, a[1], a[2], a[3], p(&l[0], 2)),
                    ("limit", 3..) => format!("\\lim_{{{}\\to {}{}}} {}", a[1], a[2], match l.get(3) { Some(Sym(s)) if &**s == "left" => "^-", Some(_) => "^+", None => "" }, p(&l[0], 2)),
                    (n, 1) if LATEX_FUNCTIONS.contains(&n) => format!("\\{n}\\left({}\\right)", a[0]),
                    (n, _) => {
                        // Lists inside a function keep their brackets.
                        let a: Vec<String> = l.iter().zip(a).map(|(e, t)| if matches!(e, List(_)) { format!("\\left({}\\right)", t.replace(",\\quad ", ",\\,")) } else { t }).collect();
                        let known = n.chars().count() > 1 && !n.contains('_') && n.is_ascii();
                        format!("{}\\left({}\\right)", if known { format!("\\operatorname{{{n}}}") } else { name_latex(n) }, a.join(",\\,"))
                    }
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
const LATEX_FUNCTIONS: &[&str] = &["sin", "cos", "tan", "cot", "sec", "csc", "sinh", "cosh", "tanh", "ln"];
fn letter_latex(c: char) -> Option<&'static str> {
    Some(match c {
        'α' => "\\alpha", 'β' => "\\beta", 'γ' => "\\gamma", 'δ' => "\\delta", 'ε' => "\\varepsilon", 'ϵ' => "\\epsilon", 'ζ' => "\\zeta", 'η' => "\\eta", 'θ' => "\\theta", 'ϑ' => "\\vartheta",
        'ι' => "\\iota", 'κ' => "\\kappa", 'λ' => "\\lambda", 'μ' | 'µ' => "\\mu", 'ν' => "\\nu", 'ξ' => "\\xi", 'ο' => "o", 'π' => "\\pi", 'ρ' => "\\rho", 'σ' => "\\sigma", 'ς' => "\\varsigma",
        'τ' => "\\tau", 'υ' => "\\upsilon", 'φ' => "\\varphi", 'ϕ' => "\\phi", 'χ' => "\\chi", 'ψ' => "\\psi", 'ω' => "\\omega",
        'Γ' => "\\Gamma", 'Δ' => "\\Delta", 'Θ' => "\\Theta", 'Λ' => "\\Lambda", 'Ξ' => "\\Xi", 'Π' => "\\Pi", 'Σ' => "\\Sigma", 'Υ' => "\\Upsilon", 'Φ' => "\\Phi", 'Ψ' => "\\Psi", 'Ω' => "\\Omega",
        '∞' => "\\infty", 'ħ' => "\\hbar", 'ℓ' => "\\ell", '∂' => "\\partial", '𝑖' => "i", '𝑒' => "e", '□' => "\\square",
        '→' => "\\to", '≈' => "\\approx", '≠' => "\\neq", '≤' => "\\leq", '≥' => "\\geq", '×' => "\\times", '·' => "\\cdot", '−' => "-", '√' => "\\surd", '∫' => "\\int", '∑' => "\\sum", '°' => "^\\circ", '²' => "^2", '³' => "^3", '±' => "\\pm",
        _ => return None,
    })
}
/// Words for LaTeX: its signs lose their meaning, letters of mathematics find their fonts.
pub fn tex_text(s: &str) -> String {
    s.chars().map(|c| match c {
        '\\' => "\\textbackslash{}".into(),
        '~' => "\\textasciitilde{}".into(),
        '^' => "\\textasciicircum{}".into(),
        '{' | '}' | '$' | '&' | '#' | '%' | '_' => format!("\\{c}"),
        c => letter_latex(c).map_or(c.to_string(), |l| format!("${l}$")),
    }).collect()
}
fn name_latex(s: &str) -> String {
    let word = |w: &str, below: bool| {
        let mut c = w.chars();
        match (c.next(), c.next()) {
            (Some(one), None) => letter_latex(one).map_or_else(|| if one.is_ascii() { w.into() } else { format!("\\text{{{w}}}") }, String::from),
            _ if w.chars().all(|c| c.is_ascii_digit()) => w.into(),
            // k1 as on the screen
            (Some(one), _) if !below && one.is_alphabetic() && w[one.len_utf8()..].chars().all(|c| c.is_ascii_digit()) => format!("{}_{{{}}}", letter_latex(one).map_or(one.to_string(), String::from), &w[one.len_utf8()..]),
            _ if w.is_ascii() => format!("\\{}{{{}}}", if below { "mathrm" } else { "mathit" }, w.replace('_', "\\_")),
            _ => format!("\\text{{{}}}", tex_text(w)),
        }
    };
    let (a, b) = s.split_once('_').unwrap_or((s, ""));
    if b.is_empty() { word(a, false) } else { format!("{}_{{{}}}", word(a, false), word(b, true)) }
}
/// Derivatives in a differential equation must not be worked out.
fn all_nouns(e: &Ex) -> String {
    e.maxima().replace("diff(", "'diff(")
}
