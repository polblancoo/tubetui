//! State methods: loading.

use super::*;

impl State {
    pub(super) fn home_is_fresh(&self) -> bool {
        self.home_cache.as_ref().is_some_and(|(at, _)| self.clock - at < HOME_KEPT_SECONDS)
    }

    pub(super) fn show(&mut self, listing: Listing) {
        // Leaving "My recommendations": remember where I was in it.
        if let (Some(home), Some((_, kept))) = (self.stack.first().filter(|l| l.home), &mut self.home_cache) {
            *kept = home.clone();
        }
        self.stack = vec![listing];
        self.focus = Focus::List;
    }

    /// This week's videos on my topics, out of my channels; without topics,
    /// asks for them first.
    pub(super) fn discover(&mut self) -> Vec<Effect> {
        let topics = self.config.search.topics.clone();
        if topics.is_empty() {
            self.status = self
                .tr(
                    "Escribí qué te interesa descubrir, separado por coma: rust, nba, jazz",
                    "Type what you'd like to discover, comma separated: rust, nba, jazz",
                )
                .into();
            self.start_prompt(Prompt::Topics, String::new());
            return Vec::new();
        }
        let title = Section::Descubrir.label(self.lang()).to_owned();
        self.load_feed(Source::Discover(topics), title, Filter::NotMine)
    }

    /// "Up next" of the last videos I watched, all together.
    pub(super) fn up_next(&mut self, title: String) -> Vec<Effect> {
        let ids: Vec<String> = self.history.iter().take(UP_NEXT_FROM).map(|e| e.video.id.clone()).collect();
        if ids.is_empty() {
            self.status = self
                .tr("Mirá algunos videos y acá aparece qué sigue", "Watch a few videos and what's next shows up here")
                .into();
            return Vec::new();
        }
        self.load_feed(Source::UpNext(ids), title, Filter::None)
    }

    pub(super) fn load(&mut self, source: Source, title: String, filter: Filter, push: bool, kind: ListKind) -> Vec<Effect> {
        let limit = if filter == Filter::None { self.config.search.results } else { FILTERED_LIMIT };
        let id = self.request(title, filter, push, kind);
        if let Some(pending) = &mut self.pending {
            pending.favorites_first = matches!(source, Source::Subscriptions | Source::MyChannels | Source::LocalSubscriptions(_));
            pending.keep_shorts = matches!(source, Source::Video(_));
        }
        vec![Effect::Load { id, source, limit }]
    }

    /// Registers a pending list; only the latest request is shown when it lands.
    pub(super) fn request(&mut self, title: String, filter: Filter, push: bool, kind: ListKind) -> u64 {
        let id = self.next_request;
        self.next_request += 1;
        self.status = format!("{} {title}…", self.tr("Cargando", "Loading"));
        self.loading = Some(title.clone());
        self.pending = Some(Pending { id, effect: None, title, filter, push, kind, favorites_first: false, home: false, tab: None, order: ChannelOrder::Latest, keep_shorts: false });
        id
    }

    /// A search page: the first one of a new list, or the next one of a shown list.
    pub(super) fn page(&mut self, id: u64, result: Result<SearchPage, String>) -> Vec<Effect> {
        if self.pending.as_ref().is_some_and(|p| p.id == id) {
            let next = result.as_ref().ok().and_then(|p| p.next.clone());
            return self.loaded(id, result.map(|p| Items::Videos(p.videos)), next);
        }
        let Some(listing) = self.stack.iter_mut().find(|l| l.more == Some(id)) else { return Vec::new() };
        listing.more = None;
        match result {
            Ok(page) => {
                let hide_shorts = self.config.ui.hide_shorts;
                if let Items::Videos(videos) = &mut listing.items {
                    let seen: HashSet<String> = videos.iter().map(|v| v.id.clone()).collect();
                    let unwanted = |v: &Video| seen.contains(&v.id) || (hide_shorts && v.short);
                    videos.extend(page.videos.into_iter().filter(|v| !unwanted(v)));
                }
                listing.resort();
                listing.next = page.next;
                self.status = format!("{} · {}", listing.title, listing.items.len());
            }
            Err(error) => self.status = error,
        }
        Vec::new()
    }

