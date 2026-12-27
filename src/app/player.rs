//! State methods: player.

use super::*;

impl State {
    /// The first look at a restored tab asks for its details.
    pub(super) fn wake_tab(&mut self) -> Vec<Effect> {
        let sponsorblock = self.config.player.sponsorblock;
        let Some(tab) = self.active_tab_mut().filter(|t| t.restored) else { return Vec::new() };
        tab.restored = false;
        let id = tab.id;
        let Some(video) = tab.playback.video.as_ref().map(|v| v.id.clone()) else { return Vec::new() };
        let mut effects = vec![Effect::Watch { tab: id, video: video.clone() }];
        if sponsorblock {
            effects.push(Effect::Segments { tab: id, video });
        }
        effects
    }

    pub(super) fn play(&mut self, mut playback: Playback) -> Vec<Effect> {
        // Local music plays behind the list, in the player panel: no tab to go to.
        let music = playback.video.is_none() && playback.audio_only;
        if let Some(i) = self.tabs.iter().position(|t| t.playback.queue.first() == playback.queue.first()) {
            if !music {
                self.active = i + 1;
            }
            return Vec::new();
        }
        // Like a TV: the new video takes the place of whatever was playing.
        let mut closed = Vec::new();
        if music && let Some(old) = self.music.take() {
            self.remove_tab(old);
            closed.push(Effect::Close(old));
        }
        let before = self.active_tab().map(|t| t.id);
        if self.config.player.one_video && !music {
            for id in self.tabs.iter().map(|t| t.id).collect::<Vec<_>>() {
                self.remove_tab(id);
                closed.push(Effect::Close(id));
            }
        }
        // Full of tabs: one that already ended (its window was closed, or it
        // reached the end) makes room, the oldest first.
        if self.tabs.len() >= self.config.ui.max_tabs
            && let Some(old) = self.tabs.iter().find(|t| t.ended && Some(t.id) != self.music).map(|t| t.id)
        {
            self.remove_tab(old);
            closed.push(Effect::Close(old));
        }
        if self.tabs.len() >= self.config.ui.max_tabs {
            let (max, close) = (
                self.tr("Máximo de", "At most"),
                self.tr("pestañas: cerrá una con Ctrl+y + x", "tabs: close one with Ctrl+y + x"),
            );
            self.status = format!("{max} {} {close}", self.config.ui.max_tabs);
            return Vec::new();
        }
        let id = TabId(self.next_tab);
        self.next_tab += 1;
        let mut history = Vec::new();
        if let Some(video) = &playback.video {
            playback.start = playback.start.or_else(|| self.resume_at(&video.id));
            if let Some(start) = playback.start {
                self.status = format!("⏯ {} {}", self.tr("Sigue desde", "Resuming at"), clock(start));
            }
            history = self.remember(video.clone(), playback.start);
        }
        self.tabs.push(Tab::new(id, playback.clone()));
        self.active = self.tabs.len();
        if music {
            self.music = Some(id);
            self.active = before.and_then(|b| self.tabs.iter().position(|t| t.id == b)).map_or(0, |i| i + 1);
        }
        let mut effects = closed;
        effects.push(Effect::Open(id, playback.clone()));
        // Details fetched ahead while the selection rested on the video.
        let prefetched = playback.video.as_ref().and_then(|v| self.prefetched.take_if(|p| p.video == v.id));
        let has_prefetch = prefetched.is_some();
        if let Some(video) = &playback.video {
            self.watched.insert(video.id.clone());
            if prefetched.as_ref().is_none_or(|p| p.watch.is_none()) {
                effects.push(Effect::Watch { tab: id, video: video.id.clone() });
            }
            if self.config.ui.keep_history {
                effects.push(Effect::SaveWatched(video.id.clone()));
            }
        }
        if let Some(p) = prefetched {
            if let Some(watch) = p.watch {
                if let Some(rating) = watch.rating
                    && let Some(video) = &playback.video {
                        self.ratings.insert(video.id.clone(), rating);
                    }
                let token = watch.comments_token.clone();
                if let Some(tab) = self.tabs.last_mut() {
                    tab.watch = Some(watch);
                    tab.segments = p.segments;
                }
                if let Some(token) = token {
                    effects.push(Effect::Comments { tab: id, token });
                }
            } else if let Some(tab) = self.tabs.last_mut() {
                tab.segments = p.segments;
            }
        }
        effects.extend(history);
        if !has_prefetch
            && let Some(video) = playback.video.as_ref().filter(|_| self.config.player.sponsorblock) {
                effects.push(Effect::Segments { tab: id, video: video.id.clone() });
            }
        effects
    }

