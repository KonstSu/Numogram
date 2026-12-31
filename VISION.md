# Numogram: what it is meant to become

Written down on 2026-12-30 from the conversations of the first day. *Wanted* is what the author asked for, *decided* is how it is
done now, *open* waits for an answer.

## The idea

> *Recovered from the Decimal Labyrinth: an instrument that counts. It opens before it is called.*

Numogram looks as if the CCRU had built it: an artefact, half terminal, half ritual object, named after the numogram as Telegram and
Instagram are named after what they send. Under that surface it is a serious mathematical product. This is fiction as a frame: the
project has no connection with the CCRU or its members, and nothing in it claims one.

The rule that keeps both halves honest: **the occult is in the look and the names, never in the numbers.** An answer is exact, or says
that it is not; the zone in the status line decorates a result and never changes it.

## First law: it opens like a calculator

Mathcad, Python and Julia are not used as everyday calculators because one has to wait for them. Numogram must be both the calculator
and the system of computation:

- It starts with the least it needs, in the time that the window itself takes, and answers simple lines at once.
- Everything heavier is a **core** of its own that is loaded when a line first needs it, in the background, and leaves when idle.
- A core that is missing takes only its own functions away. A core that hangs is stopped; the sheet never waits.

| | Budget | Measured on an M1 Pro, 2026-12-30 |
|---|---|---|
| First picture | the time of an empty AppKit window + 30 ms | about 140 ms; an empty window needs about 125 ms |
| A simple line | 1 ms | 0.01 to 0.4 ms |
| A key in a sheet of 500 lines | 30 ms | about 24 ms (debug build) |
| Memory at rest | 60 MB | 47 MB |

A change that breaks the budget is not finished. To be faster than an empty window, the program has to be there already: it stays in the
background when its window closes, and ⌃⌥N brings it back (decided; can be switched off).

## Cores

| Core | For | State |
|---|---|---|
| **Quick** (Rust, inside) | numbers with 95 digits, units, constants, functions, names | there |
| **Maxima** | symbolic mathematics | there: started when needed, stopped after 2 idle minutes |
| **Julia** | stiff systems in diagrams; later large matrices, optimisation, equations without an explicit solution | there for diagrams: started when needed, stopped after 5 idle minutes. Starts slowly, so it must never be needed for simple things |
| **Haskell** | its spirit is in the syntax; as a core | open: what would it do that the others do not? |

All cores speak through one narrow door: an expression goes in; a result, a question or a failure comes out (`maxima.rs` shows the shape).
The sheet does not know who answered. Which core takes a line is decided by the functions in it, and can be seen.

## Language

Wanted: as standard as possible after Maple, somewhere between SpeedCrunch, Maxima, Haskell and Maple, with few square brackets, because
they are hard to type. Decided: [SYNTAX.md](SYNTAX.md), with its order of who wins in a dispute. Its examples are tests.

Next from Haskell, in this order: functions without a name (`x -> x^2`), `map`, `where`, conditions as cases. Each must also read well on paper.

## Everything on one bagel

Wanted: plots, something like Simulink, parts of Julia, all in one until it collapses into a single mathematical thing. The danger is a
heap of programs in one window. What keeps it one:

- **One sheet.** A plot and a diagram are lines of the sheet like any other; they use its names and units and follow its changes.
- **One language.** `plot(sin(x), x = 0..2π)` has the range of `int`. A block of a diagram is a function or an equation of the sheet.
- **One door** for every core.

The numogram has places for the parts (a proposal for names, not a structure to obey):

| Region | Zones | Part |
|---|---|---|
| Time-Circuit | 1 2 4 5 7 8 | dynamics: diagrams, simulation, differential equations |
| Warp | 3 6 | plots: how things bend |
| Plex | 0 9 | symbols, limits, infinity |

## Order of work

1. **Sheet and language** (now): syntax, constants, matrices, the look.
2. **Plots** (there: curves with units, zoom, live while a value above changes; no core needed). Sliders for values. Next: points, implicit curves.
3. **Julia as a core**: `dsolve` with numbers where Maxima has no closed form; large matrices.
4. **Diagrams**: blocks and wires as a view of a system of equations of the sheet. The text stays the truth, the diagram shows it. There: written as text, solved in Rust so that nothing has to be waited for. Drawn with the mouse as well, each change one of the text. Sliders change a number while the response is drawn anew. Julia solves the stiff ones. Events let signals jump. `every`, `sample` and filters in z are discrete time. Next: diagrams inside diagrams.

Every step ends with something that is useful by itself.

## Is it there already?

Nothing found that joins all of this (a short search on 2026-12-30, not a study). The neighbours, and what to learn from them:

- [Numbat](https://github.com/sharkdp/numbat) (Rust): a calculator and language with units as types and `->` to convert. Closest in spirit; no symbolic mathematics.
- SpeedCrunch: how fast and plain a calculator can be. Mathcad: a sheet that recalculates and looks like paper.
- Maple with MapleSim, Mathematica with System Modeler: symbols and simulation from one house, but large and closed.
- [ModelingToolkit](https://docs.sciml.ai/ModelingToolkit/dev/) (Julia): symbolic equations that become fast simulations; the likely engine for step 4. It has no graphical editor.

## Not to forget

- SpeedCrunch and Maxima are under the GPL. Their code and manuals stay outside the repository; Maxima runs as a process of its own.
- "Numogram" is a word of the CCRU. No program for the Mac with this name turned up in a quick search; before anything is published,
  look properly.
