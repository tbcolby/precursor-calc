//! Drawing. Layout comes from the canvas size; nothing is hard-coded to the
//! panel resolution. One full redraw per key press (no timed redraws).


use calc_core::bits::Bits;
use calc_core::calculator::{Plane, Overlay, Page, View};
use calc_core::graph::{Area, Graph, COLUMNS};
use calc_core::grid::{Grid, Sheet};
use calc_core::guide::Guide;
use calc_core::money::{cents, Money};
use calc_core::program::{indents, title, Desk, Pad, Run, State, HIGH, SAMPLES, WIDE, WORDS};
use calc_core::solid::{Look, Solid};
use calc_core::stats::{brief, range, Data};
use calc_core::functions::NumberBase;
use calc_core::{Calculator, Mode};
use gam::menu::*;
use gam::GlyphStyle;
use precursor_appkit::screen::{Screen, MARGIN};

const FOOTER: &str = "F1 functions  F2 graph  F3 more  ? find  U undo  F4 leave";

/// Right-aligned single line ending at the right margin, top at `y`.
fn text_right(screen: &Screen, y: isize, style: GlyphStyle, text: &str) {
    let w = screen.size().x;
    screen.text_right(Point::new(w - MARGIN, y), (w - 2 * MARGIN) as u16, style, text);
}

/// The main result: as large as fits. Long binary takes two small lines
/// rather than losing its last digits.
fn big_value(screen: &Screen, y: isize, value: &str) {
    let value = &calc_core::format::ellipsize(value, 88);
    let n = value.chars().count();
    if n <= 20 {
        // Large text set from the right loses its last character: let that be a space.
        text_right(screen, y, GlyphStyle::Large, &format!("{value} "));
    } else if n <= 32 {
        text_right(screen, y, GlyphStyle::Regular, value);
    } else {
        let small = screen.line_height(GlyphStyle::Small) - 2;
        let first: String = value.chars().take(n - n / 2).collect();
        let rest: String = value.chars().skip(n - n / 2).collect();
        text_right(screen, y, GlyphStyle::Small, &first);
        text_right(screen, y + small, GlyphStyle::Small, &rest);
    }
}

/// Shown until there is a tape to show: what to type, and the capital-letter keys.
const HELP_ALG: [&str; 11] = [
    "Type a sum and press Enter.",
    "",
    "1/3+1/4     100!     80+15%",
    "60 mph in km/h     5 ft 11 in in cm",
    "x^2=x+1     diff(x^3)     f(x)=x^2-2",
    "sin(x) and F2 draws it.",
    "",
    "D  all about the answer     P  its bits",
    "M  algebra or RPN     C  clear     A  angles",
    "B  decimal, hex, octal, binary",
    "?  find anything      U  take it back",
];

const HELP_RPN: [&str; 11] = [
    "Numbers first, then what to do with them.",
    "",
    "3 Enter 4 +     adds 3 and 4",
    "x  swap X and Y     n  change the sign",
    "l  take back the last X",
    "↑ ↓  roll the stack",
    "",
    "M  algebra or RPN     C  clear",
    "A  degrees, radians, gradians",
    "B  decimal, hex, octal, binary",
    "?  find anything      U  take it back",
];

/// Label at the left, value right-aligned on the same row.
fn row(screen: &Screen, y: isize, style: GlyphStyle, label: &str, value: &str) {
    let h = screen.line_height(style);
    if style == GlyphStyle::Large {
        big_value(screen, y, value);
    } else {
        text_right(screen, y, style, value);
    }
    screen.text_in(Point::new(MARGIN, y), Point::new(MARGIN + 34, y + h), GlyphStyle::Small, label);
}

/// The input with a cursor in it, at most `most` characters around the cursor.
fn input_line(before: &str, after: &str, most: usize) -> String {
    let after_n = after.chars().count().min(most / 3);
    let n = before.chars().count();
    let room = most - after_n;
    let mut s = String::new();
    if n > room {
        s.push('…');
        s.extend(before.chars().skip(n - room + 1));
    } else {
        s.push_str(before);
    }
    s.push(if after.is_empty() { '_' } else { '|' });
    s.extend(after.chars().take(after_n));
    if after.chars().count() > after_n {
        s.push('…');
    }
    s
}

/// The paper: it comes out of the slot above the display and goes up. Where the
/// tape begins its edge is torn; a long one runs off the top.
fn draw_tape(screen: &Screen, calc: &Calculator, top: isize, floor: isize) {
    const EDGE: isize = 8;
    let w = screen.size().x;
    let (small, regular) = (screen.line_height(GlyphStyle::Small), screen.line_height(GlyphStyle::Regular));
    let (left, right) = (EDGE + 14, w - EDGE - 14);
    let tape = calc.tape();
    let mark = calc.marked();
    let show = |h: &calc_core::calculator::HistoryEntry| {
        let s = calc.printed(h);
        if !h.answer.is_empty() {
            return calc_core::format::ellipsize(&s, 34);
        }
        // Long binary numbers would need several lines.
        if s.chars().count() > 34 { calc_core::format::format_number(h.result, NumberBase::Decimal) } else { s }
    };
    // Short sums share a line with their answer.
    let shared = |expr: &str, answer: &str| expr.chars().count() + answer.chars().count() <= 32;
    let mut y = floor - 10;
    // The marked sum is always in view, with one after it if there is one.
    let newest = mark.map_or(tape.len(), |m| if tape.len() - m > 8 { m + 4 } else { tape.len() });
    let mut frame = None;
    let mut first = newest;
    for i in (0..newest).rev() {
        let answer = show(&tape[i]);
        let one = shared(&tape[i].expr, &answer);
        let height = if one { regular + 5 } else { regular + small + 6 };
        if y - height < top + 2 {
            break;
        }
        y -= height;
        let at = if one { y } else { y + small + 1 };
        screen.text_right(Point::new(right, at), 230, GlyphStyle::Bold, &answer);
        let (style, most) = if one { (GlyphStyle::Regular, 32) } else { (GlyphStyle::Small, 46) };
        let edge = if one { right - 9 * answer.chars().count() as isize } else { right };
        screen.text_in(Point::new(left, y), Point::new(edge.max(left + 40), y + screen.line_height(style)), style, &calc_core::format::ellipsize(&tape[i].expr, most));
        if mark == Some(i) {
            frame = Some((y - 2, y + height - 3));
        }
        first = i;
    }
    let mut rects = Vec::new();
    let paper_top = if tape.is_empty() {
        let help = if calc.mode() == Mode::Rpn { HELP_RPN } else { HELP_ALG };
        let y = floor - 16 - (small + 3) * help.len() as isize;
        for (i, line) in help.iter().enumerate() {
            screen.text_in(Point::new(left, y + (small + 3) * i as isize), Point::new(right, y + (small + 3) * i as isize + small), GlyphStyle::Small, line);
        }
        Some(y - 12)
    } else if first == 0 && y > top + 12 {
        Some(y - 12)
    } else {
        None
    };
    let start = paper_top.unwrap_or(top);
    if let Some(t) = paper_top {
        // Torn: a zigzag.
        rects.extend((EDGE..w - EDGE).map(|x| {
            let p = (x - EDGE) % 8;
            let y = t + if p < 4 { p } else { 8 - p };
            (Point::new(x, y), Point::new(x, y + 1))
        }));
    }
    rects.push((Point::new(EDGE, start), Point::new(EDGE, floor)));
    rects.push((Point::new(w - EDGE - 1, start), Point::new(w - EDGE - 1, floor)));
    // The holes at both sides, and the slot.
    for y in (start + 10..floor - 6).step_by(14) {
        rects.push((Point::new(EDGE + 5, y), Point::new(EDGE + 7, y + 2)));
        rects.push((Point::new(w - EDGE - 8, y), Point::new(w - EDGE - 6, y + 2)));
    }
    rects.push((Point::new(MARGIN - 2, floor - 3), Point::new(w - MARGIN + 1, floor)));
    screen.fill_rects(rects, PixelColor::Dark);
    if let Some((a, b)) = frame {
        screen.frame(Point::new(left - 5, a), Point::new(right + 4, b), 1);
    }
}

