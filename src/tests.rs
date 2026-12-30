use crate::{eval, expr, in_terminal, maxima::Answers, num, sheet};

/// Lines of one sheet and what each must give.
fn check(lines: &[(&str, &str)]) {
    let text: Vec<&str> = lines.iter().map(|l| l.0).collect();
    let out = in_terminal(&text.join("\n"), &Answers::new());
    for ((line, want), got) in lines.iter().zip(out.lines()) {
        assert_eq!(got, *want, "{line}");
    }
}

#[test]
fn arithmetic() {
    check(&[
        ("0.1 + 0.2", "0.3"), ("0.1*3 - 0.3", "0"), ("-2^2", "-4"), ("2^-3", "0.125"), ("2^3^2", "512"), ("1/3*3", "1"), ("10%", "0.1"), ("200 - 10%", "180"), ("200 + 10%", "220"), ("root(5, 32)", "2"), ("2e−1", "0.2"), ("5!", "120"), ("6.02e23*2", "1.204e24"),
        ("2^100", "1267650600228229401496703205376"), ("1e3", "1000"), ("2.5e-9", "2.5e-9"), ("3,5 + 1", "4.5"), ("0xff", "255"), ("255 -> hex", "0xFF"),
        ("10 -> bin", "0b1010"), ("sin(pi)", "0"), ("sin 30°", "0.5"), ("cos(60 deg)", "0.5"), ("√16", "4"), ("2√9", "6"), ("(8)^(1/3)", "2"), ("cbrt(-27)", "-3"),
        ("log(1000)", "3"), ("log(2, 8)", "3"), ("ln(e)", "1"), ("sin^2(1) + cos(1)^2", "1"), ("3²", "9"), ("10⁻³", "0.001"), ("7 × 8 ÷ 4", "14"), ("*2", "28"),
        ("ans + 1", "29"), ("nCr(5, 2)", "10"), ("gcd(12, 18)", "6"), ("mod(-1, 5)", "4"), ("round(2.345, 2)", "2.35"), ("max(3, 7, 5)", "7"), ("gamma(0.5)^2 - π", "0"),
        ("170!", "7.25741561531e306"), ("sin(2", "0.909297426826"), ("floor(0.1*30)", "3"), ("atan2(1, -1)/π", "0.75"), ("100000000", "100000000"),
    ]);
}
#[test]
fn units() {
    check(&[
        ("R = 4.7 kΩ", "4.7 kΩ"), ("C = 100 nF", "100 nF"), ("1/(2π R C)", "338.627538493 Hz"), ("230 V * 2 A", "460 W"), ("100 km/h -> m/s", "27.7777777778 m/s"),
        ("5 km + 300 m", "5.3 km"), ("20 °C -> °F", "68 °F"), ("-40 °C -> °F", "-40 °F"), ("30 °C - 20 °C", "10 K"), ("20 °C + 5 K", "25 °C"), ("9.81 m/s^2 * 80 kg", "784.8 N"),
        ("sqrt(16 m^2)", "4 m"), ("4 nV / sqrt(16 Hz)", "1 nV/sqrt(Hz)"), ("60 km / 2 km/h -> h", "30 h"), ("10 kWh -> MJ", "36 MJ"), ("1 MB -> kB", "1000 kB"),
        ("3 V + 2 A", "! Cannot add V and A"), ("sin(2 m)", "! sin needs a plain number, without a unit"), ("5 kg", "5 kg"), ("0.002 kg * 1", "0.002 kg"), ("5 V / 2 kohm", "2.5 mA"),
        ("3 C", "300 nF  (C is your variable here. The unit: coulomb)"), ("3 coulomb", "3 coulomb"), ("10 m / 4 s", "2.5 m/s"), ("1 inch -> mm", "25.4 mm"),
    ]);
}
#[test]
fn constants_and_matrices() {
    check(&[
        ("c_0", "299792458 m/s"), ("h_P c_0/(500 nm) -> eV", "2.47968396866 eV"), ("k_B 300 K/q_e", "25.8519997864 mV"), ("k_B N_A", "8.31446261815 J/K/mol"), ("m_e c_0^2 -> keV", "510.998950692 keV"),
        ("μ_B * 1 T", "9.2740100657e-24 J"), ("ħ", "1.05457181765e-34 J s"), ("2 φ_g", "3.2360679775"), ("G_N", "6.6743e-11 N*m^2/kg^2"), ("M = [1, 2; 3, 4]", "[1, 2; 3, 4]"), ("inv(M)", "[-2, 1; 3/2, -1/2]  ≈ [-2, 1; 1.5, -0.5]"),
        ("M [1; 2]", "[5; 11]"), ("M^2", "[7, 10; 15, 22]"), ("det(M)", "-2"), ("[1, 2; 3]", "! The rows of this matrix differ in length"), ("residue(1/(z^2 + 1), z, i)", "-i/2  ≈ -0.5*i"),
        ("cdf_normal(1.5, 0, 1)", "0.933192798731"), ("integrate(sin(z))", "-cos(z)"), ("diff(p q)", "! Write diff(f, x)"), ("system(3)", "! Unknown function system"), ("beta = 4", "4"), ("beta(2)", "8"), ("c_0 = 1", "1"), ("c_0 + 1", "2"),
    ]);
}
#[test]
fn names() {
    check(&[
        ("a = 2", "2"), ("b = a + 1", "3"), ("a = a + 1", "3"), ("a*b", "9"), ("f(t) = t^2 + b", ""), ("f(3)", "12"), ("f(1, 2)", "! f takes 1 value"), ("sin = 3", "! sin already has a meaning"),
        ("q = 1/0", "! Division by zero"), ("q + 1", "! q has an error above"), ("# a remark", ""), ("4 # a remark", "4"), ("foo(3)", "! Unknown function foo"), ("5 +", "! This is not finished"),
        ("2 3", "! An operator is missing before 3"), ("g(a) = 2 a", ""), ("g(5)", "10"), ("a", "3"), ("-5 | 3", "! This is not finished"), ("2|-3|", "6"),
    ]);
}
#[test]
fn symbols() {
    check(&[
        ("integrate(x^2 sin(x), x)", "2*x*sin(x) + (2 - x^2)*cos(x)"), ("diff(x^3, x)", "3*x^2"), ("x^2 = 4", "[x = -2, x = 2]"), ("y = x^2", "x^2"), ("diff(y, x)", "2*x"), ("sqrt(-4)", "2*i"),
        ("x = 3", "3"), ("y", "9"), ("x = x + 1", "4"), ("integrate(x, x, 0, 2)", "2"), ("solve([p + q = 3, p - q = 1], [p, q])", "[p = 2, q = 1]"), ("limit(sin(u)/u, u, 0)", "1"),
        ("sum(1/k^2, k, 1, inf)", "π^2/6  ≈ 1.64493406685"), ("integrate(1.5 u, u)", "0.75*u^2"), ("solve(5 V = I0 * 2 Ω, I0)", "[I0 = 2.5 A]"), ("simplify((λ + 1)^2 - λ^2 - 2 λ)", "1"),
        ("integrate(sin(u)/u, u, 1, 2)", "0.659329906436  (Numeric result)"), ("solve(cos(u) = u, u)", "! No closed form. A number: nsolve(equation, x, from, to)"),
        ("nsolve(cos(u) = u, u, 0, 1)", "[u = 0.739085133215]  (Numeric result)"), ("integrate(1/u, u, 0, 1)", "! The integral diverges"), ("limit(sin(1/u), u, 0)", "! The limit does not exist"),
        ("h(t) = diff(t^3, t)", "3*t^2"), ("h(2)", "12"), ("solve(z^5 - z + 1 = 0, z)", "[z = 0.764884433601 + 0.352471546032*i, z = 0.764884433601 - 0.352471546032*i, z = -0.18123244447 + 1.08395410132*i, z = -0.18123244447 - 1.08395410132*i, z = -1.16730397826]  (Numeric result)"), ("s^(1/3)", "cbrt(s)"), ("laplace(sin(w t), t, s)", "w/(w^2 + s^2)"), ("integrate(m x^2, m)", "8*m^2"), ("dsolve(diff(g, u) = g, g, u)", "g = e^u*C"),
    ]);
}
#[test]
fn questions() {
    let text = "integrate(exp(-a x^2), x, 0, inf)";
    assert_eq!(in_terminal(text, &Answers::new()), "Is a positive, negative or zero?\n");
    let yes: Answers = [("Is v_a positive, negative or zero?".to_string(), "positive".to_string())].into();
    assert_eq!(in_terminal(text, &yes), "sqrt(π)/(2*sqrt(a))  (a positive)\n");
}
/// SpeedCrunch has a large set of checks. They are not part of this repository:
/// NUMOGRAM_CHECKS=file cargo test speedcrunch -- --ignored --nocapture
#[test]
#[ignore]
fn speedcrunch() {
    let checks = std::fs::read_to_string(std::env::var("NUMOGRAM_CHECKS").unwrap()).unwrap();
    let s = sheet::Sheet { digits: 50, ..Default::default() };
    let value = |t: &str| match expr::parse(t, &sheet::nobody()).ok()?.what { expr::Statement::Expr(e) if e.free().is_empty() => eval::eval(&e).ok(), _ => None };
    let (mut good, mut bad, mut other) = (0, 0, 0);
    for l in checks.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        let line = f[1].to_string();
        let Ok(row) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| s.run(&line).0.remove(0))) else { println!("PANIC {line}"); continue };
        let ours = value(f[1]).filter(|_| matches!(row.view, sheet::View::Value(_) | sheet::View::Formula(_)));
        match (f[0], ours) {
            ("CHECK_EVAL", Some(a)) => {
                let Some(b) = value(f[2]) else { other += 1; continue };
                let d = num::sub(&a.v, &b.v).abs();
                let close = num::less(&d, &num::parse("1e-60")) || num::less(&d, &num::mul(&b.v.abs(), &num::parse("1e-17")));
                if close && a.dim == b.dim { good += 1 } else { bad += 1; println!("{}  ours {}  theirs {}", f[1], row.text().unwrap_or_default(), f[2]) }
            }
            ("CHECK_EVAL_FAIL", Some(_)) => println!("{}  ours {}  theirs an error", f[1], row.text().unwrap_or_default()),
            _ => other += 1,
        }
    }
    println!("{good} the same, {bad} different, {other} not comparable");
}

