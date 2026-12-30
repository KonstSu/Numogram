//! Drawing: fonts, text with its baseline, and formulas.
use crate::{
    layout::{Block, Mark, Measure, Style},
    theme::{Rgb, Theme},
};
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::{cell::RefCell, collections::HashMap};

pub struct Fonts {
    pub input: Retained<NSFont>,
    known: RefCell<HashMap<(bool, u64), Retained<NSFont>>>,
    /// Widths of words: asking AppKit is what takes the time of a keystroke.
    widths: RefCell<HashMap<(bool, u64), HashMap<String, f64>>>,
}
impl Fonts {
    pub fn new(size: f64) -> Fonts {
        Fonts { input: mono(size), known: RefCell::default(), widths: RefCell::default() }
    }
    pub fn get(&self, style: Style, size: f64) -> Retained<NSFont> {
        let key = (style == Style::Italic, size.to_bits());
        self.known.borrow_mut().entry(key).or_insert_with(|| {
            let names: [&str; 2] = if key.0 { ["STIXTwoText-Italic", "TimesNewRomanPS-ItalicMT"] } else { ["STIXTwoText", "TimesNewRomanPSMT"] };
            names.iter().find_map(|n| NSFont::fontWithName_size(&NSString::from_str(n), size)).unwrap_or_else(|| NSFont::systemFontOfSize(size))
        }).clone()
    }
}
impl Measure for Fonts {
    fn width(&self, text: &str, style: Style, size: f64) -> f64 {
        let mut all = self.widths.borrow_mut();
        let known = all.entry((style == Style::Italic, size.to_bits())).or_default();
        if let Some(w) = known.get(text) { return *w }
        if known.len() > 20_000 { known.clear() }
        let w = measure(text, &self.get(style, size));
        known.insert(text.into(), w);
        w
    }
}
pub fn mono(size: f64) -> Retained<NSFont> {
    // SAFETY: a plain constant of AppKit
    NSFont::monospacedSystemFontOfSize_weight(size, unsafe { NSFontWeightRegular })
}
pub type Attributes = Retained<NSDictionary<NSAttributedStringKey, AnyObject>>;
pub fn attributes(font: &NSFont, color: Rgb) -> Attributes {
    // SAFETY: keys of AppKit with the kinds of values they expect
    unsafe { NSDictionary::from_slices(&[NSFontAttributeName, NSForegroundColorAttributeName], &[font as &AnyObject, &*color.color() as &AnyObject]) }
}
pub fn measure(text: &str, font: &NSFont) -> f64 {
    let a = unsafe { NSDictionary::from_slices(&[NSFontAttributeName], &[font as &AnyObject]) };
    unsafe { NSString::from_str(text).sizeWithAttributes(Some(&a)) }.width
}
/// Text with its baseline at y.
pub fn write(text: &str, font: &NSFont, color: Rgb, x: f64, y: f64) {
    unsafe { NSString::from_str(text).drawAtPoint_withAttributes(NSPoint::new(x, y - font.ascender()), Some(&attributes(font, color))) };
}
/// Shortened with … to a width.
pub fn fit(text: &str, font: &NSFont, width: f64) -> String {
    if measure(text, font) <= width { return text.into() }
    let c: Vec<char> = text.chars().collect();
    let (mut low, mut high) = (0, c.len());
    while low < high {
        let m = (low + high).div_ceil(2);
        if measure(&(c[..m].iter().collect::<String>() + "…"), font) <= width { low = m } else { high = m - 1 }
    }
    c[..low].iter().collect::<String>().trim_end().to_string() + "…"
}
pub fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
pub fn inside(p: NSPoint, r: NSRect) -> bool {
    p.x >= r.origin.x && p.y >= r.origin.y && p.x < r.origin.x + r.size.width && p.y < r.origin.y + r.size.height
}
pub fn fill(r: NSRect, color: Rgb, round: f64) {
    color.color().setFill();
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(r, round, round).fill();
}
pub fn frame(r: NSRect, color: Rgb, round: f64) {
    color.color().setStroke();
    let p = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect(r.origin.x + 0.5, r.origin.y + 0.5, r.size.width - 1.0, r.size.height - 1.0), round, round);
    p.setLineWidth(1.0);
    p.stroke();
}
/// Light around what is drawn inside.
pub fn glowing(color: Rgb, strength: f64, draw: impl FnOnce()) {
    if strength <= 0.0 { return draw() }
    NSGraphicsContext::saveGraphicsState_class();
    let s = NSShadow::new();
    s.setShadowOffset(NSSize::new(0.0, 0.0));
    s.setShadowBlurRadius(9.0);
    s.setShadowColor(Some(&color.fade(strength).color()));
    s.set();
    draw();
    NSGraphicsContext::restoreGraphicsState_class();
}

