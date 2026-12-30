//! Colours. K-Space is the look of numogram.ss: signals on black; Paper is for daylight.
use objc2::rc::Retained;
use objc2_app_kit::NSColor;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb(pub u32, pub f64);
impl Rgb {
    pub fn color(self) -> Retained<NSColor> {
        let c = |shift: u32| ((self.0 >> shift) & 255) as f64 / 255.0;
        NSColor::colorWithSRGBRed_green_blue_alpha(c(16), c(8), c(0), self.1)
    }
    pub fn fade(self, a: f64) -> Rgb {
        Rgb(self.0, self.1 * a)
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub name: &'static str,
    pub dark: bool,
    pub back: Rgb,
    /// Panel and status line.
    pub panel: Rgb,
    /// Lines between areas, dots of the grid.
    pub line: Rgb,
    pub cell: Rgb,
    /// Input: numbers, names, functions, units, operators, remarks.
    pub ink: Rgb,
    pub name_ink: Rgb,
    pub function: Rgb,
    pub unit: Rgb,
    pub sign: Rgb,
    pub dim: Rgb,
    /// Output.
    pub signal: Rgb,
    pub question: Rgb,
    pub error: Rgb,
    pub glow: f64,
    /// Curves of a plot, in this order. Chosen by measured distance, also for colour-blind eyes.
    pub curves: [Rgb; 5],
}
pub const K_SPACE: Theme = Theme {
    name: "K-Space",
    dark: true,
    back: Rgb(0x080A0F, 1.0),
    panel: Rgb(0x0C0F16, 1.0),
    line: Rgb(0x1C2430, 1.0),
    cell: Rgb(0x111722, 1.0),
    ink: Rgb(0xE8EDF4, 1.0),
    name_ink: Rgb(0xF3EFE4, 1.0),
    function: Rgb(0x8FB4FF, 1.0),
    unit: Rgb(0x9AA7B8, 1.0),
    sign: Rgb(0x7D8A9C, 1.0),
    dim: Rgb(0x566274, 1.0),
    signal: Rgb(0x62F0D2, 1.0),
    question: Rgb(0xFF5CA8, 1.0),
    error: Rgb(0xFF5A5A, 1.0),
    glow: 0.5,
    curves: [Rgb(0x17B094, 1.0), Rgb(0x6A8CF0, 1.0), Rgb(0xE0508F, 1.0), Rgb(0xC9891F, 1.0), Rgb(0x9A6BE0, 1.0)],
};
pub const PAPER: Theme = Theme {
    name: "Paper",
    dark: false,
    back: Rgb(0xFBFAF6, 1.0),
    panel: Rgb(0xF4F2EB, 1.0),
    line: Rgb(0xE2DED2, 1.0),
    cell: Rgb(0xF2EFE5, 1.0),
    ink: Rgb(0x1B1F27, 1.0),
    name_ink: Rgb(0x1B1F27, 1.0),
    function: Rgb(0x2D55C4, 1.0),
    unit: Rgb(0x5C6470, 1.0),
    sign: Rgb(0x7A808A, 1.0),
    dim: Rgb(0x9A9A92, 1.0),
    signal: Rgb(0x0A7564, 1.0),
    question: Rgb(0xB3246F, 1.0),
    error: Rgb(0xC5302E, 1.0),
    glow: 0.0,
    curves: [Rgb(0x0A8A74, 1.0), Rgb(0x2D55C4, 1.0), Rgb(0xC2347D, 1.0), Rgb(0xB87400, 1.0), Rgb(0x7A3FC0, 1.0)],
};
pub fn by_name(name: &str) -> Theme {
    if name == PAPER.name { PAPER } else { K_SPACE }
}

/// The numogram: digits summed to one, the zone; its pair to nine and the demon between them.
pub fn zone(digits: &str) -> Option<(u32, String)> {
    let mut n: u32 = digits.chars().filter_map(|c| c.to_digit(10)).sum();
    if !digits.contains(|c: char| c.is_ascii_digit()) { return None }
    while n > 9 { n = n.to_string().chars().filter_map(|c| c.to_digit(10)).sum() }
    let high = n.max(9 - n);
    let demon = ["KATAK", "DJYNXX", "ODDUBB", "MURRUMUR", "UTTUNUL"][high as usize - 5];
    Some((n, format!("{high}::{} {demon}", 9 - high)))
}
pub const NOISE: &[char] = &['▓', '▒', '░', '█', '▚', '▞', '▙', '▟', 'Σ', 'Ξ', 'Ψ', 'Δ', '0', '1', '∂', '∫', 'λ', '⌁'];
/// Repeatable noise: no two frames alike, no state to keep.
pub fn noise(seed: u64) -> char {
    let x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    NOISE[((x ^ (x >> 29)) % NOISE.len() as u64) as usize]
}

#[test]
fn zones() {
    assert_eq!(zone("SCHEME"), None);
    assert_eq!(zone("107"), Some((8, "8::1 MURRUMUR".into())));
    assert_eq!(zone("338.627"), Some((2, "7::2 ODDUBB".into())));
    assert_eq!(zone("0"), Some((0, "9::0 UTTUNUL".into())));
}
