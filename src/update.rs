//! Is there a newer release? Asks GitHub at most once a day and, when there
//! is one, says how to get it on this machine: the package that fits how
//! tubetui was installed here, or `cargo install` when none does.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use serde_json::Value;

const LATEST: &str = "https://api.github.com/repos/polblancoo/tubetui/releases/latest";
const DOWNLOAD: &str = "https://github.com/polblancoo/tubetui/releases/download";
/// GitHub is asked again only after this long; meanwhile the answer is cached.
const RECHECK: Duration = Duration::from_secs(24 * 3600);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    /// `0.5.2`.
    pub version: String,
    pub how: Install,
    /// tubetui can install it by itself here.
    pub automatic: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Install {
    /// A command to paste in a terminal.
    Command(String),
    /// A file to download and open (the Windows installer).
    Link(String),
}

/// The release file tubetui can unpack over itself on this kind of machine.
fn package(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Some("tubetui-x86_64-linux.tar.gz"),
        ("macos", "aarch64") => Some("tubetui-aarch64-macos.tar.gz"),
        _ => None,
    }
}

/// `tubetui.previous`: the version an update replaced, kept to go back to.
pub fn previous(exe: &Path) -> PathBuf {
    beside(exe, "previous")
}

/// Exists from an update until the new version has run well once; counts the
/// times it started.
fn trial(exe: &Path) -> PathBuf {
    beside(exe, "updated")
}

fn beside(exe: &Path, suffix: &str) -> PathBuf {
    let mut name = exe.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(suffix);
    exe.with_file_name(name)
}

/// Downloads release `version` and puts it where `exe` is, keeping the
/// current one to go back to. Blocking.
pub fn install(version: &str, exe: &Path) -> Result<(), String> {
    let name = package(std::env::consts::OS, std::env::consts::ARCH).ok_or("no package for this machine")?;
    // Beside the program: the final rename can't cross disks.
    let work = beside(exe, "download");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let result = fetch(&format!("{DOWNLOAD}/v{version}/{name}"), &work.join(name))
        .and_then(|()| unpack(&work.join(name), &work))
        .and_then(|()| replace(&work.join("tubetui/tubetui"), exe, version));
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn fetch(url: &str, to: &Path) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(300))).build().into();
    let reply = agent
        .get(url)
        .header("User-Agent", concat!("tubetui/", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|e| e.to_string())?;
    let mut file = std::fs::File::create(to).map_err(|e| e.to_string())?;
    std::io::copy(&mut reply.into_body().into_reader(), &mut file).map_err(|e| e.to_string())?;
    Ok(())
}

fn unpack(archive: &Path, into: &Path) -> Result<(), String> {
    let status = Command::new("tar").arg("-xzf").arg(archive).arg("-C").arg(into).status();
    match status {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("tar: {s}")),
        Err(e) => Err(format!("tar: {e}")),
    }
}

/// Swaps `exe` for `new`, only if `new` runs here and says it is `version`: a
/// broken download never replaces a working program.
fn replace(new: &Path, exe: &Path, version: &str) -> Result<(), String> {
    let out = Command::new(new).arg("--version").output().map_err(|e| format!("the new version doesn't run: {e}"))?;
    let said = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() || said.split_whitespace().last() != Some(version) {
        return Err(format!("the new version doesn't run here (--version: {} {})", out.status, said.trim()));
    }
    std::fs::copy(exe, previous(exe)).map_err(|e| format!("backup: {e}"))?;
    std::fs::rename(new, exe).map_err(|e| format!("{}: {e}", exe.display()))?;
    std::fs::write(trial(exe), "0").map_err(|e| e.to_string())
}

/// Puts the previous version back.
pub fn rollback(exe: &Path) -> Result<(), String> {
    // `tubetui.previous --rollback` works too, for when `tubetui` won't start.
    let exe = match exe.to_str().and_then(|p| p.strip_suffix(".previous")) {
        Some(path) => PathBuf::from(path),
        None => exe.to_owned(),
    };
    let old = previous(&exe);
    if !old.is_file() {
        return Err("there is no previous version to go back to".into());
    }
    // Copy, then rename: the program being replaced may be the one running.
    let copy = beside(&exe, "restore");
    std::fs::copy(&old, &copy).and_then(|_| std::fs::rename(&copy, &exe)).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(trial(&exe));
    Ok(())
}

