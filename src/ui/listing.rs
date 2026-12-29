//! Rendering: listing.

use super::*;

pub(super) fn draw_inicio(frame: &mut Frame, state: &State, icons: &Icons, view: &View, area: Rect) {
    let lang = state.lang();
    let (input, rest) = split_prompt(state, area);
    let area = match (&state.prompt, input) {
        (Some(prompt), Some(input)) => {
            let [input, options] = Layout::vertical([Constraint::Length(3), Constraint::Fill(1)]).areas(input);
            let title = match prompt {
                Prompt::Videos { scope, .. } => Line::from(vec![
                    Span::raw(format!(
                        " {} {} ",
                        icons.section(Section::BuscarVideos),
                        lang.pick("Buscar videos en", "Search videos in")
                    )),
                    Span::styled(scope.label(lang), Style::new().fg(yellow()).bold()),
                    Span::raw(lang.pick(" · Tab cambia · o pega un enlace ", " · Tab changes · or paste a link "))
                        .fg(muted()),
                ]),
                Prompt::Everything => Line::from(vec![
                    Span::raw(format!(
                        " {} {} ",
                        icons.section(Section::BuscarTodo),
                        lang.pick("Buscar en YouTube", "Search YouTube")
                    )),
                    Span::raw(lang.pick("· Tab: mis canales · o pega un enlace ", "· Tab: my channels · or paste a link "))
                        .fg(muted()),
                ]),
                Prompt::Playlists => Line::from(format!(
                    " {} {} ",
                    icons.section(Section::BuscarListas),
                    lang.pick("Buscar listas", "Search playlists")
                )),
                Prompt::Channels => Line::from(format!(
                    " {} {} ",
                    icons.section(Section::BuscarCanales),
                    lang.pick("Buscar canales", "Search channels")
                )),
                Prompt::CookiesFile => Line::from(format!(
                    " {} {} ",
                    icons.setting(Setting::ImportCookies),
                    lang.pick("Ruta del cookies.txt", "cookies.txt path")
                )),
                Prompt::DownloadDir => Line::from(format!(
                    " {} {} ",
                    icons.setting(Setting::DownloadDir),
                    lang.pick("Carpeta de descargas", "Downloads folder")
                )),
                Prompt::MediaDirs(kind) => {
                    let (icon, what) = match kind {
                        MediaKind::Video => {
                            (icons.setting(Setting::VideoDirs), lang.pick("Carpetas de videos", "Video folders"))
                        }
                        MediaKind::Music => {
                            (icons.setting(Setting::MusicDirs), lang.pick("Carpetas de música", "Music folders"))
                        }
                    };
                    let how = lang.pick(
                        "separadas por coma (vacío = la del sistema)",
                        "comma separated (empty = the system one)",
                    );
                    Line::from(format!(" {icon} {what}, {how} "))
                }
                Prompt::Transcript => Line::from(format!(
                    " {} {} ",
                    icons.section(Section::BuscarVideos),
                    lang.pick("Buscar en lo que dice el video", "Search what the video says")
                )),
                Prompt::NewGroup => Line::from(format!(
                    " {} {} ",
                    icons.section(Section::Canales),
                    lang.pick("Nombre del grupo nuevo", "Name of the new group")
                )),
                Prompt::Filter => Line::from(format!(
                    " {} {} ",
                    icons.section(Section::BuscarVideos),
                    lang.pick("Filtrar esta lista", "Filter this list")
                )),
                Prompt::Move(files) => Line::from(format!(
                    " {} {} ",
                    lang.pick("Mover a la carpeta", "Move to the folder"),
                    match files.as_slice() {
                        [one] => one.file_name().map_or_else(String::new, |n| truncate(&n.to_string_lossy(), 40)),
                        many => format!("({} {})", many.len(), lang.pick("archivos", "files")),
                    }
                ) + lang.pick("· un nombre nuevo crea la carpeta ", "· a new name creates the folder ")),
                Prompt::AddToList(files) => Line::from(format!(
                    " {} {} ",
                    lang.pick("Añadir a la lista (nombre nuevo o existente):", "Add to the playlist (new or existing name):"),
                    files.len()
                )),
                Prompt::AmuleServer => Line::from(format!(
                    " {} ",
                    lang.pick("Servidor eD2k a agregar, ip:puerto (Enter):", "eD2k server to add, ip:port (Enter):")
                )),
                Prompt::AmuleSearch => Line::from(format!(
                    " {} ",
                    lang.pick("Buscar en la red de aMule (Enter):", "Search the aMule network (Enter):")
                )),
                Prompt::AmuleIncoming => Line::from(format!(
                    " {} ",
                    lang.pick("Carpeta de descargas terminadas (Enter):", "Folder for finished downloads (Enter):")
                )),
                Prompt::AmuleTemp => Line::from(format!(
                    " {} ",
                    lang.pick("Carpeta de temporales (Enter):", "Folder for temporary parts (Enter):")
                )),
                Prompt::AmuleLink => Line::from(format!(
                    " {} ",
                    lang.pick("Link ed2k:// para aMule (pegalo y Enter):", "ed2k:// link for aMule (paste it, then Enter):")
                )),
                Prompt::Rename(from) => Line::from(format!(
                    " {} {} ",
                    lang.pick("Nuevo nombre de", "New name for"),
                    from.file_name().map_or_else(String::new, |n| truncate(&n.to_string_lossy(), 40))
                )),
                Prompt::Topics => Line::from(format!(
                    " {} {} ",
                    icons.setting(Setting::DiscoverTopics),
                    lang.pick("Temas de Descubrir, separados por coma", "Discover topics, comma separated")
                )),
                Prompt::Invidious => Line::from(format!(
                    " {} {} ",
                    icons.setting(Setting::Invidious),
                    lang.pick("Instancia de Invidious (vacío = YouTube)", "Invidious instance (empty = YouTube)")
                )),
                Prompt::Proxy => Line::from(format!(
                    " {} {} ",
                    icons.setting(Setting::Proxy),
                    lang.pick("Proxy: http://host:puerto (vacío = sin proxy)", "Proxy: http://host:port (empty = none)")
                )),
            };
            frame.render_widget(Paragraph::new(state.query.as_str()).block(panel(title, cyan())), input);
            let x = input.x + 1 + state.query.chars().count() as u16;
            frame.set_cursor_position(Position::new(x.min(input.right().saturating_sub(2)), input.y + 1));
            if matches!(prompt, Prompt::AddToList(_)) && options.height > 2 {
                draw_music_list_options(frame, state, options);
            } else if state.folder_prompt() && options.height > 2 {
                draw_folder_options(frame, state, options);
            }
            if *prompt == Prompt::CookiesFile {
                draw_cookies_help(frame, rest, lang);
                return;
            }
            rest
        }
        _ => area,
    };
    match state.listing() {
        Some(listing) => draw_listing(frame, state, icons, view, listing, area),
        None => draw_welcome(frame, state, icons, view, area),
    }
}

