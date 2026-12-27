//! Rendering: watch.

use super::*;

/// Cells of a video tab whose video plays in its own window.
pub(super) struct WatchLayout {
    pub(super) thumbnail: Rect,
    pub(super) details: Rect,
    pub(super) related: Rect,
    /// Beside "Up next", when there is room.
    pub(super) comments: Option<Rect>,
}

/// Columns of the thumbnail on a video tab.
pub(super) const WATCH_THUMBNAIL_WIDTH: u16 = 36;

/// Narrower than this, a video tab shows no comments.
pub(super) const COMMENTS_MIN_WIDTH: u16 = 100;

pub(super) fn watch_layout(inner: Rect) -> WatchLayout {
    let width = WATCH_THUMBNAIL_WIDTH.min(inner.width / 3);
    let rows = (u32::from(width) * 9 / 32) as u16;
    let [card, _, below] =
        Layout::vertical([Constraint::Length(rows.max(7)), Constraint::Length(1), Constraint::Fill(1)]).areas(inner);
    let [thumbnail, _, details] =
        Layout::horizontal([Constraint::Length(width), Constraint::Length(2), Constraint::Fill(1)]).areas(card);
    let (related, comments) = if below.width >= COMMENTS_MIN_WIDTH {
        // "Up next" a little wider: its rows carry date, channel, title and length.
        let [related, comments] = Layout::horizontal([Constraint::Fill(11), Constraint::Fill(9)]).areas(below);
        (related, Some(comments))
    } else {
        (below, None)
    };
    WatchLayout { thumbnail: Rect { height: rows.min(card.height), ..thumbnail }, details, related, comments }
}

/// A solid label on the part of the screen the keys act on.
pub(super) fn focus_label(text: &str) -> Span<'static> {
    let style = Style::new().fg(palette().background.unwrap_or(Color::Black)).bg(magenta()).bold();
    Span::styled(text.to_owned(), style)
}

/// The video plays in its own window: the tab shows its details and what to watch next.
pub(super) fn draw_watch(frame: &mut Frame, state: &State, icons: &Icons, view: &View, tab: &Tab, inner: Rect) {
    let lang = state.lang();
    let Some(video) = &tab.playback.video else { return };
    let layout = watch_layout(inner);
    let details = if view.thumbnails {
        draw_placeholder(frame, view, layout.thumbnail, lang, lang.pick("sin imagen", "no picture"));
        layout.details
    } else {
        Rect { x: inner.x, width: inner.width, ..layout.details }
    };
    let watch = tab.watch.as_ref();
    let mut channel = vec![Span::styled(video.channel.as_str(), magenta())];
    if let Some(subscribers) = watch.and_then(|w| w.subscribers.as_deref()) {
        channel.push(Span::styled(format!(" · {subscribers} {}", lang.pick("suscriptores", "subscribers")), muted()));
    }
    if video.channel_id.as_ref().is_some_and(|c| state.subs.contains(c)) {
        channel.push(Span::styled(format!("  {} {}", icons.subscribed, lang.pick("Suscripto", "Subscribed")), green()));
    }
    let mut numbers = Vec::new();
    if let Some(views) = watch.and_then(|w| w.views).or(video.views) {
        numbers.push(format!("{} {}", compact(views), lang.pick("vistas", "views")));
    }
    if let Some(likes) = watch.and_then(|w| w.likes) {
        numbers.push(format!("👍 {}", compact(likes)));
    }
    let mut when = vec![length_label(state, video)];
    let published = match watch.and_then(|w| w.published.map(|ts| (ts, w.date_exact))) {
        Some(known) => Some(known),
        None => video.published.map(|ts| (ts, video.exact)),
    };
    if let Some((ts, exact)) = published {
        when.push(when_label(ts, exact, view.now, lang));
    }
    let mut lines = vec![Line::from(video.title.as_str()).fg(fg()).bold(), Line::from(""), Line::from(channel)];
    if state.related_shown().is_some_and(|t| !t.on_related) {
        let keys = lang.pick("  Tab: ir a los recomendados", "  Tab: go to Up next");
        let label = lang.pick(" ▶ Estás en el video ", " ▶ You are on the video ");
        lines[1] = Line::from(vec![focus_label(label), Span::styled(keys, muted())]);
    }
    for row in [numbers, when] {
        let row: Vec<String> = row.into_iter().filter(|p| !p.is_empty()).collect();
        if !row.is_empty() {
            lines.push(Line::from(row.join(" · ")).fg(muted()));
        }
    }
    if state.later.iter().any(|l| l.id == video.id) {
        lines.push(Line::from(format!("{} {}", icons.later, lang.pick("En Ver después", "In Watch later"))).fg(cyan()));
    }
    lines.extend(rating_line(state, icons, &video.id));
    lines.extend(size_line(state, video));
    if tab.playback.audio_only {
        let note = lang.pick("🎧 Solo audio · a vuelve al video", "🎧 Sound only · a brings the video back");
        lines.push(Line::from(note).fg(teal()));
    }
    if tab.playback_failed {
        let note = if state.key_context().related {
            lang.pick("Falló la reproducción · Espacio para reintentar", "Playback failed · Space to retry")
        } else {
            lang.pick("Falló la reproducción · Enter para reintentar", "Playback failed · Enter to retry")
        };
        lines.push(Line::from(note).fg(yellow()));
    } else if tab.ended {
        let note = lang.pick("⏹ Video cerrado · Enter lo vuelve a ver", "⏹ Video closed · Enter plays it again");
        lines.push(Line::from(note).fg(yellow()));
    }
    if let Some(elapsed) = view.opening {
        lines.push(Line::from(loading_text(lang.pick("el video", "the video"), elapsed, lang)).fg(yellow()));
    }
    frame.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: true }), details);

    let below = layout.comments.map_or(layout.related, |c| layout.related.union(c));
    match (state.config.ui.hide_related, state.config.ui.comments_hidden()) {
        (true, true) => return draw_description(frame, tab, lang, below),
        (true, false) => return draw_comments(frame, tab, lang, below),
        _ => {}
    }
    let related = tab.related_videos();
    let focused = tab.on_related && !related.is_empty();
    let next = lang.pick("A continuación", "Up next");
    let title = match watch {
        None => Line::from(format!(" {} ", lang.pick("Buscando videos relacionados…", "Looking for related videos…"))),
        Some(_) if related.is_empty() => {
            Line::from(format!(" {} ", lang.pick("Sin videos relacionados", "No related videos")))
        }
        Some(_) if focused => Line::from(vec![
            focus_label(&format!(" ▶ {next} · {} ", related.len())),
            Span::styled(lang.pick(" Tab: volver al video ", " Tab: back to the video "), muted()),
        ]),
        Some(_) => Line::from(format!(" {next} · {} · Tab ", related.len())),
    };
    let highlight = if focused { Style::new().bg(highlight()).add_modifier(Modifier::BOLD) } else { Style::new() };
    let list = List::new(related.iter().map(|v| video_row(state, icons, view, v)))
        .block(panel(title, if focused { magenta() } else { muted() }))
        .highlight_symbol(if focused { "▌" } else { " " })
        .highlight_style(highlight);
    let selected = (!related.is_empty()).then_some(tab.related);
    let comments = layout.comments.filter(|_| !state.config.ui.comments_hidden());
    let area = if comments.is_some() { layout.related } else { below };
    frame.render_stateful_widget(list, area, &mut ListState::default().with_selected(selected));
    if let Some(area) = comments {
        draw_comments(frame, tab, lang, area);
    }
}

