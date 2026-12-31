//! Draws a diagram: finds places for the blocks from left to right, and ways for the wires with right angles.
use crate::{
    diagram::{Block, Diagram, Kind},
    expr::Ex,
    ink::*,
    layout::{Block as Box_, Layout, Measure, Style},
    plot::{self, Plot},
    theme::{Rgb, Theme},
};
use objc2::AnyThread;
use objc2_app_kit::*;
use objc2_foundation::*;
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

type P = (f64, f64);
#[derive(Clone, Debug)]
pub struct Placed {
    /// Middle, width, height
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    label: Option<Box_>,
    round: bool,
}
/// All ways of what comes out of one block.
#[derive(Clone, Debug, Default)]
pub struct Net {
    pub from: usize,
    pub signal: Option<usize>,
    pub lines: Vec<Vec<P>>,
    /// Ends, with a minus where it is taken away
    ends: Vec<(P, Option<bool>)>,
    dots: Vec<P>,
    /// The name of the signal, and where its text begins
    name: Option<(Box_, P)>,
}
pub struct Scheme {
    pub width: f64,
    pub height: f64,
    pub blocks: Vec<Placed>,
    pub nets: Vec<Net>,
}

/// Something in a column: a block, a wire that passes, or the open end of a signal.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
enum Item {
    Block(usize),
    Pass(usize, usize),
    End(usize),
}
/// Which connections lead back, seen from the sources.
fn backwards(b: &[Block]) -> HashSet<(usize, usize)> {
    let next = |i: usize| (0..b.len()).filter(move |j| b[*j].inputs.iter().any(|f| f.0 == i));
    let mut back = HashSet::new();
    let mut state = vec![0u8; b.len()];
    fn visit(i: usize, next: &dyn Fn(usize) -> Vec<usize>, state: &mut [u8], back: &mut HashSet<(usize, usize)>) {
        state[i] = 1;
        for j in next(i) {
            match state[j] { 0 => visit(j, next, state, back), 1 => { back.insert((i, j)); } _ => {} }
        }
        state[i] = 2;
    }
    let next = |i: usize| next(i).collect::<Vec<_>>();
    for i in (0..b.len()).filter(|i| b[*i].inputs.is_empty()).chain(0..b.len()) {
        if state[i] == 0 { visit(i, &next, &mut state, &mut back) }
    }
    back
}

