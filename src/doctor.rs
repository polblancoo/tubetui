//! What tubetui needs from the system (mpv, yt-dlp…), whether it is there,
//! and the command that installs it with this system's package manager.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::SystemTime;

use crate::i18n::Text;

/// yt-dlp older than this many days often fails: YouTube changes all the time.
const YT_DLP_MAX_AGE_DAYS: i64 = 90;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Manager {
    Apt,
    Pacman,
    Dnf,
    Zypper,
    Brew,
    Winget,
    Unknown,
}

impl Manager {
    pub fn name(self) -> &'static str {
        match self {
            Self::Apt => "apt",
            Self::Pacman => "pacman",
            Self::Dnf => "dnf",
            Self::Zypper => "zypper",
            Self::Brew => "Homebrew",
            Self::Winget => "winget",
            Self::Unknown => "?",
        }
    }
}

/// The package manager, from the OS and Linux's `/etc/os-release`.
pub fn manager(os: &str, os_release: &str) -> Manager {
    match os {
        "windows" => return Manager::Winget,
        "macos" => return Manager::Brew,
        _ => {}
    }
    let field = |key: &str| {
        os_release
            .lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
            .map(|v| v.trim_matches('"').to_lowercase())
            .unwrap_or_default()
    };
    let ids = format!("{} {}", field("ID"), field("ID_LIKE"));
    let is = |names: &[&str]| ids.split_whitespace().any(|id| names.contains(&id));
    if is(&["debian", "ubuntu"]) {
        Manager::Apt
    } else if is(&["arch", "manjaro", "endeavouros"]) {
        Manager::Pacman
    } else if is(&["fedora", "rhel", "centos"]) {
        Manager::Dnf
    } else if is(&["opensuse", "suse", "opensuse-tumbleweed", "opensuse-leap"]) {
        Manager::Zypper
    } else {
        Manager::Unknown
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Mpv,
    YtDlp,
    Ffmpeg,
    Kitty,
    Xdotool,
    Xwininfo,
    Xprop,
    Wmctrl,
    /// aMule's daemon (`amuled`), which the P2P downloads of tubetui control.
    Amuled,
    /// The keyring the browsers' cookie key is in, and what yt-dlp needs to open it.
    Keyring,
    /// A JavaScript runtime (deno, or node / bun): YouTube makes yt-dlp solve a challenge with it.
    JsRuntime,
}

impl Tool {
    pub fn program(self) -> &'static str {
        match self {
            Self::Mpv => "mpv",
            Self::YtDlp => "yt-dlp",
            Self::Ffmpeg => "ffmpeg",
            Self::Kitty => "kitty",
            Self::Xdotool => "xdotool",
            Self::Xwininfo => "xwininfo",
            Self::Xprop => "xprop",
            Self::Wmctrl => "wmctrl",
            Self::Amuled => "amuled",
            Self::Keyring => "keyring",
            Self::JsRuntime => "deno",
        }
    }

    pub fn required(self) -> bool {
        matches!(self, Self::Mpv | Self::YtDlp)
    }

    /// What it is for.
    pub fn purpose(self) -> Text {
        match self {
            Self::Mpv => Text::new("reproduce los videos y la música", "plays videos and music"),
            Self::YtDlp => Text::new("lee YouTube: listas, sesión y videos", "reads YouTube: lists, login and videos"),
            Self::Ffmpeg => Text::new("descargas con video y audio juntos (d)", "downloads with video and sound (d)"),
            Self::Kitty => {
                Text::new("terminal con el video dentro de la app", "terminal with the video inside the app")
            }
            Self::Xdotool => Text::new("modo superpuesto (X11)", "overlay mode (X11)"),
            Self::Xwininfo => Text::new("modo superpuesto (X11)", "overlay mode (X11)"),
            Self::Xprop => Text::new("modo superpuesto (X11)", "overlay mode (X11)"),
            Self::Wmctrl => Text::new("pantalla completa de la terminal (X11)", "terminal fullscreen (X11)"),
            Self::Amuled => Text::new(
                "daemon de aMule: las descargas P2P (eD2k) de tubetui",
                "aMule daemon: the P2P (eD2k) downloads of tubetui",
            ),
            Self::Keyring => Text::new(
                "llavero: guarda la clave de la sesión de Chrome/Brave",
                "keyring: holds the key to Chrome/Brave's login",
            ),
            Self::JsRuntime => Text::new(
                "JavaScript: sin esto YouTube no entrega los videos (deno, node o bun)",
                "JavaScript: without it YouTube gives no videos (deno, node or bun)",
            ),
        }
    }

    /// Package name for `manager`; `None` when it has none there.
    fn package(self, manager: Manager) -> Option<&'static str> {
        use Manager::*;
        Some(match (self, manager) {
            (_, Unknown) | (Self::Keyring | Self::JsRuntime, _) => return None,
            (Self::Amuled, Winget) => return None,
            (Self::Amuled, Apt) => "amule-daemon",
            (Self::Amuled, _) => "amule",
            (Self::Mpv, Winget) => "mpv-player.mpv-CI.MSVC",
            (Self::YtDlp, Winget) => "yt-dlp.yt-dlp",
            (Self::Ffmpeg, Winget) => "Gyan.FFmpeg",
            (Self::Kitty | Self::Xdotool | Self::Xwininfo | Self::Xprop | Self::Wmctrl, Winget) => return None,
            (Self::Xdotool | Self::Xwininfo | Self::Xprop | Self::Wmctrl, Brew) => return None,
            (Self::Ffmpeg, Dnf) => "ffmpeg-free",
            (Self::Xwininfo | Self::Xprop, Apt) => "x11-utils",
            (Self::Xwininfo, Pacman) => "xorg-xwininfo",
            (Self::Xprop, Pacman) => "xorg-xprop",
            (tool, _) => tool.program(),
        })
    }
}

