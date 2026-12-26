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

/// The address is on this computer, so a daemon could be started for it.
fn is_local(address: &str) -> bool {
    let host = address.trim().rsplit_once(':').map_or(address.trim(), |(host, _)| host);
    matches!(host, "127.0.0.1" | "localhost" | "[::1]" | "::1")
}

/// `start_daemon` is on and nothing answers: starts `amuled` and waits a few seconds for its port.
fn start_daemon(config: &AmuleConfig) -> bool {
    if !config.start_daemon || !is_local(&config.address) {
        return false;
    }
    let Some(amuled) = crate::doctor::find("amuled") else { return false };
    let started = std::process::Command::new(amuled)
        .arg("--full-daemon")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    started && (0..12).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(500));
        std::net::TcpStream::connect(config.address.trim()).is_ok()
    })
}

fn connect(config: &AmuleConfig) -> Result<Client, String> {
    match connect_once(config) {
        Err(Unreachable(_)) if start_daemon(config) => connect_once(config),
        other => other,
    }
    .map_err(|Unreachable(message)| message)
}

/// A refused connection, with the friendly message.
struct Unreachable(String);

fn connect_once(config: &AmuleConfig) -> Result<Client, Unreachable> {
    let config = &effective(config);
    let address = config.address.trim();
    let result = if config.password.is_empty() && !config.password_hash.trim().is_empty() {
        Client::connect_with_hash(address, config.password_hash.trim())
    } else {
        Client::connect(address, &config.password)
    };
    result.map_err(|e| match e {
        amule_ec::Error::Auth(_) => Unreachable(format!("aMule {address}: wrong password (set [amule] password in config.toml)")),
        other => Unreachable(unreachable(config, &other)),
    })
}

/// The command that starts the daemon with the computer, without root (Linux, systemd):
/// a user service, kept running even before anybody logs in.
pub fn boot_command(amuled: &str) -> String {
    format!(
        "mkdir -p ~/.config/systemd/user && printf '[Unit]\\nDescription=aMule daemon\\n\\n[Service]\\nExecStart={amuled}\\nRestart=on-failure\\n\\n[Install]\\nWantedBy=default.target\\n' > ~/.config/systemd/user/amuled.service && systemctl --user enable --now amuled && loginctl enable-linger \"$USER\""
    )
}

/// What aMule's own `amule.conf` says about its remote control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conf {
    pub path: std::path::PathBuf,
    /// "Accept external connections" is on.
    pub accept: bool,
    pub port: u16,
    /// The `ECPassword` line: the md5 of the password, in hex. Empty when there is none.
    pub password_hash: String,
}

/// Reads the remote-control lines of an `amule.conf`.
fn parse_conf(path: std::path::PathBuf, text: &str) -> Conf {
    let mut conf = Conf { path, accept: false, port: 4712, password_hash: String::new() };
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == "[ExternalConnect]";
        } else if inside && let Some((key, value)) = line.split_once('=') {
            let value = value.trim();
            match key.trim() {
                "AcceptExternalConnections" => conf.accept = value == "1",
                "ECPort" => conf.port = value.parse().unwrap_or(4712),
                "ECPassword" => conf.password_hash = value.to_owned(),
                _ => {}
            }
        }
    }
    conf
}

/// aMule's config: where it keeps it on this computer (also the Flatpak's), when it has one.
pub fn read_conf() -> Option<Conf> {
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).ok()?;
    [".aMule/amule.conf", ".var/app/org.amule.aMule/.aMule/amule.conf"]
        .iter()
        .map(|rel| std::path::Path::new(&home).join(rel))
        .find_map(|path| std::fs::read_to_string(&path).ok().map(|text| parse_conf(path, &text)))
}

/// Sets `values` in `[section]` of an ini text: replaces a line that has the key, adds the others.
fn set_conf_values(text: &str, section: &str, values: &[(&str, String)]) -> String {
    let header = format!("[{section}]");
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let Some(start) = lines.iter().position(|l| l.trim() == header) else {
        lines.push(header);
        lines.extend(values.iter().map(|(k, v)| format!("{k}={v}")));
        return lines.join("\n") + "\n";
    };
    let end = lines[start + 1..].iter().position(|l| l.trim_start().starts_with('[')).map_or(lines.len(), |i| start + 1 + i);
    let mut missing = Vec::new();
    for (key, value) in values {
        match lines[start + 1..end].iter().position(|l| l.split_once('=').is_some_and(|(k, _)| k.trim() == *key)) {
            Some(i) => lines[start + 1 + i] = format!("{key}={value}"),
            None => missing.push(format!("{key}={value}")),
        }
    }
    for (i, line) in missing.into_iter().enumerate() {
        lines.insert(start + 1 + i, line);
    }
    lines.join("\n") + "\n"
}

