//! State methods: navigation.

use super::*;

impl State {
    pub(super) fn move_selection(&mut self, delta: isize) -> Vec<Effect> {
        let step = |value: usize, len: usize| value.saturating_add_signed(delta).min(len.saturating_sub(1));
        if self.on_related() {
            if let Some(tab) = self.active_tab_mut() {
                tab.related = step(tab.related, tab.related_videos().len());
            }
            return Vec::new();
        }
        match self.focus {
            // One step past an end goes round to the other end; jumps stop there.
            Focus::Menu => {
                let hub = Section::ALL[self.menu].hub().unwrap_or(Hub::Home);
                let at = Hub::ALL.iter().position(|h| *h == hub).unwrap_or(0);
                let next = if delta.abs() == 1 {
                    (at as isize + delta).rem_euclid(Hub::ALL.len() as isize) as usize
                } else {
                    step(at, Hub::ALL.len())
                };
                self.menu = self.entry(Hub::ALL[next]).index();
            }
            Focus::List => {
                if let Some(l) = self.stack.last_mut() {
                    l.selected = step(l.selected, l.items.len());
                }
                return self.more_if_near_the_end();
            }
        }
        Vec::new()
    }

    /// Asks for the next page of a search before the selection reaches its end.
    pub(super) fn more_if_near_the_end(&mut self) -> Vec<Effect> {
        let id = self.next_request;
        let Some(listing) = self.stack.last_mut() else { return Vec::new() };
        if listing.more.is_some() || listing.selected + PREFETCH_ROWS < listing.items.len() {
            return Vec::new();
        }
        let Some(next) = listing.next.clone() else { return Vec::new() };
        listing.more = Some(id);
        self.next_request += 1;
        if listing.kind == ListKind::History {
            return vec![Effect::YoutubeHistory { id, next: Some(next) }];
        }
        vec![Effect::Search { id, query: String::new(), next: Some(next) }]
    }

