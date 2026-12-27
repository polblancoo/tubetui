//! State methods: music.

use super::*;

impl State {
    pub(super) fn listen(&mut self) -> Vec<Effect> {
        if !self.on_related()
            && let Some(tab) = self.active_tab_mut().filter(|t| t.playback.video.is_some())
        {
            tab.playback.audio_only = !tab.playback.audio_only;
            if tab.ended {
                return self.replay();
            }
            let (id, playback) = (tab.id, tab.playback.clone());
            self.fullscreen = false;
            self.status = if playback.audio_only {
                self.tr("🎧 Solo audio · a vuelve al video", "🎧 Sound only · a brings the video back")
            } else {
                self.tr("Volviendo al video…", "Bringing the video back…")
            }
            .into();
            return vec![Effect::Reopen(id, playback)];
        }
        let Some(video) = self.selected_video().cloned() else { return Vec::new() };
        self.play(Playback { audio_only: true, ..Playback::youtube(video) })
    }

    /// The tab of the music playing behind the list, if it is still there.
    pub(super) fn music_tab(&self) -> Option<&Tab> {
        let id = self.music?;
        self.tabs.iter().find(|t| t.id == id)
    }

    /// The player panel shows: music is playing and the list is what is on screen.
    pub fn music_panel(&self) -> bool {
        // "Mis videos" has no use for it: the music plays on, out of sight.
        let videos = matches!(self.listing().map(|l| &l.items), Some(Items::Files(_, MediaKind::Video)));
        self.active == 0 && !videos && self.music_tab().is_some()
    }

    pub(super) fn music_command(&mut self, command: PlayerCommand) -> Vec<Effect> {
        self.music_tab().map(|t| Effect::Command(t.id, command)).into_iter().collect()
    }

    /// Pause or resume; a finished queue starts again from the top.
    pub(super) fn music_pause(&mut self) -> Vec<Effect> {
        let Some(tab) = self.music_tab() else { return Vec::new() };
        if tab.ended {
            let (id, playback) = (tab.id, tab.playback.clone());
            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                tab.ended = false;
            }
            return vec![Effect::Open(id, playback)];
        }
        self.music_command(PlayerCommand::TogglePause)
    }

    /// Stop: the music ends and the panel goes away.
    pub(super) fn music_stop(&mut self) -> Vec<Effect> {
        let Some(id) = self.music_tab().map(|t| t.id) else { return Vec::new() };
        self.remove_tab(id);
        self.vis.clear();
        vec![Effect::Close(id)]
    }
}