fn hex_md5(text: &str) -> String {
    format!("{:x}", md5::compute(text))
}

/// A password nobody has to remember: tubetui reads its hash back from `amule.conf`.
fn random_password() -> String {
    use std::hash::{BuildHasher, Hasher};
    let part = || {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        hasher.finish()
    };
    format!("{:016x}{:016x}", part(), part())
}

/// The config with what `amule.conf` says filled in: when nothing is set in `[amule]`, the port and the
/// password of a running aMule are enough, so there is nothing to type.
fn effective(config: &AmuleConfig) -> AmuleConfig {
    let mut config = config.clone();
    if config.password.is_empty()
        && config.password_hash.trim().is_empty()
        && let Some(conf) = read_conf()
        && conf.accept
        && !conf.password_hash.is_empty()
    {
        config.password_hash = conf.password_hash;
        if config.address.trim() == AmuleConfig::default().address {
            config.address = format!("127.0.0.1:{}", conf.port);
        }
    }
    config
}

/// Is aMule (the program or the daemon) running now? Its file is only read when it starts, and written when it quits.
fn amule_is_running() -> bool {
    ["amule", "amuled"].iter().any(|name| {
        std::process::Command::new("pgrep")
            .args(["-x", name])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

/// How a try to turn the remote control on ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setup {
    /// Changed: aMule has to be opened again to take it.
    Enabled,
    /// It was on already.
    AlreadyOn,
}

/// Turns aMule's remote control on in its `amule.conf` (with a copy of the file first) and gives it a password
/// that tubetui reads back by itself. aMule has to be closed: it rewrites that file when it quits.
pub fn enable_remote_control(lang: crate::i18n::Lang) -> Result<Setup, String> {
    let Some(conf) = read_conf() else {
        return Err(lang.pick("No encuentro la configuración de aMule: abrí aMule una vez, cerralo y apretá Enter otra vez", "I can't find aMule's settings: open aMule once, quit it and press Enter again").into());
    };
    enable_in(lang, &conf, amule_is_running())
}

fn enable_in(lang: crate::i18n::Lang, conf: &Conf, running: bool) -> Result<Setup, String> {
    if conf.accept && !conf.password_hash.is_empty() {
        return Ok(Setup::AlreadyOn);
    }
    if running {
        return Err(lang.pick("aMule está abierto: cerralo del todo (si no, al salir borra el cambio) y apretá Enter otra vez", "aMule is open: quit it completely (or it undoes the change on exit) and press Enter again").into());
    }
    let text = std::fs::read_to_string(&conf.path).map_err(|e| format!("{}: {e}", conf.path.display()))?;
    let backup = conf.path.with_extension("conf.tubetui-backup");
    std::fs::write(&backup, &text).map_err(|e| format!("{}: {e}", backup.display()))?;
    let hash = if conf.password_hash.is_empty() { hex_md5(&random_password()) } else { conf.password_hash.clone() };
    let changed = set_conf_values(
        &text,
        "ExternalConnect",
        &[("AcceptExternalConnections", "1".into()), ("ECAddress", "127.0.0.1".into()), ("ECPort", conf.port.to_string()), ("ECPassword", hash)],
    );
    std::fs::write(&conf.path, changed).map_err(|e| format!("{}: {e}", conf.path.display()))?;
    Ok(Setup::Enabled)
}

/// What to tell someone whose aMule does not answer, short and in the order to do it.
pub fn setup_lines(
    lang: crate::i18n::Lang,
    daemon: Option<(&str, Option<&str>)>,
    install: Option<&str>,
    os: &str,
    address: &str,
    conf: Option<&Conf>,
) -> Vec<String> {
    let mut lines = Vec::new();
    let release = "https://github.com/amule-org/amule/releases";
    match (conf, daemon) {
        // aMule is there, but does not let tubetui in.
        (Some(conf), _) if !conf.accept || conf.password_hash.is_empty() => {
            lines.push(lang.pick("⚠ aMule está instalado, pero tiene apagado el control remoto: por eso tubetui no puede usarlo.", "⚠ aMule is installed, but its remote control is off: that is why tubetui cannot use it.").into());
            lines.push(String::new());
            lines.push(lang.pick("   1. Cerrá aMule del todo.", "   1. Quit aMule completely.").into());
            lines.push(lang.pick("   2. Apretá Enter acá: tubetui lo activa solo (guarda una copia de tu configuración).", "   2. Press Enter here: tubetui turns it on by itself (it keeps a copy of your settings).").into());
            lines.push(lang.pick("   3. Abrí aMule otra vez y volvé a esta pantalla (Ctrl+y r).", "   3. Open aMule again and come back to this screen (Ctrl+y r).").into());
        }
        // The remote control is on, but nobody answers: aMule is closed.
        (Some(_), _) => {
            lines.push(format!("⚠ {}", lang.pick(&format!("aMule no responde en {address}: ¿está abierto? Abrilo y volvé a esta pantalla (Ctrl+y r)."), &format!("aMule does not answer at {address}: is it open? Open it and come back to this screen (Ctrl+y r)."))));
        }
        // Nothing of aMule on this computer.
        (None, None) => {
            lines.push(lang.pick("⚠ No encuentro aMule en esta compu: hay que instalarlo.", "⚠ aMule is not installed on this computer: it has to be installed.").into());
            lines.push(String::new());
            if let Some(command) = install {
                lines.push(format!("   {}", lang.pick("Instalalo con (aMule 2.3.x de tu sistema):", "Install it with (your system's aMule 2.3.x):")));
                lines.push(format!("      {command}"));
            }
            lines.push(format!("   {} {release}", lang.pick("O aMule 3.x, que baja mucho más rápido:", "Or aMule 3.x, which downloads much faster:")));
            lines.push(lang.pick("   Después abrilo una vez, cerralo y apretá Enter acá.", "   Then open it once, quit it and press Enter here.").into());
        }
        (None, Some((path, version))) => {
            lines.push(format!("✓ amuled {} ({path})", version.unwrap_or("?")));
            lines.push(lang.pick("⚠ Falta abrirlo una vez (crea su configuración). Abrilo, cerralo y apretá Enter acá.", "⚠ It has to be run once (it makes its settings). Run it, quit it and press Enter here.").into());
            if version.is_some_and(|v| v.starts_with("2.")) {
                lines.push(format!("   {} {release}", lang.pick("Hay aMule 3.x, mucho más rápido:", "aMule 3.x is out, much faster:")));
            }
        }
    }
    lines.push(String::new());
    lines.push(lang.pick("Opcional: que aMule arranque solo", "Optional: have aMule start by itself").into());
    if os == "linux" {
        lines.push(lang.pick("   • al encender la compu (daemon, sin ventana):", "   • with the computer (daemon, no window):").into());
        lines.push(format!("      {}", boot_command(daemon.map_or("$(command -v amuled)", |(path, _)| path))));
    }
    lines.push(lang.pick("   • al abrir tubetui: en config.toml  [amule]  start_daemon = true", "   • when tubetui opens: in config.toml  [amule]  start_daemon = true").into());
    lines
}

/// `setup_lines` for this machine.
pub fn setup_help(lang: crate::i18n::Lang, config: &AmuleConfig) -> Vec<String> {
    let os = std::env::consts::OS;
    let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let manager = crate::doctor::manager(os, &release);
    let found = crate::doctor::find("amuled").map(|path| {
        let path = path.display().to_string();
        let version = std::process::Command::new(&path)
            .arg("--version")
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .ok()
            .and_then(|o| crate::doctor::parse_version(crate::doctor::Tool::Amuled, &String::from_utf8_lossy(&o.stdout)));
        (path, version)
    });
    let install = crate::doctor::install_command(crate::doctor::Tool::Amuled, manager);
    let conf = read_conf();
    let address = effective(config).address;
    setup_lines(lang, found.as_ref().map(|(p, v)| (p.as_str(), v.as_deref())), install.as_deref(), os, &address, conf.as_ref())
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

/// Where a finished download is: its name in the folder for finished files
/// (`config.toml`'s, or the one aMule has).
pub fn finished_path(config: &AmuleConfig, name: &str) -> Result<std::path::PathBuf, String> {
    let dir = if config.incoming_dir.trim().is_empty() {
        connect(config)?.directories().map_err(|e| format!("aMule: {e}"))?.incoming
    } else {
        config.incoming_dir.trim().to_owned()
    };
    let path = std::path::Path::new(&dir).join(name);
    if path.is_file() {
        Ok(path)
    } else {
        Err(format!("{} is not in {dir}: is aMule on another computer? (the file has to be on this one)", path.display()))
    }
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

/// What a file is, by its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FileType {
    Video,
    Audio,
    Program,
    Archive,
    Document,
    Image,
    Other,
}

impl FileType {
    pub fn of(name: &str) -> Self {
        let ext = name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_lowercase());
        match ext.as_str() {
            "mkv" | "mp4" | "avi" | "mov" | "wmv" | "mpg" | "mpeg" | "m4v" | "flv" | "webm" | "ts" | "divx" => Self::Video,
            "mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a" | "aac" | "wma" | "ape" => Self::Audio,
            "iso" | "exe" | "msi" | "apk" | "deb" | "rpm" | "dmg" | "appimage" | "bin" | "img" | "nrg" => Self::Program,
            "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2" | "tgz" | "cab" => Self::Archive,
            "pdf" | "epub" | "mobi" | "doc" | "docx" | "txt" | "odt" | "djvu" | "cbr" | "cbz" => Self::Document,
            "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "tif" | "tiff" => Self::Image,
            _ => Self::Other,
        }
    }

    pub fn label(self, lang: crate::i18n::Lang) -> &'static str {
        match self {
            Self::Video => lang.pick("video", "video"),
            Self::Audio => lang.pick("audio", "audio"),
            Self::Program => lang.pick("progr.", "progr."),
            Self::Archive => lang.pick("compr.", "archive"),
            Self::Document => lang.pick("doc", "doc"),
            Self::Image => lang.pick("imagen", "image"),
            Self::Other => "—",
        }
    }
}

/// How the results of a search are ordered (`o` goes round them).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResultSort {
    /// The most computers sharing it first: the likeliest to finish.
    #[default]
    Sources,
    Size,
    Name,
    /// Videos, then audio, programs…; the most shared first inside each.
    Type,
}

