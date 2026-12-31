//! The mouse on a diagram: moves blocks, draws wires, puts tools on them. Every change goes through the text of the sheet.
use super::*;
use crate::{edit::{Editor, Op, TOOLS}, notebook::Places, wires::Pick};

type P = (f64, f64);
/// What the mouse holds.
#[derive(Clone, Copy, Debug)]
enum Pull {
    /// A block, and where it was taken from its middle
    Block { block: usize, by: P },
    /// A new wire from a block
    Wire { from: usize },
    Tool(usize),
}
/// What lies at a point.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    Tool(usize),
    /// The right end of a block, where wires begin
    Output(usize),
    Block(usize),
    /// A wire, whose it is and where it leads; nowhere if it ends in a name
    Wire(usize, Option<(usize, usize)>),
    Free,
}
#[derive(Default)]
pub struct Hand {
    pull: Cell<Option<(usize, Pull)>>,
    start: Cell<NSPoint>,
    now: Cell<NSPoint>,
    /// Farther than a click
    far: Cell<bool>,
    pick: Cell<Option<(usize, Pick)>>,
    /// Under the pointer
    near: Cell<Option<(usize, Spot)>>,
    /// What an open menu is about
    menu: Cell<Option<(usize, Spot)>>,
    /// Blocks moved by hand, in sizes of the text
    pub places: RefCell<Places>,
}
impl Hand {
    pub fn new(places: Places) -> Hand {
        Hand { places: RefCell::new(places), ..Default::default() }
    }
    /// The text is another: nothing is chosen any more.
    pub fn let_go(&self) {
        self.pull.set(None);
        self.pick.set(None);
        self.near.set(None);
    }
}
/// A diagram on the screen: its line, its place, its scale.
pub struct Scene {
    pub line: usize,
    pub place: NSRect,
    pub k: f64,
    pub scheme: Rc<Scheme>,
    pub diagram: Rc<Diagram>,
}
impl Scene {
    fn inner(&self, p: NSPoint) -> P {
        ((p.x - self.place.origin.x) / self.k, (p.y - self.place.origin.y) / self.k)
    }
    fn outer(&self, p: P) -> NSPoint {
        NSPoint::new(self.place.origin.x + p.0 * self.k, self.place.origin.y + p.1 * self.k)
    }
}
/// Room for the tools above a diagram, in sizes of the text
pub const STRIP: f64 = 2.5;
fn tools(place: NSRect, size: f64) -> impl Iterator<Item = NSRect> {
    (0..TOOLS.len()).map(move |i| rect(place.origin.x + i as f64 * size * 2.75, place.origin.y - size * (STRIP - 0.4), size * 2.5, size * 1.5))
}

impl App {
    pub fn scenes(&self) -> Vec<Scene> {
        let (shown, bases, size) = (self.shown.borrow(), self.bases.borrow(), self.settings.borrow().size);
        let width = self.view().bounds().size.width - GUTTER - RIGHT;
        shown.iter().zip(bases.iter()).enumerate().filter_map(|(line, (s, base))| {
            let (scheme, diagram) = (s.scheme.clone()?, s.diagram.clone()?);
            let k = scheme.scale(width);
            Some(Scene { line, place: rect(GUTTER, base + s.down + size * STRIP, scheme.width * k, scheme.height * k), k, scheme, diagram })
        }).collect()
    }
    /// A diagram that can be changed: not the older picture that stays while a line is wrong.
    fn scene(&self, line: usize) -> Option<Scene> {
        if !matches!(self.shown.borrow().get(line)?.row.view, View::Diagram(..)) { return None }
        self.scenes().into_iter().find(|s| s.line == line)
    }
    fn spot(&self, p: NSPoint) -> Option<(Scene, Spot)> {
        let size = self.settings.borrow().size;
        let right = self.view().bounds().size.width - RIGHT;
        let line = self.scenes().iter().find(|s| p.x > GUTTER - 12.0 && p.x < right && p.y > s.place.origin.y - size * STRIP && p.y < s.place.origin.y + s.place.size.height)?.line;
        let s = self.scene(line)?;
        if let Some(i) = tools(s.place, size).position(|r| inside(p, r)) { return Some((s, Spot::Tool(i))) }
        let q = s.inner(p);
        let at_output = (0..s.scheme.blocks.len()).find(|i| { let o = s.scheme.output(*i); (q.0 - o.0).abs() < size * 0.4 && (q.1 - o.1).abs() < size * 0.5 });
        let spot = if let Some(i) = at_output { Spot::Output(i) }
            else if let Some(i) = s.scheme.block_at(q) { Spot::Block(i) }
            else if let Some((from, to)) = s.scheme.wire_at(q, size * 0.45 / s.k) { Spot::Wire(from, to) }
            else { Spot::Free };
        Some((s, spot))
    }
    fn show_scheme(&self, line: usize) {
        if let Some(s) = self.scenes().iter().find(|s| s.line == line) {
            let size = self.settings.borrow().size;
            self.view().setNeedsDisplayInRect(rect(0.0, s.place.origin.y - size * 3.0, self.view().bounds().size.width, s.place.size.height + size * 11.0));
        }
    }
    fn choose(&self, pick: Option<(usize, Pick)>) {
        let old = self.hand.pick.replace(pick);
        for (line, _) in old.iter().chain(&pick) { self.show_scheme(*line) }
    }