/// The playlists there are, under the box that asks which one to add to; the one written is marked.
pub(super) fn draw_music_list_options(frame: &mut Frame, state: &State, area: Rect) {
    let lang = state.lang();
    let title = lang.pick(" Listas que ya hay · ↑ ↓ Tab eligen ", " Lists you have · ↑ ↓ Tab pick ");
    let typed = state.query.trim();
    let rows = usize::from(area.height.saturating_sub(2));
    let items: Vec<ListItem> = if state.music_lists.is_empty() {
        let none = lang.pick("(ninguna todavía: escribí un nombre y se crea)", "(none yet: type a name to create one)");
        vec![ListItem::new(none).fg(muted())]
    } else {
        let on = state.music_lists.iter().position(|(n, _)| n.eq_ignore_ascii_case(typed));
        let offset = on.map_or(0, |i| i.saturating_sub(rows.saturating_sub(1)));
        state
            .music_lists
            .iter()
            .enumerate()
            .skip(offset)
            .take(rows)
            .map(|(i, (name, count))| {
                let marked = on == Some(i);
                let line = format!(
                    "{}{} · {} {}",
                    if marked { "▌" } else { " " },
                    name,
                    count,
                    lang.pick("canciones", "songs")
                );
                let style = if marked {
                    Style::new().fg(magenta()).bg(highlight()).bold()
                } else {
                    Style::new().fg(fg())
                };
                ListItem::new(line).style(style)
            })
            .collect()
    };
    frame.render_widget(List::new(items).block(panel(title, muted())), area);
}

