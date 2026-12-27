//! State methods: social.

use super::*;

impl State {
    pub(super) fn session_ready(&mut self, subs: Result<HashSet<String>, String>) -> Vec<Effect> {
        self.home_cache = None;
        match subs {
            Ok(subs) => {
                self.status = if self.logged_in() {
                    let (session, channels) = (self.tr("Sesión", "Login"), self.tr("canales", "channels"));
                    format!("{session}: {} · {} {channels}", self.session_label(), subs.len())
                } else {
                    self.tr("Sin sesión", "Not logged in").into()
                };
                self.subs = if !self.logged_in() && subs.is_empty() { self.local_ids() } else { subs };
                let mut effects = vec![Effect::SaveSubs(self.subs.clone())];
                // The feed waiting for them, unless something else is loading now.
                if let Some((pending, items, next)) = self.recheck.take()
                    && self.pending.is_none()
                    && self.loading.as_ref() == Some(&pending.title)
                {
                    let id = pending.id;
                    self.pending = Some(pending);
                    effects.extend(self.loaded(id, Ok(items), next));
                }
                effects
            }
            Err(error) => {
                self.status = error;
                if let Some((pending, ..)) = self.recheck.take()
                    && self.loading.as_ref() == Some(&pending.title)
                {
                    self.loading = None;
                }
                Vec::new()
            }
        }
    }

    pub(super) fn toggle_later(&mut self) -> Vec<Effect> {
        let Some(video) = self.selected_video().cloned() else { return Vec::new() };
        if let Some(i) = self.later.iter().position(|v| v.id == video.id) {
            self.later.remove(i);
            self.status =
                format!("🗑 {}: {}", self.tr("Quitado de Ver después", "Removed from Watch later"), video.title);
        } else {
            self.status = format!("🕒 {}: {}", self.tr("Guardado para después", "Saved for later"), video.title);
            self.later.insert(0, video);
        }
        for listing in self.stack.iter_mut().filter(|l| l.kind == ListKind::Later) {
            listing.items = Items::Videos(self.later.clone());
            listing.selected = listing.selected.min(self.later.len().saturating_sub(1));
        }
        vec![Effect::SaveLater(self.later.clone())]
    }

    pub(super) fn toggle_queue(&mut self) {
        let Some(video) = self.selected_video().cloned() else { return };
        if let Some(i) = self.queue.iter().position(|v| v.id == video.id) {
            self.queue.remove(i);
            self.status = format!("🗑 {}: {}", self.tr("Quitado de la cola", "Removed from the queue"), video.title);
        } else {
            self.status = format!(
                "➕ {} ({}): {}",
                self.tr("En la cola", "Queued"),
                self.queue.len() + 1,
                video.title
            );
            self.queue.push(video);
        }
        self.sync_queue();
    }

    pub(super) fn sync_queue(&mut self) {
        for listing in self.stack.iter_mut().filter(|l| l.kind == ListKind::Queue) {
            listing.items = Items::Videos(self.queue.clone());
            listing.selected = listing.selected.min(self.queue.len().saturating_sub(1));
        }
    }

    pub(super) fn toggle_subscription(&mut self) -> Vec<Effect> {
        let Some((channel_id, name, _)) = self.selected_channel() else {
            if self.selected_video().is_some() {
                self.status = self.tr("Este video no tiene canal", "This video has no channel").into();
            }
            return Vec::new();
        };
        if self.subs.contains(&channel_id) {
            self.confirm = Some(Confirm::Unsubscribe { channel_id, name });
            Vec::new()
        } else if !self.logged_in() {
            let url = format!("https://www.youtube.com/channel/{channel_id}");
            self.status = format!("✓ {} {name}", self.tr("Suscripto en este equipo a", "Subscribed on this computer to"));
            self.subs.insert(channel_id.clone());
            self.local_channels.push(Channel { id: channel_id, name, url, ..Channel::default() });
            vec![Effect::SaveLocalChannels(self.local_channels.clone())]
        } else {
            self.status = format!("{} {name}…", self.tr("Suscribiendo a", "Subscribing to"));
            vec![Effect::Subscribe { channel_id, name, subscribe: true }]
        }
    }

    /// Without a login, the channels followed on this computer stand in.
    pub(super) fn uses_local_channels(&self) -> bool {
        !self.logged_in() && !self.local_channels.is_empty()
    }

    pub(super) fn local_ids(&self) -> HashSet<String> {
        self.local_channels.iter().map(|c| c.id.clone()).collect()
    }

    pub(super) fn unsubscribe_locally(&mut self, channel_id: String, name: String) -> Vec<Effect> {
        self.local_channels.retain(|c| c.id != channel_id);
        let mut effects = self.apply(Action::SubscriptionDone { channel_id, name, result: Ok(false) });
        effects.push(Effect::SaveLocalChannels(self.local_channels.clone()));
        effects
    }

    pub(super) fn rate(&mut self, rating: Rating) -> Vec<Effect> {
        let Some(video) = self.selected_video() else { return Vec::new() };
        if !self.logged_in() {
            let hint =
                self.tr("Sin sesión: elegí un navegador en Configuración", "Not logged in: pick a browser in Settings");
            self.status = hint.into();
            return Vec::new();
        }
        let (id, title) = (video.id.clone(), video.title.clone());
        let current = self.ratings.get(&id).copied().unwrap_or_default();
        let rating = if current == rating { Rating::None } else { rating };
        vec![Effect::Rate { video: id, title, rating }]
    }

    pub(super) fn rated(&mut self, video: String, title: String, rating: Rating, result: Result<(), String>) {
        if let Err(error) = result {
            self.status = format!("❌ {} {title}: {error}", self.tr("No se pudo votar", "Could not vote on"));
            return;
        }
        let done = match rating {
            Rating::Like => self.tr("👍 Te gusta", "👍 Liked"),
            Rating::Dislike => self.tr("👎 No te gusta", "👎 Disliked"),
            Rating::None => self.tr("Voto quitado", "Vote taken back"),
        };
        self.status = format!("{done}: {title}");
        self.ratings.insert(video, rating);
    }

    pub(super) fn subscription_done(&mut self, channel_id: String, name: String, result: Result<bool, String>) -> Vec<Effect> {
        match result {
            Ok(true) => {
                self.subs.insert(channel_id);
                self.status = format!("🔔 {}: {name}", self.tr("Suscripto", "Subscribed"));
            }
            Ok(false) => {
                self.subs.remove(&channel_id);
                self.status = format!("🔕 {}: {name}", self.tr("Desuscripto", "Unsubscribed"));
                for listing in self.stack.iter_mut().filter(|l| l.kind == ListKind::MyChannels) {
                    if let Items::Channels(channels) = &mut listing.items {
                        channels.retain(|c| c.id != channel_id);
                        listing.selected = listing.selected.min(channels.len().saturating_sub(1));
                    }
                }
            }
            Err(error) => {
                let failed = self.tr("No se pudo cambiar la suscripción a", "Could not change the subscription to");
                self.status = format!("❌ {failed} {name}: {error}");
                return Vec::new();
            }
        }
        vec![Effect::SaveSubs(self.subs.clone())]
    }
}
