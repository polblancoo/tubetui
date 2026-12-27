//! Background jobs: subscriptions, sizes, the session, the config editor.

use super::*;

impl Runtime {
    /// Checks my channels for new videos now and then, in the background.
    pub(crate) fn poll_subs(&mut self) {
        if Instant::now() < self.next_poll {
            return;
        }
        self.next_poll = Instant::now() + SUBS_POLL;
        let Some(cookies) = self.cookies.clone().filter(|_| self.state.config.ui.notify_new) else { return };
        self.background(move || {
            let result = match youtube::fetch(&youtube::Source::Subscriptions, 30, Some(&cookies)) {
                Ok(Items::Videos(videos)) => Ok(videos),
                Ok(_) => Ok(Vec::new()),
                Err(e) => Err(e.to_string()),
            };
            Action::SubsPolled(result)
        });
    }

    /// Asks yt-dlp what the video looked at weighs, once the selection rests on it.
    pub(crate) fn ask_size(&mut self) {
        if self.sizing {
            return;
        }
        let Some(video) = self.state.size_wanted().cloned() else {
            self.size_wait = None;
            return;
        };
        if !settled(&mut self.size_wait, &video.id) {
            return;
        }
        self.sizing = true;
        let format = player::ytdl_format(&self.state.config.player, Mode::Window);
        let cookies = self.cookies.clone();
        self.background(move || {
            let copy = cookies.and_then(|c| session::JarCopy::new(&c).ok());
            let result = youtube::size(&video.url(), &format, copy.as_ref().map(session::JarCopy::path));
            Action::Sized(video.id, result.map_err(|e| e.to_string()))
        });
    }

    /// Fetches the selected video's details and skips once the selection
    /// rests on it, so playing it feels instant. One fetch at a time.
    pub(crate) fn ask_prefetch(&mut self) {
        if self.prefetch_inflight.is_some() {
            return;
        }
        let Some(video) = self.state.prefetch_wanted().cloned() else {
            self.prefetch_wait = None;
            return;
        };
        if !settled(&mut self.prefetch_wait, &video.id) {
            return;
        }
        self.prefetch_inflight = Some(video.id.clone());
        let cookies = self.cookies.clone();
        let sponsorblock = self.state.config.player.sponsorblock;
        self.background(move || {
            let watch = youtube::watch(&video.id, cookies.as_deref()).map_err(|e| e.to_string());
            let segments = if sponsorblock {
                tubetui::sponsorblock::fetch(&video.id).unwrap_or_default()
            } else {
                Vec::new()
            };
            Action::Prefetched { video: video.id, watch, segments }
        });
    }

    /// Reads the login in `config.session` and my channels in the
    /// background. `force` re-reads both even when the cached copies are fresh.
    /// The `--cookies-from-browser` spec of the login, unless it comes from an
    /// imported `cookies.txt`.
    pub(crate) fn browser_spec(&self) -> Option<String> {
        let session = &self.state.config.session;
        (session.cookies_file.is_empty() && !session.browser.is_empty())
            .then(|| session::with_keyring(&session.browser, &session::resolve_keyring(&session.keyring)))
    }

    pub(crate) fn start_session(&self, force: bool) {
        let session = self.state.config.session.clone();
        let spec = self.browser_spec();
        let lang = self.state.lang();
        let cache = self.paths.cache.clone();
        let subs_cache = self.paths.subs.clone();
        let generation = self.session_generation;
        let writes = self.history_sync.epoch.clone();
        self.background(move || {
            let cookies = if !session.cookies_file.is_empty() {
                PathBuf::from(&session.cookies_file)
            } else if let Some(spec) = &spec {
                let path = session::cookies_path(&cache, spec);
                if let Err(e) = session::refresh_cookies(spec, &path, force, lang, &writes) {
                    return Action::SessionReady { generation, cookies: None, subs: Err(e) };
                }
                path
            } else {
                return Action::SessionReady { generation, cookies: None, subs: Ok(HashSet::new()) };
            };
            let mut subs = if !force && session::is_fresh(&subs_cache, SUBS_MAX_AGE) {
                Ok(store::load_subs(&subs_cache))
            } else {
                youtube::subscribed_channels(&cookies).map_err(|e| e.to_string())
            };
            // No channels from a day-old copy of the login: the browser renewed it.
            if !force
                && let Some(spec) = &spec
                && subs.as_ref().is_ok_and(HashSet::is_empty) | subs.is_err()
                && session::refresh_cookies(spec, &cookies, true, lang, &writes).is_ok()
            {
                subs = youtube::subscribed_channels(&cookies).map_err(|e| e.to_string());
            }
            Action::SessionReady { generation, cookies: Some(cookies), subs }
        });
    }