/// The plane: a grid of dots, the axes, the curves and the cross.
fn draw_graph(screen: &Screen, g: &Graph) {
    let w = screen.size().x;
    let top = screen.header(&g.title());
    let bottom = screen.footer(match (g.table, g.dials.all.is_empty(), g.curves()[g.on()].is_height()) {
        (true, ..) => "↑↓ move  T graph  F4 back",
        (_, false, _) => "[ ] turn it  Enter next letter  P play  K keep  F4",
        (_, _, true) => "←→ ↑↓ + -  R root  M peak  X meet  A area  S slope  T table",
        _ => "←→ walk  ↑↓ other side  + -  S slope  Q round  F4",
    });
    let (small, regular) = (screen.line_height(GlyphStyle::Small), screen.line_height(GlyphStyle::Regular));
    let floor = bottom - regular - small - 6;
    let whole = |y: isize, style, text: &str| screen.text_in(Point::new(MARGIN, y), Point::new(w - MARGIN, y + screen.line_height(style)), style, text);
    whole(floor + 3, GlyphStyle::Bold, &g.place());
    whole(floor + 3 + regular, GlyphStyle::Small, &g.said());
    if g.table {
        return draw_table(screen, g, top + 6, floor);
    }
    let win = g.window();
    let (left, high) = ((w - COLUMNS as isize) / 2, floor - top - 1);
    let px = |x: f64| left + ((x - win.left) / (win.right - win.left) * (COLUMNS - 1) as f64).round().clamp(-9999.0, 9999.0) as isize;
    let py = |y: f64| floor - 1 - ((y - win.low) / (win.high - win.low) * high as f64).round().clamp(-9999.0, 9999.0) as isize;
    let right = left + COLUMNS as isize - 1;
    let mut rects = Vec::new();
    // The grid: one dot where two lines would cross, and a number where one meets the axis.
    let (sx, sy) = (calc_core::graph::step(win.right - win.left), calc_core::graph::step((win.high - win.low) * 0.7));
    let along = |from: f64, to: f64, by: f64| (0..40).map(move |i| ((from / by).ceil() + i as f64) * by).take_while(move |v| *v <= to);
    for x in along(win.left, win.right, sx) {
        for k in 0..high / 8 {
            rects.push((Point::new(px(x), top + 4 + k * 8), Point::new(px(x), top + 4 + k * 8)));
        }
    }
    for y in along(win.low, win.high, sy) {
        for k in 0..COLUMNS as isize / 8 {
            rects.push((Point::new(left + 3 + k * 8, py(y)), Point::new(left + 3 + k * 8, py(y))));
        }
    }
    let (ax, ay) = (px(0.0), py(0.0));
    // Numbers on the axes, kept in view when the axes are not. First, because
    // text clears what is behind it.
    let place = |v: f64| calc_core::format::format_decimal((v * 1e9).round() / 1e9);
    let label_y = if (top + 4..floor - small).contains(&ay) { ay + 2 } else { floor - small };
    let mut free = left;
    for x in along(win.left, win.right, sx).filter(|x| x.abs() > sx / 2.0) {
        let text = place(x);
        let half = 4 * text.chars().count() as isize;
        if px(x) - half > free && px(x) + half < right {
            screen.text_in(Point::new(px(x) - half, label_y), Point::new(px(x) + half + 8, label_y + small), GlyphStyle::Small, &text);
            free = px(x) + half + 6;
        }
    }
    let label_x = if (left..right - 50).contains(&ax) { ax + 4 } else { left + 2 };
    for y in along(win.low, win.high, sy).filter(|y| y.abs() > sy / 2.0) {
        if py(y) > top + small && py(y) < floor - 2 * small {
            screen.text_in(Point::new(label_x, py(y) - small / 2), Point::new(label_x + 70, py(y) + small / 2 + 1), GlyphStyle::Small, &place(y));
        }
    }
    if (left..=right).contains(&ax) {
        rects.push((Point::new(ax, top + 1), Point::new(ax, floor - 1)));
    }
    if (top..floor).contains(&ay) {
        rects.push((Point::new(left, ay), Point::new(right, ay)));
    }
    // The area, as slanting lines between the curve and nothing.
    let shade = match g.area() {
        Area::None => None,
        Area::From(a) => Some((a, g.x())),
        Area::Between(a, b, _) => Some((a, b)),
    };
    let ys = &g.curves()[g.on()].ys;
    if let Some((a, b)) = shade.filter(|_| !ys.is_empty()) {
        let (a, b) = (px(a.min(b)).max(left), px(a.max(b)).min(right));
        for x in a..=b {
            let y = ys[(x - left) as usize];
            if y.is_finite() {
                let (p, q) = (py(y).clamp(top + 1, floor - 1), ay.clamp(top + 1, floor - 1));
                rects.extend((p.min(q)..=p.max(q)).filter(|v| (v + x) % 4 == 0).map(|v| (Point::new(x, v), Point::new(x, v))));
            }
        }
    }
    let inside = |x: isize, y: isize| x >= left && x <= right && y > top && y < floor;
    let cell = calc_core::graph::CELL as isize;
    for (n, c) in g.curves().iter().enumerate() {
        // Shade: dots, each region with a pattern of its own so that where they overlap is darker.
        let cols = COLUMNS / calc_core::graph::CELL + 1;
        for (i, _) in c.inside.iter().enumerate().filter(|(_, v)| **v) {
            let (col, row) = ((i % cols) as isize, (i / cols) as isize);
            let on = match n {
                0 => (col + row) % 2 == 0,
                1 => (col + row) % 2 == 1,
                _ => col % 2 == 0,
            };
            let (x, y) = (left + col * cell, top + row * high / (c.inside.len() / cols - 1).max(1) as isize);
            if on && inside(x, y) {
                rects.push((Point::new(x, y), Point::new(x + (n == 2) as isize, y)));
            }
        }
        let heavy = (n == g.on()) as isize;
        let mut stroke = |(ax, ay): (isize, isize), (bx, by): (isize, isize), skip: &dyn Fn(isize) -> bool| {
            let k = (bx - ax).abs().max((by - ay).abs()).max(1);
            if k > 2000 {
                return;
            }
            // Runs of dots in one row or column go out as one.
            for i in 0..=k {
                let (x, y) = (ax + (bx - ax) * i / k, ay + (by - ay) * i / k);
                if inside(x, y) && !skip(x + y) {
                    rects.push((Point::new(x, y), Point::new((x + heavy).min(right), (y + heavy).min(floor - 1))));
                }
            }
        };
        for p in &c.pieces {
            stroke((px(p[0]), py(p[1])), (px(p[2]), py(p[3])), &|k| c.is_open() && k.rem_euclid(8) > 4);
        }
        for p in c.path.windows(2) {
            let ok = |v: (f64, f64)| v.0.is_finite() && v.1.is_finite();
            // A leap right across is a pole.
            if ok(p[0]) && ok(p[1]) && (p[0].0 - p[1].0).abs() < (win.right - win.left) && (p[0].1 - p[1].1).abs() < (win.high - win.low) {
                stroke((px(p[0].0), py(p[0].1)), (px(p[1].0), py(p[1].1)), &|_| false);
            }
        }
        let mut last: Option<(f64, isize)> = None;
        for (i, &y) in c.ys.iter().enumerate() {
            if !y.is_finite() {
                last = None;
                continue;
            }
            let here = py(y);
            let x = left + i as isize;
            // From one side of the view to the other in a step is a pole, not a line.
            let from = match last {
                Some((v, p)) if !((v > win.high && y < win.low) || (v < win.low && y > win.high)) => p,
                _ => here,
            };
            last = Some((y, here));
            // Solid, dashes, dots.
            if (n == 1 && i % 10 > 5) || (n == 2 && i % 5 > 1) {
                continue;
            }
            let (a, b) = (from.min(here), from.max(here));
            if b < top + 1 || a > floor - 1 {
                continue;
            }
            // The one the cross is on is a little heavier.
            let heavy = (n == g.on()) as isize;
            rects.push((Point::new(x, a.max(top + 1)), Point::new((x + heavy).min(right), (b + heavy).min(floor - 1))));
        }
    }
    screen.fill_rects(rects, PixelColor::Dark);
    let (cx, cy) = (px(g.x()), py(g.y()));
    if g.y().is_finite() && (top + 1..floor).contains(&cy) {
        screen.fill_rects([(Point::new(cx - 4, cy - 4), Point::new(cx + 4, cy + 4))], PixelColor::Light);
        screen.frame(Point::new(cx - 5, cy - 5), Point::new(cx + 5, cy + 5), 2);
        screen.fill_rects([(Point::new(cx, cy), Point::new(cx, cy))], PixelColor::Dark);
    } else if (left..=right).contains(&cx) {
        screen.fill_rects((0..high / 6).map(|k| (Point::new(cx, top + 2 + k * 6), Point::new(cx, top + 4 + k * 6))), PixelColor::Dark);
    }
}

