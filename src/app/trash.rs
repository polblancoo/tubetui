//! State methods: trash.

use super::*;

impl State {
    /// `x` in the trash: the selected thing, for good (asks first).
    pub(super) fn ask_purge_selected(&mut self) {
        let Some(Listing { items: Items::Trash(entries), selected, .. }) = self.stack.last() else { return };
        let marked = self.marked_trash();
        if !marked.is_empty() {
            let bytes = entries.iter().filter(|e| marked.contains(&e.id)).map(|e| e.size).sum();
            let what = format!("{} {}", marked.len(), self.tr("marcados", "marked"));
            self.confirm = Some(Confirm::PurgeTrash { ids: marked, what, bytes });
        } else if let Some(entry) = entries.get(*selected) {
            self.confirm =
                Some(Confirm::PurgeTrash { ids: vec![entry.id.clone()], what: entry.name.clone(), bytes: entry.size });
        }
    }

    /// `E` in the trash: all of it, for good (asks first).
    pub(super) fn ask_empty_trash(&mut self) {
        let Some(Listing { items: Items::Trash(entries), .. }) = self.stack.last().filter(|_| self.active == 0) else {
            return;
        };
        if entries.is_empty() {
            self.status = self.tr("La papelera ya está vacía", "The trash is already empty").into();
            return;
        }
        let what = format!("{} {}", entries.len(), self.tr("cosas (toda la papelera)", "items (the whole trash)"));
        self.confirm = Some(Confirm::PurgeTrash {
            ids: entries.iter().map(|e| e.id.clone()).collect(),
            what,
            bytes: entries.iter().map(|e| e.size).sum(),
        });
    }

    /// Restored or purged: say it and read the trash again.
    pub(super) fn trash_changed(&mut self, result: Result<String, String>) -> Vec<Effect> {
        match result {
            Ok(done) => {
                self.marked.clear();
                let again = if self.active == 0 && self.stack.last().is_some_and(|l| matches!(l.items, Items::Trash(_))) {
                    self.reload()
                } else {
                    Vec::new()
                };
                self.status = format!("✓ {done}");
                return again;
            }
            Err(error) => self.status = format!("❌ {error}"),
        }
        Vec::new()
    }

    pub(super) fn ask_trash(&mut self) {
        let mut paths = self.marked_files();
        if paths.is_empty() {
            paths.extend(self.selected_file().map(|f| f.path.clone()));
        }
        if !paths.is_empty() {
            self.confirm = Some(Confirm::Trash(paths));
        }
    }

    pub(super) fn trashed(&mut self, result: Result<Vec<PathBuf>, String>) {
        let paths = match result {
            Ok(paths) => paths,
            Err(error) => {
                self.status = format!(
                    "❌ {} {error}",
                    self.tr("No se pudo mandar a la papelera:", "Could not move to the trash:")
                );
                return;
            }
        };
        for listing in &mut self.stack {
            listing.for_each_files(|files| files.retain(|f| !paths.contains(&f.path)));
            let shown = listing.items.len();
            listing.selected = listing.selected.min(shown.saturating_sub(1));
        }
        self.marked.retain(|p| !paths.contains(p));
        let (sent, recover) = (
            self.tr("a la papelera", "moved to the trash"),
            self.tr("(siguen ocupando disco: se recuperan o se borran en Papelera)", "(they still use disk: restore or delete them in Trash)"),
        );
        self.status = format!("🗑 {} {sent} {recover}", paths.len());
    }
}