/// What the author wrote, from the line scrolled to (PgUp / PgDn).
pub(super) fn draw_description(frame: &mut Frame, tab: &Tab, lang: Lang, area: Rect) {
    let description = tab.watch.as_ref().and_then(|w| w.description.as_deref());
    let title = match (&tab.watch, description) {
        (None, _) => lang.pick(" Buscando la descripción… ", " Looking for the description… "),
        (_, None) => lang.pick(" Sin descripción ", " No description "),
        _ => lang.pick(" Descripción · PgUp PgDn ", " Description · PgUp PgDn "),
    };
    let lines: Vec<Line> = (description.into_iter().flat_map(str::lines))
        .skip(tab.comments_from)
        .map(|l| Line::from(l.to_owned()).fg(fg()))
        .collect();
    let text = Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }).block(panel(title, muted()));
    frame.render_widget(text, area);
}

/// The video's top comments, from the one scrolled to (PgUp / PgDn).
pub(super) fn draw_comments(frame: &mut Frame, tab: &Tab, lang: Lang, area: Rect) {
    let title = match &tab.comments {
        None if tab.watch.is_none() || tab.watch.as_ref().is_some_and(|w| w.comments_token.is_some()) => {
            format!(" {} ", lang.pick("Buscando comentarios…", "Looking for comments…"))
        }
        None => format!(" {} ", lang.pick("Comentarios desactivados", "Comments are off")),
        Some(c) if c.is_empty() => format!(" {} ", lang.pick("Sin comentarios", "No comments")),
        Some(c) => format!(
            " {} {}/{} · PgUp PgDn ",
            lang.pick("Comentarios", "Comments"),
            (tab.comments_from + 1).min(c.len()),
            c.len()
        ),
    };
    let mut lines = Vec::new();
    for comment in tab.comments.iter().flatten().skip(tab.comments_from) {
        let mut head = vec![Span::styled(comment.author.clone(), Style::new().fg(magenta()).bold())];
        if let Some(likes) = &comment.likes {
            head.push(Span::styled(format!("  👍 {likes}"), muted()));
        }
        if let Some(published) = &comment.published {
            head.push(Span::styled(format!("  {published}"), muted()));
        }
        lines.push(Line::from(head));
        lines.extend(comment.text.lines().map(|l| Line::from(l.to_owned()).fg(fg())));
        lines.push(Line::from(""));
    }
    let comments = Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: true }).block(panel(title, muted()));
    frame.render_widget(comments, area);
}

