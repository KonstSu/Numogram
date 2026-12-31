//! Numogram: a quick calculator with units that asks Maxima for symbolic mathematics.
mod app;
mod bars;
mod catalog;
mod chart;
mod diagram;
mod edit;
mod julia;
mod slide;
mod eval;
mod expr;
mod hotkey;
mod ink;
mod layout;
mod maxima;
mod money;
mod notebook;
mod num;
mod panel;
mod plot;
mod sheet;
mod suggest;
#[cfg(test)]
mod tests;
mod theme;
mod units;
mod wires;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Started by a click; text behind the name is worked out in the terminal.
    if args.is_empty() || args[0].starts_with("-psn") { return app::run() }
    print!("{}", in_terminal(&args.join("\n"), &Default::default()));
}

/// Functions of Maxima by name, with their packages.
fn external() -> std::rc::Rc<std::collections::HashMap<String, String>> {
    let Some(p) = maxima::program() else { return Default::default() };
    let kept = std::env::temp_dir().join("numogram-manual.txt");
    std::rc::Rc::new(catalog::maxima_functions(&p, &kept).into_iter().map(|f| (f.name, f.package)).collect())
}

/// Results of a whole sheet as text, for the terminal and the tests.
fn in_terminal(text: &str, answers: &maxima::Answers) -> String {
    worked_out(text, answers).iter().map(|r| line(r) + "\n").collect()
}
/// All results, once Maxima has answered; none if it does not.
fn worked_out(text: &str, answers: &maxima::Answers) -> Vec<sheet::Row> {
    let mut s = sheet::Sheet { digits: 12, answers: answers.clone(), external: external(), ..Default::default() };
    let (tell, replies) = std::sync::mpsc::channel();
    let m = maxima::Maxima::new(std::env::temp_dir().join("numogram-maxima"), move |q, r| drop(tell.send((q, r))));
    loop {
        let (rows, wanted) = s.run(text);
        if money::used() && s.rates.is_none() {
            s.rates = Some(money::fetch().map(Into::into));
            continue;
        }
        let missing: Vec<_> = wanted.iter().filter(|q| !s.cache.contains_key(*q)).cloned().collect();
        if missing.is_empty() {
            m.quit();
            return rows;
        }
        m.want(wanted.into_iter().collect());
        missing.iter().for_each(|q| m.ask(q.clone(), s.answers.clone()));
        for _ in &missing {
            let Ok((q, r)) = replies.recv_timeout(std::time::Duration::from_secs(60)) else { eprintln!("no answer"); return vec![] };
            s.learn(q, r);
        }
    }
}
fn line(r: &sheet::Row) -> String {
    use sheet::View::*;
    let mut t = match &r.view {
        Empty => String::new(),
        Pending => "…".into(),
        Ask { text, .. } => text.clone(),
        Error(e, _) => format!("! {e}"),
        Plot(p) => p.text(),
        Diagram(d, _) => d.text(),
        Value(_) | Formula(_) => r.text().unwrap_or_default(),
    };
    if let Some(a) = &r.approx { t += &format!("  ≈ {}", a.text()) }
    r.assumed.iter().map(|a| &a.1).chain(&r.notes).for_each(|n| t += &format!("  ({n})"));
    t
}
