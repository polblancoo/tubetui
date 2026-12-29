//! The "aMule" section: tubetui as a remote control of an aMule or `amuled` that downloads
//! from the eD2k network. The protocol lives in the `amule-ec` crate.

use crate::config::AmuleConfig;
pub use amule_ec::{Directories, Download, DownloadStatus, SearchKind, SearchResult, Server, Status};
use amule_ec::{Client, SearchQuery};

/// What a key does to a download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Pause,
    Resume,
    /// Out of the queue, with what it had downloaded.
    Cancel,
}

/// An error from the daemon, as the message the screen shows.
fn fail(e: impl std::fmt::Display) -> String {
    format!("aMule: {e}")
}

/// The folder of the daemon tubetui set up, once it has a config (`None` before that).
fn managed_installed() -> Option<std::path::PathBuf> {
    managed_dir().filter(|dir| dir.join("amule.conf").is_file())
}

/// The version `amuled --version` says, when it says one.
fn amuled_version(amuled: &std::path::Path) -> Option<String> {
    let output = std::process::Command::new(amuled)
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    crate::doctor::parse_version(crate::doctor::Tool::Amuled, &String::from_utf8_lossy(&output.stdout))
}

/// The message for a daemon that does not answer (the screen under it says what to do).
fn unreachable(config: &AmuleConfig, why: &dyn std::fmt::Display) -> String {
    format!("aMule daemon does not answer at {} ({why})", effective(config).address)
}

/// The address is on this computer, so a daemon could be started for it.
fn is_local(address: &str) -> bool {
    let host = address.trim().rsplit_once(':').map_or(address.trim(), |(host, _)| host);
    matches!(host, "127.0.0.1" | "localhost" | "[::1]" | "::1")
}

/// Nothing answers: starts the daemon tubetui set up and waits a few seconds for its port.
/// `forced` starts it even with the setting off (the user just asked for it).
fn start_daemon(config: &AmuleConfig, forced: bool) -> bool {
    let managed = managed_installed();
    let effective_address = effective(config).address;
    if managed.is_none() || !(config.start_daemon || forced) || !is_local(&effective_address) {
        return false;
    }
    let Some(amuled) = crate::doctor::find("amuled") else { return false };
    let mut command = std::process::Command::new(amuled);
    if let Some(dir) = &managed {
        // The ports of `config.toml` are the ones it listens on.
        let path = dir.join("amule.conf");
        if let Ok(text) = std::fs::read_to_string(&path) {
            let set = with_ports(&text, config.tcp_port, config.udp_port);
            if set != text {
                let _ = std::fs::write(&path, set);
            }
        }
        command.arg("-c").arg(dir);
    }
    let started = command
        .arg("--full-daemon")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    started && (0..16).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(500));
        std::net::TcpStream::connect(effective_address.trim()).is_ok()
    })
}