/// The folders that fit what is typed, under the box: ↑ ↓ walk them, Tab goes into the one on,
/// Enter takes it (or what is written, when the arrows were not used).
pub(super) fn draw_folder_options(frame: &mut Frame, state: &State, area: Rect) {
    let lang = state.lang();
    let title = lang.pick(
        " Carpetas · ↑ ↓ eligen · Tab entra · Enter acepta ",
        " Folders · ↑ ↓ pick · Tab goes in · Enter accepts ",
    );
    let rows = usize::from(area.height.saturating_sub(2));
    let items: Vec<ListItem> = if state.folder_options.is_empty() {
        vec![ListItem::new(lang.pick("(ninguna que coincida: Enter usa lo escrito)", "(none match: Enter uses what is typed)")).fg(muted())]
    } else {
        let on = state.folder_picked;
        let offset = on.map_or(0, |i| i.saturating_sub(rows.saturating_sub(1)));
        state
            .folder_options
            .iter()
            .enumerate()
            .skip(offset)
            .take(rows)
            .map(|(i, path)| {
                let marked = on == Some(i);
                let style = if marked { Style::new().fg(magenta()).bg(highlight()).bold() } else { Style::new().fg(fg()) };
                ListItem::new(format!("{}{path}", if marked { "▌" } else { " " })).style(style)
            })
            .collect()
    };
    frame.render_widget(List::new(items).block(panel(title, muted())), area);
}

pub(super) fn draw_cookies_help(frame: &mut Frame, area: Rect, lang: Lang) {
    let line = |es, en, color| Line::from(lang.pick(es, en)).fg(color);
    let lines = vec![
        Line::from(""),
        line(
            "Para usar tu cuenta en una máquina sin navegador (servidor, SSH):",
            "To use your account on a machine without a browser (server, SSH):",
            fg(),
        ),
        Line::from(""),
        line(
            "  1. En cualquier PC con navegador, entrá a youtube.com con tu cuenta.",
            "  1. On any computer with a browser, log in to youtube.com.",
            fg(),
        ),
        line(
            "  2. Exportá las cookies en formato Netscape (cookies.txt), por ejemplo con",
            "  2. Export the cookies in Netscape format (cookies.txt), for example with",
            fg(),
        ),
        line(
            "     la extensión «Get cookies.txt LOCALLY», o con:",
            "     the “Get cookies.txt LOCALLY” extension, or with:",
            fg(),
        ),
        Line::from("     yt-dlp --cookies-from-browser firefox --cookies cookies.txt --skip-download :ytsubs")
            .fg(cyan()),
        line(
            "  3. Copialo a esta máquina (scp cookies.txt servidor:~/) y escribí la ruta arriba.",
            "  3. Copy it to this machine (scp cookies.txt server:~/) and type its path above.",
            fg(),
        ),
        Line::from(""),
        line(
            "tubetui comprueba que tenga una sesión de YouTube y guarda una copia privada (permisos 600).",
            "tubetui checks it holds a YouTube login and keeps a private copy (mode 600).",
            muted(),
        ),
        line(
            "Las cookies dan acceso a tu cuenta: no las compartas.",
            "Cookies give access to your account: never share them.",
            yellow(),
        ),
    ];
    let title = lang.pick(" Importar sesión ", " Import login ");
    frame.render_widget(Paragraph::new(lines).block(panel(title, muted())), area);
}