    // ---- the mouse
    pub fn take(&self, p: NSPoint, clicks: isize) -> bool {
        let Some((s, spot)) = self.spot(p) else { self.choose(None); return false };
        self.hand.start.set(p);
        self.hand.now.set(p);
        self.hand.far.set(false);
        let q = s.inner(p);
        if clicks == 2 {
            if let Spot::Block(i) | Spot::Output(i) = spot { self.show_text(&s, i) }
            return true;
        }
        let pull = match spot {
            Spot::Tool(i) => Some(Pull::Tool(i)),
            Spot::Output(from) | Spot::Wire(from, _) => Some(Pull::Wire { from }),
            Spot::Block(block) => { let b = &s.scheme.blocks[block]; Some(Pull::Block { block, by: (q.0 - b.x, q.1 - b.y) }) }
            Spot::Free => None,
        };
        // A tool goes to what is chosen, so that stays.
        if !matches!(spot, Spot::Tool(_)) {
            self.choose(match spot {
                Spot::Block(i) | Spot::Output(i) | Spot::Wire(i, None) => Some((s.line, Pick::Block(i))),
                Spot::Wire(_, Some((b, k))) => Some((s.line, Pick::Wire(b, k))),
                _ => None,
            });
        }
        self.hand.pull.set(pull.map(|x| (s.line, x)));
        self.over.set(None);
        self.show_scheme(s.line);
        true
    }
    pub fn pull(&self, p: NSPoint) -> bool {
        let Some((line, pull)) = self.hand.pull.get() else { return false };
        let from = self.hand.start.get();
        self.hand.now.set(p);
        if (p.x - from.x).hypot(p.y - from.y) > 3.0 { self.hand.far.set(true) }
        if !self.hand.far.get() { return true }
        if let Pull::Block { block, by } = pull && let Some(s) = self.scene(line) {
            let size = self.settings.borrow().size;
            let (q, b, home) = (s.inner(p), &s.scheme.blocks[block], s.scheme.home[block]);
            let x = (q.0 - by.0).max(home.0.min(b.w / 2.0 + size * 1.3));
            let y = s.scheme.level(block, q.1 - by.1, size * 0.4).max(home.1.min(b.h / 2.0 + size * 0.7));
            if s.scheme.free(block, x, y, size * 0.5) && let Some(key) = self.key_of(line) {
                let by = [(x - home.0) / size, (y - home.1) / size].map(|v| (v * 100.0).round() / 100.0);
                self.hand.places.borrow_mut().entry(key).or_default().insert(s.diagram.key(block), by);
                self.arrange();
            }
        }
        self.show_scheme(line);
        true
    }
    pub fn release(&self) -> bool {
        let Some((line, pull)) = self.hand.pull.take() else { return false };
        self.show_scheme(line);
        let p = self.hand.now.get();
        if !self.hand.far.get() {
            // A click on a tool uses it on what is chosen.
            if let Pull::Tool(t) = pull {
                let to = match self.hand.pick.get().filter(|c| c.0 == line) {
                    Some((_, Pick::Block(i))) => Spot::Block(i),
                    Some((_, Pick::Wire(b, k))) => Spot::Wire(0, Some((b, k))),
                    None => Spot::Free,
                };
                self.perform(line, tool_on(t, to));
            }
            return true;
        }
        match pull {
            Pull::Block { .. } => { self.show_name(); self.save() }
            Pull::Tool(t) => if let Some((s, spot)) = self.spot(p) && s.line == line && !matches!(spot, Spot::Tool(_)) { self.perform(line, tool_on(t, spot)) },
            Pull::Wire { from } => match self.spot(p).filter(|s| s.0.line == line).map(|s| s.1) {
                Some(Spot::Wire(_, Some((b, k)))) => self.perform(line, Op::Join(from, b, k)),
                Some(Spot::Block(i) | Spot::Output(i)) => self.perform(line, Op::Connect(from, i)),
                // Into the open: what shall come there?
                Some(Spot::Free) => {
                    self.hand.menu.set(Some((line, Spot::Output(from))));
                    let m = NSMenu::new(self.view().mtm());
                    add_tools(&m);
                    m.popUpMenuPositioningItem_atLocation_inView(None, p, Some(self.view()));
                }
                _ => {}
            },
        }
        true
    }
    /// The pointer moved with no button pressed. True if it is on a diagram.
    pub fn near(&self, p: Option<NSPoint>) -> bool {
        let now = p.and_then(|p| self.spot(p)).map(|(s, spot)| (s.line, spot));
        let old = self.hand.near.replace(now);
        if now != old {
            for (line, _) in now.iter().chain(&old) { self.show_scheme(*line) }
            let say = |text: &str| self.say(Some(("diagram".into(), text.into())));
            match now.map(|n| n.1) {
                Some(Spot::Tool(t)) => say(&format!("{} · drag it onto a wire, a block or a free place; a click puts it at what is chosen", TOOLS[t].about)),
                Some(Spot::Output(_)) => say("drag from here to a block or a wire, or into the open for something new"),
                Some(Spot::Block(_)) => say("drag moves · double click: its text · ⌫ takes it out · right click: more"),
                Some(Spot::Wire(..)) => say("drag branches off · click and ⌫ cuts · right click: more"),
                Some(Spot::Free) => say("⌘Z takes back what was changed"),
                None if old.is_some() => self.hint(),
                None => {}
            }
        }
        if let Some((_, spot)) = now {
            match spot {
                Spot::Tool(_) => NSCursor::pointingHandCursor(),
                Spot::Block(_) => NSCursor::openHandCursor(),
                Spot::Output(_) | Spot::Wire(..) => NSCursor::crosshairCursor(),
                Spot::Free => NSCursor::arrowCursor(),
            }.set();
        }
        now.is_some()
    }
    /// Keys while something is chosen
    pub fn hand_key(&self, c: Sel) -> bool {
        let Some((line, pick)) = self.hand.pick.get() else { return false };
        if c == sel!(cancelOperation:) || c == sel!(complete:) { self.choose(None); return true }
        if c == sel!(deleteBackward:) || c == sel!(deleteForward:) {
            self.perform(line, match pick { Pick::Block(i) => Op::Delete(i), Pick::Wire(b, k) => Op::Cut(b, k) });
            return true;
        }
        self.choose(None);
        false
    }

