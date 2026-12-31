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
    /// The block and its input at each end; none where a signal ends in its name
    to: Vec<Option<(usize, usize)>>,
    /// The whole way to each end
    ways: Vec<Vec<P>>,
    dots: Vec<P>,
    /// The name of the signal, and where its text begins
    name: Option<(Box_, P)>,
}
pub struct Scheme {
    pub width: f64,
    pub height: f64,
    pub blocks: Vec<Placed>,
    pub nets: Vec<Net>,
    /// Where the blocks stand if nobody moves them
    pub home: Vec<P>,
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
                    Item::Block(b) => { net.ends.push(((tx, ty), sign(&blocks[b], s.2))); net.to.push(Some((b, s.2))) }
                    Item::End(_) => { net.ends.push(((tx, ty), None)); net.to.push(None) }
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
                        net.to.push(Some((j, k)));
                        rises.push(p.x);
                    } else {
                        let n = lanes[column[j]].iter().position(|l| *l == Lane::Up(j, k)).unwrap();
                        let (up, ty) = (lane_x[column[j]][n], port_y(j, k, &y));
                        let tx = p.x - edge(p, ty);
                        net.lines.push(vec![(sx, sy), (l, sy), (l, floor), (up, floor), (up, ty), (tx, ty)]);
                        net.ends.push(((tx, ty), sign(&blocks[j], k)));
                        net.to.push(Some((j, k)));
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
        net.ways = net.ends.iter().map(|(end, _)| {
            let same = |a: P, b: P| (a.0 - b.0).abs() < 0.1 && (a.1 - b.1).abs() < 0.6;
            let mut way = vec![*end];
            // Back from piece to piece
            for _ in 0..columns + 1 {
                let first = way[0];
                let Some(l) = net.lines.iter().find(|l| same(*l.last().unwrap(), first)) else { break };
                way.splice(0..1, l.iter().copied());
            }
            straight(way)
        }).collect();
        nets.push(net);
    }
    let height = low + size * (0.9 + 0.62 * returning.len() as f64);
    let home = placed.iter().map(|p| (p.x, p.y)).collect();
    Scheme { width, height, blocks: placed, nets, home }
}
/// Without the points between which nothing turns.
fn straight(w: Vec<P>) -> Vec<P> {
    let mut out: Vec<P> = vec![];
    for p in w {
        if out.last().is_some_and(|q| (q.0 - p.0).abs() < 0.01 && (q.1 - p.1).abs() < 0.01) { continue }
        if let [.., a, b] = out[..] && ((a.0 - b.0).abs() < 0.01 && (b.0 - p.0).abs() < 0.01 || (a.1 - b.1).abs() < 0.01 && (b.1 - p.1).abs() < 0.01) { out.pop(); }
        out.push(p);
    }
    out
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

/// What the mouse can take: a block, or a wire by the input it leads to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    Block(usize),
    Wire(usize, usize),
}
fn far(p: P, a: P, b: P) -> f64 {
    let (x, y) = (p.0.clamp(a.0.min(b.0), a.0.max(b.0)), p.1.clamp(a.1.min(b.1), a.1.max(b.1)));
    (p.0 - x).hypot(p.1 - y)
}
/// Whether a way goes through a block.
fn through(w: &[P], b: &Placed, room: f64) -> bool {
    w.windows(2).any(|s| s[0].0.min(s[1].0) < b.x + b.w / 2.0 + room && s[0].0.max(s[1].0) > b.x - b.w / 2.0 - room && s[0].1.min(s[1].1) < b.y + b.h / 2.0 + room && s[0].1.max(s[1].1) > b.y - b.h / 2.0 - room)
}
impl Scheme {
    /// Small enough for the sheet.
    pub fn scale(&self, width: f64) -> f64 {
        (width / self.width).min(1.0)
    }
    pub fn block_at(&self, p: P) -> Option<usize> {
        self.blocks.iter().position(|b| (p.0 - b.x).abs() <= b.w / 2.0 && (p.1 - b.y).abs() <= b.h / 2.0)
    }
    /// The wire at a point: whose it is, and where it leads. On a common part it is the one that ends first.
    pub fn wire_at(&self, p: P, near: f64) -> Option<(usize, Option<(usize, usize)>)> {
        let mut best: Option<(f64, f64, usize, usize)> = None;
        for (i, n) in self.nets.iter().enumerate() {
            for (k, w) in n.ways.iter().enumerate() {
                let Some((s, d)) = w.windows(2).map(|s| far(p, s[0], s[1])).enumerate().min_by(|a, b| a.1.total_cmp(&b.1)) else { continue };
                if d > near { continue }
                let rest: f64 = w[s + 1..].windows(2).map(|s| (s[0].0 - s[1].0).hypot(s[0].1 - s[1].1)).sum::<f64>() + (p.0 - w[s + 1].0).hypot(p.1 - w[s + 1].1);
                if best.is_none_or(|b| d < b.0 - 0.5 || d < b.0 + 0.5 && rest < b.1) { best = Some((d, rest, i, k)) }
            }
        }
        best.map(|(_, _, i, k)| (i, self.nets[i].to[k]))
    }
    /// The net at a point, if it has a name to say.
    pub fn net_at(&self, p: P, near: f64) -> Option<usize> {
        self.block_at(p).or_else(|| self.wire_at(p, near).map(|w| w.0)).filter(|i| self.nets[*i].signal.is_some())
    }
    pub fn way(&self, block: usize, input: usize) -> Option<&Vec<P>> {
        self.nets.iter().find_map(|n| n.to.iter().position(|t| *t == Some((block, input))).map(|k| &n.ways[k]))
    }
    /// Where the output of a block is.
    pub fn output(&self, i: usize) -> P {
        let b = &self.blocks[i];
        (b.x + b.w / 2.0, b.y)
    }
    /// Whether a block may stand there, clear of the others.
    pub fn free(&self, i: usize, x: f64, y: f64, room: f64) -> bool {
        let a = &self.blocks[i];
        self.blocks.iter().enumerate().all(|(j, b)| i == j || (x - b.x).abs() >= (a.w + b.w) / 2.0 + room || (y - b.y).abs() >= (a.h + b.h) / 2.0 + room)
    }
    /// The nearest height at which a wire of this block runs straight.
    pub fn level(&self, i: usize, y: f64, near: f64) -> f64 {
        let now = self.blocks[i].y;
        let mut all = vec![];
        for (j, n) in self.nets.iter().enumerate() {
            for (e, to) in n.ends.iter().zip(&n.to) {
                let Some((b, _)) = to else { continue };
                if *b == i && j != i { all.push(self.blocks[j].y - (e.0.1 - now)) }
                if j == i && *b != i { all.push(e.0.1) }
            }
        }
        all.into_iter().filter(|v| (v - y).abs() < near).min_by(|a, b| (a - y).abs().total_cmp(&(b - y).abs())).unwrap_or(y)
    }
    /// Blocks that were moved by hand, by so much from where they would stand. Their wires find new ways round everything.
    pub fn moved(mut self, by: &[P], size: f64, room: f64) -> Scheme {
        let wide = self.width.max(room);
        let mut went = vec![false; self.blocks.len()];
        for (i, d) in by.iter().enumerate().take(self.blocks.len()) {
            if d.0.hypot(d.1) < 0.5 { continue }
            let (b, n) = (&mut self.blocks[i], &mut self.nets[i]);
            let right = n.name.as_ref().map_or(b.x + b.w / 2.0, |(l, p)| (p.0 + l.width).max(b.x + b.w / 2.0));
            // The first column keeps a little room for wires that come from behind.
            let x = d.0.clamp((b.w / 2.0 + size * 1.3 - b.x).min(0.0), (wide - right).max(0.0));
            let y = d.1.max((b.h / 2.0 + size * 0.7 - b.y).min(0.0));
            b.x += x;
            b.y += y;
            if let Some((_, p)) = &mut n.name { *p = (p.0 + x, p.1 + y) }
            for (e, to) in n.ends.iter_mut().zip(&n.to) { if to.is_none() { e.0 = (e.0.0 + x, e.0.1 + y) } }
            for m in self.nets.iter_mut() {
                for (e, to) in m.ends.iter_mut().zip(&m.to) { if to.is_some_and(|t| t.0 == i) { e.0 = (e.0.0 + x, e.0.1 + y) } }
            }
            went[i] = true;
        }
        if !went.contains(&true) { return self }
        // The inputs of a sum lie in the order of where they come from.
        let mut other = vec![false; self.nets.len()];
        for b in 0..self.blocks.len() {
            let mut ends: Vec<(usize, usize)> = self.nets.iter().enumerate().flat_map(|(i, n)| n.to.iter().enumerate().filter(|(_, t)| t.is_some_and(|t| t.0 == b)).map(move |(k, _)| (i, k))).collect();
            ends.retain(|(i, k)| self.nets[*i].ends[*k].0.0 < self.blocks[b].x - 0.1);
            if !went[b] && !ends.iter().any(|e| went[e.0]) || !self.blocks[b].round { continue }
            let mut ports: Vec<P> = ends.iter().map(|(i, k)| self.nets[*i].ends[*k].0).collect();
            ports.sort_by(|a, b| a.1.total_cmp(&b.1));
            ends.sort_by(|a, b| self.blocks[a.0].y.total_cmp(&self.blocks[b.0].y));
            for ((i, k), p) in ends.into_iter().zip(ports) { if self.nets[i].ends[k].0 != p { self.nets[i].ends[k].0 = p; other[i] = true } }
        }
        let again: Vec<bool> = self.nets.iter().enumerate().map(|(i, n)| other[i] || went[n.from] || n.to.iter().flatten().any(|t| went[t.0]) || n.ways.iter().any(|w| (0..went.len()).any(|b| went[b] && through(w, &self.blocks[b], size * 0.2)))).collect();
        let low = self.blocks.iter().map(|b| b.y + b.h / 2.0).fold(self.height - size, f64::max);
        let (wide, high) = (self.blocks.iter().map(|b| b.x + b.w / 2.0 + size).fold(self.width, f64::max), low + size * 2.4);
        for (i, _) in again.iter().enumerate().filter(|a| *a.1) { self.nets[i].ways.clear() }
        for i in (0..self.nets.len()).filter(|i| again[*i]) {
            let from = self.output(i);
            let mut ways: Vec<Vec<P>> = vec![];
            let n = &self.nets[i];
            // The nearest first: the others branch off from it.
            let mut order: Vec<usize> = (0..n.ends.len()).collect();
            let away = |k: usize| (n.ends[k].0.0 - from.0).abs() + (n.ends[k].0.1 - from.1).abs();
            order.sort_by(|a, b| away(*a).total_cmp(&away(*b)));
            let mut made = vec![vec![]; order.len()];
            for k in order {
                let end = n.ends[k].0;
                // Into a sum from below where that was so
                let up = n.to[k].is_some_and(|(b, _)| (self.blocks[b].x - end.0).abs() < 0.1);
                let others: Vec<&Vec<P>> = self.nets.iter().enumerate().filter(|(j, _)| *j != i).flat_map(|(_, n)| &n.ways).collect();
                let w = route(&self.blocks, &others, &ways, from, end, up, wide, high, size);
                ways.push(w.clone());
                made[k] = w;
            }
            let n = &mut self.nets[i];
            n.dots = forks(&made);
            n.lines = made.clone();
            n.ways = made;
        }
        let bottom = self.nets.iter().flat_map(|n| n.ways.iter().flatten()).map(|p| p.1).fold(self.blocks.iter().map(|b| b.y + b.h / 2.0).fold(0.0, f64::max), f64::max);
        self.height = bottom + size * 0.9;
        self.width = self.nets.iter().flat_map(|n| n.ways.iter().flatten()).map(|p| p.0 + 2.0).chain(self.nets.iter().filter_map(|n| n.name.as_ref().map(|(l, p)| p.0 + l.width))).fold(self.width, f64::max);
        self
    }
}
/// Points where a net parts: three ways or more meet.
fn forks(ways: &[Vec<P>]) -> Vec<P> {
    let mut out: Vec<P> = vec![];
    for p in ways.iter().flatten() {
        let mut ways_out = [false; 4];
        for s in ways.iter().flat_map(|w| w.windows(2)) {
            if far(*p, s[0], s[1]) > 0.3 { continue }
            for q in s {
                let (dx, dy) = (q.0 - p.0, q.1 - p.1);
                if dx > 0.6 { ways_out[0] = true } else if dx < -0.6 { ways_out[1] = true } else if dy > 0.6 { ways_out[2] = true } else if dy < -0.6 { ways_out[3] = true }
            }
        }
        if ways_out.iter().filter(|w| **w).count() > 2 && !out.iter().any(|o| (o.0 - p.0).hypot(o.1 - p.1) < 1.0) { out.push(*p) }
    }
    out
}
/// The cheapest way with right angles: short, few turns, not along other wires, gladly along its own.
#[allow(clippy::too_many_arguments)]
fn route(blocks: &[Placed], others: &[&Vec<P>], own: &[Vec<P>], from: P, end: P, up: bool, wide: f64, high: f64, size: f64) -> Vec<P> {
    let stub = size * 0.55;
    let start = (from.0 + stub, from.1);
    let goal = if up { (end.0, end.1 + stub) } else { (end.0 - stub, end.1) };
    let step = size * 0.5;
    // A little to the left of everything there is still a way.
    let axis = |from: i32, to: f64, more: Vec<f64>| {
        let mut v: Vec<f64> = (from..=(to / step) as i32).map(|i| i as f64 * step).filter(|v| more.iter().all(|m| (m - v).abs() > step * 0.45)).chain(more.iter().copied()).collect();
        v.sort_by(f64::total_cmp);
        v.dedup();
        v
    };
    let (xs, ys) = {
        // The turns of its own other ways are places to turn as well.
        let turns = || own.iter().filter(|w| w.len() > 2).flat_map(|w| &w[1..w.len() - 1]);
        let near = |v: f64, a: f64, b: f64| v != a && v != b && ((v - a).abs() < 0.01 || (v - b).abs() < 0.01);
        (axis(-1, wide.max(goal.0).max(start.0), turns().map(|p| p.0).filter(|v| !near(*v, start.0, goal.0)).chain([start.0, goal.0]).collect()),
         axis(0, high.max(goal.1), turns().map(|p| p.1).filter(|v| !near(*v, start.1, goal.1)).chain([start.1, goal.1]).collect()))
    };
    let (w, h) = (xs.len(), ys.len());
    let room = size * 0.35;
    let mut wall = vec![false; w * h];
    for b in blocks {
        for (j, y) in ys.iter().enumerate().filter(|(_, y)| (**y - b.y).abs() < b.h / 2.0 + room) {
            let _ = y;
            for (i, _) in xs.iter().enumerate().filter(|(_, x)| (**x - b.x).abs() < b.w / 2.0 + room) { wall[j * w + i] = true }
        }
    }
    // What a step to the right, and one down, costs more
    let (mut right, mut down) = (vec![1.0; w * h], vec![1.0; w * h]);
    let (mut over, mut under) = (vec![0.0; w * h], vec![0.0; w * h]);
    let mut lay = |ways: &mut dyn Iterator<Item = &Vec<P>>, mine: bool| {
        for s in ways.flat_map(|w| w.windows(2)) {
            let (a, b) = ((s[0].0.min(s[1].0), s[0].1.min(s[1].1)), (s[0].0.max(s[1].0), s[0].1.max(s[1].1)));
            let flat = b.0 - a.0 > b.1 - a.1;
            let near = if mine { 0.1 } else { size * 0.3 };
            for j in 0..h { for i in 0..w {
                let (x, y) = (xs[i], ys[j]);
                let n = j * w + i;
                if flat {
                    if (y - a.1).abs() < near && i + 1 < w && x < b.0 - 0.1 && xs[i + 1] > a.0 + 0.1 { right[n] = if mine { 0.25 } else { 9.0 } }
                    if !mine && j + 1 < h && y < a.1 && ys[j + 1] >= a.1 && x > a.0 && x < b.0 { under[n] += size * 1.2 }
                } else {
                    if (x - a.0).abs() < near && j + 1 < h && y < b.1 - 0.1 && ys[j + 1] > a.1 + 0.1 { down[n] = if mine { 0.25 } else { 9.0 } }
                    if !mine && i + 1 < w && x < a.0 && xs[i + 1] >= a.0 && y > a.1 && y < b.1 { over[n] += size * 1.2 }
                }
            } }
        }
    };
    lay(&mut others.iter().copied(), false);
    lay(&mut own.iter(), true);
    let find = |v: &[f64], x: f64| v.iter().position(|a| *a == x).unwrap();
    let (first, last) = (find(&ys, start.1) * w + find(&xs, start.0), find(&ys, goal.1) * w + find(&xs, goal.0));
    // Directions: right, down, left, up
    let mut best = vec![f64::INFINITY; w * h * 4];
    let mut before = vec![usize::MAX; w * h * 4];
    let mut open = std::collections::BinaryHeap::new();
    let key = |c: f64| std::cmp::Reverse((c * 1000.0) as u64);
    best[first * 4] = 0.0;
    open.push((key(0.0), first * 4));
    let into = if up { 3 } else { 0 };
    let mut found = None;
    while let Some((k, s)) = open.pop() {
        if k < key(best[s]) { continue }
        let (n, d) = (s / 4, s % 4);
        // The last bit goes on into the block: anything but back is a way to arrive.
        if n == last && d != (into + 2) % 4 { found = Some(s); break }
        let (i, j) = (n % w, n / w);
        for e in 0..4 {
            if (e + 2) % 4 == d { continue }
            let (to, cost) = match e {
                0 if i + 1 < w => (n + 1, (xs[i + 1] - xs[i]) * right[n] + over[n]),
                1 if j + 1 < h => (n + w, (ys[j + 1] - ys[j]) * down[n] + under[n]),
                2 if i > 0 => (n - 1, (xs[i] - xs[i - 1]) * right[n - 1] + over[n - 1]),
                3 if j > 0 => (n - w, (ys[j] - ys[j - 1]) * down[n - w] + under[n - w]),
                _ => continue,
            };
            if wall[to] && to != last { continue }
            let c = best[s] + cost + if e == d { 0.0 } else { size * 1.1 };
            let t = to * 4 + e;
            if c < best[t] - 1e-9 { best[t] = c; before[t] = s; open.push((key(c), t)) }
        }
    }
    let mut way = vec![end];
    match found {
        Some(mut s) => loop {
            way.push((xs[s / 4 % w], ys[s / 4 / w]));
            if before[s] == usize::MAX { break }
            s = before[s];
        },
        // Walled in: straight through is better than no wire.
        None => way.extend([goal, (start.0, goal.1), start]),
    }
    way.push(from);
    way.reverse();
    straight(way)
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
pub fn rounded(path: &NSBezierPath, l: &[P], r: f64) {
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

    fn check(s: &Scheme, blocks: &[Block], text: &str) {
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
        assert!(ends >= blocks.iter().map(|b| b.inputs.len()).sum::<usize>(), "{text}: a wire is missing");
    }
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
            check(&s, &d.blocks, text);
            // Every block moved to many places, alone and with another
            for i in 0..s.blocks.len() {
                for (n, by) in [(0.0, 60.0), (0.0, 110.0), (70.0, 90.0), (-60.0, 80.0), (-200.0, 130.0), (30.0, -20.0)].into_iter().enumerate() {
                    if !s.free(i, (s.blocks[i].x + by.0).max(s.blocks[i].x.min(s.blocks[i].w / 2.0 + 20.8)), (s.blocks[i].y + by.1).max(s.blocks[i].h / 2.0 + 11.2), 16.0) { continue }
                    let mut all = vec![(0.0, 0.0); s.blocks.len()];
                    all[i] = by;
                    if n == 1 { let k = (i + 1) % all.len(); if k != i { all[k] = (0.0, 260.0) } }
                    let m = arrange(&d.blocks, &|i| d.signals[i].shown(), &Even, 16.0).moved(&all, 16.0, 700.0);
                    check(&m, &d.blocks, &format!("{text}\n{i} by {by:?}"));
                }
            }
        }
    }
}