fn draw_table(screen: &Screen, g: &Graph, top: isize, floor: isize) {
    let w = screen.size().x;
    let regular = screen.line_height(GlyphStyle::Regular) + 5;
    let n = ((floor - top) / regular - 1).max(3) as usize;
    let heads = g.heads();
    let wide = (w - 2 * MARGIN) / heads.len() as isize;
    let cell = |i: usize, y: isize, style, text: &str| screen.text_right(Point::new(MARGIN + wide * (i as isize + 1) - 4, y), (wide - 6) as u16, style, text);
    for (i, text) in heads.iter().enumerate() {
        cell(i, top, GlyphStyle::Bold, &calc_core::format::ellipsize(text, (wide / 9) as usize));
    }
    screen.line(Point::new(MARGIN, top + regular - 3), Point::new(w - MARGIN, top + regular - 3));
    for (i, row) in g.rows(n).iter().enumerate() {
        let y = top + regular * (i as isize + 1);
        for (j, text) in row.iter().enumerate() {
            cell(j, y, GlyphStyle::Regular, text);
        }
        if i == n / 2 {
            screen.frame(Point::new(MARGIN, y - 2), Point::new(w - MARGIN, y + regular - 4), 1);
        }
    }
}

/// Sixty-four switches, eight to a row, and what they add up to.
fn draw_bits(screen: &Screen, b: &Bits) {
    let w = screen.size().x;
    let top = screen.header(&format!("Bits   {} wide, {} on", b.width(), b.ones()));
    let bottom = screen.footer("Space flip  W width  N not  L R shift  O round  F4 back");
    let rows = b.width() as isize / 8;
    let regular = screen.line_height(GlyphStyle::Regular);
    let small = screen.line_height(GlyphStyle::Small);
    const CELL: isize = 32;
    let left = (w - 8 * CELL) / 2 + 10;
    let (mut dark, mut light) = (Vec::new(), Vec::new());
    for bit in 0..b.width() as isize {
        let (x, y) = (left + (7 - bit % 8) * CELL, top + 8 + (rows - 1 - bit / 8) * CELL);
        dark.push((Point::new(x, y), Point::new(x + CELL - 5, y + CELL - 5)));
        if !b.is_set(bit as u32) {
            light.push((Point::new(x + 1, y + 1), Point::new(x + CELL - 6, y + CELL - 6)));
        }
        if bit % 8 == 7 {
            screen.text_right(Point::new(left - 6, y + 8), 30, GlyphStyle::Small, &bit.to_string());
        }
    }
    screen.fill_rects(dark, PixelColor::Dark);
    screen.fill_rects(light, PixelColor::Light);
    let at = b.at() as isize;
    let (x, y) = (left + (7 - at % 8) * CELL, top + 8 + (rows - 1 - at / 8) * CELL);
    screen.frame(Point::new(x - 3, y - 3), Point::new(x + CELL - 2, y + CELL - 2), 2);
    let mut y = top + 16 + rows * CELL;
    let (signed, unsigned) = (b.signed().to_string(), b.unsigned().to_string());
    let mut lines = vec![("Number", unsigned.clone())];
    if signed != unsigned {
        lines.push(("Signed", signed));
    }
    lines.extend([("Hex", b.hex()), ("Octal", b.octal()), ("Letters", b.letters()), ("This bit", format!("{at}, worth {}", 1u64 << at))]);
    for (name, text) in lines {
        if y + regular > bottom {
            break;
        }
        screen.text_in(Point::new(MARGIN + 4, y + 2), Point::new(80, y + 2 + small), GlyphStyle::Small, name);
        screen.text_in(Point::new(84, y), Point::new(w - MARGIN, y + regular), GlyphStyle::Regular, &text);
        y += regular + 3;
    }
}

/// The grid being filled in: the marked cell is written out in full below.
fn draw_sheet(screen: &Screen, s: &Sheet) {
    let w = screen.size().x;
    let top = screen.header(&format!("Grid   {} by {}", s.rows(), s.cols)) + 6;
    let bottom = screen.footer("F1 done  F2 column  F3 row  X Y remove  T turn  F4 back");
    let regular = screen.line_height(GlyphStyle::Regular);
    let floor = bottom - regular - 10;
    let (row, across) = (regular + 8, 5.min(s.cols));
    let wide = (w - 2 * MARGIN) / across as isize;
    let fits = ((floor - top) / row) as usize;
    let (r, c) = (s.at / s.cols, s.at % s.cols);
    let (r0, c0) = ((r + 1).saturating_sub(fits), (c + 1).saturating_sub(across));
    for i in 0..fits.min(s.rows() - r0) {
        for j in 0..across {
            let at = (r0 + i) * s.cols + c0 + j;
            let (x, y) = (MARGIN + wide * j as isize, top + row * i as isize);
            screen.frame(Point::new(x, y), Point::new(x + wide, y + row), 1);
            screen.text_right(Point::new(x + wide - 5, y + 4), (wide - 8) as u16, GlyphStyle::Regular, &calc_core::format::ellipsize(&s.cells[at], (wide / 9) as usize));
            if at == s.at {
                screen.frame(Point::new(x + 1, y + 1), Point::new(x + wide - 1, y + row - 1), 2);
            }
        }
    }
    let place = format!("{},{}   {}_", r + 1, c + 1, s.cells[s.at]);
    screen.text_in(Point::new(MARGIN + 2, floor + 4), Point::new(w - MARGIN, floor + 4 + regular), GlyphStyle::Bold, &place);
}

/// A surface or a curve in space.
fn draw_solid(screen: &Screen, s: &Solid) {
    let w = screen.size().x;
    let look = match s.look {
        _ if s.is_curve() => "",
        Look::Light => "   lit",
        Look::Net => "   net",
        Look::Bands => "   layers",
    };
    let top = screen.header(&format!("{}{look}", calc_core::format::ellipsize(&s.text, 30)));
    let bottom = screen.footer(match (s.dials.all.is_empty(), s.is_height()) {
        (false, _) => "arrows turn  [ ] dial  Enter next  N look  P spin  F4",
        (_, true) => "arrows turn  N look  P spin  WASD  H L high low  V  T  F4",
        _ => "arrows turn it  + -  N look  P spin  T top  F4 back",
    });
    let (small, regular) = (screen.line_height(GlyphStyle::Small), screen.line_height(GlyphStyle::Regular));
    let floor = bottom - regular - small - 6;
    let whole = |y: isize, style, text: &str| screen.text_in(Point::new(MARGIN, y), Point::new(w - MARGIN, y + screen.line_height(style)), style, text);
    whole(floor + 3, GlyphStyle::Bold, &s.place());
    whole(floor + 3 + regular, GlyphStyle::Small, &s.said());
    let (wide, high) = (COLUMNS, (floor - top - 2) as usize);
    let left = (w - wide as isize) / 2;
    let at = |x: i32, y: i32| Point::new(left + x as isize, top + 1 + y as isize);
    let (cross, ends) = s.marks(wide, high);
    for (x, y, name) in ends {
        if (10..wide as i32 - 10).contains(&x) && (8..high as i32 - 10).contains(&y) {
            screen.text_in(at(x - 4, y - 7), at(x + 10, y + 8), GlyphStyle::Small, name);
        }
    }
    let picture = s.picture(wide, high);
    screen.fill_rects(picture.runs().map(|(y, a, b)| (at(a as i32, y as i32), at(b as i32, y as i32))), PixelColor::Dark);
    if let Some((x, y)) = cross.filter(|c| (6..wide as i32 - 6).contains(&c.0) && (6..high as i32 - 6).contains(&c.1)) {
        screen.fill_rects([(at(x - 5, y - 5), at(x + 5, y + 5))], PixelColor::Light);
        screen.frame(at(x - 5, y - 5), at(x + 5, y + 5), 2);
        screen.fill_rects([(at(x - 1, y - 1), at(x + 1, y + 1))], PixelColor::Dark);
    }
}

