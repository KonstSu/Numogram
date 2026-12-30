# CalcCraft

A quick calculator sheet for the Mac: the plain input of SpeedCrunch, the recalculation of Mathcad, symbolic
mathematics by Maxima in the background. Rust and AppKit, about 1.5 MB. Not connected with either of them.

```sh
brew install maxima     # only for symbols; numbers and units work without it
tools/bundle.sh         # target/CalcCraft.app
cargo test              # needs Maxima
target/release/calccraft '100 km/h -> m/s' 'diff(x^3, x)'      # the same in the terminal, one argument per line
```

## Input

```
R = 4.7 kΩ                        names; a change recalculates the lines below
1/(2π R C)                        338.6 Hz: units, prefixes and constants
100 km/h -> m/s                   conversion, also: 20 °C -> °F, 255 -> hex
200 - 10%                         180
f(t) = t^2 + 1                    functions of your own
* 2                               goes on with the last result (ans)
x^2 - 3x = 1                      an equation with one unknown is solved
integrate(exp(-a x^2), x, 0, inf) Maxima asks for the sign of a, below the line
# a remark
```

- **The line with the cursor is text, all others are formulas** (menu View). The sign ≔ means that a line gives a name its
  value. Results stand on plates with a bar at the left: beside the input where there is room, else below. A line that
  only repeats itself (`R = 5 Ω`) has none. A click on a formula puts the cursor at about that place in the text.
- `## Title` makes a heading.
- **Completion** from the second letter: own names, functions, constants, units behind a number, and about 1500 functions
  of Maxima with their description, read from the manual that comes with it. Tab takes the entry; arrows and Return
  choose another; Esc closes. The status line shows the arguments of the function at the cursor.
- **Places to fill** are □. Tab goes to the next one, then out of the brackets. Selected text goes into the first.
- **Panel** (⌘\): symbols, forms, constants, units, functions; ⌘1 to ⌘5, search ⌘F. `\alpha` or a letter and ⌃G give Greek.
- **Constants** are CODATA 2022 and carry their units: `c_0`, `h_P`, `ħ`, `k_B`, `q_e`, `N_A` … A name of your own hides
  the constant.
- **Matrices**: `[1, 2; 3, 4]`, with `inv`, `det`, `transpose`, `eigenvalues`; `*` and `^` are those of matrices.
- Return works out the line from any place in it; ⌥↩ splits it.
- A product without a sign binds more tightly than a fraction bar: `1/2 x` is 1/(2 x). The reading is shown.
- `log` is decimal, `ln` natural, `log(b, x)` to a base, `root(n, x)` as in SpeedCrunch. Angles are in radians: `sin 30°`.
- A unit counts as one only behind a number: `5 V`, but `V` alone is a name. After `C = 100 nF` the text `3 C` means the
  variable, with a note; the long name `coulomb` is always the unit.
- 95 digits inside, 6 to 50 shown (menu View). Decimals go to Maxima as exact fractions.
- Definite integrals of Maxima are compared with a numeric one; a difference is reported. `Numeric result` means that
  there is no usable closed form.
- Click a result to copy it, right click for LaTeX.
- Functions of Maxima that touch files, the system or its own state are not available, nor are its plots.
- The sheet is saved while you type, in `~/Library/Application Support/local.calccraft`; New Sheet moves the old one to `Sheets` there.

## How it is made

| File | What |
|---|---|
| `src/num.rs`, `units.rs`, `eval.rs` | numbers (astro-float), units, the quick path without Maxima |
| `src/expr.rs` | reading the input and Maxima's answers, writing text, LaTeX and Maxima |
| `src/sheet.rs` | lines, names, what goes to Maxima, its answers kept for the next start |
| `src/maxima.rs`, `prelude.mac` | the process: started when first needed, stopped after 2 idle minutes, when its result is no longer wanted, or after 20 s |
| `src/catalog.rs`, `suggest.rs` | constants, symbols, forms; the reader of Maxima's manual (kept in `manual.txt`); completion |
| `src/layout.rs`, `ink.rs`, `theme.rs` | formulas as boxes, their drawing, the colours: K-Space (dark) and Paper |
| `src/app.rs`, `panel.rs`, `bars.rs` | an `NSTextView` with formulas in the place of its text; side panel; status line and list of completions |

Checks of the window (debug build only): `CALCCRAFT_SCRIPT=file` with the commands of `App::step`, `CALCCRAFT_FOLDER` for another
folder of data. `CALCCRAFT_TIME=1` prints how long the start and each change take.

`CALCCRAFT_CHECKS=file cargo test speedcrunch -- --ignored --nocapture` compares with the checks of SpeedCrunch (GPL, so neither
they nor its code are in here): lines of `CHECK_EVAL`, expression, result with tabs between, taken from its `testevaluator.cpp`.

The zone in the status line is the one of the numogram: the digits of the last result, summed to one.

Not there yet: plots, Julia.
