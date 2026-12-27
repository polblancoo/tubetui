//! Rendering: rows.

use super::*;

/// "Te gusta" / "No te gusta" when I voted on the video.
pub(super) fn rating_line(state: &State, icons: &Icons, id: &str) -> Option<Line<'static>> {
    let lang = state.lang();
    match state.ratings.get(id)? {
        Rating::Like => Some(Line::from(format!("{} {}", icons.liked, lang.pick("Te gusta", "Liked"))).fg(green())),
        Rating::Dislike => {
            Some(Line::from(format!("{} {}", icons.disliked, lang.pick("No te gusta", "Disliked"))).fg(red()))
        }
        Rating::None => None,
    }
}

pub(super) fn video_row<'a>(state: &State, icons: &Icons, view: &View, v: &'a Video) -> ListItem<'a> {
    video_row_dated(state, icons, view, v, false)
}

/// How old a video is: with its day when the day is known, else only the
/// age, marked as an estimate (`~3mo`).
pub(super) fn when_label(ts: i64, exact: bool, now: i64, lang: Lang) -> String {
    let (date, age) = date_labels(ts, now, lang);
    if exact { format!("{age} ({date})") } else { format!("~{age}") }
}

/// `watched_date`: the date column says when I watched it (Historial).
pub(super) fn video_row_dated<'a>(state: &State, icons: &Icons, view: &View, v: &'a Video, watched_date: bool) -> ListItem<'a> {
    let lang = state.lang();
    let watched_at = watched_date.then(|| state.watched_at(&v.id)).flatten();
    let live = if watched_at.is_some() { Live::No } else { v.live };
    let mut spans = match (live, watched_at.or(v.published)) {
        (Live::Now, _) => {
            // Just the mark (a red dot): shorter, and it says the same.
            vec![Span::styled(pad_cells(icons.live, DATE_WIDTH), red())]
        }
        (Live::Upcoming, _) => {
            let upcoming = format!("{} {}", icons.upcoming, lang.pick("próximo", "upcoming"));
            vec![Span::styled(pad_cells(&upcoming, DATE_WIDTH), yellow())]
        }
        (Live::No, Some(ts)) => {
            let (date, age) = date_labels(ts, view.now, lang);
            if v.exact || watched_at.is_some() {
                vec![Span::styled(date, green()), Span::styled(format!(" {age:<5}"), muted())]
            } else {
                // "3 months ago" says nothing about the day: show only the age.
                let age = format!("~{age}");
                vec![Span::styled(format!("{age:>width$}", width = DATE_WIDTH - 6), muted()), Span::raw(" ".repeat(6))]
            }
        }
        (Live::No, None) => vec![Span::raw(" ".repeat(DATE_WIDTH))],
    };
    spans.push(Span::styled(format!(" {} ", pad(&v.channel, CHANNEL_WIDTH)), magenta()));
    if state.fresh_shown.contains(&v.id) {
        spans.push(Span::styled(format!("{} ", lang.pick("NUEVO", "NEW")), Style::new().fg(green()).bold()));
    }
    if state.is_favorite(v) {
        spans.push(Span::raw(format!("{} ", icons.favorite)));
    }
    if state.later.iter().any(|l| l.id == v.id) {
        spans.push(Span::raw(format!("{} ", icons.later)));
    }
    if state.watched.contains(&v.id) {
        // Already seen: marked and dimmed.
        spans.push(Span::styled(format!("{} ", icons.watched), muted()));
        spans.push(Span::styled(v.title.as_str(), muted()));
    } else {
        spans.push(Span::styled(v.title.as_str(), fg()));
    }
    spans.push(Span::styled(format!("  {}", v.duration_label()), muted()));
    if let Some(views) = v.views {
        // A members-only video shows 0: worth seeing in the list.
        spans.push(Span::styled(format!(" · {}", compact(views)), muted()));
    }
    if let Some(at) = state.resume_at(&v.id) {
        spans.extend(resume_bar(at, v.duration));
    }
    ListItem::new(Line::from(spans))
}

