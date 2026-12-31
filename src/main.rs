//! tubetui binary: terminal setup and the effect runtime around the pure core.
//!
//! Slow work (yt-dlp, the YouTube API, reading browser cookies) runs on
//! short-lived threads that report back as `Action`s; each video is its own
//! mpv process.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Context;
use clap::Parser;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste, EnableFocusChange,
    EnableMouseCapture, Event, MouseButton, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::layout::Rect;

mod runtime;

use tubetui::anim::Animations;
use tubetui::app::{Action, Divider, DownloadQuality, Effect, Playback, PlayerCommand, SettingValue, State};
use tubetui::config::{self, Config, PROXY_VARS, PlayerConfig, PlayerMode};
use tubetui::fast::Direct;
use tubetui::domain::{Live, TabId, Video};
use tubetui::i18n::Lang;
use tubetui::media::{self, MediaKind};
use tubetui::player::{self, Geometry, Launch, Mode, Player};
use tubetui::relocate;
use tubetui::store::{self, Paths};
use tubetui::thumbs::{Graphics, Thumbnails};
use tubetui::youtube::{self, Items};
use tubetui::{mouse, session, ui};

const SUBS_MAX_AGE: Duration = Duration::from_secs(24 * 3600);
/// While the window is being resized the video stays hidden; it is placed
/// once the size has been stable this long (each placement restarts mpv's output).
const RESIZE_SETTLE: Duration = Duration::from_millis(250);
/// mpv may flush one more frame after being hidden; clear again after this.
const LATE_FRAME: Duration = Duration::from_millis(300);
/// Thumbnails downloaded ahead of the selection.
const THUMBS_AHEAD: usize = 10;
/// Time between animation frames.
const FRAME: Duration = Duration::from_millis(33);
/// The visualizer redraws this often while a song plays.
const VIS_FRAME: Duration = Duration::from_millis(50);
/// How often the aMule list on screen reads the queue again.
const AMULE_POLL: Duration = Duration::from_secs(3);
/// How often an overlay follows the terminal window when it moves.
const OVERLAY_FOLLOW: Duration = Duration::from_millis(500);
/// How long the opening logo stays (a key skips it).
const SPLASH: Duration = Duration::from_millis(1600);
/// Two clicks on the same cell within this time are a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// How often my channels are checked for new videos (`ui.notify_new`), and
/// the first time, once the login was read.
const SUBS_POLL: Duration = Duration::from_secs(15 * 60);
const SUBS_FIRST_POLL: Duration = Duration::from_secs(60);
/// A running download reports its progress at most this often (each report redraws).
const DOWNLOAD_REPORT: Duration = Duration::from_millis(500);
/// How long the selection rests on a video before yt-dlp is asked its weight.
const SIZE_DELAY: Duration = Duration::from_millis(800);

/// Started from a launcher (`kitty -e tubetui`), the window closes as soon as
/// the app exits: keep a startup error on screen until Enter.
fn wait_on_error(error: &dyn std::fmt::Display) {
    use std::io::IsTerminal;
    if !std::io::stdin().is_terminal() {
        return;
    }
    eprintln!("tubetui: {error}\n");
    eprintln!("Corregí el archivo o actualizá tubetui (una versión vieja no conoce las opciones nuevas).");
    eprintln!("Fix the file or update tubetui (an old version doesn't know newer options).\n");
    eprint!("Enter: salir / quit ");
    let _ = std::io::stdin().read_line(&mut String::new());
}

/// YouTube in your terminal.
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// Config file [default: platform config dir, e.g. ~/.config/tubetui/config.toml]
    #[arg(long)]
    config: Option<PathBuf>,
    /// Go back to the version the last update replaced, and exit
    #[arg(long)]
    rollback: bool,
    /// Print the videos your channels uploaded since the last time, and exit
    /// (for a cron job or a status bar; the first run only learns what is there)
    #[arg(long = "new")]
    whats_new: bool,
}

/// `tubetui --new`: what my channels uploaded since the last check, one video
/// per two lines. The ids already told are kept in the cache folder.
fn whats_new(config: &Config, paths: &Paths) -> anyhow::Result<()> {
    let session = &config.session;
    let lang = config.ui.lang.unwrap_or_default();
    let cookies = if !session.cookies_file.is_empty() {
        PathBuf::from(&session.cookies_file)
    } else if !session.browser.is_empty() {
        let spec = session::with_keyring(&session.browser, &session::resolve_keyring(&session.keyring));
        let path = session::cookies_path(&paths.cache, &spec);
        session::refresh_cookies(&spec, &path, false, lang, &session::WriteEpoch::default()).map_err(anyhow::Error::msg)?;
        path
    } else {
        anyhow::bail!("{}", lang.pick("Sin sesión: elegí un navegador en Configuración", "Not logged in: pick a browser in Settings"));
    };
    let Items::Videos(videos) = youtube::fetch(&youtube::Source::Subscriptions, 60, Some(&cookies))? else {
        return Ok(());
    };
    let seen_path = paths.cache.join("new-seen.txt");
    let seen: Option<HashSet<String>> =
        std::fs::read_to_string(&seen_path).ok().map(|text| text.lines().map(str::to_owned).collect());
    let watched = store::load_watched(&paths.watched);
    let videos: Vec<Video> = videos
        .into_iter()
        .filter(|v| v.live != Live::Upcoming && !(config.ui.hide_shorts && v.short))
        .collect();
    let mut all = seen.clone().unwrap_or_default();
    all.extend(videos.iter().map(|v| v.id.clone()));
    let mut ids: Vec<&String> = all.iter().collect();
    ids.sort();
    std::fs::create_dir_all(&paths.cache)?;
    std::fs::write(&seen_path, ids.iter().map(|id| format!("{id}\n")).collect::<String>())?;
    let Some(seen) = seen else {
        println!("{}", lang.pick("Primera vez: aprendí qué hay; la próxima te aviso lo nuevo.", "First run: learned what is there; next time it tells you what is new."));
        return Ok(());
    };
    let new: Vec<&Video> = videos.iter().filter(|v| !seen.contains(&v.id) && !watched.contains(&v.id)).collect();
    for video in &new {
        println!("{} · {}\n  {}", video.channel, video.title, video.url());
    }
    if new.is_empty() {
        println!("{}", lang.pick("Nada nuevo.", "Nothing new."));
    }
    Ok(())
}

