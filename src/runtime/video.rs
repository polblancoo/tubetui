//! Opening, placing and stopping the players.

use super::*;

impl Runtime {
    /// Videos playing a SponsorBlock segment not skipped yet.
    pub(crate) fn segments_to_skip(&self) -> Vec<Action> {
        (self.state.tabs.iter().filter(|t| !t.segments.is_empty()))
            .filter_map(|tab| {
                let position = self.players.get(&tab.id)?.info().position?;
                let index = tubetui::sponsorblock::to_skip(&tab.segments, position, &tab.skipped)?;
                Some(Action::SkipSegment(tab.id, index))
            })
            .collect()
    }

    /// Videos whose audio is not in the configured voice language, not
    /// translated yet.
    pub(crate) fn voices_to_translate(&self) -> Vec<Action> {
        let wanted = self.state.config.player.voice.as_str();
        if wanted.is_empty() {
            return Vec::new();
        }
        (self.state.tabs.iter().filter(|t| !t.voice_tried && !t.translating && t.voice.is_none()))
            .filter_map(|tab| {
                let audio = self.players.get(&tab.id)?.info().audio_lang;
                let audio = audio.as_deref().filter(|a| !a.is_empty() && *a != "und")?;
                (!tubetui::config::same_language(audio, wanted)).then_some(Action::AutoVoice(tab.id))
            })
            .collect()
    }

    /// Where the YouTube video of tab `id` is, to resume it later.
    pub(crate) fn stopped(&self, id: TabId) -> Option<Action> {
        let info = self.players.get(&id)?.info();
        let video = self.videos.get(&id)?.id.clone();
        let seconds = |s: Option<f64>| s.filter(|s| s.is_finite() && *s >= 0.0).map(|s| s as u32);
        Some(Action::Stopped { video, position: seconds(info.position), duration: seconds(info.duration) })
    }

    /// The video played to the end, not closed halfway.
    pub(crate) fn is_finished(position: Option<f64>, duration: Option<f64>) -> bool {
        match (position, duration) {
            (Some(pos), Some(dur)) if pos.is_finite() && dur.is_finite() && dur > 0.0 && pos >= 30.0 => {
                dur - pos < 30.0 || pos / dur > 0.95
            }
            _ => false,
        }
    }

