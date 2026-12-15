use crate::domain::Video;
use crate::i18n::Lang;
use crate::media::LocalFile;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FileSort {
    #[default]
    Folder,
    Name,
    Size,
}

impl FileSort {
    pub(super) fn next(self) -> Self {
        match self {
            Self::Folder => Self::Name,
            Self::Name => Self::Size,
            Self::Size => Self::Folder,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Folder => lang.pick("carpeta", "folder"),
            Self::Name => lang.pick("nombre", "name"),
            Self::Size => lang.pick("peso", "size"),
        }
    }

    pub(super) fn sort(self, files: &mut [LocalFile]) {
        match self {
            Self::Folder => files.sort_by_cached_key(|f| (f.folder.to_lowercase(), f.name.to_lowercase())),
            Self::Name => files.sort_by_cached_key(|f| f.name.to_lowercase()),
            Self::Size => files.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name))),
        }
    }
}

/// How a list of videos is ordered; `Original` is what YouTube answered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum VideoSort {
    #[default]
    Original,
    /// Live streams first, then the newest.
    Newest,
    Oldest,
    Longest,
    Views,
    Title,
}

impl VideoSort {
    pub(super) fn next(self) -> Self {
        match self {
            Self::Original => Self::Newest,
            Self::Newest => Self::Oldest,
            Self::Oldest => Self::Longest,
            Self::Longest => Self::Views,
            Self::Views => Self::Title,
            Self::Title => Self::Original,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Original => lang.pick("original", "original"),
            Self::Newest => lang.pick("en vivo y nuevos", "live and newest"),
            Self::Oldest => lang.pick("más viejos", "oldest"),
            Self::Longest => lang.pick("más largos", "longest"),
            Self::Views => lang.pick("más vistos", "most viewed"),
            Self::Title => lang.pick("título", "title"),
        }
    }

    /// Stable, so ties keep the order they had. `rank` is the original order.
    pub(super) fn apply(self, videos: &mut [Video], rank: &[String]) {
        match self {
            Self::Original => videos.sort_by_key(|v| rank.iter().position(|id| *id == v.id).unwrap_or(usize::MAX)),
            Self::Newest => videos.sort_by_key(|v| std::cmp::Reverse(v.recency())),
            Self::Oldest => videos.sort_by_key(|v| v.published.unwrap_or(i64::MAX)),
            Self::Longest => videos.sort_by_key(|v| std::cmp::Reverse(v.duration.unwrap_or(0))),
            Self::Views => videos.sort_by_key(|v| std::cmp::Reverse(v.views.unwrap_or(0))),
            Self::Title => videos.sort_by_cached_key(|v| v.title.to_lowercase()),
        }
    }
}
