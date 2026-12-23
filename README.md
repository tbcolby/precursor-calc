# Precursor Calculator

A graphing calculator for [Precursor](https://precursor.dev) on the Xous OS. It keeps fractions and whole numbers exact, draws curves, solves for x, shows its working for derivatives, knows its units, and still has an HP-style four-level RPN mode.

Status: builds at the toolkit's xous-core anchor, clippy-clean, host tests pass (`cd core && cargo test`). Used on real Xous in an emulator, with tapes written by version 0.2 and with damaged ones. **Not tested on a real device.** Screenshots in `screenshots/` are from version 0.1 and show the old layout.

## Features

- **Exact answers**: `1/3+1/4` is `7/12`, `0.1+0.2` is `0.3`, and `100!` keeps all 158 digits (up to about 4,900). Roots, logs and most angles are rounded 64-bit numbers. `D` shows everything about an answer: every digit, the part of a decimal that repeats, its primes, hex and binary, and a thousand digits of pi.
- **Graphs** (F2): up to three curves in x. R goes to the next place a curve crosses nothing, M to the next peak or low point, X to where two curves meet, A shades and adds up an area, S gives the slope, T shows a table.
- **Solving**: `x^2=2x+1` gives `1 - sqrt(2), 1 + sqrt(2)`. Polynomials with fraction answers and all quadratics are exact, complex answers included. Anything else is searched for between -1000000 and 1000000, and the screen says that there may be others.
- **Calculus**: `diff(x^2*sin(x))` is a formula, and `D` lists each rule used. `diff(x^2,3)` is the slope at 3; `int(x^2,0,1)` is the area, `1/3`. Angles are in radians here, and it says so.
- **Integrals as formulas**: `int(x sin(x)^2)`, `int(sqrt(4-x^2))`, `int(1/(x^3+1))`: by the table, by substitution, by parts, by simple fractions. Nothing is shown until its slope has been compared with what you asked for. If there's no formula it can find, it says so, and `int(f,a,b)` still gives the number. F2 draws the answer over the question.
- **Algebra**: `factor(x^4-16)`, `expand((a+b)^3)`, `apart(1/(x^2-1))`, `simplify(sin(x)^2+cos(x)^2)`. Factoring uses fractions only, up to the 16th power.
- **Series and limits**: `taylor(cos(x),6)`, `taylor(ln(x),1,4)` near 1, `limit(sin(x)/x,0)`, `limit((1+1/x)^x,inf)`. When the two sides differ it gives both. When it can only see the numbers settling, it says "about".
- **Units**: `60 mph in km/h`, `5 ft 11 in in cm`, `70 kg * 9.81 m/s^2 in n`. Length, mass, time, speed, temperature, area, volume, force, pressure, energy, power, data and electricity. Metres and seconds don't add.
- **Grids** (F3 `g` fills one in): `[1,2;3,4]`, exact. `det inv tr rref rank trace dot cross norm eig id`, powers, `a[2,1]` for one number. `D` shows each row operation.
- **3D**: `sin(x)*cos(y)`, `z=x^2-y^2`, a curve such as `[cos(t),sin(t),t/9]`, or a surface in u and v such as a ring. Turn it with the arrows, see it lit, as a net or in layers, find the highest and lowest place, and the volume under it.
- **Shapes**: `x^2+y^2=25`, `r=cos(5t)`, `[cos(t),sin(2t)]`, and shaded regions: `y>x^2-3`, `1<x^2+y^2<4`. Up to three at once, with the cross walking along any of them.
- **Dials**: an unknown letter in a graph, as in `a*sin(b x)`, can be turned with `[` and `]`, or left to turn by itself with `P`. `K` keeps the values.
- **Questions**: `x^2<4` answers `-2 < x < 2`. `3 ft < 1 m` is true. A comparison is worth 1 or 0, so `(x<0)*x^2` is a curve in pieces.
- **Statistics**: `mean median mode sd sdp var varp quart sort count corr`, exact when the list is. F2 draws a list as bars, a box or a line, and two rows as points with a line, quadratic, cubic, exponential, power or logarithm through them. `B` finds the best, `S` keeps it as `fit(x)`.
- **Chance**: `normcdf invnorm tcdf invt chicdf invchi fcdf binompdf binomcdf poissonpdf poissoncdf`, `rand randint randnorm` from the device's random source, and `ttest chitest tint` with their working.
- **Complex numbers**: `sqrt(-4)` is `2i`, `(1+i)^10` is `32i`, exact where they can be. Every function takes them; `re im arg conj cis` too. A polynomial gives all its roots, and F2 draws them as points on the plane.
- **Several equations**: `2x+3y=7, x-y=1/2` is exact, with the elimination step by step. Ones that curve, such as `x^2+y^2=25, x+y=7`, are searched for.
- **Programs** (F3 `r`): written on the device, with `if`, `while`, `for`, `repeat`, procedures of your own, lists, questions, and a pen that draws. F1 has a list of words, F2 runs it, and a mistake takes you to its line. Nine come with it: a guessing game, a tree, a dragon, primes, a clock hand.
- **Functions that call themselves**: `fib(n)=when(n<2,n,fib(n-1)+fib(n-2))`, and `fib(1000)` is exact. `when` can hold several questions.
- **Find anything** (`?`): seventy abilities and twenty constants of nature, searchable by ordinary words such as "mortgage" or "average", each with lines to run. A test runs every one of them.
- **Money** (F3 `i`): a loan or savings in five numbers. Fill in four and it works out the fifth, with a picture and a table by year. On the line: `payment(200000,6%,30)`, `grow(1000,5%,10)`, `npv`, `irr`. Interest is added 12 times a year on the screen, and once a year in `grow`, `npv` and `irr`.
- **Constants**: `lightspeed`, `gravity`, `planck`, `avogadro` and others, with their units, from the 2022 CODATA list. `lightspeed in km/h`, `70 kg*gravity`.
- **Take it back**: `U` undoes up to sixty steps, a whole sum included. After a mistake the cursor stands where the line went wrong.
- **Names**: `r=4`, `f(x)=x^2-2`. They are kept. F3 `n` lists them and F3 `f` forgets them.
- **Percentages**: `80+15%` is 92, `15% of 80` is 12. With a number after it, `%` is the remainder: `17%5`.
- **Whole numbers**: `gcd lcm ncr npr mod factor prime`, `and or xor`, `0xff`, `0b1010`, `255 in hex`, and a screen of bits to flip (`P`).
- Also `sum(k^2,k,1,9)`, `prod`, `min`, `max`, `root(27,3)`, `logb(8,2)`.

- **Algebraic mode**: type an expression, Enter evaluates. Usual precedence; `^` is right-associative; unary minus binds looser than `^` (`-2^2 = -4`) and tighter than `*`. A function applies to the operand right after it (`sin 30+1 = sin(30)+1`, `-sqrt(4)+1 = -1`, `sin(30)^2 = 0.25`), and `sin30` is `sin 30`. Brackets left open at the end are closed for you. Postfix `!`. Implicit multiplication (`2pi`, `2(3)`, `2sqrt(9)`). An expression that starts with `+ * / ^ % !` continues the previous answer (`*2` means `ans*2`); a leading `-` is negation. Scientific literals (`1.5e-3`).
- **RPN mode**: X, Y, Z, T registers and LASTx with real HP stack lift: ENTER copies X to Y and disables lift, CLx disables lift, operations (and CHS on a finished number) enable it. `1 ENTER 2 ENTER 3 + +` is 6. EEX and CHS during entry. A failed operation leaves the stack as it was.
- **Functions** (F1): sqrt, x², x³, 1/x, ln, log, log2, eˣ, 10ˣ, n! (gamma for non-integers), abs, floor, ceil, round, cbrt, sin/cos/tan and inverses, sinh/cosh/tanh, asinh, π, e.
- **Errors, never crashes**: division by zero, overflow (any non-finite result), domain errors and syntax errors are shown on screen. Exact trig at the usual angles (`sin(180) = 0`, `sin(30) = 0.5`, `tan(45) = 1`); `tan` at a pole is an error.
- **Display**: up to 12 significant digits (no `12345678.9000000004`; `0.1+0.2-0.3` is 0), scientific notation from 1e12 and below 1e-4. HEX/OCT/BIN show the integer part: a `~` prefix marks a truncated fraction, values beyond 64-bit show "out of range".
- **Memory** M0–M9, **angle modes** DEG/RAD/GRAD, **display bases** DEC/HEX/OCT/BIN.
- **A paper tape** of the last 60 sums, in both modes, that is still there tomorrow. ↑ ↓ mark a sum on it and bring it back to change or work out again. RPN prints sums too: `3 ENTER 4 +` is `3+4`, `7`.
- **The answer so far** grows while you type, before you press Enter.
- **Mend a sum in the middle**: ← → move the cursor.

## Keys

`∴` opens the system menu and never reaches the app. There is no Shift layer: upper-case letters are commands, lower-case letters are typed into expressions (algebraic) or are stack commands (RPN).

| Where | Key | Action |
|---|---|---|
| Both modes | `0-9` `.` | Number entry |
| | `+ - * / ^ %` | Operators (`%` is remainder with the sign of the dividend, not percent) |
| | Enter (RPN also `=`) | Evaluate; with nothing typed, bring back the last sum (ALG) / ENTER (RPN) |
| | Backspace | Delete a character (RPN outside entry: CLx) |
| | Space | A space, as in `5 ft` (ALG) / CLx (RPN) |
| | `C` | ALG: clear the line, and again to clear the answer. RPN: stack and LASTx |
| | `D` / `P` | All about the answer / its bits |
| | `?` or `H` / `U` | Find anything / take back the last step |
| | `M` / `A` / `B` | Toggle ALG/RPN / cycle angle mode / cycle display base |
| | `S` then `0-9` | Store ans (ALG) or X (RPN) in a register |
| | `K` then `0-9` | Recall a register (the prompt lists their values) |
| | F1 | Functions, eight pages: F1 again or → turns the page |
| | F2 | Graph |
| | F3 | More |
| | F4 | Leave the app (it stays running; state is saved if it changed) |
| Algebraic | `a-z` `( ) ! = ,` | Type function names, `ans`, `pi`, `e` |
| | ↑ ↓ | Bring back a sum from the tape |
| | ← → | Move in the sum |
| RPN | `n` | CHS (change sign; the exponent's sign during EEX) |
| | `e` | EEX (exponent entry) |
| | `x` | Swap X and Y |
| | `r`, ↓ / `u`, ↑ | Roll down / roll up |
| | `l` | LASTx |
| | `!` | Factorial |
| Menus and prompts | listed key | Choose the item |
| | F4, Backspace | Close |
| Graph | ← → , . | Move the cross by four columns, or by one |
| | ↑ ↓ | Another curve |
| | `+` `-` `f` | Closer, further, fit |
| | `r m x a s t d` | Root, peak, meeting, area, slope, table, drop this curve |
| Grid | arrows, Enter | Move, next cell |
| | F2 F3 / `X` `Y` / `T` | Add a column, a row / remove a row, a column / turn it on its side |
| | F1 | Done: puts it in the line |
| | `[` `]` / Enter / `P` / `K` | Turn a letter / the next letter / by itself / keep it |
| | `Q` | Same scale both ways |
| 3D | arrows / `+` `-` / `T` | Turn it / closer or wider / from above |
| | `N` / `P` / W A S D | Lit, net or layers / spin / move the cross |
| | `H` `L` / `V` | Highest and lowest / volume |
| Data | ← → / ↑ ↓ | Walk along it / next picture or curve |
| | `B` `S` `R` / `+` `-` `N` / `D` | Best fit, keep it, misses / bars, bell curve / every number |
| Money | arrows, Enter | Choose a number, work it out from the others |
| | F1 / F2 / F3 | Loan or savings / table by year / use this number in a sum |
| Find | letters / ↑ ↓ / ← → / Enter | Search / choose / its examples / try it |
| Bits | Space, arrows | Flip, move |
| | `w n - l r o b c` | Width, not, minus, shifts, rotate, swap bytes, clear |
| | Enter | Use as the answer |

In programs: Enter runs, `E` changes, `N` starts a new one, `X` twice throws one away. While writing: F1 words, F2 run, F3 takes a line out and, on an empty line, puts it back. While running: F4 stops it, ↑ ↓ read back, `R` runs it again.

## Programs

One thing to a line. The first line, after a `#`, is the name. Space at the start of a line is put there for you.

```
# Times table
ask "Of?", n
for k=1 to 10
  print k, " x ", n, " = ", k*n
end
```

| Words | |
|---|---|
| `x=5` `a=[1,2]` `a[3]=9` | A value, a list, and a list made one longer |
| `print a, "text"` / `ask "How many?", n` | Say something / ask for a number |
| `if` `else if` `else` `end` | In a condition one `=` asks. `and` and `or` join two |
| `while x<9`, `repeat 4`, `for k=1 to 9 step 2`, `break`, `end` | Again and again |
| `to tree(n)` … `return` … `end` | A piece you call by name. What is first given a value inside it stays inside |
| `f(x)=x^2` | A function |
| `go 50` `turn 90` `face 0` `move 0,0` `up` `down` | The pen. The middle is 0,0 and turning is to the right, in degrees |
| `line` `circle` `disc` `dot` `write "text"` `clear` | The picture, 320 by 300 |
| `wait 1` `stop` | Seconds / the end |

A program sees your names but never changes them. It can always be stopped. Pieces can be 200 deep inside one another, a list holds 400 numbers, and a program 4,000 characters. `clear` works at most three times a second, so that nothing can flash.

In algebraic mode a menu function inserts parseable text (`sqrt(`, `^2`, `!`, `1/(`, or `^-1` after a number), and +/- wraps the whole input in `-( )`.

## Storage

| PDDB dictionary | Key | Contents |
|---|---|---|
| `calc.settings` | `state` | JSON: `version`, mode, angle mode, base, M0–M9, ans, RPN stack and LASTx, the last 60 sums, the exact answer, names, functions, curves, programs |

- Written through `precursor-appkit`'s `Store`, which writes a spare copy first so that a power cut can't lose the tape, and a shorter record never leaves a stale tail. Version 0.1 wrote over the old value in place, which corrupted the record whenever it got shorter.
- Saved when something changed: 2.5 to 5 seconds after the last key, on leaving the app, and on losing focus.
- Reloaded when a PDDB basis is locked or unlocked.
- Versions 0.1 to 0.3 still load. Version 0.3 won't write over a record from 0.4. A damaged record is copied to `state.damaged` and the tape starts clean. Once there is a program in it, 0.10 and older won't write over the record. A record that a newer version wrote is not overwritten; the status line says so, and F3 `w` lets you overwrite it deliberately.
- Non-finite values can't be stored (all results are checked), so the record always round-trips.

## Limitations

- Nothing has been timed on a real device. The stack a function needs was measured on a computer: the deepest test runs in 100 KB there, and Xous gives an app 128 KB.
- RPN works in rounded numbers.
- A function can call itself 16 deep, or be worked out from the bottom up when it has one whole number. After 20,000 calls it gives up and says so. It can't be drawn.
- Programs work with numbers and lists, not with text.
- Many formulas have an integral it can't find, and some, such as `e^(-x^2)`, have none.
- One unknown at a time. Units can't be used in graphs or equations with an unknown.
- RPN constants and stack moves are not printed on the tape.

## Building

Builds inside a [xous-core](https://github.com/betrusted-io/xous-core) tree. With [xous-dev-toolkit](https://github.com/tbcolby/xous-dev-toolkit):

```bash
bin/integrate --xous-root ~/xous-core --grade ~/Dev/precursor/precursor-calc   # build, clippy, tests, lint
```

Host tests alone: `cd core && cargo test`.

## Layout

```
core/src/functions.rs   functions, operators, errors (never NaN/inf)
core/src/big.rs         whole numbers of any length, fractions, pi
core/src/expr.rs        what was typed, as a tree
core/src/eval.rs        exact evaluation, names, units
core/src/calculus.rs    solving, derivatives, areas
core/src/complex.rs     numbers with an i, and all roots of a polynomial
core/src/algebra.rs     factoring, integrals, series and limits
core/src/solid.rs       surfaces and curves in space
core/src/stats.rs       lists, chance, tests and fits
core/src/grid.rs        matrices and the grid editor
core/src/graph.rs       curves and the places worth stopping at
core/src/guide.rs       what `?` searches, and the constants
core/src/money.rs       loans and savings
core/src/program.rs     programs: reading, running and writing them
core/src/bits.rs        the bit view
core/src/units.rs       units, all with exact factors
core/src/parser.rs      grammar notes and one-number evaluation
core/src/rpn.rs         four-level stack with HP stack lift
core/src/format.rs      display formatting
core/src/menu.rs        F1-F3 menus
core/src/calculator.rs  key-driven controller and saved state
core/src/tests.rs       key-sequence and regression tests
src/main.rs             GAM registration and message loop
src/app.rs              persistence glue
src/ui.rs               drawing
capture.py              Renode capture sequence (not yet run)
```

## Author

Tyler Colby, [Colby's Data Movers, LLC](https://colbysdatamovers.com). Licensed under the Apache License, Version 2.0 (see [LICENSE](LICENSE)).