/// Everything there is: what is asked at the top, what fits below, and lines to try at the bottom.
fn draw_guide(screen: &Screen, g: &Guide) {
    let w = screen.size().x;
    let top = screen.header("Find anything") + 6;
    let bottom = screen.footer("type to search  ↑↓ choose  ←→ examples  Enter try it  F4");
    let regular = screen.line_height(GlyphStyle::Regular);
    screen.frame(Point::new(MARGIN, top), Point::new(w - MARGIN, top + regular + 7), 2);
    let ask = if g.asked.is_empty() { "_   mortgage, average, dice, miles…".into() } else { format!("{}_", g.asked) };
    screen.text_in(Point::new(MARGIN + 8, top + 5), Point::new(w - MARGIN - 4, top + 5 + regular), if g.asked.is_empty() { GlyphStyle::Regular } else { GlyphStyle::Bold }, &ask);
    let list = top + regular + 15;
    let found = g.found();
    if found.is_empty() {
        screen.text_in(Point::new(MARGIN + 8, list + 6), Point::new(w - MARGIN, list + 6 + regular), GlyphStyle::Regular, "Nothing by that name. Try another word.");
        return;
    }
    let peek = regular + 4 * (regular + 4) + 16;
    let step = regular + 5;
    let rows = ((bottom - peek - list) / step).max(1) as usize;
    let first = g.at.saturating_sub(rows / 2).min(found.len().saturating_sub(rows));
    for (i, f) in found.iter().enumerate().skip(first).take(rows) {
        let y = list + (i - first) as isize * step;
        screen.text_in(Point::new(MARGIN + 8, y), Point::new(w - MARGIN - 92, y + regular), if i == g.at { GlyphStyle::Bold } else { GlyphStyle::Regular }, f.name());
        screen.text_right(Point::new(w - MARGIN - 8, y + 2), 100, GlyphStyle::Small, f.topic());
        if i == g.at {
            screen.frame(Point::new(MARGIN, y - 3), Point::new(w - MARGIN, y + regular + 1), 1);
        }
    }
    let y = bottom - peek;
    screen.fill_rects([(Point::new(MARGIN, y), Point::new(w - MARGIN, y + 1))], PixelColor::Dark);
    let f = found[g.at.min(found.len() - 1)];
    screen.text_in(Point::new(MARGIN, y + 7), Point::new(w - MARGIN, y + 7 + regular), GlyphStyle::Regular, f.what());
    if f.opens().is_some() {
        screen.text_in(Point::new(MARGIN + 14, y + 15 + regular), Point::new(w - MARGIN, y + 15 + 2 * regular), GlyphStyle::Bold, "Enter opens it");
    }
    // Four at a time around the marked one.
    let from = g.line.saturating_sub(3);
    for (i, l) in f.lines().iter().enumerate().skip(from).take(4) {
        let y = y + 13 + regular + (i - from) as isize * (regular + 4);
        if i == g.line {
            screen.text_in(Point::new(MARGIN, y), Point::new(MARGIN + 12, y + regular), GlyphStyle::Bold, ">");
        }
        let (text, draw) = l.strip_prefix("F2 ").map_or((*l, false), |t| (t, true));
        screen.text_in(Point::new(MARGIN + 14, y), Point::new(w - MARGIN - 40, y + regular), if i == g.line { GlyphStyle::Bold } else { GlyphStyle::Regular }, text);
        if draw {
            screen.text_right(Point::new(w - MARGIN - 4, y + 2), 50, GlyphStyle::Small, "draws");
        }
    }
}

/// Five numbers, and where the money goes, year by year.
fn draw_money(screen: &Screen, m: &Money, calc: &Calculator) {
    let w = screen.size().x;
    let top = screen.header(if m.saving { "Savings" } else { "A loan" }) + 6;
    let bottom = screen.footer(if m.table { "↑↓ years  F2 picture  F1 loan or savings  F4 back" } else { "Enter works out this one  F1 loan, savings  F2 table  F3 use" });
    let (small, regular) = (screen.line_height(GlyphStyle::Small), screen.line_height(GlyphStyle::Regular));
    let names = calc.names();
    let years = m.years(names);
    let step = regular + 9;
    let mut y = top + 2;
    if !m.table {
        for (i, (label, text)) in m.labels().iter().zip(&m.text).enumerate() {
            let on = i == m.at;
            screen.text_in(Point::new(MARGIN + 4, y + 3), Point::new(170, y + 3 + regular), if on { GlyphStyle::Bold } else { GlyphStyle::Regular }, label);
            let shown = if on { format!("{text}_") } else { text.clone() };
            screen.text_right(Point::new(w - MARGIN - 8, y + 3), 130, if i == m.found { GlyphStyle::Bold } else { GlyphStyle::Regular }, &shown);
            screen.frame(Point::new(174, y), Point::new(w - MARGIN, y + regular + 5), if on { 2 } else { 1 });
            if i == m.found {
                // What was worked out, not typed.
                screen.fill_rects([(Point::new(174, y), Point::new(179, y + regular + 5))], PixelColor::Dark);
            }
            y += step;
        }
        y += 4;
    }
    let [a, b] = if m.said.is_empty() { m.sum_up(names) } else { [m.said.clone(), String::new()] };
    screen.text_in(Point::new(MARGIN, y), Point::new(w - MARGIN, y + regular), GlyphStyle::Bold, &a);
    screen.text_in(Point::new(MARGIN, y + regular + 1), Point::new(w - MARGIN, y + 2 * regular + 1), GlyphStyle::Regular, &b);
    y += 2 * regular + 10;
    if years.is_empty() || !m.said.is_empty() {
        return;
    }
    if m.table {
        let cols = [(48isize, 40u16), (150, 100), (240, 90), (w - MARGIN, 88)];
        let line = |y: isize, style, all: [&str; 4]| all.iter().zip(cols).for_each(|(t, (x, wide))| screen.text_right(Point::new(x, y), wide, style, t));
        line(y, GlyphStyle::Small, ["Year", if m.saving { "Added" } else { "Paid" }, "Interest", if m.saving { "There" } else { "Left" }]);
        y += small + 5;
        screen.fill_rects([(Point::new(MARGIN, y - 3), Point::new(w - MARGIN, y - 3))], PixelColor::Dark);
        for (i, v) in years.iter().enumerate().skip(m.top) {
            if y + small > bottom - 2 {
                break;
            }
            line(y, GlyphStyle::Small, [&format!("{}", i + 1), &cents(v.paid), &cents(v.interest), &cents(v.left)]);
            y += small + 4;
        }
        return;
    }
    // A bar for each year. Interest is dark; what is your own is an outline.
    let floor = bottom - small - 8;
    let high = (floor - y - small - 4) as f64;
    let own = |v: &calc_core::money::Year| if m.saving { v.paid } else { v.paid - v.interest };
    // Savings pile up; a loan shows what each year's payments went to.
    let mut stack: Vec<(f64, f64)> = Vec::new();
    let (mut mine, mut theirs) = (if m.saving { years[0].left - years[0].paid - years[0].interest } else { 0.0 }, 0.0);
    for v in &years {
        if m.saving {
            (mine, theirs) = (mine + v.paid, theirs + v.interest);
        } else {
            (mine, theirs) = (own(v), v.interest);
        }
        stack.push((mine.max(0.0), theirs.max(0.0)));
    }
    let most = stack.iter().map(|s| s.0 + s.1).fold(1e-9, f64::max);
    let every = stack.len().div_ceil(52);
    let bars: Vec<(f64, f64)> = stack.iter().copied().step_by(every).collect();
    let wide = ((w - 2 * MARGIN) / bars.len() as isize).clamp(3, 40);
    let left = (w - wide * bars.len() as isize) / 2;
    let mut rects = Vec::new();
    for (i, (mine, theirs)) in bars.iter().enumerate() {
        let (x, r) = (left + i as isize * wide, left + (i as isize + 1) * wide - 2);
        let (a, b) = ((mine / most * high) as isize, (theirs / most * high) as isize);
        if b > 0 {
            rects.push((Point::new(x, floor - a - b), Point::new(r, floor - a)));
        }
        rects.extend([(Point::new(x, floor - a), Point::new(r, floor - a)), (Point::new(x, floor - a), Point::new(x, floor)), (Point::new(r, floor - a), Point::new(r, floor))]);
    }
    rects.push((Point::new(MARGIN, floor), Point::new(w - MARGIN, floor)));
    // What the two shades are.
    rects.push((Point::new(MARGIN, y + 2), Point::new(MARGIN + 8, y + 10)));
    screen.fill_rects(rects, PixelColor::Dark);
    screen.text_in(Point::new(MARGIN + 13, y), Point::new(MARGIN + 80, y + small), GlyphStyle::Small, "interest");
    screen.frame(Point::new(MARGIN + 84, y + 2), Point::new(MARGIN + 92, y + 10), 1);
    screen.text_in(Point::new(MARGIN + 97, y), Point::new(w - MARGIN, y + small), GlyphStyle::Small, if m.saving { "what you put in" } else { "what comes off the loan" });
    screen.text_in(Point::new(left, floor + 3), Point::new(left + 60, floor + 3 + small), GlyphStyle::Small, "Year 1");
    screen.text_right(Point::new(w - MARGIN, floor + 3), 60, GlyphStyle::Small, &format!("{}", years.len()));
}

