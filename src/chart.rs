//! Draws plots, and keeps where they are on the screen for the mouse.
use crate::{
    diagram::Diagram,
    ink::*,
    layout::{Block, Layout},
    plot::{self, Plot, Window},
    theme::{Rgb, Theme},
    wires,
};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::rc::Rc;

/// A plot on the screen.
#[derive(Clone)]
pub struct Place {
    pub line: usize,
    /// The line of text it belongs to.
    pub code: String,
    pub plot: Rc<Plot>,
    pub window: Window,
    /// All of it, and the field of the curves.
    pub outer: NSRect,
    pub field: NSRect,
    /// Where the names of the curves end
    pub free: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Field,
    X,
    Y,
}
impl Place {
    /// The strips with the numbers belong to their axis.
    pub fn strip(&self, part: Part) -> NSRect {
        let (o, f) = (self.outer, self.field);
        let low = f.origin.y + f.size.height;
        match part {
            Part::Field => f,
            Part::X => rect(f.origin.x, low, f.size.width, o.origin.y + o.size.height - low + 4.0),
            Part::Y => rect(o.origin.x - 10.0, f.origin.y, f.origin.x - o.origin.x + 10.0, f.size.height),
        }
    }
    pub fn part(&self, p: NSPoint) -> Option<Part> {
        [Part::Field, Part::X, Part::Y].into_iter().find(|k| inside(p, self.strip(*k)))
    }
    /// Values at a point.
    pub fn at(&self, p: NSPoint) -> (f64, f64) {
        let ([x0, x1, y0, y1], f) = (self.window, self.field);
        (x0 + (p.x - f.origin.x) / f.size.width * (x1 - x0), y1 - (p.y - f.origin.y) / f.size.height * (y1 - y0))
    }
    /// The window after a movement of the paper by so many points.
    pub fn moved(&self, dx: f64, dy: f64) -> Window {
        let [x0, x1, y0, y1] = self.window;
        let (x, y) = (dx / self.field.size.width * (x1 - x0), dy / self.field.size.height * (y1 - y0));
        [x0 - x, x1 - x, y0 + y, y1 + y]
    }
}
pub fn height(width: f64, size: f64) -> f64 {
    (width * 0.46).clamp(size * 13.0, size * 24.0)
}