/// Puts `text` in the clipboard with whatever the system has; whether it worked.
fn copy_to_clipboard(text: &str) -> bool {
    use std::io::Write;
    use std::process::{Command, Stdio};
    for (program, args) in [("wl-copy", &[][..]), ("xclip", &["-selection", "clipboard"][..]), ("xsel", &["-ib"][..]), ("pbcopy", &[][..])] {
        let Ok(mut child) = Command::new(program).args(args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else {
            continue;
        };
        if child.stdin.take().is_some_and(|mut stdin| stdin.write_all(text.as_bytes()).is_ok()) && child.wait().is_ok_and(|s| s.success()) {
            return true;
        }
    }
    false
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    // Where this program is, asked before an update moves things around.
    let exe = std::env::current_exe().context("no se encontró el programa")?;
    if cli.rollback {
        tubetui::update::rollback(&exe).map_err(anyhow::Error::msg)?;
        println!("Listo: volvió la versión anterior. / Previous version restored.");
        return Ok(());
    }
    // An update that crashed twice at startup: back to the one that worked.
    if tubetui::update::failed_update_undone(&exe) {
        eprintln!("La versión nueva no arrancaba: volvió la anterior. / The new version kept failing: restored.");
        return Ok(std::process::Command::new(&exe).args(std::env::args_os().skip(1)).status().map(|_| ())?);
    }
    let config_path = cli.config.or_else(Config::default_path);
    let mut config = match &config_path {
        Some(path) => Config::load(path).inspect_err(|e| wait_on_error(e))?,
        None => Config::default(),
    };
    let proxy = config.network.proxy().map_err(anyhow::Error::msg).inspect_err(|e| wait_on_error(e))?;
    if let Some(proxy) = proxy {
        for var in PROXY_VARS {
            // SAFETY: no other thread exists yet.
            unsafe { std::env::set_var(var, proxy) };
        }
    }
    // Until a language is chosen, follow the system's.
    config.ui.lang.get_or_insert_with(system_lang);
    config.follow_language(config_path.as_deref());
    let paths = Paths::system().context("no se encontró la carpeta personal")?;
    if cli.whats_new {
        return whats_new(&config, &paths);
    }
    let later = load_later(&paths)?;
    let crash_log = paths.cache.join("crash.log");
    log_panics(crash_log.clone());

    let mut runtime = Runtime::new(config, config_path, paths, later);
    tubetui::windowicon::set();
    tubetui::tray::start(runtime.tx.clone(), runtime.state.config.ui.lang.unwrap_or_default());
    let mut terminal = ratatui::init();
    set_terminal_reports(true);
    let running = exe.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(10));
        tubetui::update::started_well(&running);
    });
    let result = runtime.run(&mut terminal);
    if result.is_ok() {
        tubetui::update::started_well(&exe);
    }
    // Stop every mpv first so no frame arrives after the cleanup.
    let history_job = runtime.history_sync.job.take();
    let write_epoch = runtime.history_sync.epoch.clone();
    if result.is_err() {
        write_epoch.revoke();
    }
    drop(runtime);
    player::clear_images();
    set_mouse(false);
    set_terminal_reports(false);
    ratatui::restore();
    HistorySync::finish(history_job, &write_epoch, result.is_ok());
    if let Err(e) = &result {
        append(&crash_log, &format!("error: {e:#}"));
    }
    result
}

/// Launched from a window manager shortcut, the terminal closes with the
/// app and takes any error message with it; keep a copy on disk.
fn log_panics(path: PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        append(&path, &format!("panic: {info}\n{}", std::backtrace::Backtrace::force_capture()));
        // Otherwise the shell keeps getting mouse and focus codes.
        set_mouse(false);
        set_terminal_reports(false);
        previous(info);
    }));
}

fn append(path: &Path, message: &str) {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "[{}] {message}", now());
    }
}

/// "Ver después", migrating the old ytv list the first time.
fn load_later(paths: &Paths) -> anyhow::Result<Vec<Video>> {
    if !paths.later.exists()
        && let Some(ytv) = directories::BaseDirs::new().map(|d| d.data_local_dir().join("ytv/despues.tsv"))
        && let Ok(text) = std::fs::read_to_string(ytv)
    {
        let videos = store::parse_ytv_later(&text);
        store::save_later(&paths.later, &videos)?;
        return Ok(videos);
    }
    store::load_later(&paths.later)
        .with_context(|| format!("no se pudo leer {} (no lo sobrescribo)", paths.later.display()))
}

