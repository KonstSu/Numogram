//! What can be typed: symbols, templates, constants, units and functions, for the panel and the completion.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

/// Name, other names, value as typed, meaning.
pub type Constant = (&'static str, &'static [&'static str], &'static str, &'static str);
/// Physics: CODATA 2022. Sun and Earth: nominal values of the IAU, masses from the Particle Data Group.
pub const CONSTANTS: &[(&str, &[Constant])] = &[
    ("MATHEMATICS", &[
        ("π", &["pi"], "", "circle constant"),
        ("e", &[], "", "base of natural logarithms"),
        ("i", &[], "", "imaginary unit"),
        ("φ_g", &["phi_g", "golden"], "1.61803398874989484820458683436563811772030917980576286213544862270526046281890244970720720418939113748475408807538689175", "golden ratio"),
        ("γ_E", &["gamma_E"], "0.577215664901532860606512090082402431042159335939923598805767234884867726777664670936947063291746749514631447249807", "Euler–Mascheroni constant"),
        ("G_C", &["catalan"], "0.915965594177219015054603514932384110774149374281672134266498119621763019776254769356512926115106248574422619196199579", "Catalan's constant"),
    ]),
    ("UNIVERSAL", &[
        ("c_0", &["c_light"], "299792458 m/s", "speed of light in vacuum"),
        ("h_P", &["planck"], "6.62607015e-34 J*s", "Planck constant"),
        ("ħ", &["hbar", "ℏ"], "=h_P/(2 π)", "reduced Planck constant"),
        ("G_N", &[], "6.67430e-11 N*m^2/kg^2", "gravitational constant"),
        ("ε_0", &["eps_0", "epsilon_0"], "8.8541878188e-12 F/m", "vacuum permittivity"),
        ("μ_0", &["mu_0", "µ_0"], "1.25663706127e-6 N/A^2", "vacuum permeability"),
        ("Z_0", &[], "376.730313412 Ω", "impedance of vacuum"),
        ("g_n", &[], "9.80665 m/s^2", "standard gravity"),
    ]),
    ("ELECTROMAGNETIC", &[
        ("q_e", &[], "1.602176634e-19 C", "elementary charge"),
        ("k_C", &[], "=1/(4 π ε_0)", "Coulomb constant"),
        ("Φ_0", &["Phi_0"], "=h_P/(2 q_e)", "magnetic flux quantum"),
        ("G_0", &[], "=2 q_e^2/h_P", "conductance quantum"),
        ("K_J", &[], "=2 q_e/h_P", "Josephson constant"),
        ("R_K", &[], "=h_P/q_e^2", "von Klitzing constant"),
        ("μ_B", &["mu_B", "µ_B"], "9.2740100657e-24 J/T", "Bohr magneton"),
        ("μ_N", &["mu_N", "µ_N"], "5.0507837393e-27 J/T", "nuclear magneton"),
    ]),
    ("ATOMIC", &[
        ("m_e", &[], "9.1093837139e-31 kg", "electron mass"),
        ("m_p", &[], "1.67262192595e-27 kg", "proton mass"),
        ("m_n", &[], "1.67492750056e-27 kg", "neutron mass"),
        ("m_u", &[], "1.66053906892e-27 kg", "atomic mass unit"),
        ("α_fs", &["alpha_fs"], "7.2973525643e-3", "fine-structure constant"),
        ("a_0", &[], "5.29177210544e-11 m", "Bohr radius"),
        ("R_inf", &["R_∞"], "10973731.568157 m^-1", "Rydberg constant"),
        ("E_h", &[], "4.3597447222060e-18 J", "Hartree energy"),
        ("r_e", &[], "2.8179403205e-15 m", "classical electron radius"),
        ("λ_C", &["lambda_C"], "2.42631023538e-12 m", "Compton wavelength"),
        ("σ_T", &["sigma_T"], "6.6524587051e-29 m^2", "Thomson cross section"),
    ]),
    ("THERMAL", &[
        ("k_B", &[], "1.380649e-23 J/K", "Boltzmann constant"),
        ("N_A", &[], "6.02214076e23 mol^-1", "Avogadro constant"),
        ("R_g", &[], "=k_B N_A", "molar gas constant"),
        ("F_c", &[], "=q_e N_A", "Faraday constant"),
        ("σ_SB", &["sigma_SB"], "=2 π^5 k_B^4/(15 h_P^3 c_0^2)", "Stefan–Boltzmann constant"),
        ("b_W", &[], "2.897771955e-3 m*K", "Wien displacement constant"),
        ("T_0", &[], "273.15 K", "zero of the Celsius scale"),
        ("p_0", &[], "101325 Pa", "standard atmosphere"),
    ]),
    ("SKY", &[
        ("M_sun", &["M_☉"], "1.98841e30 kg", "mass of the Sun"),
        ("R_sun", &[], "6.957e8 m", "radius of the Sun"),
        ("L_sun", &[], "3.828e26 W", "luminosity of the Sun"),
        ("M_earth", &[], "5.97217e24 kg", "mass of the Earth"),
        ("R_earth", &[], "6.3781e6 m", "equatorial radius of the Earth"),
        ("AU", &[], "149597870700 m", "astronomical unit"),
        ("ly", &[], "9460730472580800 m", "light year"),
        ("pc", &[], "=648000 AU/π", "parsec"),
    ]),
];
/// The constant with this name: its main name and value.
pub fn constant(name: &str) -> Option<(&'static str, &'static str)> {
    CONSTANTS.iter().flat_map(|g| g.1).find(|c| !c.2.is_empty() && (c.0 == name || c.1.contains(&name))).map(|c| (c.0, c.2))
}

/// Greek letters with the names that `\` or the completion takes.
pub const GREEK: &[(&str, &str)] = &[
    ("α", "alpha"), ("β", "beta"), ("γ", "gamma"), ("δ", "delta"), ("ε", "epsilon"), ("ζ", "zeta"), ("η", "eta"), ("θ", "theta"),
    ("ι", "iota"), ("κ", "kappa"), ("λ", "lambda"), ("μ", "mu"), ("ν", "nu"), ("ξ", "xi"), ("ο", "omicron"), ("π", "pi"),
    ("ρ", "rho"), ("σ", "sigma"), ("τ", "tau"), ("υ", "upsilon"), ("φ", "phi"), ("χ", "chi"), ("ψ", "psi"), ("ω", "omega"),
    ("Γ", "Gamma"), ("Δ", "Delta"), ("Θ", "Theta"), ("Λ", "Lambda"), ("Ξ", "Xi"), ("Π", "Pi"), ("Σ", "Sigma"), ("Υ", "Upsilon"),
    ("Φ", "Phi"), ("Ψ", "Psi"), ("Ω", "Omega"),
];
/// The letter that Control G makes of the Latin one, as in Mathcad.
pub fn greek_for(c: char) -> Option<&'static str> {
    let latin = "abgdezhqiklmnxoprstufcywGDQLXPSUFYW";
    // The order of GREEK, by the keys of the Symbol font
    latin.chars().position(|x| x == c).map(|i| GREEK[i].0)
}
pub const SIGNS: &[(&str, &str)] = &[
    ("×", "times"), ("÷", "divide"), ("·", "dot"), ("^", "power"), ("√", "root"), ("²", "squared"), ("³", "cubed"), ("⁻¹", "inverse"),
    ("∞", "infinity"), ("°", "degree"), ("%", "percent"), ("!", "factorial"), ("→", "convert"), ("=", "equals"), ("_", "index"), ("□", "place to fill"),
    ("Å", "angstrom"), ("ħ", "hbar"), ("ℓ", "ell"), ("∂", "partial"), ("ø", "oslash"), ("ϑ", "vartheta"), ("ϕ", "varphi"), ("ϵ", "varepsilon"),
];

/// Text to insert, with □ for the places to fill, and a name.
pub const TEMPLATES: &[(&str, &[(&str, &str)])] = &[
    ("CALCULUS", &[
        ("int(□, x)", "indefinite integral"), ("int(□, x = □..□)", "definite integral"), ("diff(□, x)", "derivative"), ("diff(□, x$2)", "second derivative"),
        ("limit(□, x = □)", "limit"), ("limit(□, x = □, right)", "limit from the right"), ("sum(□, k = 1..□)", "sum"), ("product(□, k = 1..□)", "product"), ("subs(x = □, □)", "value at a point"),
    ]),
    ("PLOTS", &[
        ("plot(□, x = □..□)", "plot of a function"), ("plot((□, □), x = □..□)", "plot of two functions"),
    ]),
    ("DIAGRAMS", &[
        ("diagram(t = 0..□)\n  y = int(□)", "diagram: signals over time"), ("tf(□, □)", "transfer function in s"), ("int(□, □)", "integral with a start"), ("step(t - □)", "step"), ("when □ < 0: □ = □", "event in a diagram"), ("every □: □ = □", "at the ticks of a clock"), ("sample(□, 0.1)", "taken every 0.1 and held"), ("tf(1/(z - 0.5), □, 0.1)", "transfer function in z"),
    ]),
    ("ALGEBRA", &[
        ("□/(□)", "fraction"), ("(□)^□", "power"), ("sqrt(□)", "square root"), ("root(□, □)", "n-th root"), ("abs(□)", "absolute value"), ("exp(□)", "power of e"), ("log(□, □)", "logarithm to a base"), ("nCr(□, □)", "binomial coefficient"),
    ]),
    ("MATRICES", &[
        ("(□, □; □, □)", "2 × 2 matrix"), ("(□, □, □; □, □, □; □, □, □)", "3 × 3 matrix"), ("(□; □)", "vector of 2"), ("(□; □; □)", "vector of 3"),
        ("det(□)", "determinant"), ("inv(□)", "inverse"), ("transpose(□)", "transpose"), ("eigenvalues(□)", "eigenvalues"),
    ]),
];
/// Commands that read better as words.
pub const COMMANDS: &[(&str, &str)] = &[
    ("solve(□ = □, x)", "equation"), ("solve((□ = □, □ = □), (x, y))", "system"), ("nsolve(□ = □, x = □..□)", "number between"), ("dsolve(y' = □, y(x))", "diff. equation"), ("simplify(□)", "simplify"), ("expand(□)", "expand"), ("factor(□)", "factor"),
    ("partfrac(□, x)", "partial fractions"), ("taylor(□, x = 0, 5)", "series"), ("laplace(□, t, s)", "Laplace"), ("ilt(□, s, t)", "inverse Laplace"), ("mean(□)", "mean"), ("std(□)", "deviation, n − 1"),
];
pub const UNITS: &[(&str, &[&str])] = &[
    ("LENGTH", &["m", "km", "cm", "mm", "µm", "nm", "Å", "inch", "ft", "yd", "mi"]),
    ("TIME", &["s", "ms", "µs", "ns", "min", "h", "day", "week", "yr"]),
    ("FREQUENCY", &["Hz", "kHz", "MHz", "GHz"]),
    ("ELECTRICITY", &["V", "mV", "µV", "kV", "A", "mA", "µA", "nA", "Ω", "kΩ", "MΩ", "F", "µF", "nF", "pF", "H", "mH", "µH", "C", "S", "T", "Wb"]),
    ("POWER, ENERGY", &["W", "mW", "kW", "MW", "J", "kJ", "MJ", "kWh", "eV", "keV", "MeV", "cal", "kcal"]),
    ("MASS, FORCE", &["kg", "g", "mg", "µg", "N", "kN", "lb", "oz"]),
    ("PRESSURE", &["Pa", "hPa", "kPa", "MPa", "bar", "mbar", "atm", "psi"]),
    ("TEMPERATURE", &["K", "°C", "°F"]),
    ("MONEY", &["EUR", "USD", "RUB", "GBP", "CHF", "JPY", "CNY", "TRY", "GEL", "AMD", "KZT", "UAH", "RSD", "PLN", "CZK", "SEK", "NOK", "AED", "INR", "THB"]),
    ("OTHER", &["L", "mL", "mol", "cd", "°", "rad", "mrad", "ppm", "bit", "B", "kB", "MB", "GB"]),
];

/// A function: how to call it and what it does.
#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub name: String,
    pub call: String,
    pub about: String,
    /// Chapter of the manual, or `Numogram`.
    pub group: String,
    /// Package of Maxima to load first.
    pub package: String,
}
const OWN: &[(&str, &str)] = &[
    ("plot(f, x = a..b, y = c..d)", "Plot, y may be left out; several curves: plot((f, g), x = a..b)"),
    ("diagram(t = a..b)", "Signals over time, each on an indented line below: y = int(1 - y)"), ("tf(G, u)", "In a diagram: u through a transfer function, tf(1/(s + 1), u)"), ("step(t)", "In a diagram: 0 before t = 0, then 1"), ("sample(u, T)", "In a diagram: u as it was at the last multiple of T"),
    ("int(f, x = a..b)", "Integral; int(f, x) is the indefinite one"), ("diff(f, x$n)", "Derivative, n times; diff(f, x, y) by both"), ("solve(equation, x)", "Solves an equation, or (equations), (names)"),
    ("nsolve(equation, x = a..b)", "A solution as a number between two limits"), ("limit(f, x = a, side)", "Limit; side is left or right"), ("sum(f, k = a..b)", "Sum, also to inf"), ("product(f, k = a..b)", "Product"),
    ("taylor(f, x = a, n)", "Series around a up to the power n"), ("factor(f)", "Writes as a product"), ("expand(f)", "Multiplies out"), ("simplify(f)", "Looks for the shortest form"), ("partfrac(f, x)", "Partial fractions"),
    ("laplace(f, t, s)", "Laplace transform"), ("ilt(f, s, t)", "Inverse Laplace transform"), ("subs(x = a, f)", "Puts a in the place of x"), ("dsolve(equation, y(x))", "Solves a differential equation; y' is the derivative"),
    ("sin(x)", "Sine, x in radians or 30°"), ("cos(x)", "Cosine"), ("tan(x)", "Tangent"), ("cot(x)", "Cotangent"), ("sec(x)", "Secant"), ("csc(x)", "Cosecant"), ("asin(x)", "Inverse sine"), ("acos(x)", "Inverse cosine"), ("atan(x)", "Inverse tangent"),
    ("atan2(y, x)", "Angle of the point x, y"), ("sinh(x)", "Hyperbolic sine"), ("cosh(x)", "Hyperbolic cosine"), ("tanh(x)", "Hyperbolic tangent"), ("asinh(x)", "Inverse hyperbolic sine"), ("acosh(x)", "Inverse hyperbolic cosine"), ("atanh(x)", "Inverse hyperbolic tangent"),
    ("sqrt(x)", "Square root"), ("cbrt(x)", "Cube root"), ("root(n, x)", "n-th root"), ("exp(x)", "Power of e"), ("ln(x)", "Natural logarithm"), ("lg(x)", "Decimal logarithm, also log(x)"), ("log(b, x)", "Logarithm to the base b"), ("lb(x)", "Binary logarithm"),
    ("abs(x)", "Absolute value"), ("sign(x)", "−1, 0 or 1"), ("floor(x)", "Rounds down"), ("ceil(x)", "Rounds up"), ("trunc(x)", "Without the fraction"), ("frac(x)", "Only the fraction"), ("round(x, digits)", "Rounds, to digits after the point"), ("min(a, b)", "Smallest"), ("max(a, b)", "Largest"),
    ("mod(a, b)", "Remainder with the sign of b, also a mod b"), ("mean(list)", "Mean"), ("std(list)", "Standard deviation of a sample, n − 1"), ("std_p(list)", "Standard deviation of all, n"), ("var(list)", "Variance of a sample, n − 1"), ("var_p(list)", "Variance of all, n"), ("gcd(a, b)", "Greatest common divisor"), ("lcm(a, b)", "Least common multiple"), ("nCr(n, k)", "Combinations"), ("nPr(n, k)", "Arrangements"), ("gamma(x)", "Gamma function"), ("erf(x)", "Error function"),
    ("det(M)", "Determinant of a matrix"), ("inv(M)", "Inverse of a matrix"),
];
/// Things that touch files, windows or the state of the program, or need text in quotes.
const FORBIDDEN: &[&str] = &[
    "system", "quit", "kill", "reset", "save", "load", "loadfile", "batch", "batchload", "stringout", "writefile", "closefile", "appendfile", "with_stdout", "read", "readonly", "openw", "opena", "openr", "openw_binary", "opena_binary",
    "openr_binary", "close", "delete_file", "rename_file", "mkdir", "rmdir", "copy_file", "chdir", "setup_autoload", "autoload", "compile", "compile_file", "translate", "translate_file", "to_lisp", "describe", "demo", "example", "bug_report",
    "build_info", "run_testsuite", "assume", "forget", "declare", "remove", "remvalue", "remfunction", "remarray", "define", "tellsimp", "tellsimpafter", "defrule", "matchdeclare", "gradef", "depends", "dependencies", "facts", "killcontext",
    "newcontext", "supcontext", "activate", "deactivate", "error", "throw", "break", "go", "return", "block", "local", "apropos", "print", "printf", "display", "disp", "ldisp", "ldisplay", "sprint", "tex", "tex1", "playback", "timer", "untimer",
    "trace", "untrace", "alias", "infix", "prefix", "postfix", "matchfix", "nary", "nofix", "infeval", "ev", "eval_string", "parse_string", "set_plot_option", "room", "sstatus", "status", "input", "http_get", "make_random_state", "set_random_state",
];