fn connect(config: &AmuleConfig) -> Result<Client, String> {
    match connect_once(config) {
        Err(Unreachable(_)) if start_daemon(config, false) => connect_once(config),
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

/// The systemd user service that runs the daemon tubetui set up.
fn unit_text(amuled: &str, dir: &std::path::Path) -> String {
    format!("[Unit]\nDescription=aMule daemon (set up by tubetui)\n\n[Service]\nExecStart={amuled} -c {}\nRestart=on-failure\n\n[Install]\nWantedBy=default.target\n", dir.display())
}

/// Starts the daemon with the computer (Linux: a systemd user service, kept running even before anybody logs in),
/// or stops doing it. What to say when it is done.
pub fn set_boot(lang: crate::i18n::Lang, enable: bool) -> Result<String, String> {
    if std::env::consts::OS != "linux" {
        return Err(lang.pick("Esto solo funciona en Linux: en tu sistema, poné amuled entre los programas de inicio", "This only works on Linux: on your system, add amuled to the startup programs").into());
    }
    let run = |program: &str, args: &[&str]| -> Result<(), String> {
        let status = std::process::Command::new(program).args(args).status().map_err(|e| format!("{program}: {e}"))?;
        status.success().then_some(()).ok_or_else(|| format!("{program} {} failed", args.join(" ")))
    };
    let home = std::env::var("HOME").map_err(|e| e.to_string())?;
    let unit = std::path::Path::new(&home).join(".config/systemd/user/amuled.service");
    if !enable {
        let _ = run("systemctl", &["--user", "disable", "amuled"]);
        let _ = std::fs::remove_file(&unit);
        let _ = run("systemctl", &["--user", "daemon-reload"]);
        return Ok(lang.pick("El daemon ya no arranca con la compu", "The daemon no longer starts with the computer").into());
    }
    let dir = managed_installed().ok_or_else(|| {
        lang.pick("Primero configurá el daemon: en Descargas P2P apretá Enter", "Set the daemon up first: press Enter in P2P downloads").to_owned()
    })?;
    let amuled = crate::doctor::find("amuled").ok_or_else(|| lang.pick("Falta amuled", "amuled is missing").to_owned())?;
    std::fs::create_dir_all(unit.parent().unwrap_or(std::path::Path::new("."))).map_err(|e| e.to_string())?;
    std::fs::write(&unit, unit_text(&amuled.display().to_string(), &dir)).map_err(|e| format!("{}: {e}", unit.display()))?;
    run("systemctl", &["--user", "daemon-reload"])?;
    run("systemctl", &["--user", "enable", "amuled"])?;
    // So it starts at boot, not only when I log in.
    let _ = run("loginctl", &["enable-linger", &std::env::var("USER").unwrap_or_default()]);
    Ok(lang.pick("El daemon arrancará con la compu", "The daemon will start with the computer").into())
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

/// Where the daemon tubetui sets up keeps its files (its own config, apart from any aMule of the user).
pub fn managed_dir() -> Option<std::path::PathBuf> {
    Some(directories::ProjectDirs::from("", "", "tubetui")?.data_dir().join("amule"))
}

/// The ports of that daemon: not aMule's usual ones, so it can live beside an aMule the user runs.
const MANAGED_EC_PORT: u16 = 14712;

fn managed_conf() -> Option<Conf> {
    let path = managed_dir()?.join("amule.conf");
    let text = std::fs::read_to_string(&path).ok()?;
    Some(parse_conf(path, &text))
}

/// The config with what is known filled in, so there is nothing to type: when `[amule]` has no password,
/// the daemon tubetui set up is used, or else the aMule the user runs with its remote control on.
fn effective(config: &AmuleConfig) -> AmuleConfig {
    let mut config = config.clone();
    if !config.password.is_empty() || !config.password_hash.trim().is_empty() {
        return config;
    }
    let known = managed_conf().filter(|c| c.accept).or_else(|| read_conf().filter(|c| c.accept));
    if let Some(conf) = known.filter(|c| !c.password_hash.is_empty()) {
        config.password_hash = conf.password_hash;
        if config.address.trim() == AmuleConfig::default().address {
            config.address = format!("127.0.0.1:{}", conf.port);
        }
    }
    config
}

/// How a try to set the daemon up ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setup {
    /// Configured now, and started.
    Created,
    /// It was configured already; started if it was not running.
    Started,
}

/// The `amule.conf` of the daemon tubetui sets up: no window, the networks on, the remote control on
/// with the md5 of a password nobody has to know.
fn managed_conf_text(incoming: &str, temp: &str, password_hash: &str, download_lists: bool, ports: (u16, u16)) -> String {
    let ((tcp, udp), ec) = (ports, MANAGED_EC_PORT);
    // aMule 2.3 stops when it downloads the lists itself; 3.x does it well.
    let urls = if download_lists {
        "KadNodesUrl=http://upd.emule-security.org/nodes.dat\nEd2kServersUrl=http://upd.emule-security.org/server.met\n"
    } else {
        ""
    };
    format!(
        "[eMule]\nPort={tcp}\nUDPPort={udp}\nIncomingDir={incoming}\nTempDir={temp}\nConnectToED2K=1\nConnectToKad=1\nAutoConnect=1\nReconnect=1\nAddServersFromServer=1\nAddServersFromClient=1\n{urls}[ExternalConnect]\nAcceptExternalConnections=1\nECAddress=127.0.0.1\nECPort={ec}\nECPassword={password_hash}\n[WebServer]\nEnabled=0\n"
    )
}

/// The `amule.conf` text with its listening ports set, in the `[eMule]` section only (the web
/// server has a `Port` of its own); the other lines stay.
fn with_ports(text: &str, tcp: u16, udp: u16) -> String {
    let mut in_emule = false;
    let mut out: Vec<String> = text
        .lines()
        .map(|line| {
            if line.starts_with('[') {
                in_emule = line.trim() == "[eMule]";
            }
            match line.split_once('=') {
                Some(("Port", _)) if in_emule => format!("Port={tcp}"),
                Some(("UDPPort", _)) if in_emule => format!("UDPPort={udp}"),
                _ => line.to_owned(),
            }
        })
        .collect();
    out.push(String::new());
    out.join("\n")
}

/// Where a new daemon keeps what it downloads: `Incoming` (finished) and `Temp` (unfinished) beside
/// tubetui's `config.toml`, or in the daemon's own folder when there is no config folder.
fn default_folders(daemon_dir: &std::path::Path) -> (std::path::PathBuf, std::path::PathBuf) {
    let base = directories::ProjectDirs::from("", "", "tubetui").map_or_else(|| daemon_dir.to_owned(), |d| d.config_dir().to_owned());
    (base.join("Incoming"), base.join("Temp"))
}

/// Sets the daemon up (`amuled` only, no aMule window): its own folder and config, with the folders of
/// `[amule]` or sensible ones, and starts it. The lists of servers and Kad nodes of an aMule the user has are copied.
pub fn setup_managed(lang: crate::i18n::Lang, config: &AmuleConfig) -> Result<Setup, String> {
    let Some(amuled) = crate::doctor::find("amuled") else {
        return Err(lang.pick("Falta el daemon de aMule (amuled): instalalo con el comando de arriba (Y lo copia) y apretá Enter otra vez", "The aMule daemon (amuled) is missing: install it with the command above (Y copies it) and press Enter again").into());
    };
    let Some(dir) = managed_dir() else { return Err("no data folder".into()) };
    let existed = dir.join("amule.conf").is_file();
    if !existed {
        let (default_incoming, default_temp) = default_folders(&dir);
        let pick = |set: &str, default: std::path::PathBuf| if set.trim().is_empty() { default } else { set.trim().into() };
        let incoming = pick(&config.incoming_dir, default_incoming);
        let temp = pick(&config.temp_dir, default_temp);
        let io = |e: std::io::Error| format!("{}: {e}", dir.display());
        for folder in [&dir, &incoming, &temp] {
            std::fs::create_dir_all(folder).map_err(io)?;
        }
        if let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) {
            for file in ["server.met", "nodes.dat"] {
                let _ = std::fs::copy(home.join(".aMule").join(file), dir.join(file));
            }
        }
        let current_3 = amuled_version(&amuled).is_some_and(|v| !v.starts_with("2."));
        let text = managed_conf_text(&incoming.display().to_string(), &temp.display().to_string(), &hex_md5(&random_password()), current_3, (config.tcp_port, config.udp_port));
        std::fs::write(dir.join("amule.conf"), text).map_err(io)?;
    }
    if connect_once(config).is_ok() || start_daemon(config, true) {
        return Ok(if existed { Setup::Started } else { Setup::Created });
    }
    Err(lang.pick("No pude arrancar el daemon de aMule", "I could not start the aMule daemon").into())
}

fn hex_md5(text: &str) -> String {
    format!("{:x}", md5::compute(text))
}

/// A password nobody has to remember: tubetui reads its hash back from the daemon's `amule.conf`.
fn random_password() -> String {
    use std::hash::{BuildHasher, Hasher};
    let part = || {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        hasher.finish()
    };
    format!("{:016x}{:016x}", part(), part())
}

/// What to tell someone whose daemon does not answer, short and in the order to do it.
pub fn setup_lines(
    lang: crate::i18n::Lang,
    daemon: Option<(&str, Option<&str>)>,
    install: Option<&str>,
    managed: Option<&std::path::Path>,
) -> Vec<String> {
    let mut lines = Vec::new();
    let release = "https://github.com/amule-org/amule/releases";
    match (daemon, managed) {
        (None, _) => {
            lines.push(lang.pick("⚠ Falta el daemon de aMule (amuled): es lo que descarga. No hace falta la ventana de aMule.", "⚠ The aMule daemon (amuled) is missing: it is what downloads. You do not need aMule's window.").into());
            lines.push(String::new());
            lines.push(lang.pick("   1. Instalalo (la tecla Y copia el comando):", "   1. Install it (the Y key copies the command):").into());
            if let Some(command) = install {
                lines.push(format!("      {command}"));
            }
            lines.push(format!("      {} {release}", lang.pick("o aMule 3.x, que baja mucho más rápido:", "or aMule 3.x, which downloads much faster:")));
            lines.push(lang.pick("   2. Apretá Enter acá: tubetui lo configura y lo arranca solo.", "   2. Press Enter here: tubetui sets it up and starts it by itself.").into());
        }
        (Some((path, version)), None) => {
            lines.push(format!("✓ {} {} ({path})", lang.pick("Daemon de aMule encontrado:", "aMule daemon found:"), version.unwrap_or("?")));
            lines.push(String::new());
            lines.push(lang.pick("   Apretá Enter acá: tubetui lo configura y lo arranca solo. No hace falta abrir aMule.", "   Press Enter here: tubetui sets it up and starts it by itself. You do not need to open aMule.").into());
            if version.is_some_and(|v| v.starts_with("2.")) {
                lines.push(format!("   {} {release}", lang.pick("Hay aMule 3.x, mucho más rápido:", "aMule 3.x is out, much faster:")));
            }
        }
        (Some(_), Some(_)) => {
            lines.push(lang.pick("⚠ El daemon de aMule no está corriendo.", "⚠ The aMule daemon is not running.").into());
            lines.push(String::new());
            lines.push(lang.pick("   Apretá Enter acá para arrancarlo.", "   Press Enter here to start it.").into());
        }
    }
    lines.push(String::new());
    lines.push(lang.pick("Después, en Configuración → Archivos, podés hacer que el daemon arranque solo (al abrir tubetui o al encender la compu).", "Later, in Settings → Files, you can have the daemon start by itself (when tubetui opens or the computer starts).").into());
    lines
}

/// `setup_lines` for this machine.
pub fn setup_help(lang: crate::i18n::Lang) -> Vec<String> {
    let os = std::env::consts::OS;
    let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let manager = crate::doctor::manager(os, &release);
    let found = crate::doctor::find("amuled").map(|path| {
        let version = amuled_version(&path);
        (path.display().to_string(), version)
    });
    let install = crate::doctor::install_command(crate::doctor::Tool::Amuled, manager);
    let managed = managed_installed();
    setup_lines(lang, found.as_ref().map(|(p, v)| (p.as_str(), v.as_deref())), install.as_deref(), managed.as_deref())
}

/// The folders to send: the configured ones that differ from what aMule has.
fn wanted_directories(config: &AmuleConfig, has: &Directories) -> Option<Directories> {
    let pick = |wanted: &str, now: &str| if wanted.trim().is_empty() { now.to_owned() } else { wanted.trim().to_owned() };
    let wanted = Directories { incoming: pick(&config.incoming_dir, &has.incoming), temp: pick(&config.temp_dir, &has.temp) };
    (wanted != *has).then_some(wanted)
}

/// Sends the folders of `config.toml` when `has` (what aMule has) differs.
fn push_folders(client: &mut Client, config: &AmuleConfig, has: &Directories) -> Result<(), String> {
    if let Some(wanted) = wanted_directories(config, has) {
        // A folder that is not there (a typo) makes aMule lose the finished files: it is made.
        if is_local(&config.address) {
            for dir in [&wanted.incoming, &wanted.temp] {
                let _ = std::fs::create_dir_all(dir);
            }
        }
        client.set_directories(&wanted).map_err(|e| format!("aMule: could not set the folders: {e}"))?;
    }
    Ok(())
}

/// The download queue. Sends the folders of `config.toml` when aMule has others.
pub fn list(config: &AmuleConfig) -> Result<Vec<Download>, String> {
    let mut client = connect(config)?;
    if let Ok(has) = client.directories() {
        push_folders(&mut client, config, &has)?;
    }
    client.downloads().map_err(fail)
}

/// The queue again, without touching anything (what the list does every few seconds).
pub fn poll(config: &AmuleConfig) -> Result<Vec<Download>, String> {
    connect(config)?.downloads().map_err(fail)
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
        done.map_err(fail)?;
    }
    Ok(hashes.len())
}

