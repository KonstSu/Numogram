# The language of Numogram

One language for the calculator and for symbolic mathematics. When sources disagree, the first of these decides:

1. **Paper.** What a mathematician writes: `2π R C`, `sin 30°`, `|x|`, `int_0^1 x^2 dx`. Names follow ISO 80000-2: `ln`, `lg`, `lb`.
2. **A pocket calculator.** The habits of SpeedCrunch: `=` gives a value, `ans`, `200 - 10%`, a line may stay unfinished.
3. **Maple.** The names and order of everything symbolic: `int`, `diff(f, x$2)`, `sum(f, k = 1..n)`, `subs(x = 3, f)`.
4. **Haskell.** Brackets only where they mean something: `sin x`, `(1, 2, 3)`, `(1..5)`.
5. **Maxima.** All its functions can be called by their own names. Its other habits are read and mean the same as ours.

Every example below is run by `cargo test`; behind `→` stands the answer (`≈` its value as a number).

## Numbers and names

```numogram
2 + 2*2                 → 6
0.1 + 0.2               → 0.3
200 - 10%               → 180
R = 4.7 kΩ              → 4.7 kΩ
C = 100 nF              → 100 nF
1/(2π R C)              → 338.627538493 Hz
* 2                     → 677.255076987 Hz
f(t) = t^2 + 1          →
f(3)                    → 10
2^10                    → 1024
7 mod 3                 → 1
|3 - |5||               → 2
```

`x = 4` gives a value. An equation that is not of this form is solved: `x^2 = 4`. `:=`, `:` and `≔` also give a value.

A product without a sign binds more tightly than a bar: `1/2 x` is 1/(2 x), and the program says so.

## Units and constants

```numogram
100 km/h -> m/s         → 27.7777777778 m/s
20 °C -> °F             → 68 °F
h_P c_0/(500 nm) -> eV  → 2.47968396866 eV
sin 30°                 → 0.5
3 V + 2 A               → ! Cannot add V and A
```

A unit is one only behind a number: `5 V`. `V` alone is a name.

**Money.** `100 EUR -> RUR`, `100 $ -> €`, `20 USD/h * 8 h -> GEL`, and `EUR -> RUB` for the rate itself. Currencies are units with
the ISO codes of about 150 countries; RUR is read as RUB. The rates are those of today, with their date below the result, and need the
internet: without it the line says so. A sheet with one currency needs no rates. Exchanged amounts are shown to the cent.

## The arrow: in which form?

`->` never changes what an answer is, only how it looks: a unit, `hex` `bin` `oct`, or one of the forms below. Numbers are decimal,
symbols exact, unless the arrow says otherwise.

```numogram
1/3                     → 0.333333333333
1/3 -> exact            → 1/3  ≈ 0.333333333333
sqrt(8) -> exact        → 2*sqrt(2)  ≈ 2.82842712475
sin(π/3) -> exact       → sqrt(3)/2  ≈ 0.866025403784
int(x^2, x = 0..1) -> decimal → 0.333333333333
x^2 - 1 -> factor       → (x - 1)*(x + 1)
(p + q)^2 -> expand     → q^2 + 2*p*q + p^2
255 -> hex              → 0xFF
```

## Analysis

Two ways of writing, one meaning. The first is easier to type, the second is the one of paper.

```numogram
int(x sin(x), x)        → sin(x) - x*cos(x)
int x sin(x) dx         → sin(x) - x*cos(x)
int(x^2, x = 0..1)      → 1/3  ≈ 0.333333333333
int_0^1 x^2 dx          → 1/3  ≈ 0.333333333333
sum(1/k^2, k = 1..inf)  → π^2/6  ≈ 1.64493406685
sum_(k=1)^inf 1/k^2     → π^2/6  ≈ 1.64493406685
limit(sin(x)/x, x = 0)  → 1
lim_(x->0) sin(x)/x     → 1
lim_(x->0+) 1/x         → ∞
diff(sin(x), x)         → cos(x)
diff(x^5, x$2)          → 20*x^3
diff(x^2 y^3, x, y)     → 6*x*y^2
d/dx sin(x)             → cos(x)
d^2/dx^2 x^5            → 20*x^3
taylor(sin(x), x = 0, 5) → x - x^3/6 + x^5/120
subs(x = 3, x^2 + 1)    → 10
```

How far a sign reaches: `int` as far as its `dx`; `sum_`, `prod_`, `lim_` and `d/dx` as far as the product, so
`d/dx sin(x) + 1` is (d/dx sin x) + 1. The formula on the sheet shows how a line was read.

In `taylor` the number is the highest power. Maple counts the order of the rest, one more.

## Equations

The solutions are counted from 1: `s_1` or `s[1]`.

```numogram
s = solve(x^2 = 4, x)   → [x = -2, x = 2]
s_2 + 1                 → 3
solve((a + b = 3, a - b = 1), (a, b)) → [a = 2, b = 1]
nsolve(cos(u) = u, u = 0..1) → [u = 0.739085133215]  (Numeric result)
dsolve(y'' + y = 0, y(t)) → y = k1*sin(t) + k2*cos(t)
```

## Lists and matrices

Round brackets do; `,` separates, `;` begins a row. Square ones are read as well.