/// The tools worth checking here: the X11 helpers only where X11 is.
pub fn tools(os: &str) -> Vec<Tool> {
    let mut tools = vec![Tool::Mpv, Tool::YtDlp, Tool::JsRuntime, Tool::Ffmpeg];
    if os != "windows" {
        tools.extend([Tool::Kitty, Tool::Amuled]);
    }
    if os == "linux" {
        tools.extend([Tool::Xdotool, Tool::Xwininfo, Tool::Xprop, Tool::Wmctrl, Tool::Keyring]);
    }
    tools
}

/// The command that installs `tool`; `None` when the manager is unknown or
/// has no package for it.
pub fn install_command(tool: Tool, manager: Manager) -> Option<String> {
    if tool == Tool::JsRuntime {
        // Deno's own installer where the distro has no package; it needs no root.
        return Some(
            match manager {
                Manager::Brew => "brew install deno",
                Manager::Winget => "winget install --id DenoLand.Deno -e",
                Manager::Pacman => "sudo pacman -S deno",
                _ => "curl -fsSL https://deno.land/install.sh | sh -s -- -y",
            }
            .into(),
        );
    }
    // Distro packages of yt-dlp lag months behind YouTube; pipx keeps it current.
    if tool == Tool::YtDlp && manager == Manager::Apt {
        return Some("sudo apt install pipx && pipx install 'yt-dlp[default]'".into());
    }
    let package = tool.package(manager)?;
    Some(match manager {
        Manager::Apt => format!("sudo apt install {package}"),
        Manager::Pacman => format!("sudo pacman -S {package}"),
        Manager::Dnf => format!("sudo dnf install {package}"),
        Manager::Zypper => format!("sudo zypper install {package}"),
        Manager::Brew if tool == Tool::Kitty => "brew install --cask kitty".into(),
        Manager::Brew => format!("brew install {package}"),
        Manager::Winget => format!("winget install --id {package} -e"),
        Manager::Unknown => return None,
    })
}

