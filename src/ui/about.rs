//! Rendering: about.

use super::*;

/// "tubetui" in big letters (toilet's smmono12 font, 5 cells a letter).
pub(super) const LOGO: [&str; 7] = [
    "          ▗▖                    █  ",
    " ▐▌       ▐▌         ▐▌         ▀  ",
    "▐███ ▐▌ ▐▌▐▙█▙  ▟█▙ ▐███ ▐▌ ▐▌ ██  ",
    " ▐▌  ▐▌ ▐▌▐▛ ▜▌▐▙▄▟▌ ▐▌  ▐▌ ▐▌  █  ",
    " ▐▌  ▐▌ ▐▌▐▌ ▐▌▐▛▀▀▘ ▐▌  ▐▌ ▐▌  █  ",
    " ▐▙▄ ▐▙▄█▌▐█▄█▘▝█▄▄▌ ▐▙▄ ▐▙▄█▌▗▄█▄▖",
    "  ▀▀  ▀▀▝▘▝▘▀▘  ▝▀▀   ▀▀  ▀▀▝▘▝▀▀▀▘",
];

/// tubetui's mark: a terminal window with a play triangle and a prompt.
pub(super) fn mark() -> Vec<Line<'static>> {
    const INNER: usize = 18;
    let edge =
        |left: &'static str, right: &'static str| Line::from(format!("{left}{}{right}", "─".repeat(INNER))).fg(blue());
    let side = |mut spans: Vec<Span<'static>>| {
        let used: usize = spans.iter().map(Span::width).sum();
        spans.push(Span::raw(" ".repeat(INNER.saturating_sub(used))));
        spans.insert(0, Span::styled("│", blue()));
        spans.push(Span::styled("│", blue()));
        Line::from(spans)
    };
    let dots = side(vec![
        Span::raw(" "),
        Span::styled("●", red()),
        Span::raw(" "),
        Span::styled("●", yellow()),
        Span::raw(" "),
        Span::styled("●", green()),
    ]);
    // The triangle in half blocks, three rows: top / bottom half widths 2-4, 6-6, 4-2.
    let triangle = [("██▄▄  ", cyan()), ("██████", blue()), ("██▀▀  ", magenta())];
    let mut lines = vec![edge("╭", "╮"), dots, edge("├", "┤")];
    for (row, (shape, color)) in triangle.into_iter().enumerate() {
        let mut spans = vec![Span::raw("   "), Span::styled(shape, color)];
        if row == 1 {
            spans.extend([
                Span::raw("  "),
                Span::styled("❯", Style::new().fg(magenta()).bold()),
                Span::styled("_", fg()),
            ]);
        }
        lines.push(side(spans));
    }
    lines.push(edge("╰", "╯"));
    lines
}

/// The logo for a moment when the app opens.
pub(super) fn draw_splash(frame: &mut Frame, lang: Lang) {
    let area = frame.area();
    let tagline = lang.pick("YouTube en tu terminal", "YouTube in your terminal");
    let version = format!("v{}", env!("CARGO_PKG_VERSION"));
    let skip = lang.pick("cualquier tecla para seguir", "any key to go on");
    let text_width = LOGO.iter().map(|l| Span::raw(*l).width()).max().unwrap_or(0);
    let width = 20 + 2 + text_width as u16;
    if area.width < width || area.height < 12 {
        let line = Line::from(vec![
            Span::styled(" ❯_ ", Style::new().fg(Color::White).bg(magenta())),
            Span::raw(" tubetui").bold(),
        ]);
        frame.render_widget(Paragraph::new(line).alignment(Alignment::Center), centered(area, area.width, 1));
        return;
    }
    let mut lines: Vec<Line> = mark()
        .into_iter()
        .zip(LOGO)
        .map(|(button, text)| {
            // "tube" in the theme's text color, "tui" in the accent.
            let cut = text.char_indices().nth(20).map_or(text.len(), |(i, _)| i);
            let mut spans = button.spans.into_iter().map(|s| s.patch_style(button.style)).collect::<Vec<_>>();
            spans.push(Span::raw("  "));
            spans.push(Span::styled(&text[..cut], Style::new().fg(fg()).bold()));
            spans.push(Span::styled(&text[cut..], Style::new().fg(magenta()).bold()));
            Line::from(spans)
        })
        .collect();
    lines.push(Line::from(""));
    lines.push(
        Line::from(vec![
            Span::styled(tagline, Style::new().fg(blue())),
            Span::styled(format!("  {version}"), Style::new().fg(muted())),
        ])
        .centered(),
    );
    lines.push(Line::from(""));
    lines.push(Line::from(skip).fg(muted()).centered());
    let height = lines.len() as u16;
    frame.render_widget(Paragraph::new(lines), centered(area, width, height));
}