    pub(super) fn enter(&mut self) -> Vec<Effect> {
        if let Some(prompt) = self.prompt.clone() {
            return self.submit(prompt);
        }
        if self.on_related() {
            let video = self.active_tab().and_then(|t| t.related_videos().get(t.related)).cloned();
            return video.map(|v| self.play(Playback::youtube(v))).unwrap_or_default();
        }
        if self.active_tab().is_some() {
            return self.replay();
        }
        if self.focus == Focus::Menu {
            return self.open_section(Section::ALL[self.menu]);
        }
        let Some(listing) = self.stack.last() else { return Vec::new() };
        let selected = listing.selected;
        match &listing.items {
            Items::Videos(videos) => match videos.get(selected).cloned() {
                Some(video) => self.play(Playback::youtube(video)),
                None => Vec::new(),
            },
            // The guide: Enter does its step.
            Items::Amule(_) | Items::AmuleServers(..) | Items::AmuleSettings(None) if self.amule_guide_showing() => vec![Effect::AmuleSetup],
            // A finished one plays here, in tubetui's player.
            Items::Amule(downloads)
                if downloads.get(selected).is_some_and(|d| d.status == crate::amule::DownloadStatus::Complete) =>
            {
                let name = downloads[selected].name.clone();
                self.status = format!("{} {name}…", self.tr("Buscando", "Looking for"));
                vec![Effect::AmulePlay(name)]
            }
            Items::Amule(downloads) => match downloads.get(selected).and_then(|d| Some((d.hash?, d.paused, d.name.clone()))) {
                Some((hash, paused, name)) => {
                    let (op, verb) = if paused {
                        (crate::amule::Op::Resume, self.tr("Reanudando", "Resuming"))
                    } else {
                        (crate::amule::Op::Pause, self.tr("Pausando", "Pausing"))
                    };
                    self.status = format!("{verb} {name}…");
                    vec![Effect::AmuleDo { op, hashes: vec![hash] }]
                }
                None => Vec::new(),
            },
            // A finished file: video and music play here, anything else is only located.
            Items::AmuleDone(files) => match files.get(selected) {
                Some(file) => {
                    let path = file.path.clone();
                    self.amule_file(Ok(path))
                }
                None => Vec::new(),
            },
            Items::AmuleSearch(found) => match found.get(selected) {
                Some(file) if file.known => {
                    self.status = self.tr("aMule ya la tiene o la está bajando", "aMule already has it or is downloading it").into();
                    Vec::new()
                }
                Some(file) => {
                    self.status = format!("{} {}…", self.tr("Pidiéndole a aMule", "Asking aMule for"), file.name);
                    vec![Effect::AmuleGet(file.hash)]
                }
                None => Vec::new(),
            },
            Items::AmuleServers(servers, _) => match servers.get(selected).cloned() {
                Some(server) => {
                    self.status = format!("{} {}…", self.tr("Conectando a", "Connecting to"), server.name);
                    vec![Effect::AmuleServerOp(crate::amule::ServerOp::Connect(server))]
                }
                None => Vec::new(),
            },
            Items::AmuleSettings(_) => self.amule_setting_enter(selected),
            Items::Trash(entries) => {
                let marked = self.marked_trash();
                let ids = match (marked.is_empty(), entries.get(selected)) {
                    (false, _) => marked,
                    (true, Some(entry)) => vec![entry.id.clone()],
                    (true, None) => return Vec::new(),
                };
                self.status = format!("{} {}…", self.tr("Restaurando", "Restoring"), ids.len());
                vec![Effect::RestoreTrash(ids)]
            }
            Items::Files(files, kind) => match Playback::local(files, selected, *kind) {
                Some(playback) => self.play(playback),
                None => Vec::new(),
            },
            Items::Channels(channels) => match channels.get(selected).cloned() {
                Some(c) => self.open_channel_list(c.name, c.url),
                None => Vec::new(),
            },
            Items::Playlists(playlists) if listing.kind == ListKind::MusicLists => match playlists.get(selected) {
                Some(list) => {
                    let (path, title) = (PathBuf::from(&list.id), list.title.clone());
                    let id = self.request(title, Filter::None, true, ListKind::MusicList(path.clone()));
                    vec![Effect::ReadMusicList { id, path }]
                }
                None => Vec::new(),
            },
            Items::Playlists(playlists) => match playlists.get(selected).cloned() {
                Some(p) => self.open_playlist(p),
                None => Vec::new(),
            },
            Items::Results(hits) => match hits.get(selected).cloned() {
                Some(Hit::Video(video)) => self.play(Playback::youtube(video)),
                Some(Hit::Channel(c)) => self.open_channel_list(c.name, c.url),
                Some(Hit::Playlist(p)) => self.open_playlist(p),
                None => Vec::new(),
            },
            Items::Profiles(profiles) => match profiles.get(selected).cloned() {
                Some(spec) => {
                    self.config.session.asked = true;
                    let mut effects =
                        vec![Effect::SaveSetting { table: "session", key: "asked", value: SettingValue::Bool(true) }];
                    self.status = if spec.is_empty() {
                        self.tr("Cerrando sesión…", "Logging out…").into()
                    } else {
                        let label = crate::session::label(&spec);
                        let reading = self.tr("Leyendo la sesión de", "Reading the login of");
                        if cfg!(target_os = "linux") && !spec.starts_with("firefox") {
                            // Chromium's cookie key is in the keyring, which may ask to be unlocked.
                            let note = self
                                .tr("puede pedir la contraseña del llavero", "the keyring may ask for its password");
                            format!("{reading} {label}… ({note})")
                        } else {
                            format!("{reading} {label}…")
                        }
                    };
                    effects.extend(self.set_session(spec, String::new()));
                    effects
                }
                None => Vec::new(),
            },
            Items::Downloads(downloads) => match downloads.get(selected).map(|d| &d.state) {
                Some(DownloadState::Done(path)) => {
                    let file = LocalFile {
                        name: path.file_stem().map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                        folder: path.parent().map_or_else(String::new, |p| p.display().to_string()),
                        size: std::fs::metadata(path).map_or(0, |m| m.len()),
                        path: path.clone(),
                    };
                    Playback::local(&[file], 0, MediaKind::Video).map(|p| self.play(p)).unwrap_or_default()
                }
                _ => Vec::new(),
            },
            Items::Settings => {
                if let Some(group) = SettingsGroup::ALL.get(selected) {
                    let title = group.label(self.lang()).to_owned();
                    self.stack.push(Listing::new(title, Items::SettingsGroup(*group), ListKind::Settings));
                }
                Vec::new()
            }
            Items::SettingsGroup(group) => match group.settings().get(selected) {
                Some(setting) => self.change_setting(*setting),
                None => Vec::new(),
            },
            Items::About => Vec::new(),
            // Check again, after installing something.
            Items::System => vec![Effect::CheckSystem],
        }
    }