pub fn own() -> Vec<Function> {
    OWN.iter().map(|(c, a)| Function { name: c.split('(').next().unwrap().into(), call: c.to_string(), about: a.to_string(), group: "Numogram".into(), package: String::new() }).collect()
}

/// The manual next to a program of Maxima.
fn manual(program: &Path) -> Option<PathBuf> {
    let real = std::fs::canonicalize(program).ok()?;
    let info = real.parent()?.parent()?.join("share/info");
    info.join("maxima.info").is_file().then_some(info)
}
/// Functions of Maxima from its own manual; read once and kept in a file.
pub fn maxima_functions(program: &Path, kept: &Path) -> Vec<Function> {
    let Some(info) = manual(program) else { return vec![] };
    let stamp = format!("2 {}", info.display());
    if let Some(old) = std::fs::read_to_string(kept).ok().and_then(|t| Some(t.strip_prefix(&stamp)?.strip_prefix('\n')?.to_string())) {
        return old.lines().filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let [name, call, about, group, package] = f[..] else { return None };
            Some(Function { name: name.into(), call: call.into(), about: about.into(), group: group.into(), package: package.into() })
        }).collect();
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(&info).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("maxima.info-"))).collect();
    files.sort();
    let text: String = files.iter().filter_map(|p| std::fs::read(p).ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).collect();
    let all = read_manual(&text);
    let lines: String = all.iter().map(|f| format!("{}\t{}\t{}\t{}\t{}\n", f.name, f.call, f.about, f.group, f.package)).collect();
    if !all.is_empty() { let _ = std::fs::write(kept, format!("{stamp}\n{lines}")); }
    all
}
fn read_manual(text: &str) -> Vec<Function> {
    let lines: Vec<&str> = text.lines().collect();
    let mut found: HashMap<String, Function> = HashMap::new();
    let mut chapter = String::new();
    let mut package = String::new();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].len() > 4 && lines[i].bytes().all(|b| b == b'*') && i > 0 {
            chapter = lines[i - 1].trim_start_matches(|c: char| c.is_ascii_digit() || c == ' ').to_string();
            // The chapter of a package is called after what to load; this one collects several that load on their own.
            package = chapter.strip_prefix("Package ").filter(|p| !["simplification", "linearalgebra"].contains(p)).unwrap_or("").to_string();
        }
        let Some(head) = lines[i].strip_prefix(" -- Function: ").map(str::trim) else { i += 1; continue };
        i += 1;
        // Some have their signature on the same line.
        let (name, mut call) = head.split_once(" (").map_or((head.to_string(), String::new()), |(n, _)| (n.to_string(), head.to_string()));
        // Signatures are set deeper than the text.
        while i < lines.len() && lines[i].starts_with("          ") {
            let l = lines[i].trim();
            if call.is_empty() || (!call.ends_with(')') && !call.contains(')')) { call += l }
            i += 1;
        }
        while i < lines.len() && (lines[i].trim().is_empty() || lines[i].starts_with(" -- ")) && !lines[i].starts_with(" -- Function: ") { i += 1 }
        let mut about = String::new();
        while i < lines.len() && lines[i].starts_with("     ") && !lines[i].trim().is_empty() {
            about = format!("{about} {}", lines[i].trim());
            i += 1;
            if about.contains(". ") || about.ends_with('.') { break }
        }
        let clean = |s: &str| s.replace(['<', '>', '‘', '’', '\t'], "").split_whitespace().collect::<Vec<_>>().join(" ");
        let about = clean(&about);
        let about = about.split_once(". ").map_or(about.as_str(), |(a, _)| a).trim_end_matches(['.', ':']);
        let short: String = if about.chars().count() > 150 { about.chars().take(147).collect::<String>() + "…" } else { about.into() };
        let good = name.len() > 1 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !name.starts_with(|c: char| c.is_ascii_digit());
        let drawing = ["Plotting", "draw", "Graphics", "graphs", "dynamics", "worldmap", "Command Line", "Runtime", "Debugging", "Help", "Bug", "stringproc", "unit", "numericalio", "File"].iter().any(|w| chapter.contains(w)) || name.contains("plot");
        if !good || drawing || FORBIDDEN.contains(&&*name) || !call.contains('(') || call.contains('"') { continue }
        let call = clean(&call).replacen(" (", "(", 1);
        found.entry(name.clone()).or_insert(Function { name, call, about: short, group: chapter.clone(), package: package.clone() });
    }
    let mut all: Vec<Function> = found.into_values().collect();
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn greek_keys() {
        assert_eq!("abgwWDSp".chars().filter_map(greek_for).collect::<String>(), "αβγωΩΔΣπ");
        assert_eq!(greek_for('1'), None);
    }
    #[test]
    fn the_manual_of_maxima() {
        let Some(p) = crate::maxima::program() else { return };
        let kept = std::env::temp_dir().join(format!("numogram-manual-{}", std::process::id()));
        let all = maxima_functions(&p, &kept);
        assert_eq!(all, maxima_functions(&p, &kept));
        std::fs::remove_file(kept).unwrap();
        let get = |n: &str| all.iter().find(|f| f.name == n).unwrap_or_else(|| panic!("{n}"));
        println!("{} functions", all.len());
        for n in ["residue", "determinant", "bessel_j", "cdf_normal", "mean", "trigexpand", "fourier"] { println!("{:?}", get(n)) }
        assert!(all.len() > 1000 && !all.iter().any(|f| f.name == "system"));
        assert_eq!(get("cdf_normal").package, "distrib");
        assert_eq!(get("residue").call, "residue(expr, z, z_0)");
    }
}
