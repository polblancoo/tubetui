//! The "aMule" section: tubetui as a remote control of an aMule or `amuled` that downloads
//! from the eD2k network. The protocol lives in the `amule-ec` crate.

use crate::config::AmuleConfig;
pub use amule_ec::{Directories, Download, DownloadStatus, SearchKind, SearchResult, Status};
use amule_ec::{Client, SearchQuery};

/// What a key does to a download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Pause,
    Resume,
    /// Out of the queue, with what it had downloaded.
    Cancel,
}

/// The message for a daemon that does not answer, with what to do about it.
fn unreachable(config: &AmuleConfig, why: &dyn std::fmt::Display) -> String {
    format!(
        "aMule {}: {why}. In aMule turn on Preferences → Remote Controls → Accept external connections, then set [amule] address and password in config.toml",
        config.address
    )
}

fn connect(config: &AmuleConfig) -> Result<Client, String> {
    let address = config.address.trim();
    let result = if config.password.is_empty() && !config.password_hash.trim().is_empty() {
        Client::connect_with_hash(address, config.password_hash.trim())
    } else {
        Client::connect(address, &config.password)
    };
    result.map_err(|e| match e {
        amule_ec::Error::Auth(_) => format!("aMule {address}: wrong password (set [amule] password in config.toml)"),
        other => unreachable(config, &other),
    })
}

/// The folders to send: the configured ones that differ from what aMule has.
fn wanted_directories(config: &AmuleConfig, has: &Directories) -> Option<Directories> {
    let pick = |wanted: &str, now: &str| if wanted.trim().is_empty() { now.to_owned() } else { wanted.trim().to_owned() };
    let wanted = Directories { incoming: pick(&config.incoming_dir, &has.incoming), temp: pick(&config.temp_dir, &has.temp) };
    (wanted != *has).then_some(wanted)
}

/// The download queue. Sends the folders of `config.toml` when aMule has others.
pub fn list(config: &AmuleConfig) -> Result<Vec<Download>, String> {
    let mut client = connect(config)?;
    if let Ok(has) = client.directories()
        && let Some(wanted) = wanted_directories(config, &has)
    {
        client.set_directories(&wanted).map_err(|e| format!("aMule: could not set the folders: {e}"))?;
    }
    client.downloads().map_err(|e| format!("aMule: {e}"))
}

/// The queue again, without touching anything (what the list does every few seconds).
pub fn poll(config: &AmuleConfig) -> Result<Vec<Download>, String> {
    connect(config)?.downloads().map_err(|e| format!("aMule: {e}"))
}

/// Pauses, resumes or cancels downloads.
pub fn act(config: &AmuleConfig, op: Op, hashes: &[[u8; 16]]) -> Result<usize, String> {
    let mut client = connect(config)?;
    for hash in hashes {
        let done = match op {
            Op::Pause => client.pause(hash),
            Op::Resume => client.resume(hash),
            Op::Cancel => client.cancel(hash),
        };
        done.map_err(|e| format!("aMule: {e}"))?;
    }
    Ok(hashes.len())
}

/// Adds an `ed2k://` link; what aMule says about it.
pub fn add_link(config: &AmuleConfig, link: &str) -> Result<String, String> {
    if !link.trim_start().starts_with("ed2k://") {
        return Err("aMule takes ed2k:// links (ed2k://|file|name|size|hash|/)".into());
    }
    connect(config)?.add_link(link).map_err(|e| format!("aMule: {e}"))
}

/// What the "Settings" tab shows: where the networks stand and the folders in use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overview {
    pub status: Status,
    pub dirs: Directories,
}

pub fn overview(config: &AmuleConfig) -> Result<Overview, String> {
    let mut client = connect(config)?;
    let status = client.status().map_err(|e| format!("aMule: {e}"))?;
    let dirs = client.directories().map_err(|e| format!("aMule: {e}"))?;
    Ok(Overview { status, dirs })
}