/// Name, subscribers and @handle in columns; the description too unless
/// the side panel shows it. `among_videos`: the name lines up with the
/// channel column of the videos listed with it.
pub(super) fn channel_row<'a>(state: &State, icons: &Icons, c: &'a Channel, panel: bool, among_videos: bool) -> ListItem<'a> {
    let mark = if state.subs.contains(&c.id) { icons.subscribed } else { " " };
    let column = |text: &str, width: usize| pad_cells(&truncate(text, width - 2), width);
    let mut spans = if among_videos {
        vec![
            Span::styled(pad_cells(&format!(" {mark} "), DATE_WIDTH), green()),
            Span::styled(format!(" {} ", pad_cells(&truncate(&c.name, CHANNEL_WIDTH), CHANNEL_WIDTH)), magenta()),
            Span::styled(column(c.followers.as_deref().unwrap_or(""), FOLLOWERS_WIDTH), muted()),
        ]
    } else {
        vec![
            Span::styled(format!(" {mark} "), green()),
            Span::styled(column(&c.name, CHANNEL_NAME_WIDTH), magenta()),
            Span::styled(column(c.followers.as_deref().unwrap_or(""), FOLLOWERS_WIDTH), muted()),
        ]
    };
    if let Some(n) = state.channel_views.get(&c.id).filter(|_| state.config.ui.favorites_first) {
        let star = if state.favorites.contains(&c.id) { icons.favorite } else { " " };
        let word = if *n == 1 { state.lang().pick("visto", "watched") } else { state.lang().pick("vistos", "watched") };
        let seen = format!("{star} {n} {word}");
        spans.push(Span::styled(pad_cells(&seen, 14), yellow()));
    }
    if let Some(handle) = &c.handle {
        spans.push(Span::styled(handle.as_str(), cyan()));
    }
    if let Some(description) = c.description.as_ref().filter(|_| !panel) {
        spans.push(Span::styled(
            format!("  {}", description.replace('\n', " ")),
            Style::new().fg(fg()).add_modifier(Modifier::DIM),
        ));
    }
    ListItem::new(Line::from(spans))
}

/// `among_videos`: the title lines up with the video titles listed with it.
pub(super) fn playlist_row<'a>(icons: &Icons, playlist: &'a Playlist, lang: Lang, among_videos: bool) -> ListItem<'a> {
    let icon = format!(" {} ", icons.section(Section::MisListas));
    let mut spans = if among_videos {
        vec![Span::raw(pad_cells(&icon, DATE_WIDTH + CHANNEL_WIDTH + 2))]
    } else {
        vec![Span::raw(icon)]
    };
    spans.push(Span::styled(pad_cells(&truncate(playlist.name(lang), 48), 50), fg()));
    if let Some(count) = &playlist.count {
        spans.push(Span::styled(count.as_str(), muted()));
    }
    ListItem::new(Line::from(spans))
}

/// `⬇  45.3% ━━━━━─────  2.1MiB/s  00:12   title · channel`.
/// How long `video` is, from the list or, when it did not say, from yt-dlp.
pub(super) fn length_label(state: &State, video: &Video) -> String {
    video.duration.or_else(|| state.sizes.get(&video.id).and_then(|s| s.duration)).map(clock).unwrap_or_default()
}

/// `"💾 Descarga ≈ 30 MB (720p)"`, or that it is being worked out.
pub(super) fn size_line(state: &State, video: &Video) -> Option<Line<'static>> {
    let lang = state.lang();
    let text = match state.sizes.get(&video.id) {
        Some(size) if size.bytes.is_some() => format!("💾 {} {}", lang.pick("Descarga", "Download"), size.label()),
        Some(_) => return None,
        None if video.live == Live::No => format!("💾 {}", lang.pick("Calculando el peso…", "Working out the size…")),
        None => return None,
    };
    Some(Line::from(text).fg(muted()))
}

pub(super) fn download_row(state: &State, download: &Download, lang: Lang) -> ListItem<'static> {
    const BAR: usize = 12;
    let mut spans = match &download.state {
        DownloadState::Running { permille, speed, eta } => {
            let done = usize::from(*permille) * BAR / 1000;
            vec![Span::styled(format!(" ⬇ {:>5.1}% ", f64::from(*permille) / 10.0), Style::new().fg(yellow()).bold())]
                .into_iter()
                .chain(bar(done, BAR))
                .chain([Span::styled(format!(" {speed:>10} {eta:>8}  "), muted())])
                .collect()
        }
        DownloadState::Done(_) => {
            vec![Span::styled(pad_cells(&format!(" ✓ {}", lang.pick("lista", "done")), 41), green())]
        }
        DownloadState::Failed(_) => {
            vec![Span::styled(pad_cells(&format!(" ✗ {}", lang.pick("falló", "failed")), 41), red())]
        }
        DownloadState::Cancelled => {
            vec![Span::styled(pad_cells(&format!(" ⏹ {}", lang.pick("cancelada", "cancelled")), 41), muted())]
        }
    };
    spans.push(Span::styled(download.video.title.clone(), fg()));
    spans.push(Span::styled(format!(" · {}", download.video.channel), magenta()));
    let size = match &download.state {
        DownloadState::Done(path) => std::fs::metadata(path).ok().map(|m| crate::domain::bytes_label(m.len())),
        _ => state.sizes.get(&download.video.id).map(Size::label).filter(|l| !l.is_empty()),
    };
    if let Some(size) = size {
        spans.push(Span::styled(format!("  {size}"), yellow()));
    }
    match &download.state {
        DownloadState::Done(path) => spans.push(Span::styled(format!("  {}", path.display()), muted())),
        DownloadState::Failed(error) => spans.push(Span::styled(format!("  {error}"), red())),
        _ => {}
    }
    ListItem::new(Line::from(spans))
}