struct PlayingVideo {
    id: String,
    history_generation: Option<u64>,
}

impl PlayingVideo {
    fn new(playback: &Playback, history_generation: Option<u64>) -> Option<Self> {
        let video = playback.video.as_ref()?;
        let history_generation = history_generation.filter(|_| Self::eligible(playback));
        Some(Self { id: video.id.clone(), history_generation })
    }

    fn eligible(playback: &Playback) -> bool {
        playback.video.as_ref().is_some_and(|video| {
            video.live == Live::No && youtube::is_video_id(&video.id) && playback.queue == [video.url()]
        })
    }

    fn completion(&self, reached_eof: bool) -> Option<Action> {
        let generation = self.history_generation.filter(|_| reached_eof)?;
        Some(Action::PlaybackCompleted { video: self.id.clone(), generation })
    }
}

struct HistoryJob {
    permit: session::WritePermit,
    feedback: u64,
    handle: std::thread::JoinHandle<()>,
}

#[derive(Default)]
struct HistorySync {
    epoch: session::WriteEpoch,
    snapshot: Option<(session::WritePermit, Arc<session::JarCopy>)>,
    job: Option<HistoryJob>,
}

impl HistorySync {
    fn permit(&self, enabled: bool) -> Option<u64> {
        let (permit, _) = self.snapshot.as_ref().filter(|(permit, _)| enabled && permit.is_current())?;
        Some(permit.generation())
    }

    fn prepare(&mut self, source: &Path, cache: &Path, generation: u64) -> Option<u64> {
        let permit = self.epoch.permit();
        if permit.generation() != generation {
            return None;
        }
        if self.permit(true) == Some(generation) {
            return Some(generation);
        }
        self.snapshot = None;
        let snapshot = session::JarCopy::in_cache(source, cache).ok()?;
        if !permit.is_current() {
            return None;
        }
        self.snapshot = Some((permit, Arc::new(snapshot)));
        Some(generation)
    }

    fn invalidate(&mut self) {
        self.epoch.revoke();
        self.snapshot = None;
    }