/// How to bring an old yt-dlp up to date, depending on where it is.
pub fn update_yt_dlp(path: &str, manager: Manager) -> String {
    if path.contains("pipx") || path.contains("/.local/bin/") {
        // `[default]` brings yt-dlp-ejs, which YouTube's JavaScript challenge needs.
        "pipx install --force 'yt-dlp[default]'".into()
    } else {
        match manager {
            // The distro's copy stays first on PATH unless it goes.
            Manager::Apt => {
                "sudo apt remove yt-dlp && sudo apt install pipx && pipx install 'yt-dlp[default]' && pipx ensurepath".into()
            }
            Manager::Pacman => "sudo pacman -Syu yt-dlp".into(),
            Manager::Dnf => "sudo dnf upgrade yt-dlp".into(),
            Manager::Zypper => "sudo zypper update yt-dlp".into(),
            Manager::Brew => "brew upgrade yt-dlp".into(),
            Manager::Winget => "winget upgrade --id yt-dlp.yt-dlp -e".into(),
            Manager::Unknown => "yt-dlp -U".into(),
        }
    }
}

/// How to give yt-dlp the `secretstorage` module it opens gnome-keyring with.
pub fn install_secretstorage(yt_dlp: &str, manager: Manager) -> String {
    if yt_dlp.contains("pipx") || yt_dlp.contains("/.local/bin/") {
        return "pipx inject yt-dlp secretstorage".into();
    }
    match manager {
        Manager::Apt => "sudo apt install python3-secretstorage".into(),
        Manager::Pacman => "sudo pacman -S python-secretstorage".into(),
        Manager::Dnf => "sudo dnf install python3-secretstorage".into(),
        Manager::Zypper => "sudo zypper install python3-SecretStorage".into(),
        _ => "pip install secretstorage".into(),
    }
}

/// One line of the check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub tool: Tool,
    /// Where it is, and its version when it tells.
    pub found: Option<(String, Option<String>)>,
    /// yt-dlp is there but too old; for the keyring, yt-dlp can't open it.
    pub outdated: bool,
    /// What to run: install it, or update it.
    pub fix: Option<String>,
}

impl Check {
    pub fn ok(&self) -> bool {
        self.found.is_some() && !self.outdated
    }
}

/// Looks for every tool on this machine (runs `--version` of the ones found).
pub fn run() -> (Manager, Vec<Check>) {
    let os = std::env::consts::OS;
    let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let manager = manager(os, &release);
    let checks = tools(os)
        .into_iter()
        .map(|tool| check(tool, manager))
        // No keyring is fine: the browsers then keep their cookies unencrypted.
        .filter(|c| c.tool != Tool::Keyring || c.found.is_some())
        .collect();
    (manager, checks)
}

fn check(tool: Tool, manager: Manager) -> Check {
    if tool == Tool::Keyring {
        return check_keyring(manager);
    }
    if tool == Tool::JsRuntime {
        return match find_js_runtime(find) {
            Some((_, path)) => Check { tool, found: Some((path.display().to_string(), None)), outdated: false, fix: None },
            None => Check { tool, found: None, outdated: false, fix: install_command(tool, manager) },
        };
    }
    let Some(path) = find(tool.program()) else {
        return Check { tool, found: None, outdated: false, fix: install_command(tool, manager) };
    };
    let path = path.display().to_string();
    let version = version_of(tool, &path);
    let outdated =
        tool == Tool::YtDlp && version.as_deref().is_some_and(|v| yt_dlp_age_days(v, today()) > YT_DLP_MAX_AGE_DAYS);
    let fix = outdated.then(|| update_yt_dlp(&path, manager));
    Check { tool, found: Some((path, version)), outdated, fix }
}