/// Your programs, those that came with it, and how the marked one begins.
fn draw_programs(screen: &Screen, own: &[String], at: usize, sure: bool) {
    let w = screen.size().x;
    let top = screen.header("Programs") + 8;
    let bottom = screen.footer(match (sure, at < own.len()) {
        (true, _) => "X again throws it away for good   ↑↓ keeps it",
        (_, true) => "Enter run  E change  N new  X throw away  F4 back",
        _ => "Enter run  E look inside  N write a new one  F4 back",
    });
    let (small, regular) = (screen.line_height(GlyphStyle::Small), screen.line_height(GlyphStyle::Regular));
    let step = regular + 5;
    let peek = 9 * (small + 1) + 10;
    let rows = ((bottom - peek - top) / step) as usize;
    let all: Vec<&str> = own.iter().map(String::as_str).chain(SAMPLES).collect();
    let first = at.saturating_sub(rows / 2).min(all.len().saturating_sub(rows));
    for (i, s) in all.iter().enumerate().skip(first).take(rows) {
        let y = top + (i - first) as isize * step;
        let style = if i == at { GlyphStyle::Bold } else { GlyphStyle::Regular };
        screen.text_in(Point::new(MARGIN + 10, y), Point::new(w - MARGIN - 60, y + regular), style, &title(s));
        if i < own.len() {
            screen.text_right(Point::new(w - MARGIN - 8, y + 2), 60, GlyphStyle::Small, "yours");
        }
        if i == at {
            screen.frame(Point::new(MARGIN, y - 3), Point::new(w - MARGIN, y + regular + 1), 1);
        }
    }
    let y = bottom - peek;
    screen.fill_rects([(Point::new(MARGIN, y), Point::new(w - MARGIN, y))], PixelColor::Dark);
    // How it begins.
    let lines: Vec<String> = all[at].lines().map(String::from).collect();
    for (k, (l, deep)) in lines.iter().zip(indents(&lines)).skip(1).take(9).enumerate() {
        let (x, y) = (MARGIN + 10 + 10 * deep.min(8) as isize, y + 6 + k as isize * (small + 1));
        screen.text_in(Point::new(x, y), Point::new(w - MARGIN, y + small), GlyphStyle::Small, &calc_core::format::ellipsize(l, 46 - deep.min(8) * 2));
    }
}

/// A program being written. The space in front of each line shows what is inside what.
fn draw_pad(screen: &Screen, p: &Pad) {
    let w = screen.size().x;
    let top = screen.header(&title(&p.source())) + 6;
    let bottom = screen.footer("F1 words  F2 run  F3 take a line out  F4 done");
    let (small, regular) = (screen.line_height(GlyphStyle::Small), screen.line_height(GlyphStyle::Regular));
    let step = regular + 2;
    let floor = if p.trouble.is_some() { bottom - regular - 10 } else { bottom - 2 };
    let rows = ((floor - top) / step).max(1) as usize;
    let first = p.row.saturating_sub(rows / 2).min(p.lines.len().saturating_sub(rows));
    let deep = indents(&p.lines);
    for (i, line) in p.lines.iter().enumerate().skip(first).take(rows) {
        let y = top + (i - first) as isize * step;
        let inside = deep[i].min(10);
        let x = MARGIN + 24 + 12 * inside as isize;
        let most = 36 - inside * 3 / 2;
        let remark = line.starts_with('#');
        let text = if i == p.row {
            let cut = line.char_indices().nth(p.col).map_or(line.len(), |c| c.0);
            input_line(&line[..cut], &line[cut..], most)
        } else {
            calc_core::format::ellipsize(line, most)
        };
        screen.text_right(Point::new(MARGIN + 18, y + 3), 24, GlyphStyle::Small, &format!("{}", i + 1));
        screen.text_in(Point::new(x, y), Point::new(w - 2, y + regular), if remark { GlyphStyle::Bold } else { GlyphStyle::Regular }, &text);
        let mut rects: Vec<_> = (0..inside).map(|k| MARGIN + 26 + 12 * k as isize).flat_map(|x| (y..y + step).step_by(3).map(move |y| (Point::new(x, y), Point::new(x, y)))).collect();
        if p.trouble.as_ref().is_some_and(|t| t.line == i) {
            rects.push((Point::new(x, y + regular), Point::new(w - MARGIN, y + regular + 1)));
        }
        screen.fill_rects(rects, PixelColor::Dark);
    }
    if let Some(t) = &p.trouble {
        screen.text_in(Point::new(MARGIN + 4, floor + 5), Point::new(w - MARGIN, floor + 5 + regular), GlyphStyle::Bold, &t.what);
        screen.frame(Point::new(MARGIN - 2, floor + 1), Point::new(w - MARGIN + 2, bottom - 3), 1);
    }
    if let Some(at) = p.words {
        const SHOW: usize = 12;
        let (tl, br) = (Point::new(MARGIN + 6, top - 3), Point::new(w - MARGIN - 6, top - 3 + regular + 14 + SHOW as isize * (small + 6)));
        screen.fill(tl, br, PixelColor::Light);
        screen.frame(tl, br, 2);
        screen.text_in(Point::new(tl.x + 8, tl.y + 5), Point::new(br.x - 8, tl.y + 5 + regular), GlyphStyle::Bold, "↑↓ choose, Enter puts it in");
        let first = at.saturating_sub(SHOW / 2).min(WORDS.len() - SHOW);
        for (i, (word, what)) in WORDS.iter().enumerate().skip(first).take(SHOW) {
            let y = tl.y + regular + 11 + (i - first) as isize * (small + 6);
            screen.text_in(Point::new(tl.x + 10, y), Point::new(tl.x + 112, y + small), GlyphStyle::Small, word);
            screen.text_in(Point::new(tl.x + 114, y), Point::new(br.x - 6, y + small), GlyphStyle::Small, what);
            if i == at {
                screen.frame(Point::new(tl.x + 6, y - 3), Point::new(br.x - 4, y + small + 1), 1);
            }
        }
    }
}