/// The dubbing language the player is asked for, in dubbed mode.
pub(super) fn dubbed_wanted(state: &State) -> Option<&str> {
    let player = &state.config.player;
    (player.language == Language::Dubbed).then_some(player.sub_lang.as_str())
}

/// `" 🔊 85 %  720p  H.264  ES "`: what the video keys change, as it is now.
/// In dubbed mode, says when YouTube has no dub in `wanted` and the original plays.
pub(super) fn playing_label(info: &Info, icons: &Icons, wanted: Option<&str>, voice: Option<&str>, lang: Lang) -> String {
    let mut parts = Vec::new();
    if let Some(title) = info.chapter_title() {
        parts.push(format!("§ {}", truncate(title, 32)));
    }
    if let Some(volume) = info.volume {
        let icon = if info.muted { icons.muted } else { icons.volume };
        parts.push(format!("{icon} {volume:.0} %"));
    }
    if let Some(height) = info.height {
        parts.push(format!("{height}p"));
    }
    if let Some(codec) = &info.codec {
        parts.push(match codec.as_str() {
            "h264" => "H.264".into(),
            "hevc" => "H.265".into(),
            other => other.to_uppercase(),
        });
    }
    if let Some(audio) = &info.audio_lang {
        parts.push(match wanted.filter(|w| !crate::config::same_language(audio, w)) {
            Some(w) => format!("{} · {} {w}", audio.to_uppercase(), lang.pick("sin doblaje en", "no dub in")),
            None => audio.to_uppercase(),
        });
    }
    if let Some(voice) = voice {
        parts.push(format!("🗣 {}", voice.to_uppercase()));
    }
    if parts.is_empty() { String::new() } else { format!(" {} ", parts.join("  ")) }
}

/// Where the progress bar sits in the bottom border of the video tab:
/// the cells of the bar itself and the seconds it spans.
pub fn progress_bar(info: &Info, content: Rect) -> Option<(Rect, f64)> {
    info.position?;
    let duration = info.duration.filter(|d| *d > 0.0)?;
    let clock_width = clock(duration as u32).len() as u16;
    // ` ▶ 1:23 ` before the bar and ` 4:56 ` after it, inside the corners.
    let before = 2 + 2 + clock_width + 1;
    let after = 1 + clock_width + 1;
    let width = content.width.checked_sub(2 + before + after).filter(|w| *w >= 10)?;
    Some((Rect::new(content.x + 1 + before, content.bottom().saturating_sub(1), width, 1), duration))
}

/// ` ▶ 1:23 ━━━━━━━━━━━━──┃───── 4:56 `, the width of the tab's bottom border:
/// played in the gradient, downloaded in grey, the rest dim; the parts SponsorBlock
/// skips in green and where chapters start as `┃`.
pub(super) fn progress_line(info: &Info, segments: &[Segment], width: u16) -> Option<Line<'static>> {
    let (bar, duration) = progress_bar(info, Rect::new(0, 0, width, 1))?;
    let position = info.position.unwrap_or_default().clamp(0.0, duration);
    let cells = |seconds: f64| ((seconds.clamp(0.0, duration) / duration) * f64::from(bar.width)).round() as usize;
    let done = cells(position);
    let loaded = cells(info.buffered.unwrap_or_default()).max(done);
    let width = usize::from(bar.width);
    // The seconds each cell spans.
    let span = |i: usize| (i as f64 * duration / width as f64, (i + 1) as f64 * duration / width as f64);
    let mut track: Vec<Span<'static>> = Vec::new();
    for i in 0..width {
        let (from, to) = span(i);
        let mut symbol = if i < loaded { "━" } else { "─" };
        let mut color = if i < done {
            gradient(i, usize::from(bar.width))
        } else if i < loaded {
            muted()
        } else {
            rule()
        };
        if segments.iter().any(|s| s.start_secs() < to && s.end_secs() > from) {
            (symbol, color) = ("━", green());
        }
        if info.chapters.iter().any(|(start, _)| *start > 0.0 && *start >= from && *start < to) {
            symbol = "┃";
        }
        match track.last_mut() {
            Some(last) if last.style.fg == Some(color) && last.content.starts_with(symbol) => {
                last.content.to_mut().push_str(symbol);
            }
            _ => track.push(Span::styled(symbol.to_owned(), Style::new().fg(color))),
        }
    }
    let clock_width = clock(duration as u32).len();
    // One cell each: the emoji pause sign takes two in most terminals.
    let icon = if info.paused { "‖" } else { "▶" };
    let mut spans =
        vec![Span::styled(format!(" {icon} {:>clock_width$} ", clock(position as u32)), Style::new().fg(fg()))];
    spans.extend(track);
    spans.push(Span::styled(format!(" {} ", clock(duration as u32)), Style::new().fg(fg())));
    Some(Line::from(spans))
}