/// What the system has and lacks, with the command that installs it.
pub(super) fn draw_system(frame: &mut Frame, state: &State, area: Rect) {
    let lang = state.lang();
    let title = format!(" {} ", lang.pick("Revisión del sistema", "System check"));
    let block = panel(title, blue());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let Some((manager, checks)) = &state.system else {
        let wait = lang.pick("Revisando…", "Checking…");
        frame.render_widget(Paragraph::new(wait).fg(yellow()).alignment(Alignment::Center), inner);
        return;
    };
    let mut lines = vec![Line::from("")];
    let width = checks.iter().map(|c| c.tool.program().len()).max().unwrap_or(0) + 2;
    for check in checks {
        let (mark, color, note) = match (&check.found, check.outdated) {
            (Some(_), false) => ("✓", green(), String::new()),
            (Some((keyring, _)), true) if check.tool == Tool::Keyring => {
                let missing = if keyring.starts_with("KWALLET") { "kwallet-query" } else { "secretstorage" };
                (
                    "⚠",
                    yellow(),
                    format!(
                        "{}: {missing}",
                        lang.pick("yt-dlp no lo puede abrir, falta", "yt-dlp can't open it, missing")
                    ),
                )
            }
            (Some(_), true) => {
                ("⚠", yellow(), lang.pick("viejo: YouTube cambia seguido", "too old: YouTube changes often").into())
            }
            (None, _) if check.tool.required() => {
                ("✗", red(), lang.pick("falta · necesario", "missing · needed").into())
            }
            (None, _) => ("·", muted(), lang.pick("no está · opcional", "not installed · optional").into()),
        };
        let version = check.found.as_ref().and_then(|(_, v)| v.clone()).unwrap_or_default();
        let mut row = vec![
            Span::styled(format!("  {mark} "), Style::new().fg(color).bold()),
            Span::styled(pad(check.tool.program(), width), Style::new().fg(fg()).bold()),
            Span::styled(pad(&version, 16), muted()),
            Span::styled(check.tool.purpose().get(lang), fg()),
        ];
        if !note.is_empty() {
            row.push(Span::styled(format!("  ({note})"), color));
        }
        lines.push(Line::from(row));
        if let Some(fix) = &check.fix {
            lines.push(Line::from(vec![Span::raw(" ".repeat(width + 5)), Span::styled(fix.as_str(), cyan())]));
        } else if check.found.is_none() && check.tool != Tool::Amuled {
            let how =
                lang.pick("instalalo con el gestor de paquetes de tu sistema", "install it with your package manager");
            lines.push(Line::from(vec![Span::raw(" ".repeat(width + 5)), Span::styled(how, muted())]));
        }
    }
    if let Some(amuled) = checks.iter().find(|c| c.tool == Tool::Amuled) {
        lines.push(Line::from(""));
        let path = amuled.found.as_ref().map_or("$(command -v amuled)", |(p, _)| p.as_str());
        let version = amuled.found.as_ref().and_then(|(_, v)| v.as_deref()).unwrap_or("");
        let indent = |text: String| Line::from(vec![Span::raw("  "), Span::styled(text, cyan())]);
        if amuled.found.is_none() || version.starts_with("2.") {
            lines.push(indent(format!("aMule 3.x ({}): https://github.com/amule-org/amule/releases", lang.pick("mucho más rápido", "much faster"))));
        }
        let _ = path;
        lines.push(Line::from(format!("  {}", lang.pick("Para que arranque solo: Configuración → Archivos → P2P.", "To have it start by itself: Settings → Files → P2P."))).fg(muted()));
    }
    lines.push(Line::from(""));
    let footer = match manager {
        Manager::Unknown => lang.pick("Gestor de paquetes no reconocido", "Package manager not recognized").to_owned(),
        manager => format!("{}: {}", lang.pick("Comandos para", "Commands for"), manager.name()),
    };
    lines.push(
        Line::from(format!(
            "  {footer} · {}",
            lang.pick("Shift + arrastrar copia · Enter revisa de nuevo", "Shift + drag copies · Enter checks again",)
        ))
        .fg(muted()),
    );
    frame.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }), inner);
}