pub struct Look<'a> {
    pub t: &'a Theme,
    pub fonts: &'a Fonts,
    pub size: f64,
    pub hover: Option<NSPoint>,
    /// An older plot that waits for its successor.
    pub faint: bool,
    /// Room for sliders in the line of the names
    pub sliders: bool,
}
pub fn draw(line: usize, code: &str, plot: &Rc<Plot>, window: Window, outer: NSRect, k: &Look) -> Place {
    let (t, size) = (k.t, k.size);
    let font = mono(size * 0.72);
    let letter = measure("0", &font);
    let (ux, uy) = (plot.unit(0, &window), plot.unit(1, &window));
    let [x0, x1, y0, y1] = window;
    let layout = Layout { m: k.fonts };
    let names: Vec<Block> = if plot.curves.len() > 1 || plot.signals { plot.curves.iter().map(|c| { let b = layout.lay(&c.name, size); let s = (size * 1.25 / b.height()).min(1.0); scaled(b, s) }).collect() } else { vec![] };

    // Height first: the labels of y decide how much room is left for x.
    let nothing = uy.name.is_empty() && (-3..6).contains(&((y0.abs().max(y1.abs()) / uy.factor).log10().floor() as i32));
    let head = size * if !names.is_empty() || k.sliders { 2.0 } else if nothing { 0.5 } else { 1.6 };
    let foot = size * 1.5;
    let h = outer.size.height - head - foot;
    let ys = plot::ticks(y0 / uy.factor, y1 / uy.factor, h, 0.0, false);
    let left = ys.at.iter().map(|a| a.1.chars().count()).max().unwrap_or(0) as f64 * letter + 10.0;
    let field = rect(outer.origin.x + left, outer.origin.y + head, (outer.size.width - left - 6.0).max(40.0), h);
    let (fx, fy, w) = (field.origin.x, field.origin.y, field.size.width);
    let mut place = Place { line, code: code.into(), plot: plot.clone(), window, outer, field, free: fx };

    let label = |power: &str, unit: &str| [power.trim_start_matches('·'), unit].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" ");
    // The name of x stands at the end of its axis; labels keep away from it.
    let xs = plot::ticks(x0 / ux.factor, x1 / ux.factor, w, letter, plot.pi_ticks(0));
    let small = k.fonts.get(crate::layout::Style::Italic, size * 0.95);
    let unit = label(&xs.power, &ux.name);
    let unit = if unit.is_empty() { unit } else { format!(" / {unit}") };
    let name_width = measure(&plot.x, &small) + measure(&unit, &font);
    let name_at = fx + w - name_width;
    fill(field, t.panel, 3.0);
    if let Some(p) = k.hover && let Some(part @ (Part::X | Part::Y)) = place.part(p) { fill(place.strip(part), t.signal.fade(0.1), 4.0) }
    let base = fy + h + size * 1.05;
    for (at, text) in &xs.at {
        let x = (fx + at * w).round();
        if x > fx + 1.0 && x < fx + w - 1.0 { fill(rect(x, fy, 1.0, h), t.line, 0.0) }
        let tw = measure(text, &font);
        let tx = (x - tw / 2.0).max(fx - left);
        if tx + tw < name_at - 8.0 { write(text, &font, t.unit, tx, base) }
    }
    write(&plot.x, &small, t.ink, name_at, base);
    write(&unit, &font, t.unit, name_at + measure(&plot.x, &small), base);
    for (at, text) in &ys.at {
        let y = (fy + (1.0 - at) * h).round();
        if y > fy + 1.0 && y < fy + h - 1.0 { fill(rect(fx, y, w, 1.0), t.line, 0.0) }
        write(text, &font, t.unit, fx - 7.0 - measure(text, &font), y + size * 0.26);
    }
    // Where x or y is zero
    if x0 < 0.0 && x1 > 0.0 { fill(rect((fx - x0 / (x1 - x0) * w).round(), fy, 1.0, h), t.dim, 0.0) }
    if y0 < 0.0 && y1 > 0.0 { fill(rect(fx, (fy + y1 / (y1 - y0) * h).round(), w, 1.0), t.dim, 0.0) }

    let mut x = fx;
    let top = fy - size * 0.62;
    let unit = label(&ys.power, &uy.name);
    if !unit.is_empty() {
        write(&unit, &font, t.unit, x, top);
        x += measure(&unit, &font) + size * 1.4;
    }
    for (i, b) in names.iter().enumerate() {
        if x + size * 1.5 + b.width > fx + w { break }
        fill(rect(x, top - size * 0.34, size * 1.05, 2.5), t.curves[i], 1.2);
        formula(b, k.fonts, t, Paint::Input, x + size * 1.45, top);
        x += size * 3.0 + b.width;
    }
    place.free = x;

    NSGraphicsContext::saveGraphicsState_class();
    NSBezierPath::clipRect(field);
    for i in (0..plot.curves.len()).rev() {
        let c = t.curves[i].fade(if k.faint { 0.35 } else { 1.0 });
        let path = NSBezierPath::new();
        path.setLineWidth(2.0);
        path.setLineJoinStyle(NSLineJoinStyle::Round);
        path.setLineCapStyle(NSLineCapStyle::Round);
        for l in plot.trace(i, window, w, h) {
            path.moveToPoint(NSPoint::new(fx + l[0].0, fy + l[0].1));
            l[1..].iter().for_each(|p| path.lineToPoint(NSPoint::new(fx + p.0, fy + p.1)));
        }
        glowing(c, t.glow * 0.8, || { c.color().setStroke(); path.stroke() });
    }
    NSGraphicsContext::restoreGraphicsState_class();
    if let Some(p) = k.hover.filter(|p| inside(*p, field)) { readout(&place, p, k, &ux, &uy, &font) }
    place
}
/// The values under the pointer.
fn readout(place: &Place, p: NSPoint, k: &Look, ux: &plot::Unit, uy: &plot::Unit, font: &NSFont) {
    let (t, size, f, [x0, x1, y0, y1]) = (k.t, k.size, place.field, place.window);
    let (x, _) = place.at(p);
    fill(rect(p.x.round(), f.origin.y, 1.0, f.size.height), t.unit.fade(0.6), 0.0);
    let with = |s: String, unit: &str| if unit.is_empty() { s } else { format!("{s} {unit}") };
    let mut rows: Vec<(Option<Rgb>, String)> = vec![(None, format!("{} = {}", place.plot.x, with(plot::readable(x / ux.factor, (x1 - x0) / ux.factor / f.size.width), &ux.name)))];
    for (i, c) in place.plot.curves.iter().enumerate() {
        let y = c.at(x);
        let text = if y.is_finite() { with(plot::readable(y / uy.factor, (y1 - y0) / uy.factor / 5000.0), &uy.name) } else { "no value".into() };
        rows.push((Some(t.curves[i]), text));
        let at = f.origin.y + (y1 - y) / (y1 - y0) * f.size.height;
        if y.is_finite() && at >= f.origin.y && at <= f.origin.y + f.size.height {
            fill(rect(p.x - 6.0, at - 6.0, 12.0, 12.0), t.panel, 6.0);
            fill(rect(p.x - 4.0, at - 4.0, 8.0, 8.0), t.curves[i], 4.0);
        }
    }
    let row = size * 1.25;
    let w = rows.iter().map(|r| measure(&r.1, font) + if r.0.is_some() { size * 1.3 } else { 0.0 }).fold(0.0, f64::max) + size * 1.2;
    let h = rows.len() as f64 * row + size * 0.6;
    let bx = if p.x + 16.0 + w < f.origin.x + f.size.width { p.x + 16.0 } else { p.x - 16.0 - w };
    let by = (p.y - h - 10.0).max(f.origin.y + 6.0).min(f.origin.y + f.size.height - h - 6.0);
    let b = rect(bx, by, w, h);
    fill(b, t.back.fade(0.94), 5.0);
    frame(b, t.line, 5.0);
    for (i, (c, text)) in rows.iter().enumerate() {
        let y = by + size * 0.3 + row * (i as f64 + 0.76);
        let mut x = bx + size * 0.6;
        if let Some(c) = c { fill(rect(x, y - size * 0.32, size * 0.85, 2.5), *c, 1.2); x += size * 1.3 }
        write(text, font, if c.is_some() { t.ink } else { t.unit }, x, y);
    }
}

