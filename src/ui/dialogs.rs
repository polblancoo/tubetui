//! Rendering: dialogs.

use super::*;

/// Where the right-click menu is drawn: at the pointer, inside the screen.
pub fn context_area(menu: &ContextMenu, screen: Rect) -> Rect {
    let widest = menu.items.iter().map(|i| Span::raw(i.label.as_ref()).width() + Span::raw(i.key).width()).max();
    let width = (widest.unwrap_or(0) as u16 + 7).min(screen.width);
    let height = (menu.items.len() as u16 + 2).min(screen.height);
    // One row below the pointer, so what was clicked stays in sight.
    let (x, y) = menu.at;
    Rect {
        x: x.min(screen.right().saturating_sub(width)),
        y: (y + 1).min(screen.bottom().saturating_sub(height)),
        width,
        height,
    }
}

/// Where the help or the confirmation dialog is drawn, if one is open.
pub fn dialog_area(state: &State, screen: Rect) -> Option<Rect> {
    if state.help {
        Some(help_area(screen, state.lang()))
    } else {
        state.confirm.as_ref().map(|_| centered(screen, 56, 5))
    }
}

/// The help screen's two balanced columns, so everything fits on a laptop screen.
pub(super) type HelpSection = (&'static str, Vec<(String, &'static str)>);

/// The help's sections in two columns of about the same height.
pub(super) fn help_columns(lang: Lang) -> (Vec<HelpSection>, Vec<HelpSection>) {
    let mut sections = keymap::help(lang);
    let sizes: Vec<usize> = sections.iter().map(|(_, rows)| help_box_height(rows.len()) as usize).collect();
    let split =
        (1..sections.len()).min_by_key(|&k| sizes[..k].iter().sum::<usize>().max(sizes[k..].iter().sum())).unwrap_or(1);
    let right = sections.split_off(split);
    (sections, right)
}

/// A section's box: its rows between two border lines.
pub(super) fn help_box_height(rows: usize) -> u16 {
    rows as u16 + 2
}

pub(super) fn help_column_height(sections: &[HelpSection]) -> u16 {
    sections.iter().map(|(_, rows)| help_box_height(rows.len())).sum()
}

/// The help's size: the taller column inside the outer border.
pub(super) fn help_area(screen: Rect, lang: Lang) -> Rect {
    let (left, right) = help_columns(lang);
    centered(screen, 118, help_column_height(&left).max(help_column_height(&right)) + 2)
}

pub(super) fn draw_help(frame: &mut Frame, lang: Lang) {
    let (left, right) = help_columns(lang);
    let area = help_area(frame.area(), lang);
    frame.render_widget(Clear, area);
    let title =
        lang.pick(" ⌨  Atajos de teclado · cualquier tecla cierra ", " ⌨  Keyboard shortcuts · any key closes ");
    let block = panel(title, magenta());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let columns: [Rect; 2] = Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)]).spacing(1).areas(inner);
    for (sections, column) in [left, right].iter().zip(columns) {
        let heights = sections.iter().map(|(_, rows)| Constraint::Length(help_box_height(rows.len())));
        for ((title, rows), cell) in sections.iter().zip(Layout::vertical(heights).split(column).iter()) {
            draw_help_section(frame, title, rows, *cell);
        }
    }
    // Under the panel, when the screen has room: the latest improvements and where to help.
    let below = Rect { x: area.x, y: area.bottom(), width: area.width, height: 1 };
    if below.bottom() <= frame.area().bottom() {
        let line = Line::from(vec![
            Span::styled(format!(" ★ {} ", RELEASES[0].0), Style::new().fg(green()).bold()),
            Span::styled(
                lang.pick(
                    "clips · grupos · resumen IA · calidad al descargar · reintento",
                    "clips · groups · AI summary · download quality · retry",
                ),
                fg(),
            ),
            Span::styled("   ⭐ ", Style::new().fg(yellow()).bold()),
            Span::styled(env!("CARGO_PKG_REPOSITORY"), cyan()),
            Span::styled(lang.pick("  · más en Acerca de", "  · more in About"), muted()),
        ]);
        frame.render_widget(Paragraph::new(line).alignment(Alignment::Center), below);
    }
}

