//! The mouse on a slider.
use super::*;
use crate::slide::{self, Grain};

/// A slider that is being dragged.
struct Held {
    line: usize,
    /// The track as it was when it was taken
    track: NSRect,
    range: (f64, f64),
    /// The handle was not taken at its middle
    by: f64,
    before: String,
    caret: NSRange,
}
#[derive(Default)]
pub struct Sliders {
    held: RefCell<Option<Held>>,
    near: Cell<Option<usize>>,
    /// Ranges that stay while the number is the one the slider wrote
    ranges: RefCell<HashMap<String, ((f64, f64), String)>>,
    /// While a slider moves, plots only grow: with axes that follow the curve nothing would seem to change.
    windows: RefCell<HashMap<usize, plot::Window>>,
    /// Sliders above plots: line of the plot, line of the number, track
    above: RefCell<Vec<(usize, usize, NSRect)>>,
}
/// Length of a track, in sizes of the text: at its line, and above a plot
pub const TRACK: f64 = 11.0;
const SHORT: f64 = 7.0;
/// Lines between a number and a plot that make a second slider at the plot worth its place
const FAR: usize = 6;

/// Whether a line is a name and a plain number, perhaps with a unit.
pub fn plain_number(row: &Row) -> bool {
    let Some(Ex::Call(define, parts)) = &row.typed else { return false };
    let [_, value] = &parts[..] else { return false };
    let value = match value { Ex::Neg(v) => v, v => v };
    &**define == "define" &&
    !row.within && row.defines.is_some() && matches!(row.view, View::Value(_)) && (matches!(value, Ex::Num(_)) || value.literal().is_some())
}
impl App {
    pub fn sliding(&self) -> bool { self.sliders.held.borrow().is_some() }
    fn track(&self, line: usize) -> Option<NSRect> {
        let size = self.settings.borrow().size;
        let x = self.shown.borrow().get(line)?.slide?;
        Some(rect(x, self.bases.borrow().get(line)? - size * 0.3, size * TRACK, 1.0))
    }
    fn number_of(&self, line: usize) -> Option<(slide::Written, String, (f64, f64))> {
        let text = self.text();
        let l = text.split('\n').nth(line)?;
        let w = slide::written(l)?;
        let digits = l[w.from..w.to].to_string();
        let range = match self.sliders.ranges.borrow().get(&w.name) {
            Some((r, d)) if *d == digits && slide::range(l, 0.0) == (-1.0, 1.0) => *r,
            _ => slide::range(l, w.value),
        };
        Some((w, digits, range))
    }
    fn slider_at(&self, p: NSPoint) -> Option<(usize, NSRect)> {
        let size = self.settings.borrow().size;
        let lines = self.shown.borrow().len();
        let above: Vec<_> = self.sliders.above.borrow().iter().map(|a| (a.1, a.2)).collect();
        (0..lines).filter_map(|i| Some((i, self.track(i)?))).chain(above).find(|(_, r)| (p.y - r.origin.y).abs() < size * 0.75 && p.x > r.origin.x - size * 0.6 && p.x < r.origin.x + r.size.width + size * 0.6)
    }
    pub fn slide_take(&self, p: NSPoint, grain: Grain) -> bool {
        self.slide_end();
        let Some((line, track)) = self.slider_at(p) else { return false };
        let Some((w, before, range)) = self.number_of(line) else { return false };
        let handle = track.origin.x + track.size.width * ((w.value - range.0) / (range.1 - range.0)).clamp(0.0, 1.0);
        let on_handle = (p.x - handle).abs() < self.settings.borrow().size * 0.6;
        let v = self.view();
        v.breakUndoCoalescing();
        *self.sliders.held.borrow_mut() = Some(Held { line, track, range, by: if on_handle { p.x - handle } else { 0.0 }, before, caret: selection(v) });
        if !on_handle { self.slide_to(p, grain); }
        v.setNeedsDisplay(true);
        true
    }
    pub fn slide_to(&self, p: NSPoint, grain: Grain) -> bool {
        let Some((line, new)) = self.sliders.held.borrow().as_ref().map(|h| {
            (h.line, slide::number((p.x - h.by - h.track.origin.x) / h.track.size.width, h.range, h.track.size.width, grain))
        }) else { return false };
        // Only the whole way is something to take back, not each step of it.
        let undo = self.view().undoManager();
        if let Some(u) = &undo { u.disableUndoRegistration() }
        self.write_number(line, &new);
        if let Some(u) = &undo { u.enableUndoRegistration() }
        true
    }
    /// Puts a number in the place of that of a line, and the cursor back to where it was.
    fn write_number(&self, line: usize, new: &str) {
        let Some((w, old, _)) = self.number_of(line) else { return };
        if old == new { return }
        let text = self.text();
        let start: usize = text.split('\n').take(line).map(|l| units(l) + 1).sum();
        let from = start + units(&text.split('\n').nth(line).unwrap_or("")[..w.from]);
        let v = self.view();
        let range = self.sliders.held.borrow().as_ref().map(|h| h.range);
        if let Some(r) = range { self.sliders.ranges.borrow_mut().insert(w.name, (r, new.into())); }
        self.put(new, NSRange::new(from, old.len()));
        let Some((caret, before)) = self.sliders.held.borrow().as_ref().map(|h| (h.caret, h.before.len())) else { return };
        let at = |x: usize| if x >= from + before { x + new.len() - before } else { x.min(from + new.len()) };
        let (a, b) = (at(caret.location), at(caret.location + caret.length));
        v.setSelectedRange(NSRange::new(a, b - a));
    }
    pub fn slide_end(&self) -> bool {
        let Some((line, before, range)) = self.sliders.held.borrow().as_ref().map(|h| (h.line, h.before.clone(), h.range)) else { return false };
        let v = self.view();
        if let Some((w, now, _)) = self.number_of(line) && now != before {
            // Back without a trace, then the whole way at once.
            let undo = v.undoManager();
            if let Some(u) = &undo { u.disableUndoRegistration() }
            self.write_number(line, &before);
            if let Some(u) = &undo { u.enableUndoRegistration() }
            v.breakUndoCoalescing();
            self.write_number(line, &now);
            v.breakUndoCoalescing();
            // At its end the range opens up.
            if w.value != 0.0 && (w.value == range.1 || w.value == range.0) { self.sliders.ranges.borrow_mut().remove(&w.name); }
        }
        *self.sliders.held.borrow_mut() = None;
        self.sliders.windows.borrow_mut().clear();
        self.save_text();
        v.setNeedsDisplay(true);
        true
    }
    pub fn slide_near(&self, p: Option<NSPoint>) -> bool {
        let now = p.and_then(|p| self.slider_at(p)).map(|s| s.0);
        if now != self.sliders.near.replace(now) {
            self.view().setNeedsDisplay(true);
            match now.and_then(|l| self.number_of(l)) {
                Some((w, _, (lo, hi))) => self.say(Some((w.name, format!("{lo} to {hi} · drag changes the number, ⌥ finer, ⇧ whole · # 0..10 after the line sets the range")))),
                None => self.hint(),
            }
        }
        #[allow(deprecated)]
        if now.is_some() { NSCursor::resizeLeftRightCursor().set() }
        now.is_some()
    }
    /// The window of a plot that nobody zoomed.
    pub fn calm_window(&self, line: usize, w: plot::Window) -> plot::Window {
        if !self.sliding() { return w }
        let mut held = self.sliders.windows.borrow_mut();
        let old = held.get(&line).copied().unwrap_or(w);
        let new = [w[0], w[1], w[2].min(old[2]), w[3].max(old[3])];
        held.insert(line, new);
        new
    }
    /// The numbers that a plot or a diagram uses and that lie far above it.
    pub(super) fn knobs(&self, lines: &[&str], rows: &[Shown], can: &[bool], at: usize) -> Vec<usize> {
        if rows[at].plot.is_none() { return vec![] }
        let diagram = rows[at].diagram.is_some();
        let head = if diagram { (0..at).rev().find(|i| !rows[*i].row.within).unwrap_or(at) } else { at };
        let used: HashSet<&str> = lines[head..=at].iter().flat_map(|l| slide::names(l)).collect();
        let mut seen = HashSet::new();
        let mut found: Vec<usize> = (0..head).rev().filter(|i| rows[*i].row.defines.as_deref().is_some_and(|n| used.contains(n) && seen.insert(n)) && can[*i] && (diagram || at - i > FAR)).collect();
        found.reverse();
        found
    }
    pub fn forget_above(&self) { self.sliders.above.borrow_mut().clear() }
    /// Sliders in the free part of the line above a plot, as many as fit.
    pub fn draw_knobs(&self, plot: usize, knobs: &[usize], from: f64, field: NSRect, t: &Theme, fonts: &Fonts, size: f64) {
        self.sliders.above.borrow_mut().retain(|a| a.0 != plot);
        let (name, digits) = (fonts.get(Style::Italic, size), mono(size * 0.72));
        let (room, y) = (measure("0", &digits) * 6.0, field.origin.y - size * 0.62);
        let mut right = field.origin.x + field.size.width;
        for line in knobs.iter().rev() {
            let Some((w, now, _)) = self.number_of(*line) else { continue };
            let label = measure(&w.name, &name);
            let left = right - room - size * (SHORT + 1.4) - label;
            if left < from { break }
            write(&w.name, &name, t.ink, left, y);
            let r = rect(left + label + size * 0.8, y - size * 0.28, size * SHORT, 1.0);
            self.draw_slider(*line, r, t, size);
            write(&format!("{now}{}", w.power), &digits, t.unit, r.origin.x + r.size.width + size * 0.6, y);
            self.sliders.above.borrow_mut().push((plot, *line, r));
            right = left - size * 1.2;
        }
    }
    pub fn draw_own_slider(&self, line: usize, t: &Theme, size: f64) {
        if let Some(r) = self.track(line) { self.draw_slider(line, r, t, size) }
    }
    fn draw_slider(&self, line: usize, r: NSRect, t: &Theme, size: f64) {
        let Some((w, _, (lo, hi))) = self.number_of(line) else { return };
        let held = self.sliders.held.borrow().as_ref().is_some_and(|h| h.line == line);
        let bright = held || self.sliders.near.get() == Some(line);
        let at = |x: f64| r.origin.x + r.size.width * ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
        let (zero, x) = (at(0.0), at(w.value));
        fill(r, t.dim.fade(if bright { 0.9 } else { 0.45 }), 0.0);
        for end in [r.origin.x, r.origin.x + r.size.width] { fill(rect(end - 0.5, r.origin.y - 2.5, 1.0, 6.0), t.dim.fade(if bright { 0.9 } else { 0.45 }), 0.0) }
        let c = t.signal.fade(if bright { 1.0 } else { 0.55 });
        glowing(t.signal, if bright { t.glow } else { 0.0 }, || {
            fill(rect(zero.min(x), r.origin.y - 0.5, (x - zero).abs(), 2.0), c, 0.0);
            let k = size * if bright { 0.36 } else { 0.28 };
            let y = r.origin.y + 0.5;
            let d = NSBezierPath::new();
            d.moveToPoint(NSPoint::new(x - k, y));
            for (a, b) in [(x, y - k), (x + k, y), (x, y + k)] { d.lineToPoint(NSPoint::new(a, b)) }
            d.closePath();
            c.color().setFill();
            d.fill();
        });
    }
    #[cfg(debug_assertions)]
    pub fn slider_point(&self, line: usize, part: f64) -> NSPoint {
        // From 100 on: the slider above a plot
        let r = if line < 100 { self.track(line) } else { self.sliders.above.borrow().iter().find(|a| a.1 == line - 100).map(|a| a.2) }.expect("the line has a slider");
        NSPoint::new(r.origin.x + r.size.width * part, r.origin.y)
    }
}
