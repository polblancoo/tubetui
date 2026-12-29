//! The folder prompts (download folder, music folders, move to…): the folders that match what is
//! typed show under the box, to pick one instead of writing the whole path.

use super::*;

/// The most folders offered at once.
const MOST: usize = 40;

/// Where the folder being written starts in `query`: after the last comma (several folders are
/// comma-separated) and the spaces after it.
fn segment_start(query: &str) -> usize {
    let after_comma = query.rfind(',').map_or(0, |i| i + 1);
    after_comma + query[after_comma..].len() - query[after_comma..].trim_start().len()
}

/// `needle` is in `name` with its letters in order (not necessarily together), ignoring case.
fn fuzzy(needle: &str, name: &str) -> bool {
    let mut letters = name.chars().flat_map(char::to_lowercase);
    needle.chars().flat_map(char::to_lowercase).all(|n| letters.any(|c| c == n))
}

/// The folders (and the files too, when `files`) under the one `typed` names that match the rest of it (a name, whole or in part), the
/// ones that begin with it first. Each is the text to put in the box: what was typed up to the last
/// `/`, then the folder and a `/`.
fn matches(typed: &str, home: Option<&Path>, files: bool) -> Vec<String> {
    let home_text = home.map(|h| h.display().to_string());
    let typed = if typed.is_empty() { home_text.clone().map(|h| format!("{h}/")).unwrap_or_default() } else { typed.to_owned() };
    let (parent, needle) = typed.rsplit_once('/').map_or(("", typed.as_str()), |(p, n)| (&typed[..=p.len()], n));
    let real = match (parent.strip_prefix('~'), &home_text) {
        (Some(rest), Some(home)) => format!("{home}{rest}"),
        _ => parent.to_owned(),
    };
    let Ok(entries) = std::fs::read_dir(if real.is_empty() { "." } else { &real }) else { return Vec::new() };
    let hidden_too = needle.starts_with('.');
    let mut found: Vec<(bool, String)> = entries
        .flatten()
        .filter_map(|e| Some((e.path().is_dir(), e.file_name().into_string().ok()?)))
        .filter(|(dir, name)| (*dir || files) && (hidden_too || !name.starts_with('.')) && fuzzy(needle, name))
        .map(|(dir, name)| (!name.to_lowercase().starts_with(&needle.to_lowercase()), if dir { format!("{name}/") } else { name }))
        .collect();
    found.sort_by_key(|(not_prefix, name)| (*not_prefix, name.to_lowercase()));
    found.into_iter().take(MOST).map(|(_, name)| format!("{parent}{name}")).collect()
}

impl State {
    /// A prompt that asks for a folder (or, for the cookies, a file).
    pub fn folder_prompt(&self) -> bool {
        matches!(
            self.prompt,
            Some(Prompt::DownloadDir | Prompt::MediaDirs(_) | Prompt::Move(_) | Prompt::AmuleIncoming | Prompt::AmuleTemp | Prompt::CookiesFile)
        )
    }

    /// The folders that fit what is written, again (every time it changes).
    pub(super) fn refresh_folders(&mut self) {
        self.folder_picked = None;
        self.folder_options = if self.folder_prompt() {
            let start = segment_start(&self.query);
            matches(&self.query[start..], directories::UserDirs::new().as_ref().map(|d| d.home_dir()), self.prompt == Some(Prompt::CookiesFile))
        } else {
            Vec::new()
        };
    }

    /// ↑ ↓ walk the folders offered; Enter then takes the one on.
    pub(super) fn step_folder(&mut self, delta: i32) {
        let count = self.folder_options.len() as i32;
        if count == 0 {
            return;
        }
        let next = match self.folder_picked {
            Some(i) => (i as i32 + delta).rem_euclid(count),
            None if delta > 0 => 0,
            None => count - 1,
        };
        self.folder_picked = Some(next as usize);
    }

    /// The folder on, written into the box (to keep going inside it) or, with none on, the first.
    pub(super) fn complete_folder(&mut self) {
        let Some(path) = self.folder_options.get(self.folder_picked.unwrap_or(0)).cloned() else { return };
        let start = segment_start(&self.query);
        self.query.truncate(start);
        self.query.push_str(&path);
        self.cursor_to_end();
        self.refresh_folders();
    }

    /// Enter on a folder walked to with the arrows takes that one, as typed.
    pub(super) fn take_picked_folder(&mut self) {
        if let Some(i) = self.folder_picked.take() {
            let start = segment_start(&self.query);
            if let Some(path) = self.folder_options.get(i).cloned() {
                self.query.truncate(start);
                self.query.push_str(path.trim_end_matches('/'));
                self.cursor_to_end();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(name: &str) -> std::path::PathBuf {
        let root = crate::config::temp_dir(name);
        for dir in ["Videos/Series", "Videos/Peliculas", "Musica", "Documentos", ".oculta", "archivo"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        std::fs::write(root.join("Videos/nota.txt"), "").unwrap();
        root
    }

    #[test]
    fn the_folders_that_begin_with_what_is_typed_come_first_and_files_and_hidden_ones_are_left_out() {
        let root = tree("folders-order");
        let at = |typed: &str| matches(&format!("{}/{typed}", root.display()), None, false);
        let name = |list: Vec<String>| list.iter().map(|p| p.trim_end_matches('/').rsplit('/').next().unwrap().to_owned()).collect::<Vec<_>>();
        assert_eq!(name(at("")), ["archivo", "Documentos", "Musica", "Videos"]);
        assert_eq!(name(at("vi")), ["Videos"]);
        assert_eq!(name(at("msc")), ["Musica"], "letters in order, not together");
        assert_eq!(name(at("Videos/")), ["Peliculas", "Series"]);
        assert_eq!(name(at(".")), [".oculta"]);
    }

    #[test]
    fn files_are_offered_too_when_a_file_is_asked_for() {
        let root = tree("folders-files");
        let found = matches(&format!("{}/Videos/no", root.display()), None, true);
        assert_eq!(found.len(), 1);
        assert!(found[0].ends_with("Videos/nota.txt"), "{found:?}");
        assert!(matches(&format!("{}/Videos/no", root.display()), None, false).is_empty());
    }

    #[test]
    fn only_the_last_of_several_folders_is_completed() {
        assert_eq!(segment_start("/a,  /b"), 5);
        assert_eq!(segment_start("/solo"), 0);
    }

    #[test]
    fn a_tilde_means_home() {
        let root = tree("folders-tilde");
        assert_eq!(matches("~/Vi", Some(&root), false), ["~/Videos/"]);
    }
}