/// Call first thing when the program starts. After an update that never got to
/// run well in two tries, puts the previous version back: true then.
pub fn failed_update_undone(exe: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(trial(exe)) else { return false };
    let starts: u32 = text.trim().parse().unwrap_or(0);
    if starts >= 2 {
        return rollback(exe).is_ok();
    }
    let _ = std::fs::write(trial(exe), (starts + 1).to_string());
    false
}

/// The program is running well: the update, if there was one, stays.
pub fn started_well(exe: &Path) {
    let _ = std::fs::remove_file(trial(exe));
}

/// The newer release for this machine, if any. `cache` keeps the last
/// answer (`<unix time> <tag> <asset> <asset>…`) so GitHub is asked once a day.
pub fn check(cache: &Path) -> Result<Option<Update>, String> {
    let cached = std::fs::read_to_string(cache).ok().and_then(|text| parse_cache(&text));
    let fresh = cached.as_ref().is_some_and(|(at, ..)| now().saturating_sub(*at) < RECHECK.as_secs());
    let (tag, assets) = match cached {
        Some((_, tag, assets)) if fresh => (tag, assets),
        _ => {
            let (tag, assets) = fetch_latest()?;
            let line = format!("{} {tag} {}", now(), assets.join(" "));
            if let Some(dir) = cache.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(cache, line);
            (tag, assets)
        }
    };
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    Ok(update_for(env!("CARGO_PKG_VERSION"), &tag, &assets, &exe, std::env::consts::OS, std::env::consts::ARCH))
}

fn fetch_latest() -> Result<(String, Vec<String>), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(10))).build().into();
    let reply = agent
        .get(LATEST)
        .header("User-Agent", concat!("tubetui/", env!("CARGO_PKG_VERSION")))
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?;
    let text = reply.into_body().read_to_string().map_err(|e| e.to_string())?;
    let json: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    parse_latest(&json).ok_or_else(|| "respuesta de GitHub sin versión".into())
}

/// Tag and asset names of GitHub's "latest release" answer.
pub fn parse_latest(json: &Value) -> Option<(String, Vec<String>)> {
    let tag = json["tag_name"].as_str()?.to_owned();
    let assets = json["assets"].as_array()?.iter().filter_map(|a| a["name"].as_str().map(str::to_owned)).collect();
    Some((tag, assets))
}

fn parse_cache(text: &str) -> Option<(u64, String, Vec<String>)> {
    let mut words = text.split_whitespace();
    let at = words.next()?.parse().ok()?;
    let tag = words.next()?.to_owned();
    Some((at, tag, words.map(str::to_owned).collect()))
}

fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// `1.2.3` → `(1, 2, 3)`; a leading `v` and anything after `-` are ignored.
fn version(text: &str) -> Option<(u64, u64, u64)> {
    let core = text.trim_start_matches('v').split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|p| p.parse().ok());
    Some((parts.next()??, parts.next().flatten().unwrap_or(0), parts.next().flatten().unwrap_or(0)))
}

