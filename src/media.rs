//! Local media: video and music files found under the configured folders.

use std::path::{Path, PathBuf};

/// Deep enough for `Música/Artista/Disco/01.flac`, shallow enough to stay fast.
const MAX_DEPTH: usize = 6;

const VIDEO: &[&str] = &["mp4", "mkv", "webm", "avi", "mov", "m4v", "mpg", "mpeg", "wmv", "flv", "ts"];
/// Audio files, and the video containers music is often saved in (a video
/// downloaded from YouTube, a concert): in the music folder they are music.
const MUSIC: &[&str] =
    &["mp3", "flac", "ogg", "opus", "m4a", "wav", "aac", "wma", "alac", "aiff", "mka", "webm", "mkv", "mp4", "m4v"];

/// A container that holds video too: its picture is a frame, not a cover.
pub fn has_video_container(path: &Path) -> bool {
    has_extension(path, &["webm", "mkv", "mp4", "m4v"])
}

/// Video or music by its extension; `None` for anything else.
pub fn kind_of(path: &Path) -> Option<MediaKind> {
    [MediaKind::Video, MediaKind::Music].into_iter().find(|kind| has_extension(path, kind.extensions()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Video,
    Music,
}

impl MediaKind {
    fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Video => VIDEO,
            Self::Music => MUSIC,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalFile {
    pub path: PathBuf,
    /// File name without extension.
    pub name: String,
    /// Path of the containing folder relative to the scanned root, e.g. `Artista/Disco`.
    pub folder: String,
    /// Bytes on disk; 0 when unknown.
    pub size: u64,
}

/// Media files of `kind` under `roots`, sorted by folder and name. Hidden
/// entries are skipped and unreadable folders ignored.
pub fn scan(roots: &[PathBuf], kind: MediaKind) -> Vec<LocalFile> {
    let mut files = Vec::new();
    for root in roots {
        walk(root, root, kind, 0, &mut files);
    }
    files.sort_by(|a, b| {
        (a.folder.to_lowercase(), a.name.to_lowercase()).cmp(&(b.folder.to_lowercase(), b.name.to_lowercase()))
    });
    files.dedup_by(|a, b| a.path == b.path);
    files
}

/// `2026-12-27`: the day a file was last written (a download lands with that date).
fn modified_label(meta: &std::fs::Metadata) -> String {
    let secs = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let (y, m, d) = crate::domain::civil_from_days((secs / 86_400) as i64);
    format!("{y:04}-{m:02}-{d:02}")
}

fn walk(root: &Path, dir: &Path, kind: MediaKind, depth: usize, files: &mut Vec<LocalFile>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let hidden = entry.file_name().to_string_lossy().starts_with('.');
        if hidden {
            continue;
        }
        if path.is_dir() {
            if depth < MAX_DEPTH {
                walk(root, &path, kind, depth + 1, files);
            }
        } else if has_extension(&path, kind.extensions()) {
            let folder = dir.strip_prefix(root).unwrap_or(dir).display().to_string();
            let meta = entry.metadata().ok();
            let size = meta.as_ref().map_or(0, |m| m.len());
            // A file straight in the root has no folder to name: its date says more.
            let folder = if folder.is_empty() { meta.as_ref().map(modified_label).unwrap_or_default() } else { folder };
            let mut file = LocalFile {
                size,
                name: path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
                folder,
                path,
            };
            if kind == MediaKind::Music
                && let Some(tags) = read_tags(&file.path)
            {
                file.name = tags.title_line(&file.name);
                if let Some(place) = tags.place() {
                    file.folder = place;
                }
            }
            files.push(file);
        }
    }
}

/// A music file on its own (a playlist's song): named by its tags when it has them.
pub fn local_file(path: &Path) -> Option<LocalFile> {
    let size = std::fs::metadata(path).ok()?.len();
    let folder = path.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut file = LocalFile {
        path: path.to_owned(),
        name: path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        folder,
        size,
    };
    if let Some(tags) = read_tags(path) {
        file.name = tags.title_line(&file.name);
        if let Some(place) = tags.place() {
            file.folder = place;
        }
    }
    Some(file)
}

/// What a music file says about itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tags {
    pub artist: Option<String>,
    pub album: Option<String>,
    pub title: Option<String>,
    pub track: Option<u32>,
}

impl Tags {
    /// `Artista - Disco`, or what is known of it; `None` when neither is.
    fn place(&self) -> Option<String> {
        match (&self.artist, &self.album) {
            (Some(artist), Some(album)) => Some(format!("{artist} - {album}")),
            (Some(one), None) | (None, Some(one)) => Some(one.clone()),
            (None, None) => None,
        }
    }

    /// `01 Title`: the track number and the title, or `fallback` (the file name) without a title.
    fn title_line(&self, fallback: &str) -> String {
        let title = self.title.as_deref().unwrap_or(fallback);
        match self.track {
            Some(n) => format!("{n:02} {title}"),
            None => title.to_owned(),
        }
    }
}

/// The tags of a music file, read without its audio; `None` for a file with
/// none (or one that is not readable: its name will do).
pub fn read_tags(path: &Path) -> Option<Tags> {
    use lofty::config::ParseOptions;
    use lofty::file::TaggedFileExt;
    use lofty::probe::Probe;
    use lofty::tag::Accessor;
    let file = Probe::open(path).ok()?.options(ParseOptions::new().read_properties(false)).read().ok()?;
    let tag = file.primary_tag().or_else(|| file.first_tag())?;
    let clean = |text: Option<std::borrow::Cow<'_, str>>| {
        text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
    };
    let tags = Tags { artist: clean(tag.artist()), album: clean(tag.album()), title: clean(tag.title()), track: tag.track() };
    (tags != Tags::default()).then_some(tags)
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| extensions.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// `"~/Videos, /mnt/pelis"` → paths, ignoring blanks.
pub fn parse_dirs(text: &str) -> Vec<String> {
    text.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::temp_dir;

    fn touch(root: &Path, file: &str) {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }

    #[test]
    fn finds_media_by_kind_recursively_and_sorted() {
        let root = temp_dir("media");
        for file in ["b.MKV", "a.mp4", "Serie/T1/e01.webm", "notas.txt", ".oculto/x.mp4", "Disco/01 Tema.flac"] {
            touch(&root, file);
        }
        let videos = scan(std::slice::from_ref(&root), MediaKind::Video);
        let names: Vec<_> = videos.iter().map(|f| (f.folder.as_str(), f.name.as_str())).collect();
        let today = modified_label(&std::fs::metadata(&root).unwrap());
        assert_eq!(names, [(today.as_str(), "a"), (today.as_str(), "b"), ("Serie/T1", "e01")]);
        let music = scan(&[root], MediaKind::Music);
        let found: Vec<_> = music.iter().map(|f| f.name.as_str()).collect();
        // A music folder takes the video containers too; notes and hidden folders stay out.
        assert_eq!(found, ["a", "b", "01 Tema", "e01"], "{found:?}");
    }

    #[test]
    fn missing_folders_and_duplicates_are_harmless() {
        let root = temp_dir("dupes");
        touch(&root, "a.mp3");
        let files = scan(&[root.clone(), root, PathBuf::from("/no/such/dir")], MediaKind::Music);
        assert_eq!(files.len(), 1);
    }

    #[test]
    fn tags_make_the_place_and_the_title_line() {
        let all = Tags { artist: Some("Soda".into()), album: Some("Canción".into()), title: Some("Zoom".into()), track: Some(3) };
        assert_eq!(all.place().as_deref(), Some("Soda - Canción"));
        assert_eq!(all.title_line("file"), "03 Zoom");
        let little = Tags { artist: Some("Soda".into()), ..Tags::default() };
        assert_eq!(little.place().as_deref(), Some("Soda"));
        assert_eq!(little.title_line("file"), "file");
        assert_eq!(Tags::default().place(), None);
    }

    #[test]
    fn a_file_without_readable_tags_keeps_its_name_and_folder() {
        let root = temp_dir("untagged");
        touch(&root, "Disco/01 Tema.flac"); // empty: no tags to read
        assert_eq!(read_tags(&root.join("Disco/01 Tema.flac")), None);
        let music = scan(&[root], MediaKind::Music);
        assert_eq!((music[0].folder.as_str(), music[0].name.as_str()), ("Disco", "01 Tema"));
    }

    #[test]
    fn dir_lists_parse_from_text() {
        assert_eq!(parse_dirs(" ~/Videos , /mnt/pelis,, "), ["~/Videos", "/mnt/pelis"]);
        assert!(parse_dirs("  ").is_empty());
    }
}