/// Adds an `ed2k://` link; what aMule says about it.
pub fn add_link(config: &AmuleConfig, link: &str) -> Result<String, String> {
    if !link.trim_start().starts_with("ed2k://") {
        return Err("aMule takes ed2k:// links (ed2k://|file|name|size|hash|/)".into());
    }
    connect(config)?.add_link(link).map_err(fail)
}

/// What the "Settings" tab shows: where the networks stand and the folders in use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overview {
    pub status: Status,
    pub dirs: Directories,
}

pub fn overview(config: &AmuleConfig) -> Result<Overview, String> {
    let mut client = connect(config)?;
    let status = client.status().map_err(fail)?;
    let dirs = client.directories().map_err(fail)?;
    Ok(Overview { status, dirs })
}

/// Sends the folders of `config.toml` now (the ones left empty stay as aMule has them).
pub fn send_folders(config: &AmuleConfig) -> Result<String, String> {
    let mut client = connect(config)?;
    let has = client.directories().map_err(fail)?;
    push_folders(&mut client, config, &has)?;
    Ok(String::new())
}

/// Connects aMule to its networks, or disconnects it.
pub fn networks(config: &AmuleConfig, connect_them: bool) -> Result<(), String> {
    let mut client = connect(config)?;
    let done = if connect_them { client.connect_networks() } else { client.disconnect_networks() };
    done.map_err(fail)
}