pub fn arrange(blocks: &[Block], names: &dyn Fn(usize) -> Ex, m: &dyn Measure, size: f64) -> Scheme {
    let layout = Layout { m };
    let text = size * 0.92;
    let count = blocks.len();
    let back = backwards(blocks);
    let ahead = |i: usize| blocks[i].inputs.iter().enumerate().filter(|(_, f)| !back.contains(&(f.0, i))).map(|(k, f)| (k, f.0)).collect::<Vec<_>>();

    // Column by the longest way from a source; a source stands right before what needs it.
    let mut column = vec![0usize; count];
    for _ in 0..count {
        for i in 0..count { for (_, f) in ahead(i) { column[i] = column[i].max(column[f] + 1) } }
    }
    for i in 0..count {
        if ahead(i).is_empty() && let Some(c) = (0..count).filter(|j| ahead(*j).iter().any(|f| f.1 == i)).map(|j| column[j]).min() { column[i] = c - 1 }
    }
    let feeds = |i: usize| (0..count).any(|j| blocks[j].inputs.iter().any(|f| f.0 == i));
    let last_named = (0..count).rev().find(|i| blocks[*i].signal.is_some());
    let ends: Vec<usize> = (0..count).filter(|i| !feeds(*i) || Some(*i) == last_named).collect();
    let columns = (0..count).map(|i| column[i] + usize::from(ends.contains(&i))).max().unwrap_or(0) + 1;

    let mut placed: Vec<Placed> = blocks.iter().enumerate().map(|(i, b)| {
        let ports = blocks[i].inputs.len() as f64;
        match &b.kind {
            Kind::Sum | Kind::Times => {
                let h = (ports * size * 0.95).max(size * 1.7);
                Placed { x: 0.0, y: 0.0, w: size * 1.7, h, label: None, round: true }
            }
            Kind::Source(e) | Kind::Pass(e) => {
                let l = match e { Ex::Sym(f) if crate::expr::PLAIN.contains(&&**f) || &**f == "step" => layout.text(f, Style::Function, text), e => layout.lay(e, text) };
                // A long formula gets smaller, but not without end.
                let k = (size * 16.0 / l.width).min(1.0);
                let l = scaled(l, k);
                Placed { x: 0.0, y: 0.0, w: (l.width + size * 1.1).max(size * 2.0), h: (l.height() + size * 0.8).max(size * 2.0).max(ports * size * 0.95), label: Some(l), round: false }
            }
        }
    }).collect();

    // Wires that pass a column get a place in it.
    let mut items: Vec<Vec<Item>> = vec![vec![]; columns];
    for i in 0..count { items[column[i]].push(Item::Block(i)) }
    // From an item to an item of the next column; for a block with the number of its input
    let mut steps: Vec<(Item, Item, usize)> = vec![];
    let mut lead = |from: usize, to: Item, at: usize, k: usize, items: &mut Vec<Vec<Item>>| {
        let mut before = Item::Block(from);
        for c in column[from] + 1..at {
            let p = Item::Pass(from, c);
            if !items[c].contains(&p) { items[c].push(p); steps.push((before, p, 0)) }
            before = p;
        }
        steps.push((before, to, k));
    };
    for i in 0..count { for (k, f) in ahead(i) { lead(f, Item::Block(i), column[i], k, &mut items) } }
    for i in &ends { items[columns - 1].push(Item::End(*i)); lead(*i, Item::End(*i), columns - 1, 0, &mut items) }

    let mut y: BTreeMap<Item, f64> = BTreeMap::new();
    let tall = |i: &Item, p: &[Placed]| match i { Item::Block(b) => p[*b].h, _ => size * 1.1 };
    for l in &items { let mut at = 0.0; for i in l { let h = tall(i, &placed); y.insert(*i, at + h / 2.0); at += h + size } }
    // Where the inputs of a block sit, from its middle: in the order of where they come from.
    let heights: Vec<f64> = placed.iter().map(|p| p.h).collect();
    let ports = |i: usize, y: &BTreeMap<Item, f64>, steps: &[(Item, Item, usize)]| -> Vec<f64> {
        let k = blocks[i].inputs.len();
        let from = |n: usize| steps.iter().find(|s| s.1 == Item::Block(i) && s.2 == n).map_or(f64::INFINITY, |s| y[&s.0]);
        let mut order: Vec<usize> = (0..k).collect();
        order.sort_by(|a, b| from(*a).total_cmp(&from(*b)).then(a.cmp(b)));
        let gap = if matches!(blocks[i].kind, Kind::Sum | Kind::Times) { size * 0.95 } else { (heights[i] / k.max(1) as f64).min(size * 1.6) };
        let mut at = vec![0.0; k];
        for (row, n) in order.iter().enumerate() { at[*n] = (row as f64 - (k as f64 - 1.0) / 2.0) * gap }
        at
    };
    for round in 0..8 {
        let forth = round % 2 == 0;
        let all: Vec<usize> = if forth { (0..columns).collect() } else { (0..columns).rev().collect() };
        for c in all {
            let mut want: Vec<(f64, Item)> = items[c].iter().map(|i| {
                let near: Vec<f64> = if forth {
                    let p = if let Item::Block(b) = i { ports(*b, &y, &steps) } else { vec![0.0] };
                    steps.iter().filter(|s| s.1 == *i).map(|s| y[&s.0] - p.get(s.2).unwrap_or(&0.0)).collect()
                } else {
                    steps.iter().filter(|s| s.0 == *i).map(|s| y[&s.1] + if let Item::Block(b) = s.1 { ports(b, &y, &steps)[s.2] } else { 0.0 }).collect()
                };
                (if near.is_empty() { y[i] } else { near.iter().sum::<f64>() / near.len() as f64 }, *i)
            }).collect();
            want.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            // As near to the wish as their sizes allow: groups that touch move together.
            let mut groups: Vec<(f64, f64, usize)> = vec![];
            let (mut offsets, mut at, mut before) = (vec![], 0.0, 0.0);
            for (n, (w, i)) in want.iter().enumerate() {
                let h = tall(i, &placed);
                if n > 0 { at += (before + h) / 2.0 + size * 0.7 }
                before = h;
                offsets.push(at);
                groups.push((w - at, 1.0, n));
                while let [.., a, b] = groups[..] && a.0 > b.0 {
                    groups.pop();
                    *groups.last_mut().unwrap() = ((a.0 * a.1 + b.0 * b.1) / (a.1 + b.1), a.1 + b.1, a.2);
                }
            }
            for (g, k) in groups.iter().enumerate() {
                let to = groups.get(g + 1).map_or(want.len(), |n| n.2);
                for n in k.2..to { y.insert(want[n].1, k.0 + offsets[n]); }
            }
            items[c] = want.into_iter().map(|w| w.1).collect();
        }
    }
    // A single input comes in straight where there is room.
    for c in 1..columns {
        for n in 0..items[c].len() {
            let i = items[c][n];
            let mut into = steps.iter().filter(|s| s.1 == i);
            let (Some(s), None) = (into.next(), into.next()) else { continue };
            let port = if let Item::Block(b) = i { ports(b, &y, &steps)[s.2] } else { 0.0 };
            let want = y[&s.0] - port;
            let free = |o: Option<&Item>| o.is_none_or(|o| (y[o] - want).abs() >= (tall(o, &placed) + tall(&i, &placed)) / 2.0 + size * 0.4 && (y[o] < want) == (y[o] < y[&i]));
            if free(n.checked_sub(1).map(|n| &items[c][n])) && free(items[c].get(n + 1)) { y.insert(i, want); }
        }
    }
    let top = items.iter().flatten().map(|i| y[i] - tall(i, &placed) / 2.0).fold(f64::INFINITY, f64::min);
    let head = size * 0.7;
    for v in y.values_mut() { *v += head - top }
    let low = items.iter().flatten().map(|i| y[i] + tall(i, &placed) / 2.0).fold(0.0, f64::max);

    // Vertical lanes between the columns. Gap c stands before column c.
    #[derive(Clone, Copy, PartialEq)]
    enum Lane { Out(Item), Up(usize, usize) }
    let step = size * 0.62;
    let returning: Vec<usize> = (0..count).filter(|i| back.iter().any(|b| b.0 == *i)).collect();
    let port_y = |i: usize, k: usize, y: &BTreeMap<Item, f64>| y[&Item::Block(i)] + ports(i, y, &steps)[k];
    let target = |s: &(Item, Item, usize)| match s.1 { Item::Block(b) => port_y(b, s.2, &y), i => y[&i] };
    let mut lanes: Vec<Vec<Lane>> = vec![vec![]; columns + 1];
    for c in 0..columns {
        let mut out: Vec<(f64, Lane)> = items[c].iter().filter_map(|i| {
            let bends = steps.iter().filter(|s| s.0 == *i).any(|s| (target(s) - y[i]).abs() > 0.5);
            let returns = matches!(i, Item::Block(b) if returning.contains(b));
            (bends || returns).then(|| {
                // What goes down turns first if it stands low, what goes up if it stands high.
                let down = returns || steps.iter().filter(|s| s.0 == *i).map(|s| target(s) - y[i]).sum::<f64>() > 0.0;
                (if down { -y[i] } else { y[i] }, Lane::Out(*i))
            })
        }).collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        lanes[c + 1].extend(out.into_iter().map(|o| o.1));
    }
    // From below into the sum, where nothing stands in the way; else up in a lane before it
    let below = |j: usize| matches!(blocks[j].kind, Kind::Sum | Kind::Times) && items[column[j]].last() == Some(&Item::Block(j)) && blocks[j].inputs.iter().filter(|f| back.contains(&(f.0, j))).count() == 1;
    for j in 0..count { for (k, f) in blocks[j].inputs.iter().enumerate() { if back.contains(&(f.0, j)) && !below(j) { lanes[column[j]].push(Lane::Up(j, k)) } } }

    // Width of the gaps: the lanes, and the names that stand on the wires
    let small = size * 0.95;
    let named: BTreeMap<usize, Box_> = (0..count).filter_map(|i| Some((i, layout.lay(&names(blocks[i].signal?), small)))).collect();
    let mut x = 0.0;
    let mut lane_x: Vec<Vec<f64>> = vec![vec![]; columns + 1];
    let mut left = vec![0.0; columns + 1];
    for c in 0..=columns {
        let name = if c == 0 { 0.0 } else { items[c - 1].iter().filter_map(|i| if let Item::Block(b) = i { named.get(b).filter(|_| !ends.contains(b) || c < columns).map(|n| n.width + size * 0.7) } else { None }).fold(0.0, f64::max) };
        if c > 0 && c < columns || !lanes[c].is_empty() {
            let from = x + (size * 0.8).max(name);
            for n in 0..lanes[c].len() { lane_x[c].push(from + n as f64 * step) }
            x = from + (lanes[c].len().max(1) - 1) as f64 * step + size * 1.1;
        }
        if c == columns { break }
        left[c] = x;
        let w = items[c].iter().map(|i| match i { Item::Block(b) => placed[*b].w, Item::End(b) => named.get(b).map_or(0.0, |n| n.width) + size * 0.3, _ => 0.0 }).fold(0.0, f64::max);
        for i in &items[c] { if let Item::Block(b) = i { placed[*b].x = x + w / 2.0; placed[*b].y = y[i] } }
        x += w;
        left[c + 1] = x;
    }
    let width = x;

    let mut nets = vec![];
    for i in 0..count {
        let mut net = Net { from: i, signal: blocks[i].signal, ..Default::default() };
        let mut open = vec![Item::Block(i)];
        while let Some(at) = open.pop() {
            let c = match at { Item::Block(b) => column[b], Item::Pass(_, c) => c, Item::End(_) => continue };
            let sy = y[&at];
            let sx = match at { Item::Block(b) => placed[b].x + placed[b].w / 2.0, _ => left[c] };
            let lane = lanes[c + 1].iter().position(|l| *l == Lane::Out(at)).map(|n| lane_x[c + 1][n]);
            let mut turns = vec![];
            for s in steps.iter().filter(|s| s.0 == at) {
                let ty = target(s);
                let tx = match s.1 { Item::Block(b) => placed[b].x - edge(&placed[b], ty), Item::Pass(_, there) => left[there], Item::End(_) => left[c + 1] - size * 0.25 };
                net.lines.push(match lane { Some(l) if (ty - sy).abs() > 0.5 => vec![(sx, sy), (l, sy), (l, ty), (tx, ty)], _ => vec![(sx, sy), (tx, ty)] });
                turns.push(ty);
                match s.1 {
                    Item::Block(b) => net.ends.push(((tx, ty), sign(&blocks[b], s.2))),
                    Item::End(_) => net.ends.push(((tx, ty), None)),
                    p => open.push(p),
                }
            }
            if let Some(l) = lane && let Item::Block(b) = at && let Some(n) = returning.iter().position(|r| *r == b) {
                let floor = low + size * (0.75 + 0.62 * n as f64);
                turns.push(floor);
                let to: Vec<(usize, usize)> = (0..count).flat_map(|j| blocks[j].inputs.iter().enumerate().filter(move |(_, f)| f.0 == b).map(move |(k, _)| (j, k))).filter(|(j, _)| back.contains(&(b, *j))).collect();
                let mut rises = vec![];
                for (j, k) in to {
                    let p = &placed[j];
                    if below(j) {
                        net.lines.push(vec![(sx, sy), (l, sy), (l, floor), (p.x, floor), (p.x, p.y + p.h / 2.0)]);
                        net.ends.push(((p.x, p.y + p.h / 2.0), sign(&blocks[j], k)));
                        rises.push(p.x);
                    } else {
                        let n = lanes[column[j]].iter().position(|l| *l == Lane::Up(j, k)).unwrap();
                        let (up, ty) = (lane_x[column[j]][n], port_y(j, k, &y));
                        let tx = p.x - edge(p, ty);
                        net.lines.push(vec![(sx, sy), (l, sy), (l, floor), (up, floor), (up, ty), (tx, ty)]);
                        net.ends.push(((tx, ty), sign(&blocks[j], k)));
                        rises.push(up);
                    }
                }
                rises.sort_by(f64::total_cmp);
                rises.dedup();
                net.dots.extend(rises.iter().skip(1).map(|x| (*x, floor)));
            }
            if let Some(l) = lane {
                let mut all = turns.clone();
                all.push(sy);
                all.sort_by(f64::total_cmp);
                all.dedup_by(|a, b| (*a - *b).abs() < 0.5);
                for (n, v) in all.iter().enumerate() {
                    let beside = usize::from((v - sy).abs() < 0.5) + usize::from(turns.iter().any(|t| (t - v).abs() < 0.5));
                    if beside + usize::from(n > 0) + usize::from(n + 1 < all.len()) > 2 { net.dots.push((l, *v)) }
                }
            }
        }
        if let Some(b) = named.get(&i) {
            let p = &placed[i];
            net.name = Some((b.clone(), if ends.contains(&i) { (left[columns - 1] + size * 0.1, y[&Item::End(i)] + size * 0.28) } else { (p.x + p.w / 2.0 + size * 0.3, p.y - size * 0.3 - b.down) }));
        }
        nets.push(net);
    }
    let height = low + size * (0.9 + 0.62 * returning.len() as f64);
    Scheme { width, height, blocks: placed, nets }
}
fn sign(b: &Block, input: usize) -> Option<bool> {
    matches!(b.kind, Kind::Sum).then(|| b.inputs[input].1)
}
/// Half the width of a block at a height: a sum has round sides.
fn edge(p: &Placed, y: f64) -> f64 {
    if !p.round { return p.w / 2.0 }
    let r = p.w / 2.0;
    let out = ((y - p.y).abs() - (p.h / 2.0 - r)).max(0.0).min(r);
    (r * r - out * out).sqrt()
}

