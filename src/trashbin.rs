//! The system trash: what is in it, putting things back and emptying it.
//! Linux and Windows let a program list, restore and purge; macOS only takes
//! files in, so there the Finder does the rest.

/// One thing in the trash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// What the system calls it, to find it again.
    pub id: String,
    pub name: String,
    /// Where it was before.
    pub folder: String,
    /// Bytes; 0 for a folder whose size the system does not say.
    pub size: u64,
    /// Unix time it was deleted.
    pub deleted: i64,
}

#[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android"))))]
mod system {
    use super::Entry;
    use trash::os_limited;

    fn id(item: &trash::TrashItem) -> String {
        item.id.to_string_lossy().into_owned()
    }

    /// Sends `paths` to the trash; the system's ids for them.
    pub fn delete(paths: &[std::path::PathBuf]) -> Result<Vec<String>, String> {
        trash::delete_all(paths).map_err(|e| e.to_string())?;
        let items = os_limited::list().map_err(|e| e.to_string())?;
        Ok(paths
            .iter()
            .filter_map(|path| {
                let (parent, name) = (path.parent()?, path.file_name()?.to_string_lossy().into_owned());
                items
                    .iter()
                    .filter(|item| item.original_parent == parent && item.name.to_string_lossy() == name)
                    .max_by_key(|item| item.time_deleted)
                    .map(id)
            })
            .collect())
    }

    pub fn list(known: Option<&std::collections::HashSet<String>>) -> Result<Vec<Entry>, String> {
        let items = os_limited::list().map_err(|e| e.to_string())?;
        let mut entries: Vec<Entry> = items
            .iter()
            .filter(|item| known.is_none_or(|known| known.contains(&id(item))))
            .map(|item| {
                let size = match os_limited::metadata(item).map(|m| m.size) {
                    Ok(trash::TrashItemSize::Bytes(bytes)) => bytes,
                    _ => 0,
                };
                Entry {
                    id: id(item),
                    name: item.name.to_string_lossy().into_owned(),
                    folder: item.original_parent.display().to_string(),
                    size,
                    deleted: item.time_deleted,
                }
            })
            .collect();
        // What weighs most first: the point is to get the disk back.
        entries.sort_by(|a, b| b.size.cmp(&a.size).then(b.deleted.cmp(&a.deleted)));
        Ok(entries)
    }

    fn chosen(ids: &[String]) -> Result<Vec<trash::TrashItem>, String> {
        let items = os_limited::list().map_err(|e| e.to_string())?;
        Ok(items.into_iter().filter(|item| ids.contains(&id(item))).collect())
    }

    pub fn restore(ids: &[String]) -> Result<usize, String> {
        let items = chosen(ids)?;
        let count = items.len();
        os_limited::restore_all(items).map_err(|e| e.to_string())?;
        Ok(count)
    }

    pub fn purge(ids: &[String]) -> Result<usize, String> {
        let items = chosen(ids)?;
        let count = items.len();
        os_limited::purge_all(items).map_err(|e| e.to_string())?;
        Ok(count)
    }
}

#[cfg(not(any(target_os = "windows", all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android")))))]
mod system {
    use super::Entry;

    const NO: &str = "this system's trash can only be managed from its own app (the Finder)";

    pub fn delete(paths: &[std::path::PathBuf]) -> Result<Vec<String>, String> {
        trash::delete_all(paths).map_err(|e| e.to_string())?;
        Ok(Vec::new())
    }
    pub fn list(_: Option<&std::collections::HashSet<String>>) -> Result<Vec<Entry>, String> {
        Err(NO.into())
    }
    pub fn restore(_: &[String]) -> Result<usize, String> {
        Err(NO.into())
    }
    pub fn purge(_: &[String]) -> Result<usize, String> {
        Err(NO.into())
    }
}

/// Sends files to the trash; the ids the system gave them (none where it does not say).
pub fn delete(paths: &[std::path::PathBuf]) -> Result<Vec<String>, String> {
    system::delete(paths)
}

/// What is in the trash, the heaviest first: all of it, or only what tubetui put there (`known`: their ids).
pub fn list(known: Option<&std::collections::HashSet<String>>) -> Result<Vec<Entry>, String> {
    system::list(known)
}

/// Puts these back where they were; how many.
pub fn restore(ids: &[String]) -> Result<usize, String> {
    system::restore(ids)
}

/// Deletes these for good; how many.
pub fn purge(ids: &[String]) -> Result<usize, String> {
    system::purge(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asking_for_nothing_does_nothing() {
        // Whatever the system, no ids means nothing to restore or delete.
        assert!(matches!(restore(&[]), Ok(0) | Err(_)));
        assert!(matches!(purge(&[]), Ok(0) | Err(_)));
    }
}