/// The folder where the finished files are (`config.toml`'s, or the one aMule has).
pub fn incoming_dir(config: &AmuleConfig) -> Result<String, String> {
    if config.incoming_dir.trim().is_empty() {
        connect(config)?.directories().map(|d| d.incoming).map_err(fail)
    } else {
        Ok(config.incoming_dir.trim().to_owned())
    }
}

/// What is in the folder of the finished files, the newest first (what aMule is still writing is left out).
pub fn finished_files(config: &AmuleConfig) -> Result<Vec<crate::media::LocalFile>, String> {
    let dir = incoming_dir(config)?;
    let mut found: Vec<(std::time::SystemTime, crate::media::LocalFile)> = std::fs::read_dir(&dir)
        .map_err(|e| format!("{dir}: {e}"))?
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok().filter(|m| m.is_file())?;
            let file_name = entry.file_name().to_string_lossy().into_owned();
            if file_name.starts_with('.') || file_name.ends_with(".part") || file_name.ends_with(".met") {
                return None;
            }
            let file = crate::media::LocalFile { path: entry.path(), name: file_name, folder: String::new(), size: meta.len() };
            Some((meta.modified().unwrap_or(std::time::UNIX_EPOCH), file))
        })
        .collect();
    found.sort_by_key(|(when, _)| std::cmp::Reverse(*when));
    Ok(found.into_iter().map(|(_, file)| file).collect())
}

