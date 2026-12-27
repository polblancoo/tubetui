//! Rendering: music.

use super::*;

/// Rows of the music player: its border, the title, three of bars, the progress and the buttons.
pub(super) const PLAYER_HEIGHT: u16 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicButton {
    Prev,
    Pause,
    Next,
    Stop,
    VolumeDown,
    VolumeUp,
}

/// The buttons of the player's last line: where each is and what it does.
pub(super) fn music_buttons(line: Rect, paused: bool) -> Vec<(Rect, MusicButton, &'static str)> {
    let all = [
        (MusicButton::Prev, "◀◀"),
        (MusicButton::Pause, if paused { "▶ " } else { "▮▮" }),
        (MusicButton::Next, "▶▶"),
        (MusicButton::Stop, "■ "),
        (MusicButton::VolumeDown, "− "),
        (MusicButton::VolumeUp, "+ "),
    ];
    all.iter()
        .enumerate()
        .map(|(i, (button, glyph))| {
            let gap = if i >= 4 { 3 } else { 0 };
            (Rect { x: line.x + 1 + i as u16 * 5 + gap, width: 4, height: 1, ..line }, *button, *glyph)
        })
        .filter(|(rect, ..)| rect.right() <= line.right())
        .collect()
}

/// The music player under the list: the song, the bars of its spectrum, how far it is and the buttons.
pub(super) fn draw_player(frame: &mut Frame, state: &State, area: Rect) {
    let lang = state.lang();
    let info = state.music_info.clone().unwrap_or_default();
    let block = panel(lang.pick(" Reproductor ", " Player "), blue());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height < 6 || inner.width < 24 {
        return;
    }
    let row = |n: u16| Rect { y: inner.y + n, height: 1, ..inner };
    let song = if state.now.is_empty() { lang.pick("…", "…").to_owned() } else { state.now.clone() };
    let line = Line::from(vec![
        Span::styled(if info.paused { "⏸ " } else { "♪ " }, Style::new().fg(magenta()).bold()),
        Span::styled(truncate(&song, usize::from(inner.width).saturating_sub(3)), Style::new().fg(fg()).bold()),
    ]);
    frame.render_widget(Paragraph::new(line), row(0));
    // The bars: three rows of eighths, green at the bottom to red at the top.
    let bars = Rect { y: inner.y + 1, height: 3, ..inner };
    let columns = usize::from(bars.width) / 2;
    if state.vis.is_empty() || columns == 0 {
        let note = lang.pick("analizando el audio (hace falta ffmpeg)…", "analysing the audio (needs ffmpeg)…");
        let middle = Rect { y: bars.y + 1, height: 1, ..bars };
        frame.render_widget(Paragraph::new(note).fg(muted()).alignment(Alignment::Center), middle);
    } else {
        const EIGHTHS: [&str; 9] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
        let colors = [red(), yellow(), green()];
        for column in 0..columns {
            let value = state.vis[column * state.vis.len() / columns].clamp(0.0, 1.0);
            let level = (value * 24.0).round() as usize;
            for (line, color) in colors.iter().enumerate() {
                let from_bottom = 2 - line;
                let fill = level.saturating_sub(from_bottom * 8).min(8);
                let x = bars.x + (column * 2) as u16;
                frame.buffer_mut().set_string(x, bars.y + line as u16, EIGHTHS[fill], Style::new().fg(*color));
            }
        }
    }
    // Progress: where it is, the bar, how long it is, and the volume.
    let (position, duration) = (info.position.unwrap_or(0.0), info.duration.unwrap_or(0.0));
    let progress = row(4);
    let volume = format!(" vol {:>3}%", info.volume.unwrap_or(100.0).round() as i64);
    let mut spans = vec![Span::styled(format!(" {} ", clock(position as u32)), muted())];
    if let Some((bar, _)) = music_progress(progress, &info) {
        let filled = ((position / duration.max(1.0)) * f64::from(bar.width)).round() as usize;
        let filled = filled.min(usize::from(bar.width));
        spans.push(Span::styled("━".repeat(filled), Style::new().fg(blue())));
        spans.push(Span::styled("─".repeat(usize::from(bar.width) - filled), Style::new().fg(muted())));
        spans.push(Span::styled(format!(" {} ", clock(duration as u32)), muted()));
    }
    spans.push(Span::styled(volume, Style::new().fg(if info.muted { red() } else { cyan() })));
    frame.render_widget(Paragraph::new(Line::from(spans)), progress);
    // The buttons.
    for (rect, button, glyph) in music_buttons(row(5), info.paused) {
        let style = match button {
            MusicButton::Pause => Style::new().fg(fg()).bg(highlight()).bold(),
            _ => Style::new().fg(blue()).bg(highlight()),
        };
        frame.render_widget(Paragraph::new(format!(" {glyph} ")).style(style), rect);
    }
    let keys = lang.pick(
        "  ; pausa · , anterior · . siguiente · S parar · + − volumen",
        "  ; pause · , previous · . next · S stop · + − volume",
    );
    let used = music_buttons(row(5), info.paused).last().map_or(0, |(r, ..)| r.right() - inner.x);
    if inner.width > used + 8 {
        frame.render_widget(
            Paragraph::new(truncate(keys, usize::from(inner.width - used))).fg(muted()),
            Rect { x: inner.x + used, width: inner.width - used, ..row(5) },
        );
    }
}

/// The progress line's bar: where it is, and the seconds the song lasts.
pub(super) fn music_progress(line: Rect, info: &Info) -> Option<(Rect, f64)> {
    info.position?;
    let duration = info.duration.filter(|d| *d > 0.0)?;
    let clock_width = clock(duration as u32).len() as u16;
    let before = 1 + clock_width + 1;
    let after = 1 + clock_width + 1 + 9;
    let width = line.width.checked_sub(before + after).filter(|w| *w >= 4)?;
    Some((Rect { x: line.x + before, width, height: 1, ..line }, duration))
}