/// Who wrote a formula decides its colours.
#[derive(Clone, Copy)]
pub enum Paint {
    Input,
    Output,
    One(Rgb),
}
pub fn formula(b: &Block, fonts: &Fonts, t: &Theme, paint: Paint, x: f64, y: f64) {
    let color = |s: Option<Style>| match (paint, s) {
        (Paint::One(c), _) => c,
        (Paint::Output, Some(Style::Unit | Style::Sign)) => t.signal.fade(0.72),
        (Paint::Output, _) => t.signal,
        (Paint::Input, Some(Style::Italic)) => t.name_ink,
        (Paint::Input, Some(Style::Function)) => t.function,
        (Paint::Input, Some(Style::Unit)) => t.unit,
        (Paint::Input, Some(Style::Sign)) => t.sign,
        (Paint::Input, Some(Style::Roman)) => t.ink,
        (Paint::Input, None) => t.sign,
    };
    let line = color(None).color();
    for (mx, my, m) in &b.marks {
        let at = |p: &(f64, f64)| NSPoint::new(x + mx + p.0, y + my + p.1);
        let path = NSBezierPath::new();
        match m {
            Mark::Text(s, style, size) => {
                write(s, &fonts.get(*style, *size), color(Some(*style)), x + mx, y + my);
                continue;
            }
            Mark::Line(l, w) => {
                path.setLineWidth(*w);
                path.moveToPoint(at(&l[0]));
                l[1..].iter().for_each(|p| path.lineToPoint(at(p)));
            }
            Mark::Curve([a, c, b], w) => {
                path.setLineWidth(*w);
                path.moveToPoint(at(a));
                path.curveToPoint_controlPoint1_controlPoint2(at(b), at(&((a.0 + 2.0 * c.0) / 3.0, (a.1 + 2.0 * c.1) / 3.0)), at(&((b.0 + 2.0 * c.0) / 3.0, (b.1 + 2.0 * c.1) / 3.0)));
            }
        }
        line.setStroke();
        path.stroke();
    }
}
pub fn join(mut a: Block, b: Block) -> Block {
    let x = a.width;
    (a.width, a.up, a.down) = (x + b.width, a.up.max(b.up), a.down.max(b.down));
    a.marks.extend(b.marks.into_iter().map(|(mx, y, m)| (mx + x, y, m)));
    a
}
pub fn below(mut a: Block, b: Block, gap: f64) -> Block {
    let y = a.down + gap + b.up;
    (a.width, a.down) = (a.width.max(b.width), y + b.down);
    a.marks.extend(b.marks.into_iter().map(|(x, my, m)| (x, my + y, m)));
    a
}
pub fn scaled(b: Block, k: f64) -> Block {
    let p = |(x, y): (f64, f64)| (x * k, y * k);
    let marks = b.marks.into_iter().map(|(x, y, m)| (x * k, y * k, match m {
        Mark::Text(t, s, z) => Mark::Text(t, s, z * k),
        Mark::Line(l, w) => Mark::Line(l.into_iter().map(p).collect(), w * k),
        Mark::Curve(c, w) => Mark::Curve(c.map(p), w * k),
    })).collect();
    Block { width: b.width * k, up: b.up * k, down: b.down * k, marks }
}
