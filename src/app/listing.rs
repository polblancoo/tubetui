use super::*;

impl Listing {
    /// Whether `o` can order it: a list of videos that is not the history.
    pub(super) fn sortable(&self) -> bool {
        matches!(self.items, Items::Videos(_)) && self.kind != ListKind::History
    }

    /// Orders the videos by `self.sort`, keeping the one selected selected.
    pub(super) fn resort(&mut self) {
        if self.sort == VideoSort::Original && self.rank.is_empty() {
            return;
        }
        let current = match &self.items {
            Items::Videos(videos) => videos.get(self.selected).map(|v| v.id.clone()),
            _ => None,
        };
        let (sort, rank) = (self.sort, &self.rank);
        if let Items::Videos(videos) = &mut self.items {
            sort.apply(videos, rank);
        }
        if let Some(all) = &mut self.all {
            sort.apply(all, rank);
        }
        if let (Some(id), Items::Videos(videos)) = (current, &self.items) {
            self.selected = videos.iter().position(|v| v.id == id).unwrap_or(0);
        }
    }

    /// The next order of the cycle.
    pub(super) fn cycle_sort(&mut self) {
        if self.rank.is_empty()
            && let Items::Videos(videos) = &self.items
        {
            self.rank = self.all.as_ref().unwrap_or(videos).iter().map(|v| v.id.clone()).collect();
        }
        self.sort = self.sort.next();
        self.resort();
    }

    /// Shows only what matches `query` (any case) of a files or downloads list; an empty one shows all.
    pub(super) fn set_filter(&mut self, query: &str) {
        let narrowable = matches!(self.items, Items::Files(..) | Items::Downloads(..))
            || (self.kind == ListKind::History && matches!(self.items, Items::Videos(_)));
        let Some(all) = self.source.take().or_else(|| narrowable.then(|| self.items.clone())) else { return };
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            self.items = all;
        } else {
            self.items = filter_items(&all, &query);
            self.source = Some(all);
        }
        self.filter = query;
        self.selected = 0;
    }

    /// `f` on the list of files shown and on the whole one behind the filter.
    pub(super) fn for_each_files(&mut self, mut f: impl FnMut(&mut Vec<LocalFile>)) {
        for items in std::iter::once(&mut self.items).chain(self.source.as_mut()) {
            if let Items::Files(files, _) | Items::AmuleDone(files) = items {
                f(files);
            }
        }
    }
}

/// The rows of a files, downloads or history list that mention `query` (lowercase).
pub(super) fn filter_items(items: &Items, query: &str) -> Items {
    let has = |text: &str| text.to_lowercase().contains(query);
    match items {
        Items::Videos(videos) => {
            Items::Videos(videos.iter().filter(|v| has(&v.title) || has(&v.channel)).cloned().collect())
        }
        Items::Files(files, kind) => {
            Items::Files(files.iter().filter(|f| has(&f.name) || has(&f.folder)).cloned().collect(), *kind)
        }
        Items::Downloads(downloads) => Items::Downloads(
            downloads
                .iter()
                .filter(|d| {
                    let path = match &d.state {
                        DownloadState::Done(path) => path.display().to_string(),
                        _ => String::new(),
                    };
                    has(&d.video.title) || has(&d.video.channel) || has(&path)
                })
                .cloned()
                .collect(),
        ),
        other => other.clone(),
    }
}

/// A feed's videos without the watched ones (unless `show`), keeping the
/// selection on the same video; how many it hides.
pub(super) fn filter_watched(listing: &mut Listing, watched: &HashSet<String>, show: bool) -> usize {
    let Some(all) = &listing.all else { return 0 };
    let current = match &listing.items {
        Items::Videos(videos) => videos.get(listing.selected).map(|v| v.id.clone()),
        _ => None,
    };
    let in_group = |v: &Video| match &listing.group {
        Some((_, members)) => v.channel_id.as_ref().is_some_and(|c| members.contains(c)),
        None => true,
    };
    let videos: Vec<Video> =
        all.iter().filter(|v| in_group(v) && (show || !watched.contains(&v.id))).cloned().collect();
    let hidden = all.iter().filter(|v| in_group(v)).count() - videos.len();
    listing.selected = current
        .and_then(|id| videos.iter().position(|v| v.id == id))
        .unwrap_or(listing.selected.min(videos.len().saturating_sub(1)));
    listing.items = Items::Videos(videos);
    hidden
}
