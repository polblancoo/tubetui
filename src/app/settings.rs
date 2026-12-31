//! State methods: settings.

use super::*;

impl State {
    /// Current value of a setting, for the settings screen.
    pub fn setting_value(&self, setting: Setting) -> String {
        let player = &self.config.player;
        let lang = self.lang();
        match setting {
            Setting::Browser | Setting::Logout => self.session_label(),
            Setting::ImportCookies | Setting::Refresh | Setting::EditFile => String::new(),
            Setting::Language => {
                let mode = language_label(player.language, lang);
                match player.language {
                    Language::Original => mode.into(),
                    _ => format!("{mode} · {}", language_name(&player.sub_lang, lang)),
                }
            }
            Setting::SubLang => language_name(&player.sub_lang, lang),
            Setting::Quality => quality_label(player.max_height, lang),
            Setting::FastPlayback => {
                let (es, en) = on_off(player.fast);
                self.tr(es, en).into()
            }
            Setting::VideoMode => match player.mode {
                PlayerMode::Auto => self.tr("automático (integrado en kitty)", "automatic (embedded in kitty)").into(),
                PlayerMode::Embedded => self.tr("integrado", "embedded").into(),
                PlayerMode::Window => self.tr("ventana aparte", "separate window").into(),
                PlayerMode::Overlay => {
                    self.tr("superpuesto: ventana sobre la app (X11)", "overlay: a window over the app (X11)").into()
                }
            },
            Setting::BackgroundAudio => {
                if player.background_audio {
                    self.tr("sigue sonando", "keeps playing").into()
                } else {
                    self.tr("se pausa", "pauses").into()
                }
            }
            Setting::SponsorBlock => {
                let (es, en) = on_off(player.sponsorblock);
                self.tr(es, en).into()
            }
            Setting::Voice => match player.voice.as_str() {
                "" => self.tr("no (con T a mano)", "no (with T by hand)").into(),
                code => voice_name(code, lang).into(),
            },
            Setting::RestoreTabs => {
                let (es, en) = on_off(self.config.ui.restore_tabs);
                self.tr(es, en).into()
            }
            Setting::TabsBar => {
                let (es, en) = on_off(self.config.ui.tabs_bar);
                self.tr(es, en).into()
            }
            Setting::WholeTrash => {
                let (es, en) = on_off(self.config.ui.whole_trash);
                self.tr(es, en).into()
            }
            Setting::AmuleDaemon => {
                let (es, en) = on_off(self.config.amule.start_daemon);
                self.tr(es, en).into()
            }
            Setting::AmuleBoot => {
                let (es, en) = on_off(self.config.amule.boot);
                self.tr(es, en).into()
            }
            Setting::OneVideo => {
                let (es, en) = on_off(player.one_video);
                self.tr(es, en).into()
            }
            Setting::Keys => match self.config.keys.len() {
                0 => self.tr("ninguno", "none").into(),
                n => n.to_string(),
            },
            Setting::Autoplay => {
                let (es, en) = on_off(player.autoplay);
                self.tr(es, en).into()
            }
            Setting::SyncYoutubeHistory => {
                let (es, en) = on_off(player.sync_youtube_history);
                self.tr(es, en).into()
            }
            Setting::AppLang => lang.name().into(),
            Setting::TitlesLang => match self.config.ui.titles {
                crate::config::Titles::App => format!("{} ({})", lang.pick("como la app", "as the app"), self.titles_lang().name()),
                other => other.resolve(lang).name().into(),
            },
            Setting::Icons => self.config.ui.icons.as_str().into(),
            Setting::Theme => self.config.ui.theme.name().into(),
            Setting::Border => match self.config.ui.border {
                Border::Rounded => self.tr("redondeados", "rounded"),
                Border::Plain => self.tr("rectos", "plain"),
                Border::Double => self.tr("dobles", "double"),
                Border::Thick => self.tr("gruesos", "thick"),
            }
            .into(),
            Setting::Thumbnails => {
                let (es, en) = on_off(self.config.ui.thumbnails);
                self.tr(es, en).into()
            }
            Setting::Mouse => {
                let (es, en) = on_off(self.config.ui.mouse);
                self.tr(es, en).into()
            }
            Setting::Splash => {
                let (es, en) = on_off(self.config.ui.splash);
                self.tr(es, en).into()
            }
            Setting::UpdateNow => match &self.update {
                Some(update) => format!("{} {}", self.tr("hay la", "new:"), update.version),
                None => env!("CARGO_PKG_VERSION").into(),
            },
            Setting::AutoUpdate => {
                let (es, en) = on_off(self.config.ui.auto_update);
                self.tr(es, en).into()
            }
            Setting::Rollback => String::new(),
            Setting::CheckUpdates => {
                let (es, en) = on_off(self.config.ui.check_updates);
                self.tr(es, en).into()
            }
            Setting::SystemCheck => match &self.system {
                None => String::new(),
                Some((_, checks)) if checks.iter().any(|c| c.tool.required() && !c.ok()) => {
                    self.tr("falta algo necesario", "something needed is missing").into()
                }
                Some((_, checks)) if checks.iter().all(Check::ok) => self.tr("todo instalado", "all installed").into(),
                Some(_) => self.tr("lo necesario está", "the essentials are there").into(),
            },
            Setting::HideWatched => {
                let (es, en) = on_off(self.config.ui.hide_watched);
                self.tr(es, en).into()
            }
            Setting::HideRelated => {
                let (es, en) = on_off(self.config.ui.hide_related);
                self.tr(es, en).into()
            }
            Setting::HideComments => {
                let (es, en) = on_off(self.config.ui.comments_hidden());
                self.tr(es, en).into()
            }
            Setting::HideShorts => {
                let (es, en) = on_off(self.config.ui.hide_shorts);
                self.tr(es, en).into()
            }
            Setting::NotifyNew => {
                let (es, en) = on_off(self.config.ui.notify_new);
                self.tr(es, en).into()
            }
            Setting::FavoritesFirst => {
                let (es, en) = on_off(self.config.ui.favorites_first);
                self.tr(es, en).into()
            }
            Setting::Results => self.config.search.results.to_string(),
            Setting::PreferCodec => codec_name(&player.prefer_codec, lang).into(),
            Setting::SearchStart => match self.search_start() {
                SearchStart::All => self.tr("todo", "everything"),
                SearchStart::Videos => self.tr("videos", "videos"),
                SearchStart::Channels => self.tr("canales", "channels"),
                SearchStart::Playlists => self.tr("listas", "playlists"),
            }
            .into(),
            Setting::KeepHistory => {
                let (es, en) = on_off(self.config.ui.keep_history);
                self.tr(es, en).into()
            }
            Setting::FxStartup | Setting::FxPages | Setting::FxDialogs => {
                let mut effects = self.config.effects.clone();
                let on = effect_flag(&mut effects, setting).is_some_and(|(_, on)| *on);
                let (es, en) = on_off(on);
                self.tr(es, en).into()
            }
            Setting::VideoDirs => dirs_label(&self.config.media.video_dirs, "~/Videos", lang),
            Setting::MusicDirs => dirs_label(&self.config.media.music_dirs, "~/Música", lang),
            Setting::DownloadDir => match self.config.download.dir.as_str() {
                "" => "~/Videos".into(),
                dir => dir.into(),
            },
            Setting::DiscoverTopics => match self.config.search.topics.as_slice() {
                [] => self.tr("ninguno", "none").into(),
                topics => topics.join(", "),
            },
            Setting::Invidious => match self.config.search.invidious.as_str() {
                "" => self.tr("no", "off").into(),
                instance => instance.into(),
            },
            Setting::Proxy => match self.config.network.proxy.trim() {
                "" => self.tr("ninguno", "none").into(),
                proxy => hide_password(proxy),
            },
        }
    }