    fn start(
        &mut self,
        video: String,
        generation: u64,
        feedback: u64,
        tx: mpsc::Sender<Action>,
        mark: impl FnOnce(&Path, &str, &session::WritePermit) -> std::io::Result<()> + Send + 'static,
    ) -> std::io::Result<()> {
        let Some((permit, snapshot)) = self.snapshot.as_ref().filter(|(permit, _)| permit.generation() == generation)
        else {
            return Ok(());
        };
        // One slot bounds resource use and coalesces duplicate requests.
        if self.job.is_some() {
            return Ok(());
        }
        let (worker_permit, snapshot) = (permit.clone(), Arc::clone(snapshot));
        let handle = permit.while_current(|| {
            std::thread::Builder::new().spawn(move || {
                let result = mark(snapshot.path(), &video, &worker_permit);
                drop(snapshot);
                let failed = result.is_err_and(|error| error.kind() != std::io::ErrorKind::Interrupted);
                let _ = tx.send(Action::HistorySyncDone { failed });
            })
        });
        match handle {
            Ok(handle) => self.job = Some(HistoryJob { permit: permit.clone(), feedback, handle }),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
        Ok(())
    }

    fn done(&mut self, feedback: u64) -> bool {
        let Some(job) = self.job.take() else { return false };
        let _ = job.handle.join();
        job.permit.is_current() && job.feedback == feedback
    }

    fn finish(job: Option<HistoryJob>, epoch: &session::WriteEpoch, graceful: bool) {
        let Some(job) = job else { return };
        if graceful {
            let deadline = Instant::now() + Duration::from_secs(2);
            while Instant::now() < deadline && !job.handle.is_finished() {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        epoch.revoke();
        let _ = job.handle.join();
    }
}

struct Runtime {
    config_path: Option<PathBuf>,
    paths: Paths,
    state: State,
    players: HashMap<TabId, Player>,
    tx: mpsc::Sender<Action>,
    rx: mpsc::Receiver<Action>,
    /// Cookie file of the current login, once it is known to work.
    cookies: Option<PathBuf>,
    /// The login is still being read: history pages asked meanwhile wait for it.
    session_pending: bool,
    /// The open tabs as last written to disk.
    kept_tabs: Vec<tubetui::app::Playback>,
    session_generation: u64,
    history_sync: HistorySync,
    feedback: u64,
    waiting_history: Vec<Effect>,
    /// The video tab seen most recently; the one allowed to play in the background.
    last_watched: Option<TabId>,
    /// Last terminal resize, while it is still settling.
    resized_at: Option<Instant>,
    /// When to clear leftover video frames again.
    clear_at: Option<Instant>,
    /// The terminal window was put in fullscreen by us.
    window_fullscreen: bool,
    /// When the list being loaded was requested, for the loading indicator.
    loading_since: Option<Instant>,
    /// The YouTube video of each player, to remember where it stopped.
    videos: HashMap<TabId, PlayingVideo>,
    /// When to check my channels for new videos next.
    next_poll: Instant,
    /// The video waiting to be weighed, since when; one yt-dlp at a time.
    size_wait: Option<(String, Instant)>,
    sizing: bool,
    /// The video waiting for its details, since when; one fetch at a time.
    prefetch_wait: Option<(String, Instant)>,
    prefetch_inflight: Option<String>,
    /// The yt-dlp process of each running download, to cancel it.
    downloads: HashMap<u64, Arc<Mutex<Option<std::process::Child>>>>,
    /// Players of closed tabs, quitting in the background.
    closing: Vec<std::thread::JoinHandle<()>>,
    animations: Animations,
    thumbs: Thumbnails,
    /// The decoded audio of the song the visualizer follows, and which song it is.
    pcm: Option<(String, Arc<tubetui::spectrum::Pcm>)>,
    /// The song last sent to be decoded (so a failure is not tried again).
    pcm_asked: String,
    pcm_tx: mpsc::Sender<(String, Option<tubetui::spectrum::Pcm>)>,
    pcm_rx: mpsc::Receiver<(String, Option<tubetui::spectrum::Pcm>)>,
    /// The last position mpv reported and when: the player's clock runs between reports.
    music_clock: Option<(f64, Instant)>,
    music_path: String,
    /// The visualizer is moving: redraw often.
    music_animating: bool,
    /// When the aMule list on screen reads its queue next.
    amule_next: Instant,
    /// The terminal sends us mouse events (follows `ui.mouse`).
    mouse_on: bool,
    /// The last left click, to tell double clicks.
    last_click: Option<(Instant, u16, u16)>,
    /// This program's file, which updates replace.
    exe: PathBuf,
    /// How this terminal draws images, if it can.
    graphics: Option<Graphics>,
    /// Programs overlay mode needs that are not installed.
    x11_missing: Vec<&'static str>,
    /// Overlay: where the terminal's cell grid starts on the screen, and when it was checked.
    grid: Option<(i32, i32)>,
    grid_checked: Option<Instant>,
    /// The terminal lost the focus to another program: overlays hide.
    away: bool,
}

impl Drop for Runtime {
    /// Every mpv must be gone before the final cleanup, or a late frame stays.
    /// Running downloads stop with the app (quitting asked first).
    fn drop(&mut self) {
        HistorySync::finish(self.history_sync.job.take(), &self.history_sync.epoch, false);
        for slot in self.downloads.values() {
            if let Ok(mut slot) = slot.lock()
                && let Some(child) = slot.as_mut()
            {
                let _ = child.kill();
            }
        }
        for handle in self.closing.drain(..) {
            let _ = handle.join();
        }
    }
}

/// The language of the system's locale.
fn system_lang() -> Lang {
    let locale =
        ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()));
    Lang::from_locale(&locale.unwrap_or_default())
}

impl Runtime {
    fn new(config: Config, config_path: Option<PathBuf>, paths: Paths, later: Vec<Video>) -> Self {
        let mut state = State::new(config, later);
        state.update(Action::SubsLoaded(store::load_subs(&paths.subs)));
        state.update(Action::LocalChannelsLoaded(store::load_channels(&paths.channels)));
        state.update(Action::HistoryLoaded(store::load_watched(&paths.watched)));
        state.history = store::load_history(&paths.history);
        state.groups = store::load_groups(&paths.groups);
        state.clock = now();
        state.refresh_favorites();
        state.splash = state.config.ui.splash;
        state.set_downloads(store::load_downloads(&paths.downloads));
        state.restore_tabs(store::load_tabs(&paths.tabs));
        let kept_tabs = state.tabs_to_keep();
        let (tx, rx) = mpsc::channel();
        let (pcm_tx, pcm_rx) = mpsc::channel();
        let runtime = Self {
            config_path,
            paths,
            state,
            players: HashMap::new(),
            tx,
            rx,
            cookies: None,
            session_pending: true,
            kept_tabs,
            session_generation: 0,
            history_sync: HistorySync::default(),
            feedback: 0,
            waiting_history: Vec::new(),
            last_watched: None,
            resized_at: None,
            clear_at: None,
            window_fullscreen: false,
            loading_since: None,
            videos: HashMap::new(),
            downloads: HashMap::new(),
            next_poll: Instant::now() + SUBS_FIRST_POLL,
            size_wait: None,
            sizing: false,
            prefetch_wait: None,
            prefetch_inflight: None,
            closing: Vec::new(),
            animations: Animations::default(),
            thumbs: Thumbnails::default(),
            pcm: None,
            pcm_asked: String::new(),
            pcm_tx,
            pcm_rx,
            music_clock: None,
            music_path: String::new(),
            music_animating: false,
            amule_next: Instant::now(),
            mouse_on: false,
            last_click: None,
            // As it was at startup: after an update Linux would call it deleted.
            exe: std::env::current_exe().unwrap_or_default(),
            graphics: {
                let env = |key: &str| std::env::var(key).ok();
                if tubetui::thumbs::worth_asking(env) && tubetui::thumbs::ask_kitty() {
                    Some(Graphics::Kitty)
                } else {
                    Graphics::detect(env)
                }
            },
            x11_missing: player::OVERLAY_TOOLS.into_iter().filter(|tool| !on_path(tool)).collect(),
            grid: None,
            grid_checked: None,
            away: false,
        };
        runtime.start_session(false);
        runtime.send(Action::AskBrowser);
        runtime.background(|| {
            let (manager, checks) = tubetui::doctor::run();
            Action::SystemChecked(manager, checks)
        });
        if runtime.state.config.ui.check_updates {
            // Quietly: no network or no news means nothing to say.
            let (tx, cache) = (runtime.tx.clone(), runtime.paths.cache.join("latest-release.txt"));
            std::thread::spawn(move || {
                if let Ok(Some(update)) = tubetui::update::check(&cache) {
                    let _ = tx.send(Action::UpdateFound(update));
                }
            });
        }
        runtime
    }

