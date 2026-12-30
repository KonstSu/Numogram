//! The status line below the sheet, and the list of completions at the cursor.
use crate::{app::app, ink::*, suggest::Suggestion, theme};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::{Cell, RefCell};

pub const STATUS: f64 = 28.0;
#[derive(Default)]
pub struct StatusState {
    /// Name and meaning of what is under the mouse, or of the function at the cursor with its argument.
    pub hint: RefCell<Option<(String, String)>>,
    pub call: RefCell<Option<(String, String, usize)>>,
}
define_class!(
    // SAFETY: NSView allows subclasses; the methods keep its rules.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "CalcStatus"]
    #[ivars = StatusState]
    pub struct Status;
    impl Status {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool { true }
        #[unsafe(method(drawRect:))]
        fn draw(&self, _: NSRect) { self.paint() }
        #[unsafe(method(mouseDown:))]
        fn down(&self, e: &NSEvent) {
            let p = self.convertPoint_fromView(e.locationInWindow(), None);
            if p.x > self.bounds().size.width - 70.0 && let Some(a) = app() { a.toggle_panel() }
        }
    }
);
impl Status {
    fn paint(&self) {
        let Some(a) = app() else { return };
        let t = a.theme.get();
        let b = self.bounds();
        fill(b, t.panel, 0.0);
        fill(rect(0.0, 0.0, b.size.width, 1.0), t.line, 0.0);
        let f = mono(10.5);
        let y = 18.0;
        let mut right = b.size.width - 14.0;
        let panel = "PANEL ⌘\\";
        right -= measure(panel, &f);
        write(panel, &f, if a.settings.borrow().panel { t.signal } else { t.dim }, right, y);
        let digits = format!("{} DIGITS", a.settings.borrow().digits);
        right -= measure(&digits, &f) + 18.0;
        write(&digits, &f, t.dim, right, y);
        let (state, color) = a.maxima_state(&t);
        let mut x = 14.0;
        glowing(color, t.glow, || fill(rect(x, y - 7.0, 6.0, 6.0), color, 3.0));
        x += 13.0;
        write(&state, &f, t.dim, x, y);
        x += measure(&state, &f) + 18.0;
        let hint = self.ivars().hint.borrow();
        let call = self.ivars().call.borrow();
        if let Some((name, about)) = &*hint {
            let name = fit(name, &f, (right - x) * 0.6);
            write(&name, &f, t.signal, x, y);
            x += measure(&name, &f) + 12.0;
            write(&fit(about, &NSFont::systemFontOfSize(11.0), right - x - 12.0), &NSFont::systemFontOfSize(11.0), t.unit, x, y);
        } else if let Some((call, about, arg)) = &*call {
            // The argument at the cursor is lit.
            let (name, rest) = call.split_once('(').unwrap_or((call, ""));
            let mut put = |s: &str, c| { write(s, &f, c, x, y); x += measure(s, &f) };
            put(name, t.function);
            put("(", t.sign);
            let args: Vec<&str> = rest.trim_end_matches(')').split(',').collect();
            for (i, s) in args.iter().enumerate() {
                put(s, if i == *arg { t.signal } else { t.unit });
                if i + 1 < args.len() { put(",", t.sign) }
            }
            put(")", t.sign);
            x += 14.0;
            if right - x > 60.0 { write(&fit(about, &NSFont::systemFontOfSize(11.0), right - x - 12.0), &NSFont::systemFontOfSize(11.0), t.dim, x, y) }
        } else if let Some((zone, demon)) = a.zone() {
            let s = format!("ZONE {zone}");
            write(&s, &f, t.question, x, y);
            write(&format!(" ∷ {demon}"), &f, t.dim, x + measure(&s, &f), y);
        }
    }
}
pub fn status(mtm: MainThreadMarker, width: f64) -> Retained<Status> {
    // SAFETY: the designated initialiser of NSView
    unsafe { msg_send![super(Status::alloc(mtm).set_ivars(StatusState::default())), initWithFrame: rect(0.0, 0.0, width, STATUS)] }
}