    pub(super) fn change_setting(&mut self, setting: Setting) -> Vec<Effect> {
        self.home_cache = None;
        let save = |table, key, value| vec![Effect::SaveSetting { table, key, value }];
        let player = &mut self.config.player;
        match setting {
            Setting::Browser => {
                let id = self.request(self.tr("Navegadores", "Browsers").into(), Filter::None, true, ListKind::Plain);
                vec![Effect::ScanBrowsers { id }]
            }
            Setting::ImportCookies => {
                self.start_prompt(Prompt::CookiesFile, String::new());
                Vec::new()
            }
            Setting::Refresh => {
                self.status = format!(
                    "{} ({})…",
                    self.tr("Releyendo la sesión", "Reading the login again"),
                    self.session_label()
                );
                vec![Effect::StartSession { force: true }]
            }
            Setting::Logout => {
                self.status = self.tr("Sesión cerrada", "Logged out").into();
                self.set_session(String::new(), String::new())
            }
            Setting::Language => {
                player.language = player.language.next();
                save("player", "language", SettingValue::Text(player.language.as_str().into()))
            }
            Setting::SubLang => {
                self.open_language_menu();
                Vec::new()
            }
            Setting::PreferCodec => {
                player.prefer_codec = next_codec(&player.prefer_codec).into();
                self.status = self.tr("Se aplica a los próximos videos", "Applies to the next videos").into();
                save("player", "prefer_codec", SettingValue::Text(self.config.player.prefer_codec.clone()))
            }
            Setting::Results => {
                let at = RESULTS.iter().position(|n| *n == self.config.search.results);
                let next = RESULTS[at.map_or(0, |i| (i + 1) % RESULTS.len())];
                self.config.search.results = next;
                self.status = self.tr("Se aplica a las próximas listas", "Applies to the next lists").into();
                save("search", "results", SettingValue::Number(next.into()))
            }
            Setting::SearchStart => {
                let next = self.search_start().next();
                self.config.search.start = Some(next);
                save("search", "start", SettingValue::Text(next.as_str().into()))
            }
            Setting::Quality => {
                player.max_height = next_quality(player.max_height);
                save("player", "max_height", SettingValue::Number(player.max_height.into()))
            }
            Setting::FastPlayback => {
                player.fast = !player.fast;
                self.status = self.tr("Se aplica a los próximos videos", "Applies to the next videos").into();
                save("player", "fast", SettingValue::Bool(self.config.player.fast))
            }
            Setting::VideoMode => {
                player.mode = player.mode.next();
                self.status = self.tr("Se aplica a los próximos videos", "Applies to the next videos").into();
                save("player", "mode", SettingValue::Text(self.config.player.mode.as_str().into()))
            }
            Setting::BackgroundAudio => {
                player.background_audio = !player.background_audio;
                save("player", "background_audio", SettingValue::Bool(player.background_audio))
            }
            Setting::SponsorBlock => {
                player.sponsorblock = !player.sponsorblock;
                self.status = self.tr("Se aplica a los próximos videos", "Applies to the next videos").into();
                save("player", "sponsorblock", SettingValue::Bool(self.config.player.sponsorblock))
            }
            Setting::Voice => {
                player.voice = match player.voice.as_str() {
                    "" => "ru",
                    "ru" => "en",
                    _ => "",
                }
                .into();
                self.status = self
                    .tr("Se aplica a los próximos videos (hace falta vot-cli)", "Applies to the next videos (needs vot-cli)")
                    .into();
                save("player", "voice", SettingValue::Text(self.config.player.voice.clone()))
            }
            Setting::WholeTrash => {
                self.config.ui.whole_trash = !self.config.ui.whole_trash;
                save("ui", "whole_trash", SettingValue::Bool(self.config.ui.whole_trash))
            }
            Setting::AmuleBoot => {
                self.status = self.tr("Configurando el arranque…", "Setting up the start…").into();
                vec![Effect::AmuleBoot(!self.config.amule.boot)]
            }
            Setting::AmuleDaemon => {
                self.config.amule.start_daemon = !self.config.amule.start_daemon;
                save("amule", "start_daemon", SettingValue::Bool(self.config.amule.start_daemon))
            }
            Setting::TabsBar => {
                self.config.ui.tabs_bar = !self.config.ui.tabs_bar;
                save("ui", "tabs_bar", SettingValue::Bool(self.config.ui.tabs_bar))
            }
            Setting::RestoreTabs => {
                self.config.ui.restore_tabs = !self.config.ui.restore_tabs;
                save("ui", "restore_tabs", SettingValue::Bool(self.config.ui.restore_tabs))
            }
            Setting::OneVideo => {
                player.one_video = !player.one_video;
                self.status = self.tr("Se aplica al próximo video", "Applies to the next video").into();
                save("player", "one_video", SettingValue::Bool(self.config.player.one_video))
            }
            Setting::Keys => {
                self.status = self
                    .tr(
                        "Agregá una sección [keys], por ejemplo: close_tab = \"x\"  (la lista está en el README)",
                        "Add a [keys] section, e.g. close_tab = \"x\"  (the list is in the README)",
                    )
                    .into();
                vec![Effect::EditConfig]
            }
            Setting::Autoplay => {
                player.autoplay = !player.autoplay;
                self.status = self.tr("Se aplica al terminar el video", "Applies when the video ends").into();
                save("player", "autoplay", SettingValue::Bool(self.config.player.autoplay))
            }
            Setting::SyncYoutubeHistory => {
                player.sync_youtube_history = !player.sync_youtube_history;
                let enabled = player.sync_youtube_history;
                self.status = if enabled {
                    self.tr(
                        "YouTube puede mostrar el video como visto por completo",
                        "YouTube may show the video as fully watched",
                    )
                } else {
                    self.tr("Marcado en YouTube desactivado", "YouTube watch marking is off")
                }
                .into();
                save("player", "sync_youtube_history", SettingValue::Bool(enabled))
            }
            Setting::AppLang => self.toggle_ui_lang(),
            Setting::TitlesLang => {
                self.config.ui.titles = self.config.ui.titles.next();
                self.status = self
                    .tr("Los títulos cambian al recargar la lista (Ctrl+y r)", "Titles change when the list reloads (Ctrl+y r)")
                    .into();
                save("ui", "titles", SettingValue::Text(self.config.ui.titles.as_str().into()))
            }
            Setting::Icons => {
                self.config.ui.icons = self.config.ui.icons.next();
                save("ui", "icons", SettingValue::Text(self.config.ui.icons.as_str().into()))
            }
            Setting::Theme => {
                self.config.ui.theme = self.config.ui.theme.next();
                save("ui", "theme", SettingValue::Text(self.config.ui.theme.as_str().into()))
            }
            Setting::Border => {
                self.config.ui.border = self.config.ui.border.next();
                save("ui", "border", SettingValue::Text(self.config.ui.border.as_str().into()))
            }
            Setting::Thumbnails => {
                self.config.ui.thumbnails = !self.config.ui.thumbnails;
                save("ui", "thumbnails", SettingValue::Bool(self.config.ui.thumbnails))
            }
            Setting::Mouse => {
                self.config.ui.mouse = !self.config.ui.mouse;
                save("ui", "mouse", SettingValue::Bool(self.config.ui.mouse))
            }
            Setting::SystemCheck => {
                self.show_system();
                vec![Effect::CheckSystem]
            }
            Setting::HideWatched => {
                self.config.ui.hide_watched = !self.config.ui.hide_watched;
                self.show_watched = !self.config.ui.hide_watched;
                self.refilter_watched();
                save("ui", "hide_watched", SettingValue::Bool(self.config.ui.hide_watched))
            }
            Setting::Splash => {
                self.config.ui.splash = !self.config.ui.splash;
                save("ui", "splash", SettingValue::Bool(self.config.ui.splash))
            }
            Setting::NotifyNew => {
                self.config.ui.notify_new = !self.config.ui.notify_new;
                save("ui", "notify_new", SettingValue::Bool(self.config.ui.notify_new))
            }
            Setting::KeepHistory => {
                self.config.ui.keep_history = !self.config.ui.keep_history;
                if !self.config.ui.keep_history {
                    self.status = self
                        .tr(
                            "No se guarda más historial. Lo ya guardado sigue (se borra con Quitar del historial)",
                            "No more history is kept. What is already saved stays (remove it with Remove from history)",
                        )
                        .into();
                }
                save("ui", "keep_history", SettingValue::Bool(self.config.ui.keep_history))
            }
            Setting::FavoritesFirst => {
                self.config.ui.favorites_first = !self.config.ui.favorites_first;
                self.refresh_favorites();
                save("ui", "favorites_first", SettingValue::Bool(self.config.ui.favorites_first))
            }
            Setting::HideRelated => self.toggle_related(),
            Setting::HideComments => self.toggle_comments(),
            Setting::HideShorts => {
                self.config.ui.hide_shorts = !self.config.ui.hide_shorts;
                self.status = self.tr("Se aplica a las próximas listas", "Applies to the next lists").into();
                save("ui", "hide_shorts", SettingValue::Bool(self.config.ui.hide_shorts))
            }
            Setting::UpdateNow => match &self.update {
                Some(update) if update.automatic => self.self_update(update.version.clone()),
                // It can't be replaced from here: show the command or installer.
                Some(_) => {
                    let title = Section::AcercaDe.label(self.lang()).to_owned();
                    self.stack.push(Listing::new(title, Items::About, ListKind::Plain));
                    self.status = self.tr("Acá se actualiza a mano, así:", "Here you update by hand, like this:").into();
                    Vec::new()
                }
                None => {
                    self.status = self.tr("No hay una versión nueva", "There is no newer version").into();
                    Vec::new()
                }
            },
            Setting::AutoUpdate => {
                self.config.ui.auto_update = !self.config.ui.auto_update;
                save("ui", "auto_update", SettingValue::Bool(self.config.ui.auto_update))
            }
            Setting::Rollback => vec![Effect::Rollback],
            Setting::CheckUpdates => {
                self.config.ui.check_updates = !self.config.ui.check_updates;
                save("ui", "check_updates", SettingValue::Bool(self.config.ui.check_updates))
            }
            Setting::FxStartup | Setting::FxPages | Setting::FxDialogs => {
                match effect_flag(&mut self.config.effects, setting) {
                    Some((key, on)) => {
                        *on = !*on;
                        save("effects", key, SettingValue::Bool(*on))
                    }
                    None => Vec::new(),
                }
            }
            Setting::VideoDirs => {
                let current = self.config.media.video_dirs.join(", ");
                self.start_prompt(Prompt::MediaDirs(MediaKind::Video), current);
                Vec::new()
            }
            Setting::MusicDirs => {
                let current = self.config.media.music_dirs.join(", ");
                self.start_prompt(Prompt::MediaDirs(MediaKind::Music), current);
                Vec::new()
            }
            Setting::DownloadDir => {
                let current = self.config.download.dir.clone();
                self.start_prompt(Prompt::DownloadDir, current);
                Vec::new()
            }
            Setting::DiscoverTopics => {
                let current = self.config.search.topics.join(", ");
                self.start_prompt(Prompt::Topics, current);
                Vec::new()
            }
            Setting::Invidious => {
                let current = self.config.search.invidious.clone();
                self.start_prompt(Prompt::Invidious, current);
                Vec::new()
            }
            Setting::Proxy => {
                let current = self.config.network.proxy.clone();
                self.start_prompt(Prompt::Proxy, current);
                Vec::new()
            }
            Setting::EditFile => vec![Effect::EditConfig],
        }
    }