    fn tr(&self, es: &'static str, en: &'static str) -> &'static str {
        self.state.lang().pick(es, en)
    }

    fn mode(&self) -> Mode {
        match player::resolve_mode(self.state.config.player.mode, |key| std::env::var(key).ok()) {
            Mode::Overlay if !self.x11_missing.is_empty() => Mode::Window,
            mode => mode,
        }
    }

    fn run(&mut self, terminal: &mut DefaultTerminal) -> anyhow::Result<()> {
        let mut dirty = true;
        let mut was_opening = false;
        let splash_end = Instant::now() + SPLASH;
        while !self.state.quit {
            if self.state.splash && Instant::now() >= splash_end {
                self.state.update(Action::EndSplash);
                dirty = true;
            }
            // Animate the loading indicator.
            match (&self.state.loading, self.loading_since) {
                (Some(_), None) => self.loading_since = Some(Instant::now()),
                (None, Some(_)) => self.loading_since = None,
                _ => {}
            }
            // The video of the active tab still loading: animate its bar, then
            // redraw once more when it starts.
            let opening = self.state.active_tab().and_then(|t| self.players.get(&t.id)).and_then(Player::opening);
            // Each loop waits up to 100 ms for input: one spinner frame.
            if self.loading_since.is_some() || opening.is_some() || was_opening {
                dirty = true;
            }
            was_opening = opening.is_some();
            if self.resized_at.is_some_and(|t| t.elapsed() >= RESIZE_SETTLE) {
                self.resized_at = None;
                self.thumbs.forget();
                dirty = true;
            }
            if self.clear_at.is_some_and(|t| Instant::now() >= t) {
                self.clear_at = None;
                if ui::video_area(&self.state, terminal.size()?.into()).is_none() || self.resized_at.is_some() {
                    self.clear_images();
                    dirty = true;
                }
            }
            if self.thumbs.receive() {
                dirty = true;
            }
            // Every player, so the flags of hidden tabs do not pile up.
            if self.players.values().filter(|p| p.info_changed()).count() > 0 {
                dirty = true;
            }
            self.update_music();
            if Instant::now() >= self.amule_next
                && let Some(effect) = self.state.amule_poll_effect()
            {
                self.amule_next = Instant::now() + AMULE_POLL;
                let config = self.state.config.amule.clone();
                if effect == Effect::ReadAmuleServers {
                    self.background(move || Action::AmuleServersRead(tubetui::amule::servers(&config)));
                } else {
                    self.background(move || Action::AmulePolled(tubetui::amule::poll(&config)));
                }
            }
            if self.music_animating {
                dirty = true;
            }
            // Redraw only on change: every redraw competes with mpv for the terminal.
            if dirty || self.animations.running() {
                
                let loading = self.loading_since.map(|t| t.elapsed());
                let embedded = self.mode().in_pane();
                // Thumbnails need a terminal with images, whatever the video mode.
                let graphics = self.graphics;
                let thumbnails = graphics.is_some() && self.state.config.ui.thumbnails;
                let playing = self.state.active_tab().and_then(|t| self.players.get(&t.id)).map(Player::info);
                let picture = ui::thumbnail_area(&self.state, terminal.size()?.into())
                    .map_or_else(Default::default, |(id, _)| self.thumbs.picture(&id));
                let view = ui::View { embedded, now: now(), loading, opening, thumbnails, picture, playing };
                let t = Instant::now();
                self.animations.observe(&self.state, terminal.size()?.into());
                let painted = (thumbnails && graphics == Some(Graphics::Blocks))
                    .then(|| ui::thumbnail_area(&self.state, terminal.size().unwrap_or_default().into()));
                terminal.draw(|f| {
                    ui::draw(f, &self.state, &view);
                    if let Some(target) = painted {
                        let true_color = std::env::var("COLORTERM")
                            .is_ok_and(|c| c.contains("truecolor") || c.contains("24bit"));
                        self.thumbs.paint(f.buffer_mut(), target, true_color);
                    }
                    self.animations.render(f);
                    ui::terminal_safe(f.buffer_mut());
                })?;
                dbg(|| format!("draw {:?}", t.elapsed()));
                let t = Instant::now();
                self.place_videos(terminal.size()?.into());
                dbg(|| format!("place {:?}", t.elapsed()));
                let erased = if thumbnails {
                    let tab = self.state.active_tab();
                    let current = tab.and_then(|t| t.playback.video.as_ref()).map(|v| v.id.as_str());
                    let selected = self.state.picture_selected().map(|(picture, _)| picture);
                    self.thumbs.want(
                        current
                            .into_iter()
                            .chain(selected.as_deref())
                            .chain(self.state.videos_from_selection(THUMBS_AHEAD).iter().map(|v| v.id.as_str())),
                    );
                    if let Some(graphics) = graphics {
                        self.thumbs.set_graphics(graphics, player::cell_size());
                    }
                    self.thumbs.show(ui::thumbnail_area(&self.state, terminal.size()?.into()))
                } else {
                    self.thumbs.show(None)
                };
                dirty = false;
                if erased {
                    // iTerm2 and Sixel images stay until something paints over them.
                    terminal.clear()?;
                    dirty = true;
                }
            }
            self.state.video_window = self.mode() == Mode::Window;
            if self.mode() == Mode::Overlay
                && self.state.active_tab().is_some()
                && self.grid_checked.is_none_or(|t| t.elapsed() >= OVERLAY_FOLLOW)
            {
                self.grid_checked = Some(Instant::now());
                let grid = player::grid_origin(player::cell_size());
                if grid != self.grid {
                    self.grid = grid;
                    dirty = true;
                }
            }
            if self.mouse_on != self.state.config.ui.mouse {
                self.mouse_on = self.state.config.ui.mouse;
                set_mouse(self.mouse_on);
            }
            let mut pending = Vec::new();
            // Animations want about 30 frames a second; otherwise wait longer.
            let wait = if self.animations.running() {
                FRAME
            } else if self.music_animating {
                VIS_FRAME
            } else {
                Duration::from_millis(100)
            };
            if event::poll(wait).context("reading terminal events")? {
                let event = event::read()?;
                if matches!(event, Event::Key(_) | Event::Mouse(_) | Event::Paste(_)) {
                    self.feedback += 1;
                }
                match event {
                    Event::Key(key) => {
                        dbg(|| format!("key {:?} {:?}", key.code, key.kind));
                        pending.extend(self.state.press(key))
                    }
                    Event::Paste(text) => pending.push(Action::Paste(text)),
                    // Another program in front: an overlay would float over it.
                    Event::FocusLost if self.mode() == Mode::Overlay && !player::overlay_has_focus() => {
                        self.away = true;
                        dirty = true;
                    }
                    Event::FocusGained if self.away => {
                        self.away = false;
                        dirty = true;
                    }
                    // Dragging a border: the width follows the pointer, and is saved when it lets go.
                    Event::Mouse(m) if self.state.drag.is_some() => {
                        let screen = terminal.size()?.into();
                        pending.extend(self.state.drag.and_then(|d| Self::dragged(&self.state, screen, d, m)));
                        dirty = true;
                    }
                    Event::Mouse(m) => {
                        let double = m.kind == MouseEventKind::Down(MouseButton::Left) && {
                            let again = self
                                .last_click
                                .is_some_and(|(at, x, y)| at.elapsed() < DOUBLE_CLICK && (x, y) == (m.column, m.row));
                            // A third click starts over.
                            self.last_click = (!again).then(|| (Instant::now(), m.column, m.row));
                            again
                        };
                        let playing = self.state.active_tab().and_then(|t| self.players.get(&t.id)).map(Player::info);
                        let spot = ui::spot(&self.state, playing.as_ref(), terminal.size()?.into(), m.column, m.row);
                        pending.extend(mouse::actions(&self.state, spot, m.kind, double, (m.column, m.row)));
                    }
                    // No `terminal.clear()`: it asks the terminal for the cursor
                    // position and, with kitty busy drawing video, can wait 2 s
                    // and fail. `draw` already resizes and repaints by itself.
                    Event::Resize(..) => {
                        self.resized_at = Some(Instant::now());
                        dirty = true;
                    }
                    _ => {}
                }
            }
            pending.extend(self.rx.try_iter());
            self.state.clock = now();
            let tabs = self.state.tabs_to_keep();
            if tabs != self.kept_tabs {
                // Losing them only means they don't come back.
                let _ = store::save_tabs(&self.paths.tabs, &tabs);
                self.kept_tabs = tabs;
            }
            youtube::speak(self.state.titles_lang());
            pending.extend(self.segments_to_skip());
            pending.extend(self.voices_to_translate());
            self.poll_subs();
            self.ask_size();
            self.ask_prefetch();
            self.players.values_mut().for_each(Player::prefer_written_subtitles);
            self.retry_with_yt_dlp(terminal.size()?.into());
            let screen = terminal.size()?.into();
            let history_generation = self.history_sync.permit(self.state.config.player.sync_youtube_history);
            if history_generation.is_none() {
                self.history_sync.snapshot = None;
            }
            // Players that went away: their tab may stay (details and up next).
            let exited: Vec<TabId> = self
                .players
                .iter_mut()
                .filter_map(|(id, p)| {
                    let wait = history_generation.is_some()
                        && self.videos.get(id).is_some_and(|v| v.history_generation == history_generation);
                    p.ready_to_retire(wait).then_some(*id)
                })
                .collect();
            for id in exited {
                let reached_eof = history_generation.is_some()
                    && self.videos.get(&id).is_some_and(|video| video.history_generation == history_generation)
                    && self.players.get_mut(&id).is_some_and(Player::completed);
                if !reached_eof && self.retry_with_cookies(id, screen) {
                    continue;
                }
                let could_not = self.tr("No se pudo reproducir", "Could not play");
                let hint = self.tr(
                    " · yt-dlp necesita un runtime de JavaScript (deno) y estar al día: mirá Ajustes → Revisar el sistema",
                    " · yt-dlp needs a JavaScript runtime (deno) and to be up to date: see Settings → Check the system",
                );
                let player = self.players.get_mut(&id).expect("polled player");
                let info = player.info();
                let error = player.failure().map(|why| {
                    let hint = if tubetui::doctor::needs_js_runtime(&why) { hint } else { "" };
                    format!("{could_not}: {why}{hint}")
                });
                let finished = Self::is_finished(info.position, info.duration);
                let video = self.videos.get(&id);
                let completion = video.and_then(|video| video.completion(reached_eof));
                self.stop(id);
                pending.push(Action::PlayerClosed(id, error, finished));
                pending.extend(completion);
            }
            for action in pending {
                dirty = true;
                if let Action::SessionReady { generation, cookies, subs } = &action {
                    if *generation != self.session_generation {
                        continue;
                    }
                    self.cookies = cookies.clone().filter(|_| subs.is_ok());
                    self.history_sync.epoch.set_source(self.cookies.clone());
                    self.session_pending = false;
                    for effect in std::mem::take(&mut self.waiting_history) {
                        self.perform(effect, terminal)?;
                    }
                }
                if let Action::SubscriptionsRefreshed { generation, .. } = &action
                    && *generation != self.session_generation
                {
                    continue;
                }
                if matches!(action, Action::HistorySyncDone { .. }) && !self.history_sync.done(self.feedback) {
                    continue;
                }
                if let Action::Downloaded { id, .. } = &action {
                    self.downloads.remove(id);
                }
                if let Action::Sized(..) = &action {
                    self.sizing = false;
                }
                if let Action::Prefetched { video, .. } = &action {
                    // A newer prefetch started while this one was fetching.
                    if self.prefetch_inflight.as_deref() != Some(video) {
                        continue;
                    }
                    self.prefetch_inflight = None;
                }
                let sync_enabled = self.state.config.player.sync_youtube_history;
                let previous_status = self.history_sync.job.as_ref().map(|_| self.state.status.clone());
                let effects = self.state.update(action);
                if previous_status.is_some_and(|status| status != self.state.status) {
                    self.feedback += 1;
                }
                if sync_enabled && !self.state.config.player.sync_youtube_history {
                    self.history_sync.invalidate();
                }
                for effect in effects {
                    let t = Instant::now();
                    let name = if debug_path()
                        .is_some() { format!("{effect:?}").chars().take(40).collect::<String>() } else { Default::default() };
                    self.perform(effect, terminal)?;
                    let elapsed = t.elapsed();
                    dbg(move || format!("effect {name} {elapsed:?}"));
                }
            }
            // Players whose tab is gone (the video ended or mpv failed).
            let gone: Vec<TabId> =
                self.players.keys().filter(|id| !self.state.tabs.iter().any(|t| t.id == **id)).copied().collect();
            for id in gone {
                self.stop(id);
            }
            self.closing.retain(|handle| !handle.is_finished());
            // Leaving fullscreen any way (Esc, another tab, closing) restores the window.
            if self.window_fullscreen && !self.state.fullscreen {
                player::set_window_fullscreen(false);
            }
            self.window_fullscreen = self.state.fullscreen && self.mode().in_pane();
        }
        if self.window_fullscreen {
            player::set_window_fullscreen(false);
        }
        // Where every open video was left, before the players go.
        let stops: Vec<Action> = self.players.keys().filter_map(|id| self.stopped(*id)).collect();
        for action in stops {
            for effect in self.state.update(action) {
                self.perform(effect, terminal)?;
            }
        }
        Ok(())
    }