    /// A live YouTube stream plays better through streamlink than through
    /// yt-dlp. Asks it for the address in a thread (it takes a few seconds) and
    /// answers with `Action::LiveSource`. False when this playback is not that case.
    pub(crate) fn resolve_live(&self, id: TabId, playback: &Playback) -> bool {
        let Some(video) = playback.video.as_ref().filter(|v| v.live == Live::Now) else { return false };
        if playback.queue != [video.url()] {
            return false;
        }
        let Some(streamlink) = tubetui::doctor::find("streamlink") else { return false };
        let (url, max_height) = (video.url(), self.state.config.player.max_height);
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let source = player::streamlink_url(&streamlink, &url, max_height);
            let _ = tx.send(Action::LiveSource(id, source));
        });
        true
    }

    /// With fast playback on, asks YouTube for the streams in a thread and
    /// answers with `Action::FastSource`. False when this playback is not one
    /// it can try: a live stream, a local file, or a voice to translate (which
    /// needs the language mpv gets from yt-dlp).
    pub(crate) fn resolve_fast(&self, id: TabId, playback: &Playback) -> bool {
        let config = &self.state.config.player;
        let Some(video) = playback.video.as_ref().filter(|v| v.live == Live::No) else { return false };
        if !config.fast || !config.voice.is_empty() || playback.queue != [video.url()] {
            return false;
        }
        let (video, config, mode) = (video.id.clone(), config.clone(), self.mode());
        let (playback, tx) = (playback.clone(), self.tx.clone());
        std::thread::spawn(move || {
            let started = Instant::now();
            let direct = tubetui::fast::resolve(&video, &config, mode, playback.audio_only);
            dbg(|| match &direct {
                Ok(_) => format!("fast {video}: {:?}", started.elapsed()),
                Err(why) => format!("fast {video}: {why}; using yt-dlp"),
            });
            let _ = tx.send(Action::FastSource(id, playback, direct.ok()));
        });
        true
    }

    /// Restarts a tab's player at the second it was at.
    pub(crate) fn reopen(&mut self, id: TabId, mut playback: Playback, screen: Rect) {
        let Some(player) = self.players.get(&id) else { return };
        let info = player.info();
        playback.start = info.position.filter(|p| p.is_finite() && *p > 1.0).map(|p| p as u32);
        let with_cookies = player.used_cookies();
        let history_generation = self.videos.get(&id).and_then(|video| video.history_generation);
        self.stop(id);
        if !self.resolve_live(id, &playback) && (with_cookies || !self.resolve_fast(id, &playback)) {
            self.open_with_history(id, &playback, with_cookies, None, screen, history_generation);
        }
    }

    /// Fast playback that ended before playing: try again through yt-dlp.
    pub(crate) fn retry_with_yt_dlp(&mut self, screen: Rect) {
        let failed: Vec<TabId> = (self.players.iter_mut())
            .filter_map(|(id, p)| (p.is_direct() && p.opening().is_some() && p.has_exited()).then_some(*id))
            .collect();
        for id in failed {
            self.players.remove(&id);
            let Some(playback) = self.state.tabs.iter().find(|t| t.id == id).map(|t| t.playback.clone()) else {
                continue;
            };
            let history_generation = self.videos.remove(&id).and_then(|video| video.history_generation);
            dbg(|| format!("retry {id:?} with yt-dlp"));
            self.open_with_history(id, &playback, false, None, screen, history_generation);
        }
    }

    /// Starts mpv for a tab. Videos open without the login: yt-dlp takes
    /// several times longer with cookies (measured 7 s against 23 s), and
    /// only a few videos (age-restricted, members-only, private) need them.
    pub(crate) fn open(&mut self, id: TabId, playback: &Playback, with_cookies: bool, direct: Option<&Direct>, screen: Rect) {
        let history_generation = (self.state.config.player.sync_youtube_history
            && !self.session_pending
            && self.cookies.is_some()
            && PlayingVideo::eligible(playback))
        .then(|| self.history_sync.epoch.permit().generation());
        self.open_with_history(id, playback, with_cookies, direct, screen, history_generation);
    }

    pub(crate) fn open_with_history(
        &mut self,
        id: TabId,
        playback: &Playback,
        with_cookies: bool,
        direct: Option<&Direct>,
        screen: Rect,
        history_generation: Option<u64>,
    ) {
        if self.mode() == Mode::Overlay {
            self.grid = player::grid_origin(player::cell_size());
        } else if self.state.config.player.mode == PlayerMode::Overlay
            && !playback.audio_only
            && let Some(why) =
                player::overlay_problem(|key| std::env::var(key).ok(), &self.x11_missing, self.state.lang())
        {
            self.state.status = why;
        }
        let geometry = ui::video_area(&self.state, screen).map(|a| Geometry::new(a, player::cell_size())).map(|g| {
            match self.grid.filter(|_| self.mode() == Mode::Overlay) {
                Some(grid) => g.on_screen(grid),
                None => g,
            }
        });
        let player_jar = self.cookies.as_deref().filter(|_| with_cookies).map(session::player_jar);
        let launch = Launch {
            config: &self.state.config.player,
            mode: self.mode(),
            cookies: player_jar.as_deref(),
            queue: &playback.queue,
            audio_only: playback.audio_only,
            start: playback.start,
            direct,
        };
        match Player::spawn(&launch, geometry, history_generation.is_some()) {
            Ok(p) => {
                // Start anonymous extraction first. A refresh during launch
                // invalidates this permission rather than rebinding the video.
                let history_generation = history_generation.and_then(|generation| {
                    self.cookies
                        .as_deref()
                        .and_then(|source| self.history_sync.prepare(source, &self.paths.cache, generation))
                });
                let video = PlayingVideo::new(playback, history_generation);
                self.players.insert(id, p);
                if let Some(video) = video {
                    self.videos.insert(id, video);
                }
            }
            Err(e) => {
                let failed = self.tr("No se pudo iniciar mpv", "Could not start mpv");
                self.send(Action::PlayerClosed(id, Some(format!("{failed}: {e}")), false))
            }
        }
    }

    /// A video that ended before playing may need the login: try once more with it.
    pub(crate) fn retry_with_cookies(&mut self, id: TabId, screen: Rect) -> bool {
        if self.cookies.is_none() || !self.players.get(&id).is_some_and(|p| !p.used_cookies() && p.opening().is_some())
        {
            return false;
        }
        let Some(playback) = self.state.tabs.iter().find(|t| t.id == id).map(|t| t.playback.clone()) else {
            return false;
        };
        self.players.remove(&id);
        let history_generation = self.videos.remove(&id).and_then(|video| video.history_generation);
        dbg(|| format!("retry {id:?} with cookies"));
        self.open_with_history(id, &playback, true, None, screen, history_generation);
        true
    }

    /// Removes every image from the screen (videos and the thumbnail).
    pub(crate) fn clear_images(&mut self) {
        player::clear_images();
        self.thumbs.forget();
    }

    /// Stops the player of `id` without waiting for mpv to exit: a frozen UI
    /// makes people press the close key again and lose another tab.
    pub(crate) fn stop(&mut self, id: TabId) {
        if let Some(action) = self.stopped(id) {
            self.send(action);
        }
        self.videos.remove(&id);
        let Some(mut player) = self.players.remove(&id) else { return };
        // No more frames; the last one would stay on top of everything.
        if player.hide(false) {
            self.clear_images();
            self.clear_at = Some(Instant::now() + LATE_FRAME);
        }
        self.closing.push(std::thread::spawn(move || drop(player)));
    }

    /// Configured folders for `kind`, or the system's videos / music folder.
    /// The music playing behind the list: its clock, its title and the
    /// visualizer's bars for this frame.
    pub(crate) fn update_music(&mut self) {
        self.music_animating = false;
        let player = self.state.music.filter(|_| self.state.music_panel()).and_then(|id| self.players.get(&id));
        let Some(mut info) = player.map(Player::info) else {
            self.state.music_info = None;
            return;
        };
        while let Ok((path, pcm)) = self.pcm_rx.try_recv() {
            if let Some(pcm) = pcm {
                self.pcm = Some((path, Arc::new(pcm)));
            }
        }
        // mpv reports the position a few times a second: the clock runs in between.
        if let Some(position) = info.position {
            if self.music_clock.is_none_or(|(last, _)| (last - position).abs() > 1e-6) {
                self.music_clock = Some((position, Instant::now()));
            }
            if let (false, Some((last, at))) = (info.paused, self.music_clock) {
                info.position = Some(last + at.elapsed().as_secs_f64().min(1.0));
            }
        }
        if let Some(path) = info.path.clone().filter(|p| *p != self.music_path) {
            self.state.now = tubetui::media::local_file(Path::new(&path))
                .map_or_else(|| path.clone(), |f| format!("{} · {}", f.folder, f.name));
            self.music_path = path.clone();
            self.state.vis.clear();
            if self.pcm_asked != path {
                self.pcm_asked = path.clone();
                let tx = self.pcm_tx.clone();
                std::thread::spawn(move || {
                    let pcm = tubetui::spectrum::decode(Path::new(&path));
                    let _ = tx.send((path, pcm));
                });
            }
        }
        if let (Some((path, pcm)), Some(position), false) = (&self.pcm, info.position, info.paused)
            && info.path.as_ref() == Some(path)
        {
            let bars = tubetui::spectrum::bands(pcm, position, 48);
            self.state.vis = tubetui::spectrum::smooth(&self.state.vis, &bars);
        }
        self.music_animating = !info.paused && !self.state.vis.is_empty();
        self.state.music_info = Some(info);
    }

    /// Shows the active tab's video where the layout left room and hides the
    /// rest. Only the last video watched may keep sounding in the background.
    pub(crate) fn place_videos(&mut self, screen: Rect) {
        let active = self.state.active_tab().map(|t| t.id);
        if active.is_some() {
            self.last_watched = active;
        }
        let audible = self.last_watched.filter(|_| self.state.config.player.background_audio || active.is_some());
        let overlay = self.mode() == Mode::Overlay;
        if overlay && self.grid.is_none() {
            self.grid = player::grid_origin(player::cell_size());
        }
        let geometry = ui::video_area(&self.state, screen)
            .filter(|_| self.resized_at.is_none() && !(overlay && self.away))
            .map(|a| Geometry::new(a, player::cell_size()))
            .map(|g| match self.grid.filter(|_| overlay) {
                Some(grid) => g.on_screen(grid),
                None => g,
            });
        let mut hidden_any = false;
        for (id, p) in &mut self.players {
            match geometry.filter(|_| Some(*id) == active) {
                Some(g) => p.show(g),
                None => hidden_any |= p.hide(Some(*id) == audible),
            }
        }
        if hidden_any {
            self.clear_images();
            self.clear_at = Some(Instant::now() + LATE_FRAME);
        }
    }
}