/// The keyring found (as yt-dlp names it), and whether yt-dlp can open it:
/// gnome-keyring needs its `secretstorage` module, KWallet `kwallet-query`.
fn check_keyring(manager: Manager) -> Check {
    let keyring = crate::session::detect_keyring();
    let mut check = Check { tool: Tool::Keyring, found: None, outdated: false, fix: None };
    if keyring.is_empty() {
        return check;
    }
    if keyring.starts_with("KWALLET") {
        check.outdated = find("kwallet-query").is_none();
    } else if let Some(yt_dlp) = find("yt-dlp") {
        let yt_dlp = yt_dlp.display().to_string();
        // `-v` lists the optional modules yt-dlp could load.
        let out = Command::new(&yt_dlp).arg("-v").stdin(Stdio::null()).output();
        let text = out.map(|o| String::from_utf8_lossy(&o.stderr).into_owned()).unwrap_or_default();
        if text.contains("Optional libraries") && !text.contains("secretstorage") {
            check.outdated = true;
            check.fix = Some(install_secretstorage(&yt_dlp, manager));
        }
    }
    check.found = Some((keyring.clone(), Some(keyring)));
    check
}

/// The program on `PATH` (with Windows' `.exe`) or, on Windows, where the
/// usual installers leave it without adding it to `PATH`.
pub fn find(program: &str) -> Option<PathBuf> {
    let names =
        if cfg!(windows) { vec![format!("{program}.exe"), program.to_owned()] } else { vec![program.to_owned()] };
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let on_path = std::env::split_paths(&paths).flat_map(|dir| names.iter().map(move |n| dir.join(n)));
    let installed = if cfg!(windows) { known_places(program, |key| std::env::var(key).ok()) } else { Vec::new() };
    // Deno's installer puts it here and only a new shell has it on `PATH`.
    let deno = std::env::var_os("HOME").filter(|_| program == "deno").map(|h| PathBuf::from(h).join(".deno/bin/deno"));
    on_path.chain(installed).chain(deno).find(|p| p.is_file())
}

/// The JavaScript runtime yt-dlp can use: deno first (its default), then node or bun.
fn find_js_runtime(find: impl Fn(&str) -> Option<PathBuf>) -> Option<(&'static str, PathBuf)> {
    ["deno", "node", "bun"].into_iter().find_map(|name| find(name).map(|path| (name, path)))
}

/// `--js-runtimes` for yt-dlp when it would not find the runtime itself (no deno on `PATH`,
/// only node or bun, or deno outside `PATH`); nothing otherwise. Not before yt-dlp 2025.11.12.
pub fn js_runtime_args() -> Vec<String> {
    #[cfg(test)]
    {
        Vec::new()
    }
    #[cfg(not(test))]
    {
        static ARGS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
        ARGS.get_or_init(|| {
            let Some(yt_dlp) = find("yt-dlp") else { return Vec::new() };
            let version = version_of(Tool::YtDlp, &yt_dlp.display().to_string());
            let Some((name, path)) = find_js_runtime(find) else { return Vec::new() };
            let on_path = std::env::var_os("PATH")
                .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| path.starts_with(dir)));
            if version.is_some_and(|v| supports_js_runtimes(&v)) && !(name == "deno" && on_path) {
                vec!["--js-runtimes".into(), format!("{name}:{}", path.display())]
            } else {
                Vec::new()
            }
        })
        .clone()
    }
}

/// The same for mpv's `ytdl-raw-options`: `js-runtimes=node:/usr/bin/node`.
pub fn js_runtime_raw_option() -> Option<String> {
    js_runtime_args().get(1).map(|value| format!("js-runtimes={value}"))
}

/// yt-dlp learnt `--js-runtimes` in 2025.11.12.
fn supports_js_runtimes(version: &str) -> bool {
    let mut parts = version.split('.').map(|p| p.parse::<i64>().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0), parts.next().unwrap_or(0)) >= (2025, 11, 12)
}