    /// `Ctrl+y r`: the video of the tab starts again at the same second, or the
    /// list on screen is asked for again.
    pub(super) fn reload(&mut self) -> Vec<Effect> {
        if self.active_tab().is_some() {
            if self.active_tab().is_some_and(|t| t.ended) {
                return self.replay();
            }
            self.status = self.tr("Recargando el video…", "Reloading the video…").into();
            return self.command(PlayerCommand::Quality(self.config.player.max_height));
        }
        let Some(listing) = self.stack.last() else {
            self.status = self.tr("No hay nada que recargar", "Nothing to reload").into();
            return Vec::new();
        };
        let Some(origin) = listing.origin.clone() else {
            self.status = self.tr("Esta vista no se recarga", "This view cannot be reloaded").into();
            return Vec::new();
        };
        let (tab, order) = (listing.channel_tab, listing.channel_order);
        let id = self.next_request;
        self.next_request += 1;
        self.status = format!("{} {}…", self.tr("Recargando", "Reloading"), origin.title);
        self.loading = Some(origin.title.clone());
        // `tab` makes the new list take the place of this one, with the stack under it kept.
        self.pending = Some(Pending { id, tab: Some(tab), order, push: false, ..origin.clone() });
        let effect = match origin.effect {
            Some(Effect::Load { source, limit, .. }) => Effect::Load { id, source, limit },
            Some(Effect::ScanMedia { kind, .. }) => Effect::ScanMedia { id, kind },
            Some(Effect::ListTrash { .. }) => Effect::ListTrash { id },
            Some(Effect::ListAmule { .. }) => Effect::ListAmule { id },
            Some(Effect::ListMusicLists { .. }) => Effect::ListMusicLists { id },
            Some(Effect::ReadMusicList { path, .. }) => Effect::ReadMusicList { id, path },
            Some(Effect::Search { query, .. }) => Effect::Search { id, query, next: None },
            _ => return Vec::new(),
        };
        vec![effect]
    }

    /// Plays the closed video of the active tab again, from where it was left.
    pub(super) fn replay(&mut self) -> Vec<Effect> {
        let resume = self.active_tab().and_then(|t| t.playback.video.as_ref()).and_then(|v| self.resume_at(&v.id));
        let Some(tab) = self.active_tab_mut().filter(|t| t.ended) else { return Vec::new() };
        let retry = std::mem::take(&mut tab.playback_failed);
        tab.ended = false;
        tab.on_related = false;
        tab.skipped.clear();
        tab.playback.start = if retry { resume.or(tab.playback.start) } else { resume };
        let (id, playback) = (tab.id, tab.playback.clone());
        if retry {
            self.status.clear();
        } else if let Some(start) = resume {
            self.status = format!("⏯ {} {}", self.tr("Sigue desde", "Resuming at"), clock(start));
        }
        vec![Effect::Open(id, playback)]
    }

