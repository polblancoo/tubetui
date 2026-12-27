//! State methods: downloads.

use super::*;

impl State {
    /// The finished downloads of earlier sessions.
    pub fn set_downloads(&mut self, downloads: Vec<Download>) {
        self.next_download = downloads.iter().map(|d| d.id + 1).max().unwrap_or(0);
        self.downloads = downloads;
    }

    /// Downloads still running.
    pub fn downloading(&self) -> usize {
        self.downloads.iter().filter(|d| matches!(d.state, DownloadState::Running { .. })).count()
    }

    /// What the download menu offers for this video.
    pub fn download_menu(&self, id: &str) -> Vec<DownloadQuality> {
        DownloadQuality::menu(self.originals.get(id).copied())
    }

    pub(super) fn start_download(&mut self, quality: Option<DownloadQuality>) -> Vec<Effect> {
        let Some(video) = self.selected_video().cloned() else { return Vec::new() };
        let running = |d: &Download| d.video.id == video.id && matches!(d.state, DownloadState::Running { .. });
        if self.downloads.iter().any(running) {
            self.status = format!("⬇ {}: {}", self.tr("Ya se está descargando", "Already downloading"), video.title);
            return Vec::new();
        }
        let id = self.next_download;
        self.next_download += 1;
        let state = DownloadState::Running { permille: 0, speed: String::new(), eta: String::new() };
        self.downloads.insert(0, Download { id, video: video.clone(), state });
        self.sync_downloads();
        let see = self.tr("mirá Descargas", "see Downloads");
        self.status = format!("⬇ {}: {} · {see}", self.tr("Descargando", "Downloading"), video.title);
        vec![Effect::Download { id, video, clip: None, quality }]
    }

    pub(super) fn downloaded(&mut self, id: u64, result: Result<PathBuf, String>) -> Vec<Effect> {
        let lang = self.lang();
        let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) else { return Vec::new() };
        if d.state == DownloadState::Cancelled {
            return Vec::new();
        }
        self.status = match &result {
            Ok(path) => format!(
                "✅ {} {}: {}",
                lang.pick("Descarga lista en", "Downloaded to"),
                path.parent().map_or_else(String::new, |p| p.display().to_string()),
                d.video.title
            ),
            Err(e) => format!("❌ {} {}: {e}", lang.pick("Falló la descarga de", "Download failed:"), d.video.title),
        };
        d.state = match result {
            Ok(path) => DownloadState::Done(path),
            Err(e) => DownloadState::Failed(e),
        };
        self.sync_downloads();
        vec![Effect::SaveDownloads(self.downloads.clone())]
    }

    /// `x` in "Descargas": stops the selected download, or takes a finished
    /// one off the list (the file stays).
    pub(super) fn cancel_or_forget_download(&mut self) -> Vec<Effect> {
        let Some(Listing { items: Items::Downloads(shown), selected, .. }) = self.stack.last() else {
            return Vec::new();
        };
        let Some(id) = shown.get(*selected).map(|d| d.id) else { return Vec::new() };
        let Some(i) = self.downloads.iter().position(|d| d.id == id) else { return Vec::new() };
        let title = self.downloads[i].video.title.clone();
        let effects = if matches!(self.downloads[i].state, DownloadState::Running { .. }) {
            self.downloads[i].state = DownloadState::Cancelled;
            self.status = format!("⏹ {}: {title}", self.tr("Descarga cancelada", "Download cancelled"));
            vec![Effect::CancelDownload(id)]
        } else {
            self.downloads.remove(i);
            let note = self.tr("(el archivo queda)", "(the file stays)");
            self.status = format!("🗑 {}: {title} {note}", self.tr("Quitado de la lista", "Taken off the list"));
            vec![Effect::SaveDownloads(self.downloads.clone())]
        };
        self.sync_downloads();
        effects
    }

    /// Shown download lists follow `self.downloads`.
    pub(super) fn sync_downloads(&mut self) {
        for listing in self.stack.iter_mut().filter(|l| l.kind == ListKind::Downloads) {
            let all = Items::Downloads(self.downloads.clone());
            if listing.filter.is_empty() {
                listing.items = all;
            } else {
                listing.items = filter_items(&all, &listing.filter);
                listing.source = Some(all);
            }
            let shown = listing.items.len();
            listing.selected = listing.selected.min(shown.saturating_sub(1));
        }
    }
}
