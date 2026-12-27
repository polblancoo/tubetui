//! Runs the effects the state asks for.

use super::*;

impl Runtime {
    pub(crate) fn perform(&mut self, effect: Effect, terminal: &mut DefaultTerminal) -> anyhow::Result<()> {
        match effect {
            Effect::Load { id, source, limit } => {
                let cookies = self.cookies.clone();
                let reread = self.browser_spec().filter(|_| source.needs_login());
                let lang = self.state.lang();
                let writes = self.history_sync.epoch.clone();
                self.background(move || {
                    let mut result = youtube::fetch(&source, limit, cookies.as_deref());
                    // The browser renews the login, so our copy can go stale before a day:
                    // read the browser again once.
                    if let (Some(spec), Some(path)) = (&reread, &cookies)
                        && youtube::looks_logged_out(&result)
                        && session::refresh_cookies(spec, path, true, lang, &writes).is_ok()
                    {
                        result = youtube::fetch(&source, limit, Some(path));
                    }
                    Action::Loaded(id, result.map_err(|e| e.to_string()))
                });
            }
            Effect::Search { id, query, next } => {
                let invidious = self.state.config.search.invidious.clone();
                self.background(move || {
                    let found = youtube::search_through(&invidious, &query, next.as_deref());
                    Action::Page(id, found.map_err(|e| e.to_string()))
                });
            }
            Effect::CheckSystem => {
                self.background(|| {
                    let (manager, checks) = tubetui::doctor::run();
                    Action::SystemChecked(manager, checks)
                });
            }
            Effect::SyncYoutubeHistory { video, generation } => {
                if let Some(source) = self.cookies.clone()
                    && self
                        .history_sync
                        .start(video, generation, self.feedback, self.tx.clone(), move |snapshot, id, cancelled| {
                            // Managed replacements revoke the permit under the launch
                            // lock. Also detect changes made outside TubeTUI.
                            if std::fs::read(&source)? != std::fs::read(snapshot)? {
                                return Err(std::io::ErrorKind::Interrupted.into());
                            }
                            youtube::mark_watched(snapshot, id, cancelled)
                        })
                        .is_err()
                {
                    self.state.update(Action::HistorySyncDone { failed: true });
                }
            }
            Effect::LoadHistory => {
                if let Some(cookies) = self.cookies.clone() {
                    let (reread, lang) = (self.browser_spec(), self.state.lang());
                    let writes = self.history_sync.epoch.clone();
                    // Without it only the local history hides videos.
                    self.background(move || {
                        let mut ids = youtube::watch_history(&cookies);
                        if let (Err(youtube::YoutubeError::NoSession), Some(spec)) = (&ids, &reread)
                            && session::refresh_cookies(spec, &cookies, true, lang, &writes).is_ok()
                        {
                            ids = youtube::watch_history(&cookies);
                        }
                        Action::HistoryLoaded(ids.unwrap_or_default())
                    });
                }
            }
            Effect::YoutubeHistory { id, next } => {
                let Some(cookies) = self.cookies.clone() else {
                    if self.session_pending {
                        self.waiting_history.push(Effect::YoutubeHistory { id, next });
                        return Ok(());
                    }
                    let error = self.tr(
                        "Sin sesión de YouTube: entrá a YouTube en el navegador o elegí otro en Configuración",
                        "Not logged in to YouTube: log in in the browser or pick another one in Settings",
                    );
                    self.send(Action::YoutubeHistory(id, Err(error.into())));
                    return Ok(());
                };
                let (reread, lang) = (self.browser_spec(), self.state.lang());
                let writes = self.history_sync.epoch.clone();
                self.background(move || {
                    let mut page = youtube::history(&cookies, next.as_deref());
                    // The browser renews the login, so our copy can go stale: read it again once.
                    if let (Err(youtube::YoutubeError::NoSession), Some(spec)) = (&page, &reread)
                        && session::refresh_cookies(spec, &cookies, true, lang, &writes).is_ok()
                    {
                        page = youtube::history(&cookies, next.as_deref());
                    }
                    Action::YoutubeHistory(id, page.map_err(|e| e.to_string()))
                });
            }
            Effect::SaveWatched(id) => {
                if let Err(e) = store::add_watched(&self.paths.watched, &id) {
                    dbg(|| format!("watched.txt: {e}"));
                }
            }
            Effect::SaveSummary { title, text } => {
                let dir = self.download_dir();
                let lang = self.state.lang();
                self.background(move || {
                    Action::Status(match tubetui::ai::save_markdown(&dir, &title, &text) {
                        Ok(path) => format!("✨ {} {}", lang.pick("Resumen guardado en", "Summary saved to"), path.display()),
                        Err(e) => format!("✨ {}: {e}", lang.pick("No se pudo guardar", "Could not save")),
                    })
                });
            }
            Effect::MusicListNames => {
                let dir = self.paths.playlists.clone();
                self.background(move || {
                    Action::MusicListNames(
                        tubetui::playlists::all(&dir).into_iter().map(|l| (l.name, l.count)).collect(),
                    )
                });
            }
            Effect::ListMusicLists { id } => {
                let (dir, lang) = (self.paths.playlists.clone(), self.state.lang());
                self.background(move || {
                    let lists = tubetui::playlists::all(&dir)
                        .into_iter()
                        .map(|l| tubetui::domain::Playlist {
                            id: l.path.display().to_string(),
                            title: l.name,
                            count: Some(format!("{} {}", l.count, lang.pick("canciones", "songs"))),
                            thumbnail: None,
                        })
                        .collect();
                    Action::Loaded(id, Ok(Items::Playlists(lists)))
                });
            }
            Effect::ReadMusicList { id, path } => {
                self.background(move || {
                    let files = tubetui::playlists::read(&path)
                        .iter()
                        .filter_map(|song| tubetui::media::local_file(song))
                        .collect();
                    Action::Loaded(id, Ok(Items::Files(files, tubetui::media::MediaKind::Music)))
                });
            }
            Effect::AddToMusicList { name, files } => {
                let (dir, lang) = (self.paths.playlists.clone(), self.state.lang());
                self.background(move || {
                    Action::MusicListChanged(match tubetui::playlists::add(&dir, &name, &files) {
                        Ok(total) => Ok(format!(
                            "{} {} · {total} {}",
                            lang.pick("Añadido a", "Added to"),
                            tubetui::playlists::clean_name(&name),
                            lang.pick("canciones en la lista", "songs in the playlist")
                        )),
                        Err(e) => Err(e.to_string()),
                    })
                });
            }
            Effect::RemoveFromMusicList { path, file } => {
                let lang = self.state.lang();
                self.background(move || {
                    Action::MusicListChanged(
                        tubetui::playlists::remove(&path, &file)
                            .map(|()| lang.pick("Quitada de la lista (el archivo queda)", "Taken off the list (the file stays)").to_owned())
                            .map_err(|e| e.to_string()),
                    )
                });
            }
            Effect::DeleteMusicList(path) => {
                let lang = self.state.lang();
                self.background(move || {
                    Action::MusicListChanged(
                        std::fs::remove_file(&path)
                            .map(|()| lang.pick("Lista borrada (las canciones quedan)", "Playlist deleted (the songs stay)").to_owned())
                            .map_err(|e| e.to_string()),
                    )
                });
            }
            Effect::ListTrash { id } => {
                let file = self.paths.trashed.clone();
                let whole = self.state.config.ui.whole_trash;
                self.background(move || {
                    let known = store::load_trashed(&file);
                    Action::Loaded(id, tubetui::trashbin::list((!whole).then_some(&known)).map(Items::Trash))
                });
            }
            Effect::ListAmule { id } => {
                let config = self.state.config.amule.clone();
                self.amule_next = Instant::now() + AMULE_POLL;
                let (tx, lang) = (self.tx.clone(), self.state.lang());
                self.background(move || {
                    match tubetui::amule::list(&config) {
                        Ok(downloads) => {
                            let _ = tx.send(Action::AmuleHelp(Vec::new()));
                            Action::Loaded(id, Ok(Items::Amule(downloads)))
                        }
                        // Not there: the list opens empty, with how to get aMule going, and the reason.
                        Err(error) => {
                            let _ = tx.send(Action::AmuleHelp(tubetui::amule::setup_help(lang)));
                            let _ = tx.send(Action::Loaded(id, Ok(Items::Amule(Vec::new()))));
                            Action::AmuleChanged(Err(error))
                        }
                    }
                });
            }
            Effect::ListAmuleDone { id } => {
                let config = self.state.config.amule.clone();
                self.background(move || match tubetui::amule::finished_files(&config) {
                    Ok(files) => Action::Loaded(id, Ok(Items::AmuleDone(files))),
                    Err(error) => Action::Loaded(id, Err(error)),
                });
            }
            Effect::ListAmuleServers { id } => {
                let config = self.state.config.amule.clone();
                self.amule_next = Instant::now() + AMULE_POLL;
                let (tx, lang) = (self.tx.clone(), self.state.lang());
                self.background(move || match tubetui::amule::servers(&config) {
                    Ok((servers, on)) => {
                        let _ = tx.send(Action::AmuleHelp(Vec::new()));
                        Action::Loaded(id, Ok(Items::AmuleServers(servers, on)))
                    }
                    Err(error) => {
                        let _ = tx.send(Action::AmuleHelp(tubetui::amule::setup_help(lang)));
                        let _ = tx.send(Action::Loaded(id, Ok(Items::AmuleServers(Vec::new(), None))));
                        Action::AmuleChanged(Err(error))
                    }
                });
            }
            Effect::ReadAmuleServers => {
                let config = self.state.config.amule.clone();
                self.background(move || Action::AmuleServersRead(tubetui::amule::servers(&config)));
            }
            Effect::AmuleServerOp(op) => {
                let (config, lang) = (self.state.config.amule.clone(), self.state.lang());
                self.background(move || Action::AmuleChanged(tubetui::amule::server_op(&config, lang, op)));
            }
            Effect::PollAmule => {
                let config = self.state.config.amule.clone();
                self.background(move || Action::AmulePolled(tubetui::amule::poll(&config)));
            }
            Effect::AmuleDo { op, hashes } => {
                use tubetui::amule::Op;
                let (config, lang) = (self.state.config.amule.clone(), self.state.lang());
                self.background(move || {
                    Action::AmuleChanged(tubetui::amule::act(&config, op, &hashes).map(|_| {
                        match op {
                            Op::Pause => lang.pick("descarga pausada", "download paused"),
                            Op::Resume => lang.pick("descarga reanudada", "download resumed"),
                            Op::Cancel => lang.pick("descarga cancelada", "download cancelled"),
                        }
                        .to_owned()
                    }))
                });
            }
            Effect::AmuleAdd(link) => {
                let (config, lang) = (self.state.config.amule.clone(), self.state.lang());
                self.background(move || {
                    Action::AmuleChanged(tubetui::amule::add_link(&config, &link).map(|said| {
                        if said.trim().is_empty() { lang.pick("link añadido a aMule", "link added to aMule").to_owned() } else { said }
                    }))
                });
            }
            Effect::AmuleSearch { text, kind } => {
                let config = self.state.config.amule.clone();
                self.background(move || Action::AmuleSearched(tubetui::amule::search(&config, &text, kind)));
            }
            Effect::AmuleGet(hash) => {
                let (config, lang) = (self.state.config.amule.clone(), self.state.lang());
                self.background(move || {
                    Action::AmuleChanged(
                        tubetui::amule::download_result(&config, &hash)
                            .map(|_| lang.pick("descarga pedida: está en la solapa Descargas", "download asked for: it is in the Downloads tab").to_owned()),
                    )
                });
            }
            Effect::AmuleOverview => {
                let config = self.state.config.amule.clone();
                let (tx, lang) = (self.tx.clone(), self.state.lang());
                self.background(move || {
                    let overview = tubetui::amule::overview(&config);
                    let help = if overview.is_err() { tubetui::amule::setup_help(lang) } else { Vec::new() };
                    let _ = tx.send(Action::AmuleHelp(help));
                    Action::AmuleOverview(overview)
                });
            }
            Effect::AmuleFolders => {
                let (config, lang) = (self.state.config.amule.clone(), self.state.lang());
                self.background(move || {
                    Action::AmuleChanged(
                        tubetui::amule::send_folders(&config).map(|_| lang.pick("carpetas guardadas y enviadas a aMule", "folders saved and sent to aMule").to_owned()),
                    )
                });
            }
            Effect::AmuleNetworks(connect) => {
                let (config, lang) = (self.state.config.amule.clone(), self.state.lang());
                self.background(move || {
                    Action::AmuleChanged(tubetui::amule::networks(&config, connect).map(|_| {
                        if connect { lang.pick("conectando aMule a las redes…", "connecting aMule to the networks…") } else { lang.pick("aMule desconectado de las redes", "aMule disconnected from the networks") }
                            .to_owned()
                    }))
                });
            }
            Effect::AmuleBoot(enable) => {
                let lang = self.state.lang();
                self.background(move || Action::AmuleBootDone { enable, result: tubetui::amule::set_boot(lang, enable) });
            }
            Effect::AmuleSetup => {
                let (lang, config) = (self.state.lang(), self.state.config.amule.clone());
                self.background(move || Action::AmuleSetupDone(tubetui::amule::setup_managed(lang, &config)));
            }
            Effect::AmulePlay(name) => {
                let config = self.state.config.amule.clone();
                self.background(move || Action::AmuleFile(tubetui::amule::finished_path(&config, &name)));
            }
            Effect::AmuleClear => {
                let (config, lang) = (self.state.config.amule.clone(), self.state.lang());
                self.background(move || {
                    Action::AmuleChanged(
                        tubetui::amule::clear_completed(&config).map(|_| lang.pick("terminadas quitadas de la lista", "finished ones taken off the list").to_owned()),
                    )
                });
            }
            Effect::RestoreTrash(ids) => {
                let lang = self.state.lang();
                let file = self.paths.trashed.clone();
                self.background(move || {
                    let done = tubetui::trashbin::restore(&ids);
                    if done.is_ok() {
                        let _ = store::update_trashed(&file, &[], &ids);
                    }
                    Action::TrashChanged(done.map(|n| {
                        format!("{n} {}", lang.pick("restaurado(s) a su lugar", "put back where they were"))
                    }))
                });
            }
            Effect::PurgeTrash(ids) => {
                let lang = self.state.lang();
                let file = self.paths.trashed.clone();
                self.background(move || {
                    let done = tubetui::trashbin::purge(&ids);
                    if done.is_ok() {
                        let _ = store::update_trashed(&file, &[], &ids);
                    }
                    Action::TrashChanged(done.map(|n| {
                        format!("{n} {}", lang.pick("borrado(s) para siempre: ya liberaron el disco", "deleted for good: the disk is free"))
                    }))
                });
            }
            Effect::Trash(paths) => {
                let file = self.paths.trashed.clone();
                self.background(move || {
                    let done = tubetui::trashbin::delete(&paths);
                    if let Ok(ids) = &done {
                        let _ = store::update_trashed(&file, ids, &[]);
                    }
                    Action::Trashed(done.map(|_| paths))
                });
            }
            Effect::MoveFiles { files, dir } => {
                let (home, lang) = (directories::BaseDirs::new().map(|d| d.home_dir().to_owned()), self.state.lang());
                self.background(move || Action::Relocated(relocate::move_to(&files, &dir, home.as_deref(), lang)));
            }
            Effect::RenameFile { from, name } => {
                let lang = self.state.lang();
                self.background(move || Action::Relocated(relocate::rename(&from, &name, lang)));
            }
            Effect::Comments { tab, token } => {
                let hl = self.state.lang().as_str();
                self.background(move || {
                    Action::CommentsLoaded(tab, youtube::comments(&token, hl).map_err(|e| e.to_string()))
                });
            }
            Effect::Summarize { tab, title, transcript, ai, language } => {
                self.background(move || {
                    Action::SummaryReady(tab, tubetui::ai::summarize(&ai, &title, &transcript, language))
                });
            }
            Effect::Transcript { tab, video, langs } => {
                self.background(move || {
                    let langs: Vec<&str> = langs.iter().map(String::as_str).collect();
                    Action::TranscriptLoaded(tab, youtube::transcript(&video, &langs).map_err(|e| e.to_string()))
                });
            }
            Effect::Segments { tab, video } => {
                // Without them the video just plays whole.
                self.background(move || {
                    Action::SegmentsLoaded(tab, tubetui::sponsorblock::fetch(&video).unwrap_or_default())
                });
            }
            Effect::Watch { tab, video } => {
                let cookies = self.cookies.clone();
                self.background(move || {
                    Action::Watched(tab, youtube::watch(&video, cookies.as_deref()).map_err(|e| e.to_string()))
                });
            }
            Effect::Rate { video, title, rating } => {
                let cookies = self.cookies.clone();
                self.background(move || {
                    let result = match cookies {
                        Some(cookies) => youtube::rate(&cookies, &video, rating).map_err(|e| e.to_string()),
                        None => Err(youtube::YoutubeError::NoSession.to_string()),
                    };
                    Action::Rated { video, title, rating, result }
                });
            }
            Effect::EditPlaylist { playlist, video, title, add } => {
                let cookies = self.cookies.clone();
                self.background(move || {
                    let result = match cookies {
                        Some(cookies) => youtube::edit_playlist(&cookies, &playlist, &video, add).map_err(|e| e.to_string()),
                        None => Err(youtube::YoutubeError::NoSession.to_string()),
                    };
                    Action::PlaylistEdited { playlist, video, title, added: add, result }
                });
            }
            Effect::DeletePlaylist { id, title } => {
                let cookies = self.cookies.clone();
                self.background(move || {
                    let result = match cookies {
                        Some(cookies) => youtube::delete_playlist(&cookies, &id).map_err(|e| e.to_string()),
                        None => Err(youtube::YoutubeError::NoSession.to_string()),
                    };
                    Action::PlaylistDeleted { id, title, result }
                });
            }
            Effect::ScanBrowsers { id } => {
                let home = directories::BaseDirs::new().map(|d| d.home_dir().to_owned()).unwrap_or_default();
                let mut found =
                    session::scan_browsers_used(&home, &session::resolve_keyring(&self.state.config.session.keyring));
                // The one in use first.
                found.sort_by_key(|(_, used)| std::cmp::Reverse(*used));
                let used = found.iter().filter_map(|(spec, at)| Some((spec.clone(), (*at)?))).collect();
                self.send(Action::BrowsersUsed(used));
                let mut profiles: Vec<String> = found.into_iter().map(|(spec, _)| spec).collect();
                profiles.push(String::new()); // "Sin sesión"
                self.send(Action::Loaded(id, Ok(Items::Profiles(profiles))));
            }
            Effect::ScanMedia { id, kind } => {
                let roots = self.media_dirs(kind);
                self.background(move || {
                    let files = media::scan(&roots, kind);
                    Action::Loaded(id, Ok(Items::Files(files, kind)))
                });
            }
            Effect::StartSession { force } => {
                self.session_pending = true;
                self.session_generation += 1;
                self.history_sync.epoch.set_source(None);
                self.history_sync.snapshot = None;
                self.start_session(force);
            }
            Effect::SaveSetting { table, key, value } => {
                let Some(path) = &self.config_path else { return Ok(()) };
                let result = match value {
                    SettingValue::Text(text) => config::set_value(path, table, key, text),
                    SettingValue::Number(number) => config::set_value(path, table, key, number),
                    SettingValue::Bool(flag) => config::set_value(path, table, key, flag),
                    SettingValue::List(items) => {
                        config::set_value(path, table, key, items.into_iter().collect::<toml_edit::Array>())
                    }
                };
                if let Err(e) = result {
                    self.send(Action::Status(e.to_string()));
                }
            }
            Effect::ImportCookies(path) => {
                let dest = self.paths.cache.join("cookies-imported.txt");
                // The destination may already be the active source. Revoke
                // before touching it, even if writing the replacement fails.
                self.history_sync.invalidate();
                let imported = import_cookies(&expand_home(&path), &dest, self.state.lang());
                if imported.is_ok() {
                    self.session_pending = true;
                    self.session_generation += 1;
                }
                self.send(Action::CookiesImported(imported));
            }
            Effect::EditConfig => self.edit_config(terminal)?,
            Effect::SaveHistory(history) => {
                if let Err(e) = store::save_history(&self.paths.history, &history) {
                    dbg(|| format!("history.json: {e}"));
                }
            }
            Effect::SaveLater(videos) => {
                if let Err(e) = store::save_later(&self.paths.later, &videos) {
                    let failed = self.tr("No se pudo guardar Ver después", "Could not save Watch later");
                    self.send(Action::Status(format!("{failed}: {e}")));
                }
            }
            Effect::LoadSubs => {
                if !self.session_pending {
                    let generation = self.session_generation;
                    let cookies = self.cookies.clone();
                    self.background(move || {
                        let subs = cookies
                            .as_deref()
                            .ok_or(youtube::YoutubeError::NoSession)
                            .and_then(youtube::subscribed_channels)
                            .map_err(|e| e.to_string());
                        Action::SubscriptionsRefreshed { generation, subs }
                    });
                }
            }
            Effect::SaveSubs(subs) => {
                // Cache of YouTube's; a failure just means reading them again.
                if self.state.logged_in() {
                    let _ = store::save_subs(&self.paths.subs, &subs);
                }
            }
            Effect::SaveGroups(groups) => {
                if let Err(e) = store::save_groups(&self.paths.groups, &groups) {
                    self.send(Action::Status(format!("{}: {e}", self.paths.groups.display())));
                }
            }
            Effect::SaveLocalChannels(channels) => {
                if let Err(e) = store::save_channels(&self.paths.channels, &channels) {
                    self.send(Action::Status(format!("{}: {e}", self.paths.channels.display())));
                }
            }
            Effect::Subscribe { channel_id, name, subscribe } => {
                let cookies = self.cookies.clone();
                self.background(move || {
                    let result = match cookies {
                        Some(cookies) => {
                            youtube::set_subscription(&cookies, &channel_id, subscribe).map_err(|e| e.to_string())
                        }
                        None => Err(youtube::YoutubeError::NoSession.to_string()),
                    };
                    Action::SubscriptionDone { channel_id, name, result }
                });
            }
            Effect::ClipPoint(tab) => {
                let point = self.players.get(&tab).and_then(|p| p.info().position).filter(|p| p.is_finite() && *p >= 0.0);
                self.send(Action::ClipPoint(tab, point.map(|p| p as u32)));
            }
            Effect::CopyLink(tab) => {
                let video = self.state.tabs.iter().find(|t| t.id == tab).and_then(|t| t.playback.video.as_ref());
                let position = self.players.get(&tab).and_then(|p| p.info().position).unwrap_or(0.0);
                if let Some(video) = video {
                    let link = youtube::link_at(&video.id, position.max(0.0) as u32);
                    let copied = copy_to_clipboard(&link);
                    let note = self.state.lang().pick("Link copiado", "Link copied");
                    let note = if copied { format!("📋 {note}: {link}") } else { format!("🔗 {link}") };
                    self.send(Action::Status(note));
                }
            }
            Effect::CopyText(link) => {
                let note = self.state.lang().pick("Link copiado", "Link copied");
                let note = if copy_to_clipboard(&link) { format!("📋 {note}: {link}") } else { format!("🔗 {link}") };
                self.send(Action::Status(note));
            }
            Effect::OriginalHeight(video) => {
                let cookies = self.cookies.clone();
                self.background(move || {
                    let copy = cookies.and_then(|c| session::JarCopy::new(&c).ok());
                    // `bv*`: the best picture there is, whatever the quality set.
                    let size = youtube::size(&video.url(), "bv*", copy.as_ref().map(session::JarCopy::path));
                    let height = size.map_err(|e| e.to_string()).and_then(|s| s.height.ok_or_else(|| "unknown".into()));
                    Action::Original(video.id, height)
                });
            }
            Effect::Download { id, video, clip, quality } => {
                let dir = self.download_dir();
                // Hidden, so Mis videos does not list it.
                let temp = dir.join(format!(".tubetui-{}-{id}", std::process::id()));
                let player = &self.state.config.player;
                let (format, sort) = match quality {
                    None => player::download_format(player),
                    Some(DownloadQuality::Up(height)) => {
                        player::download_format(&PlayerConfig { max_height: height, ..player.clone() })
                    }
                    Some(DownloadQuality::Audio) => (player::audio_format(player), String::new()),
                };
                let sub_lang = player.sub_lang.clone();
                let cookies = self.cookies.clone();
                let slot = Arc::new(Mutex::new(None));
                self.downloads.insert(id, Arc::clone(&slot));
                let tx = self.tx.clone();
                self.background(move || {
                    let copy = cookies.and_then(|c| session::JarCopy::new(&c).ok());
                    let args = youtube::download_args(
                        &video.url(),
                        &format,
                        Some(sort.as_str()).filter(|s| !s.is_empty()),
                        &sub_lang,
                        &dir,
                        &temp,
                        copy.as_ref().map(session::JarCopy::path),
                    );
                    let args = match clip {
                        Some((start, end)) => youtube::clip_args(args, start, end),
                        None => args,
                    };
                    let mut reported: Option<Instant> = None;
                    let result = youtube::download(&args, &slot, |permille, speed, eta| {
                        if reported.is_none_or(|t| t.elapsed() >= DOWNLOAD_REPORT) || permille == 1000 {
                            reported = Some(Instant::now());
                            let _ = tx.send(Action::DownloadProgress { id, permille, speed, eta });
                        }
                    });
                    // Done, failed or cancelled: the pieces left are of no use.
                    let _ = std::fs::remove_dir_all(&temp);
                    Action::Downloaded { id, result: result.map_err(|e| e.to_string()) }
                });
            }
            Effect::CancelDownload(id) => {
                if let Some(slot) = self.downloads.remove(&id)
                    && let Ok(mut slot) = slot.lock()
                    && let Some(child) = slot.as_mut()
                {
                    let _ = child.kill();
                }
            }
            Effect::Notify(message) => {
                if on_path("notify-send") {
                    // Waited for on its own thread, so it leaves no zombie behind.
                    std::thread::spawn(move || {
                        let _ = std::process::Command::new("notify-send")
                            .args(["--app-name=tubetui", "tubetui", &message])
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .status();
                    });
                }
            }
            Effect::SaveDownloads(downloads) => {
                if let Err(e) = store::save_downloads(&self.paths.downloads, &downloads) {
                    dbg(|| format!("downloads.json: {e}"));
                }
            }
            Effect::Open(id, playback) => {
                if !self.resolve_live(id, &playback) && !self.resolve_fast(id, &playback) {
                    self.open(id, &playback, false, None, terminal.size()?.into());
                }
            }
            Effect::OpenDirect(id, playback) => self.open(id, &playback, false, None, terminal.size()?.into()),
            Effect::OpenFast(id, playback, direct) => {
                self.open(id, &playback, false, direct.as_ref(), terminal.size()?.into())
            }
            Effect::Reopen(id, playback) => self.reopen(id, playback, terminal.size()?.into()),
            Effect::SelfUpdate(version) => {
                let exe = self.exe.clone();
                self.background(move || {
                    let result = tubetui::update::install(&version, &exe);
                    Action::SelfUpdated(result.map(|()| version))
                });
            }
            Effect::Rollback => {
                let exe = self.exe.clone();
                self.background(move || Action::RolledBack(tubetui::update::rollback(&exe)));
            }
            Effect::Close(id) => self.stop(id),
            Effect::Voice(id, url) => {
                if let Some(p) = self.players.get_mut(&id) {
                    p.voice(url.as_deref());
                }
            }
            Effect::Translate { tab, url, lang } => {
                let english = self.state.lang() == Lang::En;
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let result = match tubetui::doctor::find("vot-cli") {
                        Some(vot) => player::translate_voice(&vot, &url, lang, english),
                        None if english => Err("Needs vot-cli: github.com/FOSWLY/vot-cli/releases".into()),
                        None => Err("Falta vot-cli: github.com/FOSWLY/vot-cli/releases".into()),
                    };
                    let _ = tx.send(Action::Translated(tab, lang, result));
                });
            }
            Effect::Command(id, command) => {
                if let PlayerCommand::Fullscreen(on) = command
                    && self.mode().in_pane()
                {
                    player::set_window_fullscreen(on);
                }
                let new_format = matches!(
                    command,
                    PlayerCommand::Language(_)
                        | PlayerCommand::SubLang(_)
                        | PlayerCommand::Quality(_)
                        | PlayerCommand::Codec(_)
                );
                if new_format && self.players.get(&id).is_some_and(Player::is_direct) {
                    // Other streams have to be asked for.
                    if let Some(tab) = self.state.tabs.iter().find(|t| t.id == id) {
                        self.reopen(id, tab.playback.clone(), terminal.size()?.into());
                    }
                } else if let Some(p) = self.players.get_mut(&id) {
                    p.send(command);
                }
            }
        }
        Ok(())
    }
}
