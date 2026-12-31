//! Changes a diagram by its blocks and wires. Each change is one of the text: the lines come back, and what was not touched stays as it was typed.
//! A new line counts only if it reads as exactly what was meant.
use crate::{
    diagram::{Block, Diagram, Kind, Left, Spot, is_when, plainly, positive, split},
    expr::{Ex, num, sym},
    sheet::remark,
};
use std::ops::Range;
use std::rc::Rc;

/// What can be put on a wire (□ is what comes in), what it is without one, and what it is for.
pub struct Tool {
    pub sign: &'static str,
    pub on: &'static str,
    pub alone: &'static str,
    pub about: &'static str,
}
const fn tool(sign: &'static str, on: &'static str, alone: &'static str, about: &'static str) -> Tool {
    Tool { sign, on, alone, about }
}
pub const TOOLS: [Tool; 8] = [
    tool("1", "□ + 1", "1", "a value of its own"),
    tool("k", "2*□", "2*0", "a factor"),
    tool("∫", "int(□)", "int(0)", "integral over time"),
    tool("tf", "tf(1/(s + 1), □)", "tf(1/(s + 1), 0)", "transfer function in s"),
    tool("Σ", "□ + 1", "0 + 0", "sum: drop wires on it"),
    tool("×", "□*t", "0*0", "product: drop wires on it"),
    tool("sin", "sin(□)", "sin(0)", "sine"),
    tool("step", "step(□)", "step(0)", "0 before, then 1"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    /// A wire from one block to another
    Connect(usize, usize),
    /// A wire from a block onto a wire (block and which of its inputs): their sum
    Join(usize, usize, usize),
    /// A tool on a wire, behind a block, or by itself
    Insert(usize, usize, usize),
    After(usize, usize),
    New(usize),
    Cut(usize, usize),
    Delete(usize),
}

const MARK: &str = "qq_";
type Change<'a> = &'a dyn Fn(Ex) -> Ex;

pub struct Editor<'a> {
    d: &'a Diagram,
    /// The lines of the body
    pub lines: Vec<String>,
    /// Text of the whole sheet: new names are not in it.
    sheet: &'a str,
    names: Vec<String>,
}
fn part<'e>(e: &'e Ex, path: &[u8]) -> Option<&'e Ex> {
    path.iter().try_fold(e, |e, i| e.parts().get(*i as usize).copied())
}
fn changed(e: &Ex, path: &[u8], f: Change) -> Ex {
    let Some((first, rest)) = path.split_first() else { return f(e.clone()) };
    let mut i = 0;
    e.map(&mut |e| { i += 1; if i - 1 == *first { changed(e, rest, f) } else { e.clone() } })
}
fn below(path: &[u8], of: &[u8]) -> bool {
    path.len() > of.len() && path.starts_with(of)
}
fn neg(e: Ex) -> Ex {
    if let Ex::Neg(e) = e { (*e).clone() } else { Ex::Neg(Rc::new(e)) }
}
fn add(a: Ex, b: Ex) -> Ex {
    Ex::Add(Rc::new(a), Rc::new(b))
}
/// Puts an expression at the place of □.
fn filled(e: &Ex, with: &Ex) -> Ex {
    if *e == sym(MARK) { with.clone() } else { e.map(&mut |e| filled(e, with)) }
}
/// Whole words, and x but not x'
fn renamed(text: &str, from: &str, to: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find(|c: char| c.is_alphabetic() || c == '_') {
        out += &rest[..i];
        rest = &rest[i..];
        let n = rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len());
        out += if &rest[..n] == from && !rest[n..].starts_with(['\'', '′']) { to } else { &rest[..n] };
        rest = &rest[n..];
    }
    out + rest
}
fn has_word(text: &str, word: &str) -> bool {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|w| w == word)
}