pub(super) fn draw_welcome(frame: &mut Frame, state: &State, icons: &Icons, view: &View, area: Rect) {
    let lang = state.lang();
    let mut lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::raw(format!("{}  ", icons.logo)),
            Span::styled("tube", Style::new().fg(fg()).bold()),
            Span::styled("tui", Style::new().fg(magenta()).bold()),
        ]),
        Line::from(lang.pick("YouTube en tu terminal", "YouTube in your terminal")).fg(muted()),
        Line::from(""),
        Line::from(
            lang.pick("Elegí una sección del menú con ↑ ↓ y Enter", "Pick a section from the menu with ↑ ↓ and Enter"),
        )
        .fg(fg()),
        Line::from(lang.pick(
            "Abajo siempre ves las teclas que sirven en cada momento",
            "The bottom line always shows the keys that work right now",
        ))
        .fg(muted()),
        Line::from(lang.pick(
            "Ctrl+y ?  muestra todos los atajos explicados · Ctrl+y l  English",
            "Ctrl+y ?  shows every shortcut, explained · Ctrl+y l  español",
        ))
        .fg(muted()),
    ];
    if let Some(title) = &state.loading {
        lines.push(Line::from(""));
        lines.push(Line::from(loading_text(title, view.loading.unwrap_or_default(), lang)).fg(yellow()));
        lines.push(Line::from(bouncing_bar(30, view.loading.unwrap_or_default())).fg(blue()));
    }
    frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center).block(panel("", muted())), area);
}