    /// What the mouse does to a border it is dragging.
    fn dragged(state: &State, screen: Rect, divider: Divider, m: ratatui::crossterm::event::MouseEvent) -> Option<Action> {
        match m.kind {
            MouseEventKind::Drag(MouseButton::Left) => {
                ui::drag_width(state, screen, divider, m.column).map(|width| Action::SetWidth(divider, width))
            }
            // A release we never saw (outside the window) must not leave it stuck.
            _ => Some(Action::EndDrag),
        }
    }

}

/// Validates a `cookies.txt` and keeps a private copy at `dest`.
fn import_cookies(source: &Path, dest: &Path, lang: Lang) -> Result<String, String> {
    let read_error = lang.pick("no se pudo leer", "couldn't read");
    let text = std::fs::read_to_string(source).map_err(|e| format!("{read_error} {}: {e}", source.display()))?;
    if !session::has_login(&text) {
        let no_login =
            lang.pick("no tiene una sesión de YouTube (falta SAPISID)", "has no YouTube login (SAPISID is missing)");
        return Err(format!("{} {no_login}", source.display()));
    }
    session::save_import(dest, &text).map_err(|e| e.to_string())?;
    Ok(dest.display().to_string())
}

/// Where the timing trace goes, when `TUBETUI_DEBUG` points at a file.
/// Read once and cached, so the hot paths stay free when tracing is off.
fn debug_path() -> Option<&'static PathBuf> {
    use std::sync::OnceLock;
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    PATH.get_or_init(|| std::env::var_os("TUBETUI_DEBUG").map(PathBuf::from)).as_ref()
}

