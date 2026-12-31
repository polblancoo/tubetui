use crate::domain::Video;
use crate::i18n::Lang;
use crate::media::LocalFile;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FileSort {
    #[default]
    Folder,
    Name,
    Size,
    /// Newest download first (the day the file was last written).
    Date,
}

impl FileSort {
    pub(super) fn next(self) -> Self {
        crate::domain::cycle(&[Self::Folder, Self::Name, Self::Size, Self::Date], self)
    }

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Folder => lang.pick("carpeta", "folder"),
            Self::Name => lang.pick("nombre", "name"),
            Self::Size => lang.pick("peso", "size"),
            Self::Date => lang.pick("fecha de descarga", "download date"),
        }
    }

    pub(super) fn sort(self, files: &mut [LocalFile]) {
        match self {
            Self::Folder => files.sort_by_cached_key(|f| (f.folder.to_lowercase(), f.name.to_lowercase())),
            Self::Name => files.sort_by_cached_key(|f| f.name.to_lowercase()),
            Self::Size => files.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name))),
            Self::Date => files.sort_by_cached_key(|f| {
                let when = std::fs::metadata(&f.path).and_then(|m| m.modified()).ok();
                (std::cmp::Reverse(when), f.name.to_lowercase())
            }),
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
        crate::domain::cycle(
            &[
                Self::Original,
                Self::Newest,
                Self::Oldest,
                Self::Longest,
                Self::Views,
                Self::Title,
            ],
            self,
        )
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    #[test]
    fn the_newest_download_goes_first() {
        let dir = crate::config::temp_dir("sort-by-date");
        let make = |name: &str, age: u64| {
            let path = dir.join(format!("{name}.mp4"));
            let file = std::fs::File::create(&path).unwrap();
            file.set_modified(SystemTime::now() - Duration::from_secs(age)).unwrap();
            LocalFile { path, name: name.into(), folder: String::new(), size: 1 }
        };
        let mut files = vec![make("old", 5000), make("new", 10), make("mid", 900)];
        FileSort::Date.sort(&mut files);
        let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["new", "mid", "old"]);
        assert_eq!(FileSort::Size.next(), FileSort::Date);
        assert_eq!(FileSort::Date.next(), FileSort::Folder);
    }
}