/// Sends the folders of `config.toml` now (the ones left empty stay as aMule has them).
pub fn send_folders(config: &AmuleConfig) -> Result<String, String> {
    let mut client = connect(config)?;
    let has = client.directories().map_err(|e| format!("aMule: {e}"))?;
    if let Some(wanted) = wanted_directories(config, &has) {
        client.set_directories(&wanted).map_err(|e| format!("aMule: could not set the folders: {e}"))?;
    }
    Ok(String::new())
}

/// Connects aMule to its networks, or disconnects it.
pub fn networks(config: &AmuleConfig, connect_them: bool) -> Result<(), String> {
    let mut client = connect(config)?;
    let done = if connect_them { client.connect_networks() } else { client.disconnect_networks() };
    done.map_err(|e| format!("aMule: {e}"))
}

/// Takes the finished downloads off aMule's list.
pub fn clear_completed(config: &AmuleConfig) -> Result<(), String> {
    connect(config)?.clear_completed().map_err(|e| format!("aMule: {e}"))
}

/// How long a search gets before what it has found is shown.
fn search_time(kind: SearchKind) -> std::time::Duration {
    std::time::Duration::from_secs(if kind == SearchKind::Local { 8 } else { 25 })
}

/// Looks for files in the eD2k (or Kad) network: waits for the search to finish or run out of time.
pub fn search(config: &AmuleConfig, text: &str, kind: SearchKind) -> Result<Vec<SearchResult>, String> {
    let mut client = connect(config)?;
    let fail = |e: amule_ec::Error| format!("aMule: {e}");
    client.search(&SearchQuery { kind, ..SearchQuery::new(text) }).map_err(fail)?;
    let until = std::time::Instant::now() + search_time(kind);
    while std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(1000));
        if client.search_progress().map_err(fail)? >= 100 {
            break;
        }
    }
    let found = client.search_results().map_err(fail)?;
    let _ = client.stop_search();
    Ok(found)
}

/// Starts downloading a file a search found.
pub fn download_result(config: &AmuleConfig, hash: &[u8; 16]) -> Result<(), String> {
    connect(config)?.download_result(hash).map_err(|e| format!("aMule: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_folders_that_are_set_and_differ_are_sent() {
        let has = Directories { incoming: "/in".into(), temp: "/tmp".into() };
        let mut config = AmuleConfig::default();
        assert_eq!(wanted_directories(&config, &has), None, "nothing set: aMule keeps its own");
        config.incoming_dir = "/in".into();
        assert_eq!(wanted_directories(&config, &has), None, "the same: nothing to send");
        config.incoming_dir = "/data/in".into();
        let wanted = wanted_directories(&config, &has).unwrap();
        assert_eq!((wanted.incoming.as_str(), wanted.temp.as_str()), ("/data/in", "/tmp"), "the temp folder stays");
    }

    /// Needs an `amuled` with its EC port on: `AMULE_EC_ADDR=127.0.0.1:4712 AMULE_EC_PASSWORD=test cargo test amule -- --ignored`.
    #[test]
    #[ignore]
    fn the_folders_of_the_config_reach_the_daemon_and_are_put_back() {
        let addr = std::env::var("AMULE_EC_ADDR").unwrap_or("127.0.0.1:4712".into());
        let password = std::env::var("AMULE_EC_PASSWORD").unwrap_or_default();
        let mut client = amule_ec::Client::connect(addr.as_str(), &password).expect("a daemon");
        let before = client.directories().unwrap();
        let config = AmuleConfig {
            address: addr,
            password,
            incoming_dir: format!("{}-cfg", before.incoming),
            temp_dir: format!("{}-cfg", before.temp),
            ..AmuleConfig::default()
        };
        list(&config).expect("list");
        let after = client.directories().unwrap();
        assert_eq!(after.incoming, config.incoming_dir);
        assert_eq!(after.temp, config.temp_dir);
        client.set_directories(&before).unwrap();
        assert_eq!(client.directories().unwrap(), before);
    }

    #[test]
    fn a_link_that_is_not_ed2k_is_refused_before_connecting() {
        let error = add_link(&AmuleConfig::default(), "https://example.com/x").unwrap_err();
        assert!(error.contains("ed2k://"), "{error}");
    }
}