/// One section of the help in its own box: keys aligned, then what they do.
pub(super) fn draw_help_section(frame: &mut Frame, title: &str, rows: &[(String, &'static str)], area: Rect) {
    let width = rows.iter().map(|(keys, _)| Span::raw(keys.as_str()).width()).max().unwrap_or(0) + 2;
    let lines: Vec<Line> = rows
        .iter()
        .map(|(keys, description)| {
            Line::from(vec![
                Span::styled(format!(" {}", pad_cells(keys, width)), Style::new().fg(cyan()).bold()),
                Span::styled(*description, fg()),
            ])
        })
        .collect();
    let block = Block::bordered()
        .border_type(border().border_type())
        .border_style(Style::new().fg(rule()))
        .title(Line::from(format!(" {title} ")).fg(blue()).bold());
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

/// The summary of a video: wrapped text on a wide panel.
pub(super) fn draw_summary(frame: &mut Frame, title: &str, text: &str, lang: Lang) {
    let screen = frame.area();
    let width = screen.width.min(100);
    let inner = usize::from(width.saturating_sub(4)).max(1);
    let mut lines: Vec<Line> = text.lines().map(|l| Line::from(l.to_owned())).collect();
    let wrapped: usize = text.lines().map(|l| l.chars().count().max(1).div_ceil(inner)).sum();
    lines.push(Line::from(""));
    lines.push(Line::from(lang.pick("s guarda como .md · otra tecla cierra", "y saves as .md · other key closes")).fg(muted()));
    let height = (wrapped as u16 + 4).min(screen.height);
    let area = centered(screen, width, height);
    let block = panel(format!(" ✨ {} ", truncate(title, usize::from(width).saturating_sub(10))), magenta());
    frame.render_widget(Clear, area);
    frame.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }).block(block), area);
}

/// `D`: the qualities a video can be downloaded in, one number key each.
pub(super) fn draw_download_menu(frame: &mut Frame, video: &Video, choices: &[DownloadQuality], known: bool, lang: Lang) {
    let mut lines = vec![Line::from(truncate(&video.title, 50)).fg(magenta()), Line::from("")];
    lines.extend(choices.iter().enumerate().map(|(i, q)| {
        Line::from(vec![Span::styled(format!(" {} ", i + 1), Style::new().fg(yellow()).bold()), Span::raw(q.label(lang))])
    }));
    lines.push(Line::from(""));
    if !known {
        lines.push(Line::from(lang.pick("buscando qué resoluciones tiene…", "looking up its resolutions…")).fg(muted()));
    }
    lines.push(Line::from(lang.pick("número elige · otra tecla cancela", "number picks · other key cancels")).fg(muted()));
    let area = centered(frame.area(), 56, lines.len() as u16 + 2);
    let title = format!(" ⬇ {} ", lang.pick("Descargar como", "Download as"));
    frame.render_widget(Clear, area);
    frame.render_widget(Paragraph::new(lines).block(panel(title, blue())), area);
}

