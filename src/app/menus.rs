//! State methods: menus.

use super::*;

impl State {
    /// While the right-click menu is open it takes the moves, Enter and Esc;
    /// the rest (what arrives from the background) goes on as usual.
    pub(super) fn in_context_menu(&mut self, action: &Action) -> Option<Vec<Effect>> {
        let menu = self.context.as_mut()?;
        let last = menu.items.len().saturating_sub(1);
        match *action {
            Action::Up => menu.selected = menu.selected.checked_sub(1).unwrap_or(last),
            Action::Down => menu.selected = if menu.selected >= last { 0 } else { menu.selected + 1 },
            Action::Select(i) => menu.selected = i.min(last),
            Action::Back => self.context = None,
            Action::Enter | Action::MenuPick(_) => {
                let i = if let Action::MenuPick(i) = *action { i } else { menu.selected };
                let item = self.context.take().and_then(|m| m.items.into_iter().nth(i));
                return Some(item.map(|item| self.update(item.action)).unwrap_or_default());
            }
            _ => return None,
        }
        Some(Vec::new())
    }

    pub(super) fn open_context_menu(&mut self, x: u16, y: u16, row: bool) {
        // The video of the tab, not its related list.
        if !row && let Some(tab) = self.active_tab_mut() {
            tab.on_related = false;
        }
        let items = self.context_items();
        self.context = (!items.is_empty()).then_some(ContextMenu { at: (x, y), items, selected: 0 });
    }