/// Where a finished download is: its name in the folder for finished files
/// (`config.toml`'s, or the one aMule has).
pub fn finished_path(config: &AmuleConfig, name: &str) -> Result<std::path::PathBuf, String> {
    let dir = incoming_dir(config)?;
    let path = std::path::Path::new(&dir).join(name);
    if path.is_file() {
        Ok(path)
    } else {
        Err(format!("{} is not in {dir}: is aMule on another computer? (the file has to be on this one)", path.display()))
    }
}

/// Takes the finished downloads off aMule's list.
pub fn clear_completed(config: &AmuleConfig) -> Result<(), String> {
    connect(config)?.clear_completed().map_err(fail)
}

/// A search is not over before this, whatever the progress says (it can be the last search's 100).
const SEARCH_FLOOR: std::time::Duration = std::time::Duration::from_secs(4);

/// How long a search gets before what it has found is shown.
fn search_time(kind: SearchKind) -> std::time::Duration {
    std::time::Duration::from_secs(if kind == SearchKind::Local { 8 } else { 25 })
}

/// Looks for files in the eD2k (or Kad) network: waits for the search to finish or run out of time.
pub fn search(config: &AmuleConfig, text: &str, kind: SearchKind) -> Result<Vec<SearchResult>, String> {
    let mut client = connect(config)?;
    client.search(&SearchQuery { kind, ..SearchQuery::new(text) }).map_err(fail)?;
    let started = std::time::Instant::now();
    let until = started + search_time(kind);
    while std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(1000));
        // The daemon still says "100" of the search before this one for a moment: that is not an end.
        if client.search_progress().map_err(fail)? >= 100 && started.elapsed() >= SEARCH_FLOOR {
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
        crate::domain::cycle(&[Self::Sources, Self::Size, Self::Name, Self::Type], self)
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

/// What a key does to the list of servers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerOp {
    Connect(Server),
    Remove(Server),
    /// `ip:port`.
    Add(String),
    /// Download the list again from the internet.
    Update,
}

/// The server list tubetui downloads (the one aMule itself offers).
const SERVERS_URL: &str = "http://upd.emule-security.org/server.met";