/// Version, links and the donation addresses from `donate.toml`.
pub(super) fn draw_about(frame: &mut Frame, state: &State, icons: &Icons, area: Rect) {
    let lang = state.lang();
    let label = |text: &'static str| Span::styled(format!("{text:>12}  "), muted());
    let mut lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::raw(format!("{}  ", icons.logo)),
            Span::styled("tube", Style::new().fg(red()).bold()),
            Span::styled("tui", Style::new().fg(fg()).bold()),
            Span::styled(format!("  v{}", env!("CARGO_PKG_VERSION")), muted()),
        ]),
        Line::from(lang.pick(
            "YouTube, tus videos y música y descargas P2P, en la terminal",
            "YouTube, your own videos and music and P2P downloads, in the terminal",
        ))
        .fg(fg()),
        Line::from(""),
        Line::from(vec![label("GitHub"), Span::styled(env!("CARGO_PKG_REPOSITORY"), cyan())]),
        Line::from(vec![label("crates.io"), Span::styled("https://crates.io/crates/tubetui", cyan())]),
        Line::from(vec![label(lang.pick("Licencia", "License")), Span::styled("AGPL-3.0", fg())]),
        Line::from(vec![
            label(lang.pick("Errores", "Bugs")),
            Span::styled(concat!(env!("CARGO_PKG_REPOSITORY"), "/issues"), cyan()),
        ]),
    ];
    if let Some(update) = &state.update {
        lines.push(Line::from(""));
        lines.push(
            Line::from(format!(
                "⬆ {} {}",
                lang.pick("Hay una versión nueva:", "A new version is out:"),
                update.version
            ))
            .fg(green())
            .bold(),
        );
        let (how, value) = match &update.how {
            Install::Command(command) => (lang.pick("Actualizá con:", "Update with:"), command),
            Install::Link(url) => (lang.pick("Bajá el instalador:", "Get the installer:"), url),
        };
        lines.push(Line::from(how).fg(fg()));
        lines.push(Line::from(value.as_str()).fg(cyan()));
        lines.push(
            Line::from(lang.pick("(Shift + arrastrar para seleccionar y copiar)", "(Shift + drag to select and copy)"))
                .fg(muted()),
        );
    }
    let wallets = donations();
    if !wallets.is_empty() {
        lines.push(Line::from(""));
        lines.push(
            Line::from(lang.pick(
                "☕ ¿Te sirve? Podés apoyar el proyecto con una donación:",
                "☕ Find it useful? You can support the project with a donation:",
            ))
            .fg(yellow())
            .bold(),
        );
        for wallet in wallets {
            lines.push(Line::from(vec![
                Span::styled(format!("{:>12}  ", wallet.network), magenta()),
                Span::styled(wallet.address, Style::new().fg(green()).bold()),
            ]));
        }
    }
    // Under the donation addresses: what changed, newest first, and how to help.
    lines.push(Line::from(""));
    lines.push(Line::from(lang.pick("── Novedades ──", "── What's new ──")).fg(yellow()).bold());
    for (n, (version, es, en)) in RELEASES.iter().enumerate() {
        let what: &str = lang.pick(es, en);
        let (tag, text) = if n == 0 { (Style::new().fg(green()).bold(), Style::new().fg(green())) } else { (Style::new().fg(magenta()), Style::new().fg(fg())) };
        lines.push(Line::from(vec![Span::styled(format!("{version:>12}  "), tag), Span::styled(what, text)]));
    }
    lines.push(Line::from(vec![label(lang.pick("Versiones", "Releases")), Span::styled(concat!(env!("CARGO_PKG_REPOSITORY"), "/releases"), cyan())]));
    lines.push(Line::from(""));
    lines.push(
        Line::from(lang.pick(
            "⭐ ¿Querés ayudar? Dale una estrella, contá tu idea o reportá un error:",
            "⭐ Want to help? Star it, share an idea or report a bug:",
        ))
        .fg(yellow())
        .bold(),
    );
    lines.push(Line::from(Span::styled(env!("CARGO_PKG_REPOSITORY"), cyan())));
    let title = format!(" {} {} ", icons.section(Section::AcercaDe), Section::AcercaDe.label(lang));
    // Wrapped: the update command can be longer than the panel.
    let about = Paragraph::new(lines).alignment(Alignment::Center).wrap(ratatui::widgets::Wrap { trim: false });
    frame.render_widget(about.block(panel(title, purple())), area);
}