    /// What a menu entry opens: the sub-tab in use if it is one of its own.
    pub fn entry(&self, hub: Hub) -> Section {
        self.opened.filter(|s| s.hub() == Some(hub)).unwrap_or(hub.sections()[0])
    }

    /// The highlighted sub-tab, when the sub-tabs are shown: on Inicio, not
    /// inside a channel or a playlist.
    pub fn sub_tab(&self) -> Option<Section> {
        if self.active != 0 || self.stack.len() > 1 {
            return None;
        }
        let section = match self.prompt {
            Some(Prompt::Videos { .. }) => Section::BuscarVideos,
            Some(Prompt::Channels) => Section::BuscarCanales,
            Some(Prompt::Everything) => Section::BuscarTodo,
            Some(Prompt::Playlists) => Section::BuscarListas,
            Some(_) => return None,
            None => self.opened?,
        };
        section.hub().map(|_| section)
    }

    /// `←` / `→`: the sub-tab beside this one. Without sub-tabs, `←` goes back.
    /// The next tab round the ring (the list is 0), without the music's, which has no page.
    pub(super) fn step_tab(&mut self, delta: isize) {
        let count = self.tabs.len() as isize + 1;
        for _ in 0..count {
            self.active = (self.active as isize + delta).rem_euclid(count) as usize;
            if self.active == 0 || self.active_tab().is_some_and(|t| Some(t.id) != self.music) {
                return;
            }
        }
    }

    pub(super) fn switch_sub_tab(&mut self, delta: isize) -> Vec<Effect> {
        // Typing: the arrows switch only an empty search, and never close a box.
        if self.prompt.is_some() && (self.sub_tab().is_none() || !self.query.is_empty()) {
            return Vec::new();
        }
        // Inside a channel they go round its pages (`Esc` leaves).
        if self.active == 0
            && self.focus == Focus::List
            && let Some(Listing { kind: ListKind::Channel(channel), channel_tab, .. }) = self.stack.last()
        {
            let at = ChannelTab::ALL.iter().position(|t| t == channel_tab).unwrap_or(0);
            let to = (at as isize + delta).rem_euclid(ChannelTab::ALL.len() as isize) as usize;
            let channel = channel.clone();
            return self.open_channel_tab(channel, ChannelTab::ALL[to]);
        }
        let Some((current, hub)) = self.sub_tab().and_then(|s| Some((s, s.hub()?))) else {
            if delta < 0 {
                self.back();
            }
            return Vec::new();
        };
        let sections = hub.sections();
        let at = sections.iter().position(|s| *s == current).unwrap_or(0);
        // The bar goes round: past the last sub-tab are the tabs open, and back.
        let open: Vec<usize> =
            self.tabs.iter().enumerate().filter(|(_, t)| Some(t.id) != self.music).map(|(i, _)| i + 1).collect();
        if self.active == 0 && !open.is_empty() {
            if delta > 0 && at == sections.len() - 1 {
                return self.apply(Action::GoTab(open[0]));
            }
            if delta < 0 && at == 0 {
                return self.apply(Action::GoTab(open[open.len() - 1]));
            }
        }
        let next = sections[(at as isize + delta).rem_euclid(sections.len() as isize) as usize];
        self.apply(Action::OpenSection(next.index()))
    }

