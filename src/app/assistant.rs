//! State methods: assistant.

use super::*;

impl State {
    /// `T`: the next voice translation for the active video, or none.
    pub(super) fn cycle_voice(&mut self) -> Vec<Effect> {
        let lang = self.lang();
        let Some((id, video, translating, voice)) =
            self.active_tab().map(|t| (t.id, t.playback.video.clone(), t.translating, t.voice))
        else {
            return Vec::new();
        };
        let Some(video) = video else {
            self.status =
                lang.pick("Solo los videos de YouTube se traducen", "Only YouTube videos can be translated").into();
            return Vec::new();
        };
        if video.live != crate::domain::Live::No {
            self.status = lang.pick("Un directo no se puede traducir", "A live stream can't be translated").into();
            return Vec::new();
        }
        if translating {
            self.status = lang.pick("Ya se está traduciendo…", "Already translating…").into();
            return Vec::new();
        }
        // The configured language comes first, then the other one, then none.
        let first = if self.config.player.voice == "en" { "en" } else { "ru" };
        let first = if self.config.player.voice.is_empty() { "en" } else { first };
        let second = if first == "en" { "ru" } else { "en" };
        let next = match voice {
            None => Some(first),
            Some(v) if v == first => Some(second),
            Some(_) => None,
        };
        if let Some(tab) = self.active_tab_mut() {
            tab.voice = None;
            tab.voice_tried = true;
            tab.translating = next.is_some();
        }
        match next {
            Some(code) => {
                self.status = translating_voice(code, lang);
                vec![Effect::Voice(id, None), Effect::Translate { tab: id, url: video.url(), lang: code }]
            }
            None => {
                self.status = lang.pick("Voz traducida quitada", "Translated voice off").into();
                vec![Effect::Voice(id, None)]
            }
        }
    }

    /// The video of tab `id` plays in another language than the configured
    /// voice: translate it, once.
    pub(super) fn auto_voice(&mut self, id: TabId) -> Vec<Effect> {
        let lang = self.lang();
        let code = match self.config.player.voice.as_str() {
            "en" => "en",
            "ru" => "ru",
            _ => return Vec::new(),
        };
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else { return Vec::new() };
        let Some(video) = tab.playback.video.clone().filter(|v| v.live == crate::domain::Live::No) else {
            return Vec::new();
        };
        if tab.voice_tried || tab.translating || tab.voice.is_some() {
            return Vec::new();
        }
        tab.voice_tried = true;
        tab.translating = true;
        self.status = translating_voice(code, lang);
        vec![Effect::Translate { tab: id, url: video.url(), lang: code }]
    }

    /// `S`: a summary of the video from its subtitles, written by the model in `[ai]`.
    pub(super) fn summarize(&mut self) -> Vec<Effect> {
        if self.config.ai.model.trim().is_empty() {
            self.status = self
                .tr(
                    "Resumen con IA apagado: poné [ai] model = \"…\" en config.toml (ver el README)",
                    "AI summary is off: set [ai] model = \"…\" in config.toml (see the README)",
                )
                .into();
            return Vec::new();
        }
        let language = if self.lang() == Lang::Es { "Spanish" } else { "English" };
        let ai = self.config.ai.clone();
        let languages = [self.config.player.sub_lang.clone(), "en".to_owned()];
        let Some(tab) = self.active_tab_mut() else { return Vec::new() };
        let Some(video) = tab.playback.video.clone() else { return Vec::new() };
        if tab.summarizing {
            return Vec::new();
        }
        let Some(lines) = tab.transcript.clone() else {
            if tab.transcribing {
                tab.summarize_after = true;
                return Vec::new();
            }
            tab.transcribing = true;
            tab.summarize_after = true;
            let id = tab.id;
            let mut langs = languages.to_vec();
            langs.dedup();
            self.status = self.tr("✨ Leyendo los subtítulos…", "✨ Reading the subtitles…").into();
            return vec![Effect::Transcript { tab: id, video: video.id, langs }];
        };
        tab.summarizing = true;
        let id = tab.id;
        self.status = self.tr("✨ Escribiendo el resumen…", "✨ Writing the summary…").into();
        vec![Effect::Summarize {
            tab: id,
            title: video.title,
            transcript: crate::ai::prepare(&lines),
            ai,
            language,
        }]
    }

    /// `F`: asks for what the video says the first time, then asks what to look for.
    pub(super) fn transcript_search(&mut self) -> Vec<Effect> {
        let languages = [self.config.player.sub_lang.clone(), "en".to_owned()];
        let Some(tab) = self.active_tab_mut() else { return Vec::new() };
        let Some(video) = tab.playback.video.as_ref().map(|v| v.id.clone()) else { return Vec::new() };
        if tab.transcript.is_some() {
            self.prompt = Some(Prompt::Transcript);
            self.query.clear();
            return Vec::new();
        }
        if tab.transcribing {
            return Vec::new();
        }
        tab.transcribing = true;
        let id = tab.id;
        self.status = self.tr("Leyendo lo que dice el video…", "Reading what the video says…").into();
        let mut langs = languages.to_vec();
        langs.dedup();
        vec![Effect::Transcript { tab: id, video, langs }]
    }

    /// The lines of the video that have `query`, as a menu that jumps to each.
    pub(super) fn transcript_matches(&mut self, query: &str) {
        let query = query.to_lowercase();
        let Some(lines) = self.active_tab().and_then(|t| t.transcript.as_ref()) else { return };
        let items: Vec<MenuItem> = lines
            .iter()
            .filter(|(_, line)| line.to_lowercase().contains(&query))
            .take(60)
            .map(|(second, line)| MenuItem {
                label: format!("{}  {line}", clock(*second)).into(),
                key: "",
                action: Action::SeekTo(*second),
            })
            .collect();
        if items.is_empty() {
            self.status = self.tr("No lo dice en ningún momento", "Nobody says it in this video").into();
        } else {
            self.context = Some(ContextMenu { at: MENU_AT, items, selected: 0 });
        }
    }

    /// The first mark starts a clip; the second ends it and downloads that part.
    pub(super) fn clip_point(&mut self, id: TabId, point: Option<u32>) -> Vec<Effect> {
        let Some(point) = point else { return Vec::new() };
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else { return Vec::new() };
        let Some(video) = tab.playback.video.clone() else { return Vec::new() };
        let Some(start) = tab.clip_start.take() else {
            tab.clip_start = Some(point);
            self.status = format!(
                "✂ {} {} · {}",
                self.tr("Desde", "From"),
                clock(point),
                self.tr("X otra vez marca el final", "press X again to mark the end")
            );
            return Vec::new();
        };
        if point <= start {
            self.status = self.tr("✂ El final va después del inicio: marcá de nuevo", "✂ The end comes after the start: mark again").into();
            return Vec::new();
        }
        let id = self.next_download;
        self.next_download += 1;
        let shown = Video { title: format!("{} ✂ {}–{}", video.title, clock(start), clock(point)), ..video };
        let state = DownloadState::Running { permille: 0, speed: String::new(), eta: String::new() };
        self.downloads.insert(0, Download { id, video: shown.clone(), state });
        self.sync_downloads();
        self.status = format!(
            "✂ {} {}–{} · {}",
            self.tr("Recortando", "Clipping"),
            clock(start),
            clock(point),
            self.tr("mirá Descargas", "see Downloads")
        );
        vec![Effect::Download { id, video: shown, clip: Some((start, point)), quality: None }]
    }
}