    /// A page of my YouTube history: the first replaces what came before, the
    /// next ones add to it.
    pub(super) fn youtube_history_page(&mut self, id: u64, result: Result<HistoryPage, String>) {
        let Some(listing) = self.stack.iter_mut().find(|l| l.more == Some(id)) else { return };
        let first = listing.next.is_none();
        listing.more = None;
        match result {
            Ok(page) => {
                listing.next = page.next;
                if first {
                    self.youtube_history.clear();
                }
                self.watched.extend(page.videos.iter().map(|(v, _)| v.id.clone()));
                let entries = page.videos.into_iter().map(|(video, at)| HistoryEntry { video, at, position: None });
                self.youtube_history.extend(entries);
                self.sync_history();
                self.refilter_watched();
                let count = self.listing().map_or(0, |l| l.items.len());
                self.status = format!("{} · {count}", self.tr("Historial", "History"));
            }
            Err(error) => self.status = error,
        }
    }

    pub(super) fn loaded(&mut self, id: u64, result: Result<Items, String>, next: Option<String>) -> Vec<Effect> {
        let Some(pending) = self.pending.take_if(|p| p.id == id) else {
            return Vec::new(); // superseded by a newer request
        };
        self.loading = None;
        let mut items = match result {
            Ok(items) => items,
            Err(error) => {
                self.status = error;
                return Vec::new();
            }
        };
        // None of my channels in a whole feed: my channels are likely an old
        // copy of a stale login. Read them again once and filter again.
        if pending.filter == Filter::Mine
            && pending.kind == ListKind::Feed
            && !items.is_empty()
            && !self.subs_rechecked
            && self.logged_in()
            && let Items::Videos(videos) = &items
            && !videos.iter().any(|v| v.channel_id.as_ref().is_some_and(|c| self.subs.contains(c)))
        {
            self.subs_rechecked = true;
            self.loading = Some(pending.title.clone());
            self.status = self.tr("Releyendo tus canales…", "Reading your channels again…").into();
            self.recheck = Some((pending, items, next));
            return vec![Effect::LoadSubs];
        }
        if let Items::Results(hits) = &mut items
            && self.config.ui.hide_shorts
        {
            hits.retain(|h| !matches!(h, Hit::Video(v) if v.short));
        }
        if let Items::Videos(videos) = &mut items {
            // Not on a channel's Shorts page: they were asked for.
            let wanted = pending.keep_shorts || pending.tab == Some(ChannelTab::Shorts);
            if self.config.ui.hide_shorts && !wanted {
                videos.retain(|v| !v.short);
            }
            let mine = |v: &Video| v.channel_id.as_ref().is_some_and(|c| self.subs.contains(c));
            match pending.filter {
                Filter::None => {}
                Filter::Mine => videos.retain(mine),
                Filter::NotMine => videos.retain(|v| v.channel_id.is_some() && !mine(v)),
            }
            if pending.favorites_first {
                self.favorites_first(videos);
            }
        }
        if let Items::Channels(channels) = &mut items
            && pending.favorites_first
            && self.config.ui.favorites_first
        {
            // Most watched first; the rest keep their order.
            channels.sort_by_key(|c| std::cmp::Reverse(self.channel_views.get(&c.id).copied().unwrap_or(0)));
        }
        if let Items::Files(files, _) = &mut items
            && !matches!(pending.kind, ListKind::MusicList(_))
        {
            // A playlist keeps its own order.
            self.file_sort.sort(files);
        }
        self.status = if items.is_empty() {
            self.tr("Sin resultados", "No results").into()
        } else if let Items::Profiles(profiles) = &items {
            if profiles.iter().all(String::is_empty) {
                self.tr(
                    "No encontré navegadores: iniciá sesión en youtube.com con tu navegador, navegá un poco y \
                     volvé a Configuración → Sesión desde un navegador; o importá un cookies.txt",
                    "No browsers found: log in to youtube.com in your browser, browse a little and come back \
                     to Settings → Log in with a browser; or import a cookies.txt",
                )
                .into()
            } else {
                self.tr(
                    "Elegí con Enter el navegador donde entrás a YouTube",
                    "Press Enter on the browser you use YouTube in",
                )
                .into()
            }
        } else {
            format!("{} · {}", pending.title, items.len())
        };
        let origin = pending.effect.is_some().then(|| pending.clone());
        let mut listing = Listing { next, home: pending.home, origin, ..Listing::new(pending.title, items, pending.kind) };
        if listing.kind == ListKind::Feed
            && let Items::Videos(videos) = &listing.items
        {
            listing.all = Some(videos.clone());
            let hidden = filter_watched(&mut listing, &self.watched, self.show_watched);
            if hidden > 0 {
                let note = self.tr("vistos ocultos (v los muestra)", "watched hidden (v shows them)");
                self.status = format!("{} · {} · {hidden} {note}", listing.title, listing.items.len());
            }
        }
        if listing.home {
            self.status = format!("{} · {}", self.status, self.home_mode());
        }
        let keep = (listing.home && !listing.items.is_empty()).then(|| listing.clone());
        let music = matches!(listing.items, Items::Files(_, MediaKind::Music));
        let mut effects = Vec::new();
        if music && !self.logged_in() && !self.config.session.music_hinted {
            // Once: the music of a service needs a login, and Settings is where it is made.
            self.config.session.music_hinted = true;
            self.status = format!(
                "{} · {}",
                self.status,
                self.tr(
                    "no iniciaste sesión: en Ajustes → Cuenta podés conectarla para sumar tu música de YouTube",
                    "you are not logged in: connect your account in Settings → Account to add your YouTube music",
                )
            );
            effects.push(Effect::SaveSetting { table: "session", key: "music_hinted", value: SettingValue::Bool(true) });
        }
        if let Some(tab) = pending.tab {
            listing.channel_tab = tab;
            listing.channel_order = pending.order;
            if pending.order != ChannelOrder::Latest {
                self.status = format!("{} · {}", self.status, pending.order.label(self.lang()));
            }
            if let Some(last) = self.stack.last_mut() {
                *last = listing;
            }
        } else if pending.push {
            self.stack.push(listing);
            self.focus = Focus::List;
        } else {
            self.show(listing);
        }
        if let Some(listing) = keep {
            self.home_cache = Some((self.clock, listing));
        }
        effects
    }

