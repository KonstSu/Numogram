//! Notebooks as files, and their export to Markdown and LaTeX. No window needed.
use crate::{
    expr::{Ex, tex_text},
    plot::Window,
    diagram::{Left, split},
    sheet::{Row, View, code, header, in_body, remark},
};
use std::collections::{BTreeMap, HashMap};

pub type Windows = HashMap<String, Window>;
const VIEW: &str = "#~ view ";
/// Blocks of diagrams that were moved: by the key of the diagram, then of the block; how far, in sizes of the text
pub type Places = BTreeMap<String, BTreeMap<String, [f64; 2]>>;
const PLACE: &str = "#~ place ";

/// A diagram is known by its name and its first signal, so that it keeps its places when anything else changes.
pub fn diagram_key(lines: &[&str], head: usize) -> Option<String> {
    let (name, _) = header(code(lines.get(head)?))?;
    let first = lines[head + 1..].iter().take_while(|l| in_body(l)).find_map(|l| match split(code(l)) { Ok((Left::Signal(x) | Left::Rate(x, _), _)) => Some(x), _ => None })?;
    Some(format!("{}/{first}", name.unwrap_or("")))
}
/// Those of diagrams that are in the text
pub fn used_places(text: &str, places: &Places) -> Places {
    let lines: Vec<&str> = text.split('\n').collect();
    if places.is_empty() { return Places::new() }
    (0..lines.len()).filter_map(|i| diagram_key(&lines, i)).filter_map(|k| Some((k.clone(), places.get(&k)?.clone()))).collect()
}

