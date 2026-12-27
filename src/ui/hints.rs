//! Rendering: hints.

use super::*;

pub(super) fn draw_status(frame: &mut Frame, state: &State, icons: &Icons, view: &View, area: Rect) {
    // Stays until it is installed: the message at start is soon replaced.
    let news = state.update.as_ref().map_or_else(String::new, |u| format!("⬆ {}  ", u.version));
    let right = format!(
        "{news}{} {}  {} {} ",
        icons.user,
        state.session_label(),
        icons.language,
        language_label(state.config.player.language, state.lang())
    );
    let right_width = Span::raw(right.as_str()).width() as u16 + 1;
    let [left_area, right_area] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(right_width)]).areas(area);
    let left = match &state.loading {
        Some(title) => {
            Paragraph::new(format!(" {}", loading_text(title, view.loading.unwrap_or_default(), state.lang())))
                .fg(yellow())
        }
        None => Paragraph::new(format!(" {}", state.status)).fg(fg()),
    };
    // A shaded bar, so it reads apart from the keys below it.
    frame.render_widget(Block::new().bg(highlight()), area);
    frame.render_widget(left, left_area);
    frame.render_widget(Paragraph::new(right).fg(blue()).alignment(Alignment::Right), right_area);
}

/// Keys that work right now, each with what it does.
pub fn hints(state: &State) -> Vec<(String, &'static str)> {
    let lang = state.lang();
    let rows = |table| keymap::rows(table, lang);
    let key = |k: &str, es, en| (k.to_string(), lang.pick(es, en));
    // Global commands are two keys: Ctrl+y, let go, then the letter.
    let all_keys = key("Ctrl+y + ?", "todos los atajos", "every shortcut");
    // `s` asks before unsubscribing; it says so when it will.
    let subscribe = if state.selected_channel().is_some_and(|(id, ..)| state.subs.contains(&id)) {
        key("s", "desuscribirse (pide confirmar)", "unsubscribe (asks first)")
    } else {
        key("s", "suscribirse", "subscribe")
    };
    let mut hints = if let Some(Confirm::DownloadAs(_)) = &state.confirm {
        vec![
            key("1-8", "elegir la calidad", "pick the quality"),
            key(lang.pick("otra tecla", "other key"), "cancelar", "cancel"),
        ]
    } else if let Some(Confirm::Summary { .. }) = &state.confirm {
        vec![
            key(lang.pick("s", "y"), "guardar como .md", "save as .md"),
            key(lang.pick("otra tecla", "other key"), "cerrar", "close"),
        ]
    } else if let Some(confirm) = &state.confirm {
        let yes = match confirm {
            Confirm::Summary { .. } | Confirm::DownloadAs(_) => unreachable!("handled above"),
            Confirm::Unsubscribe { .. } => key(lang.pick("s", "y"), "sí, desuscribirme", "yes, unsubscribe"),
            Confirm::Trash(_) => key(lang.pick("s", "y"), "sí, a la papelera", "yes, to the trash"),
            Confirm::PurgeTrash { .. } => key(lang.pick("s", "y"), "sí, borrar para siempre", "yes, delete for good"),
            Confirm::CancelAmule { .. } => key(lang.pick("s", "y"), "sí, cancelarla y borrar lo bajado", "yes, cancel it and delete what it has"),
            Confirm::DeleteMusicList { .. } => key(lang.pick("s", "y"), "sí, borrar la lista", "yes, delete the list"),
            Confirm::Quit(_) => key(lang.pick("s", "y"), "sí, salir y cortarlas", "yes, quit and stop them"),
            Confirm::DeletePlaylist { .. } => key(lang.pick("s", "y"), "sí, borrarla", "yes, delete it"),
            Confirm::RemoveFromPlaylist { .. } => key(lang.pick("s", "y"), "sí, quitarlo", "yes, remove it"),
        };
        vec![yes, key(lang.pick("otra tecla", "other key"), "no", "no")]
    } else if state.help {
        vec![key(lang.pick("cualquier tecla", "any key"), "cerrar la ayuda", "close the help")]
    } else if state.context.is_some() {
        vec![
            key("↑ ↓", "elegir", "choose"),
            key(lang.pick("Enter / clic", "Enter / click"), "hacerlo", "do it"),
            key("Esc", "cerrar", "close"),
        ]
    } else if state.prefix {
        let mut keys = vec![key("Ctrl+y +", "ahora la tecla:", "now the key:")];
        keys.extend(keymap::prefix_rows(lang));
        return keys;
    } else if let Some(prompt) = &state.prompt {
        match prompt {
            Prompt::Videos { .. } | Prompt::Everything => rows(keymap::IN_SEARCH),
            Prompt::Filter => vec![
                key("Enter", "dejar el filtro", "keep the filter"),
                key("Esc", "quitar el filtro", "clear the filter"),
            ],
            _ => vec![key("Enter", "aceptar", "accept"), key("Esc", "cancelar", "cancel")],
        }
    } else if state.key_context().related {
        vec![
            key("Enter", "ver", "play"),
            key("↑ ↓", "elegir", "choose"),
            key("Tab", "volver al video", "back to the video"),
            key("l / w", "ver después / en YouTube", "watch later / on YouTube"),
            key("c", "canal", "channel"),
            if state.active_tab().is_some_and(|t| t.playback_failed) {
                key(lang.pick("espacio", "space"), "reintentar", "retry")
            } else if state.active_tab().is_some_and(|t| t.ended) {
                key(lang.pick("espacio", "space"), "volver a verlo", "play it again")
            } else {
                key(lang.pick("espacio", "space"), "pausa", "pause")
            },
        ]
    } else if state.active_tab().is_some() {
        let mut keys = rows(keymap::IN_TAB);
        // The two menus go first: they lead to everything else.
        let menus = |k: &(String, &str)| k.0 == "o" || k.0 == "M";
        let (first, rest): (Vec<_>, Vec<_>) = keys.drain(..).partition(menus);
        keys = rest;
        keys.splice(1..1, first);
        keys.insert(3, key("Ctrl+y + x", "cerrar la pestaña", "close the tab"));
        if state.related_shown().is_some() {
            keys.insert(0, key("Tab", "A continuación", "Up next"));
        }
        if state.active_tab().is_some_and(|t| t.playback_failed) {
            keys.insert(0, key("Enter", "reintentar", "retry"));
        } else if state.active_tab().is_some_and(|t| t.ended) {
            keys.insert(0, key("Enter", "volver a verlo", "play it again"));
        }
        keys.extend(rows(keymap::ON_VIDEO));
        keys
    } else if state.focus == Focus::Menu || state.listing().is_none() {
        rows(keymap::IN_MENU)
    } else {
        let back = key("Esc", "volver", "back");
        match state.listing().map(|l| &l.items) {
            Some(Items::Videos(_)) if state.listing().is_some_and(|l| l.all.is_some()) => {
                let home = state.listing().filter(|l| l.home).map(|_| {
                    if state.config.ui.home_all {
                        key("t", "solo mis canales", "only my channels")
                    } else {
                        key("t", "todo, como YouTube", "all, as on YouTube")
                    }
                });
                let mut keys = vec![
                    key("Enter", "ver", "play"),
                    if state.show_watched {
                        key("v", "ocultar vistos", "hide watched")
                    } else {
                        key("v", "mostrar vistos", "show watched")
                    },
                    key("l / w", "ver después / en YouTube", "watch later / on YouTube"),
                    key("a", "solo audio", "sound only"),
                    subscribe.clone(),
                    key("g", "me gusta", "like"),
                    key("d", "descargar", "download"),
                    key("c", "canal", "channel"),
                    key("/", "buscar", "search"),
                    back,
                ];
                if let Some(home) = home {
                    keys.insert(1, home);
                }
                keys
            }
            Some(Items::Videos(_)) if state.listing().is_some_and(|l| l.kind == ListKind::History) => vec![
                key("Enter", "ver (sigue donde lo dejaste)", "play (resumes where you left)"),
                key("/", "buscar en el historial", "search the history"),
                key("x", "quitar del historial", "remove from history"),
                key("l / w", "ver después / en YouTube", "watch later / on YouTube"),
                key("c", "canal", "channel"),
                back,
            ],
            Some(Items::Videos(_)) if state.my_playlist_open().is_some() => vec![
                key("Enter", "ver", "play"),
                key("x", "quitar de la lista (pide confirmar)", "remove from the list (asks first)"),
                key("l / w", "ver después / en YouTube", "watch later / on YouTube"),
                back,
            ],
            Some(Items::Videos(_)) => vec![
                key("Enter", "ver", "play"),
                key("l / w", "ver después / en YouTube", "watch later / on YouTube"),
                key("a", "solo audio", "sound only"),
                subscribe.clone(),
                key("g", "me gusta", "like"),
                key("d", "descargar", "download"),
                key("c", "canal", "channel"),
                key("/", "buscar", "search"),
                back,
            ],
            Some(Items::Channels(_)) => vec![key("Enter", "ver sus videos", "its videos"), subscribe, back],
            Some(Items::Results(_)) => vec![key("Enter", "abrir", "open"), subscribe, back],
            Some(Items::Profiles(_)) => vec![key("Enter", "usar esta sesión", "use this login"), back],
            Some(Items::Playlists(_)) if state.listing().is_some_and(|l| l.kind == ListKind::MusicLists) => vec![
                key("Enter", "abrir la lista", "open the playlist"),
                key("x", "borrar la lista (las canciones quedan)", "delete the list (the songs stay)"),
                back,
            ],
            Some(Items::Playlists(_)) if !state.my_playlists_shown() => {
                vec![key("Enter", "ver sus videos", "its videos"), back]
            }
            Some(Items::Playlists(_)) => vec![
                key("Enter", "ver sus videos", "its videos"),
                key("x", "borrar la lista (pide confirmar)", "delete the playlist (asks first)"),
                back,
            ],
            Some(Items::Files(..)) if state.listing().is_some_and(|l| matches!(l.kind, ListKind::MusicList(_))) => vec![
                key("Enter", "escuchar desde esta canción", "play from this song"),
                key("x", "quitar de la lista (el archivo queda)", "take off the list (the file stays)"),
                key("p", "añadir a otra lista", "add to another playlist"),
                back,
            ],
            Some(Items::Files(_, kind)) => {
                let mut keys = vec![
                match kind {
                    MediaKind::Music => key("Enter", "escuchar desde esta canción", "play from this song"),
                    MediaKind::Video => key("Enter", "ver", "play"),
                },
                key("m", "mover a otra carpeta", "move to another folder"),
                key("r", "renombrar", "rename"),
                key("/", "filtrar la lista", "filter the list"),
                key("o", "ordenar: carpeta / nombre / peso", "sort: folder / name / size"),
                // Several files: mark them first, then `x` sends them all.
                if state.marked_files().is_empty() {
                    key(lang.pick("espacio", "space"), "marcar varios", "mark several")
                } else {
                    key(lang.pick("espacio", "space"), "marcar / desmarcar", "mark / unmark")
                },
                if state.marked_files().is_empty() {
                    key("x", "este a la papelera (pide confirmar)", "this one to the trash (asks first)")
                } else {
                    key("x", "los marcados a la papelera (pide confirmar)", "the marked ones to the trash (asks first)")
                },
                back,
            ];
                if *kind == MediaKind::Music {
                    keys.insert(1, key("p", "añadir a una lista de música", "add to a music playlist"));
                }
                keys
            }
            Some(Items::AmuleDone(_)) => vec![
                key("Enter", "reproducirlo acá (video o música) o ver dónde está", "play it here (video or music), or see where it is"),
                key("x", "mandarlo a la papelera (se rescata o se borra allá)", "send it to the trash (restore or delete it there)"),
                key("espacio", "marcar varios", "mark several"),
                back,
            ],
            Some(Items::AmuleSearch(_)) => vec![
                key("/", "buscar archivos (eD2k o Kad)", "search for files (eD2k or Kad)"),
                key("/", "cada búsqueda abre su solapa abajo", "each search opens its own tab below"),
                key("[ ]", "cambiar de búsqueda", "switch search"),
                key("x", "cerrar esta búsqueda", "close this search"),
                key("t", "dónde buscar: mi servidor, todos o Kad", "where to look: my server, all or Kad"),
                key("o", "ordenar: fuentes, tamaño, nombre o tipo", "sort: sources, size, name or type"),
                key("Enter", "descargar el archivo elegido", "download the selected file"),
                back,
            ],
            Some(Items::AmuleServers(..)) if !state.amule_guide_showing() => vec![
                key("Enter", "conectarse a este servidor", "connect to this server"),
                key("R", "bajar la lista de servidores otra vez", "download the server list again"),
                key("o", "ordenar: usuarios, archivos, ping o nombre", "sort: users, files, ping or name"),
                key("n", "agregar un servidor (ip:puerto)", "add a server (ip:port)"),
                key("x", "quitar el servidor de la lista", "remove the server from the list"),
                back,
            ],
            Some(Items::AmuleSettings(_)) => vec![
                key("Enter", "cambiar la carpeta, conectar o limpiar", "change the folder, connect or clear"),
                back,
            ],
            Some(Items::Amule(_) | Items::AmuleServers(..)) if state.amule_guide_showing() => vec![
                key("Enter", "configurar y arrancar el daemon de aMule", "set up and start the aMule daemon"),
                key("Y", "copiar el comando para pegarlo en una terminal", "copy the command to paste in a terminal"),
                key("Ctrl+y r", "revisar de nuevo", "check again"),
                back,
            ],
            Some(Items::Amule(_)) => vec![
                key("Enter", "pausar o reanudar; si terminó, la reproduce acá", "pause or resume; once finished, plays it here"),
                key("n", "añadir un link ed2k://", "add an ed2k:// link"),
                key("o", "ordenar: la cola, avance, velocidad o nombre", "sort: the queue, progress, speed or name"),
                key("x", "cancelar la descarga (pide confirmar)", "cancel the download (asks first)"),
                key("Ctrl+y r", "leerla otra vez (se refresca sola)", "read it again (it refreshes by itself)"),
                back,
            ],
            Some(Items::Trash(_)) => vec![
                key("espacio", "marcar varios", "mark several"),
                key("Enter", "devolver a su lugar", "put back where it was"),
                key("x", "borrar esto para siempre (pide confirmar)", "delete this for good (asks first)"),
                key("E", "vaciar toda la papelera (pide confirmar)", "empty the whole trash (asks first)"),
                key("Ctrl+y r", "leerla otra vez", "read it again"),
                back,
            ],
            Some(Items::Downloads(downloads)) => {
                let selected = state.listing().and_then(|l| downloads.get(l.selected)).map(|d| &d.state);
                let mut keys = Vec::new();
                match selected {
                    Some(DownloadState::Running { .. }) => {
                        keys.push(key("x", "cancelar la descarga", "cancel the download"))
                    }
                    Some(DownloadState::Done(_)) => {
                        keys.push(key("Enter", "ver", "play"));
                        keys.push(key("m", "mover a otra carpeta", "move to another folder"));
                        keys.push(key("r", "renombrar", "rename"));
                        keys.push(key(
                            "x",
                            "quitar de la lista (el archivo queda)",
                            "take off the list (the file stays)",
                        ));
                    }
                    Some(_) => keys.push(key("x", "quitar de la lista", "take off the list")),
                    None => {}
                }
                keys.push(key("/", "filtrar la lista", "filter the list"));
                keys.push(back);
                keys
            }
            Some(Items::About) => vec![back],
            Some(Items::System) => vec![key("Enter", "revisar de nuevo", "check again"), back],
            _ => vec![key("Enter", "cambiar / abrir", "change / open"), back],
        }
    };
    hints.push(all_keys);
    hints
}

/// As many hints as fit in the line, whole; the last one (`Ctrl+y + ?`, every
/// shortcut) is always kept.
pub(super) fn draw_hints(frame: &mut Frame, hints: &[(String, &str)], area: Rect) {
    let hint = |(key, description): &(String, &str)| {
        [
            Span::styled(format!(" {key} "), Style::new().fg(cyan()).bg(highlight()).bold()),
            Span::styled(format!(" {description}  "), muted()),
        ]
    };
    let width = |spans: &[Span]| spans.iter().map(Span::width).sum::<usize>();
    let Some((last, rest)) = hints.split_last() else { return };
    let last = hint(last);
    let mut spans = vec![Span::raw(" ")];
    let room = (area.width as usize).saturating_sub(width(&last) + 1);
    for h in rest {
        let next = hint(h);
        if width(&spans) + width(&next) > room {
            break;
        }
        spans.extend(next);
    }
    spans.extend(last);
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}
