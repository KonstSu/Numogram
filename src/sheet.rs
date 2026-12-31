//! The sheet: lines of text in, results out. Everything is worked out again on every change.
use crate::plot::{self, Plot, Range};
use crate::{
    diagram::{self, Diagram},
    eval::{self, No},
    julia,
    expr::{self, Ex, Names, Statement, Trouble, call, sym},
    maxima::{Answers, Reply, assumption, readable},
    money,
};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

#[derive(Clone, Debug, PartialEq)]
pub enum View {
    Empty,
    /// A number, with its unit; fits on the line of the input.
    Value(Ex),
    Plot(Rc<Plot>),
    /// Blocks and wires, and the course of the signals; stands below the last line of the body.
    Diagram(Rc<Diagram>, Rc<Plot>),
    /// Something to typeset below the input.
    Formula(Ex),
    /// Maxima is at work.
    Pending,
    Ask { question: String, text: String },
    /// `true`: likely unfinished typing, not worth a message at the cursor.
    Error(String, bool),
}
#[derive(Clone, Debug)]
pub struct Row {
    pub view: View,
    /// The input as a formula: what the line shows while the cursor is elsewhere.
    pub typed: Option<Ex>,
    /// The name that this line gives a meaning.
    pub defines: Option<String>,
    /// The result says nothing that the input does not say: R = 5 Ω
    pub plain: bool,
    /// The result alone, for the clipboard.
    pub result: Option<Ex>,
    pub approx: Option<Ex>,
    pub notes: Vec<String>,
    /// Question and answer that the result rests on, and how to say it.
    pub assumed: Vec<(String, String)>,
    /// A line of the body of a diagram; and whether an older picture may stay below it for now.
    pub within: bool,
    pub keeps: bool,
}
impl Row {
    fn new(view: View) -> Row {
        Row { view, typed: None, defines: None, plain: false, result: None, approx: None, notes: vec![], assumed: vec![], within: false, keeps: false }
    }
    pub fn text(&self) -> Option<String> {
        self.result.as_ref().map(Ex::text)
    }
}
#[derive(Clone)]
enum Def {
    Var(Ex),
    Fun(Vec<String>, Ex, Env),
    Diagram,
    /// Its value is still on the way, or it has none.
    Waiting,
    Broken,
}
type Env = Rc<HashMap<String, Def>>;
type External = Rc<HashMap<String, String>>;
struct Scope(Env, External);
/// The names inside a diagram: its signals before those of the sheet.
struct Within<'a>(&'a Scope, &'a [String]);
impl Names for Within<'_> {
    fn function(&self, n: &str) -> bool { diagram::OWN.contains(&n) || (!self.1.iter().any(|x| x == n) && self.0.function(n)) }
    fn variable(&self, n: &str) -> bool { self.1.iter().any(|x| x == n) || self.0.variable(n) }
    fn external(&self, n: &str) -> bool { self.0.external(n) }
}
impl Names for Scope {
    fn function(&self, n: &str) -> bool {
        matches!(self.0.get(n), Some(Def::Fun(..)))
    }
    fn variable(&self, n: &str) -> bool {
        self.0.get(n).is_some_and(|d| !matches!(d, Def::Fun(..)))
    }
    fn external(&self, n: &str) -> bool {
        self.1.contains_key(n)
    }
}

#[derive(Default)]
pub struct Sheet {
    pub digits: usize,
    pub answers: Answers,
    pub cache: HashMap<String, Reply>,
    /// Exchange rates of today, or why there are none.
    pub rates: money::Known,
    /// Functions of Maxima and the packages they need.
    pub external: External,
    /// Solved diagrams by all that went into them.
    pub solved: std::cell::RefCell<HashMap<String, Rc<Diagram>>>,
    /// Whether Julia can be asked, what it has to do for this text, and what it found.
    pub julia: julia::State,
    pub tasks: std::cell::RefCell<Vec<julia::Task>>,
    pub courses: HashMap<julia::Task, julia::Reply>,
}
enum Stop {
    Pending,
    Wrong(String),
}
struct Found {
    result: Ex,
    approx: Option<Ex>,
    notes: Vec<String>,
    asked: Vec<(String, String)>,
    /// Whether Maxima worked on it.
    cas: bool,
    question: Option<String>,
}