    /// Switches the login to a browser profile or an imported file (both empty = none).
    pub(super) fn set_session(&mut self, browser: String, cookies_file: String) -> Vec<Effect> {
        self.config.session.browser = browser.clone();
        self.config.session.cookies_file = cookies_file.clone();
        vec![
            Effect::SaveSetting { table: "session", key: "browser", value: SettingValue::Text(browser) },
            Effect::SaveSetting { table: "session", key: "cookies_file", value: SettingValue::Text(cookies_file) },
            Effect::StartSession { force: true },
        ]
    }

    pub(super) fn toggle_ui_lang(&mut self) -> Vec<Effect> {
        let lang = self.lang().next();
        self.config.ui.lang = Some(lang);
        self.status = lang.pick("Idioma: español", "Language: English").into();
        vec![Effect::SaveSetting { table: "ui", key: "lang", value: SettingValue::Text(lang.as_str().into()) }]
    }

    pub(super) fn set_language(&mut self, language: Language) -> Vec<Effect> {
        self.config.player.language = language;
        let lang = self.lang();
        self.status = format!(
            "{}: {} ({})",
            lang.pick("Idioma", "Language"),
            language_label(language, lang),
            lang.pick("recargando el video…", "reloading the video…")
        );
        let mut effects = vec![Effect::SaveSetting {
            table: "player",
            key: "language",
            value: SettingValue::Text(language.as_str().into()),
        }];
        effects.extend(self.command(PlayerCommand::Language(language)));
        effects
    }

    pub(super) fn set_sub_lang(&mut self, code: &'static str) -> Vec<Effect> {
        self.config.player.sub_lang = code.into();
        let lang = self.lang();
        let when = if self.active_tab().is_some() {
            lang.pick("recargando el video…", "reloading the video…")
        } else {
            lang.pick("se aplica a los próximos videos", "applies to the next videos")
        };
        self.status = format!(
            "{} {} ({when})",
            lang.pick("Subtítulos y doblaje en", "Subtitles and dubbing in"),
            language_name(code, lang),
        );
        let mut effects = vec![Effect::SaveSetting { table: "player", key: "sub_lang", value: SettingValue::Text(code.into()) }];
        effects.extend(self.command(PlayerCommand::SubLang(code)));
        effects
    }
}
