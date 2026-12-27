//! State methods: history.

use super::*;

impl State {
    /// The history is on screen, with the keys: `/` searches in it.
    pub(super) fn history_open(&self) -> bool {
        self.active == 0 && self.focus == Focus::List && self.listing().is_some_and(|l| l.kind == ListKind::History)
    }

    /// Where I left `id`, if it is worth resuming.
    pub fn resume_at(&self, id: &str) -> Option<u32> {
        self.history.iter().find(|e| e.video.id == id).and_then(|e| e.position)
    }

    /// Puts `video` first in the history.
    pub(super) fn remember(&mut self, video: Video, position: Option<u32>) -> Vec<Effect> {
        // Playing a queued video takes it off the queue.
        if self.queue.iter().any(|v| v.id == video.id) {
            self.queue.retain(|v| v.id != video.id);
            self.sync_queue();
        }
        if !self.config.ui.keep_history {
            return Vec::new();
        }
        self.history.retain(|e| e.video.id != video.id);
        self.history.insert(0, HistoryEntry { video, at: self.clock, position });
        self.history.truncate(HISTORY_MAX);
        self.sync_history();
        vec![Effect::SaveHistory(self.history.clone())]
    }

    /// Takes the selected video out of the history.
    pub(super) fn forget_selected(&mut self) -> Vec<Effect> {
        let Some(video) = self.selected_video().cloned() else { return Vec::new() };
        let on_youtube = self.youtube_history.iter().any(|e| e.video.id == video.id);
        self.history.retain(|e| e.video.id != video.id);
        self.youtube_history.retain(|e| e.video.id != video.id);
        self.sync_history();
        self.status = format!("🗑 {}: {}", self.tr("Quitado del historial", "Removed from history"), video.title);
        if on_youtube {
            let note = self.tr("(en YouTube sigue en tu historial)", "(still in your YouTube history)");
            self.status = format!("{} {note}", self.status);
        }
        vec![Effect::SaveHistory(self.history.clone())]
    }

    /// What "Mis recomendados" shows, and how to switch.
    pub(super) fn home_mode(&self) -> &'static str {
        if self.config.ui.home_all {
            self.tr(
                "todo lo que recomienda YouTube (t: solo mis canales)",
                "all YouTube recommends (t: only my channels)",
            )
        } else {
            self.tr("solo de mis canales (t: todo, como YouTube)", "only my channels (t: all, as on YouTube)")
        }
    }

    /// "Historial": what I watched in tubetui and on YouTube, newest first.
    pub fn history_entries(&self) -> Vec<HistoryEntry> {
        let mut entries = self.history.clone();
        let mine: HashSet<&str> = self.history.iter().map(|e| e.video.id.as_str()).collect();
        entries.extend(self.youtube_history.iter().filter(|e| !mine.contains(e.video.id.as_str())).cloned());
        entries.sort_by_key(|e| std::cmp::Reverse(e.at));
        entries
    }

    /// When I last watched `id`, in tubetui or on YouTube.
    pub fn watched_at(&self, id: &str) -> Option<i64> {
        let local = self.history.iter().find(|e| e.video.id == id).map(|e| e.at);
        local.or_else(|| self.youtube_history.iter().find(|e| e.video.id == id).map(|e| e.at))
    }

    /// Shown history lists follow `self.history`, the selection staying on its video.
    /// Live videos, then the recent ones of my favorite channels, then the rest.
    pub(super) fn favorites_first(&self, videos: &mut [Video]) {
        let recent = self.clock - FAVORITE_FRESH_DAYS * 86_400;
        videos.sort_by_key(|v| match v.live {
            crate::domain::Live::Now => 0,
            _ if self.is_favorite(v) && v.published.is_some_and(|t| t >= recent) => 1,
            _ => 2,
        });
    }

    /// A video from one of the channels I watch most.
    pub fn is_favorite(&self, video: &Video) -> bool {
        video.channel_id.as_ref().is_some_and(|c| self.favorites.contains(c))
    }

    /// Counts again what I watched of each channel (after the history changes).
    pub fn refresh_favorites(&mut self) {
        self.channel_views = crate::domain::channel_views(&self.history, self.clock - FAVORITE_DAYS * 86_400);
        self.favorites = if self.config.ui.favorites_first {
            crate::domain::favorite_channels(&self.channel_views, FAVORITE_MIN, FAVORITES_MAX)
        } else {
            HashSet::new()
        };
    }

    pub(super) fn sync_history(&mut self) {
        self.refresh_favorites();
        let videos: Vec<Video> = self.history_entries().into_iter().map(|e| e.video).collect();
        for listing in self.stack.iter_mut().filter(|l| l.kind == ListKind::History) {
            let current = match &listing.items {
                Items::Videos(shown) => shown.get(listing.selected).map(|v| v.id.clone()),
                _ => None,
            };
            let at = listing.selected;
            let filter = std::mem::take(&mut listing.filter);
            listing.source = None;
            listing.items = Items::Videos(videos.clone());
            listing.set_filter(&filter);
            let Items::Videos(shown) = &listing.items else { continue };
            listing.selected = current
                .and_then(|id| shown.iter().position(|v| v.id == id))
                .unwrap_or(at.min(shown.len().saturating_sub(1)));
        }
    }

    /// The first check only learns what is there; later ones tell what is new.
    pub(super) fn subs_polled(&mut self, result: Result<Vec<Video>, String>) -> Vec<Effect> {
        let Ok(videos) = result else { return Vec::new() };
        let videos: Vec<Video> = videos
            .into_iter()
            .filter(|v| v.live != crate::domain::Live::Upcoming && !(self.config.ui.hide_shorts && v.short))
            .collect();
        let Some(known) = &mut self.known_subs else {
            self.known_subs = Some(videos.into_iter().map(|v| v.id).collect());
            return Vec::new();
        };
        let mut new: Vec<Video> =
            videos.into_iter().filter(|v| known.insert(v.id.clone()) && !self.watched.contains(&v.id)).collect();
        if new.is_empty() {
            return Vec::new();
        }
        // My favorite channels are named first.
        new.sort_by_key(|v| !self.is_favorite(v));
        let star = |v: &Video| if self.is_favorite(v) { "⭐ " } else { "" };
        let message = match new.as_slice() {
            [one] => format!("🔔 {}{}: {}", star(one), one.channel, one.title),
            [first, ..] if self.is_favorite(first) => format!(
                "🔔 ⭐ {}: {} (+{} {})",
                first.channel,
                first.title,
                new.len() - 1,
                self.tr("más de tus canales", "more from your channels")
            ),
            many => format!(
                "🔔 {} {}",
                many.len(),
                self.tr("videos nuevos de tus canales", "new videos from your channels")
            ),
        };
        self.status = format!("{message} · {}", self.tr("mirá Suscripciones", "see Subscriptions"));
        self.fresh.extend(new);
        vec![Effect::Notify(message)]
    }
}