/// Timing trace for diagnosing lag: set `TUBETUI_DEBUG=/path/to/file`.
/// The message is built only when tracing is on, so the hot paths that call
/// this on every draw, key and effect stay free when it is off.
fn dbg(message: impl FnOnce() -> String) {
    use std::io::Write;
    use std::sync::OnceLock;
    static START: OnceLock<Instant> = OnceLock::new();
    let Some(path) = debug_path() else { return };
    let start = *START.get_or_init(Instant::now);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{:>8.1} {}", start.elapsed().as_secs_f64() * 1000.0, message());
    }
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn expand_home(path: &str) -> PathBuf {
    match (path.strip_prefix("~/"), directories::BaseDirs::new()) {
        (Some(rest), Some(dirs)) => dirs.home_dir().join(rest),
        _ => PathBuf::from(path),
    }
}

/// Whether the terminal sends mouse events. While it does, selecting text
/// needs Shift.
fn set_mouse(on: bool) {
    let mut out = std::io::stdout();
    let _ = if on { execute!(out, EnableMouseCapture) } else { execute!(out, DisableMouseCapture) };
}

/// Enables focus and paste events while the app owns the terminal.
fn set_terminal_reports(on: bool) {
    let mut out = std::io::stdout();
    let _ = if on {
        execute!(out, EnableFocusChange, EnableBracketedPaste)
    } else {
        execute!(out, DisableFocusChange, DisableBracketedPaste)
    };
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIDEO: &str = "abcdefghijk";

    fn youtube_playback() -> Playback {
        let video = serde_json::from_value(serde_json::json!({
            "id": VIDEO, "title": "Example", "channel": "Channel", "duration": 5,
        }))
        .unwrap();
        Playback::youtube(video)
    }

    fn set_snapshot(history: &mut HistorySync, name: &str) {
        let source = std::env::temp_dir().join(format!("tubetui-test-{}-{name}.txt", std::process::id()));
        std::fs::write(&source, name).unwrap();
        let copy = session::JarCopy::new(&source).unwrap();
        std::fs::remove_file(source).unwrap();
        history.snapshot = Some((history.epoch.permit(), Arc::new(copy)));
    }

    fn with_snapshot(name: &str) -> HistorySync {
        let mut history = HistorySync::default();
        set_snapshot(&mut history, name);
        history
    }

    #[test]
    fn history_completion_requires_a_signed_in_single_youtube_video_and_eof() {
        let mut history = HistorySync::default();
        let playback = youtube_playback();
        let permit = |history: &HistorySync, enabled| PlayingVideo::new(&playback, history.permit(enabled)).unwrap();
        assert!(permit(&history, true).completion(true).is_none(), "signed out");
        set_snapshot(&mut history, "eligible");
        assert!(permit(&history, false).completion(true).is_none(), "disabled");
        let playing = permit(&history, true);
        assert!(playing.completion(false).is_none(), "failure or manual close");
        assert_eq!(playing.completion(true), Some(Action::PlaybackCompleted { video: VIDEO.into(), generation: 0 }));

        let mut live = playback.clone();
        live.video.as_mut().unwrap().live = Live::Now;
        assert!(PlayingVideo::new(&live, Some(0)).unwrap().completion(true).is_none());

        let mut local = playback;
        local.video = None;
        local.queue = vec!["/videos/local.mp4".into()];
        assert!(PlayingVideo::new(&local, Some(0)).is_none());
    }

    #[test]
    fn history_cannot_snapshot_a_replaced_login_for_an_old_playback() {
        let mut history = with_snapshot("stale-snapshot");
        let old_generation = history.permit(true).unwrap();
        history.invalidate();
        let dead_path = Path::new("unused");
        assert_eq!(history.prepare(dead_path, dead_path, old_generation), None);
        assert!(history.snapshot.is_none());
    }

    #[test]
    fn history_failure_cannot_overwrite_newer_feedback() {
        let mut history = with_snapshot("stale-feedback");
        let (tx, rx) = mpsc::channel();
        history.start(VIDEO.into(), 0, 10, tx, |_, _, _| Err(std::io::Error::other("failed"))).unwrap();
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(!history.done(11));
        assert!(history.job.is_none());
    }

    #[test]
    fn history_rejects_additional_work_while_its_worker_is_busy() {
        let mut history = with_snapshot("bounded");
        let (tx, rx) = mpsc::channel();
        let (release, held) = mpsc::channel();
        history
            .start(VIDEO.into(), 0, 0, tx.clone(), move |_, _, _| {
                held.recv().unwrap();
                Ok(())
            })
            .unwrap();
        history.start("zyxwvutsrqp".into(), 0, 0, tx, |_, _, _| Ok(())).unwrap();
        let admitted = usize::from(history.job.is_some());
        release.send(()).unwrap();
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        HistorySync::finish(history.job.take(), &history.epoch, false);
        assert_eq!(admitted, 1);
    }

    #[test]
    fn history_session_changes_cancel_old_work_without_reusing_the_new_login() {
        let mut history = with_snapshot("old");
        let (tx, rx) = mpsc::channel();
        let (began_tx, began_rx) = mpsc::channel();
        let (check_tx, check_rx) = mpsc::channel();
        let old_path = history.snapshot.as_ref().unwrap().1.path().to_owned();
        history
            .start(VIDEO.into(), 0, 0, tx.clone(), move |jar, _, cancel| {
                began_tx.send(()).unwrap();
                check_rx.recv_timeout(Duration::from_secs(2)).unwrap();
                assert!(!cancel.is_current());
                assert_eq!(std::fs::read_to_string(jar).unwrap(), "old");
                Err(std::io::ErrorKind::Interrupted.into())
            })
            .unwrap();
        began_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        history.invalidate();
        set_snapshot(&mut history, "new");
        history.start(VIDEO.into(), 0, 0, tx.clone(), |_, _, _| panic!("stale completion started a job")).unwrap();
        check_tx.send(()).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), Action::HistorySyncDone { failed: false });
        assert!(!history.done(0));

        history
            .start(VIDEO.into(), 1, 0, tx, |jar, _, _| {
                assert_eq!(std::fs::read_to_string(jar).unwrap(), "new");
                Ok(())
            })
            .unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), Action::HistorySyncDone { failed: false });
        HistorySync::finish(history.job.take(), &history.epoch, false);
        assert!(!old_path.exists());
    }
}