    pub(super) fn open_section(&mut self, section: Section) -> Vec<Effect> {
        self.opened = Some(section);
        let title = section.label(self.lang()).to_owned();
        match section {
            // YouTube's home feed, only my channels; "Descubrir canales" has the rest.
            Section::Inicio | Section::MisListas if !self.logged_in() => {
                let hint = self
                    .tr("Sin sesión: elegí un navegador en Configuración", "Not logged in: pick a browser in Settings");
                self.status = hint.into();
                Vec::new()
            }
            Section::Inicio if self.home_is_fresh() => {
                let Some((_, mut listing)) = self.home_cache.clone() else { return Vec::new() };
                filter_watched(&mut listing, &self.watched, self.show_watched);
                self.pending = None;
                self.loading = None;
                self.status = format!("{} · {}", listing.title, listing.items.len());
                self.show(listing);
                Vec::new()
            }
            Section::Inicio => {
                let filter = if self.config.ui.home_all { Filter::None } else { Filter::Mine };
                let mut effects = self.load_feed(Source::Recommended, title, filter);
                if let Some(pending) = &mut self.pending {
                    pending.home = true;
                }
                // As many as for my channels only, so "all" is never shorter.
                for effect in &mut effects {
                    if let Effect::Load { limit, .. } = effect {
                        *limit = FILTERED_LIMIT;
                    }
                }
                effects
            }
            Section::Descubrir => self.discover(),
            Section::ParaVos => self.up_next(title),
            Section::DescubrirCanales => self.load_feed(Source::Recommended, title, Filter::NotMine),
            Section::Suscripciones if self.uses_local_channels() => {
                let source = Source::LocalSubscriptions(self.local_channels.clone());
                self.load_feed(source, title, Filter::None)
            }
            Section::Canales if self.uses_local_channels() => {
                let items = Items::Channels(self.local_channels.clone());
                self.show(Listing::new(title, items, ListKind::MyChannels));
                Vec::new()
            }
            Section::Suscripciones => {
                self.fresh_shown = self.fresh.drain(..).map(|v| v.id).collect();
                self.load_feed(Source::Subscriptions, title, Filter::None)
            }
            Section::Canales => self.load(Source::MyChannels, title, Filter::None, false, ListKind::MyChannels),
            Section::MisListas => self.load(Source::MyPlaylists, title, Filter::None, false, ListKind::Plain),
            Section::VerDespues => {
                let items = Items::Videos(self.later.clone());
                self.show(Listing::new(title, items, ListKind::Later));
                Vec::new()
            }
            Section::Cola => {
                let items = Items::Videos(self.queue.clone());
                self.show(Listing::new(title, items, ListKind::Queue));
                Vec::new()
            }
            Section::Historial => {
                let items = Items::Videos(self.history_entries().into_iter().map(|e| e.video).collect());
                let mut listing = Listing::new(title, items, ListKind::History);
                let effects = if self.logged_in() {
                    let id = self.next_request;
                    self.next_request += 1;
                    listing.more = Some(id);
                    self.status = self.tr("Trayendo tu historial de YouTube…", "Fetching your YouTube history…").into();
                    vec![Effect::YoutubeHistory { id, next: None }]
                } else {
                    if self.history.is_empty() {
                        self.status =
                            self.tr("Todavía no viste nada en tubetui", "Nothing watched in tubetui yet").into();
                    }
                    Vec::new()
                };
                self.show(listing);
                effects
            }
            Section::BuscarVideos => {
                self.search_videos();
                Vec::new()
            }
            Section::BuscarCanales => {
                self.start_prompt(Prompt::Channels, String::new());
                Vec::new()
            }
            Section::BuscarTodo => {
                self.start_prompt(Prompt::Everything, String::new());
                Vec::new()
            }
            Section::BuscarListas => {
                self.start_prompt(Prompt::Playlists, String::new());
                Vec::new()
            }
            Section::ListasMusica => {
                let id = self.request(title, Filter::None, false, ListKind::MusicLists);
                vec![Effect::ListMusicLists { id }]
            }
            Section::Papelera => {
                let id = self.request(title, Filter::None, false, ListKind::Plain);
                vec![Effect::ListTrash { id }]
            }
            Section::P2pDownloads => {
                let id = self.request(title, Filter::None, false, ListKind::Plain);
                vec![Effect::ListAmule { id }]
            }
            Section::P2pSearch => {
                let found = self.amule_tabs.get(self.amule_tab_at).map(|t| t.found.clone()).unwrap_or_default();
                self.show(Listing::new(title, Items::AmuleSearch(found), ListKind::Plain));
                self.status = self.tr("/: buscar · t: dónde buscar", "/: search · t: where to look").into();
                Vec::new()
            }
            Section::P2pDone => {
                let id = self.request(title, Filter::None, false, ListKind::Plain);
                vec![Effect::ListAmuleDone { id }]
            }
            Section::P2pServers => {
                let id = self.request(title, Filter::None, false, ListKind::Plain);
                vec![Effect::ListAmuleServers { id }]
            }
            Section::P2pSettings => {
                self.show(Listing::new(title, Items::AmuleSettings(None), ListKind::Plain));
                self.status.clear();
                vec![Effect::AmuleOverview]
            }
            Section::Descargas => {
                let items = Items::Downloads(self.downloads.clone());
                self.show(Listing::new(title, items, ListKind::Downloads));
                if self.downloads.is_empty() {
                    self.status = self
                        .tr(
                            "Sin descargas: d descarga el video elegido",
                            "No downloads: d downloads the selected video",
                        )
                        .into();
                }
                Vec::new()
            }
            Section::MisVideos => self.scan_media(title, MediaKind::Video),
            Section::MiMusica => self.scan_media(title, MediaKind::Music),
            Section::Configuracion => {
                self.show(Listing::new(title, Items::Settings, ListKind::Settings));
                Vec::new()
            }
            Section::AcercaDe => {
                self.show(Listing::new(title, Items::About, ListKind::Plain));
                Vec::new()
            }
            Section::Salir => self.apply(Action::Quit),
        }
    }