fn stopped(s: Stop) -> View {
    match s { Stop::Pending => View::Pending, Stop::Wrong(s) => View::Error(s, false) }
}
/// `name = diagram(…`: the name, and what stands behind the bracket.
pub fn header(code: &str) -> Option<(Option<&str>, &str)> {
    let (left, inside) = code.split_once("diagram(")?;
    let left = left.trim();
    if left.is_empty() { return Some((None, inside)) }
    let name = left.strip_suffix(":=").or_else(|| left.strip_suffix(['=', ':', '≔']))?.trim();
    (!name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_')).then_some((Some(name), inside))
}
/// The body of a diagram goes on as long as its lines are indented.
pub fn in_body(line: &str) -> bool {
    line.starts_with([' ', '\t']) && !line.trim().is_empty()
}
/// A line without its remark.
pub fn code(line: &str) -> &str {
    line[..remark(line).unwrap_or(line.len())].trim()
}
/// Where the remark of a line begins.
pub fn remark(line: &str) -> Option<usize> {
    line.find('#').into_iter().chain(line.find("//")).min()
}
impl Sheet {
    /// Results of all lines, and what to ask Maxima.
    pub fn run(&self, text: &str) -> (Vec<Row>, Vec<String>) {
        money::begin(text.split('\n').map(code), &self.rates);
        let mut env: Env = Rc::new(HashMap::new());
        let mut wanted = vec![];
        let lines: Vec<&str> = text.split('\n').collect();
        let mut rows = vec![];
        let mut solved = HashMap::new();
        self.tasks.borrow_mut().clear();
        while rows.len() < lines.len() {
            let at = rows.len();
            if let Some((name, inside)) = header(code(lines[at])) {
                let body = lines[at + 1..].iter().take_while(|l| in_body(l)).count();
                rows.extend(self.diagram(name, inside, &lines[at + 1..at + 1 + body], &mut env, &mut solved));
            } else {
                rows.push(self.line(lines[at], &mut env, &mut wanted));
            }
        }
        *self.solved.borrow_mut() = solved;
        (rows, wanted)
    }
    pub fn learn(&mut self, query: String, reply: Reply) {
        self.cache.insert(query, reply);
    }
    /// A new answer, or none, to a question of Maxima.
    pub fn answer(&mut self, question: &str, answer: Option<&str>) {
        match answer {
            Some(a) => drop(self.answers.insert(question.into(), a.into())),
            None => drop(self.answers.remove(question)),
        }
        self.cache.retain(|_, r| match r {
            Reply::Ask(q) => q != question,
            Reply::Done { asked, .. } => !asked.contains_key(question),
            Reply::Failed(_) => true,
        });
    }

    fn line(&self, line: &str, env: &mut Env, wanted: &mut Vec<String>) -> Row {
        let code = code(line);
        if code.is_empty() { return Row::new(View::Empty) }
        let parsed = expr::parse(code, &Scope(env.clone(), self.external.clone()));
        let (typed, defines) = match &parsed {
            Ok(p) => match &p.what {
                Statement::Expr(e) => (Some(e.clone()), None),
                Statement::Var(n, e) => (Some(call("define", vec![sym(n.as_str()), e.clone()])), Some(n.clone())),
                Statement::Fun(n, a, e) => (Some(call("define", vec![call(n, a.iter().map(|a| sym(a.as_str())).collect()), e.clone()])), Some(n.clone())),
            },
            Err(_) => (None, None),
        };
        let input = parsed.as_ref().ok().map(|p| match &p.what { Statement::Expr(e) | Statement::Var(_, e) | Statement::Fun(_, _, e) => e.text() });
        let asked = wanted.len();
        let mut row = self.parsed(code, parsed, env, wanted);
        if money::missed() {
            // Without the rates nothing here counts, whatever came out.
            wanted.truncate(asked);
            let (view, def) = match &self.rates { Some(Err(e)) => (View::Error(e.clone(), false), Def::Broken), _ => (View::Pending, Def::Waiting) };
            if let Some(n) = &defines { Rc::make_mut(env).insert(n.clone(), def); }
            return Row { typed, defines, ..Row::new(view) };
        }
        row.plain = row.approx.is_none() && row.notes.is_empty() && row.result.as_ref().is_some_and(|r| Some(r.text()) == input);
        Row { typed, defines, ..row }
    }
    fn parsed(&self, code: &str, parsed: Result<expr::Parsed, Trouble>, env: &mut Env, wanted: &mut Vec<String>) -> Row {
        let p = match parsed {
            Ok(p) => p,
            Err(t) => {
                // The name keeps its old value nowhere: lines below must not go on with it.
                if let Some((name, _)) = code.split_once('=') && name.trim().chars().all(|c| c.is_alphanumeric() || c == '_') {
                    Rc::make_mut(env).insert(name.trim().into(), Def::Broken);
                }
                return Row::new(match t {
                    Trouble::Unfinished => View::Error("This is not finished".into(), true),
                    Trouble::Wrong(s) => View::Error(s, false),
                });
            }
        };
        let (name, params, ex) = match p.what {
            Statement::Expr(e) => (None, None, e),
            Statement::Var(n, e) => (Some(n), None, e),
            Statement::Fun(n, a, e) => (Some(n), Some(a), e),
        };
        if let Ex::Call(n, a) = &ex && &**n == "plot" {
            if let Some(n) = name {
                Rc::make_mut(env).insert(n, Def::Broken);
                return Row::new(View::Error("A plot has no value: write it without a name".into(), false));
            }
            return match self.plot(a, env, wanted) {
                Ok(p) => Row { notes: p.curves.iter().all(|c| p.trace_is_empty(c)).then(|| "Nothing to draw in this range".into()).into_iter().collect(), ..Row::new(View::Plot(Rc::new(p))) },
                Err(Stop::Pending) => Row::new(View::Pending),
                Err(Stop::Wrong(s)) => Row::new(View::Error(s, p.unclosed)),
            };
        }
        if ex.any(&|e| matches!(e, Ex::Call(n, _) if &**n == "plot")) { return Row::new(View::Error("A plot stands alone on its line".into(), false)) }
        if ex.any(&|e| matches!(e, Ex::Call(n, _) if &**n == "range")) { return Row::new(View::Error("A range belongs into int, sum or brackets: (1..5)".into(), false)) }
        let bound = params.clone().unwrap_or_default();
        let alone = name.is_none() && matches!(&ex, Ex::Sym(_));
        let solve_it = match (&name, &ex) {
            // x^2 = 4 on its own is a question
            (None, Ex::Eq(..)) => {
                let free: Vec<Rc<str>> = self.resolve(&ex, env, &bound, &mut vec![]).map(|e| e.free().into_iter().collect()).unwrap_or_default();
                match &free[..] {
                    [x] => Some(call("solve", vec![ex.clone(), sym(x.clone())])),
                    _ => return Row::new(View::Error("An equation: use solve(…, x)".into(), false)),
                }
            }
            _ => None,
        };
        let asked = solve_it.as_ref().unwrap_or(&ex);
        // `-> decimal` is about the look of the answer, not a function to work out.
        let (asked, decimal) = match asked { Ex::Call(n, a) if &**n == "decimal" && a.len() == 1 => (&a[0], true), e => (e, false) };
        let cas_typed = asked.any(&|e| matches!(e, Ex::Call(n, _) if expr::symbolic(n)));
        if p.unclosed && cas_typed { return Row::new(View::Error("A bracket is open".into(), true)) }

        let found = self.resolve(asked, env, &bound, &mut vec![]).and_then(|r| self.work(&r, wanted, params.is_some()).map(|f| (r, f)));
        let (resolved, found) = match found {
            Ok((r, mut f)) => {
                if decimal && let Some(a) = f.approx.take() { f.result = a }
                (r, f)
            }
            Err(stop) => {
                if let Some(n) = name { Rc::make_mut(env).insert(n, if matches!(stop, Stop::Pending) { Def::Waiting } else { Def::Broken }); }
                return Row::new(match stop { Stop::Pending => View::Pending, Stop::Wrong(s) => View::Error(s, false) });
            }
        };
        if let Some(q) = found.question {
            if let Some(n) = name { Rc::make_mut(env).insert(n, Def::Waiting); }
            return Row::new(View::Ask { text: readable(&q), question: q });
        }
        // What the name stands for in the lines below.
        let kept = match &found.result {
            r if found.cas => r.clone(),
            _ => match eval::eval(&resolved) {
                Ok(q) => Ex::Val(Rc::new(q), Rc::new(strip(&resolved))),
                Err(_) => resolved.clone(),
            },
        };
        let mut notes = found.notes;
        if money::used() && let Some(Ok(r)) = &self.rates && exchanges(&resolved) { notes.push(format!("rates of {}, currency-api", r.date)) }
        for h in &p.hidden {
            let long = crate::units::long_name(h);
            notes.push(if long.is_empty() || long == h { format!("{h} is your variable here, not the unit") } else { format!("{h} is your variable here. The unit: {long}") });
        }
        if p.doubtful { notes.push(format!("Read as {}", ex.text())) }
        if let Some(params) = params {
            let n = name.unwrap();
            let captured = env.clone();
            let show = found.cas && cas_typed;
            Rc::make_mut(env).insert(n, Def::Fun(params, if show { found.result.clone() } else { ex }, captured));
            let mut row = Row::new(if show { View::Formula(found.result.clone()) } else { View::Empty });
            row.result = show.then_some(found.result);
            row.notes = notes;
            row.assumed = found.asked;
            return row;
        }
        Rc::make_mut(env).insert("ans".into(), Def::Var(kept.clone()));
        if let Some(n) = name { Rc::make_mut(env).insert(n, Def::Var(kept)); }

        let view = if !found.cas {
            View::Value(found.result.clone())
        } else if alone && found.result == ex {
            View::Error(format!("{} has no value", ex.text()), true)
        } else {
            View::Formula(found.result.clone())
        };
        Row { view, typed: None, defines: None, plain: false, result: Some(found.result), approx: found.approx, notes, assumed: found.asked, within: false, keeps: false }
    }

    /// `loop = diagram(t = 0..20 s)` and the lines of its body.
    fn diagram(&self, name: Option<&str>, inside: &str, body: &[&str], env: &mut Env, solved: &mut HashMap<String, Rc<Diagram>>) -> Vec<Row> {
        let mut rows: Vec<Row> = std::iter::once(false).chain(body.iter().map(|_| true)).map(|within| Row { within, ..Row::new(View::Empty) }).collect();
        if let Some(n) = name { Rc::make_mut(env).insert(n.into(), Def::Diagram); }
        let last = body.iter().rposition(|l| !code(l).is_empty()).map_or(0, |i| i + 1);
        let outcome = self.worked_out(name, inside, body, env, solved, &mut rows);
        if money::missed() {
            rows[last].view = match &self.rates { Some(Err(e)) => View::Error(e.clone(), false), _ => View::Pending };
        } else {
            match outcome {
                Ok((d, p)) => {
                    if let Some(t) = d.stops() {
                        let u = p.unit(0, &p.window);
                        rows[last].notes.push(format!("Runs off to infinity at {} = {}", d.time, format!("{} {}", plot::readable(t / u.factor, (d.span.1 - d.span.0) / u.factor / 1000.0), u.name).trim_end()));
                    }
                    for (t, x) in d.rests() {
                        let u = p.unit(0, &p.window);
                        rows[last].notes.push(format!("{x} rests from {} = {}: its events would follow without end", d.time, format!("{} {}", plot::readable(t / u.factor, (d.span.1 - d.span.0) / u.factor / 1000.0), u.name).trim_end()));
                    }
                    rows[last].view = View::Diagram(d, p);
                }
                Err((at, View::Error(s, soft))) => rows[at].view = View::Error(diagram::plainly(&s), soft),
                Err((at, view)) => rows[at].view = view,
            }
        }
        rows[last].keeps = !matches!(rows[last].view, View::Diagram(..));
        rows
    }
    #[allow(clippy::type_complexity)]
    fn worked_out(&self, name: Option<&str>, inside: &str, body: &[&str], env: &Env, solved: &mut HashMap<String, Rc<Diagram>>, rows: &mut [Row]) -> Result<(Rc<Diagram>, Rc<Plot>), (usize, View)> {
        let scope = Scope(env.clone(), self.external.clone());
        let fault = |at: usize, s: String| (at, View::Error(s, false));
        let form = || fault(0, "Write diagram(t = 0..20), or diagram((y, u), t = 0..20 s)".into());
        let trouble = |at: usize, t: Trouble| (at, match t { Trouble::Unfinished => View::Error("This is not finished".into(), true), Trouble::Wrong(s) => View::Error(s, false) });
        // Its arguments have the form of those of a plot; the curves may be left out.
        let inside = &diagram::readable(inside);
        let read = |s: String| -> Result<(Vec<Ex>, bool), Trouble> {
            let p = expr::parse(&s, &scope)?;
            match p.what { Statement::Expr(Ex::Call(n, a)) if &*n == "plot" => Ok((a, p.unclosed)), _ => Err(Trouble::Unfinished) }
        };
        let (args, wish, unclosed) = match read(format!("plot(0, {inside}")) {
            Ok((a, u)) if a.len() == 2 && matches!(&a[1], Ex::Eq(..)) => (a, false, u),
            Err(Trouble::Unfinished) => return Err(trouble(0, Trouble::Unfinished)),
            _ => read(format!("plot({inside}")).map(|(a, u)| (a, true, u)).map_err(|t| trouble(0, t))?,
        };
        let head = diagram::pretty(&call("diagram", args[usize::from(!wish)..].to_vec()), "t");
        rows[0].typed = Some(match name { Some(n) => call("define", vec![sym(n), head]), None => head });
        if unclosed { return Err((0, View::Error("A bracket is open".into(), true))) }
        let asked = plot::asked(&args).map_err(|_| form())?;
        let (Some(time), Some((from, to)), None) = (asked.x, asked.xs, asked.ys) else { return Err(form()) };
        let wish: Vec<String> = if wish { asked.curves.iter().map(Ex::text).collect() } else { vec![] };
        let bound_of = |e: &Ex| -> Result<eval::Quantity, (usize, View)> {
            let e = self.resolve(e, env, &[], &mut vec![]).map_err(|s| (0, stopped(s)))?;
            eval::eval(&e).map_err(|e| fault(0, plot::said(e)))
        };
        let asked = diagram::Asked { from: bound_of(&from)?, to: bound_of(&to)?, time };

        // Names first: a line may use what stands below it.
        let (mut split, mut whens) = (vec![], vec![]);
        let mut first = None;
        for (i, l) in body.iter().enumerate() {
            let c = code(l);
            if c.is_empty() { continue }
            if diagram::is_when(c) {
                match diagram::when(c) { Ok(w) => whens.push((i + 1, w)), Err(e) => { first.get_or_insert((i + 1, View::Error(e, true))); } }
                continue;
            }
            match diagram::split(c) {
                Ok((left, right)) => split.push((i + 1, left, right)),
                Err(e) => { first.get_or_insert((i + 1, View::Error(e, true))); }
            }
        }
        if split.is_empty() && whens.is_empty() { return Err(first.unwrap_or((0, View::Error("Its signals stand below, each line indented: y = int(1 - y)".into(), true)))) }
        let mut own = diagram::names(&split.iter().map(|s| s.1.clone()).collect::<Vec<_>>());
        for (l, _) in whens.iter().flat_map(|w| &w.1.sets) { if let diagram::Left::Signal(x) = l && !own.contains(x) { own.push(x.clone()) } }
        let mut bound = own.clone();
        bound.extend([asked.time.clone(), "s".into()]);
        let own_s = own.iter().any(|x| x == "s");
        let shown = |e: &Ex| if own_s { e.clone() } else { diagram::seconds(e) };
        // Only where nothing else is called so
        if !scope.variable("z") { bound.push("z".into()) }
        let names = Within(&scope, &bound);
        let read = {
            let (env, external, bound) = (env.clone(), self.external.clone(), bound.clone());
            diagram::Reader(Rc::new(move |s: &str, more: &[String]| {
                let all = [&bound[..], more].concat();
                match expr::parse(&diagram::readable(s), &Within(&Scope(env.clone(), external.clone()), &all)) {
                    Ok(expr::Parsed { what: Statement::Expr(e), unclosed: false, .. }) => Some(e),
                    _ => None,
                }
            }))
        };
        let mut lines = vec![];
        for (at, left, right) in split {
            let e = match expr::parse(&right, &names) {
                Ok(p) if p.unclosed => Err((at, View::Error("A bracket is open".into(), true))),
                Ok(expr::Parsed { what: Statement::Expr(e), doubtful, .. }) => {
                    if doubtful { rows[at].notes.push(format!("Read as {}", diagram::pretty(&e, &asked.time).text())) }
                    Ok(e)
                }
                Ok(_) => Err(fault(at, "Only one = in a line".into())),
                Err(t) => Err(trouble(at, t)),
            };
            match e {
                Ok(e) => {
                    if let diagram::Left::Signal(x) | diagram::Left::Rate(x, _) = &left { rows[at].defines = Some(x.clone()) }
                    rows[at].typed = Some(diagram::typed(&left, &shown(&e), &asked.time));
                    match self.resolve(&e, env, &bound, &mut vec![]) {
                        Ok(right) => lines.push(diagram::Line { at, left, typed: e, right }),
                        Err(s) => { first.get_or_insert((at, stopped(s))); }
                    }
                }
                Err(e) => { first.get_or_insert(e); }
            }
        }
        let mut events = vec![];
        for (at, w) in whens {
            let read = |s: &String| match expr::parse(s, &names) {
                Ok(expr::Parsed { what: Statement::Expr(e), unclosed: false, .. }) => Ok(e),
                Ok(_) => Err((at, View::Error("This is not finished".into(), true))),
                Err(t) => Err(trouble(at, t)),
            };
            let all: Result<Vec<Ex>, _> = [&w.left, &w.right].into_iter().chain(w.sets.iter().map(|s| &s.1)).map(read).collect();
            match all {
                Ok(all) => {
                    rows[at].typed = Some(diagram::typed_when(&w, &all.iter().map(shown).collect::<Vec<_>>(), &asked.time));
                    match all.iter().map(|e| self.resolve(e, env, &bound, &mut vec![])).collect::<Result<Vec<_>, _>>() {
                        Ok(parts) => events.push(diagram::Event { at, sign: w.sign, parts, typed: all, targets: w.sets.into_iter().map(|s| s.0).collect() }),
                        Err(s) => { first.get_or_insert((at, stopped(s))); }
                    }
                }
                Err(e) => { first.get_or_insert(e); }
            }
        }
        if let Some(e) = first { return Err(e) }
        let whens: String = events.iter().map(|e| format!("{}{}{:?}{:?};", e.at, e.sign, e.parts, e.targets)).collect();
        let key = format!("{}{:?}{:?}{whens}{}", asked.time, asked.from, asked.to, lines.iter().map(|l| format!("{:?}{:?}{:?}\n", l.left, l.typed, l.right)).collect::<String>());
        let known = self.solved.borrow().get(&key).cloned();
        let d = match known {
            Some(d) => d,
            None => Rc::new(diagram::make(&asked, &lines, &events, read, &|t| self.courses.get(t).cloned()).map_err(|h| match h {
                diagram::Halt::Wrong(at, s) => fault(at, s),
                diagram::Halt::Julia(at, task) => (at, self.for_julia(task)),
            })?),
        };
        if d.by_julia { rows[lines.last().map_or(0, |l| l.at)].notes.push("solved by Julia".into()) }
        solved.insert(key, d.clone());
        let which = d.chosen(&wish).map_err(|e| fault(0, e))?;
        let p = Rc::new(plot::signals(&d, &which));
        Ok((d, p))
    }
    /// What stands below a diagram until Julia has solved it.
    fn for_julia(&self, task: julia::Task) -> View {
        const WHY: &str = "Parts of this system are far faster than others: work for Julia";
        match &self.julia {
            julia::State::Missing => View::Error(format!("{WHY}, which is not installed (julialang.org)"), false),
            julia::State::Bare => View::Ask { question: julia::SET_UP.into(), text: "A stiff system: work for Julia. Its solver is set up once, that can take minutes".into() },
            julia::State::Failed(e) => View::Ask { question: julia::SET_UP.into(), text: e.chars().take(90).collect() },
            julia::State::SettingUp => View::Pending,
            julia::State::Ready => { self.tasks.borrow_mut().push(task); View::Pending }
        }
    }
    fn plot(&self, a: &[Ex], env: &Env, wanted: &mut Vec<String>) -> Result<Plot, Stop> {
        let asked = plot::asked(a).map_err(Stop::Wrong)?;
        let x = match asked.x {
            Some(x) => x,
            None => {
                // plot(sin(t)): only one name can be meant
                let mut free = std::collections::BTreeSet::new();
                for c in &asked.curves { free.extend(self.resolve(c, env, &[], &mut vec![])?.free()) }
                if free.len() > 1 { return Err(Stop::Wrong("Write plot(f, x = a..b)".into())) }
                free.pop_first().map_or("x".into(), |x| x.to_string())
            }
        };
        let bound = [x.clone()];
        let mut curves = vec![];
        let mut waits = false;
        for c in asked.curves {
            let mut e = self.resolve(&c, env, &bound, &mut vec![])?;
            // diff, int and the like: Maxima finds the formula, then it is drawn.
            if e.any(&|e| matches!(e, Ex::Call(n, _) if expr::symbolic(n))) {
                match self.work(&e, wanted, false) {
                    Ok(f) if f.question.is_some() => return Err(Stop::Wrong("Maxima has a question about this: work it out on a line of its own first".into())),
                    Ok(f) => e = f.result,
                    Err(Stop::Pending) => { waits = true; continue }
                    Err(s) => return Err(s),
                }
            }
            curves.push((c, e));
        }
        if waits { return Err(Stop::Pending) }
        let range = |r: Option<(Ex, Ex)>| -> Result<Option<Range>, Stop> {
            let Some((a, b)) = r else { return Ok(None) };
            let mut v = vec![];
            for e in [&a, &b] {
                v.push(eval::eval(&self.resolve(e, env, &[], &mut vec![])?).map_err(|e| Stop::Wrong(match e { No::Wrong(s) => s, No::NotReal => "A range needs real numbers".into() }))?);
            }
            let to = v.pop().unwrap();
            Ok(Some(Range(v.pop().unwrap(), to, Ex::List(vec![a, b]))))
        };
        plot::make(&x, curves, range(asked.xs)?, range(asked.ys)?).map_err(Stop::Wrong)
    }

    /// Puts values in the place of names. What stays is a unit, a number or a free name.
    fn resolve(&self, e: &Ex, env: &Env, bound: &[String], within: &mut Vec<String>) -> Result<Ex, Stop> {
        let mut stop = None;
        let r = self.resolved(e, env, bound, within, &mut stop);
        match stop { Some(s) => Err(s), None => Ok(r) }
    }
    fn resolved(&self, e: &Ex, env: &Env, bound: &[String], within: &mut Vec<String>, stop: &mut Option<Stop>) -> Ex {
        if stop.is_some() { return e.clone() }
        match e {
            Ex::Sym(s) if !bound.iter().any(|b| **b == **s) && !within.iter().any(|w| **w == **s) => match env.get(&**s) {
                Some(Def::Var(v @ Ex::Val(..))) => v.clone(),
                Some(Def::Var(v)) => {
                    // y = x^2 above x = 3: the later value counts, but x = x + 1 must end.
                    within.push(s.to_string());
                    let r = self.resolved(v, env, bound, within, stop);
                    within.pop();
                    r
                }
                Some(Def::Waiting) => { *stop = Some(Stop::Pending); e.clone() }
                Some(Def::Broken) => { *stop = Some(Stop::Wrong(format!("{s} has an error above"))); e.clone() }
                Some(Def::Diagram) => { *stop = Some(Stop::Wrong(format!("{s} is a diagram, not a value"))); e.clone() }
                Some(Def::Fun(..)) => { *stop = Some(Stop::Wrong(format!("{s} is a function: {s}(…)"))); e.clone() }
                None => match s.rsplit_once('_') {
                    // s_1: the first of s
                    Some((base, n)) if n.parse::<u32>().is_ok() && matches!(env.get(base), Some(Def::Var(Ex::List(_) | Ex::Call(..)) | Def::Waiting | Def::Broken)) => self.part(base, &[expr::num(n)], env, bound, within, stop),
                    _ => constant(s).unwrap_or_else(|| e.clone()),
                },
            },
            // EUR -> RUB asks for the rate itself
            Ex::Conv(a, u) if let Ex::Sym(s) = &**a && money::code(s).is_some() && !env.contains_key(&**s) && !bound.iter().any(|b| **b == **s) => Ex::Conv(Rc::new(Ex::Unit(s.clone())), u.clone()),
            Ex::Call(n, args) if &**n == "index" && matches!(args.first(), Some(Ex::Sym(_))) => {
                let Ex::Sym(s) = &args[0] else { unreachable!() };
                let at: Vec<Ex> = args[1..].iter().map(|a| self.resolved(a, env, bound, within, stop)).collect();
                if stop.is_some() { e.clone() } else { self.part(s, &at, env, bound, within, stop) }
            }
            Ex::Call(n, args) => match env.get(&**n) {
                Some(Def::Fun(params, body, theirs)) => {
                    if params.len() != args.len() {
                        *stop = Some(Stop::Wrong(format!("{n} takes {} value{}", params.len(), if params.len() == 1 { "" } else { "s" })));
                        return e.clone();
                    }
                    let mut inner = (**theirs).clone();
                    for (p, a) in params.iter().zip(args) {
                        let a = self.resolved(a, env, bound, within, stop);
                        let a = match eval::eval(&a) { Ok(q) if a.size(300) > 300 => Ex::Val(Rc::new(q), Rc::new(a)), _ => a };
                        inner.insert(p.clone(), Def::Var(Ex::List(vec![a])));
                    }
                    let r = self.resolved(body, &Rc::new(inner), &[], &mut vec![], stop);
                    // A list of one marks a value from outside, whose names must not be looked up again.
                    unwrap(&r)
                }
                _ => {
                    let mut own = bound.to_vec();
                    if expr::binds(n) {
                        let mut names = args.get(1).map(names_in).unwrap_or_default();
                        if expr::third_is_a_name(n) { names.extend(args.get(2).map(names_in).unwrap_or_default()) }
                        own.extend(names);
                    }
                    e.map(&mut |a| self.resolved(a, env, &own, within, stop))
                }
            },
            Ex::List(_) if within.last().is_some_and(|w| matches!(env.get(w), Some(Def::Var(Ex::List(l))) if l.len() == 1)) => e.clone(),
            _ => e.map(&mut |a| self.resolved(a, env, bound, within, stop)),
        }
    }

    /// `s[1]`, `M[1, 2]`: a part of a list or matrix; of a solution x = 2 its value.
    fn part(&self, name: &str, at: &[Ex], env: &Env, bound: &[String], within: &mut Vec<String>, stop: &mut Option<Stop>) -> Ex {
        let none = Ex::List(vec![]);
        let mut e = match env.get(name) {
            Some(Def::Var(v)) => v.clone(),
            Some(Def::Waiting) => { *stop = Some(Stop::Pending); return none }
            Some(Def::Broken) => { *stop = Some(Stop::Wrong(format!("{name} has an error above"))); return none }
            _ => { *stop = Some(Stop::Wrong(format!("{name} has no parts"))); return none }
        };
        if let Ex::Val(_, x) = &e { e = (**x).clone() }
        for a in at {
            let n = eval::eval(a).ok().and_then(|q| crate::num::to_i64(&q.v));
            let parts = match &e { Ex::List(l) => l, Ex::Call(n, l) if &**n == "matrix" => l, _ => { *stop = Some(Stop::Wrong(format!("{name} has no parts"))); return none } };
            let Some(p) = n.filter(|n| *n > 0).and_then(|n| parts.get(n as usize - 1)) else {
                *stop = Some(Stop::Wrong(format!("{name} has {} part{}, counted from 1", parts.len(), if parts.len() == 1 { "" } else { "s" })));
                return none;
            };
            e = p.clone();
            // A vector has rows of one.
            if at.len() == 1 && let Ex::List(l) = &e && let [one] = &l[..] { e = one.clone() }
        }
        if let Ex::Eq(_, v) = &e { e = (**v).clone() }
        within.push(name.into());
        let r = self.resolved(&e, env, bound, within, stop);
        within.pop();
        r
    }

    fn work(&self, e: &Ex, wanted: &mut Vec<String>, quiet: bool) -> Result<Found, Stop> {
        if e.size(20_000) >= 20_000 { return Err(Stop::Wrong("This expression is too large".into())) }
        let symbolic = !e.free().is_empty() || e.any(&|e| matches!(e, Ex::Call(n, _) if expr::symbolic(n)) || matches!(e, Ex::List(_)));
        if !symbolic {
            let to_radix = match e { Ex::Conv(_, t) => match &**t { Ex::Sym(s) => Some(s.clone()), _ => None }, _ => None };
            let value = eval::eval(e).and_then(|q| match &to_radix { Some(t) => eval::radix(&q, t), None => Ok(eval::show(&q, self.digits_of(&q, e))) });
            match value {
                Ok(result) => return Ok(Found { result, approx: None, notes: vec![], asked: vec![], cas: false, question: None }),
                Err(No::Wrong(s)) => return Err(Stop::Wrong(s)),
                Err(No::NotReal) => {}
            }
        } else if quiet && !e.any(&|e| matches!(e, Ex::Call(n, _) if expr::symbolic(n))) {
            // A function definition without work for Maxima.
            return Ok(Found { result: e.clone(), approx: None, notes: vec![], asked: vec![], cas: true, question: None });
        }
        let target = match e { Ex::Conv(_, u) => Some(u.clone()), _ => None };
        let mut query = e.maxima();
        let mut packages: Vec<&String> = vec![];
        e.each(&mut |e| if let Ex::Call(n, _) = e && let Some(p) = self.external.get(n.trim_end_matches("_p")) && !p.is_empty() && !packages.contains(&p) { packages.push(p) });
        for p in packages { query = format!("(cc_load(\"{p}\"),{query})") }
        wanted.push(query.clone());
        match self.cache.get(&query) {
            None => Err(Stop::Pending),
            Some(Reply::Failed(s)) => Err(Stop::Wrong(s.clone())),
            Some(Reply::Ask(q)) => Ok(Found { result: e.clone(), approx: None, notes: vec![], asked: vec![], cas: true, question: Some(q.clone()) }),
            Some(Reply::Done { result, approx, notes, asked }) => {
                let asked = asked.iter().map(|(q, a)| (q.clone(), assumption(q, a))).collect();
                let mut notes = notes.clone();
                if ["ind", "und"].contains(&&**result) { return Err(Stop::Wrong("The limit does not exist".into())) }
                if result == "infinity" { notes.push("The sign depends on the side: add right or left".into()) }
                if result == "all" { return Err(Stop::Wrong("Every value is a solution".into())) }
                if result == "[]" { return Err(Stop::Wrong("There is no solution".into())) }
                let Some(mut r) = expr::parse_maxima(result).map(|r| tidy(&r, self.digits)) else {
                    return Ok(Found { result: sym(result.replace("v_", "")), approx: None, notes, asked, cas: true, question: None });
                };
                let mut only = false;
                match &r {
                    Ex::Call(n, a) if &**n == "cc_only" => { only = true; r = self.numbers(&a[0]).unwrap_or(a[0].clone()) }
                    Ex::Call(n, a) if &**n == "cc_differs" => {
                        notes.push(format!("Check this: a numeric integral gives {}", self.numbers(&a[1]).map_or(a[1].text(), |x| x.text())));
                        r = a[0].clone();
                    }
                    _ => {}
                }
                if only { notes.push("Numeric result".into()) }
                // A plain quantity in the end: show it as one.
                if r.free().is_empty() && r.any(&|e| matches!(e, Ex::Unit(_))) && let Err(No::Wrong(s)) = eval::eval(&r) && s.starts_with("Cannot ") { return Err(Stop::Wrong(s)) }
                if r.free().is_empty() && r.any(&|e| matches!(e, Ex::Unit(_))) && let Ok(q) = eval::eval(&match target { Some(u) => Ex::Conv(Rc::new(r.clone()), u), None => r.clone() }) {
                    return Ok(Found { result: eval::show(&q, self.digits), approx: None, notes, asked, cas: true, question: None });
                }
                // One solution of several equations.
                if let Ex::List(l) = &r && let [Ex::List(only)] = &l[..] { r = Ex::List(only.clone()) }
                let theirs = expr::parse_maxima(approx).filter(|_| !approx.is_empty()).map(|a| self.numbers(&a).unwrap_or(a));
                let mut about = if only { None } else { theirs.filter(|a| a.free().is_subset(&r.free())).or_else(|| self.numbers(&r)) };
                if about.is_some() && r.any(&|e| matches!(e, Ex::Unit(_))) { r = about.take().unwrap() }
                if query.contains("/10^") && !matches!(r, Ex::List(_) | Ex::Eq(..)) && about.is_some() {
                    // Typed with decimals: 0.75 x² and not 3/4 x².
                    r = about.take().unwrap();
                }
                Ok(Found { approx: about.filter(|a| *a != r), result: r, notes, asked, cas: true, question: None })
            }
        }
    }
    /// An exchanged amount is not known to twelve digits: cents, or six digits of a small one.
    fn digits_of(&self, q: &eval::Quantity, e: &Ex) -> usize {
        if q.dim != crate::units::MONEY || !exchanges(e) { return self.digits }
        let v = q.shown.as_ref().map_or(q.v.clone(), |s| crate::num::div(&q.v, &s.factor));
        let whole = crate::num::decimal(&v, 6).2 + 1;
        self.digits.min(if whole >= 2 { whole as usize + 2 } else { 6 })
    }
    /// The same with every part that has a value as a decimal number; None if nothing has.
    fn numbers(&self, e: &Ex) -> Option<Ex> {
        match e {
            Ex::Call(n, l) if &**n == "matrix" => {
                let new: Vec<_> = l.iter().map(|e| self.numbers(e)).collect();
                new.iter().any(Option::is_some).then(|| Ex::Call(n.clone(), new.into_iter().zip(l).map(|(n, o)| n.unwrap_or(o.clone())).collect()))
            }
            Ex::List(l) => {
                let new: Vec<_> = l.iter().map(|e| self.numbers(e)).collect();
                new.iter().any(Option::is_some).then(|| Ex::List(new.into_iter().zip(l).map(|(n, o)| n.unwrap_or(o.clone())).collect()))
            }
            Ex::Eq(a, b) => Some(Ex::Eq(a.clone(), Rc::new(self.numbers(b)?))),
            _ => {
                if e.free().is_empty() && let Ok(q) = eval::eval(e) { return Some(eval::show(&q, self.digits)) }
                // 1.4142135623730951 i: the parts that are numbers, rounded
                let has_float = e.any(&|e| matches!(e, Ex::Num(n) if n.contains(['.', 'e'])));
                has_float.then(|| self.rounded(e))
            }
        }
    }
    fn rounded(&self, e: &Ex) -> Ex {
        let zero = |e: &Ex| matches!(e, Ex::Num(n) if &**n == "0");
        let one = |e: &Ex| matches!(e, Ex::Num(n) if &**n == "1");
        match e {
            Ex::Num(n) if n.contains(['.', 'e']) => {
                let v = crate::num::parse(n);
                // Maxima works with 16 digits here.
                eval::number(&v, self.digits.min(14))
            }
            Ex::Mul(a, b) => {
                let (a, b) = (self.rounded(a), self.rounded(b));
                if one(&a) { b } else if zero(&a) || zero(&b) { expr::num("0") } else { Ex::Mul(a.into(), b.into()) }
            }
            Ex::Add(a, b) => {
                let (a, b) = (self.rounded(a), self.rounded(b));
                if zero(&a) { b } else if zero(&b) { a } else if let Some(b) = opposite(&b) { Ex::Sub(a.into(), b.into()) } else { Ex::Add(a.into(), b.into()) }
            }
            e => e.map(&mut |a| self.rounded(a)),
        }
    }
    pub fn forget_unused(&mut self, used: &HashSet<String>) {
        self.cache.retain(|q, _| used.contains(q));
    }
}
thread_local!(static CONSTANTS: std::cell::RefCell<HashMap<&'static str, Ex>> = std::cell::RefCell::default());
/// The value of a constant, worked out once.
pub fn constant(name: &str) -> Option<Ex> {
    let (name, text) = crate::catalog::constant(name)?;
    if let Some(e) = CONSTANTS.with(|c| c.borrow().get(name).cloned()) { return Some(e) }
    let Statement::Expr(e) = expr::parse(text.trim_start_matches('='), &Scope(Default::default(), Default::default())).ok()?.what else { return None };
    fn inside(e: &Ex) -> Ex {
        match e { Ex::Sym(s) => constant(s).unwrap_or_else(|| e.clone()), e => e.map(&mut inside) }
    }
    let e = inside(&e);
    let mut q = eval::eval(&e).ok()?;
    // The unit in which it is known, but not for a formula.
    if text.starts_with('=') { q.shown = None } else if let Some((_, unit)) = e.literal() && let Ok(u) = eval::eval(&unit) {
        q.shown = Some(eval::Shown { label: Rc::new(unit), factor: u.v, offset: None });
    }
    let v = Ex::Val(Rc::new(q), Rc::new(e));
    CONSTANTS.with(|c| c.borrow_mut().insert(name, v.clone()));
    Some(v)
}
/// Whether more than one currency is in it.
fn exchanges(e: &Ex) -> bool {
    let mut all = Default::default();
    money::inside(e, &mut all);
    all.len() > 1
}
fn names_in(e: &Ex) -> Vec<String> {
    match e {
        Ex::Sym(s) => vec![s.to_string()],
        e => e.parts().into_iter().flat_map(names_in).collect(),
    }
}
fn unwrap(e: &Ex) -> Ex {
    match e {
        Ex::List(l) if l.len() == 1 => l[0].clone(),
        e => e.map(&mut unwrap),
    }
}
/// The wish for a unit is over once the value is computed.
fn strip(e: &Ex) -> Ex {
    match e {
        Ex::Conv(a, _) => strip(a),
        e => e.clone(),
    }
}
/// The part behind a minus sign in front.
fn opposite(e: &Ex) -> Option<Ex> {
    match e {
        Ex::Neg(a) => Some((**a).clone()),
        Ex::Mul(a, b) => Some(Ex::Mul(Rc::new(opposite(a)?), b.clone())),
        _ => None,
    }
}
fn imaginary(e: &Ex) -> bool {
    e.any(&|e| *e == sym("i"))
}
fn tidy_sum(a: &Ex, b: &Ex) -> Ex {
    match b { Ex::Neg(b) => Ex::Sub(Rc::new(a.clone()), b.clone()), b => Ex::Add(Rc::new(a.clone()), Rc::new(b.clone())) }
}
/// Small repairs of Maxima's order: a + (−b) is a − b, −(a − b) stays.
fn tidy(e: &Ex, digits: usize) -> Ex {
    let e = e.map(&mut |a| tidy(a, digits));
    match &e {
        Ex::Add(a, b) => match (&**a, &**b) {
            // The real part first.
            (a, b) if imaginary(a) && !imaginary(b) => tidy_sum(b, a),
            (a, Ex::Neg(b)) => Ex::Sub(Rc::new(a.clone()), b.clone()),
            (Ex::Neg(a), b) => Ex::Sub(Rc::new(b.clone()), a.clone()),
            _ => e,
        },
        // x^(1/3) as a root; powers of e stay powers
        Ex::Pow(b, x) if **b != sym("e") => match &**x {
            Ex::Div(one, n) if **one == expr::num("1") && matches!(**n, Ex::Num(_)) => {
                if **n == expr::num("3") { call("cbrt", vec![(**b).clone()]) } else { call("root", vec![(**n).clone(), (**b).clone()]) }
            }
            // 2^(3/2) is 2 √2
            Ex::Div(p, two) if **two == expr::num("2") && let (Ex::Num(p), Ex::Num(n)) = (&**p, &**b) && let (Ok(p), Ok(n)) = (p.parse::<u32>(), n.parse::<u64>()) && p > 1 && let Some(whole) = n.checked_pow(p / 2) => {
                Ex::Mul(Rc::new(expr::num(whole.to_string())), Rc::new(call("sqrt", vec![(**b).clone()])))
            }
            _ => e,
        },
        // 0.76 − 1.08 i, where Maxima has −(1.08 i) + 0.76
        Ex::Sub(a, b) if imaginary(a) && !imaginary(b) => Ex::Add(Rc::new(Ex::Neg(b.clone())), a.clone()),
        Ex::Neg(a) => match &**a { Ex::Neg(b) => (**b).clone(), _ => e },
        _ => e,
    }
}
/// No names at all.
#[cfg(test)]
pub fn nobody() -> impl Names {
    Scope(Rc::new(HashMap::new()), Default::default())
}