    /// Opens `config.toml` in `$VISUAL`/`$EDITOR`, then reloads it.
    pub(crate) fn edit_config(&mut self, terminal: &mut DefaultTerminal) -> anyhow::Result<()> {
        let Some(path) = self.config_path.clone() else {
            self.send(Action::Status(self.tr("No hay archivo de configuración", "There is no config file").into()));
            return Ok(());
        };
        if !path.exists() {
            // Start from a file with every option and its default, ready to edit.
            config::set_value(&path, "ui", "icons", self.state.config.ui.icons.as_str())?;
        }
        for p in self.players.values_mut() {
            p.hide(false);
        }
        self.clear_images();
        let editor = std::env::var("VISUAL")
            .or_else(|_| std::env::var("EDITOR"))
            .unwrap_or_else(|_| if cfg!(windows) { "notepad".into() } else { "nano".into() });
        let mut words = editor.split_whitespace();
        let program = words.next().unwrap_or("nano");
        set_mouse(false);
        set_terminal_reports(false);
        self.mouse_on = false;
        ratatui::restore();
        let status = std::process::Command::new(program).args(words).arg(&path).status();
        *terminal = ratatui::init();
        set_terminal_reports(true);
        let result = match status {
            Ok(_) => Config::load(&path).map_err(|e| e.to_string()).map(|mut config| {
                config.ui.lang.get_or_insert_with(system_lang);
                config.follow_language(Some(&path));
                config
            }),
            Err(e) => Err(format!("{} {program}: {e}", self.tr("no se pudo abrir", "could not open"))),
        };
        self.send(Action::ConfigReloaded(result.map(Box::new)));
        Ok(())
    }

    pub(crate) fn media_dirs(&self, kind: MediaKind) -> Vec<PathBuf> {
        let media = &self.state.config.media;
        let dirs = match kind {
            MediaKind::Video => &media.video_dirs,
            MediaKind::Music => &media.music_dirs,
        };
        if !dirs.is_empty() {
            return dirs.iter().map(|d| expand_home(d)).collect();
        }
        let system = directories::UserDirs::new().and_then(|d| match kind {
            MediaKind::Video => d.video_dir().map(Path::to_owned),
            MediaKind::Music => d.audio_dir().map(Path::to_owned),
        });
        system.into_iter().collect()
    }

    pub(crate) fn download_dir(&self) -> PathBuf {
        let dir = &self.state.config.download.dir;
        if !dir.is_empty() {
            return expand_home(dir);
        }
        directories::UserDirs::new()
            .and_then(|d| d.video_dir().map(Path::to_owned).or_else(|| Some(d.home_dir().join("Videos"))))
            .unwrap_or_else(|| PathBuf::from("."))
    }

    pub(crate) fn background(&self, job: impl FnOnce() -> Action + Send + 'static) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job());
        });
    }

    /// An aMule job in the background; when it works the status says `done` (in the app's language).
    pub(crate) fn amule_change<T>(
        &self,
        job: impl FnOnce(&tubetui::config::AmuleConfig) -> Result<T, String> + Send + 'static,
        done: (&'static str, &'static str),
    ) {
        let (config, lang) = (self.state.config.amule.clone(), self.state.lang());
        self.background(move || Action::AmuleChanged(job(&config).map(|_| lang.pick(done.0, done.1).to_owned())));
    }

    /// A list of an aMule tab. When the daemon does not answer, the list opens empty with the guide
    /// to get it going, and the status says why.
    pub(crate) fn amule_list<T>(
        &mut self,
        id: u64,
        fetch: impl FnOnce(&tubetui::config::AmuleConfig) -> Result<T, String> + Send + 'static,
        items: impl FnOnce(T) -> Items + Send + 'static,
        empty: Items,
    ) {
        let config = self.state.config.amule.clone();
        self.amule_next = Instant::now() + AMULE_POLL;
        let (tx, lang) = (self.tx.clone(), self.state.lang());
        self.background(move || match fetch(&config) {
            Ok(found) => {
                let _ = tx.send(Action::AmuleHelp(Vec::new()));
                Action::Loaded(id, Ok(items(found)))
            }
            Err(error) => {
                let _ = tx.send(Action::AmuleHelp(tubetui::amule::setup_help(lang)));
                let _ = tx.send(Action::Loaded(id, Ok(empty)));
                Action::AmuleChanged(Err(error))
            }
        });
    }

    pub(crate) fn send(&self, action: Action) {
        let _ = self.tx.send(action);
    }
}

/// The selection has rested on `id` long enough (`SIZE_DELAY`) to ask about it. `wait` keeps
/// which one it is on and since when; it is cleared once the answer is yes.
fn settled(wait: &mut Option<(String, Instant)>, id: &str) -> bool {
    match wait {
        Some((on, since)) if on == id && since.elapsed() >= SIZE_DELAY => {
            *wait = None;
            true
        }
        Some((on, _)) if on == id => false,
        _ => {
            *wait = Some((id.to_owned(), Instant::now()));
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_is_asked_about_once_the_selection_rests_on_it() {
        let mut wait = None;
        assert!(!settled(&mut wait, "a"), "the first look only starts the wait");
        assert!(!settled(&mut wait, "a"), "too soon");
        wait = Some(("a".to_owned(), Instant::now() - SIZE_DELAY));
        assert!(settled(&mut wait, "a"));
        assert_eq!(wait, None, "asked: the wait is over");
        wait = Some(("a".to_owned(), Instant::now() - SIZE_DELAY));
        assert!(!settled(&mut wait, "b"), "another video starts again");
        assert_eq!(wait.as_ref().map(|(id, _)| id.as_str()), Some("b"));
    }
}