    /// What the right-click menu offers for the selection (or the tab's video).
    pub(super) fn context_items(&self) -> Vec<MenuItem> {
        let item = |es, en, key, action| MenuItem { label: self.tr(es, en).into(), key, action };
        let mut items = Vec::new();
        if self.amule_tab() == Some(AmuleTab::Search) {
            if matches!(self.listing().map(|l| &l.items), Some(Items::AmuleSearch(found)) if !found.is_empty()) {
                items.push(item("Descargar", "Download", "Enter", Action::Enter));
            }
            items.push(item("Editar la búsqueda", "Edit the search", "", Action::AmuleEditSearch));
            items.push(item("Búsqueda nueva", "New search", "/", Action::FocusSearch));
            items.push(item("Dónde buscar", "Where to look", "t", Action::ToggleHomeAll));
            items.push(item("Ordenar", "Sort", "o", Action::CycleSort));
            items.push(item("Cerrar la búsqueda", "Close the search", "x", Action::Trash));
            return items;
        }
        if let Some(tab) = self.active_tab() {
            if self.on_related() {
                items.push(item("Ver", "Play", "Enter", Action::Enter));
                items.push(item("Solo audio", "Sound only", "a", Action::Listen));
                items.extend(self.video_items());
                return items;
            }
            if tab.playback_failed {
                items.push(item("Reintentar", "Retry", "Enter", Action::Enter));
            } else if tab.ended {
                items.push(item("Volver a verlo", "Play it again", "Enter", Action::Enter));
            } else {
                items.push(item("Pausa / seguir", "Pause / resume", self.tr("espacio", "space"), Action::TogglePause));
                if !tab.playback.audio_only {
                    items.push(item("Pantalla completa", "Fullscreen", "f", Action::ToggleFullscreen));
                }
                items.push(item("Silenciar", "Mute", "m", Action::ToggleMute));
                items.push(item("Subtítulos sí / no", "Subtitles on / off", "j", Action::CycleSubtitles));
                items.push(item("Idioma y doblaje…", "Language and dubbing…", "o", Action::LanguageMenu));
                items.push(item("Cambiar la calidad", "Change the quality", "v", Action::CycleQuality));
                if tab.playback.video.is_some() {
                    items.push(item("Capítulos…", "Chapters…", "C", Action::ChaptersMenu));
                    items.push(item("Buscar lo que dice el video…", "Search what the video says…", "F", Action::TranscriptSearch));
                items.push(item("Resumen con IA", "AI summary", "S", Action::Summarize));
                    items.push(if tab.clip_start.is_some() {
                        item("Recortar: marcar el final", "Clip: mark the end", "X", Action::ClipMark)
                    } else {
                        item("Recortar un tramo: marcar el inicio", "Clip a part: mark the start", "X", Action::ClipMark)
                    });
                    items.push(item("Copiar el link en este minuto", "Copy the link at this moment", "Y", Action::CopyLink));
                }
            }
            if tab.playback.video.is_some() {
                items.push(if tab.playback.audio_only {
                    item("Volver al video", "Back to the video", "a", Action::Listen)
                } else {
                    item("Solo audio", "Sound only", "a", Action::Listen)
                });
                items.extend(self.video_items());
                if self.details_shown(tab) {
                    items.push(if self.config.ui.hide_related {
                        item("Mostrar los recomendados", "Show Up next", "", Action::ToggleRelated)
                    } else {
                        item("Ocultar los recomendados", "Hide Up next", "", Action::ToggleRelated)
                    });
                    items.push(if self.config.ui.comments_hidden() {
                        item("Mostrar los comentarios", "Show comments", "", Action::ToggleComments)
                    } else {
                        item("Ocultar los comentarios", "Hide comments", "", Action::ToggleComments)
                    });
                }
            }
            items.push(item("Cerrar la pestaña", "Close the tab", "Ctrl+y x", Action::CloseTab));
            return items;
        }
        let Some(listing) = self.listing().filter(|_| self.focus == Focus::List) else { return items };
        let selected = listing.selected;
        match &listing.items {
            Items::Videos(videos) if videos.get(selected).is_some() => {
                if listing.kind == ListKind::History {
                    items.push(item("Ver (sigue donde quedó)", "Play (resumes)", "Enter", Action::Enter));
                } else {
                    items.push(item("Ver", "Play", "Enter", Action::Enter));
                }
                items.push(item("Solo audio", "Sound only", "a", Action::Listen));
                items.extend(self.video_items());
                if listing.sortable() {
                    items.push(item("Ordenar la lista", "Sort the list", "o", Action::CycleSort));
                }
                if listing.kind == ListKind::Feed {
                    items.push(item("Ver un grupo de canales", "Show a group of channels", "U", Action::CycleGroup));
                }
                if listing.home && self.config.ui.home_all {
                    items.push(item("Solo de mis canales", "Only my channels", "t", Action::ToggleHomeAll));
                } else if listing.home {
                    items.push(item("Todo, como YouTube", "All, as on YouTube", "t", Action::ToggleHomeAll));
                }
                if listing.kind == ListKind::History {
                    items.push(item("Quitar del historial", "Remove from history", "x", Action::Trash));
                }
                if matches!(listing.kind, ListKind::MyPlaylist(_)) {
                    items.push(item("Quitar de esta lista", "Remove from this list", "x", Action::Trash));
                }
                if self.logged_in() {
                    let save = ("Ver más tarde (YouTube)", "Watch later (YouTube)");
                    items.push(item(save.0, save.1, "w", Action::YoutubeLater));
                }
            }
            Items::Results(hits) if hits.get(selected).is_some() => {
                items.push(item("Abrir", "Open", "Enter", Action::Enter));
            }
            Items::Channels(channels) if channels.get(selected).is_some() => {
                items.push(item("Ver sus videos", "Its videos", "Enter", Action::Enter));
                items.extend(self.subscribe_item());
            }
            Items::Playlists(playlists) if playlists.get(selected).is_some() => {
                items.push(item("Ver sus videos", "Its videos", "Enter", Action::Enter));
                if self.my_playlists_shown() {
                    items.push(item("Borrar la lista", "Delete the playlist", "x", Action::Trash));
                }
            }
            Items::Files(files, kind) if files.get(selected).is_some() => {
                items.push(match kind {
                    MediaKind::Music => item("Escuchar desde acá", "Play from here", "Enter", Action::Enter),
                    MediaKind::Video => item("Ver", "Play", "Enter", Action::Enter),
                });
                items.push(item("Marcar / desmarcar", "Mark / unmark", self.tr("espacio", "space"), Action::ToggleMark));
                items.push(item("Mover a otra carpeta", "Move to another folder", "m", Action::MoveFiles));
                items.push(item("Renombrar", "Rename", "r", Action::Rename));
                items.push(item("Filtrar la lista", "Filter the list", "/", Action::FocusSearch));
                items.push(item("Cambiar el orden", "Change the sort order", "o", Action::CycleSort));
                items.push(item("A la papelera", "To the trash", "x", Action::Trash));
            }
            Items::Downloads(downloads) => match downloads.get(selected).map(|d| &d.state) {
                Some(DownloadState::Done(_)) => {
                    items.push(item("Ver", "Play", "Enter", Action::Enter));
                    items.push(item("Mover a otra carpeta", "Move to another folder", "m", Action::MoveFiles));
                    items.push(item("Renombrar", "Rename", "r", Action::Rename));
                    items.push(item("Quitar de la lista", "Remove from the list", "x", Action::Trash));
                }
                Some(_) => items.push(item("Cancelar / quitar", "Cancel / remove", "x", Action::Trash)),
                None => {}
            },
            Items::Profiles(profiles) if profiles.get(selected).is_some() => {
                items.push(item("Usar esta sesión", "Use this login", "Enter", Action::Enter));
            }
            Items::Settings => items.push(item("Abrir", "Open", "Enter", Action::Enter)),
            Items::SettingsGroup(_) => items.push(item("Cambiar", "Change", "Enter", Action::Enter)),
            _ => {}
        }
        if self.stack.len() > 1 {
            items.push(item("Volver", "Back", "Esc", Action::Back));
        }
        items
    }

