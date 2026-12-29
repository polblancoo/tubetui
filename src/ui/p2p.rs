//! Rendering: p2p.

use super::*;

/// The text of each little search tab: its number, what was asked and where it looks.
pub(super) fn search_tab_labels(state: &State) -> Vec<String> {
    state
        .amule_tabs
        .iter()
        .enumerate()
        .map(|(i, tab)| {
            let (query, kind) = if i == state.amule_tab_at { (&state.amule_query, state.amule_kind) } else { (&tab.query, tab.kind) };
            let query = if query.is_empty() { state.lang().pick("nueva", "new").to_owned() } else { truncate(query, 18) };
            format!(" {} {query} · {} ", i + 1, amule_kind_label(kind, state.lang()))
        })
        .collect()
}

/// The row of little search tabs on top of the results, when there is room for it.
pub(super) fn search_strip(rest: Rect) -> Option<Rect> {
    (rest.height > 4).then(|| Rect::new(rest.x, rest.y, rest.width, 1))
}

pub(super) fn amule_kind_label(kind: crate::amule::SearchKind, lang: Lang) -> &'static str {
    use crate::amule::SearchKind as K;
    match kind {
        K::Local => lang.pick("mi servidor", "my server"),
        K::Global => lang.pick("todos los servidores", "all servers"),
        K::Kad => "Kad",
    }
}

/// 54874 → "54.9k", 24787884 → "24.8M".
pub(super) fn short(n: u64) -> String {
    match n {
        0..=9_999 => n.to_string(),
        10_000..=999_999 => format!("{:.1}k", n as f64 / 1e3),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

/// An eD2k server: a mark if the daemon is on it, its people, files, answer time and address, then its name.
pub(super) fn amule_server_row(server: &crate::amule::Server, on: bool, lang: Lang) -> ListItem<'static> {
    let (mark, style) = if on { ("●", green()) } else { ("○", muted()) };
    ListItem::new(Line::from(vec![
        Span::styled(format!(" {mark} "), Style::new().fg(style).bold()),
        Span::styled(format!("{:>6} {} ", short(server.users), lang.pick("usuarios", "users")), fg()),
        Span::styled(format!("{:>6} {} ", short(server.files), lang.pick("archivos", "files")), muted()),
        Span::styled(format!("{:>5}ms ", server.ping), if server.ping == 0 { muted() } else if server.ping < 300 { green() } else { yellow() }),
        Span::styled(format!("{:<22}", server.address()), muted()),
        Span::styled(server.name.clone(), if on { green() } else { fg() }),
    ]))
}

/// A file a search found: how many have it, its size and name.
/// A finished file: what kind it is, how big, and its name.
pub(super) fn amule_done_row(file: &crate::media::LocalFile, marked: bool, lang: Lang) -> ListItem<'static> {
    ListItem::new(Line::from(vec![
        if marked { Span::styled(" ✗ ", Style::new().fg(red()).bold()) } else { Span::styled(" ✓ ", Style::new().fg(green()).bold()) },
        Span::styled(format!("{:>10}  ", bytes_label(file.size)), muted()),
        Span::styled(format!("{:<7}", crate::amule::FileType::of(&file.name).label(lang)), Style::new().fg(cyan())),
        Span::styled(file.name.clone(), fg()),
    ]))
}

pub(super) fn amule_result_row(file: &crate::amule::SearchResult, lang: Lang) -> ListItem<'static> {
    let (mark, style) = if file.known { ("✓", muted()) } else { (" ", fg()) };
    ListItem::new(Line::from(vec![
        Span::styled(format!(" {mark} "), Style::new().fg(green()).bold()),
        Span::styled(
            format!("{:>5} {} ", file.sources, lang.pick("fuentes", "sources")),
            if file.sources >= 5 { green() } else { muted() },
        ),
        Span::styled(format!("{:>10}  ", bytes_label(file.size)), muted()),
        Span::styled(format!("{:<7}", crate::amule::FileType::of(&file.name).label(lang)), Style::new().fg(cyan())),
        Span::styled(file.name.clone(), style),
    ]))
}