/// Whether yt-dlp's error is YouTube's JavaScript challenge going unsolved.
pub fn needs_js_runtime(error: &str) -> bool {
    error.contains("Requested format is not available") || error.contains("challenge solving failed")
}

/// What to run: the program found, or its bare name (the error then says it is missing).
pub fn program(name: &str) -> PathBuf {
    find(name).unwrap_or_else(|| PathBuf::from(name))
}

/// The folder winget unpacks `mpv-player.mpv-CI.MSVC` into.
const WINGET_MPV: &str = "mpv-player.mpv-CI.MSVC_Microsoft.Winget.Source_8wekyb3d8bbwe";

/// Where Windows installers put mpv and yt-dlp: winget (its links, its
/// packages, the old "MPV Player" installer), a hand-made `C:\mpv`, scoop.
fn known_places(program: &str, env: impl Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let exe = format!("{program}.exe");
    let under = |key: &str, dirs: &[&str]| {
        env(key).map(|base| dirs.iter().fold(PathBuf::from(base), |path, dir| path.join(dir)).join(&exe))
    };
    let places = match program {
        "mpv" => vec![
            under("LOCALAPPDATA", &["Microsoft", "WinGet", "Links"]),
            // The official build through winget: a zip unpacked here.
            under("LOCALAPPDATA", &["Microsoft", "WinGet", "Packages", WINGET_MPV]),
            under("ProgramFiles", &["MPV Player"]),
            under("ProgramFiles", &["mpv"]),
            under("LOCALAPPDATA", &["Programs", "mpv"]),
            under("USERPROFILE", &["scoop", "apps", "mpv", "current"]),
            Some(PathBuf::from(r"C:\mpv").join(&exe)),
        ],
        "yt-dlp" => vec![
            under("LOCALAPPDATA", &["Microsoft", "WinGet", "Links"]),
            under("USERPROFILE", &["scoop", "shims"]),
            under("ProgramFiles", &["yt-dlp"]),
        ],
        _ => Vec::new(),
    };
    places.into_iter().flatten().collect()
}

fn version_of(tool: Tool, path: &str) -> Option<String> {
    let flag = if tool == Tool::Ffmpeg { "-version" } else { "--version" };
    if matches!(tool, Tool::Xdotool | Tool::Xwininfo | Tool::Xprop | Tool::Wmctrl) {
        return None; // there is nothing to compare
    }
    let out = Command::new(path).arg(flag).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    parse_version(tool, &String::from_utf8_lossy(&out.stdout))
}

/// `mpv v0.41.0 …` → `0.41.0`; `2026.08.19` → itself; `ffmpeg version 6.1 …` → `6.1`.
pub fn parse_version(tool: Tool, output: &str) -> Option<String> {
    let first = output.lines().next()?.trim();
    let word = match tool {
        // `aMuleD 3.0.1 compiled with …` or `aMule Daemon 2.3.3 …`: the first number.
        Tool::Amuled => first.split_whitespace().find(|w| w.starts_with(|c: char| c.is_ascii_digit())),
        Tool::YtDlp => first.split_whitespace().next(),
        Tool::Ffmpeg => first.split_whitespace().nth(2),
        _ => first.split_whitespace().nth(1),
    }?;
    Some(word.trim_start_matches('v').to_owned())
}

/// Days since a yt-dlp version (`2026.08.19`, maybe with a fourth part) came out.
pub fn yt_dlp_age_days(version: &str, today: (i64, i64, i64)) -> i64 {
    let mut parts = version.split('.').map(|p| p.parse::<i64>().unwrap_or(0));
    let date = (parts.next().unwrap_or(0), parts.next().unwrap_or(1), parts.next().unwrap_or(1));
    days(today) - days(date)
}

/// Rough day count, fine for "older than three months".
fn days((y, m, d): (i64, i64, i64)) -> i64 {
    y * 365 + (m - 1) * 30 + d
}