    /// What can be done with the selected YouTube video.
    pub(super) fn video_items(&self) -> Vec<MenuItem> {
        let item = |es, en, key, action| MenuItem { label: self.tr(es, en).into(), key, action };
        let Some(video) = self.selected_video() else { return Vec::new() };
        let mut items = vec![
            if self.later.iter().any(|v| v.id == video.id) {
                item("Quitar de Ver después", "Remove from Watch later", "l", Action::ToggleLater)
            } else {
                item("Ver después", "Watch later", "l", Action::ToggleLater)
            },
            if self.queue.iter().any(|v| v.id == video.id) {
                item("Quitar de la cola", "Remove from the queue", "q", Action::ToggleQueue)
            } else {
                item("A la cola", "Add to the queue", "q", Action::ToggleQueue)
            },
            item("Descargar", "Download", "d", Action::Download),
            if self.ratings.get(&video.id) == Some(&Rating::Like) {
                item("Quitar el me gusta", "Remove the like", "g", Action::Rate(Rating::Like))
            } else {
                item("Me gusta", "Like", "g", Action::Rate(Rating::Like))
            },
        ];
        if self.selected_channel().is_some_and(|(_, _, url)| url.is_some()) {
            items.push(item("Ir al canal", "Go to the channel", "c", Action::OpenChannel));
        }
        items.push(item("Grupos de canales…", "Channel groups…", "u", Action::GroupMenu));
        items.extend(self.subscribe_item());
        items
    }

    /// Subscribe to (or leave) the selected channel, if there is one.
    pub(super) fn subscribe_item(&self) -> Option<MenuItem> {
        let (id, ..) = self.selected_channel()?;
        let (es, en) = if self.subs.contains(&id) {
            ("Desuscribirse (pide confirmar)", "Unsubscribe (asks first)")
        } else {
            ("Suscribirse", "Subscribe")
        };
        Some(MenuItem { label: self.tr(es, en).into(), key: "s", action: Action::ToggleSubscription })
    }

    /// Every language to pick from, the current one marked; on a video, also
    /// whether to dub it, subtitle it or leave it alone.
    /// `u`: my groups, marking those the selected channel is in.
    pub(super) fn open_group_menu(&mut self) {
        let Some((id, ..)) = self.selected_channel() else {
            self.status = self.tr("Elegí un video o un canal", "Pick a video or a channel").into();
            return;
        };
        let mut items: Vec<MenuItem> = self
            .groups
            .iter()
            .map(|(name, members)| MenuItem {
                label: name.clone().into(),
                key: if members.contains(&id) { "●" } else { "" },
                action: Action::ToggleGroup(name.clone()),
            })
            .collect();
        items.push(MenuItem { label: self.tr("Grupo nuevo…", "New group…").into(), key: "+", action: Action::NewGroup });
        self.context = Some(ContextMenu { at: MENU_AT, items, selected: 0 });
    }