const LINE: f64 = 26.0;
const SHOWN: usize = 8;
const LIST: f64 = 430.0;
#[derive(Default)]
pub struct ListState {
    pub items: RefCell<Vec<Suggestion>>,
    pub at: Cell<usize>,
    /// The user went through the list with the arrows, so Return takes the entry.
    pub chosen: Cell<bool>,
}
define_class!(
    // SAFETY: NSView allows subclasses; the methods keep its rules.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "CalcList"]
    #[ivars = ListState]
    pub struct List;
    impl List {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool { true }
        #[unsafe(method(acceptsFirstMouse:))]
        fn first_mouse(&self, _: Option<&NSEvent>) -> bool { true }
        #[unsafe(method(drawRect:))]
        fn draw(&self, _: NSRect) { self.paint() }
        #[unsafe(method(mouseDown:))]
        fn down(&self, e: &NSEvent) {
            let p = self.convertPoint_fromView(e.locationInWindow(), None);
            let i = self.first() + ((p.y - 5.0) / LINE).max(0.0) as usize;
            if i < self.ivars().items.borrow().len() {
                self.ivars().at.set(i);
                if let Some(a) = app() { a.accept() }
            }
        }
    }
);
impl List {
    fn first(&self) -> usize {
        (self.ivars().at.get() + 1).saturating_sub(SHOWN)
    }
    pub fn size(&self) -> NSSize {
        NSSize::new(LIST, self.ivars().items.borrow().len().min(SHOWN) as f64 * LINE + 10.0 + 24.0)
    }
    pub fn step(&self, by: isize) {
        let n = self.ivars().items.borrow().len() as isize;
        self.ivars().at.set((self.ivars().at.get() as isize + by).rem_euclid(n.max(1)) as usize);
        self.ivars().chosen.set(true);
        self.setNeedsDisplay(true);
    }
    fn paint(&self) {
        let Some(a) = app() else { return };
        let t = a.theme.get();
        let b = self.bounds();
        fill(b, t.panel, 8.0);
        frame(b, t.line, 8.0);
        let (f, small, tag) = (mono(12.5), NSFont::systemFontOfSize(11.0), mono(9.5));
        let glyph = Fonts::new(12.0).get(crate::layout::Style::Roman, 16.0);
        let items = self.ivars().items.borrow();
        let at = self.ivars().at.get();
        for (row, (i, s)) in items.iter().enumerate().skip(self.first()).take(SHOWN).enumerate() {
            let y = 5.0 + row as f64 * LINE;
            let on = i == at;
            if on {
                fill(rect(5.0, y, b.size.width - 10.0, LINE), t.signal.fade(0.13), 5.0);
                fill(rect(5.0, y + 5.0, 2.0, LINE - 10.0), t.signal, 1.0);
            }
            let kind = match s.kind { "maxima" => t.dim, "yours" => t.question, "unit" => t.unit, _ => t.function };
            write(s.kind, &tag, kind, b.size.width - 14.0 - measure(s.kind, &tag), y + 17.0);
            let short = s.show.chars().count() <= 4;
            let font = if short { &glyph } else { &f };
            let text = fit(&s.show, font, b.size.width - 100.0);
            write(&text, font, if on { t.signal } else { t.ink }, 16.0, y + 18.0);
            if short { write(&fit(&s.about, &small, 260.0), &small, t.dim, 72.0, y + 17.0) }
        }
        let y = b.size.height - 24.0;
        fill(rect(1.0, y, b.size.width - 2.0, 1.0), t.line, 0.0);
        write("⇥", &small, t.signal, b.size.width - 24.0, y + 16.0);
        if let Some(s) = items.get(at) { write(&fit(&s.about, &small, b.size.width - 50.0), &small, t.unit, 14.0, y + 16.0) }
    }
}
pub fn list(mtm: MainThreadMarker) -> (Retained<NSPanel>, Retained<List>) {
    let r = rect(0.0, 0.0, LIST, 100.0);
    let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
    let p = NSPanel::initWithContentRect_styleMask_backing_defer(NSPanel::alloc(mtm), r, style, NSBackingStoreType::Buffered, true);
    unsafe { p.setReleasedWhenClosed(false) };
    p.setOpaque(false);
    p.setBackgroundColor(Some(&NSColor::clearColor()));
    p.setHasShadow(true);
    p.setBecomesKeyOnlyIfNeeded(true);
    // SAFETY: the designated initialiser of NSView
    let v: Retained<List> = unsafe { msg_send![super(List::alloc(mtm).set_ivars(ListState::default())), initWithFrame: r] };
    p.setContentView(Some(&v));
    (p, v)
}
pub fn noise_line(seed: u64, n: usize) -> String {
    (0..n as u64).map(|i| theme::noise(seed.wrapping_mul(31) + i)).collect()
}