/// Every example of SYNTAX.md: `input` then its result behind `→`. The page and the program must not drift apart.
#[test]
fn syntax_page() {
    let page = include_str!("../SYNTAX.md");
    let mut sheets = 0;
    for block in page.split("```numogram\n").skip(1) {
        let block = block.split("```").next().unwrap();
        let lines: Vec<(&str, &str)> = block.lines().map(|l| l.split_once("→").map_or((l.trim(), ""), |(a, b)| (a.trim(), b.trim()))).collect();
        check(&lines);
        sheets += 1;
    }
    assert_eq!(sheets, 8);
}

/// Simple lines must not be felt. cargo test --release speed -- --ignored --nocapture
#[test]
#[ignore]
fn speed() {
    for line in ["2 + 2*2", "sin 30° + √2", "4.7 kΩ * 3 mA", "h_P c_0/(500 nm) -> eV", "2^100", "100!", "ln(5)^3.7"] {
        let s = sheet::Sheet { digits: 12, ..Default::default() };
        s.run(line);
        let t = std::time::Instant::now();
        for _ in 0..500 { std::hint::black_box(s.run(line)); }
        println!("{line}: {:.1} µs", t.elapsed().as_secs_f64() * 1e6 / 500.0);
    }
    let s = sheet::Sheet { digits: 12, ..Default::default() };
    let sheet::View::Plot(p) = s.run("plot((sin(x), tan(x)/x, exp(-x^2) cos(20 x)), x)").0.remove(0).view else { panic!() };
    let t = std::time::Instant::now();
    for _ in 0..100 { for c in 0..3 { std::hint::black_box(p.trace(c, p.window, 1000.0, 400.0)); } }
    println!("plot of 3 curves: {:.2} ms", t.elapsed().as_secs_f64() * 10.0);
}