/// The update for a machine (`os`, `arch`) running `current` from `exe`,
/// when `tag` is newer.
pub fn update_for(current: &str, tag: &str, assets: &[String], exe: &str, os: &str, arch: &str) -> Option<Update> {
    if version(tag)? <= version(current)? {
        return None;
    }
    let has = |name: &str| assets.iter().any(|a| a == name);
    let url = |name: &str| format!("{DOWNLOAD}/{tag}/{name}");
    let cargo = Install::Command("cargo install tubetui".into());
    let from_cargo = exe.contains(".cargo/bin") || exe.contains(r".cargo\bin");
    let how = match (os, arch) {
        _ if from_cargo => cargo,
        ("linux", "x86_64") if exe.starts_with("/usr/bin/") && has("tubetui_amd64.deb") => {
            Install::Command(format!("curl -LO {} && sudo apt install ./tubetui_amd64.deb", url("tubetui_amd64.deb")))
        }
        ("linux", "x86_64") if has("tubetui-x86_64-linux.tar.gz") => Install::Command(format!(
            "curl -L {} | tar xz && install -m755 tubetui/tubetui {exe}",
            url("tubetui-x86_64-linux.tar.gz")
        )),
        ("windows", "x86_64") if has("tubetui-x86_64-windows-setup.exe") => {
            Install::Link(url("tubetui-x86_64-windows-setup.exe"))
        }
        ("macos", "aarch64") if has("tubetui-aarch64-macos.tar.gz") => Install::Command(format!(
            "curl -L {} | tar xz && install -m755 tubetui/tubetui {exe}",
            url("tubetui-aarch64-macos.tar.gz")
        )),
        _ => cargo,
    };
    // The .deb needs root, and the Windows installer is run by hand.
    let automatic = package(os, arch).is_some_and(|name| has(name)) && !exe.starts_with("/usr/");
    Some(Update { version: tag.trim_start_matches('v').to_owned(), how, automatic })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assets() -> Vec<String> {
        [
            "tubetui_amd64.deb",
            "tubetui-x86_64-linux.tar.gz",
            "tubetui-x86_64-windows-setup.exe",
            "tubetui-x86_64-windows.zip",
            "tubetui-aarch64-macos.tar.gz",
        ]
        .map(String::from)
        .to_vec()
    }

    fn how(exe: &str, os: &str, arch: &str) -> Install {
        update_for("0.5.1", "v0.6.0", &assets(), exe, os, arch).unwrap().how
    }

    #[test]
    fn only_newer_versions_count() {
        assert_eq!(update_for("0.5.1", "v0.5.1", &assets(), "/usr/bin/tubetui", "linux", "x86_64"), None);
        assert_eq!(update_for("0.5.1", "v0.5.0", &assets(), "/usr/bin/tubetui", "linux", "x86_64"), None);
        assert_eq!(update_for("0.5.1", "garbage", &assets(), "/usr/bin/tubetui", "linux", "x86_64"), None);
        let update = update_for("0.5.1", "v0.10.0", &assets(), "/usr/bin/tubetui", "linux", "x86_64").unwrap();
        assert_eq!(update.version, "0.10.0", "numbers, not text: 10 > 5");
        assert!(version("1.2.3-beta") == Some((1, 2, 3)) && version("v2") == Some((2, 0, 0)));
    }

    #[test]
    fn the_package_matches_how_it_was_installed() {
        let deb = how("/usr/bin/tubetui", "linux", "x86_64");
        assert_eq!(
            deb,
            Install::Command(
                "curl -LO https://github.com/polblancoo/tubetui/releases/download/v0.6.0/tubetui_amd64.deb \
                 && sudo apt install ./tubetui_amd64.deb"
                    .into()
            )
        );
        let Install::Command(tar) = how("/home/u/.local/bin/tubetui", "linux", "x86_64") else { panic!() };
        assert!(tar.contains(
            "tubetui-x86_64-linux.tar.gz | tar xz && install -m755 tubetui/tubetui /home/u/.local/bin/tubetui"
        ));
        assert_eq!(
            how("/home/u/.cargo/bin/tubetui", "linux", "x86_64"),
            Install::Command("cargo install tubetui".into())
        );
        assert_eq!(
            how(r"C:\Users\u\AppData\Local\Programs\tubetui\tubetui.exe", "windows", "x86_64"),
            Install::Link(
                "https://github.com/polblancoo/tubetui/releases/download/v0.6.0/tubetui-x86_64-windows-setup.exe"
                    .into()
            )
        );
        assert_eq!(
            how(r"C:\Users\u\.cargo\bin\tubetui.exe", "windows", "x86_64"),
            Install::Command("cargo install tubetui".into())
        );
        let Install::Command(mac) = how("/usr/local/bin/tubetui", "macos", "aarch64") else { panic!() };
        assert!(mac.contains("tubetui-aarch64-macos.tar.gz"));
        // No package for these machines: build it.
        assert_eq!(how("/usr/local/bin/tubetui", "macos", "x86_64"), Install::Command("cargo install tubetui".into()));
        assert_eq!(how("/usr/bin/tubetui", "linux", "aarch64"), Install::Command("cargo install tubetui".into()));
        // A release without the .deb: the tarball.
        let only_tar = vec!["tubetui-x86_64-linux.tar.gz".to_string()];
        let update = update_for("0.5.1", "v0.6.0", &only_tar, "/usr/bin/tubetui", "linux", "x86_64").unwrap();
        assert!(matches!(update.how, Install::Command(c) if c.contains("tar xz")));
    }

    #[test]
    fn only_some_installs_update_themselves() {
        let automatic =
            |exe, os, arch| update_for("0.5.1", "v0.6.0", &assets(), exe, os, arch).unwrap().automatic;
        assert!(automatic("/home/u/.local/bin/tubetui", "linux", "x86_64"));
        assert!(automatic("/home/u/.cargo/bin/tubetui", "linux", "x86_64"));
        assert!(!automatic("/usr/bin/tubetui", "linux", "x86_64"), "the .deb needs root");
        assert!(!automatic(r"C:\x\tubetui.exe", "windows", "x86_64"));
        assert!(!automatic("/home/u/bin/tubetui", "linux", "aarch64"));
    }

    /// A stand-in program that prints a version, like `tubetui --version`.
    #[cfg(unix)]
    fn program(path: &Path, version: &str) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(path, format!("#!/bin/sh\necho tubetui {version}\n")).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn updates_keep_the_old_version_and_can_go_back() {
        let dir = crate::config::temp_dir("update");
        let (exe, new) = (dir.join("tubetui"), dir.join("new"));
        let runs = |path: &Path| std::fs::read_to_string(path).unwrap();
        program(&exe, "1.0.0");
        std::fs::write(&new, "not a program").unwrap();
        assert!(replace(&new, &exe, "2.0.0").is_err());
        assert!(runs(&exe).contains("1.0.0"), "a broken download changes nothing");
        program(&new, "1.5.0");
        assert!(replace(&new, &exe, "2.0.0").is_err(), "not the version asked for");
        program(&new, "2.0.0");
        replace(&new, &exe, "2.0.0").unwrap();
        assert!(runs(&exe).contains("2.0.0") && runs(&previous(&exe)).contains("1.0.0"));
        rollback(&previous(&exe)).unwrap();
        assert!(runs(&exe).contains("1.0.0"));
    }

    #[cfg(unix)]
    #[test]
    fn an_update_that_keeps_failing_is_undone() {
        let dir = crate::config::temp_dir("trial");
        let (exe, new) = (dir.join("tubetui"), dir.join("new"));
        program(&exe, "1.0.0");
        assert!(!failed_update_undone(&exe), "nothing was updated");
        program(&new, "2.0.0");
        replace(&new, &exe, "2.0.0").unwrap();
        assert!(!failed_update_undone(&exe));
        assert!(!failed_update_undone(&exe));
        assert!(failed_update_undone(&exe), "third start, never ran well");
        assert!(std::fs::read_to_string(&exe).unwrap().contains("1.0.0"));
        program(&new, "2.0.0");
        replace(&new, &exe, "2.0.0").unwrap();
        started_well(&exe);
        assert!((0..5).all(|_| !failed_update_undone(&exe)), "it ran well: it stays");
    }

    #[test]
    fn reads_github_and_the_cache() {
        let json = serde_json::json!({ "tag_name": "v0.6.0", "assets": [{ "name": "a.deb" }, { "name": "b.zip" }] });
        assert_eq!(parse_latest(&json), Some(("v0.6.0".into(), vec!["a.deb".into(), "b.zip".into()])));
        assert_eq!(parse_latest(&serde_json::json!({ "message": "Not Found" })), None);
        assert_eq!(
            parse_cache("1700000000 v0.6.0 a.deb b.zip"),
            Some((1_700_000_000, "v0.6.0".into(), vec!["a.deb".into(), "b.zip".into()]))
        );
        assert_eq!(parse_cache(""), None);
    }
}
