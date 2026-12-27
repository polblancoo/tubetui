//! Rendering: style.

use super::*;

pub(super) fn fg() -> Color {
    palette().fg
}

pub(super) fn muted() -> Color {
    palette().muted
}

pub(super) fn highlight() -> Color {
    palette().highlight
}

pub(super) fn rule() -> Color {
    palette().rule
}

pub(super) fn blue() -> Color {
    palette().blue
}

pub(super) fn cyan() -> Color {
    palette().cyan
}

pub(super) fn magenta() -> Color {
    palette().magenta
}

pub(super) fn green() -> Color {
    palette().green
}

pub(super) fn orange() -> Color {
    palette().orange
}

pub(super) fn yellow() -> Color {
    palette().yellow
}

pub(super) fn red() -> Color {
    palette().red
}

pub(super) fn teal() -> Color {
    palette().teal
}

pub(super) fn purple() -> Color {
    palette().purple
}

pub(super) fn panel<'a>(title: impl Into<Line<'a>>, color: Color) -> Block<'a> {
    Block::bordered().border_type(border().border_type()).border_style(Style::new().fg(color)).title(title)
}

/// `from` to `to`, `t` of the way (colors that are not RGB do not blend).
pub(super) fn blend(from: Color, to: Color, t: f64) -> Color {
    match (from, to) {
        (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) => {
            let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * t).round() as u8;
            Color::Rgb(mix(r1, r2), mix(g1, g2), mix(b1, b2))
        }
        _ => from,
    }
}

/// Cell `i` of `cells` on the blue-to-magenta gradient of the progress bars.
pub(super) fn gradient(i: usize, cells: usize) -> Color {
    blend(blue(), magenta(), i as f64 / cells.saturating_sub(1).max(1) as f64)
}

/// A bar of `cells`, `done` of them filled with the gradient and the rest a quiet track.
pub(super) fn bar(done: usize, cells: usize) -> Vec<Span<'static>> {
    let done = done.min(cells);
    let mut spans: Vec<Span<'static>> = (0..done).map(|i| Span::styled("━", gradient(i, cells))).collect();
    spans.push(Span::styled("─".repeat(cells - done), rule()));
    spans
}

/// How far I got: `  ━━━━─────` (or `  ⏯ 12:34` when the length is unknown).
pub(super) fn resume_bar(at: u32, duration: Option<u32>) -> Vec<Span<'static>> {
    const CELLS: usize = 10;
    match duration.filter(|d| *d > 0) {
        Some(d) => {
            let done = ((u64::from(at) * CELLS as u64 / u64::from(d)) as usize).clamp(1, CELLS);
            let mut spans = vec![Span::raw("  ")];
            spans.extend(bar(done, CELLS));
            spans
        }
        None => vec![Span::styled(format!("  ⏯ {}", clock(at)), yellow())],
    }
}

/// Light files green, then yellow, orange and red for the heavy ones.
pub(super) fn size_color(bytes: u64) -> Color {
    const MB: u64 = 1 << 20;
    match bytes {
        0 => muted(),
        b if b < 500 * MB => green(),
        b if b < 2048 * MB => yellow(),
        b if b < 4096 * MB => orange(),
        _ => red(),
    }
}
