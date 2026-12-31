# Numogram

> *Zones 0 to 9. It counts before you ask.*

A calculator that is also a system of computation. A sheet for the Mac: opens like a pocket calculator, takes plain input, shows it as
formulas, recalculates what follows, and calls Maxima only when symbols are needed. Rust and AppKit, about 1.3 MB.

[SYNTAX.md](SYNTAX.md): the language. [VISION.md](VISION.md): where it goes, and the first law, speed. The look is after the CCRU; there is no connection with it, nor
with SpeedCrunch, Mathcad or Maple.

Needs a Mac and [Rust](https://rustup.rs). Tested on Apple silicon only.

```sh
git clone https://github.com/KonstSu/Numogram.git && cd Numogram
brew install maxima     # only for symbols; numbers and units work without it
tools/bundle.sh         # target/Numogram.app
cargo test              # needs Maxima
target/release/numogram '100 km/h -> m/s' 'd/dx x^3'      # the same in the terminal, one argument per line
```

## Use

The language is in [SYNTAX.md](SYNTAX.md). In short: `R = 4.7 kΩ`, `100 km/h -> m/s`, `x^2 = 4`, `int(x^2, x = 0..1)` or `int_0^1 x^2 dx`,
`M = (1, 2; 3, 4)`, `sqrt(8) -> exact`, `# a remark`.

- **The line with the cursor is text, all others are formulas** (menu View). The sign ≔ means that a line gives a name its
  value. Results stand on plates with a bar at the left: beside the input where there is room, else below. A line that
  only repeats itself (`R = 5 Ω`) has none. A click on a formula puts the cursor at about that place in the text.
- `## Title` makes a heading.
- **Completion** from the second letter: own names, functions, constants, units behind a number, and about 1500 functions
  of Maxima with their description, read from the manual that comes with it. Tab takes the entry; arrows and Return
  choose another; Esc closes. The status line shows the arguments of the function at the cursor.
- **Places to fill** are □. Tab goes to the next one, then out of the brackets. Selected text goes into the first.
- **Plots**: `plot(sin(x), x = 0..2π)`; pinch or ⌘ scroll zooms, dragging moves, double click resets, right click for more. Over an axis all of this changes only that axis; there no ⌘ is needed.
- **Always ready**: closing the window hides it, ⌃⌥N shows or hides it from any program. ⌘Q quits. To switch off: menu Numogram.
- **Panel** (⌘\): symbols, forms, constants, units, functions; ⌘1 to ⌘5, search ⌘F. `\alpha` or a letter and ⌃G give Greek.
- **Constants** are CODATA 2022 and carry their units: `c_0`, `h_P`, `ħ`, `k_B`, `q_e`, `N_A` … A name of your own hides
  the constant.
- Return works out the line from any place in it; ⌥↩ splits it.
- Angles are in radians: `sin 30°`.
- A unit counts as one only behind a number: `5 V`, but `V` alone is a name. After `C = 100 nF` the text `3 C` means the
  variable, with a note; the long name `coulomb` is always the unit.
- **Diagrams**: `diagram(t = 0..20)` and its signals on indented lines below, see SYNTAX.md. Wires have the colours of their curves; the
  pointer on a wire with a name shows its signal. **With the mouse**: drag a block to move it; drag from its right end, or from a wire, to a
  block (goes in; into Σ and × as one more), to a wire (is added) or into the open (choose what comes there); drag a tool from the row above
  onto a wire, a block or a free place, or click it for what is chosen; ⌫ takes the chosen block out or cuts the wire; double click chooses its
  text; right click for the rest. Each of these changes only the text of the lines, ⌘Z takes it back. Where blocks were moved to stands at
  the end of the notebook file; ⌘Z does not undo a move, *Arrange by Itself* does. Solved in the app itself (Dormand–Prince, relative error 1e-7 a step).
- **Events**: `when h < 0: h' = -0.8 h'` in a diagram. The moment is found to the last digits, then the solver begins anew. What bounces without
  end in a finite time comes to rest, and a note says when. A stiff system with events or clocks is refused so far.
- **Discrete time**: `every 0.1 s: u = 2 e` for digital controllers, `sample(u, T)`, and filters in z: `tf(1/(z - 0.5), u, 0.1)`. The solver lands
  exactly on every tick, so a digital controller and a plant that goes on between the ticks live in one diagram.
- **Julia** solves the stiff ones, whose parts differ much in speed (Rodas5P). The app notices them within milliseconds. Julia is needed only
  for these: installed by you, its solver set up once after a click, in a folder of the app; what is missing is loaded from Julia's package
  server into `~/.julia`. The first answer takes some seconds, a new system about 0.1 s, other numbers in it 1 or 2 ms. It stops after
  5 idle minutes.
- **Sliders**: `Kp = 2` gets one when a line below uses the name. Dragging changes the number in the text and everything that follows from it;
  ⌥ finer, ⇧ whole numbers, one ⌘Z takes the whole way back. `Kp = 2  # 0..10` sets the range, else it follows from the number and opens up at
  its end. A diagram, or a plot far below, has the sliders of its numbers above it as well. While one moves, the y axis only grows.
- **Money**: `100 EUR -> RUR`. Rates of the day from [currency-api](https://github.com/fawazahmed0/exchange-api) (CC0, market rates, not those of a
  central bank). They are asked for only when a sheet has two currencies, stay in memory while the program runs, and are never written to the
  disk. The whole table is loaded, so no amount leaves the computer. Without a connection there is no conversion; it is tried again every 20 s.
- 95 digits inside, 6 to 50 shown (menu View). Decimals go to Maxima as exact fractions.
- Definite integrals of Maxima are compared with a numeric one; a difference is reported. `Numeric result` means that
  there is no usable closed form.
- Click a result to copy it, right click for LaTeX.
- Functions of Maxima that touch files, the system or its own state are not available, nor are its plots.
- The sheet is saved while you type, in `~/Library/Application Support/local.numogram`, also without a file.
- **Notebooks**: ⌘S saves to a `.numogram` file, plain text with the zoom of the plots as remarks at its end. The dot in the red button
  means unsaved changes. A sheet that never had a file is kept when another one comes: File, Open Recent, Kept Sheets.
- **Export** (File): Markdown with formulas for `$$` and plots as PNG, or LaTeX with plots as PDF, in a folder beside the document. Plots
  have the zoom that they have on the screen. The LaTeX file is complete and goes through pdflatex, xelatex and lualatex.

## How it is made

| File | What |
|---|---|
| `src/num.rs`, `units.rs`, `eval.rs` | numbers (astro-float), units, the quick path without Maxima |
| `src/expr.rs` | reading the input and Maxima's answers, writing text, LaTeX and Maxima |
| `src/sheet.rs` | lines, names, what goes to Maxima, its answers kept for the next start |
| `src/edit.rs`, `hand.rs` | changes of a diagram as changes of its text; the mouse on it |
| `src/slide.rs`, `drag.rs` | sliders: the number in the text and its range; the mouse on them |
| `src/diagram.rs`, `wires.rs` | signals over time: units, solver, blocks; their places and the ways of the wires |
| `src/money.rs` | currencies and their rates of today |
| `src/maxima.rs`, `prelude.mac` | the process: started when first needed, stopped after 2 idle minutes, when its result is no longer wanted, or after 20 s |
| `src/julia.rs`, `serve.jl` | Julia: set up, started for stiff systems, asked and stopped; what runs in it |
| `src/catalog.rs`, `suggest.rs` | constants, symbols, forms; the reader of Maxima's manual (kept in `manual.txt`); completion |
| `src/layout.rs`, `ink.rs`, `theme.rs` | formulas as boxes, their drawing, the colours: K-Space (dark) and Paper |
| `src/plot.rs`, `chart.rs` | formulas as quick programs for f64, sampling, axes; their drawing |
| `src/notebook.rs` | notebook files, Markdown and LaTeX |
| `src/hotkey.rs` | ⌃⌥N |
| `src/app.rs`, `panel.rs`, `bars.rs` | an `NSTextView` with formulas in the place of its text; side panel; status line and list of completions |

Checks of the window (debug build only): `NUMOGRAM_SCRIPT=file` with the commands of `App::step`, `NUMOGRAM_FOLDER` for another
folder of data. `NUMOGRAM_TIME=1` prints how long the start and each change take.

`NUMOGRAM_CHECKS=file cargo test speedcrunch -- --ignored --nocapture` compares with the checks of SpeedCrunch (GPL, so neither
they nor its code are in here): lines of `CHECK_EVAL`, expression, result with tabs between, taken from its `testevaluator.cpp`.

The zone in the status line is the one of the numogram: the digits of the last result, summed to one.