    pub(super) fn back(&mut self) {
        if let Some(prompt) = self.prompt.take() {
            if prompt == Prompt::Filter {
                self.apply_filter("");
            }
            return;
        }
        if self.focus == Focus::List && self.listing().is_some_and(|l| !l.filter.is_empty()) {
            // The filter goes first; the next Esc leaves the list.
            self.apply_filter("");
            return;
        }
        if self.fullscreen {
            self.fullscreen = false;
            return;
        }
        if self.focus == Focus::List {
            if self.stack.len() > 1 {
                self.stack.pop();
            } else if self.sidebar {
                self.focus = Focus::Menu;
            }
        }
    }

    pub(super) fn open_playlist(&mut self, playlist: crate::domain::Playlist) -> Vec<Effect> {
        let title = playlist.name(self.lang()).to_owned();
        // "Liked videos" is changed by liking, not by editing the list.
        let kind = match self.my_playlists_shown() && playlist.id != "LL" {
            true => ListKind::MyPlaylist(playlist.id.clone()),
            false => ListKind::Plain,
        };
        let effects = self.load(Source::Playlist(playlist.id), title, Filter::None, true, kind);
        if let Some(pending) = &mut self.pending {
            pending.keep_shorts = true;
        }
        effects
    }

    /// Another page of the channel on screen (Videos, Shorts, Live, Playlists).
    pub(super) fn open_channel_tab(&mut self, channel: ChannelRef, tab: ChannelTab) -> Vec<Effect> {
        self.open_channel_tab_as(channel, tab, ChannelOrder::Latest)
    }

    /// The same, in the order YouTube offers (`o`): popular and oldest are asked to InnerTube.
    pub(super) fn open_channel_tab_as(&mut self, channel: ChannelRef, tab: ChannelTab, order: ChannelOrder) -> Vec<Effect> {
        let url = channel.url.clone();
        let source = match (tab, order) {
            (ChannelTab::Videos, ChannelOrder::Latest) => Source::Channel(url),
            (tab, ChannelOrder::Latest) | (tab @ ChannelTab::Playlists, _) => Source::ChannelTab { url, tab },
            _ => Source::ChannelSorted { url, tab, order },
        };
        let name = channel.name.clone();
        let effects = self.load(source, name, Filter::None, false, ListKind::Channel(channel));
        if let Some(pending) = &mut self.pending {
            pending.tab = Some(tab);
            pending.order = order;
        }
        effects
    }

    pub(super) fn open_channel(&mut self) -> Vec<Effect> {
        match self.selected_channel() {
            Some((_, name, Some(url))) => {
                self.active = 0;
                self.open_channel_list(name, url)
            }
            _ => {
                if self.selected_video().is_some() {
                    self.status = self.tr("Este video no tiene canal", "This video has no channel").into();
                }
                Vec::new()
            }
        }
    }

    pub(super) fn open_channel_list(&mut self, name: String, url: String) -> Vec<Effect> {
        let kind = ListKind::Channel(ChannelRef { name: name.clone(), url: url.clone() });
        self.load(Source::Channel(url), name, Filter::None, true, kind)
    }
}