/// The server list of the eDonkey network (a `server.met` file).
fn fetch_server_met() -> Result<Vec<u8>, String> {
    use std::io::Read;
    let agent: ureq::Agent = crate::http::config().timeout_global(Some(std::time::Duration::from_secs(20))).build().into();
    let reply = agent
        .get(SERVERS_URL)
        .header("User-Agent", concat!("tubetui/", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    reply.into_body().into_reader().take(5_000_000).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// The servers of a `server.met`: address (`ip:port`) and name. What cannot be read is left out.
pub fn parse_server_met(bytes: &[u8]) -> Vec<(String, String)> {
    struct Reader<'a>(&'a [u8]);
    impl<'a> Reader<'a> {
        fn take(&mut self, n: usize) -> Option<&'a [u8]> {
            (self.0.len() >= n).then(|| {
                let (head, rest) = self.0.split_at(n);
                self.0 = rest;
                head
            })
        }
        fn u16(&mut self) -> Option<u16> { Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?)) }
        fn u32(&mut self) -> Option<u32> { Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?)) }
    }
    let mut r = Reader(bytes);
    let mut out = Vec::new();
    if !matches!(r.take(1), Some([0x0E | 0xE0])) {
        return out;
    }
    let Some(count) = r.u32() else { return out };
    'servers: for _ in 0..count {
        let (Some(ip), Some(port), Some(tags)) = (r.take(4), r.u16(), r.u32()) else { break };
        let mut name = String::new();
        for _ in 0..tags {
            let Some(&[kind]) = r.take(1) else { break 'servers };
            // Bit 7: the tag's name is one byte, not a string.
            let (kind, id) = if kind & 0x80 != 0 {
                let Some(&[id]) = r.take(1) else { break 'servers };
                (kind & 0x7F, Some(id))
            } else {
                let Some(len) = r.u16() else { break 'servers };
                if r.take(len as usize).is_none() { break 'servers }
                (kind, None)
            };
            let value: Option<Vec<u8>> = match kind {
                0x02 => r.u16().and_then(|len| r.take(len as usize)).map(<[u8]>::to_vec),
                0x11..=0x20 => r.take(kind as usize - 0x10).map(<[u8]>::to_vec),
                0x01 => r.take(16).map(<[u8]>::to_vec),
                0x03 | 0x04 => r.take(4).map(<[u8]>::to_vec),
                0x05 | 0x09 => r.take(1).map(<[u8]>::to_vec),
                0x08 => r.take(2).map(<[u8]>::to_vec),
                0x0B => r.take(8).map(<[u8]>::to_vec),
                _ => break 'servers,
            };
            let Some(value) = value else { break 'servers };
            if kind != 0x01 && id == Some(0x01) && name.is_empty() {
                name = String::from_utf8_lossy(&value).trim().to_owned();
            }
        }
        if port != 0 && ip != [0, 0, 0, 0] {
            let address = format!("{}.{}.{}.{}:{port}", ip[0], ip[1], ip[2], ip[3]);
            out.push((address.clone(), if name.is_empty() { address } else { name }));
        }
    }
    out
}

/// How the servers are ordered (`o` goes round them).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ServerSort {
    #[default]
    Users,
    Files,
    Ping,
    Name,
}

impl ServerSort {
    pub fn next(self) -> Self {
        crate::domain::cycle(&[Self::Users, Self::Files, Self::Ping, Self::Name], self)
    }

    pub fn label(self, lang: crate::i18n::Lang) -> &'static str {
        match self {
            Self::Users => lang.pick("más usuarios", "most users"),
            Self::Files => lang.pick("más archivos", "most files"),
            Self::Ping => lang.pick("más rápido", "fastest"),
            Self::Name => lang.pick("nombre", "name"),
        }
    }
}

pub fn sort_servers(servers: &mut [Server], sort: ServerSort) {
    match sort {
        ServerSort::Users => servers.sort_by_key(|s| std::cmp::Reverse(s.users)),
        ServerSort::Files => servers.sort_by_key(|s| std::cmp::Reverse(s.files)),
        // A server that has not answered (0 ms) goes last.
        ServerSort::Ping => servers.sort_by_key(|s| (s.ping == 0, s.ping)),
        ServerSort::Name => servers.sort_by_key(|s| s.name.to_lowercase()),
    }
}

/// How the downloads are ordered (`o` goes round them).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DownloadSort {
    /// As aMule has them.
    #[default]
    Queue,
    Progress,
    Speed,
    Name,
}

impl DownloadSort {
    pub fn next(self) -> Self {
        crate::domain::cycle(&[Self::Queue, Self::Progress, Self::Speed, Self::Name], self)
    }

    pub fn label(self, lang: crate::i18n::Lang) -> &'static str {
        match self {
            Self::Queue => lang.pick("la cola", "the queue"),
            Self::Progress => lang.pick("avance", "progress"),
            Self::Speed => lang.pick("velocidad", "speed"),
            Self::Name => lang.pick("nombre", "name"),
        }
    }
}

pub fn sort_downloads(downloads: &mut [Download], sort: DownloadSort) {
    match sort {
        DownloadSort::Queue => {}
        DownloadSort::Progress => downloads.sort_by(|a, b| b.progress().total_cmp(&a.progress())),
        DownloadSort::Speed => downloads.sort_by_key(|d| std::cmp::Reverse(d.speed)),
        DownloadSort::Name => downloads.sort_by_key(|d| d.name.to_lowercase()),
    }
}

