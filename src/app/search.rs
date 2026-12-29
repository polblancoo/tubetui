//! State methods: search.

use super::*;

impl State {
    /// Opens the search box; inside a channel the search starts scoped to it.
    /// `/`: a general search. Inside a channel it searches that channel, and
    /// with an Invidious instance set, videos (what the instance is for).
    pub(super) fn search(&mut self) {
        let in_channel =
            self.active == 0 && matches!(self.stack.last(), Some(Listing { kind: ListKind::Channel(_), .. }));
        if in_channel {
            self.search_videos();
            return;
        }
        // Unset, an Invidious instance means videos (what it is for); a choice always wins.
        match self.search_start() {
            SearchStart::All => self.start_prompt(Prompt::Everything, String::new()),
            SearchStart::Videos => self.search_videos(),
            SearchStart::Channels => self.start_prompt(Prompt::Channels, String::new()),
            SearchStart::Playlists => self.start_prompt(Prompt::Playlists, String::new()),
        }
    }

    /// What `/` starts with: my choice, else everything (videos with Invidious).
    pub(super) fn search_start(&self) -> SearchStart {
        self.config.search.start.unwrap_or(if self.config.search.invidious.is_empty() {
            SearchStart::All
        } else {
            SearchStart::Videos
        })
    }

    pub(super) fn search_videos(&mut self) {
        let channel = match self.stack.last() {
            Some(Listing { kind: ListKind::Channel(c), .. }) if self.active == 0 => Some(c.clone()),
            _ => None,
        };
        let scope = channel.clone().map_or(Scope::All, Scope::Channel);
        self.start_prompt(Prompt::Videos { scope, channel }, String::new());
    }

    pub(super) fn cycle_scope(&mut self) {
        if self.folder_prompt() {
            return self.complete_folder();
        }
        if matches!(self.prompt, Some(Prompt::AddToList(_))) {
            return self.step_music_list(1);
        }
        // Narrowing a general search means looking for videos among my channels.
        if self.prompt == Some(Prompt::Everything) {
            self.prompt = Some(Prompt::Videos { scope: Scope::Mine, channel: None });
        } else if let Some(Prompt::Videos { scope, channel }) = &mut self.prompt {
            *scope = match (&*scope, channel) {
                (Scope::All, _) => Scope::Mine,
                (Scope::Mine, Some(c)) => Scope::Channel(c.clone()),
                (Scope::Mine, None) | (Scope::Channel(_), _) => Scope::All,
            };
        }
    }

    /// The cursor of the box, inside the text.
    pub fn cursor(&self) -> usize {
        self.cursor.min(self.query.chars().count())
    }

    /// The byte of `query` where the `chars`-th character starts.
    fn byte_at(&self, chars: usize) -> usize {
        self.query.char_indices().nth(chars).map_or(self.query.len(), |(i, _)| i)
    }

    /// Text typed (or pasted) at the cursor, which goes after it.
    pub(super) fn insert_typed(&mut self, text: &str) {
        let at = self.cursor();
        self.query.insert_str(self.byte_at(at), text);
        self.cursor = at + text.chars().count();
    }

    /// Takes out the character before the cursor (`Backspace`) or under it (`Delete`).
    pub(super) fn delete_typed(&mut self, before: bool) {
        let at = self.cursor();
        let target = if before { at.checked_sub(1) } else { Some(at) };
        if let Some(n) = target.filter(|n| *n < self.query.chars().count()) {
            self.query.remove(self.byte_at(n));
            self.cursor = n;
        }
    }

    /// The cursor goes to the end of the box (after the text was set by the app).
    pub(super) fn cursor_to_end(&mut self) {
        self.cursor = self.query.chars().count();
    }

    pub(super) fn start_prompt(&mut self, prompt: Prompt, query: String) {
        self.active = 0;
        self.prompt = Some(prompt);
        self.query = query;
        self.cursor_to_end();
        self.refresh_folders();
    }