/// A program at work: its picture, what it says, and what it asks.
fn draw_run(screen: &Screen, r: &Run) {
    let w = screen.size().x;
    let m = &r.machine;
    let mut top = screen.header(&m.title) + 4;
    let mut bottom = screen.footer(match &m.state {
        State::Running => "F4 stop",
        State::Asking(..) => "Type a number, then Enter   F4 stop",
        State::Done => "R again  ↑↓ read back  Enter done",
        State::Failed(_) => "Enter shows the line  R again  F4 back",
    });
    let regular = screen.line_height(GlyphStyle::Regular);
    if let Some(p) = &m.picture {
        let left = (w - WIDE as isize) / 2;
        let at = |x: usize, y: usize| Point::new(left + x as isize, top + y as isize);
        for (x, y, text) in &m.labels {
            if (0..WIDE as i32 - 8).contains(x) && (0..HIGH as i32 - 14).contains(y) {
                let (x, y) = (*x as usize, *y as usize);
                screen.text_in(at(x, y), at(WIDE - 1, y + 14), GlyphStyle::Small, text);
            }
        }
        screen.fill_rects(p.runs().map(|(y, a, b)| (at(a, y), at(b, y))), PixelColor::Dark);
        top += HIGH as isize + 4;
        screen.fill_rects([(Point::new(MARGIN, top - 2), Point::new(w - MARGIN, top - 2))], PixelColor::Dark);
    }
    let foot = match &m.state {
        State::Asking(words, _) => Some((words.clone(), format!("{}_", m.typed))),
        State::Failed(t) => Some((format!("Line {} went wrong", t.line + 1), t.what.clone())),
        _ => None,
    };
    if let Some((above, below)) = foot {
        let y = bottom - 2 * regular - 14;
        screen.frame(Point::new(MARGIN - 2, y), Point::new(w - MARGIN + 2, bottom - 4), 2);
        screen.text_in(Point::new(MARGIN + 6, y + 5), Point::new(w - MARGIN - 4, y + 5 + regular), GlyphStyle::Regular, if r.note.is_empty() { &above } else { &r.note });
        screen.text_in(Point::new(MARGIN + 6, y + 7 + regular), Point::new(w - MARGIN - 4, y + 7 + 2 * regular), GlyphStyle::Bold, &below);
        bottom = y - 2;
    }
    let step = regular + 1;
    let rows = ((bottom - top) / step).max(0) as usize;
    for (i, line) in r.words(38, rows).iter().enumerate() {
        let y = top + 2 + i as isize * step;
        screen.text_in(Point::new(MARGIN, y), Point::new(w - 2, y + regular), GlyphStyle::Regular, line);
    }
}

/// A list as bars, a box or a line; pairs as points with the curve that fits.
fn draw_data(screen: &Screen, d: &Data) {
    let w = screen.size().x;
    let pairs = d.is_pairs();
    let top = screen.header(&format!("{}   {} of them", d.title(), d.xs.len())) + 6;
    let bottom = screen.footer(match (pairs, d.kind) {
        (true, 0) => "←→ walk  ↑↓ fit a curve  B best  D all  F4 back",
        (true, _) => "↑↓ curve  B best  R misses  S keep fit(x)  D all  F4",
        (false, 0) => "←→ walk  + - bars  N bell  ↑↓ picture  D all  F4",
        _ => "←→ walk  ↑↓ picture  D all numbers  F4 back",
    });
    let (small, regular) = (screen.line_height(GlyphStyle::Small), screen.line_height(GlyphStyle::Regular));
    let mut floor = bottom - 2 * regular - 8;
    let say = |y: isize, style, text: &str| screen.text_in(Point::new(MARGIN, y), Point::new(w - MARGIN, y + screen.line_height(style)), style, text);
    say(floor + 4, GlyphStyle::Bold, &if d.said.is_empty() { d.place() } else { d.said.clone() });
    let under = match &d.fit {
        Some(f) => format!("y = {}   r2 {}", f.text, brief(f.r2)),
        None if pairs => "Up and down try six curves".into(),
        None => {
            let (m, s) = d.bell();
            format!("mean {}   spread {}", brief(m), brief(s))
        }
    };
    say(floor + 4 + regular, if under.chars().count() > 38 { GlyphStyle::Small } else { GlyphStyle::Regular }, &under);
    floor -= small + 4;

    let bars = if !pairs && d.kind == 0 { Some(d.bars()) } else { None };
    let miss = |i: usize| d.fit.as_ref().map_or(0.0, |f| d.ys[i] - f.at(d.xs[i]));
    let misses = pairs && d.extra && d.fit.is_some();
    let count = d.xs.len();
    let bell = d.bell();
    // What goes across and what goes up.
    let across = match (&bars, d.kind) {
        (Some((l, wide, n)), _) => (*l, l + wide * n.len() as f64),
        (None, 2) if !pairs => (1.0, count.max(2) as f64),
        _ => range(&d.xs),
    };
    let high_bar = bars.as_ref().map_or(1, |b| b.2.iter().copied().max().unwrap_or(1)) as f64;
    let bell_at = |x: f64| bars.as_ref().map_or(0.0, |b| count as f64 * b.1 * (-((x - bell.0) / bell.1).powi(2) / 2.0).exp() / (bell.1 * (2.0 * core::f64::consts::PI).sqrt()));
    let show_bell = bars.is_some() && d.extra && bell.1 > 0.0;
    let up = if bars.is_some() {
        (0.0, high_bar.max(if show_bell { bell_at(bell.0) } else { 0.0 }))
    } else if misses {
        let far = (0..count).map(|i| miss(i).abs()).fold(1e-300, f64::max);
        (-far, far)
    } else {
        range(if pairs { &d.ys } else { &d.xs })
    };
    let widen = |(a, b): (f64, f64), by: f64| if b > a { (a - (b - a) * by, b + (b - a) * by) } else { (a - 1.0, b + 1.0) };
    let across = if bars.is_some() { across } else { widen(across, 0.05) };
    let up = if bars.is_some() { (0.0, up.1 * 1.06) } else { widen(up, 0.07) };
    let (left, right) = (MARGIN + 30, w - MARGIN - 4);
    let px = |x: f64| left + ((x - across.0) / (across.1 - across.0) * (right - left) as f64).round().clamp(-9999.0, 9999.0) as isize;
    let py = |y: f64| floor - ((y - up.0) / (up.1 - up.0) * (floor - top) as f64).round().clamp(-9999.0, 9999.0) as isize;
    let mut rects = Vec::new();
    // Numbers under and beside it.
    let steps = |(a, b): (f64, f64), by: f64| (0..30).map(move |i| ((a / by).ceil() + i as f64) * by).take_while(move |v| *v <= b + by * 1e-6);
    let mut free = 0;
    for x in steps(across, calc_core::graph::step((across.1 - across.0) * 1.2)) {
        let text = brief((x * 1e9).round() / 1e9);
        let half = 4 * text.chars().count() as isize;
        rects.push((Point::new(px(x), floor), Point::new(px(x), floor + 3)));
        if px(x) - half > free && px(x) + half < w {
            screen.text_in(Point::new(px(x) - half, floor + 4), Point::new(px(x) + half + 8, floor + 4 + small), GlyphStyle::Small, &text);
            free = px(x) + half + 6;
        }
    }
    let flat = !pairs && d.kind == 1;
    if !flat {
        for y in steps(up, calc_core::graph::step((up.1 - up.0) * 1.2).max(if bars.is_some() { 1.0 } else { 0.0 })) {
            screen.text_right(Point::new(left - 5, py(y) - small / 2), 32, GlyphStyle::Small, &calc_core::format::ellipsize(&brief((y * 1e9).round() / 1e9), 5));
            rects.push((Point::new(left - 3, py(y)), Point::new(left, py(y))));
        }
        rects.push((Point::new(left, top), Point::new(left, floor)));
    }
    rects.push((Point::new(left, floor), Point::new(right, floor)));
    if misses {
        rects.push((Point::new(left, py(0.0)), Point::new(right, py(0.0))));
    }
    let mut curve = |f: &dyn Fn(f64) -> f64| {
        let mut last = None;
        for x in left..=right {
            let y = f(across.0 + (across.1 - across.0) * (x - left) as f64 / (right - left) as f64);
            if !y.is_finite() {
                last = None;
                continue;
            }
            let here = py(y);
            let from = last.unwrap_or(here);
            last = Some(here);
            let (a, b) = (from.min(here).max(top), from.max(here).min(floor));
            if a <= b {
                rects.push((Point::new(x, a), Point::new(x + 1, b)));
            }
        }
    };
    if show_bell {
        curve(&bell_at);
    }
    if let Some(f) = d.fit.as_ref().filter(|_| !misses) {
        curve(&|x| f.at(x));
    }
    if let Some((l, wide, n)) = &bars {
        for (i, k) in n.iter().enumerate() {
            let (a, b, t) = (px(l + wide * i as f64), px(l + wide * (i + 1) as f64), py(*k as f64));
            if *k == 0 {
                continue;
            }
            // Outlined and hatched; the marked one is solid.
            rects.extend([(Point::new(a, t), Point::new(b, t)), (Point::new(a, t), Point::new(a, floor)), (Point::new(b, t), Point::new(b, floor))]);
            if i == d.at {
                rects.push((Point::new(a + 3, t + 3), Point::new(b - 3, floor - 2)));
            } else {
                rects.extend((t + 1..floor).filter(|y| y % 4 == 0).flat_map(|y| (a + 1..b).filter(move |x| (x + y) % 8 == 0).map(move |x| (Point::new(x, y), Point::new(x, y)))));
            }
        }
    } else if flat {
        let f = d.five().map(px);
        let (mid, tall) = ((top + floor) / 2 - 30, 44);
        rects.push((Point::new(f[0], mid), Point::new(f[1], mid + 1)));
        rects.push((Point::new(f[3], mid), Point::new(f[4], mid + 1)));
        for (i, x) in f.into_iter().enumerate() {
            let half = if i == 0 || i == 4 { tall / 2 } else { tall };
            rects.push((Point::new(x - (i == 2) as isize, mid - half), Point::new(x + 1, mid + half)));
            if i == d.at {
                // A pointer from below.
                rects.extend((0..9).map(|k| (Point::new(x - k, mid + half + 6 + k), Point::new(x + k, mid + half + 6 + k))));
            }
        }
        for y in [mid - tall, mid + tall] {
            rects.push((Point::new(f[1], y), Point::new(f[3], y + 1)));
        }
        // Every number, piled up where they are close.
        let mut piles = std::collections::HashMap::new();
        for v in &d.xs {
            let k: &mut isize = piles.entry(px(*v) / 5).or_insert(0);
            *k += 1;
            let y = floor - 1 - 5 * *k;
            if y > mid + tall + 24 {
                let x = px(*v) / 5 * 5;
                rects.push((Point::new(x, y), Point::new(x + 2, y + 2)));
            }
        }
    } else {
        for i in 0..count {
            let (x, y) = if pairs { (px(d.xs[i]), py(if misses { miss(i) } else { d.ys[i] })) } else { (px(i as f64 + 1.0), py(d.xs[i])) };
            if misses {
                rects.push((Point::new(x, y.min(py(0.0))), Point::new(x, y.max(py(0.0)))));
            } else if !pairs && i > 0 {
                screen.line(Point::new(px(i as f64), py(d.xs[i - 1])), Point::new(x, y));
            }
            let r = if count > 100 { 1 } else { 2 };
            rects.push((Point::new(x - r, y - r), Point::new(x + r, y + r)));
            if i == d.at {
                rects.extend([(Point::new(x - 7, y - 7), Point::new(x + 7, y - 6)), (Point::new(x - 7, y + 6), Point::new(x + 7, y + 7)), (Point::new(x - 7, y - 7), Point::new(x - 6, y + 7)), (Point::new(x + 6, y - 7), Point::new(x + 7, y + 7))]);
            }
        }
    }
    screen.fill_rects(rects, PixelColor::Dark);
}