    // ---- menus
    pub fn scheme_menu(&self, p: NSPoint) -> Option<Retained<NSMenu>> {
        let (s, spot) = self.spot(p)?;
        self.hand.menu.set(Some((s.line, spot)));
        let m = NSMenu::new(self.view().mtm());
        let sub = |title: &str| {
            let i = NSMenuItem::new(m.mtm());
            i.setTitle(&NSString::from_str(title));
            let tools = NSMenu::new(m.mtm());
            add_tools(&tools);
            i.setSubmenu(Some(&tools));
            m.addItem(&i);
        };
        match spot {
            Spot::Block(i) | Spot::Output(i) | Spot::Wire(i, None) => {
                self.choose(Some((s.line, Pick::Block(i))));
                item(&m, "Edit as Text", sel!(schemeText:), "", 0);
                sub("Put Behind It");
                item(&m, "Take Out", sel!(schemeDelete:), "", 0);
            }
            Spot::Wire(_, Some((b, k))) => {
                self.choose(Some((s.line, Pick::Wire(b, k))));
                sub("Put on This Wire");
                item(&m, "Cut", sel!(schemeDelete:), "", 0);
            }
            _ => sub("New"),
        }
        line_between(&m);
        item(&m, "Arrange by Itself", sel!(schemeTidy:), "", 0);
        Some(m)
    }
    pub fn menu_tool(&self, tool: usize) {
        if let Some((line, spot)) = self.hand.menu.take() { self.perform(line, tool_on(tool, spot)) }
    }
    pub fn menu_delete(&self) {
        self.hand_key(sel!(deleteBackward:));
    }
    pub fn menu_text(&self) {
        if let Some((line, Spot::Block(i) | Spot::Output(i) | Spot::Wire(i, _))) = self.hand.menu.take() && let Some(s) = self.scene(line) { self.show_text(&s, i) }
    }
    pub fn tidy(&self) {
        let Some((line, _)) = self.hand.menu.take() else { return };
        if let Some(k) = self.key_of(line) { self.hand.places.borrow_mut().remove(&k); }
        self.arrange();
        self.show_name();
        self.save();
    }