pub(super) fn draw_listing(frame: &mut Frame, state: &State, icons: &Icons, view: &View, listing: &Listing, area: Rect) {
    if listing.items == Items::About {
        draw_about(frame, state, icons, area);
        return;
    }
    if listing.items == Items::System {
        draw_system(frame, state, area);
        return;
    }
    // The kinds of search as little tabs under the results (`t` goes round them).
    let area = if matches!(listing.items, Items::AmuleSearch(_)) && area.height > 4 {
        let strip = Rect::new(area.x, area.y, area.width, 1);
        // One little tab per search: its number, what was asked and where it looks.
        let mut spans = vec![Span::raw(" ")];
        for (i, label) in search_tab_labels(state).into_iter().enumerate() {
            // Each search has its own colour: full when it is the one on screen, only the letters when not.
            let hue = [cyan(), green(), yellow(), magenta(), purple(), red()][i % 6];
            spans.push(if i == state.amule_tab_at {
                Span::styled(label, Style::new().fg(Color::Black).bg(hue).bold())
            } else {
                Span::styled(label, Style::new().fg(hue).bg(Color::Rgb(40, 42, 60)))
            });
            spans.push(Span::raw(" "));
        }
        frame.render_widget(Paragraph::new(Line::from(spans)), strip);
        Rect::new(area.x, area.y + 1, area.width, area.height - 1)
    } else {
        area
    };
    let breadcrumb: Vec<&str> = state.stack.iter().map(|l| l.title.as_str()).collect();
    let nothing_to_show = match &listing.items {
        Items::Amule(downloads) => downloads.is_empty(),
        Items::AmuleSettings(overview) => overview.is_none(),
        _ => false,
    };
    if nothing_to_show && !state.amule_help.is_empty() {
        let block = panel(format!(" {} ", breadcrumb.join(" › ")), blue());
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let lines: Vec<Line> = state
            .amule_help
            .iter()
            .map(|l| Line::from(l.as_str()).fg(if l.starts_with('⚠') { yellow() } else if l.starts_with('✓') { green() } else { fg() }))
            .collect();
        frame.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }), inner);
        return;
    }
    // "3/50": where the selection is; and what the list is narrowed to.
    let mut count = match listing.items.len() {
        0 => "0".to_owned(),
        len => format!("{}/{len}", listing.selected + 1),
    };
    if listing.next.is_some() {
        count.push_str(&format!(" · ▼ {}", state.lang().pick("más al bajar", "more below")));
    }
    if !listing.filter.is_empty() {
        count.push_str(&format!(" · /{}", listing.filter));
    }
    if let Some((name, _)) = &listing.group {
        count.push_str(&format!(" · 👥 {name}"));
    }
    if listing.sort != VideoSort::Original {
        count.push_str(&format!(" · ↕ {}", listing.sort.label(state.lang())));
    }
    let title = match &state.loading {
        Some(loading) => format!(" {} ", loading_text(loading, view.loading.unwrap_or_default(), state.lang())),
        None if matches!(listing.items, Items::Settings | Items::SettingsGroup(_)) => {
            format!(" {} ", breadcrumb.join(" › "))
        }
        None => match &listing.items {
            Items::Videos(videos) if listing.all.is_some() => {
                let hidden = listing.all.as_ref().map_or(0, Vec::len) - videos.len();
                let note = match (state.show_watched, hidden) {
                    (true, _) => {
                        format!(" · {} {}", icons.watched, state.lang().pick("con los vistos", "watched included"))
                    }
                    (false, 0) => String::new(),
                    (false, n) => {
                        format!(" · {} {n} {}", icons.watched, state.lang().pick("vistos ocultos", "watched hidden"))
                    }
                };
                format!(" {} · {count}{note} ", breadcrumb.join(" › "))
            }
            Items::Files(files, _) if files.iter().any(|f| state.marked.contains(&f.path)) => {
                let marked = files.iter().filter(|f| state.marked.contains(&f.path)).count();
                let label = state.lang().pick("marcados", "marked");
                format!(" {} · {count} · ✗ {marked} {label} ", breadcrumb.join(" › "))
            }
            Items::Amule(downloads) => {
                let speed = downloads.iter().map(|d| d.speed).sum::<u64>();
                format!(" {} · {count} · ⬇ {}/s · {}: {} ", breadcrumb.join(" › "), bytes_label(speed), state.lang().pick("orden", "sort"), state.amule_download_sort.label(state.lang()))
            }
            Items::AmuleDone(_) => format!(" {} · {count} ", breadcrumb.join(" › ")),
            Items::AmuleServers(_, on) => {
                let on = on.as_deref().unwrap_or("—");
                format!(" {} · {count} · {}: {on} · {}: {} ", breadcrumb.join(" › "), state.lang().pick("conectado a", "connected to"), state.lang().pick("orden", "sort"), state.amule_server_sort.label(state.lang()))
            }
            Items::AmuleSearch(_) => {
                let kind = amule_kind_label(state.amule_kind, state.lang());
                format!(" {} · {count} · {kind} · {}: {} ", breadcrumb.join(" › "), state.lang().pick("orden", "sort"), state.amule_sort.label(state.lang()))
            }
            Items::AmuleSettings(_) => {
                format!(" {} ", breadcrumb.join(" › "))
            }
            Items::Trash(entries) => {
                let total = entries.iter().map(|e| e.size).sum::<u64>();
                format!(" {} · {count} · {} ", breadcrumb.join(" › "), bytes_label(total))
            }
            Items::Files(..) => {
                let (sort, by) = (state.file_sort.label(state.lang()), state.lang().pick("orden", "sort"));
                format!(" {} · {count} · {by}: {sort} ", breadcrumb.join(" › "))
            }
            _ => match listing.kind {
                // The channel's pages, the open one in brackets.
                ListKind::Channel(_) => {
                    let tabs: Vec<String> = ChannelTab::ALL
                        .iter()
                        .map(|tab| match *tab == listing.channel_tab {
                            true => format!("[{}]", tab.label(state.lang())),
                            false => tab.label(state.lang()).to_owned(),
                        })
                        .collect();
                    format!(" {} · {count} · ← {} → ", breadcrumb.join(" › "), tabs.join("  "))
                }
                _ => format!(" {} · {count} ", breadcrumb.join(" › ")),
            },
        },
    };
    let items: Vec<ListItem> = match &listing.items {
        Items::Videos(videos) => {
            let history = listing.kind == ListKind::History;
            videos.iter().map(|v| video_row_dated(state, icons, view, v, history)).collect()
        }
        Items::Channels(channels) => {
            // The description goes in the panel when there is one, other details in the row.
            let panel = split_preview(state, area).1.is_some();
            channels.iter().map(|c| channel_row(state, icons, c, panel, false)).collect()
        }
        Items::Results(hits) => {
            let panel = split_preview(state, area).1.is_some();
            hits.iter()
                .map(|hit| match hit {
                    Hit::Video(v) => video_row(state, icons, view, v),
                    Hit::Channel(c) => channel_row(state, icons, c, panel, true),
                    Hit::Playlist(p) => playlist_row(icons, p, state.lang(), true),
                })
                .collect()
        }
        Items::Profiles(profiles) => profiles.iter().map(|p| profile_row(state, icons, p)).collect(),
        Items::Playlists(playlists) => playlists.iter().map(|p| playlist_row(icons, p, state.lang(), false)).collect(),
        Items::Settings => SettingsGroup::ALL.iter().map(|g| group_row(state, icons, *g)).collect(),
        Items::SettingsGroup(group) => {
            group.settings().iter().map(|s| setting_row(state, icons.setting(*s), *s)).collect()
        }
        Items::Files(files, kind) => {
            let folder_width = files.iter().map(|f| Span::raw(f.folder.as_str()).width()).max().unwrap_or(0).min(28);
            // What is left of the row (border, highlight, mark, icon, folder, size) is for the name.
            let name_width = usize::from(area.width).saturating_sub(2 + 1 + 1 + 3 + folder_width + 1 + 10);
            files
                .iter()
                .map(|f| file_row(icons, f, *kind, state.marked.contains(&f.path), folder_width, name_width))
                .collect()
        }
        Items::Downloads(downloads) => downloads.iter().map(|d| download_row(state, d, state.lang())).collect(),
        Items::Amule(downloads) => downloads.iter().map(|d| amule_row(d, state.lang())).collect(),
        Items::AmuleDone(files) if files.is_empty() => vec![ListItem::new(Line::styled(
            format!("  {}", state.lang().pick("Todavía no hay nada terminado en la carpeta de descargas", "Nothing finished in the downloads folder yet")),
            muted(),
        ))],
        Items::AmuleDone(files) => files.iter().map(|f| amule_done_row(f, state.marked.contains(&f.path), state.lang())).collect(),
        Items::AmuleSearch(found) if found.is_empty() => vec![ListItem::new(Line::styled(
            format!("  {}", state.lang().pick("/ buscar archivos en la red eD2k/Kad · t: dónde buscar", "/ look for files in the eD2k/Kad network · t: where to look")),
            muted(),
        ))],
        Items::AmuleSearch(found) => found.iter().map(|f| amule_result_row(f, state.lang())).collect(),
        Items::AmuleServers(servers, on) => servers.iter().map(|s| amule_server_row(s, on.as_deref() == Some(&s.address()), state.lang())).collect(),
        Items::AmuleSettings(overview) => amule_setting_rows(state, overview.as_deref()),
        Items::Trash(entries) => entries
            .iter()
            .map(|e| trash_row(e, view.now, state.lang(), state.marked.contains(&std::path::PathBuf::from(&e.id))))
            .collect(),
        Items::About | Items::System => Vec::new(),
    };
    let focused = state.focus == Focus::List;
    let highlight = if focused { Style::new().bg(highlight()).add_modifier(Modifier::BOLD) } else { Style::new() };
    let list = List::new(items)
        .block(panel(title, if focused { blue() } else { muted() }))
        .highlight_symbol(if focused { "▌" } else { " " })
        .highlight_style(highlight);
    let selected = (!listing.items.is_empty()).then_some(listing.selected);
    let area = match (&listing.items, split_preview(state, area)) {
        (Items::Videos(videos), (left, Some(preview))) => {
            draw_preview(frame, state, icons, view, videos.get(listing.selected), preview);
            left
        }
        (Items::Channels(channels), (left, Some(preview))) => {
            draw_channel_preview(frame, state, icons, view, channels.get(listing.selected), preview);
            left
        }
        (Items::Results(hits), (left, Some(preview))) => {
            match hits.get(listing.selected) {
                Some(Hit::Channel(c)) => draw_channel_preview(frame, state, icons, view, Some(c), preview),
                Some(Hit::Video(v)) => draw_preview(frame, state, icons, view, Some(v), preview),
                Some(Hit::Playlist(p)) => draw_playlist_preview(frame, state, view, Some(p), preview),
                None => draw_preview(frame, state, icons, view, None, preview),
            }
            left
        }
        (Items::Playlists(playlists), (left, Some(preview))) => {
            draw_playlist_preview(frame, state, view, playlists.get(listing.selected), preview);
            left
        }
        (Items::Files(files, kind), (left, Some(preview))) => {
            draw_file_preview(frame, state, view, files.get(listing.selected), *kind, preview);
            left
        }
        _ => area,
    };
    frame.render_stateful_widget(list, area, &mut ListState::default().with_selected(selected));
    draw_scrollbar(frame, area, listing.items.len(), listing.selected);
}

