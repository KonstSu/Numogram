//! The panel at the side: symbols, forms to fill, constants, units and functions, with a search over all of them.
use crate::{
    app::app,
    catalog,
    expr::{self, Ex, Statement, sym},
    ink::*,
    layout::{Block, Layout, Style},
    suggest,
};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::{Cell, RefCell};

pub const WIDTH: f64 = 300.0;
const HEAD: f64 = 84.0;
const EDGE: f64 = 14.0;
/// Kept free on the right: with a mouse the scroller is wide and takes its place from the list.
const BAR: f64 = 18.0;
pub const TABS: [(&str, &str); 5] = [("αΩ", "Symbols"), ("∫∑", "Forms"), ("c₀", "Constants"), ("kΩ", "Units"), ("ƒx", "Functions")];

enum Face {
    Title(String),
    Glyph(String),
    Formula(Block),
    Chip(String),
    /// Left, right, and a line below.
    Row(Block, String, String),
    Call(String, String),
}
struct Key {
    r: NSRect,
    face: Face,
    insert: String,
    about: String,
}
#[derive(Default)]
pub struct KeysState {
    keys: RefCell<Vec<Key>>,
    over: Cell<Option<usize>>,
}
define_class!(
    // SAFETY: NSView allows subclasses; the methods keep its rules.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "CalcKeys"]
    #[ivars = KeysState]
    pub struct Keys;
    impl Keys {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool { true }
        #[unsafe(method(drawRect:))]
        fn draw(&self, dirty: NSRect) { self.paint(dirty) }
        #[unsafe(method(acceptsFirstMouse:))]
        fn first_mouse(&self, _: Option<&NSEvent>) -> bool { true }
        #[unsafe(method(mouseDown:))]
        fn down(&self, e: &NSEvent) {
            let p = self.convertPoint_fromView(e.locationInWindow(), None);
            let text = self.at(p).map(|i| self.ivars().keys.borrow()[i].insert.clone());
            if let (Some(t), Some(a)) = (text, app()) { a.insert(&t) }
        }
        #[unsafe(method(mouseMoved:))]
        fn moved(&self, e: &NSEvent) { self.hover(self.at(self.convertPoint_fromView(e.locationInWindow(), None))) }
        #[unsafe(method(mouseExited:))]
        fn left(&self, _: &NSEvent) { self.hover(None) }
        #[unsafe(method(updateTrackingAreas))]
        fn tracking(&self) {
            for a in self.trackingAreas().iter() { self.removeTrackingArea(&a) }
            let o = NSTrackingAreaOptions::MouseMoved | NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::ActiveInKeyWindow | NSTrackingAreaOptions::InVisibleRect;
            // SAFETY: the area does not outlive its view
            let a = unsafe { NSTrackingArea::initWithRect_options_owner_userInfo(<NSTrackingArea as objc2::AnyThread>::alloc(), NSRect::ZERO, o, Some(self), None) };
            self.addTrackingArea(&a);
            unsafe { msg_send![super(self), updateTrackingAreas] }
        }
    }
);
impl Keys {
    fn at(&self, p: NSPoint) -> Option<usize> {
        self.ivars().keys.borrow().iter().position(|k| !k.insert.is_empty() && inside(p, k.r))
    }
    fn hover(&self, i: Option<usize>) {
        if self.ivars().over.replace(i) == i { return }
        self.setNeedsDisplay(true);
        if let Some(a) = app() { a.say(i.map(|i| { let k = &self.ivars().keys.borrow()[i]; (k.insert.clone(), k.about.clone()) })) }
    }
    /// Lays the keys out for a tab, or for what the search finds.
    pub fn arrange(&self, tab: usize, search: &str) {
        let Some(a) = app() else { return };
        let fonts = Fonts::new(12.0);
        let l = Layout { m: &fonts };
        let mut keys: Vec<Key> = vec![];
        let mut y = 4.0;
        // Rows stand out by 6 on both sides.
        let width = WIDTH - EDGE - BAR - 6.0;
        let title = |keys: &mut Vec<Key>, y: &mut f64, t: &str| {
            keys.push(Key { r: rect(EDGE, *y + 8.0, width, 16.0), face: Face::Title(t.into()), insert: String::new(), about: String::new() });
            *y += 30.0;
        };
        let glyphs = |keys: &mut Vec<Key>, y: &mut f64, all: &[(&str, &str)]| {
            let n = 7;
            let w = width / n as f64;
            for (i, (g, about)) in all.iter().enumerate() {
                keys.push(Key { r: rect(EDGE + (i % n) as f64 * w, *y + (i / n) as f64 * w, w - 3.0, w - 3.0), face: Face::Glyph(g.to_string()), insert: g.to_string(), about: about.to_string() });
            }
            *y += all.len().div_ceil(n) as f64 * w;
        };
        let constant = |keys: &mut Vec<Key>, y: &mut f64, c: &catalog::Constant| {
            let value = crate::sheet::constant(c.0).and_then(|e| match e { Ex::Val(q, _) => Some(crate::eval::show(&q, 7).text().replace('*', "·")), _ => None }).unwrap_or_default();
            keys.push(Key { r: rect(EDGE - 6.0, *y, width + 12.0, 42.0), face: Face::Row(l.lay(&sym(c.0), 17.0), value, c.3.into()), insert: c.0.into(), about: c.3.into() });
            *y += 43.0;
        };
        let function = |keys: &mut Vec<Key>, y: &mut f64, f: &catalog::Function| {
            keys.push(Key { r: rect(EDGE - 6.0, *y, width + 12.0, 36.0), face: Face::Call(f.call.clone(), f.about.clone()), insert: suggest::with_places(&f.call), about: if f.package.is_empty() { f.about.clone() } else { format!("{} (package {})", f.about, f.package) } });
            *y += 37.0;
        };
        let functions = a.functions.borrow();
        let s = search.trim().to_lowercase();
        if !s.is_empty() {
            let hit = |t: &str| t.to_lowercase().contains(&s);
            let signs: Vec<_> = catalog::GREEK.iter().chain(catalog::SIGNS).filter(|g| g.1.to_lowercase().starts_with(&s) || g.0 == search.trim()).copied().collect();
            if !signs.is_empty() {
                title(&mut keys, &mut y, "SYMBOLS");
                glyphs(&mut keys, &mut y, &signs);
            }
            let all: Vec<_> = catalog::CONSTANTS.iter().flat_map(|g| g.1).filter(|c| hit(c.0) || hit(c.3) || c.1.iter().any(|n| hit(n))).collect();
            if !all.is_empty() {
                title(&mut keys, &mut y, "CONSTANTS");
                all.into_iter().for_each(|c| constant(&mut keys, &mut y, c));
            }
            // Names first, then what the manual says.
            let mut all: Vec<_> = functions.iter().filter(|f| hit(&f.name)).collect();
            all.sort_by_key(|f| (!f.name.to_lowercase().starts_with(&s), f.name.len()));
            all.extend(functions.iter().filter(|f| !hit(&f.name) && hit(&f.about)));
            if !all.is_empty() {
                title(&mut keys, &mut y, "FUNCTIONS");
                all.into_iter().take(300).for_each(|f| function(&mut keys, &mut y, f));
            }
        } else {
            match tab {
                0 => {
                    title(&mut keys, &mut y, "SIGNS");
                    glyphs(&mut keys, &mut y, catalog::SIGNS);
                    title(&mut keys, &mut y, "GREEK   \\name  OR  LETTER ⌃G");
                    glyphs(&mut keys, &mut y, &catalog::GREEK[..24]);
                    y += 6.0;
                    glyphs(&mut keys, &mut y, &catalog::GREEK[24..]);
                }
                1 => {
                    for (t, all) in catalog::TEMPLATES {
                        title(&mut keys, &mut y, t);
                        let (n, h) = (3, 58.0);
                        let w = width / n as f64;
                        for (i, (text, about)) in all.iter().enumerate() {
                            let mut b = picture(text).map(|e| l.lay(&e, 15.0)).unwrap_or_default();
                            let k = ((w - 14.0) / b.width).min((h - 12.0) / b.height()).min(1.0);
                            if k < 1.0 { b = scaled(b, k) }
                            keys.push(Key { r: rect(EDGE + (i % n) as f64 * w, y + (i / n) as f64 * h, w - 4.0, h - 4.0), face: Face::Formula(b), insert: text.to_string(), about: about.to_string() });
                        }
                        y += all.len().div_ceil(n) as f64 * h;
                    }
                    title(&mut keys, &mut y, "COMMANDS");
                    let w = width / 2.0;
                    for (i, (text, about)) in catalog::COMMANDS.iter().enumerate() {
                        keys.push(Key { r: rect(EDGE + (i % 2) as f64 * w, y + (i / 2) as f64 * 28.0, w - 4.0, 24.0), face: Face::Chip(about.to_string()), insert: text.to_string(), about: about.to_string() });
                    }
                    y += catalog::COMMANDS.len().div_ceil(2) as f64 * 28.0;
                }
                2 => {
                    for (t, all) in catalog::CONSTANTS {
                        title(&mut keys, &mut y, t);
                        all.iter().for_each(|c| constant(&mut keys, &mut y, c));
                    }
                }
                3 => {
                    let font = mono(12.0);
                    for (t, all) in catalog::UNITS {
                        title(&mut keys, &mut y, t);
                        let mut x = EDGE;
                        for u in *all {
                            let w = (measure(u, &font) + 18.0).max(36.0);
                            if x + w > EDGE + width { (x, y) = (EDGE, y + 29.0) }
                            keys.push(Key { r: rect(x, y, w, 25.0), face: Face::Chip(u.to_string()), insert: u.to_string(), about: format!("{} {}", t.to_lowercase(), crate::units::long_name(u)) });
                            x += w + 4.0;
                        }
                        y += 31.0;
                    }
                }
                _ => {
                    let mut last = "";
                    for f in functions.iter() {
                        let group = if f.group == "Numogram" { "NUMOGRAM" } else { "MAXIMA" };
                        if group != last { title(&mut keys, &mut y, group) }
                        last = group;
                        function(&mut keys, &mut y, f);
                    }
                }
            }
        }
        *self.ivars().keys.borrow_mut() = keys;
        self.ivars().over.set(None);
        let least = unsafe { self.superview() }.map_or(0.0, |s| s.bounds().size.height);
        self.setFrameSize(NSSize::new(WIDTH, (y + 16.0).max(least)));
        self.scrollPoint(NSPoint::ZERO);
        self.setNeedsDisplay(true);
    }
    fn paint(&self, dirty: NSRect) {
        let Some(a) = app() else { return };
        let t = a.theme.get();
        let fonts = Fonts::new(12.0);
        let (label, small, code) = (mono(9.5), NSFont::systemFontOfSize(11.0), mono(11.5));
        fill(dirty, t.panel, 0.0);
        for (i, k) in self.ivars().keys.borrow().iter().enumerate() {
            let r = k.r;
            if r.origin.y > dirty.origin.y + dirty.size.height || r.origin.y + r.size.height < dirty.origin.y { continue }
            let (x, y, w, h) = (r.origin.x, r.origin.y, r.size.width, r.size.height);
            let over = self.ivars().over.get() == Some(i);
            let ink = if over { t.signal } else { t.ink };
            match &k.face {
                Face::Title(s) => {
                    write(s, &label, t.dim, x, y + 11.0);
                    let from = x + measure(s, &label) + 8.0;
                    fill(rect(from, y + 7.5, x + w - from, 1.0), t.line, 0.0);
                    continue;
                }
                Face::Row(..) | Face::Call(..) => if over { fill(r, t.cell, 5.0) },
                _ => {
                    fill(r, if over { t.signal.fade(0.12) } else { t.cell }, 5.0);
                    if over { frame(r, t.signal.fade(0.5), 5.0) }
                }
            }
            match &k.face {
                Face::Glyph(s) => {
                    let f = fonts.get(Style::Roman, 18.0);
                    write(s, &f, ink, x + (w - measure(s, &f)) / 2.0, y + h / 2.0 + 6.0);
                }
                Face::Formula(b) => {
                    let paint = if over { Paint::One(t.signal) } else { Paint::Input };
                    formula(b, &fonts, &t, paint, x + (w - b.width) / 2.0, y + (h - b.height()) / 2.0 + b.up);
                }
                Face::Chip(s) => write(s, &mono(11.5), ink, x + (w - measure(s, &mono(11.5))) / 2.0, y + h / 2.0 + 4.0),
                Face::Row(b, value, about) => {
                    formula(b, &fonts, &t, Paint::One(ink), x + 6.0, y + 17.0);
                    let value = fit(value, &code, w - b.width - 24.0);
                    write(&value, &code, t.unit, x + w - 6.0 - measure(&value, &code), y + 17.0);
                    write(&fit(about, &small, w - 12.0), &small, t.dim, x + 6.0, y + 36.0);
                }
                Face::Call(call, about) => {
                    write(&fit(call, &code, w - 12.0), &code, ink, x + 6.0, y + 15.0);
                    write(&fit(about, &small, w - 12.0), &small, t.dim, x + 6.0, y + 30.0);
                }
                Face::Title(_) => {}
            }
        }
    }
}
/// A template as a formula, its places as small boxes.
fn picture(text: &str) -> Option<Ex> {
    // Lines of a diagram that are no formulas
    if crate::diagram::is_when(text) {
        let open = || sym("□");
        let set = crate::expr::call("define", vec![open(), open()]);
        return Some(if text.starts_with("every") { crate::expr::call("every", vec![open(), set]) } else { crate::expr::call("when", vec![open(), sym("<"), open(), set]) });
    }
    fn boxes(e: &Ex) -> Ex {
        match e { Ex::Sym(s) if &**s == "zq" => sym("□"), e => e.map(&mut boxes) }
    }
    struct Any;
    impl expr::Names for Any {
        fn function(&self, _: &str) -> bool { false }
        fn variable(&self, _: &str) -> bool { false }
        fn external(&self, _: &str) -> bool { true }
    }
    match expr::parse(&text.replace('□', "zq"), &Any).ok()?.what { Statement::Expr(e) => Some(boxes(&e)), _ => None }
}

