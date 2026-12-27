//! State methods: amule.

use super::*;

impl State {
    /// The aMule list is what is on screen.
    pub fn amule_on_screen(&self) -> bool {
        self.active == 0
            && self.prompt.is_none()
            && self.confirm.is_none()
            && self.stack.last().is_some_and(|l| matches!(l.items, Items::Amule(_)))
    }

    /// Which page of aMule is on screen, if any.
    pub fn amule_tab(&self) -> Option<AmuleTab> {
        if self.active != 0 || self.prompt.is_some() || self.confirm.is_some() {
            return None;
        }
        match self.stack.last()?.items {
            Items::Amule(_) => Some(AmuleTab::Downloads),
            Items::AmuleSearch(_) => Some(AmuleTab::Search),
            Items::AmuleServers(..) => Some(AmuleTab::Servers),
            Items::AmuleDone(_) => Some(AmuleTab::Done),
            Items::AmuleSettings(_) => Some(AmuleTab::Settings),
            _ => None,
        }
    }

    pub(super) fn amule_servers_read(&mut self, result: Result<(Vec<crate::amule::Server>, Option<String>), String>) {
        let Some(listing) = self.stack.last_mut().filter(|l| matches!(l.items, Items::AmuleServers(..))) else { return };
        match result {
            Ok((mut servers, on)) => {
                crate::amule::sort_servers(&mut servers, self.amule_server_sort);
                self.amule_help.clear();
                listing.selected = listing.selected.min(servers.len().saturating_sub(1));
                listing.items = Items::AmuleServers(servers, on);
            }
            Err(_) if !self.amule_help.is_empty() => {}
            Err(error) => self.status = format!("❌ {error}"),
        }
    }

    /// What the list on screen needs to be read again (the downloads and the servers change on their own).
    pub fn amule_poll_effect(&self) -> Option<Effect> {
        match self.amule_tab()? {
            AmuleTab::Downloads => Some(Effect::PollAmule),
            AmuleTab::Servers => Some(Effect::ReadAmuleServers),
            _ => None,
        }
    }

    /// A finished download was found on disk: video or music plays in the player, other things are only located.
    pub(super) fn amule_file(&mut self, result: Result<PathBuf, String>) -> Vec<Effect> {
        let path = match result {
            Ok(path) => path,
            Err(error) => {
                self.status = format!("❌ {error}");
                return Vec::new();
            }
        };
        let Some(kind) = crate::media::kind_of(&path) else {
            self.status = format!("{} {}", self.tr("No es video ni música; está en", "Not a video or music; it is in"), path.display());
            return Vec::new();
        };
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let size = std::fs::metadata(&path).map_or(0, |m| m.len());
        let file = LocalFile { path, name, folder: "P2P".into(), size };
        match Playback::local(&[file], 0, kind) {
            Some(playback) => self.play(playback),
            None => Vec::new(),
        }
    }

    /// The step-by-step guide is what is on screen (aMule does not answer).
    pub fn amule_guide_showing(&self) -> bool {
        !self.amule_help.is_empty()
            && match self.stack.last().map(|l| &l.items) {
                Some(Items::Amule(downloads)) => downloads.is_empty(),
                Some(Items::AmuleServers(servers, _)) => servers.is_empty(),
                Some(Items::AmuleSettings(overview)) => overview.is_none(),
                _ => false,
            }
    }

    /// What the tab on screen has now goes into its place in the list of tabs.
    pub(super) fn amule_sync(&mut self) {
        let found = match self.stack.last().map(|l| &l.items) {
            Some(Items::AmuleSearch(found)) => Some(found.clone()),
            _ => None,
        };
        if self.amule_tab_at >= self.amule_tabs.len() {
            self.amule_tab_at = 0;
        }
        let tab = &mut self.amule_tabs[self.amule_tab_at];
        tab.query = self.amule_query.clone();
        tab.kind = self.amule_kind;
        tab.sort = self.amule_sort;
        if let Some(found) = found {
            tab.found = found;
        }
    }

    /// The tab at `amule_tab_at` takes the screen: its search, where it looks, its order and its results.
    pub(super) fn amule_load(&mut self) {
        let tab = self.amule_tabs[self.amule_tab_at].clone();
        self.amule_query = tab.query;
        self.amule_kind = tab.kind;
        self.amule_sort = tab.sort;
        if let Some(listing) = self.stack.last_mut().filter(|l| matches!(l.items, Items::AmuleSearch(_))) {
            let n = tab.found.len();
            listing.items = Items::AmuleSearch(tab.found);
            listing.selected = 0;
            self.status = if n == 0 {
                String::new()
            } else {
                format!("{n} {}", self.tr("resultados · Enter descarga", "results · Enter downloads"))
            };
        }
    }