/// Numbers with an i, as arrows from the middle.
fn draw_plane(screen: &Screen, p: &Plane) {
    let w = screen.size().x;
    let top = screen.header("Across: plain   Up: with an i") + 4;
    let bottom = screen.footer("arrows: next one   F4 back");
    let line = screen.line_height(GlyphStyle::Regular);
    let floor = bottom - 2 * line - 12;
    let half = ((w / 2 - 4).min((floor - top) / 2 - 2)) as f64;
    let (cx, cy) = (w / 2, (top + floor) / 2);
    let reach = p.reach();
    let at = |x: f64, y: f64| Point::new(cx + (x / reach * half) as isize, cy - (y / reach * half) as isize);
    let h = half as isize;
    screen.line(Point::new(cx - h, cy), Point::new(cx + h, cy));
    screen.line(Point::new(cx, cy - h), Point::new(cx, cy + h));
    let step = calc_core::graph::step(reach * 2.0);
    for k in 1..=(reach / step) as i32 {
        for s in [-1.0, 1.0] {
            let (a, b) = (at(s * step * k as f64, 0.0), at(0.0, s * step * k as f64));
            screen.line(Point::new(a.x, a.y - 3), Point::new(a.x, a.y + 3));
            screen.line(Point::new(b.x - 3, b.y), Point::new(b.x + 3, b.y));
        }
    }
    // The circle of size one, in dots, when it can be seen.
    if reach < 8.0 {
        for k in 0..72 {
            let (s, c) = (k as f64 * core::f64::consts::PI / 36.0).sin_cos();
            let d = at(c, s);
            screen.fill(d, Point::new(d.x + 1, d.y + 1), PixelColor::Dark);
        }
    }
    for (i, r) in p.points.iter().enumerate() {
        let d = at(r.re, r.im);
        screen.line(Point::new(cx, cy), d);
        let size = if i == p.at { 6 } else { 3 };
        screen.fill(Point::new(d.x - size, d.y - size), Point::new(d.x + size, d.y + size), PixelColor::Dark);
    }
    let marked = &p.points[p.at];
    let line_at = |y: isize, style, text: &str| screen.text_in(Point::new(MARGIN, y), Point::new(w - MARGIN, y + line), style, text);
    line_at(floor + 4, GlyphStyle::Bold, &format!("{} of {}   {}", p.at + 1, p.points.len(), marked.text));
    line_at(floor + 6 + line, GlyphStyle::Regular, &p.about());
}

/// A grid as an answer, between its brackets. Gives where its top came.
fn draw_answer_grid(screen: &Screen, g: &Grid, bottom: isize) -> isize {
    const ROWS: usize = 6;
    let w = screen.size().x;
    let row = screen.line_height(GlyphStyle::Regular) + 3;
    let (rows, cols) = (g.rows.min(ROWS), g.cols.min(5));
    let cell = |r: usize, c: usize| calc_core::format::ellipsize(&g.at(r, c).short(), 11);
    let wide = (0..rows).flat_map(|r| (0..cols).map(move |c| (r, c))).map(|(r, c)| cell(r, c).chars().count()).max().unwrap_or(1) as isize * 8 + 14;
    let wide = wide.min((w - 60) / cols as isize);
    let (right, top) = (w - MARGIN - 8, bottom - row * rows as isize - 2);
    for r in 0..rows {
        for c in 0..cols {
            // What doesn't fit is said with dots; D shows it all.
            let more = (r + 1 == rows && g.rows > rows) || (c + 1 == cols && g.cols > cols);
            let x = right - wide * (cols - 1 - c) as isize - 6;
            screen.text_right(Point::new(x, top + 2 + row * r as isize), (wide - 4) as u16, GlyphStyle::Regular, &if more { "…".into() } else { cell(r, c) });
        }
    }
    let left = right - wide * cols as isize - 4;
    for (x, way) in [(left, 1), (right, -1)] {
        screen.line(Point::new(x, top), Point::new(x, bottom - 2));
        for y in [top, bottom - 2] {
            screen.line(Point::new(x.min(x + way * 5), y), Point::new(x.max(x + way * 5), y));
        }
    }
    top
}