/// A thin bar on the right border when the list does not fit.
pub(super) fn draw_scrollbar(frame: &mut Frame, area: Rect, len: usize, selected: usize) {
    let rows = usize::from(area.height.saturating_sub(2));
    if len <= rows || rows == 0 {
        return;
    }
    let mut state = ScrollbarState::new(len - rows).position(selected.saturating_sub(rows - 1));
    let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
        .begin_symbol(None)
        .end_symbol(None)
        .track_symbol(None)
        .thumb_symbol("┃")
        .thumb_style(Style::new().fg(blue()));
    frame.render_stateful_widget(bar, area.inner(Margin::new(0, 1)), &mut state);
}

/// The selected video: thumbnail (drawn by the runtime over the empty cells
/// left here) and its details.
pub(super) fn draw_preview(frame: &mut Frame, state: &State, icons: &Icons, view: &View, video: Option<&Video>, area: Rect) {
    let lang = state.lang();
    let block = panel(lang.pick(" Vista previa ", " Preview "), muted());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let Some(v) = video else { return };
    let text_area = if view.thumbnails { under_picture(frame, view, thumbnail_cells(area), inner, lang, lang.pick("sin imagen", "no picture")) } else { inner };
    let mut details = vec![length_label(state, v)];
    if let Some(views) = v.views {
        details.push(format!("{} {}", compact(views), lang.pick("vistas", "views")));
    }
    if let Some(ts) = v.published {
        details.push(when_label(ts, v.exact, view.now, lang));
    }
    let mut lines = vec![
        Line::from(v.title.as_str()).fg(fg()).bold(),
        Line::from(""),
        Line::from(v.channel.as_str()).fg(magenta()),
        Line::from(details.into_iter().filter(|d| !d.is_empty()).collect::<Vec<_>>().join(" · ")).fg(muted()),
    ];
    lines.extend(size_line(state, v));
    match v.live {
        Live::Now => lines.push(Line::from(format!("{} {}", icons.live, lang.pick("en vivo", "live"))).fg(red())),
        Live::Upcoming => {
            lines.push(Line::from(format!("{} {}", icons.upcoming, lang.pick("próximo", "upcoming"))).fg(yellow()))
        }
        Live::No => {}
    }
    if let Some(at) = state.resume_at(&v.id) {
        lines.push(Line::from(format!("⏯ {} {}", lang.pick("Sigue desde", "Resumes at"), clock(at))).fg(yellow()));
    }
    if state.later.iter().any(|l| l.id == v.id) {
        lines.push(Line::from(format!("{} {}", icons.later, lang.pick("En Ver después", "In Watch later"))).fg(cyan()));
    }
    if v.channel_id.as_ref().is_some_and(|c| state.subs.contains(c)) {
        lines.push(Line::from(format!("{} {}", icons.subscribed, lang.pick("Suscripto", "Subscribed"))).fg(green()));
    }
    lines.extend(rating_line(state, icons, &v.id));
    frame.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: true }), text_area);
}