pub fn servers(config: &AmuleConfig) -> Result<(Vec<Server>, Option<String>), String> {
    let mut client = connect(config)?;
    let mut list = client.servers().map_err(fail)?;
    list.sort_by_key(|s| std::cmp::Reverse(s.users));
    let on = client.status().map_err(fail)?.connection.server.map(|s| s.address());
    Ok((list, on))
}

pub fn server_op(config: &AmuleConfig, lang: crate::i18n::Lang, op: ServerOp) -> Result<String, String> {
    match op {
        ServerOp::Update => {
            // tubetui downloads the list itself and adds the servers one by one: aMule 2.3 stops when
            // it fetches a list on its own.
            let met = fetch_server_met().map_err(|e| format!("{}: {e}", lang.pick("no pude bajar la lista", "could not download the list")))?;
            let found = parse_server_met(&met);
            if found.is_empty() {
                return Err(lang.pick("la lista bajada no tiene servidores", "the downloaded list has no servers").into());
            }
            let mut client = connect(config)?;
            let mut added = 0;
            for (address, name) in found.iter().take(300) {
                let result = client.add_server(address, name);
                match result {
                    Ok(()) => added += 1,
                    // aMule drops the ones it already has, or that are not good; the rest go on.
                    Err(_) => client = connect(config)?,
                }
            }
            let known = client.servers().map_err(fail)?.len();
            Ok(if added == 0 {
                format!("{} ({known})", lang.pick("lista bajada: ya tenías todos esos servidores", "list downloaded: you already had all of those servers"))
            } else {
                format!("{} {added} {} ({known} {})", lang.pick("lista bajada:", "list downloaded:"), lang.pick("servidores nuevos", "new servers"), lang.pick("en total", "in all"))
            })
        }
        ServerOp::Connect(server) => {
            connect(config)?.connect_server(&server).map_err(fail)?;
            Ok(format!("{} {}…", lang.pick("conectando a", "connecting to"), server.name))
        }
        ServerOp::Remove(server) => {
            connect(config)?.remove_server(&server).map_err(fail)?;
            Ok(format!("{} {}", lang.pick("servidor quitado:", "server removed:"), server.name))
        }
        ServerOp::Add(address) => {
            connect(config)?.add_server(address.trim(), "").map_err(fail)?;
            Ok(lang.pick("servidor agregado", "server added").into())
        }
    }
}

/// Starts downloading a file a search found.
/// Asking twice for the same file does nothing in aMule (it logs "already downloading" and says
/// no more), so the queue is read first and the answer is said here.
pub fn download_result(config: &AmuleConfig, hash: &[u8; 16]) -> Result<String, String> {
    let mut client = connect(config)?;
    if client.downloads().map_err(fail)?.iter().any(|d| d.hash.as_ref() == Some(hash)) {
        return Ok("already in the queue".into());
    }
    client.download_result(hash).map_err(fail)?;
    Ok(String::new())
}

#[cfg(test)]
mod tests {
    /// A `server.met` as the network serves it: a header, a count, and per server an
    /// address, a port and tags (the name is one of them).
    #[test]
    fn the_ports_of_the_config_replace_the_emule_ones_and_not_the_web_servers() {
        let text = "[eMule]\nPort=14662\nUDPPort=14672\nTempDir=/t\n[WebServer]\nPort=4711\n";
        let set = with_ports(text, 4662, 4672);
        assert_eq!(set, "[eMule]\nPort=4662\nUDPPort=4672\nTempDir=/t\n[WebServer]\nPort=4711\n");
        assert_eq!(with_ports(&set, 4662, 4672), set, "again changes nothing");
    }

    #[test]
    fn a_new_daemon_downloads_into_incoming_and_temp_beside_the_config() {
        let (incoming, temp) = default_folders(std::path::Path::new("/data/amule"));
        assert!(incoming.ends_with("Incoming") && temp.ends_with("Temp"));
        assert_eq!(incoming.parent(), temp.parent());
        assert!(incoming.parent().is_some_and(|p| p.ends_with("tubetui")), "{incoming:?}");
    }