/// A notebook is the plain text of the sheet. Zoomed plots stand below it as remarks: `#~ view 3: x x y y`, the line counted from 1.
/// Moved blocks as well: `#~ place 3: block x y …`, with the line of the diagram.
pub fn to_file(text: &str, windows: &Windows, places: &Places) -> String {
    let mut out = text.to_string();
    for (i, line) in text.split('\n').enumerate() {
        if let Some([a, b, c, d]) = windows.get(code(line)).filter(|_| line.contains("plot") || in_body(line)) { out += &format!("\n{VIEW}{}: {a:e} {b:e} {c:e} {d:e}", i + 1) }
    }
    let lines: Vec<&str> = text.split('\n').collect();
    for i in 0..if places.is_empty() { 0 } else { lines.len() } {
        let Some(p) = diagram_key(&lines, i).and_then(|k| places.get(&k)).filter(|p| !p.is_empty()) else { continue };
        out += &format!("\n{PLACE}{}:{}", i + 1, p.iter().map(|(b, [x, y])| format!(" {b} {x} {y}")).collect::<String>());
    }
    out
}
pub fn from_file(file: &str) -> (String, Windows, Places) {
    let file = file.replace("\r\n", "\n");
    let file = file.trim_start_matches('\u{feff}');
    let mut lines: Vec<&str> = file.split('\n').collect();
    // An editor may have added a last line break.
    let ours = |l: &str| l.starts_with(VIEW) || l.starts_with(PLACE);
    let views = lines.iter().rposition(|l| !l.trim().is_empty()).is_some_and(|i| ours(lines[i]));
    if views { while lines.last().is_some_and(|l| l.trim().is_empty()) { lines.pop(); } }
    let (mut found, mut moved) = (vec![], vec![]);
    while let Some(l) = lines.pop_if(|l| ours(l)) {
        if let Some(l) = l.strip_prefix(VIEW) { found.push(l) } else if let Some(l) = l.strip_prefix(PLACE) { moved.push(l) }
    }
    let mut places = Places::new();
    for l in moved {
        let Some((n, p)) = l.split_once(':') else { continue };
        let Some(key) = n.trim().parse::<usize>().ok().and_then(|n| diagram_key(&lines, n.checked_sub(1)?)) else { continue };
        let p: Vec<&str> = p.split_whitespace().collect();
        let p = p.chunks_exact(3).filter_map(|c| Some((c[0].to_string(), [c[1].parse::<f64>().ok()?, c[2].parse().ok()?]))).filter(|p| p.1.iter().all(|v| v.is_finite() && v.abs() < 1e3)).collect();
        places.insert(key, p);
    }
    let mut windows = Windows::new();
    for l in found {
        let Some((n, w)) = l.split_once(':') else { continue };
        let w: Vec<f64> = w.split_whitespace().filter_map(|v| v.parse().ok()).filter(|v: &f64| v.is_finite()).collect();
        let line = n.trim().parse::<usize>().ok().and_then(|n| lines.get(n.checked_sub(1)?));
        if let Some(line) = line && let [a, b, c, d] = w[..] && a < b && c < d { windows.insert(code(line).into(), [a, b, c, d]); }
    }
    (lines.join("\n"), windows, places)
}
/// To see whether something changed since the last save (FNV-1a).
pub fn mark(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Format {
    Markdown,
    Latex,
}
impl Format {
    pub fn extension(self) -> &'static str {
        if self == Format::Markdown { "md" } else { "tex" }
    }
    pub fn picture(self) -> &'static str {
        if self == Format::Markdown { "png" } else { "pdf" }
    }
}
/// The document, and the lines whose plots belong into `folder` as plot-1, plot-2 …
pub fn export(text: &str, rows: &[Row], format: Format, folder: &str) -> (String, Vec<usize>) {
    let tex = format == Format::Latex;
    let (mut out, mut plots) = (vec![], vec![]);
    let formula = |s: String, long: bool| if !tex { format!("$$\n{s}\n$$") } else if long { format!("\\[\\fit{{{s}}}\\]") } else { format!("\\[{s}\\]") };
    let words = |s: &str| if tex { tex_text(s) } else { s.to_string() };
    let quiet = |s: &str| if tex { format!("{{\\small\\emph{{{}}}}}", tex_text(s)) } else { format!("*{s}*") };
    for (i, (line, row)) in text.split('\n').zip(rows).enumerate() {
        let said = remark(line).map(|r| line[r..].trim_start_matches(['#', '/', ' ']).trim()).filter(|r| !r.is_empty());
        if let Some(title) = line.trim_start().strip_prefix("##") {
            let title = title.trim_start_matches('#').trim();
            if !title.is_empty() { out.push(if tex { format!("\\section*{{{}}}", tex_text(title)) } else { format!("## {title}") }) }
            continue;
        }
        if code(line).is_empty() {
            if let Some(s) = said { out.push(words(s)) }
            continue;
        }
        let behind = said.map(|s| format!(" \\qquad \\text{{{}}}", tex_text(s))).unwrap_or_default();
        match (&row.view, &row.typed) {
            (View::Diagram(..), Some(typed)) => {
                plots.push(i);
                out.push(formula(typed.latex() + &behind, false));
                let file = format!("{folder}/plot-{}.{}", plots.len(), format.picture());
                out.push(if tex { format!("\\begin{{center}}\n\\includegraphics[width=\\linewidth]{{\\detokenize{{{file}}}}}\n\\end{{center}}") } else { format!("![diagram]({})", address(&file)) });
            }
            (View::Plot(p), _) => {
                plots.push(i);
                // Several curves have their names in the picture.
                if let [one] = &p.curves[..] { out.push(formula(format!("y={}{behind}", one.name.latex()), false)) } else if let Some(s) = said { out.push(words(s)) }
                let file = format!("{folder}/plot-{}.{}", plots.len(), format.picture());
                out.push(if tex { format!("\\begin{{center}}\n\\includegraphics[width=\\linewidth]{{\\detokenize{{{file}}}}}\n\\end{{center}}") } else { format!("![{}]({})", code(line).replace(['[', ']'], ""), address(&file)) });
            }
            (View::Error(e, _), _) => out.push(if tex { format!("\\texttt{{{}}} --- {}", tex_text(code(line)), quiet(e)) } else { format!("`{}` — {}", code(line).replace('`', "'"), quiet(e)) }),
            (View::Ask { text: e, .. }, _) => out.push(if tex { format!("\\texttt{{{}}} --- {}", tex_text(code(line)), quiet(e)) } else { format!("`{}` — {}", code(line).replace('`', "'"), quiet(e)) }),
            (_, Some(typed)) => {
                let mut s = if row.result.is_some() { without_wish(typed).latex() } else { typed.latex() };
                let (result, approx) = pairs(row);
                if let Some(r) = row.result.as_ref().filter(|_| !row.plain) {
                    let equations = matches!(r, Ex::Eq(..)) || matches!(r, Ex::List(l) if l.iter().any(|e| matches!(e, Ex::Eq(..))));
                    s += if equations { " \\quad\\Rightarrow\\quad " } else { " = " };
                    s += &result;
                }
                s += &approx;
                let long = s.chars().count() > 110;
                out.push(formula(s + &behind, long));
            }
            _ => {}
        }
        for n in row.assumed.iter().map(|a| &a.1).chain(&row.notes) { out.push(quiet(n)) }
    }
    let body = out.join("\n\n") + "\n";
    (if tex { page(&body) } else { body }, plots)
}
/// `-> eV` and `-> exact` are seen in the result.
fn without_wish(e: &Ex) -> Ex {
    match e {
        Ex::Conv(a, _) => (**a).clone(),
        Ex::Call(n, l) if ["exact", "decimal"].contains(&&**n) && l.len() == 1 => l[0].clone(),
        Ex::Call(n, l) if &**n == "define" && l.len() == 2 => Ex::Call(n.clone(), vec![l[0].clone(), without_wish(&l[1])]),
        e => e.clone(),
    }
}
/// The result, and what follows it; every solution has its number at its side.
fn pairs(row: &Row) -> (String, String) {
    let about = |a: &Ex| format!(" \\approx {}", a.latex());
    match (&row.result, &row.approx) {
        (Some(Ex::List(l)), Some(Ex::List(a))) if l.len() == a.len() && l.iter().zip(a).all(|p| matches!(p, (Ex::Eq(..), Ex::Eq(..)))) =>
            (l.iter().zip(a).map(|(l, a)| match a { Ex::Eq(_, v) if l != a => l.latex() + &about(v), _ => l.latex() }).collect::<Vec<_>>().join(",\\quad "), String::new()),
        (r, a) => (r.as_ref().map(Ex::latex).unwrap_or_default(), a.as_ref().map(about).unwrap_or_default()),
    }
}
fn page(body: &str) -> String {
    let cyrillic = if body.contains(|c: char| ('\u{400}'..'\u{530}').contains(&c)) { "T2A" } else { "T1" };
    format!(r"% !TEX program = xelatex
% Written by Numogram. pdflatex and lualatex work as well.
\documentclass[11pt,a4paper]{{article}}
\usepackage{{iftex}}
\ifPDFTeX
  \usepackage[utf8]{{inputenc}}
  \usepackage[{cyrillic}]{{fontenc}}
\else
  \usepackage{{fontspec}}
  \IfFontExistsTF{{CMU Serif}}{{\setmainfont{{CMU Serif}}}}{{\IfFontExistsTF{{STIX Two Text}}{{\setmainfont{{STIX Two Text}}}}{{}}}}
\fi
\usepackage{{amsmath,amssymb,graphicx}}
\usepackage[margin=25mm]{{geometry}}
\setlength{{\parindent}}{{0pt}}
\setlength{{\parskip}}{{6pt}}
% A formula wider than the page is made smaller.
\newcommand{{\fit}}[1]{{\resizebox{{\ifdim\width>\linewidth\linewidth\else\width\fi}}{{!}}{{$\displaystyle #1$}}}}
\begin{{document}}

{body}
\end{{document}}
")
}
/// A path as Markdown takes it, also with spaces and brackets.
fn address(path: &str) -> String {
    path.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_./".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
/// The folder for the pictures of `name`.
pub fn folder(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '-' }).collect();
    format!("{}-plots", s.trim_matches('-'))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn files() {
        let text = "a = 2\nplot(sin(a x), x = 0..1)  # wave\n\nü = 1\n";
        let w: Windows = [("plot(sin(a x), x = 0..1)".to_string(), [0.1, 0.2 + 0.1, -1e-9, 3.5e7]), ("gone".to_string(), [0.0; 4])].into();
        let file = to_file(text, &w, &Places::new());
        assert_eq!(file, format!("{text}\n#~ view 2: 1e-1 3.0000000000000004e-1 -1e-9 3.5e7"));
        for f in [file.clone(), file.clone() + "\n", file.replace('\n', "\r\n")] {
            let (t, v, _) = from_file(&f);
            assert_eq!((t.as_str(), v.len(), v["plot(sin(a x), x = 0..1)"]), (text, 1, w["plot(sin(a x), x = 0..1)"]));
        }
        // Moved blocks, known by the line of their diagram
        let text = "a = 1\nd = diagram(t = 0..5)\n  x' = -x\n  x(0) = 1";
        let places = Places::from([("d/x".into(), BTreeMap::from([("x".into(), [1.5, -2.0]), ("x:k".into(), [0.0, 3.25])])), ("gone/y".into(), BTreeMap::from([("y".into(), [1.0, 1.0])]))]);
        let file = to_file(text, &Windows::new(), &places);
        assert_eq!(file, format!("{text}\n#~ place 2: x 1.5 -2 x:k 0 3.25"));
        let (t, _, p) = from_file(&file);
        assert_eq!((t.as_str(), &p), (text, &used_places(text, &places)));
        assert_eq!(from_file("a\n#~ place 1: x 1\n#~ place x").0, "a");
        assert_eq!(from_file("a\n\n").0, "a\n\n");
        assert_eq!(from_file("a\n#~ view 9: 1 2 3\n#~ view x").0, "a");
        assert_eq!(folder("Мой лист 2.1"), "Мой-лист-2-1-plots");
    }
    #[test]
    fn documents() {
        let text = "## Filter 50% \nR_1 = 4.7 kΩ  # a & b\n# said in words\nτ = 2 ms\nint_0^1 x^2 dx\nx^2 = 4\n1/0\nplot(sin(x)/x, x)\nsin(τ/(1 s))^2\n";
        let rows = crate::worked_out(text, &Default::default());
        let (md, plots) = export(text, &rows, Format::Markdown, "My plots");
        assert_eq!(plots, [7]);
        assert_eq!(md, "## Filter 50%\n\n$$\nR_{1} := 4.7\\,\\mathrm{k\\Omega} \\qquad \\text{a \\& b}\n$$\n\nsaid in words\n\n$$\n\\tau := 2\\,\\mathrm{ms}\n$$\n\n$$\n\\int_{0}^{1} {x}^{2}\\,dx = \\frac{1}{3} \\approx 0.333333333333\n$$\n\n$$\n{x}^{2}=4 \\quad\\Rightarrow\\quad x=-2,\\quad x=2\n$$\n\n`1/0` — *Division by zero*\n\n$$\ny=\\frac{\\sin\\left(x\\right)}{x}\n$$\n\n![plot(sin(x)/x, x)](My%20plots/plot-1.png)\n\n$$\n\\sin^{2}\\left(\\frac{\\tau}{1\\,\\mathrm{s}}\\right) = 3.99999466667 \\cdot {10}^{-6}\n$$\n");
        let (tex, _) = export(text, &rows, Format::Latex, "p");
        for part in ["\\section*{Filter 50\\%}", "\\[\\tau := 2\\,\\mathrm{ms}\\]", "\\includegraphics[width=\\linewidth]{\\detokenize{p/plot-1.pdf}}", "\\texttt{1/0}", "\\end{document}"] { assert!(tex.contains(part), "{part}\n{tex}") }
    }
}