/// A plot for a document: on white, in the colours for paper, with the window that it has on the screen.
pub struct Printed {
    diagram: Option<Rc<Diagram>>,
    /// How far its blocks were moved, in sizes of the text
    moves: Vec<(f64, f64)>,
    plot: Rc<Plot>,
    window: Window,
    size: f64,
}
define_class!(
    // SAFETY: NSView allows subclasses.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "CalcPrinted"]
    #[ivars = Printed]
    struct PrintedView;
    impl PrintedView {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool { true }
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _: NSRect) {
            let p = self.ivars();
            fill(self.bounds(), Rgb(0xFFFFFF, 1.0), 0.0);
            let t = Theme { panel: Rgb(0xFFFFFF, 1.0), ..crate::theme::PAPER };
            let look = Look { t: &t, fonts: &Fonts::new(p.size), size: p.size, hover: None, faint: false, sliders: false };
            let b = self.bounds();
            let mut top = 2.0;
            if let Some(d) = &p.diagram {
                let s = scheme(d, &p.moves, look.fonts, p.size);
                let k = s.scale(b.size.width - 6.0);
                let left = (b.size.width - s.width * k) / 2.0;
                wires::draw(&s, d, &p.plot, NSPoint::new(left, top), k, &wires::Look { t: &t, fonts: look.fonts, size: p.size, hover: None, faint: false });
                top += s.height * k + p.size;
            }
            draw(0, "", &p.plot, p.window, rect(2.0, top, b.size.width - 6.0, b.size.height - 2.0 - top), &look);
        }
    }
);
/// PDF keeps its lines at every size; PNG has three dots for a point.
fn scheme(d: &Diagram, moves: &[(f64, f64)], fonts: &Fonts, size: f64) -> wires::Scheme {
    let by: Vec<_> = moves.iter().map(|m| (m.0 * size, m.1 * size)).collect();
    wires::arrange(&d.blocks, &|i| d.signals[i].shown(), fonts, size).moved(&by, size, 454.0)
}
pub fn printed(plot: &Rc<Plot>, diagram: Option<(&Rc<Diagram>, &[(f64, f64)])>, window: Window, shape: f64, pdf: bool, mtm: MainThreadMarker) -> Option<Retained<NSData>> {
    let size = 12.0;
    let above = diagram.map_or(0.0, |(d, moves)| {
        let s = scheme(d, moves, &Fonts::new(size), size);
        s.height * s.scale(454.0) + size
    });
    let r = rect(0.0, 0.0, 460.0, (460.0 * shape + above).round());
    let v = PrintedView::alloc(mtm).set_ivars(Printed { diagram: diagram.map(|d| d.0.clone()), moves: diagram.map_or(vec![], |d| d.1.to_vec()), plot: plot.clone(), window, size });
    // SAFETY: the designated initialiser of NSView
    let v: Retained<PrintedView> = unsafe { msg_send![super(v), initWithFrame: r] };
    if pdf { return Some(v.dataWithPDFInsideRect(r)) }
    // SAFETY: no data is given, so AppKit makes room for it
    let rep = unsafe { NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
        NSBitmapImageRep::alloc(), std::ptr::null_mut(), r.size.width as isize * 3, r.size.height as isize * 3, 8, 4, true, false, NSDeviceRGBColorSpace, 0, 0) }?;
    rep.setSize(r.size);
    v.cacheDisplayInRect_toBitmapImageRep(r, &rep);
    // SAFETY: no properties are needed for PNG
    unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }
}