/// Headings and what goes under them, broken anywhere: a number has no spaces.
fn draw_page(screen: &Screen, p: &Page) {
    const ACROSS: usize = 34;
    let top = screen.header(&p.title) + 4;
    let bottom = screen.footer("↑↓ ←→ read on   F4 back");
    let (regular, w) = (screen.line_height(GlyphStyle::Regular), screen.size().x);
    let mut lines: Vec<(GlyphStyle, String)> = Vec::new();
    for (head, text) in &p.parts {
        if !head.is_empty() {
            lines.push((GlyphStyle::Bold, head.clone()));
        }
        for text in text.split('\n') {
        let mut rest: Vec<char> = text.chars().collect();
        while rest.len() > ACROSS {
            let cut = rest[..=ACROSS].iter().rposition(|c| *c == ' ').filter(|c| *c > ACROSS / 2).unwrap_or(ACROSS);
            let next = rest.split_off(cut);
            lines.push((GlyphStyle::Monospace, rest.into_iter().collect()));
            rest = next.into_iter().skip_while(|c| *c == ' ').collect();
        }
        lines.push((GlyphStyle::Monospace, rest.into_iter().collect()));
        }
        lines.push((GlyphStyle::Small, String::new()));
    }
    let fits = ((bottom - top) / (regular + 2)) as usize;
    let first = p.top.min(lines.len().saturating_sub(fits));
    for (i, (style, text)) in lines.iter().skip(first).take(fits).enumerate() {
        let y = top + i as isize * (regular + 2);
        screen.text_in(Point::new(MARGIN + 4, y), Point::new(w - 2, y + regular), *style, text);
    }
}

pub fn draw(screen: &Screen, calc: &Calculator, status: &str) {
    screen.clear();
    match calc.view() {
        View::Sums => {}
        View::Graph(g) => {
            draw_graph(screen, g);
            return screen.flush();
        }
        View::Bits(b) => {
            draw_bits(screen, b);
            return screen.flush();
        }
        View::Money(m) => {
            draw_money(screen, m, calc);
            return screen.flush();
        }
        View::Guide(g) => {
            draw_guide(screen, g);
            return screen.flush();
        }
        View::Programs(d) => {
            match d {
                Desk::List(at, sure) => draw_programs(screen, calc.programs(), *at, *sure),
                Desk::Write(p) => draw_pad(screen, p),
                Desk::Run(r) => draw_run(screen, r),
            }
            return screen.flush();
        }
        View::Solid(s) => {
            draw_solid(screen, s);
            return screen.flush();
        }
        View::Data(d) => {
            draw_data(screen, d);
            return screen.flush();
        }
        View::Plane(p) => {
            draw_plane(screen, p);
            return screen.flush();
        }
        View::Sheet(s) => {
            draw_sheet(screen, s);
            return screen.flush();
        }
        View::Page(p) => {
            draw_page(screen, p);
            return screen.flush();
        }
    }
    let top = screen.header(&format!("Calculator   {}", calc.status_line()));
    let mut bottom = screen.footer(FOOTER);
    let small = screen.line_height(GlyphStyle::Small);
    let regular = screen.line_height(GlyphStyle::Regular);
    let large = screen.line_height(GlyphStyle::Large);

    if !status.is_empty() {
        bottom -= small;
        screen.text_in(Point::new(MARGIN, bottom), Point::new(screen.size().x - MARGIN, bottom + small), GlyphStyle::Small, status);
    }

    // Bottom-up: main value, then the line above it, then the tape in what's left.
    let mut y = bottom - large;
    let floor = match calc.mode() {
        Mode::Algebraic => {
            // The answer grows while the sum is typed.
            let so_far = calc.so_far();
            match calc.error() {
                Some(e) => text_right(screen, y, GlyphStyle::Bold, e),
                None => {
                    let typing = so_far.is_some();
                    let (answer, aside) = calc.answer();
                    let grid = calc.answer_grid().filter(|_| !typing);
                    let label = if typing { "so far" } else { "ans" };
                    if let Some(g) = grid {
                        let top = draw_answer_grid(screen, g, bottom - 2);
                        screen.text_in(Point::new(MARGIN, y), Point::new(MARGIN + 34, y + small), GlyphStyle::Small, label);
                        y = top - 4;
                    } else {
                        row(screen, y, GlyphStyle::Large, label, so_far.as_ref().unwrap_or(&answer));
                    }
                    let aside = if typing || !calc.input().is_empty() { calc.hint() } else { &aside };
                    if !aside.is_empty() {
                        y -= small;
                        text_right(screen, y, GlyphStyle::Small, aside);
                    }
                }
            }
            y -= regular + 2;
            let (before, after) = calc.input_at_cursor();
            text_right(screen, y, GlyphStyle::Regular, &input_line(before, after, 38));
            y - 6
        }
        Mode::Rpn => {
            row(screen, y, GlyphStyle::Large, "X", &calc.rpn_register(0));
            for (i, label) in [(1, "Y"), (2, "Z"), (3, "T")] {
                y -= regular;
                row(screen, y, GlyphStyle::Regular, label, &calc.rpn_register(i));
            }
            y -= small + 2;
            let last = calc_core::format::format_number(calc.rpn().last_x(), calc.base());
            match calc.error() {
                Some(e) => text_right(screen, y, GlyphStyle::Small, e),
                None => row(screen, y, GlyphStyle::Small, "LASTx", &last),
            }
            y - 6
        }
    };
    draw_tape(screen, calc, top, floor);

    match calc.overlay() {
        Overlay::None => {}
        Overlay::Menu(menu) => {
            let items: Vec<String> = menu.items().iter().map(|i| format!("{}  {}", i.key, i.text())).collect();
            draw_box(screen, top, menu.title(), &items, if menu.next().is_some() { "key: choose   → or F1: next page   F4: close" } else { "key: choose   F4: close" });
        }
        Overlay::Store => draw_box(screen, top, "Store X / ans", &[String::from("0-9  register M0-M9")], "F4/Bksp: cancel"),
        Overlay::Recall => {
            let items: Vec<String> = calc
                .memory()
                .iter()
                .enumerate()
                .map(|(i, v)| format!("{}  {}", i, calc_core::format::format_number(*v, calc.base())))
                .collect();
            draw_box(screen, top, "Recall M0-M9", &items, "F4/Bksp: cancel");
        }
    }
    screen.flush();
}

/// A framed panel over the main display.
fn draw_box(screen: &Screen, top: isize, title: &str, items: &[String], hint: &str) {
    let w = screen.size().x;
    let reg = screen.line_height(GlyphStyle::Regular);
    let small = screen.line_height(GlyphStyle::Small);
    let height = reg + 6 + reg * items.len() as isize + small + 8;
    let tl = Point::new(MARGIN + 4, top + 4);
    let br = Point::new(w - MARGIN - 4, (top + 4 + height).min(screen.size().y - 2));
    screen.fill(tl, br, PixelColor::Light);
    screen.frame(tl, br, 2);
    let mut y = tl.y + 4;
    screen.text_in(Point::new(tl.x + 8, y), Point::new(br.x - 8, y + reg), GlyphStyle::Bold, title);
    y += reg + 4;
    for item in items {
        if y + reg > br.y - small {
            break;
        }
        screen.text_in(Point::new(tl.x + 8, y), Point::new(br.x - 8, y + reg), GlyphStyle::Regular, item);
        y += reg;
    }
    screen.text_in(Point::new(tl.x + 8, br.y - small - 2), Point::new(br.x - 8, br.y - 2), GlyphStyle::Small, hint);
}