    #[test]
    fn a_server_met_gives_the_address_and_name_of_each_server() {
        let mut met = vec![0xE0, 2, 0, 0, 0];
        // 1.2.3.4:4661, one tag: name (short id 1, string) "Uno".
        met.extend([1, 2, 3, 4, 0x35, 0x12, 1, 0, 0, 0, 0x82, 0x01, 3, 0, b'U', b'n', b'o']);
        // 5.6.7.8:4242, two tags: a number (id 0x0B) and the name by a long string tag.
        met.extend([5, 6, 7, 8, 0x92, 0x10, 2, 0, 0, 0, 0x83, 0x0B, 9, 0, 0, 0, 0x82, 0x01, 3, 0, b'D', b'o', b's']);
        assert_eq!(
            parse_server_met(&met),
            vec![("1.2.3.4:4661".to_owned(), "Uno".to_owned()), ("5.6.7.8:4242".to_owned(), "Dos".to_owned())]
        );
        assert!(parse_server_met(b"<html>").is_empty(), "a page that is not a list gives nothing");
        assert_eq!(parse_server_met(&met[..30]).len(), 1, "a cut list gives the servers it has");
    }

    #[test]
    fn servers_and_downloads_are_ordered_the_way_asked() {
        let server = |name: &str, users, ping| Server { name: name.into(), users, ping, ..Default::default() };
        let mut list = vec![server("b", 5, 0), server("a", 9, 300), server("c", 1, 40)];
        sort_servers(&mut list, ServerSort::Users);
        assert_eq!(list.iter().map(|s| s.name.as_str()).collect::<String>(), "abc");
        sort_servers(&mut list, ServerSort::Ping);
        assert_eq!(list.iter().map(|s| s.name.as_str()).collect::<String>(), "cab", "no answer goes last");
        sort_servers(&mut list, ServerSort::Name);
        assert_eq!(list.iter().map(|s| s.name.as_str()).collect::<String>(), "abc");
    }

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
    fn updating_the_servers_downloads_the_list_and_adds_it_to_the_daemon() {
        let addr = std::env::var("AMULE_EC_ADDR").unwrap_or("127.0.0.1:4712".into());
        let password = std::env::var("AMULE_EC_PASSWORD").unwrap_or_default();
        let config = AmuleConfig { address: addr, password, ..AmuleConfig::default() };
        // The daemon may have them all: take three out, and the update has to bring them back.
        let (all, _) = servers(&config).expect("servers");
        for server in all.iter().take(3) {
            server_op(&config, crate::i18n::Lang::En, ServerOp::Remove(server.clone())).expect("remove");
        }
        let (before, _) = servers(&config).expect("servers");
        assert_eq!(before.len(), all.len().saturating_sub(3));
        let said = server_op(&config, crate::i18n::Lang::En, ServerOp::Update).expect("update");
        let (after, _) = servers(&config).expect("servers");
        println!("{said}: {} -> {}", before.len(), after.len());
        assert_eq!(after.len(), all.len(), "{said}");
    }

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
    fn the_daemon_config_has_the_networks_and_the_remote_control_on() {
        let text = managed_conf_text("/in", "/tmp", "abc", true, (14662, 14672));
        let conf = parse_conf("/x".into(), &text);
        assert!(conf.accept && conf.port == 14712 && conf.password_hash == "abc", "{text}");
        assert!(text.contains("ConnectToED2K=1") && text.contains("ConnectToKad=1") && text.contains("IncomingDir=/in"), "{text}");
        assert!(text.contains("Ed2kServersUrl="), "3.x downloads its lists");
        assert!(!managed_conf_text("/in", "/tmp", "abc", false, (14662, 14672)).contains("Url="), "2.3 stops when it does: it gets the copied lists");
        assert_eq!(hex_md5("test"), "098f6bcd4621d373cade4e832627b4f6");
        assert_ne!(random_password(), random_password());
    }

    #[test]
    fn the_guide_says_what_to_do_next_in_each_case() {
        use crate::i18n::Lang;
        let dir = std::path::Path::new("/data/amule");
        let text = |daemon: Option<(&str, Option<&str>)>, managed: Option<&std::path::Path>| {
            setup_lines(Lang::En, daemon, Some("sudo apt install amule-daemon"), managed).join("\n")
        };
        let none = text(None, None);
        assert!(none.contains("is missing") && none.contains("sudo apt install amule-daemon") && none.contains("amule-org/amule/releases"), "{none}");
        assert!(none.contains("Press Enter here") && none.contains("Settings → Files"), "{none}");
        let found = text(Some(("/usr/bin/amuled", Some("2.3.3"))), None);
        assert!(found.contains("found: 2.3.3") && found.contains("3.x is out") && found.contains("do not need to open aMule"), "{found}");
        let stopped = text(Some(("/opt/amuled", Some("3.0.1"))), Some(dir));
        assert!(stopped.contains("not running"), "{stopped}");
        let unit = unit_text("/opt/amuled", dir);
        assert!(unit.contains("ExecStart=/opt/amuled -c /data/amule") && unit.contains("WantedBy=default.target"), "{unit}");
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