pub(super) fn draw_confirm(frame: &mut Frame, state: &State, confirm: &Confirm, lang: Lang) {
    if let Confirm::Summary { title, text } = confirm {
        return draw_summary(frame, title, text, lang);
    }
    if let Confirm::DownloadAs(video) = confirm {
        return draw_download_menu(frame, video, &state.download_menu(&video.id), state.originals.contains_key(&video.id), lang);
    }
    let area = centered(frame.area(), 56, 5);
    let question = match confirm {
        Confirm::Summary { .. } | Confirm::DownloadAs(_) => unreachable!("drawn above"),
        Confirm::Unsubscribe { name, .. } => Line::from(vec![
            Span::raw(lang.pick("¿Desuscribirte de ", "Unsubscribe from ")),
            Span::styled(name.as_str(), Style::new().fg(magenta()).bold()),
            Span::raw("?"),
        ]),
        Confirm::Quit(n) => Line::from(vec![
            Span::raw(lang.pick("Hay ", "There are ")),
            Span::styled(n.to_string(), Style::new().fg(magenta()).bold()),
            Span::raw(lang.pick(" descargas en curso. ¿Salir igual?", " downloads running. Quit anyway?")),
        ]),
        Confirm::DeletePlaylist { title, .. } => Line::from(vec![
            Span::raw(lang.pick("¿Borrar de YouTube la lista ", "Delete the playlist ")),
            Span::styled(truncate(title, 24), Style::new().fg(magenta()).bold()),
            Span::raw(lang.pick("?", " from YouTube?")),
        ]),
        Confirm::RemoveFromPlaylist { title, .. } => Line::from(vec![
            Span::raw(lang.pick("¿Quitar de la lista ", "Remove from the list ")),
            Span::styled(truncate(title, 24), Style::new().fg(magenta()).bold()),
            Span::raw("?"),
        ]),
        Confirm::DeleteMusicList { name, .. } => Line::from(vec![
            Span::raw(lang.pick("¿Borrar la lista ", "Delete the playlist ")),
            Span::styled(truncate(name, 30), Style::new().fg(magenta()).bold()),
            Span::raw(lang.pick(" (las canciones quedan)?", " (the songs stay)?")),
        ]),
        Confirm::CancelAmule { name, .. } => Line::from(vec![
            Span::raw(lang.pick("¿Cancelar la descarga ", "Cancel the download ")),
            Span::styled(truncate(name, 28), Style::new().fg(red()).bold()),
            Span::raw("?"),
        ]),
        Confirm::PurgeTrash { what, bytes, .. } => Line::from(vec![
            Span::raw(lang.pick("¿Borrar para siempre ", "Delete for good ")),
            Span::styled(truncate(what, 28), Style::new().fg(red()).bold()),
            Span::raw(if *bytes > 0 { format!(" ({})?", bytes_label(*bytes)) } else { "?".into() }),
        ]),
        Confirm::Trash(paths) => {
            let what = match paths.as_slice() {
                [one] => one.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                many => format!("{} {}", many.len(), lang.pick("archivos", "files")),
            };
            Line::from(vec![
                Span::raw(lang.pick("¿Mandar a la papelera ", "Move to the trash ")),
                Span::styled(truncate(&what, 30), Style::new().fg(magenta()).bold()),
                Span::raw("?"),
            ])
        }
    };
    let lines = vec![
        Line::from(""),
        question,
        Line::from(lang.pick("s = sí · cualquier otra tecla = no", "y = yes · any other key = no")).fg(muted()),
    ];
    let title = lang.pick(" Confirmar ", " Confirm ");
    frame.render_widget(Clear, area);
    frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center).block(panel(title, red())), area);
}

/// The right-click menu: each option with its key, the chosen one lit.
pub(super) fn draw_context_menu(frame: &mut Frame, menu: &ContextMenu, lang: Lang) {
    let area = context_area(menu, frame.area());
    let block = panel(lang.pick(" Opciones ", " Options "), magenta());
    let width = usize::from(block.inner(area).width);
    let lines: Vec<Line> = menu
        .items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let gap = width.saturating_sub(Span::raw(item.label.as_ref()).width() + Span::raw(item.key).width() + 2);
            let line = Line::from(vec![
                Span::raw(format!(" {}{}", item.label, " ".repeat(gap))),
                Span::styled(format!("{} ", item.key), Style::new().fg(muted())),
            ]);
            if i == menu.selected { line.style(Style::new().bg(highlight()).fg(blue()).bold()) } else { line }
        })
        .collect();
    // A long menu (chapters, matches) scrolls to keep the selected line in sight.
    let rows = usize::from(block.inner(area).height).max(1);
    let offset = (menu.selected + 1).saturating_sub(rows) as u16;
    frame.render_widget(Clear, area);
    frame.render_widget(Paragraph::new(lines).block(block).scroll((offset, 0)), area);
}