pub(super) fn profile_row<'a>(state: &State, icons: &Icons, spec: &'a str) -> ListItem<'a> {
    let current = if spec == state.config.session.browser && state.config.session.cookies_file.is_empty() {
        "● "
    } else {
        "  "
    };
    let label = if spec.is_empty() {
        state.lang().pick("Sin sesión", "Not logged in").to_owned()
    } else {
        session::label(spec)
    };
    let mut spans = vec![
        Span::styled(format!(" {current}"), green()),
        Span::raw(format!("{} ", icons.user)),
        Span::styled(label, fg()),
    ];
    if let Some(&used) = state.browsers_used.get(spec) {
        let (date, age) = date_labels(used, state.clock, state.lang());
        let last = state.lang().pick("último uso", "last used");
        spans.push(Span::styled(format!("  · {last} {date} ({age})"), muted()));
    }
    ListItem::new(Line::from(spans))
}

/// A thing in the trash: how much room it takes, when it went in, its name and where it came from.
pub(super) fn trash_row(entry: &crate::trashbin::Entry, now: i64, lang: Lang, marked: bool) -> ListItem<'_> {
    let (_, age) = date_labels(entry.deleted, now, lang);
    let size = if entry.size > 0 { bytes_label(entry.size) } else { "—".into() };
    ListItem::new(Line::from(vec![
        Span::styled(if marked { "✗" } else { " " }, Style::new().fg(red()).bold()),
        Span::styled(format!("{size:>9}  "), size_color(entry.size)),
        Span::styled(format!("{age:<6} "), muted()),
        Span::styled(entry.name.as_str(), fg()),
        Span::styled(format!("  ← {}", entry.folder), muted()),
    ]))
}

pub(super) fn file_row<'a>(
    icons: &Icons,
    file: &'a LocalFile,
    kind: MediaKind,
    marked: bool,
    folder_width: usize,
    name_width: usize,
) -> ListItem<'a> {
    let icon = match kind {
        MediaKind::Video => icons.section(Section::MisVideos),
        MediaKind::Music => icons.section(Section::MiMusica),
    };
    ListItem::new(Line::from(vec![
        Span::styled(if marked { "✗" } else { " " }, Style::new().fg(red()).bold()),
        Span::raw(format!("{icon} ")),
        Span::styled(format!("{} ", pad(&file.folder, folder_width)), muted()),
        Span::styled(
            format!("{:>8}  ", if file.size > 0 { bytes_label(file.size) } else { String::new() }),
            size_color(file.size),
        ),
        Span::styled(readable_name(&file.name, name_width), fg()),
    ]))
}

/// A release name (`Show.1x01.Title.WEB-DL`) with spaces instead of dots, cut
/// in the middle with `…` to fit `width` cells, so the end still shows.
pub(super) fn readable_name(name: &str, width: usize) -> String {
    let name =
        if !name.contains(' ') && name.matches('.').count() >= 3 { name.replace('.', " ") } else { name.to_owned() };
    let chars: Vec<char> = name.chars().collect();
    if width < 8 || chars.len() <= width {
        return name;
    }
    let keep = width - 1;
    let head = keep * 3 / 5;
    let tail = keep - head;
    let (start, end): (String, String) = (chars[..head].iter().collect(), chars[chars.len() - tail..].iter().collect());
    format!("{}…{}", start.trim_end(), end.trim_start())
}

/// A page of the settings: its name and what is inside.
pub(super) fn group_row(state: &State, icons: &Icons, group: SettingsGroup) -> ListItem<'static> {
    let lang = state.lang();
    let icon = icons.setting(match group {
        SettingsGroup::Account => Setting::Browser,
        SettingsGroup::Playback => Setting::VideoMode,
        SettingsGroup::Lists => Setting::HideWatched,
        SettingsGroup::Look => Setting::Theme,
        SettingsGroup::Files => Setting::DownloadDir,
        SettingsGroup::App => Setting::CheckUpdates,
    });
    let inside: Vec<&str> = group.settings().iter().take(3).map(|s| s.label(lang)).collect();
    ListItem::new(Line::from(vec![
        Span::raw(format!(" {icon} ")),
        Span::styled(pad_cells(group.label(lang), 28), Style::new().fg(fg()).bold()),
        Span::styled(format!("{} …", inside.join(" · ")), muted()),
    ]))
}

pub(super) fn setting_row(state: &State, icon: &str, setting: Setting) -> ListItem<'static> {
    let value = state.setting_value(setting);
    let label = setting.label(state.lang());
    let width = (Span::raw(label).width() + 1).max(44);
    let mut spans = vec![Span::raw(format!(" {icon} ")), Span::styled(pad_cells(label, width), fg())];
    if !value.is_empty() {
        spans.push(Span::styled(value, Style::new().fg(yellow()).bold()));
    }
    ListItem::new(Line::from(spans))
}