fn today() -> (i64, i64, i64) {
    let secs = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let (y, m, d) = crate::domain::civil_from_days(secs.div_euclid(86_400));
    (y, i64::from(m), i64::from(d))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_installers_are_looked_for_where_they_install() {
        let env = |key: &str| match key {
            "ProgramFiles" => Some(r"C:\Program Files".to_owned()),
            "LOCALAPPDATA" => Some(r"C:\Users\pol\AppData\Local".to_owned()),
            _ => None,
        };
        let mpv = known_places("mpv", env);
        assert!(mpv.contains(&PathBuf::from(r"C:\Program Files").join("MPV Player").join("mpv.exe")), "{mpv:?}");
        assert!(mpv.contains(&PathBuf::from(r"C:\mpv").join("mpv.exe")));
        assert_eq!(mpv.len(), 6, "no USERPROFILE: no scoop");
        let yt_dlp = known_places("yt-dlp", env);
        let links = PathBuf::from(r"C:\Users\pol\AppData\Local").join("Microsoft").join("WinGet").join("Links");
        assert_eq!(yt_dlp[0], links.join("yt-dlp.exe"));
        assert!(known_places("kitty", env).is_empty());
    }

    #[test]
    fn package_manager_from_the_system() {
        assert_eq!(manager("linux", "ID=ubuntu\nID_LIKE=debian\n"), Manager::Apt);
        assert_eq!(manager("linux", "ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n"), Manager::Apt);
        assert_eq!(manager("linux", "ID=arch\n"), Manager::Pacman);
        assert_eq!(manager("linux", "ID=endeavouros\nID_LIKE=arch\n"), Manager::Pacman);
        assert_eq!(manager("linux", "ID=fedora\n"), Manager::Dnf);
        assert_eq!(manager("linux", "ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n"), Manager::Zypper);
        assert_eq!(manager("linux", "ID=gentoo\n"), Manager::Unknown);
        assert_eq!(manager("windows", ""), Manager::Winget);
        assert_eq!(manager("macos", ""), Manager::Brew);
    }

    #[test]
    fn install_commands_use_each_systems_names() {
        assert_eq!(install_command(Tool::Mpv, Manager::Apt).unwrap(), "sudo apt install mpv");
        assert_eq!(install_command(Tool::YtDlp, Manager::Apt).unwrap(), "sudo apt install pipx && pipx install 'yt-dlp[default]'");
        assert_eq!(install_command(Tool::Xprop, Manager::Apt).unwrap(), "sudo apt install x11-utils");
        assert_eq!(install_command(Tool::Xwininfo, Manager::Pacman).unwrap(), "sudo pacman -S xorg-xwininfo");
        assert_eq!(install_command(Tool::Ffmpeg, Manager::Dnf).unwrap(), "sudo dnf install ffmpeg-free");
        assert_eq!(
            install_command(Tool::Mpv, Manager::Winget).unwrap(),
            "winget install --id mpv-player.mpv-CI.MSVC -e"
        );
        assert_eq!(install_command(Tool::Kitty, Manager::Brew).unwrap(), "brew install --cask kitty");
        assert_eq!(install_command(Tool::Kitty, Manager::Winget), None);
        assert_eq!(install_command(Tool::Mpv, Manager::Unknown), None);
    }

    #[test]
    fn a_javascript_runtime_is_looked_for_in_order_and_installed_without_root() {
        let has = |names: &'static [&'static str]| {
            move |n: &str| names.contains(&n).then(|| PathBuf::from(format!("/bin/{n}")))
        };
        assert_eq!(find_js_runtime(has(&["node", "deno"])).unwrap().0, "deno");
        assert_eq!(find_js_runtime(has(&["bun", "node"])).unwrap().0, "node");
        assert!(find_js_runtime(has(&[])).is_none());
        assert_eq!(
            install_command(Tool::JsRuntime, Manager::Apt).unwrap(),
            "curl -fsSL https://deno.land/install.sh | sh -s -- -y"
        );
        assert_eq!(install_command(Tool::JsRuntime, Manager::Brew).unwrap(), "brew install deno");
        assert_eq!(install_command(Tool::JsRuntime, Manager::Winget).unwrap(), "winget install --id DenoLand.Deno -e");
        assert!(supports_js_runtimes("2025.11.12") && supports_js_runtimes("2026.03.17"));
        assert!(!supports_js_runtimes("2025.10.22") && !supports_js_runtimes("2024.04.09"));
        assert!(needs_js_runtime("Requested format is not available. Use --list-formats for a list"));
        assert!(!needs_js_runtime("Video unavailable"));
    }

    #[test]
    fn tools_depend_on_the_system() {
        assert_eq!(tools("windows"), [Tool::Mpv, Tool::YtDlp, Tool::JsRuntime, Tool::Ffmpeg]);
        assert!(tools("macos").contains(&Tool::Kitty) && !tools("macos").contains(&Tool::Xdotool));
        assert_eq!(tools("linux").len(), 11);
        assert!(tools("linux").contains(&Tool::Amuled) && !tools("windows").contains(&Tool::Amuled));
        assert!(tools("linux").contains(&Tool::Keyring) && !tools("macos").contains(&Tool::Keyring));
        assert!(Tool::Mpv.required() && Tool::YtDlp.required() && !Tool::Kitty.required());
    }

    #[test]
    fn secretstorage_goes_where_yt_dlp_is() {
        assert_eq!(
            install_secretstorage("/home/u/.local/bin/yt-dlp", Manager::Apt),
            "pipx inject yt-dlp secretstorage"
        );
        assert_eq!(install_secretstorage("/usr/bin/yt-dlp", Manager::Apt), "sudo apt install python3-secretstorage");
        assert_eq!(install_secretstorage("/usr/bin/yt-dlp", Manager::Pacman), "sudo pacman -S python-secretstorage");
    }

    #[test]
    fn versions_and_age() {
        assert_eq!(
            parse_version(Tool::Mpv, "mpv v0.41.0 Copyright © 2000-2025 mpv/MPlayer/mplayer2 projects\n").unwrap(),
            "0.41.0"
        );
        assert_eq!(parse_version(Tool::YtDlp, "2026.08.19\n").unwrap(), "2026.08.19");
        assert_eq!(parse_version(Tool::Ffmpeg, "ffmpeg version 6.1.1-3ubuntu5 Copyright\n").unwrap(), "6.1.1-3ubuntu5");
        assert_eq!(parse_version(Tool::Kitty, "kitty 0.39.1 created by Kovid Goyal\n").unwrap(), "0.39.1");
        assert_eq!(parse_version(Tool::Mpv, ""), None);
        assert_eq!(yt_dlp_age_days("2026.08.19", (2026, 10, 10)), 51);
        assert!(yt_dlp_age_days("2024.04.09", (2026, 10, 10)) > YT_DLP_MAX_AGE_DAYS);
        assert_eq!(update_yt_dlp("/home/u/.local/bin/yt-dlp", Manager::Apt), "pipx install --force 'yt-dlp[default]'");
        assert_eq!(update_yt_dlp("/usr/bin/yt-dlp", Manager::Pacman), "sudo pacman -Syu yt-dlp");
        assert_eq!(
            update_yt_dlp("/usr/bin/yt-dlp", Manager::Apt),
            "sudo apt remove yt-dlp && sudo apt install pipx && pipx install 'yt-dlp[default]' && pipx ensurepath"
        );
    }

    #[test]
    fn a_check_is_ok_only_when_found_and_current() {
        let found =
            Check { tool: Tool::YtDlp, found: Some(("/usr/bin/yt-dlp".into(), None)), outdated: false, fix: None };
        assert!(found.ok());
        assert!(!Check { outdated: true, ..found.clone() }.ok());
        assert!(!Check { found: None, ..found }.ok());
    }
}