```numogram
M = (1, 2; 3, 4)        → [1, 2; 3, 4]
M (1; 2)                → [5; 11]
M[1, 2]                 → 2
det(M)                  → -2
inv(M)                  → [-2, 1; 3/2, -1/2]  ≈ [-2, 1; 1.5, -0.5]
(1..5)                  → [1, 2, 3, 4, 5]
mean(1, 2, 3)           → 2
std(1, 2, 3)            → 1
std_p(1, 2, 3)          → sqrt(2)/sqrt(3)  ≈ 0.816496580928
```

`std` and `var` are those of a sample (n − 1), `std_p` and `var_p` those of all (n). Maxima means the latter by `std`.

## Plots

```numogram
plot(sin(x), x = 0..2π) → plot: x = 0..6.283, y = -1.14..1.14
plot(x^2, x = -1..1, y = 0..1) → plot: x = -1..1, y = 0..1
τ = 2 ms                → 2 ms
plot(5 V exp(-t/τ), t = 0 s..10 ms) → plot: t = 0 ms..10 ms, y = -0.314 V..5.348 V
plot((sin(u), d/du sin(u))) → plot: u = -10..10, y = -1.14..1.14
```

A plot is a line of the sheet and follows the names above it. Without a range x goes from −10 to 10; y is chosen so that the curves fit,
and a pole does not flatten the rest. Up to five curves; they need the same unit. What needs Maxima, such as `d/dx`, is worked out first.

Pinch or ⌘ scroll zooms around the pointer (with ⌥ only x), dragging moves, a double click goes back. Over the numbers of an
axis the wheel, two fingers, a pinch or dragging change that axis alone. The curve is computed anew for every
view, so it stays sharp. A right click writes the view into the line or copies the picture.

A number that a line below uses can be dragged: `a = 2` has a slider at its right end. Its range is chosen, or written as a remark in the
unit of the line: `R = 4.7 kΩ  # 1..10`.

## Diagrams

```
Kp = 2
Ki = 0.5
diagram(t = 0..20)
  e = 1 - y
  u = Kp e + Ki int(e)
  y = tf(1/(s^2 + s + 1), u)
```

The indented lines below `diagram` are its signals, in any order; Return indents the next one, and an empty line ends them. They are seen
as blocks and wires, and their course is drawn. Everything of the sheet can be used: values, units, functions of your own.

- `int(u)` is the integral over time from 0, `int(u, 5)` begins with 5.
- `tf(G, u)` sends u through a transfer function, a fraction in s. s counts per second.
- `x'' = -4 x` with `x(0) = 1` and `x'(0) = 0`: a signal given by its rate. Without a line for it, the beginning is 0.
- `step(t - 2)` is 0 and from t = 2 on 1.
- `diagram((y, u), t = 0..20)` draws only these signals. Else it is the last one, with those that have the same unit.
- `when h < 0: h' = -0.8 h', n = n + 1` is an event: at the moment when the condition becomes true, signals given by their rate jump. `<` and
  `>` wait for that direction, `=` for both. All new values are worked out from the old ones. A counter is a signal with `n' = 0`.
- `every 0.1 s: i = i + e, u = 2 e + i` works at t = start, start + 0.1 s, … All new values are worked out from the old ones, also those of other
  lines with the same clock. In between they are held, and the first one is 0 or `u(0) = …`. The period may be a frequency: `every 10 Hz: …`.
- `sample(u, T)` takes u at each tick and holds it. `tf(1/(z - 0.5), u, T)` is a filter in z; the third part, its period, tells it from one in s.
  In a tick filters go on first, then samplers take their input, then `every` works. A tick at the very end is not run.
- Behind a number `s` are seconds, `step(t - 2 s)`; in the fraction of a `tf` it is always the s of the transfer function.
- With units, time needs one too: `t = 0..20 s`; then `int` of volts gives volts times seconds.
- A loop needs something with a memory, an `int` or a `tf`: `y = 1 - y` alone is no signal.
- `0 + 0`, `2*0` or `int(0)`: the 0 waits for a wire.
- Behind a / everything up to the next sign with spaces belongs below, as in the whole language: write `-g sin θ / l` or `8/3*z`.

A ball that bounces, and how often it did:

```
diagram(h, t = 0..5 s)
  h'' = -9.81 m/s^2
  h(0) = 1 m
  n' = 0 Hz
  when h < 0: h' = -0.8 h', n = n + 1
```

## Read as well

```numogram
%pi                     → 3.14159265359
%e^2                    → 7.38905609893
b := 5                  → 5
g(x) := x^2             →
g(b)                    → 25
integrate(z^2, z, 0, 1) → 1/3  ≈ 0.333333333333
subst(3, z, z^2)        → 9
find_root(cos(z) = z, z, 0, 1) → [z = 0.739085133215]  (Numeric result)
expand((p + q)^2);      → q^2 + 2*p*q + p^2
```

Where a name means different things to Maxima and to a calculator, the calculator wins: `trunc(-2.5)` is −2, `log` is decimal.

## Not there yet

Functions without a name (`x -> x^2`), `map`, `where`, conditions, comparisons; plots of `x^2 + y^2 = 1`, of points and in 3D. See [VISION.md](VISION.md).