impl ResultSort {
    pub fn next(self) -> Self {
        match self {
            Self::Sources => Self::Size,
            Self::Size => Self::Name,
            Self::Name => Self::Type,
            Self::Type => Self::Sources,
        }
    }

    pub fn label(self, lang: crate::i18n::Lang) -> &'static str {
        match self {
            Self::Sources => lang.pick("más fuentes", "most sources"),
            Self::Size => lang.pick("más grandes", "biggest"),
            Self::Name => lang.pick("nombre", "name"),
            Self::Type => lang.pick("tipo", "type"),
        }
    }
}

pub fn sort_results(found: &mut [SearchResult], sort: ResultSort) {
    match sort {
        ResultSort::Sources => found.sort_by_key(|f| std::cmp::Reverse((f.sources, f.complete_sources))),
        ResultSort::Size => found.sort_by_key(|f| std::cmp::Reverse(f.size)),
        ResultSort::Name => found.sort_by_key(|f| f.name.to_lowercase()),
        ResultSort::Type => found.sort_by_key(|f| (FileType::of(&f.name), std::cmp::Reverse(f.sources))),
    }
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

    const OFF: &str = "[eMule]\nPort=4662\n[ExternalConnect]\nUseSrcSeeds=0\nAcceptExternalConnections=0\nECAddress=\n[WebServer]\nPort=4711\n";

    #[test]
    fn the_remote_control_is_read_from_and_set_in_amule_conf() {
        let conf = parse_conf("/x/amule.conf".into(), OFF);
        assert!(!conf.accept && conf.port == 4712 && conf.password_hash.is_empty(), "{conf:?}");
        let on = set_conf_values(OFF, "ExternalConnect", &[("AcceptExternalConnections", "1".into()), ("ECPort", "4712".into()), ("ECPassword", "abc".into())]);
        let conf = parse_conf("/x/amule.conf".into(), &on);
        assert!(conf.accept && conf.password_hash == "abc", "{on}");
        assert!(on.contains("[WebServer]\nPort=4711"), "other sections are left alone: {on}");
        assert_eq!(on.matches("AcceptExternalConnections").count(), 1, "replaced, not repeated");
        let bare = set_conf_values("[eMule]\nPort=1\n", "ExternalConnect", &[("ECPort", "9".into())]);
        assert!(bare.ends_with("[ExternalConnect]\nECPort=9\n"), "{bare}");
        assert_eq!(hex_md5("test"), "098f6bcd4621d373cade4e832627b4f6");
    }

    #[test]
    fn turning_the_remote_control_on_keeps_a_copy_and_refuses_while_amule_is_open() {
        let dir = std::env::temp_dir().join(format!("tubetui-amule-conf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("amule.conf");
        std::fs::write(&path, OFF).unwrap();
        let conf = parse_conf(path.clone(), OFF);
        assert!(enable_in(crate::i18n::Lang::Es, &conf, true).unwrap_err().contains("aMule está abierto"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), OFF, "nothing changed while it is open");
        assert_eq!(enable_in(crate::i18n::Lang::Es, &conf, false), Ok(Setup::Enabled));
        let now = parse_conf(path.clone(), &std::fs::read_to_string(&path).unwrap());
        assert!(now.accept && now.password_hash.len() == 32, "{now:?}");
        assert_eq!(std::fs::read_to_string(dir.join("amule.conf.tubetui-backup")).unwrap(), OFF);
        assert_eq!(enable_in(crate::i18n::Lang::Es, &now, true), Ok(Setup::AlreadyOn), "already on: nothing to do, open or not");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_guide_says_what_to_do_next_in_each_case() {
        use crate::i18n::Lang;
        let off = parse_conf("/x".into(), OFF);
        let on = parse_conf("/x".into(), &set_conf_values(OFF, "ExternalConnect", &[("AcceptExternalConnections", "1".into()), ("ECPassword", "abc".into())]));
        let text = |conf: Option<&Conf>, daemon: Option<(&str, Option<&str>)>| {
            setup_lines(Lang::En, daemon, Some("sudo apt install amule-daemon"), "linux", "127.0.0.1:4712", conf).join("\n")
        };
        let turn_on = text(Some(&off), None);
        assert!(turn_on.contains("remote control is off") && turn_on.contains("Press Enter here"), "{turn_on}");
        let closed = text(Some(&on), None);
        assert!(closed.contains("is it open?") && !closed.contains("Press Enter"), "{closed}");
        let none = text(None, None);
        assert!(none.contains("not installed") && none.contains("sudo apt install amule-daemon") && none.contains("amule-org/amule/releases"), "{none}");
        assert!(none.contains("systemctl --user enable --now amuled") && none.contains("start_daemon = true"), "{none}");
        let old = text(None, Some(("/usr/bin/amuled", Some("2.3.3"))));
        assert!(old.contains("amuled 2.3.3") && old.contains("3.x is out"), "{old}");
    }

    #[test]
    fn results_are_ordered_by_sources_size_name_or_type() {
        let file = |name: &str, size, sources| SearchResult { hash: [0; 16], name: name.into(), size, sources, complete_sources: 0, known: false };
        let mut found = vec![file("b.mp3", 5, 9), file("a.mkv", 50, 2), file("c.iso", 500, 30), file("d.mkv", 7, 8)];
        let names = |found: &[SearchResult]| found.iter().map(|f| f.name.clone()).collect::<Vec<_>>();
        sort_results(&mut found, ResultSort::Sources);
        assert_eq!(names(&found), ["c.iso", "b.mp3", "d.mkv", "a.mkv"]);
        sort_results(&mut found, ResultSort::Size);
        assert_eq!(names(&found), ["c.iso", "a.mkv", "d.mkv", "b.mp3"]);
        sort_results(&mut found, ResultSort::Name);
        assert_eq!(names(&found), ["a.mkv", "b.mp3", "c.iso", "d.mkv"]);
        sort_results(&mut found, ResultSort::Type);
        assert_eq!(names(&found), ["d.mkv", "a.mkv", "b.mp3", "c.iso"], "videos first, the most shared first among them");
        assert_eq!(ResultSort::Type.next(), ResultSort::Sources);
    }

    #[test]
    fn the_daemon_is_only_started_for_this_computer() {
        assert!(is_local("127.0.0.1:4712") && is_local("localhost:4712"));
        assert!(!is_local("192.168.1.5:4712") && !is_local("nas.local:4712"));
    }

    #[test]
    fn a_link_that_is_not_ed2k_is_refused_before_connecting() {
        let error = add_link(&AmuleConfig::default(), "https://example.com/x").unwrap_err();
        assert!(error.contains("ed2k://"), "{error}");
    }
}