    /// Every search has a tab of its own, so the ones before stay there: a tab that has not
    /// searched anything yet is used again, any other one is left and a new one opens.
    pub(super) fn start_amule_search(&mut self) {
        if !self.amule_query.is_empty() {
            self.amule_sync();
            self.amule_tabs.push(SearchTab { kind: self.amule_kind, ..SearchTab::default() });
            self.amule_tab_at = self.amule_tabs.len() - 1;
            self.amule_load();
        }
        self.start_prompt(Prompt::AmuleSearch, String::new());
    }

    pub(super) fn amule_searched(&mut self, result: Result<Vec<crate::amule::SearchResult>, String>) {
        let Some(listing) = self.stack.last_mut().filter(|l| matches!(l.items, Items::AmuleSearch(_))) else { return };
        match result {
            Ok(mut found) => {
                crate::amule::sort_results(&mut found, self.amule_sort);
                let n = found.len();
                listing.selected = 0;
                listing.items = Items::AmuleSearch(found);
                self.amule_sync();
                self.status = if n == 0 {
                    self.tr("aMule no encontró nada (¿está conectado a la red?)", "aMule found nothing (is it connected to the network?)").into()
                } else {
                    format!("{n} {}", self.tr("resultados · Enter descarga", "results · Enter downloads"))
                };
            }
            Err(error) => self.status = format!("❌ {error}"),
        }
    }

    pub(super) fn amule_overview(&mut self, result: Result<crate::amule::Overview, String>) {
        let Some(listing) = self.stack.last_mut().filter(|l| matches!(l.items, Items::AmuleSettings(_))) else { return };
        match result {
            Ok(overview) => listing.items = Items::AmuleSettings(Some(Box::new(overview))),
            Err(error) => self.status = format!("❌ {error}"),
        }
    }

    /// Enter on a row of the Settings tab: the two folders are typed, the last two rows act.
    pub(super) fn amule_setting_enter(&mut self, row: usize) -> Vec<Effect> {
        let connected = match self.stack.last().map(|l| &l.items) {
            Some(Items::AmuleSettings(Some(o))) => o.status.connection.ed2k_connected || o.status.connection.kad_connected,
            _ => false,
        };
        match row {
            3 => {
                let now = match self.stack.last().map(|l| &l.items) {
                    Some(Items::AmuleSettings(Some(o))) => o.dirs.incoming.clone(),
                    _ => self.config.amule.incoming_dir.clone(),
                };
                self.start_prompt(Prompt::AmuleIncoming, now);
                Vec::new()
            }
            4 => {
                let now = match self.stack.last().map(|l| &l.items) {
                    Some(Items::AmuleSettings(Some(o))) => o.dirs.temp.clone(),
                    _ => self.config.amule.temp_dir.clone(),
                };
                self.start_prompt(Prompt::AmuleTemp, now);
                Vec::new()
            }
            5 => vec![Effect::AmuleNetworks(!connected)],
            6 => vec![Effect::AmuleClear],
            _ => Vec::new(),
        }
    }

    /// `x` in the aMule list: the selected download, out of the queue (asks first).
    pub(super) fn ask_cancel_amule(&mut self) {
        let Some(Listing { items: Items::Amule(downloads), selected, .. }) = self.stack.last() else { return };
        if let Some(download) = downloads.get(*selected)
            && let Some(hash) = download.hash
        {
            self.confirm = Some(Confirm::CancelAmule { hash, name: download.name.clone() });
        }
    }

    /// Paused, resumed, cancelled or a link added: say it and read the queue again.
    pub(super) fn amule_changed(&mut self, result: Result<String, String>) -> Vec<Effect> {
        match result {
            Ok(done) => {
                self.status = format!("✓ {done}");
                // Read quietly, so the selection stays where it was.
                if self.amule_on_screen() {
                    return vec![Effect::PollAmule];
                }
                if self.amule_tab() == Some(AmuleTab::Settings) {
                    return vec![Effect::AmuleOverview];
                }
                if self.amule_tab() == Some(AmuleTab::Servers) {
                    return vec![Effect::ReadAmuleServers];
                }
            }
            Err(error) => self.status = format!("❌ {error}"),
        }
        Vec::new()
    }

    /// The queue came back from a background read: the list on screen takes it, keeping its place.
    pub(super) fn amule_polled(&mut self, result: Result<Vec<crate::amule::Download>, String>) {
        let Some(listing) = self.stack.last_mut().filter(|l| matches!(l.items, Items::Amule(_))) else { return };
        match result {
            Ok(mut downloads) => {
                crate::amule::sort_downloads(&mut downloads, self.amule_download_sort);
                self.amule_help.clear();
                listing.selected = listing.selected.min(downloads.len().saturating_sub(1));
                listing.items = Items::Amule(downloads);
            }
            // The guide is up: the reason is on screen already, and the list comes by itself once aMule answers.
            Err(_) if !self.amule_help.is_empty() => {}
            Err(error) => self.status = format!("❌ {error}"),
        }
    }
}