    pub(super) fn show_system(&mut self) {
        let title = self.tr("Revisión del sistema", "System check").to_owned();
        if self.stack.last().is_none_or(|l| l.items != Items::System) {
            self.active = 0;
            self.stack.push(Listing::new(title, Items::System, ListKind::Plain));
            self.focus = Focus::List;
        }
    }

    /// Something needed missing (or yt-dlp too old): the check opens by
    /// itself with what to install; missing extras only get a line.
    pub(super) fn system_checked(&mut self, manager: Manager, checks: Vec<Check>) {
        let lacking: Vec<&str> =
            checks.iter().filter(|c| c.tool.required() && !c.ok()).map(|c| c.tool.program()).collect();
        let extras = checks.iter().filter(|c| !c.tool.required() && !c.ok()).count();
        let on_screen = self.stack.last().is_some_and(|l| l.items == Items::System);
        if !lacking.is_empty() {
            self.status =
                format!("⚠ {}: {}", self.tr("Falta o hay que actualizar", "Missing or outdated"), lacking.join(", "));
            self.show_system();
        } else if !on_screen && extras > 0 {
            let note = self.tr(
                "opcionales sin instalar · Configuración → Revisar el sistema",
                "optional tools not installed · Settings → Check the system",
            );
            self.status = format!("{extras} {note}");
        } else if on_screen {
            self.status = self.tr("Sistema revisado", "System checked").into();
        }
        self.system = Some((manager, checks));
    }

    /// A feed, and my YouTube history to hide what I already watched.
    pub(super) fn load_feed(&mut self, source: Source, title: String, filter: Filter) -> Vec<Effect> {
        let mut effects = self.load(source, title, filter, false, ListKind::Feed);
        if self.logged_in() && !self.show_watched {
            effects.push(Effect::LoadHistory);
        }
        effects
    }

    /// Hides or shows the watched videos of every feed.
    pub(super) fn refilter_watched(&mut self) {
        for listing in &mut self.stack {
            filter_watched(listing, &self.watched, self.show_watched);
        }
    }
}