    pub(super) fn submit(&mut self, prompt: Prompt) -> Vec<Effect> {
        self.take_picked_folder();
        let query = self.query.trim().to_owned();
        if query.is_empty()
            && !matches!(prompt, Prompt::DownloadDir | Prompt::MediaDirs(_) | Prompt::Topics | Prompt::Proxy | Prompt::Invidious | Prompt::Filter | Prompt::AmuleIncoming | Prompt::AmuleTemp)
        {
            return Vec::new();
        }
        self.prompt = None;
        match prompt {
            Prompt::Videos { .. } => self.opened = Some(Section::BuscarVideos),
            Prompt::Channels => self.opened = Some(Section::BuscarCanales),
            Prompt::Everything => self.opened = Some(Section::BuscarTodo),
            Prompt::Playlists => self.opened = Some(Section::BuscarListas),
            _ => {}
        }
        if matches!(prompt, Prompt::Videos { .. } | Prompt::Everything)
            && let Some(id) = crate::youtube::video_id_from_link(&query)
        {
            let source = Source::Video(id.to_owned());
            let title = self.tr("Video de YouTube", "YouTube video").to_owned();
            return self.load(source, title, Filter::None, false, ListKind::Plain);
        }
        match prompt {
            Prompt::Videos { scope: Scope::All, .. } => {
                let id = self.request(query.clone(), Filter::None, false, ListKind::Plain);
                vec![Effect::Search { id, query, next: None }]
            }
            Prompt::Videos { scope: Scope::Mine, .. } => {
                let title = format!("{query} · {}", self.tr("mis canales", "my channels"));
                self.load(Source::Search(query), title, Filter::Mine, false, ListKind::Plain)
            }
            Prompt::Videos { scope: Scope::Channel(c), .. } => {
                let title = format!("«{query}»");
                let source = Source::SearchInChannel { url: c.url, query };
                self.load(source, title, Filter::None, true, ListKind::Plain)
            }
            Prompt::Channels => {
                self.load(Source::ChannelSearch(query.clone()), query, Filter::None, false, ListKind::Plain)
            }
            Prompt::Everything => {
                self.load(Source::Everything(query.clone()), query, Filter::None, false, ListKind::Plain)
            }
            Prompt::Playlists => {
                self.load(Source::PlaylistSearch(query.clone()), query, Filter::None, false, ListKind::Plain)
            }
            Prompt::CookiesFile => {
                self.status = self.tr("Importando cookies.txt…", "Importing cookies.txt…").into();
                vec![Effect::ImportCookies(query)]
            }
            Prompt::DownloadDir => {
                self.config.download.dir = query.clone();
                vec![Effect::SaveSetting { table: "download", key: "dir", value: SettingValue::Text(query) }]
            }
            Prompt::MediaDirs(kind) => {
                let dirs = parse_dirs(&query);
                let key = match kind {
                    MediaKind::Video => {
                        self.config.media.video_dirs = dirs.clone();
                        "video_dirs"
                    }
                    MediaKind::Music => {
                        self.config.media.music_dirs = dirs.clone();
                        "music_dirs"
                    }
                };
                vec![Effect::SaveSetting { table: "media", key, value: SettingValue::List(dirs) }]
            }
            Prompt::Filter => Vec::new(),
            Prompt::Transcript => {
                self.transcript_matches(&query);
                Vec::new()
            }
            Prompt::NewGroup => {
                let Some(channel) = self.group_for.take() else { return Vec::new() };
                self.groups.entry(query.clone()).or_default().push(channel);
                self.status = format!("👥 {}: {query}", self.tr("Grupo nuevo", "New group"));
                vec![Effect::SaveGroups(self.groups.clone())]
            }
            Prompt::Invidious => {
                if !(query.is_empty() || query.starts_with("https://") || query.starts_with("http://")) {
                    self.prompt = Some(Prompt::Invidious);
                    self.status = self
                        .tr(
                            "Escribí la dirección completa, por ejemplo https://inv.ejemplo.org",
                            "Type the whole address, e.g. https://inv.example.org",
                        )
                        .into();
                    return Vec::new();
                }
                self.config.search.invidious = query.clone();
                vec![Effect::SaveSetting { table: "search", key: "invidious", value: SettingValue::Text(query) }]
            }
            Prompt::Proxy => {
                let network = NetworkConfig { proxy: query.clone() };
                if network.proxy().is_err() {
                    // The box stays open with what was typed, to fix it.
                    self.prompt = Some(Prompt::Proxy);
                    self.status = self
                        .tr(
                            "Solo sirven proxies http://, por ejemplo http://127.0.0.1:8080",
                            "Only http:// proxies work, e.g. http://127.0.0.1:8080",
                        )
                        .into();
                    return Vec::new();
                }
                self.config.network = network;
                self.status =
                    self.tr("Cerrá y volvé a abrir tubetui para aplicarlo", "Restart tubetui to apply it").into();
                vec![Effect::SaveSetting { table: "network", key: "proxy", value: SettingValue::Text(query) }]
            }
            Prompt::Move(files) => {
                self.status = format!("{} {}…", self.tr("Moviendo", "Moving"), files.len());
                vec![Effect::MoveFiles { files, dir: query }]
            }
            Prompt::Rename(from) => vec![Effect::RenameFile { from, name: query }],
            Prompt::AmuleSearch => {
                self.amule_query = query.clone();
                self.amule_sync();
                self.status = self.tr("Buscando en la red de aMule…", "Searching the aMule network…").into();
                vec![Effect::AmuleSearch { text: query, kind: self.amule_kind }]
            }
            Prompt::AmuleServer => vec![Effect::AmuleServerOp(crate::amule::ServerOp::Add(query))],
            Prompt::AmuleIncoming | Prompt::AmuleTemp => {
                let (key, field) = match prompt {
                    Prompt::AmuleIncoming => ("incoming_dir", &mut self.config.amule.incoming_dir),
                    _ => ("temp_dir", &mut self.config.amule.temp_dir),
                };
                *field = query.clone();
                vec![Effect::SaveSetting { table: "amule", key, value: SettingValue::Text(query) }, Effect::AmuleFolders]
            }
            Prompt::AmuleLink => {
                self.status = self.tr("Pasándole el link a aMule…", "Handing the link to aMule…").into();
                vec![Effect::AmuleAdd(query)]
            }
            Prompt::AddToList(files) => vec![Effect::AddToMusicList { name: query, files }],
            Prompt::Topics => {
                let topics = parse_dirs(&query);
                self.config.search.topics = topics.clone();
                let mut effects =
                    vec![Effect::SaveSetting { table: "search", key: "topics", value: SettingValue::List(topics) }];
                if !self.config.search.topics.is_empty() {
                    effects.extend(self.discover());
                }
                effects
            }
        }
    }
}