    // ---- the text
    /// The line of `diagram(…)` above the last line of its body
    fn head_of(&self, text: &str, line: usize) -> Option<usize> {
        text.split('\n').take(line + 1).collect::<Vec<_>>().iter().rposition(|l| header(code(l)).is_some())
    }
    fn key_of(&self, line: usize) -> Option<String> {
        let text = self.text();
        notebook::diagram_key(&text.split('\n').collect::<Vec<_>>(), self.head_of(&text, line)?)
    }
    /// How far the blocks of the diagram in this line were moved
    pub fn moves(&self, line: usize, d: &Diagram, size: f64) -> Vec<P> {
        let places = self.hand.places.borrow();
        if places.is_empty() { return vec![] }
        let Some(p) = self.key_of(line).and_then(|k| places.get(&k)) else { return vec![] };
        (0..d.blocks.len()).map(|i| p.get(&d.key(i)).map_or((0.0, 0.0), |b| (b[0] * size, b[1] * size))).collect()
    }
    fn perform(&self, line: usize, op: Op) {
        let Some(s) = self.scene(line) else { return };
        let text = self.text();
        let Some(head) = self.head_of(&text, line) else { return };
        let lines: Vec<&str> = text.split('\n').collect();
        let body = &lines[head + 1..=line];
        let mut e = Editor::new(&s.diagram, body, &text);
        if let Err(m) = e.apply(op) {
            NSBeep();
            return self.say(Some(("diagram".into(), m)));
        }
        let start: usize = lines[..=head].iter().map(|l| units(l) + 1).sum();
        let (old, new) = (units(&body.join("\n")), e.lines.join("\n"));
        if new == body.join("\n") { return }
        let v = self.view();
        let caret = selection(v);
        // Each change is taken back by itself, not with what was typed or drawn before.
        v.breakUndoCoalescing();
        self.put(&new, NSRange::new(start, old));
        v.breakUndoCoalescing();
        // The cursor stays where it was; inside the diagram there is no such place.
        let at = if caret.location > start + old { caret.location + units(&new) - old } else if caret.location < start { caret.location } else { start - 1 };
        v.setSelectedRange(NSRange::new(at, 0));
        self.choose(None);
    }
    /// Chooses the text of a block in its line: type to change it.
    fn show_text(&self, s: &Scene, block: usize) {
        let text = self.text();
        let Some(head) = self.head_of(&text, s.line) else { return };
        let lines: Vec<&str> = text.split('\n').collect();
        let Some((row, r)) = Editor::new(&s.diagram, &lines[head + 1..=s.line], &text).place(block) else { return };
        let line = head + 1 + row;
        let at = lines[..line].iter().map(|l| units(l) + 1).sum::<usize>() + units(&lines[line][..r.start]);
        let range = NSRange::new(at, units(&lines[line][r]));
        self.choose(None);
        self.view().setSelectedRange(range);
        self.view().scrollRangeToVisible(range);
    }