/// What each release line brought, newest first: the About page, `README.md`
/// (English) and `README.es.md` (Spanish) all show this list, and a test keeps
/// them equal. A new `0.N` goes on top; a patch release adds to its line.
pub const RELEASES: &[(&str, &str, &str)] = &[
    (
        "0.16",
        "El idioma de los títulos de YouTube se elige en Ajustes (por defecto el de la app): un video con título en tu idioma lo muestra, no el inglés; las fechas y los conteos se leen en español",
        "The language of YouTube titles is chosen in Settings (the app's by default): a video with a title in your language shows it, not the English one; dates and counts are read in Spanish too",
    ),
    (
        "0.15",
        "Buscador de carpetas bajo cada caja que pide una ruta; el cursor se mueve y se edita en cualquier lugar de la caja; los archivos locales se ordenan por fecha de descarga; las búsquedas P2P ya no terminan vacías; los videos solo para miembros no se listan",
        "A folder search under every box that asks for a path; the cursor moves and edits anywhere in a box; local files sort by download date; P2P searches no longer end empty; members-only videos are not listed",
    ),
    (
        "0.14",
        "Descargas P2P (eD2k): tubetui configura y arranca un daemon de aMule, sin su ventana, con solapas de descargas, búsqueda, servidores y ajustes, y reproduce lo terminado; la papelera con todo lo del sistema; la pestaña de la canción abre Mi música",
        "P2P downloads (eD2k): tubetui sets up and starts an aMule daemon, no window, with tabs for downloads, search, servers and settings, and plays what finishes; a trash with everything the system has; the song's tab opens My music",
    ),
    (
        "0.13",
        "cola, orden, capítulos, clips, grupos, resumen con IA, menú de calidad al descargar, parámetros de mpv, motivo de fallo y reintento, paneles que se arrastran con el mouse, reproductor de música con portadas, espectro y listas, papelera",
        "queue, sort, chapters, clips, groups, AI summary, download quality menu, mpv parameters, failure reasons and retry, panels you drag with the mouse, a music player with covers, spectrum and playlists, the trash bin",
    ),
    (
        "0.12",
        "buscar en el historial, fotos de canales, columnas ajustables",
        "history search, channel pictures, resizable columns",
    ),
    (
        "0.11",
        "miniaturas en cualquier terminal, Ver más tarde de YouTube",
        "thumbnails anywhere, YouTube's Watch later",
    ),
    (
        "0.10",
        "búsqueda general, páginas de canal, actualizar desde la app",
        "general search, channel pages, in-app updates",
    ),
];