    pub(super) fn toggle_group(&mut self, name: &str) -> Vec<Effect> {
        let Some((id, channel, _)) = self.selected_channel() else { return Vec::new() };
        let Some(members) = self.groups.get_mut(name) else { return Vec::new() };
        let added = if let Some(i) = members.iter().position(|m| *m == id) {
            members.remove(i);
            false
        } else {
            members.push(id);
            true
        };
        if members.is_empty() {
            self.groups.remove(name);
        }
        let (es, en) = if added { ("agregado a", "added to") } else { ("sacado de", "removed from") };
        self.status = format!("👥 {channel} {} {name}", self.tr(es, en));
        // A feed narrowed to this group follows the change.
        let ids: Option<HashSet<String>> = self.groups.get(name).map(|m| m.iter().cloned().collect());
        for listing in &mut self.stack {
            if listing.group.as_ref().is_some_and(|(n, _)| n == name) {
                listing.group = ids.clone().map(|ids| (name.to_owned(), ids));
            }
        }
        self.refilter_watched();
        vec![Effect::SaveGroups(self.groups.clone())]
    }

    /// `U`: the feed shows one of my groups, the next on each press, then all again.
    pub(super) fn cycle_group(&mut self) {
        if self.active != 0 || !self.listing().is_some_and(|l| l.kind == ListKind::Feed && l.all.is_some()) {
            return;
        }
        if self.groups.is_empty() {
            self.status = self
                .tr("Sin grupos: con u metés un canal en uno", "No groups yet: press u to put a channel in one")
                .into();
            return;
        }
        let names: Vec<String> = self.groups.keys().cloned().collect();
        let current = self.listing().and_then(|l| l.group.as_ref().map(|(n, _)| n.clone()));
        let next = match current.and_then(|c| names.iter().position(|n| *n == c)) {
            None if self.listing().is_some_and(|l| l.group.is_none()) => names.first().cloned(),
            Some(i) => names.get(i + 1).cloned(),
            None => names.first().cloned(),
        };
        let group = next.map(|name| {
            let ids: HashSet<String> = self.groups.get(&name).map(|m| m.iter().cloned().collect()).unwrap_or_default();
            (name, ids)
        });
        self.status = match &group {
            Some((name, ids)) => format!("👥 {name} ({} {})", ids.len(), self.tr("canales", "channels")),
            None => self.tr("👥 Todos los canales", "👥 All channels").into(),
        };
        if let Some(listing) = self.stack.last_mut() {
            listing.group = group;
        }
        self.refilter_watched();
    }

    pub(super) fn open_chapters_menu(&mut self) {
        let chapters = self
            .active_tab()
            .and_then(|t| t.watch.as_ref()?.description.as_deref())
            .map(crate::domain::chapters_in)
            .unwrap_or_default();
        if chapters.is_empty() {
            self.status = self.tr("Este video no trae capítulos en la descripción", "This video lists no chapters in its description").into();
            return;
        }
        let width = chapters.last().map_or(0, |(second, _)| clock(*second).len());
        let items = chapters
            .into_iter()
            .map(|(second, title)| MenuItem {
                label: format!("{:>width$}  {title}", clock(second)).into(),
                key: "",
                action: Action::SeekTo(second),
            })
            .collect();
        self.context = Some(ContextMenu { at: MENU_AT, items, selected: 0 });
    }

    pub(super) fn open_language_menu(&mut self) {
        let lang = self.lang();
        let player = &self.config.player;
        let mark = |on: bool| if on { "●" } else { "" };
        let mut items = Vec::new();
        if self.active_tab().is_some() {
            for (mode, es, en) in [
                (Language::Subtitles, "Audio original + subtítulos", "Original audio + subtitles"),
                (Language::Original, "Audio original, sin subtítulos", "Original audio, no subtitles"),
                (Language::Dubbed, "Audio doblado", "Dubbed audio"),
            ] {
                let label = lang.pick(es, en);
                items.push(MenuItem { label: label.into(), key: mark(player.language == mode), action: Action::SetLanguage(mode) });
            }
        }
        let first_language = items.len();
        let mut selected = 0;
        for (code, name) in LANGUAGES {
            if player.sub_lang == code {
                selected = items.len() - first_language;
            }
            items.push(MenuItem { label: name.get(lang).into(), key: mark(player.sub_lang == code), action: Action::SetSubLang(code) });
        }
        self.context = Some(ContextMenu { at: MENU_AT, items, selected: first_language + selected });
    }
}