/// Marks where the runtime draws a picture, and gives what is left of the
/// panel below it. Until the picture is here the tubetui mark stands in, with
/// a line saying whether it is coming or there is none (`missing`).
pub(super) fn under_picture(frame: &mut Frame, view: &View, picture: Rect, inner: Rect, lang: Lang, missing: &str) -> Rect {
    draw_placeholder(frame, view, picture, lang, missing);
    Rect { y: picture.bottom() + 1, height: inner.bottom().saturating_sub(picture.bottom() + 1), ..inner }
}

pub(super) fn draw_placeholder(frame: &mut Frame, view: &View, picture: Rect, lang: Lang, missing: &str) {
    if view.picture != Picture::Ready {
        let mark = mark();
        let (mark_height, mark_width) = (mark.len() as u16, 20);
        let fits = picture.height > mark_height + 1 && picture.width >= mark_width;
        let note = match view.picture {
            Picture::Missing => missing.to_owned(),
            _ => format!("{}…", lang.pick("cargando", "loading")),
        };
        let note = Line::from(note).fg(muted()).centered();
        if fits {
            let top = picture.y + (picture.height - mark_height - 1) / 2;
            let logo = Rect { y: top, height: mark_height, ..picture };
            frame.render_widget(Paragraph::new(mark).alignment(Alignment::Center), logo);
            frame.render_widget(Paragraph::new(note), Rect { y: logo.bottom(), height: 1, ..picture });
        } else {
            // Too small for the whole mark: its short form and the line.
            let short = Line::from(vec![
                Span::styled(" ❯_ ", Style::new().fg(Color::White).bg(magenta())),
                Span::raw(" tubetui").bold(),
            ]);
            let mid = picture.y + picture.height.saturating_sub(2) / 2;
            frame.render_widget(Paragraph::new(short).centered(), Rect { y: mid, height: 1, ..picture });
            frame.render_widget(Paragraph::new(note), Rect { y: (mid + 1).min(picture.bottom().saturating_sub(1)), height: 1, ..picture });
        }
    }
}