impl Scheme {
    /// Small enough for the sheet.
    pub fn scale(&self, width: f64) -> f64 {
        (width / self.width).min(1.0)
    }
    /// The net at a point, if it has a name to say.
    pub fn net_at(&self, p: P, near: f64) -> Option<usize> {
        let far = |a: P, b: P| {
            let (x, y) = (p.0.clamp(a.0.min(b.0), a.0.max(b.0)), p.1.clamp(a.1.min(b.1), a.1.max(b.1)));
            (p.0 - x).hypot(p.1 - y)
        };
        self.nets.iter().enumerate().filter(|(_, n)| n.signal.is_some())
            .map(|(i, n)| {
                let block = &self.blocks[n.from];
                let on = (p.0 - block.x).abs() < block.w / 2.0 && (p.1 - block.y).abs() < block.h / 2.0;
                (if on { 0.0 } else { n.lines.iter().flat_map(|l| l.windows(2)).map(|s| far(s[0], s[1])).fold(f64::INFINITY, f64::min) }, i)
            })
            .filter(|n| n.0 <= near).min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1)
    }
}

pub struct Look<'a> {
    pub t: &'a Theme,
    pub fonts: &'a Fonts,
    pub size: f64,
    pub hover: Option<usize>,
    pub faint: bool,
}
/// Colour of a signal: that of its curve below, if it has one.
fn colour(net: &Net, d: &Diagram, plot: &Plot, t: &Theme) -> Rgb {
    net.signal.and_then(|s| { let x = d.signals[s].shown(); plot.curves.iter().position(|c| c.name == x) }).map_or(t.unit.fade(0.75), |i| t.curves[i])
}
pub fn draw(s: &Scheme, d: &Rc<Diagram>, plot: &Plot, at: NSPoint, scale: f64, k: &Look) {
    let (t, size) = (k.t, k.size);
    NSGraphicsContext::saveGraphicsState_class();
    let move_ = NSAffineTransform::init(NSAffineTransform::alloc());
    move_.translateXBy_yBy(at.x, at.y);
    move_.scaleBy(scale);
    move_.concat();
    let dim = |c: Rgb| if k.faint { c.fade(0.35) } else { c };
    // The one under the pointer comes last, above the others.
    let mut order: Vec<usize> = (0..s.nets.len()).collect();
    order.sort_by_key(|i| (Some(*i) == k.hover, s.nets[*i].signal.is_some()));
    for i in order {
        let n = &s.nets[i];
        let lit = Some(i) == k.hover;
        let c = dim(if lit { t.signal } else { colour(n, d, plot, t) });
        let path = NSBezierPath::new();
        path.setLineWidth(if lit { 2.0 } else { 1.4 });
        path.setLineJoinStyle(NSLineJoinStyle::Round);
        for l in &n.lines { rounded(&path, l, size * 0.32) }
        let heads = NSBezierPath::new();
        for ((x, y), _) in &n.ends {
            // Into a sum from below, else from the left
            let up = n.lines.iter().any(|l| l.last() == Some(&(*x, *y)) && l[l.len() - 2].0 == *x);
            let (a, b) = (size * 0.42, size * 0.19);
            let p = |dx: f64, dy: f64| if up { NSPoint::new(x + dy, y - dx) } else { NSPoint::new(x + dx, y + dy) };
            heads.moveToPoint(p(0.0, 0.0));
            heads.lineToPoint(p(-a, -b));
            heads.lineToPoint(p(-a * 0.72, 0.0));
            heads.lineToPoint(p(-a, b));
            heads.closePath();
        }
        glowing(c, if n.signal.is_some() { t.glow * 0.8 } else { 0.0 }, || {
            c.color().setStroke();
            path.stroke();
            c.color().setFill();
            heads.fill();
            for (x, y) in &n.dots { fill(rect(x - 2.6, y - 2.6, 5.2, 5.2), c, 2.6) }
        });
    }
    for (i, (p, b)) in s.blocks.iter().zip(&d.blocks).enumerate() {
        let r = rect(p.x - p.w / 2.0, p.y - p.h / 2.0, p.w, p.h);
        let lit = k.hover == Some(i);
        let round = if p.round { p.w / 2.0 } else { size * 0.3 };
        let source = matches!(b.kind, Kind::Source(_));
        if !source { fill(r, t.cell, round); frame(r, dim(if lit { t.signal } else if p.round { t.unit.fade(0.8) } else { t.dim }), round) }
        match (&b.kind, &p.label) {
            (Kind::Sum | Kind::Times, _) => {
                let text = if b.kind == Kind::Sum { "Σ" } else { "×" };
                let f = k.fonts.get(Style::Roman, size * 0.95);
                write(text, &f, dim(t.ink), p.x - measure(text, &f) / 2.0, p.y + size * 0.32);
            }
            (_, Some(l)) => {
                let paint = if k.faint { Paint::One(t.ink.fade(0.35)) } else { Paint::Input };
                let right = if source { p.x + p.w / 2.0 - l.width - size * 0.3 } else { p.x - l.width / 2.0 };
                formula(l, k.fonts, t, paint, right, p.y + (l.up - l.down) / 2.0);
            }
            _ => {}
        }
    }
    // Signs beside the arrows, names on the wires
    let f = mono(size * 0.78);
    for (i, n) in s.nets.iter().enumerate() {
        for ((x, y), minus) in &n.ends {
            if let Some(true) = minus {
                let up = n.lines.iter().any(|l| l.last() == Some(&(*x, *y)) && l[l.len() - 2].0 == *x);
                let (dx, dy) = if up { (size * 0.3, size * 0.75) } else { (-size * 0.75, -size * 0.25) };
                write("−", &f, dim(t.question), x + dx, y + dy);
            }
        }
        if let Some((b, (x, y))) = &n.name {
            let c = colour(n, d, plot, t);
            formula(b, k.fonts, t, Paint::One(dim(if k.hover == Some(i) { t.signal } else if c == t.unit.fade(0.75) { t.name_ink } else { c })), *x, *y);
        }
    }
    NSGraphicsContext::restoreGraphicsState_class();
}
fn rounded(path: &NSBezierPath, l: &[P], r: f64) {
    let p = |p: P| NSPoint::new(p.0, p.1);
    path.moveToPoint(p(l[0]));
    for w in l.windows(3) {
        let half = |a: P, b: P| (a.0 - b.0).hypot(a.1 - b.1) / 2.0;
        path.appendBezierPathWithArcFromPoint_toPoint_radius(p(w[1]), p(w[2]), r.min(half(w[0], w[1])).min(half(w[1], w[2])));
    }
    path.lineToPoint(p(*l.last().unwrap()));
}
/// The course of the signal under the pointer, small.
pub fn glance(d: &Rc<Diagram>, signal: usize, p: NSPoint, within: NSRect, k: &Look) {
    let (t, size) = (k.t, k.size);
    let one = plot::signals(d, &[signal]);
    let (w, h) = (size * 14.0, size * 6.4);
    let right = within.origin.x + within.size.width;
    let x = if p.x + 18.0 + w < right { p.x + 18.0 } else { (p.x - 18.0 - w).max(within.origin.x) };
    let r = rect(x, p.y + 18.0, w, h);
    fill(r, t.back.fade(0.96), 5.0);
    frame(r, t.dim, 5.0);
    let font = mono(size * 0.68);
    let name = scaled(Layout { m: k.fonts }.lay(&d.signals[signal].shown(), size * 0.95), 1.0);
    formula(&name, k.fonts, t, Paint::One(t.signal), x + size * 0.6, r.origin.y + size * 1.15);
    let u = one.unit(1, &one.window);
    let [x0, x1, y0, y1] = one.window;
    let value = |v: f64| format!("{} {}", plot::readable(v / u.factor, (y1 - y0) / u.factor / 500.0), u.name).trim_end().to_string();
    let end = value(one.curves[0].at(d.stops().unwrap_or(x1)));
    let end = format!("→ {end}");
    write(&end, &font, t.unit, r.origin.x + w - size * 0.6 - measure(&end, &font), r.origin.y + size * 1.1);
    let field = rect(x + size * 0.6, r.origin.y + size * 1.7, w - size * 1.2, h - size * 2.2);
    if y0 < 0.0 && y1 > 0.0 { fill(rect(field.origin.x, field.origin.y + y1 / (y1 - y0) * field.size.height, field.size.width, 1.0), t.line, 0.0) }
    let path = NSBezierPath::new();
    path.setLineWidth(1.6);
    path.setLineJoinStyle(NSLineJoinStyle::Round);
    for l in one.trace(0, [x0, x1, y0, y1], field.size.width, field.size.height) {
        let at = |p: &P| NSPoint::new(field.origin.x + p.0, field.origin.y + p.1);
        path.moveToPoint(at(&l[0]));
        l[1..].iter().for_each(|p| path.lineToPoint(at(p)));
    }
    glowing(t.signal, t.glow, || { t.signal.color().setStroke(); path.stroke() });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::{Sheet, View};
    struct Even;
    impl Measure for Even { fn width(&self, t: &str, _: Style, size: f64) -> f64 { t.chars().count() as f64 * size * 0.5 } }

    /// No block upon another, no wire through a block, every wire with right angles.
    #[test]
    fn tidy() {
        for text in [
            "diagram(t = 0..5)\n  e = 1 - y\n  u = 2 e + 0.5 int(e)\n  y = tf(1/(s^2 + s + 1), u)",
            "diagram(t = 0..5)\n  x'' = -x' - sin x\n  x(0) = 1",
            "diagram(t = 0..5)\n  a = sin t\n  b = cos t\n  y = a b + int(a) - 3 b",
            "diagram(t = 0..5)\n  x' = 10 (y - x)\n  y' = x (28 - z) - y\n  z' = x y - 8/3*z\n  x(0) = 1",
            "diagram(t = 0..5)\n  e = sin t - y\n  v = 3 e - w\n  w = tf(1/(s + 1), v)\n  y = int(w)\n  q = w + y + e",
            "diagram(t = 0..5)\n  y = 1",
        ] {
            let s = Sheet { digits: 12, ..Default::default() };
            let View::Diagram(d, _) = s.run(text).0.pop().unwrap().view else { panic!("{text}") };
            let s = arrange(&d.blocks, &|i| d.signals[i].shown(), &Even, 16.0);
            for (i, a) in s.blocks.iter().enumerate() {
                assert!(a.x - a.w / 2.0 >= -0.1 && a.x + a.w / 2.0 <= s.width + 0.1 && a.y - a.h / 2.0 >= 0.0 && a.y + a.h / 2.0 <= s.height, "{text}: {a:?}");
                for b in &s.blocks[i + 1..] { assert!((a.x - b.x).abs() >= (a.w + b.w) / 2.0 || (a.y - b.y).abs() >= (a.h + b.h) / 2.0, "{text}: {a:?} {b:?}") }
                for n in &s.nets { for l in &n.lines { for w in l.windows(2) {
                    assert!((w[0].0 - w[1].0).abs() < 0.6 || (w[0].1 - w[1].1).abs() < 0.6, "{text}: askew {w:?}");
                    let hits = w[0].0.min(w[1].0) < a.x + a.w / 2.0 - 1.0 && w[0].0.max(w[1].0) > a.x - a.w / 2.0 + 1.0 && w[0].1.min(w[1].1) < a.y + a.h / 2.0 - 1.0 && w[0].1.max(w[1].1) > a.y - a.h / 2.0 + 1.0;
                    let own = l.last() == Some(&w[1]);
                    assert!(!hits || own && a.round, "{text}: {w:?} runs through block {i} {a:?}");
                } } }
            }
            // Nothing hangs in the air.
            for n in &s.nets { for l in &n.lines {
                let e = *l.last().unwrap();
                assert!(n.ends.iter().any(|x| x.0 == e) || n.lines.iter().any(|o| (o[0].0 - e.0).abs() < 0.1 && (o[0].1 - e.1).abs() < 0.6), "{text}: loose end {e:?}");
            } }
            let ends: usize = s.nets.iter().map(|n| n.ends.len()).sum();
            assert!(ends >= d.blocks.iter().map(|b| b.inputs.len()).sum::<usize>(), "{text}: a wire is missing");
        }
    }
}
