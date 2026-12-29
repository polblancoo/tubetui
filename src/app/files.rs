//! State methods: files.

use super::*;

impl State {
    pub(super) fn scan_media(&mut self, title: String, kind: MediaKind) -> Vec<Effect> {
        let id = self.request(title, Filter::None, false, ListKind::Plain);
        vec![Effect::ScanMedia { id, kind }]
    }

    /// The selected file of a local files list.
    pub(super) fn selected_file(&self) -> Option<&LocalFile> {
        match self.stack.last() {
            Some(Listing { items: Items::Files(files, _) | Items::AmuleDone(files), selected, .. }) if self.active == 0 => files.get(*selected),
            _ => None,
        }
    }

    pub(super) fn toggle_mark(&mut self) -> Vec<Effect> {
        if let Some(Listing { items: Items::Trash(entries), selected, .. }) = self.stack.last().filter(|_| self.active == 0) {
            let Some(entry) = entries.get(*selected) else { return Vec::new() };
            let key = PathBuf::from(&entry.id);
            if !self.marked.remove(&key) {
                self.marked.insert(key);
            }
            let marked = self.marked_trash().len();
            self.status = format!(
                "{marked} {}",
                self.tr("marcados · Enter: devolver · x: borrar para siempre", "marked · Enter: put back · x: delete for good")
            );
            return self.move_selection(1);
        }
        let Some(path) = self.selected_file().map(|f| f.path.clone()) else { return Vec::new() };
        if !self.marked.remove(&path) {
            self.marked.insert(path);
        }
        let marked = self.marked_files().len();
        self.status =
            format!("{marked} {}", self.tr("marcados · m: mover a una carpeta · x: a la papelera", "marked · m: move to a folder · x: to the trash"));
        self.move_selection(1)
    }

    /// The ids of the marked things of the trash on screen, in its order.
    pub(crate) fn marked_trash(&self) -> Vec<String> {
        match self.stack.last() {
            Some(Listing { items: Items::Trash(entries), .. }) if self.active == 0 => entries
                .iter()
                .filter(|e| self.marked.contains(&PathBuf::from(&e.id)))
                .map(|e| e.id.clone())
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The marked files of the shown list, in its order.
    pub(crate) fn marked_files(&self) -> Vec<PathBuf> {
        match self.stack.last() {
            Some(Listing { items: Items::Files(files, _) | Items::AmuleDone(files), .. }) if self.active == 0 => {
                files.iter().filter(|f| self.marked.contains(&f.path)).map(|f| f.path.clone()).collect()
            }
            _ => Vec::new(),
        }
    }

    /// The list of local files or downloads in front of me, if that is what is shown.
    pub(super) fn local_list(&self) -> Option<&Listing> {
        self.stack.last().filter(|l| {
            self.active == 0 && self.focus == Focus::List && matches!(l.items, Items::Files(..) | Items::Downloads(..))
        })
    }

    /// The file of the selected row: a local file, or a finished download.
    pub(super) fn selected_path(&self) -> Option<PathBuf> {
        let listing = self.local_list()?;
        match &listing.items {
            Items::Files(files, _) => files.get(listing.selected).map(|f| f.path.clone()),
            Items::Downloads(downloads) => match downloads.get(listing.selected).map(|d| &d.state) {
                Some(DownloadState::Done(path)) => Some(path.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    pub(super) fn apply_filter(&mut self, query: &str) {
        if let Some(listing) = self.stack.last_mut().filter(|_| self.active == 0) {
            listing.set_filter(query);
        }
    }

    /// While the filter box is open the list follows what I type.
    pub(super) fn narrow(&mut self) {
        self.refresh_folders();
        if self.prompt == Some(Prompt::Filter) {
            let query = self.query.clone();
            self.apply_filter(&query);
        }
    }

    pub(super) fn ask_move(&mut self) {
        let mut paths = self.marked_files();
        if paths.is_empty() {
            paths.extend(self.selected_path());
        }
        let Some(dir) = paths.first().and_then(|p| p.parent()).map(|p| p.display().to_string()) else {
            self.note_no_file();
            return;
        };
        self.start_prompt(Prompt::Move(paths), dir);
    }

    pub(super) fn ask_rename(&mut self) {
        let Some(path) = self.selected_path() else {
            self.note_no_file();
            return;
        };
        let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.start_prompt(Prompt::Rename(path), name);
    }

    /// Only on a list of files, or on a finished download.
    pub(super) fn note_no_file(&mut self) {
        if self.local_list().is_some() {
            self.status = self.tr("No hay un archivo para esto", "There is no file for this").into();
        }
    }

    /// Files moved or renamed: the lists, the marks and the downloads follow them.
    pub(super) fn relocated(&mut self, outcome: Outcome) -> Vec<Effect> {
        let Outcome { moved, error } = outcome;
        for listing in &mut self.stack {
            listing.for_each_files(|files| {
                for file in files.iter_mut() {
                    if let Some((_, to)) = moved.iter().find(|(from, _)| *from == file.path) {
                        file.folder = folder_after(file, to);
                        file.name = to.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        file.path = to.clone();
                    }
                }
            });
        }
        let mut downloads_changed = false;
        for download in &mut self.downloads {
            if let DownloadState::Done(path) = &mut download.state
                && let Some((_, to)) = moved.iter().find(|(from, _)| from == path)
            {
                *path = to.clone();
                downloads_changed = true;
            }
        }
        for (from, to) in &moved {
            if self.marked.remove(from) {
                self.marked.insert(to.clone());
            }
        }
        let sort = self.file_sort;
        let selected_path = moved.first().map(|(_, to)| to.clone());
        for listing in &mut self.stack {
            listing.for_each_files(|files| sort.sort(files));
            if let (Some(path), Items::Files(files, _)) = (&selected_path, &listing.items)
                && let Some(i) = files.iter().position(|f| f.path == *path)
            {
                listing.selected = i;
            }
        }
        self.status = match error {
            Some(error) => format!("❌ {error}"),
            None => {
                let (done, one, many) =
                    (self.tr("Listo:", "Done:"), self.tr("archivo", "file"), self.tr("archivos", "files"));
                format!("✓ {done} {} {}", moved.len(), if moved.len() == 1 { one } else { many })
            }
        };
        if downloads_changed {
            self.sync_downloads();
            return vec![Effect::SaveDownloads(self.downloads.clone())];
        }
        Vec::new()
    }
}
