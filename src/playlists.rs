//! Music playlists: one `.m3u` file each, in tubetui's data folder, so any
//! other player can open them too.

use std::io;
use std::path::{Path, PathBuf};

/// One playlist file and how many songs it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicList {
    pub name: String,
    pub path: PathBuf,
    pub count: usize,
}

/// A name that is safe as a file name.
pub fn clean_name(name: &str) -> String {
    let name: String = name.trim().chars().map(|c| if c.is_alphanumeric() || " -_.()".contains(c) { c } else { '_' }).collect();
    name.trim_matches(|c: char| c == '.' || c == ' ').to_owned()
}

/// The playlists in `dir`, by name.
pub fn all(dir: &Path) -> Vec<MusicList> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut lists: Vec<MusicList> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("m3u")))
        .map(|path| MusicList {
            name: path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            count: read(&path).len(),
            path,
        })
        .collect();
    lists.sort_by_key(|l| l.name.to_lowercase());
    lists
}

/// The songs a playlist names, in order; relative paths count from its folder.
pub fn read(path: &Path) -> Vec<PathBuf> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let base = path.parent().unwrap_or(Path::new("."));
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let song = PathBuf::from(l);
            if song.is_absolute() { song } else { base.join(song) }
        })
        .collect()
}

fn write(path: &Path, songs: &[PathBuf]) -> io::Result<()> {
    let mut text = String::from("#EXTM3U\n");
    for song in songs {
        text.push_str(&song.display().to_string());
        text.push('\n');
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, text)
}

/// Adds songs to the playlist called `name` (made if it is new), leaving out
/// those already in it; how many it has now.
pub fn add(dir: &Path, name: &str, songs: &[PathBuf]) -> io::Result<usize> {
    let name = clean_name(name);
    if name.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty name"));
    }
    let path = dir.join(format!("{name}.m3u"));
    let mut all = read(&path);
    for song in songs {
        if !all.contains(song) {
            all.push(song.clone());
        }
    }
    write(&path, &all)?;
    Ok(all.len())
}

/// Takes a song out of the playlist (the file itself stays).
pub fn remove(path: &Path, song: &Path) -> io::Result<()> {
    let kept: Vec<PathBuf> = read(path).into_iter().filter(|s| s != song).collect();
    write(path, &kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::temp_dir;

    #[test]
    fn a_playlist_is_made_added_to_and_read_back_in_order() {
        let dir = temp_dir("lists");
        let (a, b) = (PathBuf::from("/m/a.mp3"), PathBuf::from("/m/b.mp3"));
        assert_eq!(add(&dir, "Cena", std::slice::from_ref(&a)).unwrap(), 1);
        assert_eq!(add(&dir, "Cena", &[a.clone(), b.clone()]).unwrap(), 2, "no repeats");
        assert_eq!(read(&dir.join("Cena.m3u")), [a.clone(), b.clone()]);
        let lists = all(&dir);
        assert_eq!((lists[0].name.as_str(), lists[0].count), ("Cena", 2));
        remove(&dir.join("Cena.m3u"), &a).unwrap();
        assert_eq!(read(&dir.join("Cena.m3u")), [b]);
    }

    #[test]
    fn names_are_safe_and_relative_songs_count_from_the_list() {
        assert_eq!(clean_name(" a/b:c "), "a_b_c");
        assert!(add(&temp_dir("lists2"), "  ", &[]).is_err());
        let dir = temp_dir("lists3");
        std::fs::write(dir.join("x.m3u"), "#EXTM3U\n# nota\nsong.mp3\n/abs/o.mp3\n").unwrap();
        assert_eq!(read(&dir.join("x.m3u")), [dir.join("song.mp3"), PathBuf::from("/abs/o.mp3")]);
    }
}