    // ---- the picture
    pub fn draw_hand(&self, s: &Scene, t: &Theme, fonts: &Fonts, size: f64) {
        let near = self.hand.near.get().filter(|n| n.0 == s.line).map(|n| n.1);
        let pull = self.hand.pull.get().filter(|n| n.0 == s.line).map(|n| n.1);
        let font = fonts.get(Style::Roman, size * 0.86);
        let button = |i: usize, r: NSRect, lit: bool, seen: f64| {
            fill(r, t.cell.fade(seen), size * 0.3);
            frame(r, if lit { t.signal } else { t.dim.fade(0.6 * seen) }, size * 0.3);
            let w = measure(TOOLS[i].sign, &font);
            write(TOOLS[i].sign, &font, if lit { t.signal } else { t.ink.fade(0.9 * seen) }, r.origin.x + (r.size.width - w) / 2.0, r.origin.y + size * 1.06);
        };
        let seen = if near.is_some() || pull.is_some() { 1.0 } else { 0.4 };
        for (i, r) in tools(s.place, size).enumerate() { button(i, r, near == Some(Spot::Tool(i)) || matches!(pull, Some(Pull::Tool(k)) if k == i), seen) }

        let mark = |pick: Pick, c: Rgb| match pick {
            Pick::Block(i) => {
                let b = &s.scheme.blocks[i];
                let p = s.outer((b.x - b.w / 2.0 - 3.0, b.y - b.h / 2.0 - 3.0));
                let (w, h) = ((b.w + 6.0) * s.k, (b.h + 6.0) * s.k);
                glowing(c, t.glow, || frame(rect(p.x, p.y, w, h), c, size * 0.4));
            }
            Pick::Wire(b, k) => if let Some(w) = s.scheme.way(b, k) {
                let path = NSBezierPath::new();
                path.setLineWidth(3.0);
                let w: Vec<P> = w.iter().map(|p| { let p = s.outer(*p); (p.x, p.y) }).collect();
                wires::rounded(&path, &w, size * 0.32 * s.k);
                glowing(c, t.glow, || { c.color().setStroke(); path.stroke() });
            },
        };
        if let Some((_, pick)) = self.hand.pick.get().filter(|p| p.0 == s.line) { mark(pick, t.signal) }
        // Where a wire can begin
        if let (Some(Spot::Block(i) | Spot::Output(i)), None) = (near, pull) {
            let p = s.outer(s.scheme.output(i));
            let r = if near == Some(Spot::Output(i)) { 4.5 } else { 3.0 };
            fill(rect(p.x - r, p.y - r, 2.0 * r, 2.0 * r), t.signal, r);
        }
        if !self.hand.far.get() { return }
        let p = self.hand.now.get();
        let aim = |own: Option<usize>| match self.spot(p) {
            Some((o, Spot::Block(i) | Spot::Output(i))) if o.line == s.line && own != Some(i) => mark(Pick::Block(i), t.question),
            Some((o, Spot::Wire(_, Some((b, k))))) if o.line == s.line => mark(Pick::Wire(b, k), t.question),
            _ => {}
        };
        match pull {
            Some(Pull::Wire { from }) => {
                aim(Some(from));
                let a = s.outer(s.scheme.output(from));
                let path = NSBezierPath::new();
                path.setLineWidth(1.8);
                path.moveToPoint(a);
                let bend = ((p.x - a.x).abs() / 2.0).max(size);
                path.curveToPoint_controlPoint1_controlPoint2(p, NSPoint::new(a.x + bend, a.y), NSPoint::new(p.x - bend, p.y));
                glowing(t.signal, t.glow, || { t.signal.color().setStroke(); path.stroke() });
                fill(rect(p.x - 3.5, p.y - 3.5, 7.0, 7.0), t.signal, 3.5);
            }
            Some(Pull::Tool(i)) => {
                aim(None);
                button(i, rect(p.x - size * 1.25, p.y - size * 0.75, size * 2.5, size * 1.5), true, 1.0);
            }
            _ => {}
        }
    }

    // ---- for checks
    /// drag LINE what TO what: b3 a block, o3 its output, w2.0 the middle of a wire to an input, t2 a tool, or x,y in the diagram
    #[cfg(debug_assertions)]
    pub fn point_of(&self, line: usize, what: &str) -> NSPoint {
        let s = self.scene(line).expect("a diagram");
        let n = |s: &str| s.parse::<usize>().unwrap();
        match what.split_at(1) {
            ("b", i) => { let b = &s.scheme.blocks[n(i)]; s.outer((b.x, b.y)) }
            ("o", i) => s.outer(s.scheme.output(n(i))),
            ("t", i) => { let r = tools(s.place, self.settings.borrow().size).nth(n(i)).unwrap(); NSPoint::new(r.origin.x + 8.0, r.origin.y + 8.0) }
            ("w", i) => {
                let (b, k) = i.split_once('.').unwrap();
                let w = s.scheme.way(n(b), n(k)).unwrap();
                let (a, b) = (w[w.len() - 2], w[w.len() - 1]);
                s.outer(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0))
            }
            _ => { let (x, y) = what.split_once(',').unwrap(); s.outer((x.parse().unwrap(), y.parse().unwrap())) }
        }
    }
}
fn tool_on(tool: usize, spot: Spot) -> Op {
    match spot {
        Spot::Wire(_, Some((b, k))) => Op::Insert(tool, b, k),
        Spot::Block(i) | Spot::Output(i) | Spot::Wire(i, None) => Op::After(tool, i),
        _ => Op::New(tool),
    }
}
fn add_tools(m: &NSMenu) {
    for (i, t) in TOOLS.iter().enumerate() { item(m, &format!("{}   {}", t.sign, t.about), sel!(schemeTool:), "", i as isize) }
}