impl<'a> Editor<'a> {
    pub fn new(d: &'a Diagram, body: &[&str], sheet: &'a str) -> Editor<'a> {
        Editor { d, lines: body.iter().map(|s| s.to_string()).collect(), sheet, names: vec![MARK.into()] }
    }
    fn read(&self, s: &str) -> Option<Ex> {
        (self.d.read.0)(s, &self.names)
    }
    /// Where the right side of a line stands in it.
    pub fn right(&self, row: usize) -> Range<usize> {
        let l = &self.lines[row];
        let end = remark(l).unwrap_or(l.len());
        let from = l[..end].find(['=', '≔']).map_or(end, |i| i + l[i..].chars().next().unwrap().len_utf8());
        let s = &l[from..end];
        let from = from + s.len() - s.trim_start().len();
        from..from + s.trim().len()
    }
    fn tree(&self, row: usize) -> Result<Ex, String> {
        self.read(&self.lines[row][self.right(row)]).ok_or_else(|| "This line cannot be read".into())
    }
    /// The value at a spot, without the minus that is drawn elsewhere.
    fn value(&self, s: &Spot) -> Result<Ex, String> {
        let e = self.tree(s.row)?;
        let e = part(&e, &s.path).ok_or("This part is not there any more")?;
        Ok(if s.minus.is_some() { positive(e).map_or_else(|| e.clone(), |p| p.0) } else { e.clone() })
    }
    /// Pieces of a right side that may be a part of it: from a word to a word, with their brackets closed.
    fn pieces(s: &str) -> Vec<Range<usize>> {
        let mut words: Vec<Range<usize>> = vec![];
        let word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '\'' | '′' | '.');
        let mut joined = false;
        for (i, c) in s.char_indices() {
            let end = i + c.len_utf8();
            if word(c) && joined { words.last_mut().unwrap().end = end } else if !c.is_whitespace() { words.push(i..end) }
            joined = word(c);
        }
        let mut out = vec![];
        for (n, a) in words.iter().enumerate() {
            let mut deep = 0i32;
            for b in &words[n..] {
                deep += match &s[b.clone()] { "(" | "[" => 1, ")" | "]" => -1, _ => 0 };
                if deep < 0 { break }
                if deep == 0 { out.push(a.start..b.end) }
            }
        }
        out.sort_by_key(|r| r.len());
        out
    }
    /// Where a part stands in the text of the right side.
    fn find(&self, row: usize, path: &[u8]) -> Option<Range<usize>> {
        let r = self.right(row);
        let s = &self.lines[row][r.clone()];
        if path.is_empty() { return Some(0..s.len()) }
        let want = changed(&self.read(s)?, path, &|_| sym(MARK));
        Self::pieces(s).into_iter().find(|p| self.read(&format!("{}{MARK}{}", &s[..p.start], &s[p.end..])).as_ref() == Some(&want))
    }
    /// Where a block stands: its line, and the bytes in it. For a factor or a transfer function only that.
    pub fn place(&self, block: usize) -> Option<(usize, Range<usize>)> {
        let b = &self.d.blocks[block];
        let s = b.label.as_ref().or(b.ports.first()?.as_ref())?;
        let r = self.right(s.row);
        let p = self.find(s.row, &s.path).unwrap_or(0..r.len());
        Some((s.row, r.start + p.start..r.start + p.end))
    }
    /// Changes a part. `texts` are ways to write it, with □ for what stands there now; if none reads as meant, the line is written anew.
    fn change(&mut self, s: &Spot, f: Change, texts: &[String]) -> Result<(), String> {
        let old = self.tree(s.row)?;
        let want = changed(&old, &s.path, &|e| match positive(&e).filter(|_| s.minus.is_some()) { Some((p, _)) => neg(f(p)), None => f(e) });
        let r = self.right(s.row);
        let text = self.lines[s.row][r.clone()].to_string();
        let mut new = None;
        if let Some(p) = self.find(s.row, &s.path) {
            let (before, now, after) = (&text[..p.start], &text[p.clone()], &text[p.end..]);
            new = texts.iter().flat_map(|t| [(t.clone(), now.to_string()), (t.clone(), format!("({now})")), (format!("({t})"), now.to_string()), (format!("({t})"), format!("({now})"))])
                .map(|(t, now)| format!("{before}{}{after}", t.replace('□', &now))).find(|t| self.read(t).as_ref() == Some(&want));
        }
        let new = new.or_else(|| Some(plainly(&want.text())).filter(|t| self.read(t).as_ref() == Some(&want))).ok_or("This cannot be written in the line")?;
        self.lines[s.row].replace_range(r, &new);
        Ok(())
    }
    /// A minus deeper inside, past a sum of its own, is no matter of this part.
    fn signed(&self, s: &Spot) -> bool {
        s.minus.is_some() && self.tree(s.row).ok().and_then(|e| part(&e, &s.path).and_then(positive)).is_some()
    }
    fn text_of(&self, s: &Spot) -> Option<String> {
        if self.signed(s) { return None }
        let r = self.right(s.row);
        self.find(s.row, &s.path).map(|p| self.lines[s.row][r][p].to_string())
    }
    fn fresh(&mut self) -> String {
        let name = (1..).map(|i| format!("v{i}")).find(|n| !has_word(self.sheet, n) && !self.names.contains(n)).unwrap();
        self.names.push(name.clone());
        name
    }
    fn push(&mut self, name: &str, right: &str) {
        // Before the empty lines at the end of the body
        let at = self.lines.iter().rposition(|l| !l.trim().is_empty()).map_or(0, |i| i + 1);
        self.lines.insert(at, format!("  {name} = {right}"));
    }
    /// The name of what comes out of a block. If it has none, it gets one and a line of its own; `other` is where it stands after that.
    fn named(&mut self, block: usize, other: Option<Spot>) -> Result<(String, Option<Spot>), String> {
        let b = &self.d.blocks[block];
        if let Some(s) = b.signal { return Ok((plainly(&self.d.signals[s].name), other)) }
        let mut spot = b.spot.clone().ok_or("This block has no line")?;
        if !self.signed(&spot) { spot.minus = None }
        let (value, text) = (self.value(&spot)?, self.text_of(&spot));
        let name = self.fresh();
        self.change(&spot, &|_| sym(name.as_str()), std::slice::from_ref(&name))?;
        let text = text.filter(|t| self.read(t).as_ref() == Some(&value)).unwrap_or_else(|| plainly(&value.text()));
        self.push(&name, &text);
        let row = self.lines.iter().rposition(|l| !l.trim().is_empty()).unwrap();
        let other = other.map(|o| if o.row == spot.row && below(&o.path, &spot.path) {
            let mut path = o.path[spot.path.len()..].to_vec();
            // The minus stayed behind.
            if let Some(k) = spot.minus && path.len() > k && path[..=k].iter().all(|i| *i == 0) { path.remove(k); }
            Spot { row, path, minus: o.minus }
        } else { o });
        Ok((name, other))
    }
    /// Before an input gets something else: a longer part that comes in is kept on a line of its own.
    fn kept(&mut self, block: usize, input: usize) -> Result<(), String> {
        let from = &self.d.blocks[self.d.blocks[block].inputs[input].0];
        if from.signal.is_none() && !matches!(from.kind, Kind::Source(_)) { self.named(self.d.blocks[block].inputs[input].0, None)?; }
        Ok(())
    }
    fn port(&self, block: usize, input: usize) -> Result<Spot, String> {
        self.d.blocks[block].ports.get(input).cloned().flatten().ok_or_else(|| "Change this block in its line".into())
    }
    fn write(&mut self, s: &Spot, text: &str) -> Result<(), String> {
        let e = self.read(text).ok_or("This cannot be written in the line")?;
        self.change(s, &|_| e.clone(), &[text.to_string()])
    }
    /// Takes one term or factor away; the others stay.
    fn without(&mut self, port: &Spot) -> Result<(), String> {
        let e = self.tree(port.row)?;
        let mut path = port.path.clone();
        loop {
            let i = path.pop().ok_or("This is the only one")?;
            let at = part(&e, &path).ok_or("This part is not there any more")?;
            let minus = match at {
                Ex::Neg(_) => continue,
                Ex::Sub(..) => i == 0,
                Ex::Add(..) | Ex::Mul(..) => false,
                _ => return Err("Change this block in its line".into()),
            };
            let mut other = path.clone();
            other.push(1 - i);
            let rest = part(&e, &other).unwrap().clone();
            let text = self.text_of(&Spot { row: port.row, path: other, minus: None }).unwrap_or_else(|| plainly(&rest.text()));
            let texts = if minus { vec![format!("-{text}"), format!("-({text})")] } else { vec![text.clone(), format!("({text})")] };
            let new = if minus { neg(rest) } else { rest };
            return self.change(&Spot { row: port.row, path, minus: None }, &|_| new.clone(), &texts);
        }
    }
    fn cut(&mut self, block: usize, input: usize) -> Result<(), String> {
        let port = self.port(block, input)?;
        if matches!(self.d.blocks[block].kind, Kind::Sum | Kind::Times) { return self.without(&port) }
        self.kept(block, input)?;
        self.write(&port, "0")
    }
    /// Lines that use a signal, besides its own
    fn used(&self, name: &str, but: usize) -> bool {
        let event = |i: usize| { let c = crate::sheet::code(&self.lines[i]); is_when(c) && has_word(c, name) };
        (0..self.lines.len()).any(|i| i != but && event(i) || i != but && !matches!(split(crate::sheet::code(&self.lines[i])), Ok((Left::Start(..), _)) | Err(_)) && has_word(&self.lines[i][self.right(i)], name))
    }
    fn delete_line(&mut self, name: &str, row: usize) -> Result<(), String> {
        let own = has_word(&self.lines[row][self.right(row)], name) && !self.lines[row].contains('\'');
        if self.used(name, row) || own { return Err(format!("{name} is still used: cut its wires first")) }
        let mut i = 0;
        self.lines.retain(|l| { i += 1; i - 1 != row && !matches!(split(crate::sheet::code(l)), Ok((Left::Start(x, _), _)) if x == name) });
        if self.lines.iter().all(|l| l.trim().is_empty()) { return Err("The last signal stays".into()) }
        Ok(())
    }
    fn delete(&mut self, block: usize) -> Result<(), String> {
        let b: &Block = &self.d.blocks[block];
        let line_name = |s: &Self, row: usize| match split(crate::sheet::code(&s.lines[row])) { Ok((Left::Signal(x) | Left::Rate(x, _), _)) => x, _ => String::new() };
        let Some(spot) = b.spot.clone() else {
            // An integral of x' = …, or a second name for a signal
            let Some(row) = b.ports.first().and_then(|p| p.as_ref()).map(|s| s.row) else { return Err("Change this block in its line".into()) };
            if is_when(&self.lines[row]) { return Err("Change this block in its line".into()) }
            let name = line_name(self, row);
            if !self.lines[row].contains(['\'', '′']) {
                let source = plainly(&self.d.signals[self.d.blocks[b.inputs[0].0].signal.unwrap()].name);
                for i in 0..self.lines.len() {
                    if i == row { continue }
                    let r = if is_when(&self.lines[i]) { 0..self.lines[i].len() } else { self.right(i) };
                    let new = renamed(&self.lines[i][r.clone()], &name, &source);
                    self.lines[i].replace_range(r, &new);
                }
            }
            return self.delete_line(&name, row);
        };
        match &b.kind {
            Kind::Source(_) if spot.path.is_empty() && b.signal.is_some() => { let n = line_name(self, spot.row); self.delete_line(&n, spot.row) }
            Kind::Source(_) => {
                let (j, k) = self.d.blocks.iter().enumerate().find_map(|(j, o)| Some((j, o.ports.iter().position(|p| p.as_ref() == Some(&spot))?))).ok_or("Change this block in its line")?;
                self.cut(j, k)
            }
            _ => {
                // What comes in goes on; of a sum or a product, the first.
                let port = self.port(block, 0)?;
                let (value, text) = (self.value(&port)?, self.text_of(&port));
                let minus = b.inputs[0].1;
                let value = if minus { neg(value) } else { value };
                let texts: Vec<String> = text.into_iter().map(|t| if minus { format!("-{t}") } else { t }).collect();
                self.change(&spot, &|_| value.clone(), &texts)
            }
        }
    }
    pub fn apply(&mut self, op: Op) -> Result<(), String> {
        let with = |s: &Self, tool: usize| s.read(&TOOLS[tool].on.replace('□', MARK)).ok_or_else(|| "This does not fit here".to_string());
        match op {
            Op::Connect(from, to) => {
                let b = &self.d.blocks[to];
                match b.kind {
                    Kind::Source(_) => Err("Nothing goes into a value: drop the wire on a wire to add them".into()),
                    Kind::Sum | Kind::Times => {
                        let spot = b.spot.clone().ok_or("Change this block in its line")?;
                        let (name, spot) = self.named(from, Some(spot))?;
                        let (spot, x) = (spot.unwrap(), sym(name.as_str()));
                        // An empty place of a new sum is filled first.
                        let zero = b.inputs.iter().zip(&b.ports).find(|((f, _), p)| p.is_some() && matches!(&self.d.blocks[*f].kind, Kind::Source(e) if *e == num("0"))).and_then(|(_, p)| p.clone());
                        if let Some(p) = zero.filter(|p| p.row == spot.row) { return self.write(&p, &name) }
                        if matches!(b.kind, Kind::Sum) { self.change(&spot, &|e| add(e, x.clone()), &[format!("□ + {name}")]) }
                        else { self.change(&spot, &|e| Ex::Mul(Rc::new(e), Rc::new(x.clone())), &[format!("□ {name}"), format!("□*{name}")]) }
                    }
                    Kind::Pass(_) => {
                        let port = self.port(to, 0)?;
                        if b.inputs[0].0 == from { return Err("They are connected already".into()) }
                        let (name, port) = self.named(from, Some(port))?;
                        let port = port.unwrap();
                        // Unless the old input went along with the new one
                        if self.d.blocks[b.inputs[0].0].spot.as_ref().is_some_and(|s| s.row == port.row && s.path == port.path) { self.kept(to, 0)? }
                        self.write(&port, &name)
                    }
                }
            }
            Op::Join(from, block, input) => {
                let port = self.port(block, input)?;
                let (name, port) = self.named(from, Some(port))?;
                let x = sym(name.as_str());
                self.change(&port.unwrap(), &|e| add(e, x.clone()), &[format!("□ + {name}")])
            }
            Op::Insert(tool, block, input) => {
                let port = self.port(block, input)?;
                let e = with(self, tool)?;
                self.change(&port, &|x| filled(&e, &x), &[TOOLS[tool].on.into()])
            }
            Op::After(tool, from) => {
                let (from, _) = self.named(from, None)?;
                let name = self.fresh();
                self.push(&name, &TOOLS[tool].on.replace('□', &from));
                Ok(())
            }
            Op::New(tool) => {
                let name = self.fresh();
                self.push(&name, TOOLS[tool].alone);
                Ok(())
            }
            Op::Cut(block, input) => self.cut(block, input),
            Op::Delete(block) => self.delete(block),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::{Sheet, View};
    use Op::*;

    fn diagram(text: &str) -> Result<Rc<Diagram>, String> {
        let s = Sheet { digits: 12, ..Default::default() };
        let rows = s.run(text).0;
        if let Some(v) = rows.iter().find(|r| matches!(r.view, View::Error(..))) { return Err(format!("{:?}", v.view)) }
        rows.into_iter().find_map(|r| if let View::Diagram(d, _) = r.view { Some(d) } else { None }).ok_or("nothing".into())
    }
    const LOOP: &str = "Kp = 2\nKi = 0.5\ndiagram(t = 0..5)\n  e = 1 - y  # error\n  u = Kp e + Ki int(e)\n  y = tf(1/(s^2 + s + 1), u)";
    const SWING: &str = "g = 9.81\nl = 1\ndiagram(t = 0..5)\n  x'' = -g sin x / l - 0.3 x'\n  x(0) = 1";
    fn body(text: &str) -> (Vec<&str>, usize) {
        let l: Vec<&str> = text.split('\n').collect();
        let h = l.iter().position(|l| l.contains("diagram(")).unwrap() + 1;
        (l, h)
    }
    /// The block with this output or label, and the one it means
    fn block(d: &Diagram, what: &str) -> usize {
        d.blocks.iter().position(|b| b.signal.is_some_and(|s| plainly(&d.signals[s].name) == what) || matches!(&b.kind, Kind::Pass(e) | Kind::Source(e) if e.text() == what)).unwrap_or_else(|| panic!("no {what}: {:?}", d.blocks))
    }
    fn edit(text: &str, op: impl Fn(&Diagram) -> Op) -> Result<String, String> {
        let d = diagram(text).unwrap();
        let (l, h) = body(text);
        let mut e = Editor::new(&d, &l[h..], text);
        e.apply(op(&d))?;
        Ok(e.lines.join("\n"))
    }
    #[test]
    fn as_text() {
        let b = |d: &Diagram, x: &str| block(d, x);
        for (text, op, want) in [
            (LOOP, &(|d: &Diagram| Insert(2, b(d, "y"), 0)) as &dyn Fn(&Diagram) -> Op, "  e = 1 - y  # error\n  u = Kp e + Ki int(e)\n  y = tf(1/(s^2 + s + 1), int(u))"),
            (LOOP, &|d| Insert(1, b(d, "u"), 0), "  e = 1 - y  # error\n  u = 2*Kp e + Ki int(e)\n  y = tf(1/(s^2 + s + 1), u)"),
            (LOOP, &|d| Insert(6, b(d, "Ki"), 0), "  e = 1 - y  # error\n  u = Kp e + Ki sin(int(e))\n  y = tf(1/(s^2 + s + 1), u)"),
            (LOOP, &|d| Connect(b(d, "y"), b(d, "u")), "  e = 1 - y  # error\n  u = Kp e + Ki int(e) + y\n  y = tf(1/(s^2 + s + 1), u)"),
            (LOOP, &|d| Connect(b(d, "e"), b(d, "y")), "  e = 1 - y  # error\n  u = Kp e + Ki int(e)\n  y = tf(1/(s^2 + s + 1), e)"),
            (LOOP, &|d| Connect(b(d, "∫"), b(d, "y")), "  e = 1 - y  # error\n  u = Kp e + Ki v1\n  y = tf(1/(s^2 + s + 1), v1)\n  v1 = int(e)"),
            (LOOP, &|d| Connect(b(d, "Ki"), b(d, "∫")), "  e = 1 - y  # error\n  u = Kp e + v1\n  y = tf(1/(s^2 + s + 1), u)\n  v1 = Ki int(v1)"),
            (LOOP, &|d| Join(b(d, "y"), b(d, "y"), 0), "  e = 1 - y  # error\n  u = Kp e + Ki int(e)\n  y = tf(1/(s^2 + s + 1), u + y)"),
            (LOOP, &|d| Cut(b(d, "e"), 1), "  e = 1  # error\n  u = Kp e + Ki int(e)\n  y = tf(1/(s^2 + s + 1), u)"),
            (LOOP, &|d| Cut(b(d, "e"), 0), "  e = -y  # error\n  u = Kp e + Ki int(e)\n  y = tf(1/(s^2 + s + 1), u)"),
            (LOOP, &|d| Cut(b(d, "Ki"), 0), "  e = 1 - y  # error\n  u = Kp e + Ki 0\n  y = tf(1/(s^2 + s + 1), u)\n  v1 = int(e)"),
            (LOOP, &|d| Delete(b(d, "Kp")), "  e = 1 - y  # error\n  u = e + Ki int(e)\n  y = tf(1/(s^2 + s + 1), u)"),
            (LOOP, &|d| Delete(b(d, "∫")), "  e = 1 - y  # error\n  u = Kp e + Ki e\n  y = tf(1/(s^2 + s + 1), u)"),
            (LOOP, &|d| Delete(b(d, "1")), "  e = -y  # error\n  u = Kp e + Ki int(e)\n  y = tf(1/(s^2 + s + 1), u)"),
            (LOOP, &|d| After(2, b(d, "Kp")), "  e = 1 - y  # error\n  u = v1 + Ki int(e)\n  y = tf(1/(s^2 + s + 1), u)\n  v1 = Kp e\n  v2 = int(v1)"),
            (LOOP, &|_| New(4), "  e = 1 - y  # error\n  u = Kp e + Ki int(e)\n  y = tf(1/(s^2 + s + 1), u)\n  v1 = 0 + 0"),
            // The minus of the term stays with the sum.
            (SWING, &|d| Insert(6, b(d, "g"), 0), "  x'' = -g sin(sin x) / l - 0.3 x'\n  x(0) = 1"),
            (SWING, &|d| Delete(b(d, "sin")), "  x'' = -g x / l - 0.3 x'\n  x(0) = 1"),
            (SWING, &|d| Connect(b(d, "x"), b(d, "x'")), "  x'' = x\n  x(0) = 1\n  v1 = -g sin x / l - 0.3 x'"),
            (SWING, &|d| Connect(b(d, "0.3"), b(d, "sin")), "  x'' = -g sin v1 / l - v1\n  x(0) = 1\n  v1 = 0.3 x'"),
            ("diagram(t = 0..5)\n  a = sin t\n  b = a\n  y = 2 b + b'\n  b' = 1", &|_| New(0), ""),
            ("diagram(t = 0..5)\n  a = sin t\n  b = a\n  y = 2 b", &|d| Delete(b(d, "b")), "  a = sin t\n  y = 2 a"),
            ("diagram(t = 0..5)\n  a = sin t\n  y = 3", &|d| Delete(b(d, "y")), "  a = sin t"),
            ("diagram(t = 0..5)\n  a = 2\n  y = 0 + 0", &|d| Connect(b(d, "a"), b(d, "y")), "  a = 2\n  y = a + 0"),
        ] {
            if want.is_empty() { continue }
            assert_eq!(edit(text, op).as_deref(), Ok(want), "{text}");
        }
        assert!(edit(LOOP, |d| Connect(b(d, "y"), b(d, "1"))).is_err());
        assert!(edit("diagram(t = 0..5)\n  a = 2\n  y = int(a)", |d| Delete(b(d, "a"))).unwrap_err().contains("still used"));
    }
    /// The text of a block, for a double click
    #[test]
    fn places() {
        for (text, what, want) in [(LOOP, "Kp", "Kp"), (LOOP, "∫", "int(e)"), (LOOP, "y", "1/(s^2 + s + 1)"), (LOOP, "e", "1 - y"), (SWING, "0.3", "0.3"), (SWING, "sin", "sin x"), (SWING, "g", "g")] {
            let d = diagram(text).unwrap();
            let (l, h) = body(text);
            let (row, r) = Editor::new(&d, &l[h..], text).place(block(&d, what)).unwrap();
            assert_eq!(&l[h + row][r], want, "{what}");
        }
    }
    /// Everything that can be done to some diagrams: the text can be read after it, and the other lines are as before.
    #[test]
    fn whatever_is_done() {
        let mut done = 0;
        for text in [LOOP, SWING, "diagram(t = 0..5)\n  x' = 10 (y - x)\n  y' = x (28 - z) - y\n  z' = x y - 8/3*z\n  x(0) = 1", "diagram(t = 0..5)\n  a = sin(2 t)\n  y = -(a + 1)/2*int(a, 1) - (3 - a)\n  q = max(a, y)", "diagram(t = 0..3)\n  h'' = -9.81 - 0.1 h'\n  h(0) = 1\n  n' = 0\n  y = 2 h + n\n  when h < 0: h' = -0.8 h', n = n + 1", "diagram(t = 0..3)\n  e = 1 - y\n  every 0.2: u = 2 e + i\n  every 0.1: i = i + 0.1 e, m = 3\n  y = tf(1/(s + 1), u)\n  q = sample(2 y, 0.5) + tf(1/(z - 0.5), e, 0.1)"] {
            let d = diagram(text).unwrap();
            let (l, h) = body(text);
            let n = d.blocks.len();
            let mut ops: Vec<Op> = (0..TOOLS.len()).map(New).collect();
            for i in 0..n {
                ops.push(Delete(i));
                ops.push(After(1, i));
                ops.extend((0..n).map(|j| Connect(i, j)));
                for k in 0..d.blocks[i].inputs.len() { ops.push(Cut(i, k)); ops.extend((0..TOOLS.len()).map(|t| Insert(t, i, k))); ops.extend((0..n).map(|j| Join(j, i, k))) }
            }
            for op in ops {
                let mut e = Editor::new(&d, &l[h..], text);
                let Ok(()) = e.apply(op) else { continue };
                done += 1;
                let new = format!("{}\n{}", l[..h].join("\n"), e.lines.join("\n"));
                match diagram(&new) {
                    Ok(_) => {}
                    Err(m) => assert!(["no memory", "Cannot", "infinity", "work for Julia", "beginning", "with events"].iter().any(|w| m.contains(w)), "{op:?} on\n{text}\ngave\n{new}\n{m}"),
                }
            }
        }
        assert!(done > 500, "{done}");
    }
}