/// The search field and the tabs above the keys.
#[derive(Default)]
pub struct SideState {
    pub tab: Cell<usize>,
}
define_class!(
    // SAFETY: NSView allows subclasses; the methods keep its rules.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "CalcSide"]
    #[ivars = SideState]
    pub struct Side;
    impl Side {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool { true }
        #[unsafe(method(acceptsFirstMouse:))]
        fn first_mouse(&self, _: Option<&NSEvent>) -> bool { true }
        #[unsafe(method(drawRect:))]
        fn draw(&self, _: NSRect) {
            let Some(a) = app() else { return };
            let t = a.theme.get();
            let b = self.bounds();
            fill(b, t.panel, 0.0);
            fill(rect(0.0, 0.0, 1.0, b.size.height), t.line, 0.0);
            let f = Fonts::new(12.0).get(Style::Roman, 16.0);
            for (i, (s, _)) in TABS.iter().enumerate() {
                let r = tab_rect(i);
                let on = self.ivars().tab.get() == i && a.search_text().is_empty();
                let c = if on { t.signal } else { t.unit };
                glowing(t.signal, if on { t.glow } else { 0.0 }, || write(s, &f, c, r.origin.x + (r.size.width - measure(s, &f)) / 2.0, r.origin.y + 19.0));
                if on { fill(rect(r.origin.x + 8.0, r.origin.y + r.size.height - 2.0, r.size.width - 16.0, 2.0), t.signal, 1.0) }
            }
            fill(rect(1.0, HEAD - 1.0, b.size.width, 1.0), t.line, 0.0);
        }
        #[unsafe(method(mouseDown:))]
        fn down(&self, e: &NSEvent) {
            let p = self.convertPoint_fromView(e.locationInWindow(), None);
            if let (Some(i), Some(a)) = ((0..TABS.len()).find(|i| inside(p, tab_rect(*i))), app()) { a.tab(i) }
        }
    }
);
fn tab_rect(i: usize) -> NSRect {
    let w = (WIDTH - 2.0 * EDGE) / TABS.len() as f64;
    rect(EDGE + i as f64 * w, 50.0, w, 33.0)
}
pub fn make(mtm: MainThreadMarker, height: f64) -> (Retained<Side>, Retained<Keys>, Retained<NSSearchField>) {
    // SAFETY: the designated initialiser of NSView
    let side: Retained<Side> = unsafe { msg_send![super(Side::alloc(mtm).set_ivars(SideState::default())), initWithFrame: rect(0.0, 0.0, WIDTH, height)] };
    let field = NSSearchField::initWithFrame(NSSearchField::alloc(mtm), rect(EDGE, 12.0, WIDTH - 2.0 * EDGE, 28.0));
    field.setPlaceholderString(Some(&NSString::from_str("Search all  ⌘F")));
    field.setFont(Some(&NSFont::systemFontOfSize(12.5)));
    side.addSubview(&field);
    let scroll = NSScrollView::initWithFrame(NSScrollView::alloc(mtm), rect(1.0, HEAD, WIDTH - 1.0, height - HEAD));
    scroll.setAutoresizingMask(NSAutoresizingMaskOptions::ViewHeightSizable);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    scroll.setScrollerStyle(NSScrollerStyle::Overlay);
    scroll.setDrawsBackground(false);
    let keys: Retained<Keys> = unsafe { msg_send![super(Keys::alloc(mtm).set_ivars(KeysState::default())), initWithFrame: rect(0.0, 0.0, WIDTH, height)] };
    scroll.setDocumentView(Some(&keys));
    side.addSubview(&scroll);
    (side, keys, field)
}
#[cfg(test)]
mod tests {
    #[test]
    fn every_button_has_a_picture() {
        for (_, all) in crate::catalog::TEMPLATES { for (text, _) in *all { assert!(super::picture(text).is_some(), "{text}") } }
    }
}