/// The selected playlist: the thumbnail of its first video, name and size.
pub(super) fn draw_playlist_preview(frame: &mut Frame, state: &State, view: &View, playlist: Option<&Playlist>, area: Rect) {
    let lang = state.lang();
    let block = panel(lang.pick(" Lista ", " Playlist "), muted());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let Some(p) = playlist else { return };
    let pictured = view.thumbnails && p.thumbnail.is_some();
    let text_area = if pictured { under_picture(frame, view, thumbnail_cells(area), inner, lang, lang.pick("sin imagen", "no picture")) } else { inner };
    let mut lines = vec![Line::from(p.name(lang)).fg(fg()).bold(), Line::from("")];
    if let Some(count) = &p.count {
        lines.push(Line::from(count.as_str()).fg(muted()));
    }
    frame.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: true }), text_area);
}

/// The selected local file: its cover (music) or a frame (video), and where it is.
pub(super) fn draw_file_preview(
    frame: &mut Frame,
    state: &State,
    view: &View,
    file: Option<&LocalFile>,
    kind: MediaKind,
    area: Rect,
) {
    let lang = state.lang();
    let block = panel(lang.pick(" Vista previa ", " Preview "), muted());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let Some(f) = file else { return };
    let cells = if kind == MediaKind::Music { avatar_cells(area) } else { thumbnail_cells(area) };
    let text_area = if view.thumbnails { under_picture(frame, view, cells, inner, lang, lang.pick(if kind == MediaKind::Music { "sin portada" } else { "sin imagen" }, if kind == MediaKind::Music { "no cover" } else { "no picture" })) } else { inner };
    let mut lines = vec![Line::from(f.name.as_str()).fg(fg()).bold(), Line::from(""), Line::from(f.folder.as_str()).fg(magenta())];
    if f.size > 0 {
        lines.push(Line::from(bytes_label(f.size)).fg(muted()));
    }
    frame.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: true }), text_area);
}

/// The selected channel: name, subscribers and its whole description.
pub(super) fn draw_channel_preview(
    frame: &mut Frame,
    state: &State,
    icons: &Icons,
    view: &View,
    channel: Option<&Channel>,
    area: Rect,
) {
    let lang = state.lang();
    let block = panel(lang.pick(" Canal ", " Channel "), muted());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let Some(c) = channel else { return };
    let pictured = view.thumbnails && c.avatar.is_some();
    let inner = if pictured { under_picture(frame, view, avatar_cells(area), inner, lang, lang.pick("sin imagen", "no picture")) } else { inner };
    let mut lines = vec![Line::from(c.name.as_str()).fg(magenta()).bold()];
    if let Some(handle) = &c.handle {
        lines.push(Line::from(handle.as_str()).fg(cyan()));
    }
    if let Some(followers) = &c.followers {
        lines.push(Line::from(followers.as_str()).fg(muted()));
    }
    if state.subs.contains(&c.id) {
        lines.push(Line::from(format!("{} {}", icons.subscribed, lang.pick("Suscripto", "Subscribed"))).fg(green()));
    }
    lines.push(Line::from(""));
    match &c.description {
        Some(description) => lines.extend(description.lines().map(|l| Line::from(l).fg(fg()))),
        None => lines.push(Line::from(lang.pick("Sin descripción", "No description")).fg(muted())),
    }
    frame.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: true }), inner);
}