    /// Plays the first unwatched Up next video in the same tab, if any.
    pub(super) fn autoplay(&mut self, id: TabId) -> Option<Vec<Effect>> {
        let index = self.tabs.iter().position(|t| t.id == id)?;
        self.tabs[index].playback.video.as_ref()?;
        let current = self.tabs[index].playback.video.as_ref().map(|v| v.id.clone());
        let open: Vec<String> =
            self.tabs.iter().filter_map(|t| t.playback.video.as_ref().map(|v| v.id.clone())).collect();
        // What I lined up goes before what YouTube suggests.
        let queued = self.queue.iter().find(|v| Some(&v.id) != current.as_ref() && !open.contains(&v.id)).cloned();
        let next = match queued {
            Some(video) => video,
            None if !self.config.player.autoplay => return None,
            None => self.tabs[index]
                .related_videos()
                .iter()
                .filter(|v| Some(&v.id) != current.as_ref())
                .filter(|v| !open.contains(&v.id))
                .find(|v| !self.watched.contains(&v.id))
                .or_else(|| self.tabs[index].related_videos().first())
                .cloned()?,
        };
        let start = self.resume_at(&next.id);
        let status = format!("▶ {}: {}", self.tr("A continuación", "Up next"), next.title);
        let history = self.remember(next.clone(), start);
        self.watched.insert(next.id.clone());
        let sponsorblock = self.config.player.sponsorblock;
        self.fullscreen = false;
        // Details fetched ahead while the video was up next.
        let prefetched = self.prefetched.take_if(|p| p.video == next.id);
        if let Some(rating) = prefetched.as_ref().and_then(|p| p.watch.as_ref()).and_then(|w| w.rating) {
            self.ratings.insert(next.id.clone(), rating);
        }
        let has_prefetch = prefetched.is_some();
        let (token, watch, segments) = match prefetched {
            Some(p) => (p.watch.as_ref().and_then(|w| w.comments_token.clone()), p.watch, p.segments),
            None => (None, None, Vec::new()),
        };
        let has_watch = watch.is_some();
        let playback = {
            let tab = &mut self.tabs[index];
            tab.playback = Playback::youtube(next.clone());
            tab.playback.start = start;
            tab.related = 0;
            tab.on_related = false;
            tab.skipped.clear();
            tab.comments = None;
            tab.comments_from = 0;
            tab.ended = false;
            tab.watch = watch;
            tab.segments = segments;
            tab.playback.clone()
        };
        self.status = status;
        let mut effects = vec![Effect::Open(id, playback)];
        if has_watch {
            if let Some(token) = token {
                effects.push(Effect::Comments { tab: id, token });
            }
        } else {
            effects.push(Effect::Watch { tab: id, video: next.id.clone() });
        }
        if self.config.ui.keep_history {
            effects.push(Effect::SaveWatched(next.id.clone()));
        }
        effects.extend(history);
        if !has_prefetch && sponsorblock {
            effects.push(Effect::Segments { tab: id, video: next.id });
        }
        Some(effects)
    }

    /// Removes a tab; the active one moves to its right neighbour, like browsers do.
    pub(super) fn remove_tab(&mut self, id: TabId) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        self.tabs.remove(i);
        if self.music == Some(id) {
            self.music = None;
        }
        let index = i + 1;
        if self.active > index {
            self.active -= 1;
        } else if self.active == index {
            self.active = index.min(self.tabs.len());
        }
    }

    pub(super) fn toggle_related(&mut self) -> Vec<Effect> {
        // The comments stay as they are, even if they were following this.
        let comments = self.config.ui.comments_hidden();
        let pinned = self.config.ui.hide_comments.is_none();
        self.config.ui.hide_comments = Some(comments);
        let hide = !self.config.ui.hide_related;
        self.config.ui.hide_related = hide;
        // The scroll position means something else now.
        for tab in &mut self.tabs {
            tab.comments_from = 0;
            tab.on_related = false;
        }
        let mut effects =
            vec![Effect::SaveSetting { table: "ui", key: "hide_related", value: SettingValue::Bool(hide) }];
        if pinned {
            let value = SettingValue::Bool(comments);
            effects.push(Effect::SaveSetting { table: "ui", key: "hide_comments", value });
        }
        effects
    }

    pub(super) fn toggle_comments(&mut self) -> Vec<Effect> {
        let hide = !self.config.ui.comments_hidden();
        self.config.ui.hide_comments = Some(hide);
        for tab in &mut self.tabs {
            tab.comments_from = 0;
        }
        vec![Effect::SaveSetting { table: "ui", key: "hide_comments", value: SettingValue::Bool(hide) }]
    }

    pub(super) fn command(&mut self, command: PlayerCommand) -> Vec<Effect> {
        // Reloading the video drops the voice that was added to it.
        if matches!(
            command,
            PlayerCommand::Language(_) | PlayerCommand::SubLang(_) | PlayerCommand::Quality(_) | PlayerCommand::Codec(_)
        ) && let Some(tab) = self.active_tab_mut()
        {
            tab.voice = None;
        }
        self.active_tab().map(|t| Effect::Command(t.id, command)).into_iter().collect()
    }
}