/// The Settings tab of aMule: what it says about itself, the two folders to change, two actions.
pub(super) fn amule_setting_rows(state: &State, overview: Option<&crate::amule::Overview>) -> Vec<ListItem<'static>> {
    let lang = state.lang();
    let unknown = lang.pick("(leyendo…)", "(reading…)").to_owned();
    let row = |label: &str, value: String, editable: bool| {
        ListItem::new(Line::from(vec![
            Span::styled(format!(" {label:<30}"), if editable { fg() } else { muted() }),
            Span::styled(value, if editable { green() } else { fg() }),
        ]))
    };
    let yes_no = |on: bool| if on { lang.pick("sí", "yes") } else { lang.pick("no", "no") };
    let limit = |kib: u64| if kib == 0 { lang.pick("sin límite", "unlimited").to_owned() } else { format!("{kib} KiB/s") };
    let (networks, speeds, incoming, temp, connected) = match overview {
        Some(o) => {
            let c = &o.status.connection;
            (
                format!(
                    "ed2k: {}{} · Kad: {}{}",
                    yes_no(c.ed2k_connected),
                    c.server.as_ref().map_or(String::new(), |s| format!(" ({})", s.name)),
                    yes_no(c.kad_connected),
                    // A low id (under 2^24) means nobody can connect to us: slow. Open the ports in the router.
                    match (c.ed2k_connected, c.client_id) {
                        (false, _) => String::new(),
                        (true, id) if id < 16_777_216 => lang.pick(" · ID BAJO ⚠ (abrí los puertos en el router)", " · LOW ID ⚠ (open the ports in the router)").to_owned(),
                        _ => lang.pick(" · ID alto ✓", " · high ID ✓").to_owned(),
                    }
                ),
                format!(
                    "⬇ {}/s ({})  ⬆ {}/s ({})",
                    bytes_label(o.status.download_speed),
                    limit(o.status.download_limit),
                    bytes_label(o.status.upload_speed),
                    limit(o.status.upload_limit)
                ),
                o.dirs.incoming.clone(),
                o.dirs.temp.clone(),
                c.ed2k_connected || c.kad_connected,
            )
        }
        None => (unknown.clone(), unknown.clone(), unknown.clone(), unknown, false),
    };
    vec![
        row(lang.pick("Dirección (config.toml)", "Address (config.toml)"), state.config.amule.address.clone(), false),
        row(lang.pick("Redes", "Networks"), networks, false),
        row(lang.pick("Velocidad (límite)", "Speed (limit)"), speeds, false),
        row(lang.pick("Carpeta de descargas  ✎", "Download folder  ✎"), incoming, true),
        row(lang.pick("Carpeta de temporales  ✎", "Temporary folder  ✎"), temp, true),
        row(
            if connected { lang.pick("▶ Desconectar de las redes", "▶ Disconnect from the networks") } else { lang.pick("▶ Conectar a las redes", "▶ Connect to the networks") },
            String::new(),
            true,
        ),
        row(lang.pick("▶ Quitar las terminadas de la lista", "▶ Clear the finished ones from the list"), String::new(), true),
    ]
}

/// A download of aMule: how far it is, a bar, size, speed and sources, then its name.
pub(super) fn amule_row(download: &crate::amule::Download, lang: Lang) -> ListItem<'static> {
    use crate::amule::DownloadStatus as S;
    const BAR: usize = 24;
    let (icon, color) = match download.status {
        S::Complete => ("✓", green()),
        S::Paused => ("⏸", muted()),
        S::Error | S::Insufficient => ("✗", red()),
        S::Hashing | S::WaitingForHash | S::Completing => ("…", yellow()),
        _ if download.speed > 0 => ("⬇", yellow()),
        _ => ("·", muted()),
    };
    let done = (download.progress() * BAR as f64) as usize;
    let eta = download.eta().map_or_else(String::new, |s| clock(s.min(359_999) as u32));
    let mut spans = vec![Span::styled(format!(" {icon} {:>5.1}% ", download.progress() * 100.0), Style::new().fg(color).bold())];
    // A thick bar: full blocks for what is done, light ones for what is left.
    spans.extend((0..done.min(BAR)).map(|i| Span::styled("█", gradient(i, BAR))));
    spans.push(Span::styled("░".repeat(BAR - done.min(BAR)), rule()));
    spans.push(Span::styled(
        format!(
            " {:>9} {:>10} {:>8} {}{} ",
            bytes_label(download.size),
            if download.speed > 0 { format!("{}/s", bytes_label(download.speed)) } else { String::new() },
            eta,
            download.sources,
            lang.pick(" fuentes", " sources"),
        ),
        muted(),
    ));
    spans.push(Span::styled(download.name.clone(), if download.paused { muted() } else { fg() }));
    ListItem::new(Line::from(spans))
}
