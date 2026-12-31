//! Application state and the pure `update` function.
//!
//! Tab 0 is always "Inicio": the section menu plus a stack of lists (opening
//! a channel pushes its videos, `Esc` pops back). Tabs 1.. are open videos,
//! each backed by its own player. The live configuration lives here too, so
//! the settings screen is just state changes plus `SaveSetting` effects.

mod listing;
mod types;
mod amule;
mod trash;
mod lists;
mod folders;
mod music;
mod menus;
mod settings;
mod files;
mod history;
mod downloads;
mod assistant;
mod social;
mod navigation;
mod loading;
mod search;
mod player;
mod sort;

use listing::{filter_items, filter_watched};

pub use sort::{FileSort, VideoSort};

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use ratatui::crossterm::event::{KeyEvent, KeyEventKind};
use crate::config::{
    Config, EffectsConfig, LANGUAGES, Language, NetworkConfig, PlayerMode, SearchStart, codec_name, language_name, next_codec,
    next_quality, quality_label,
};
use crate::doctor::{Check, Manager};
use crate::domain::{Channel, Hit, Download, DownloadState, HistoryEntry, Size, TabId, Video, clock, resume_point};
use crate::fast::Direct;
use crate::i18n::Lang;
use crate::keymap::KeyContext;
use crate::media::{LocalFile, MediaKind, parse_dirs};
use crate::relocate::Outcome;
use crate::sponsorblock::Segment;
use crate::theme::Border;
use crate::update::Update;
use crate::youtube::{ChannelOrder, ChannelTab, Comment, HistoryPage, Items, Rating, SearchPage, Source, Watch};

pub use types::*;

#[derive(Debug, Clone)]
pub struct State {
    pub config: Config,
    pub sidebar: bool,
    pub prefix: bool,
    pub help: bool,
    /// The active video fills the terminal.
    pub fullscreen: bool,
    /// The border being dragged with the mouse.
    pub drag: Option<Divider>,
    /// The logo shown when the app opens (set by the runtime), until a key or a moment passes.
    pub splash: bool,
    pub focus: Focus,
    /// Selected entry of `Section::ALL`.
    pub menu: usize,
    /// The section opened last: its sub-tab is the highlighted one.
    pub opened: Option<Section>,
    pub prompt: Option<Prompt>,
    pub query: String,
    /// Lists on Inicio; the last one is shown.
    pub stack: Vec<Listing>,
    /// Title of the list being loaded.
    pub loading: Option<String>,
    /// "Ver después", newest first.
    pub later: Vec<Video>,
    /// What plays next, in order; it lasts until tubetui is closed.
    pub queue: Vec<Video>,
    /// "Historial", newest first.
    pub history: Vec<HistoryEntry>,
    /// What I watched elsewhere (YouTube's history), newest first: shown in
    /// "Historial" with `history`, never saved.
    pub youtube_history: Vec<HistoryEntry>,
    /// "Descargas", newest first.
    pub downloads: Vec<Download>,
    /// Videos of my channels seen by the background check (`None` until the first one).
    known_subs: Option<HashSet<String>>,
    /// New videos of my channels since "Suscripciones" was last opened…
    pub fresh: Vec<Video>,
    /// … and those, marked in the list while it is open.
    pub fresh_shown: HashSet<String>,
    /// Weight and length of the videos looked at, by id.
    pub sizes: HashMap<String, Size>,
    /// How high the best picture of a video goes, by id: the download menu offers up to that.
    pub originals: HashMap<String, u32>,
    /// Videos I opened of each channel lately, and the channels I watch most.
    pub channel_views: HashMap<String, usize>,
    pub favorites: HashSet<String>,
    /// Unix time, kept current by the runtime (history dates).
    pub clock: i64,
    /// Ids of my channels.
    pub subs: HashSet<String>,
    /// The channels followed on this computer, for use without a login.
    pub local_channels: Vec<Channel>,
    /// My own groups of channels: name → channel ids.
    pub groups: std::collections::BTreeMap<String, Vec<String>>,
    /// The channel a new group is being named for.
    group_for: Option<String>,
    /// The last "My recommendations", and when it arrived.
    home_cache: Option<(i64, Listing)>,
    /// How I rated the videos I opened or voted on.
    pub ratings: HashMap<String, Rating>,
    /// When each browser profile was last used, by spec.
    pub browsers_used: HashMap<String, i64>,
    pub confirm: Option<Confirm>,
    /// The right-click menu, while open.
    pub context: Option<ContextMenu>,
    /// Local files marked (space) for the next delete.
    pub marked: HashSet<PathBuf>,
    /// How "Mis videos" / "Mi música" are ordered.
    pub file_sort: FileSort,
    /// A newer version, shown in "Acerca de".
    pub update: Option<Update>,
    /// Videos I watched, here or on YouTube.
    pub watched: HashSet<String>,
    /// Details fetched ahead for the selected video, if it is played next.
    pub prefetched: Option<Prefetched>,
    /// The last system check.
    pub system: Option<(Manager, Vec<Check>)>,
    /// Feeds show the watched videos too (`v`).
    pub show_watched: bool,
    pub tabs: Vec<Tab>,
    /// The tab playing local music behind the list (the player panel's).
    pub music: Option<TabId>,
    /// The visualizer's bars as they are drawn now, 0 to 1.
    pub vis: Vec<f32>,
    /// What mpv says about that music (the runtime sets it before each frame).
    pub music_info: Option<crate::player::Info>,
    /// The music playlists there are and their songs, shown by the `p` prompt.
    pub music_lists: Vec<(String, usize)>,
    /// The folders that fit what a folder prompt has typed, and the one the arrows are on.
    pub folder_options: Vec<String>,
    /// Where the cursor is in the box being typed in, in characters (it is kept inside the text).
    pub cursor: usize,
    pub folder_picked: Option<usize>,
    /// Where an aMule search goes, and what it looked for last.
    pub amule_kind: crate::amule::SearchKind,
    pub amule_query: String,
    pub amule_sort: crate::amule::ResultSort,
    /// The searches of the Search page, one little tab each; the one on screen is `amule_tab_at`.
    pub amule_tabs: Vec<SearchTab>,
    pub amule_tab_at: usize,
    pub amule_server_sort: crate::amule::ServerSort,
    pub amule_download_sort: crate::amule::DownloadSort,
    /// What to do when aMule does not answer (empty while it does).
    pub amule_help: Vec<String>,
    /// The song playing, as `Artist - Album · 01 Title`.
    pub now: String,
    /// 0 = Inicio, n = `tabs[n - 1]`.
    pub active: usize,
    pub status: String,
    pub quit: bool,
    /// Videos play in their own window, so the video tab has room for its
    /// details and related videos (set by the runtime).
    pub video_window: bool,
    pending: Option<Pending>,
    /// A feed of my channels that came out empty while my channels may be an
    /// old copy: shown again once they are read again.
    recheck: Option<(Pending, Items, Option<String>)>,
    /// My channels were read again once already.
    subs_rechecked: bool,
    next_tab: u64,
    next_request: u64,
    next_download: u64,
}

impl State {
    pub fn new(config: Config, later: Vec<Video>) -> Self {
        Self {
            sidebar: config.ui.sidebar,
            show_watched: !config.ui.hide_watched,
            splash: false,
            focus: if config.ui.sidebar { Focus::Menu } else { Focus::List },
            config,
            prefix: false,
            music: None,
            vis: Vec::new(),
            music_info: None,
            music_lists: Vec::new(),
            folder_options: Vec::new(),
            cursor: 0,
            folder_picked: None,
            amule_kind: crate::amule::SearchKind::Global,
            amule_query: String::new(),
            amule_sort: crate::amule::ResultSort::default(),
            amule_tabs: vec![SearchTab::default()],
            amule_tab_at: 0,
            amule_server_sort: Default::default(),
            amule_download_sort: Default::default(),
            amule_help: Vec::new(),
            now: String::new(),
            help: false,
            fullscreen: false,
            drag: None,
            menu: 0,
            opened: None,
            prompt: None,
            query: String::new(),
            stack: Vec::new(),
            loading: None,
            later,
            queue: Vec::new(),
            history: Vec::new(),
            youtube_history: Vec::new(),
            downloads: Vec::new(),
            known_subs: None,
            fresh: Vec::new(),
            fresh_shown: HashSet::new(),
            sizes: HashMap::new(),
            originals: HashMap::new(),
            channel_views: HashMap::new(),
            favorites: HashSet::new(),
            clock: 0,
            subs: HashSet::new(),
            local_channels: Vec::new(),
            groups: Default::default(),
            group_for: None,
            home_cache: None,
            ratings: HashMap::new(),
            browsers_used: HashMap::new(),
            confirm: None,
            context: None,
            marked: HashSet::new(),
            file_sort: FileSort::default(),
            update: None,
            watched: HashSet::new(),
            prefetched: None,
            system: None,
            tabs: Vec::new(),
            active: 0,
            status: String::new(),
            quit: false,
            video_window: false,
            pending: None,
            recheck: None,
            subs_rechecked: false,
            next_tab: 0,
            next_request: 0,
            next_download: 0,
        }
    }

    /// Interface language.
    pub fn lang(&self) -> Lang {
        self.config.ui.lang.unwrap_or_default()
    }

    /// The language YouTube is asked to answer in.
    pub fn titles_lang(&self) -> Lang {
        self.config.ui.titles.resolve(self.lang())
    }

    /// `es` or `en`, in the interface language.
    fn tr(&self, es: &'static str, en: &'static str) -> &'static str {
        self.lang().pick(es, en)
    }

    /// The selected video of the shown list and the `n` after it.
    pub fn videos_from_selection(&self, n: usize) -> &[Video] {
        match self.stack.last() {
            Some(Listing { items: Items::Videos(videos), selected, .. }) if self.active == 0 => {
                let start = (*selected).min(videos.len());
                &videos[start..(start + 1 + n).min(videos.len())]
            }
            // A general search: just the selected one, when it is a video.
            Some(Listing { items: Items::Results(hits), selected, .. }) if self.active == 0 => match hits.get(*selected)
            {
                Some(Hit::Video(video)) => std::slice::from_ref(video),
                _ => &[],
            },
            _ => &[],
        }
    }

    /// The picture the preview panel shows for the selected row, as
    /// `Thumbnails` knows it (a video id, or an address), and whether it is
    /// a square one.
    pub fn picture_selected(&self) -> Option<(String, bool)> {
        let listing = self.stack.last().filter(|_| self.active == 0)?;
        let at = listing.selected;
        let video = |id: &str| Some((id.to_owned(), false));
        let channel = |c: &Channel| c.avatar.clone().map(|url| (url, true));
        let playlist = |p: &crate::domain::Playlist| p.thumbnail.as_deref().and_then(video);
        match &listing.items {
            Items::Videos(videos) => video(&videos.get(at)?.id),
            Items::Channels(channels) => channel(channels.get(at)?),
            Items::Playlists(playlists) => playlist(playlists.get(at)?),
            // A song's cover is square; a local video shows one of its frames.
            Items::Files(files, kind) => {
                let path = files.get(at)?.path.display();
                match kind {
                    MediaKind::Music => Some((format!("{}{path}", crate::thumbs::COVER), true)),
                    MediaKind::Video => Some((format!("{}{path}", crate::thumbs::FRAME), false)),
                }
            }
            Items::Results(hits) => match hits.get(at)? {
                Hit::Video(v) => video(&v.id),
                Hit::Channel(c) => channel(c),
                Hit::Playlist(p) => playlist(p),
            },
            _ => None,
        }
    }

    /// Columns the menu takes now: none when hidden.
    /// The bar of tabs on top: when the side menu (which lists them) is hidden, or when asked for.
    pub fn tab_bar(&self) -> bool {
        self.menu_width() == 0 || self.config.ui.tabs_bar
    }

    pub fn menu_width(&self) -> u16 {
        let width = self.config.ui.sidebar_width.clamp(*MENU_WIDTHS.start(), *MENU_WIDTHS.end());
        if self.sidebar { width } else { 0 }
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.active.checked_sub(1).and_then(|i| self.tabs.get(i))
    }

    fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        self.active.checked_sub(1).and_then(|i| self.tabs.get_mut(i))
    }

    /// A YouTube tab whose pane is free for the video's details and "Up next":
    /// the video plays in its own window, or there is no picture at all.
    pub fn details_shown(&self, tab: &Tab) -> bool {
        tab.playback.video.is_some() && (self.video_window || tab.playback.audio_only || tab.playback_failed)
    }

    /// The active tab shows its related videos (details shown, list fetched).
    pub fn related_shown(&self) -> Option<&Tab> {
        self.active_tab()
            .filter(|t| !self.config.ui.hide_related && self.details_shown(t) && !t.related_videos().is_empty())
    }

    /// The related list of the active tab takes the keys.
    fn on_related(&self) -> bool {
        self.related_shown().is_some_and(|t| t.on_related)
    }

    pub fn listing(&self) -> Option<&Listing> {
        self.stack.last()
    }

    #[cfg(test)]
    fn listing_mut(&mut self) -> &mut Listing {
        self.stack.last_mut().expect("a list")
    }

    /// What a key press does, my own shortcuts first. Whatever it is, it uses
    /// up a pending `Ctrl+y`.
    pub fn press(&mut self, key: KeyEvent) -> Option<Action> {
        let context = self.key_context();
        let own = crate::keymap::custom(key, &self.config.keys, context);
        let action = own.or_else(|| crate::keymap::map(key, context));
        if key.kind != KeyEventKind::Release {
            self.prefix = false;
        }
        action
    }

    /// Opens again the tabs of the last run, stopped: nothing plays or is
    /// fetched until each one is looked at.
    pub fn restore_tabs(&mut self, tabs: Vec<Playback>) {
        if !self.config.ui.restore_tabs {
            return;
        }
        for playback in tabs.into_iter().take(self.config.ui.max_tabs) {
            let mut tab = Tab::new(TabId(self.next_tab), playback);
            self.next_tab += 1;
            tab.ended = true;
            tab.restored = true;
            self.tabs.push(tab);
        }
    }

    /// What to write down so the open tabs come back.
    pub fn tabs_to_keep(&self) -> Vec<Playback> {
        if !self.config.ui.restore_tabs {
            return Vec::new();
        }
        self.tabs.iter().map(|t| Playback { start: None, ..t.playback.clone() }).collect()
    }

    pub fn key_context(&self) -> KeyContext {
        KeyContext {
            prefix: self.prefix,
            help: self.help,
            confirm: self.confirm.is_some(),
            typing: self.prompt.is_some(),
            in_tab: self.active_tab().is_some(),
            related: self.on_related(),
            context_menu: self.context.is_some(),
            splash: self.splash,
        }
    }

    /// "brave+GNOMEKEYRING:Default", "cookies.txt importado" or "sin sesión".
    pub fn session_label(&self) -> String {
        let session = &self.config.session;
        if !session.cookies_file.is_empty() {
            self.tr("cookies.txt importado", "imported cookies.txt").into()
        } else if !session.browser.is_empty() {
            crate::session::label(&session.browser)
        } else {
            self.tr("sin sesión", "not logged in").into()
        }
    }

    pub fn logged_in(&self) -> bool {
        let session = &self.config.session;
        !session.cookies_file.is_empty() || !session.browser.is_empty()
    }

    pub fn update(&mut self, action: Action) -> Vec<Effect> {
        // Only the user ends a `Ctrl+y` (see `press`): things finishing in the
        // background come through here too.
        match action {
            Action::Prefix => self.prefix = true,
            Action::CancelPrefix => self.prefix = false,
            _ => {}
        }
        if let Some(effects) = self.in_context_menu(&action) {
            return effects;
        }
        let mut effects = self.apply(action);
        // What the list on its way was asked with, for `Ctrl+y r`.
        if let Some(pending) = self.pending.as_mut().filter(|p| p.effect.is_none()) {
            pending.effect = effects.iter().find_map(|effect| match effect {
                Effect::Load { id, .. }
                | Effect::ScanMedia { id, .. }
                | Effect::ListTrash { id }
                | Effect::ListAmule { id }
                | Effect::ListAmuleServers { id }
                | Effect::ListAmuleDone { id }
                | Effect::ListMusicLists { id }
                | Effect::ReadMusicList { id, .. }
                | Effect::Search { id, next: None, .. }
                    if *id == pending.id =>
                {
                    Some(effect.clone())
                }
                _ => None,
            });
        }
        effects.extend(self.wake_tab());
        // Fullscreen belongs to a video tab; leaving it ends fullscreen.
        if self.active_tab().is_none() {
            self.fullscreen = false;
        }
        effects
    }

    fn apply(&mut self, action: Action) -> Vec<Effect> {
        match action {
            Action::Prefix | Action::CancelPrefix => {}
            Action::ToggleSidebar => {
                self.sidebar = !self.sidebar;
                self.focus = if self.sidebar && self.stack.is_empty() { Focus::Menu } else { Focus::List };
            }
            Action::ToggleHelp => self.help = !self.help,
            Action::FocusMenu => {
                self.active = 0;
                self.prompt = None;
                self.sidebar = true;
                self.focus = Focus::Menu;
            }
            Action::Reload => return self.reload(),
            Action::AskBrowser => {
                let session = &self.config.session;
                if session.asked || !session.browser.is_empty() || !session.cookies_file.is_empty() {
                    return Vec::new();
                }
                let title =
                    self.tr("¿De qué navegador tomo tu sesión de YouTube?", "Which browser has your YouTube login?");
                let id = self.request(title.into(), Filter::None, false, ListKind::Plain);
                return vec![Effect::ScanBrowsers { id }];
            }
            Action::OpenSection(i) => {
                let Some(section) = Section::ALL.get(i) else { return Vec::new() };
                self.active = 0;
                self.prompt = None;
                self.menu = i;
                self.focus = Focus::Menu;
                return self.open_section(*section);
            }
            Action::Select(row) if self.related_shown().is_some() => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.related = row.min(tab.related_videos().len().saturating_sub(1));
                    tab.on_related = true;
                }
            }
            Action::Select(row) => {
                let Some(listing) = self.stack.last_mut().filter(|_| self.active == 0) else { return Vec::new() };
                listing.selected = row.min(listing.items.len().saturating_sub(1));
                self.focus = Focus::List;
                return self.more_if_near_the_end();
            }
            Action::Scroll(rows) if self.related_shown().is_some() => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.on_related = true;
                }
                return self.move_selection(rows);
            }
            Action::Scroll(rows) => {
                if self.active == 0 && !self.stack.is_empty() {
                    self.focus = Focus::List;
                    return self.move_selection(rows);
                }
            }
            Action::NextFocus if self.active_tab().is_some() => {
                let on_related = self.active_tab().is_some_and(|t| t.on_related);
                if self.related_shown().is_some()
                    && !on_related
                    && let Some(tab) = self.active_tab_mut()
                {
                    tab.on_related = true;
                } else {
                    // Past the related list: the menu, with the video left open.
                    if let Some(tab) = self.active_tab_mut() {
                        tab.on_related = false;
                    }
                    self.fullscreen = false;
                    return self.apply(Action::FocusMenu);
                }
            }
            Action::NextFocus => {}
            Action::ToggleFocus if self.active_tab().is_some() => {
                if self.related_shown().is_some()
                    && let Some(tab) = self.active_tab_mut()
                {
                    tab.on_related = !tab.on_related;
                }
            }
            Action::ToggleFocus => {
                self.focus = match self.focus {
                    Focus::Menu if !self.stack.is_empty() => Focus::List,
                    Focus::List if self.sidebar => Focus::Menu,
                    focus => focus,
                };
            }
            Action::ContextMenu { x, y, row } => self.open_context_menu(x, y, row),
            Action::SubTab(delta) => return self.switch_sub_tab(delta),
            Action::MenuPick(_) => {}
            Action::EndSplash => self.splash = false,
            Action::ToggleFullscreen => {
                self.fullscreen = !self.fullscreen && self.active_tab().is_some();
                return self.command(PlayerCommand::Fullscreen(self.fullscreen));
            }
            Action::Up => return self.move_selection(-1),
            Action::Down => return self.move_selection(1),
            Action::Enter => return self.enter(),
            Action::Back => self.back(),
            // In the P2P pages `/` looks for files in the network, as it does everywhere else.
            Action::FocusSearch if self.active == 0 && self.opened.and_then(Section::hub) == Some(Hub::P2p) => {
                let mut effects = Vec::new();
                if self.amule_tab() != Some(AmuleTab::Search) {
                    effects = self.open_section(Section::P2pSearch);
                }
                self.start_amule_search();
                return effects;
            }
            Action::FocusSearch if self.local_list().is_some() || self.history_open() => {
                let current = self.listing().map(|l| l.filter.clone()).unwrap_or_default();
                self.start_prompt(Prompt::Filter, current);
            }
            Action::FocusSearch => self.search(),
            Action::MoveFiles => self.ask_move(),
            Action::Rename => self.ask_rename(),
            Action::Relocated(outcome) => return self.relocated(outcome),
            Action::CycleScope => self.cycle_scope(),
            Action::Input(c) => {
                self.insert_typed(&c.to_string());
                self.narrow();
            }
            Action::Paste(text) if self.prompt.is_some() => {
                self.insert_typed(&text.chars().filter(|c| !c.is_control()).collect::<String>());
                self.narrow();
            }
            Action::Paste(_) => {}
            Action::Backspace => {
                self.delete_typed(true);
                self.narrow();
            }
            Action::DeleteChar => {
                self.delete_typed(false);
                self.narrow();
            }
            // With the box empty the arrows still go round the sub-tabs.
            Action::CursorMove(delta) if self.query.is_empty() => return self.switch_sub_tab(delta),
            Action::CursorMove(delta) => {
                self.cursor = self.cursor().saturating_add_signed(delta).min(self.query.chars().count());
            }
            Action::CursorHome => self.cursor = 0,
            Action::CursorEnd => self.cursor = self.query.chars().count(),
            Action::Loaded(id, result) => return self.loaded(id, result, None),
            Action::Page(id, result) => return self.page(id, result),
            Action::YoutubeHistory(id, result) => self.youtube_history_page(id, result),
            Action::SubsLoaded(subs) => self.subs = subs,
            Action::LocalChannelsLoaded(channels) => {
                self.local_channels = channels;
                if !self.logged_in() {
                    self.subs = self.local_ids();
                }
            }
            Action::BrowsersUsed(used) => self.browsers_used = used,
            Action::Watched(id, result) => {
                // Without details the tab just stays as it is.
                if let (Some(tab), Ok(watch)) = (self.tabs.iter_mut().find(|t| t.id == id), result) {
                    if let (Some(rating), Some(video)) = (watch.rating, &tab.playback.video) {
                        self.ratings.insert(video.id.clone(), rating);
                    }
                    let token = watch.comments_token.clone();
                    tab.watch = Some(watch);
                    if let Some(token) = token.filter(|_| tab.comments.is_none()) {
                        return vec![Effect::Comments { tab: id, token }];
                    }
                }
            }
            Action::Prefetched { video, watch, segments } => {
                // A newer prefetch may have filled the slot while this one
                // was fetching: only an empty slot or the same video wins.
                if self.prefetched.as_ref().is_none_or(|p| p.video == video) {
                    self.prefetched = Some(Prefetched { video, watch: watch.ok(), segments });
                }
            }
            Action::CommentsLoaded(id, result) => {
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                    // Failed: shown as none rather than loading forever.
                    tab.comments = Some(result.unwrap_or_default());
                }
            }
            Action::ScrollComments(delta) => {
                // With the description shown instead, the same keys scroll it.
                let description = self.config.ui.hide_related && self.config.ui.comments_hidden();
                if let Some(tab) = self.active_tab_mut()
                    && let Some(rows) = if description {
                        tab.watch.as_ref().and_then(|w| w.description.as_ref()).map(|d| d.lines().count())
                    } else {
                        tab.comments.as_ref().map(Vec::len)
                    }
                {
                    let last = rows.saturating_sub(1);
                    tab.comments_from = tab.comments_from.saturating_add_signed(delta as isize).min(last);
                }
            }
            Action::SessionReady { subs, .. } | Action::SubscriptionsRefreshed { subs, .. } => {
                return self.session_ready(subs);
            }
            Action::CookiesImported(Ok(path)) => {
                self.status = self
                    .tr("cookies.txt importado, leyendo tus canales…", "cookies.txt imported, reading your channels…")
                    .into();
                return self.set_session(String::new(), path);
            }
            Action::CookiesImported(Err(error)) | Action::ConfigReloaded(Err(error)) => self.status = error,
            Action::ConfigReloaded(Ok(config)) => {
                let session_changed = config.session != self.config.session;
                self.home_cache = None;
                self.config = *config;
                self.status = self.tr("Configuración recargada", "Settings reloaded").into();
                if session_changed {
                    return vec![Effect::StartSession { force: true }];
                }
            }
            Action::ToggleLater => return self.toggle_later(),
            Action::ToggleQueue => self.toggle_queue(),
            Action::YoutubeLater => return self.youtube_later(),
            Action::PlaylistEdited { playlist, video, title, added, result } => {
                self.playlist_edited(playlist, video, title, added, result);
            }
            Action::ToggleSubscription => return self.toggle_subscription(),
            Action::Confirm(yes) => match self.confirm.take().filter(|_| yes) {
                Some(Confirm::Unsubscribe { channel_id, name }) => {
                    self.status = format!("{} {name}…", self.tr("Desuscribiendo de", "Unsubscribing from"));
                    if !self.logged_in() {
                        return self.unsubscribe_locally(channel_id, name);
                    }
                    return vec![Effect::Subscribe { channel_id, name, subscribe: false }];
                }
                Some(Confirm::Trash(paths)) => {
                    self.status = format!("🗑 {} {}…", self.tr("A la papelera:", "To the trash:"), paths.len());
                    return vec![Effect::Trash(paths)];
                }
                Some(Confirm::DeleteMusicList { path, .. }) => return vec![Effect::DeleteMusicList(path)],
                Some(Confirm::CancelAmule { hash, name }) => {
                    self.status = format!("{} {name}…", self.tr("Cancelando", "Cancelling"));
                    return vec![Effect::AmuleDo { op: crate::amule::Op::Cancel, hashes: vec![hash] }];
                }
                Some(Confirm::PurgeTrash { ids, .. }) => {
                    self.status = self.tr("Borrando para siempre…", "Deleting for good…").into();
                    return vec![Effect::PurgeTrash(ids)];
                }
                Some(Confirm::Quit(_)) => self.quit = true,
                Some(Confirm::DownloadAs(_)) => {}
                Some(Confirm::Summary { title, text }) => {
                    self.status = self.tr("Guardando el resumen…", "Saving the summary…").into();
                    return vec![Effect::SaveSummary { title, text }];
                }
                Some(Confirm::RemoveFromPlaylist { playlist, video, title }) => {
                    self.status = format!("🗑 {} {title}…", self.tr("Quitando de la lista:", "Removing from the list:"));
                    return vec![Effect::EditPlaylist { playlist, video, title, add: false }];
                }
                Some(Confirm::DeletePlaylist { id, title }) => {
                    self.status = format!("🗑 {} {title}…", self.tr("Borrando la lista", "Deleting the playlist"));
                    return vec![Effect::DeletePlaylist { id, title }];
                }
                None => {}
            },
            Action::SystemChecked(manager, checks) => self.system_checked(manager, checks),
            Action::HistoryLoaded(ids) => {
                self.watched.extend(ids);
                self.refilter_watched();
            }
            Action::CycleSort if self.amule_tab() == Some(AmuleTab::Search) => {
                self.amule_sort = self.amule_sort.next();
                let sort = self.amule_sort;
                if let Some(Listing { items: Items::AmuleSearch(found), .. }) = self.stack.last_mut() {
                    crate::amule::sort_results(found, sort);
                }
                self.amule_sync();
                self.status = format!("{}: {}", self.tr("Orden", "Sort"), sort.label(self.lang()));
            }
            Action::CycleSort if self.amule_tab() == Some(AmuleTab::Servers) => {
                self.amule_server_sort = self.amule_server_sort.next();
                let sort = self.amule_server_sort;
                if let Some(Listing { items: Items::AmuleServers(list, _), .. }) = self.stack.last_mut() {
                    crate::amule::sort_servers(list, sort);
                }
                self.status = format!("{}: {}", self.tr("Orden", "Sort"), sort.label(self.lang()));
            }
            Action::CycleSort if self.amule_tab() == Some(AmuleTab::Downloads) => {
                self.amule_download_sort = self.amule_download_sort.next();
                let sort = self.amule_download_sort;
                if let Some(Listing { items: Items::Amule(list), .. }) = self.stack.last_mut() {
                    crate::amule::sort_downloads(list, sort);
                }
                self.status = format!("{}: {}", self.tr("Orden", "Sort"), sort.label(self.lang()));
            }
            Action::ToggleHomeAll if self.amule_tab() == Some(AmuleTab::Search) => return self.apply(Action::CycleAmuleKind),
            Action::ToggleHomeAll if self.listing().is_some_and(|l| l.home) => {
                self.config.ui.home_all = !self.config.ui.home_all;
                self.home_cache = None;
                let mut effects = self.open_section(Section::Inicio);
                self.status = self.home_mode().into();
                effects.push(Effect::SaveSetting {
                    table: "ui",
                    key: "home_all",
                    value: SettingValue::Bool(self.config.ui.home_all),
                });
                return effects;
            }
            Action::ToggleHomeAll => {}
            Action::CycleSort => {
                // A channel's Videos, Shorts and Live pages: YouTube orders the whole channel, not
                // only the videos already on screen.
                if self.active == 0
                    && let Some(Listing { kind: ListKind::Channel(channel), channel_tab, channel_order, .. }) =
                        self.stack.last()
                    && *channel_tab != ChannelTab::Playlists
                {
                    let (channel, tab, order) = (channel.clone(), *channel_tab, channel_order.next());
                    return self.open_channel_tab_as(channel, tab, order);
                }
                if self.active == 0
                    && let Some(listing) = self.stack.last_mut().filter(|l| l.sortable())
                {
                    listing.cycle_sort();
                    let sort = listing.sort;
                    self.status = format!("{}: {}", self.tr("Orden", "Sorted by"), sort.label(self.lang()));
                } else if let Some(Listing { items: Items::Files(files, _), selected, .. }) = self.stack.last_mut()
                    && self.active == 0
                {
                    let current = files.get(*selected).map(|f| f.path.clone());
                    self.file_sort = self.file_sort.next();
                    self.file_sort.sort(files);
                    *selected = current.and_then(|p| files.iter().position(|f| f.path == p)).unwrap_or(0);
                    let sort = self.file_sort;
                    if let Some(Items::Files(all, _)) = self.stack.last_mut().and_then(|l| l.source.as_mut()) {
                        sort.sort(all);
                    }
                    self.status = format!("{}: {}", self.tr("Orden", "Sorted by"), self.file_sort.label(self.lang()));
                }
            }
            Action::ToggleWatched => {
                self.show_watched = !self.show_watched;
                self.refilter_watched();
                self.status = if self.show_watched {
                    self.tr("Mostrando también los vistos (v los oculta)", "Showing watched videos too (v hides them)")
                } else {
                    self.tr("Vistos ocultos (v los muestra)", "Watched videos hidden (v shows them)")
                }
                .into();
                if !self.show_watched && self.logged_in() {
                    return vec![Effect::LoadHistory];
                }
            }
            Action::UpdateFound(update) => {
                let see = if update.automatic {
                    self.tr("Configuración → Actualizar ahora", "Settings → Update now")
                } else {
                    self.tr("cómo instalarla: Configuración → Actualizar ahora", "how to get it: Settings → Update now")
                };
                self.status = format!("⬆ tubetui {} {} · {see}", update.version, self.tr("disponible", "available"));
                let now = (self.config.ui.auto_update && update.automatic).then(|| update.version.clone());
                self.update = Some(update);
                if let Some(version) = now {
                    return self.self_update(version);
                }
            }
            Action::SelfUpdated(Ok(version)) => {
                self.update = None;
                self.status = format!(
                    "✓ tubetui {version} {}",
                    self.tr("instalada: se usa al volver a abrirla", "installed: restart to use it")
                );
            }
            Action::RolledBack(Ok(())) => {
                self.status = self
                    .tr("✓ Volvió la versión anterior: cerrá y abrí tubetui", "✓ Previous version restored: restart tubetui")
                    .into();
                // Or it would update again right away.
                if self.config.ui.auto_update {
                    self.config.ui.auto_update = false;
                    return vec![Effect::SaveSetting { table: "ui", key: "auto_update", value: SettingValue::Bool(false) }];
                }
            }
            Action::SelfUpdated(Err(why)) | Action::RolledBack(Err(why)) => self.status = why,
            Action::ToggleMark => return self.toggle_mark(),
            Action::Trash if self.active == 0 && self.listing().is_some_and(|l| l.kind == ListKind::MusicLists) => {
                self.ask_delete_music_list()
            }
            Action::Trash if self.active == 0 && self.listing().is_some_and(|l| matches!(l.kind, ListKind::MusicList(_))) => {
                return self.remove_from_music_list();
            }
            Action::Trash if self.active == 0 && self.listing().is_some_and(|l| matches!(l.items, Items::Trash(_))) => {
                self.ask_purge_selected()
            }
            Action::Trash if self.active == 0 && self.listing().is_some_and(|l| matches!(l.items, Items::Amule(_))) => {
                self.ask_cancel_amule()
            }
            Action::AddEd2kLink if self.amule_tab() == Some(AmuleTab::Search) => {
                // `n` in Search: the same as `/`, a new search in a tab of its own.
                self.start_amule_search();
            }
            Action::AmuleSearchTab(step) if self.amule_tab() == Some(AmuleTab::Search) => {
                self.amule_sync();
                let n = self.amule_tabs.len() as i32;
                self.amule_tab_at = (self.amule_tab_at as i32 + step).rem_euclid(n) as usize;
                self.amule_load();
            }
            Action::AmuleSearchTab(_) => {}
            Action::AmuleSearchTabTo(i) if self.amule_tab() == Some(AmuleTab::Search) && i < self.amule_tabs.len() => {
                self.amule_sync();
                self.amule_tab_at = i;
                self.amule_load();
            }
            Action::AmuleSearchTabTo(_) => {}
            Action::AmuleEditSearch if self.amule_tab() == Some(AmuleTab::Search) => {
                let query = self.amule_query.clone();
                self.start_prompt(Prompt::AmuleSearch, query);
            }
            Action::AmuleEditSearch => {}
            Action::Trash if self.amule_tab() == Some(AmuleTab::Search) => {
                // `x` in Search: closes the search (the last one is only emptied).
                self.amule_tabs.remove(self.amule_tab_at);
                if self.amule_tabs.is_empty() {
                    self.amule_tabs.push(SearchTab::default());
                }
                self.amule_tab_at = self.amule_tab_at.min(self.amule_tabs.len() - 1);
                self.amule_load();
            }
            Action::AddEd2kLink if self.amule_on_screen() => self.start_prompt(Prompt::AmuleLink, String::new()),
            Action::CycleAmuleKind if self.amule_tab() == Some(AmuleTab::Search) => {
                use crate::amule::SearchKind as K;
                self.amule_kind = match self.amule_kind {
                    K::Global => K::Local,
                    K::Local => K::Kad,
                    K::Kad => K::Global,
                };
            }
            Action::CycleAmuleKind => {}
            Action::AmuleHelp(lines) => self.amule_help = lines,
            Action::AmuleServersRead(result) => self.amule_servers_read(result),
            Action::UpdateAmuleServers if self.amule_tab() == Some(AmuleTab::Servers) => {
                self.status = self.tr("Bajando la lista de servidores…", "Downloading the server list…").into();
                return vec![Effect::AmuleServerOp(crate::amule::ServerOp::Update)];
            }
            Action::UpdateAmuleServers => {}
            Action::AmuleFile(result) => return self.amule_file(result),
            Action::AmuleSetupDone(Ok(_)) => {
                self.amule_help.clear();
                self.status = self.tr("✓ Daemon de aMule listo", "✓ aMule daemon ready").into();
                return self.open_section(Section::P2pDownloads);
            }
            Action::AmuleSetupDone(Err(error)) => self.status = format!("❌ {error}"),
            Action::AmuleBootDone { enable, result: Ok(said) } => {
                self.config.amule.boot = enable;
                self.status = format!("✓ {said}");
                return vec![Effect::SaveSetting { table: "amule", key: "boot", value: SettingValue::Bool(enable) }];
            }
            Action::AmuleBootDone { result: Err(error), .. } => self.status = format!("❌ {error}"),
            Action::AmuleSearched(result) => self.amule_searched(result),
            Action::AmuleOverview(result) => self.amule_overview(result),
            Action::AddEd2kLink if self.amule_tab() == Some(AmuleTab::Servers) => {
                self.start_prompt(Prompt::AmuleServer, String::new())
            }
            Action::Trash if self.amule_tab() == Some(AmuleTab::Servers) => {
                if let Some(Listing { items: Items::AmuleServers(servers, _), selected, .. }) = self.stack.last()
                    && let Some(server) = servers.get(*selected).cloned()
                {
                    return vec![Effect::AmuleServerOp(crate::amule::ServerOp::Remove(server))];
                }
            }
            Action::AddEd2kLink => {}
            Action::AmuleChanged(result) => return self.amule_changed(result),
            Action::AmulePolled(result) => self.amule_polled(result),
            Action::Trash if self.listing().is_some_and(|l| l.kind == ListKind::History) && self.active == 0 => {
                return self.forget_selected();
            }
            Action::Trash if self.listing().is_some_and(|l| l.kind == ListKind::Downloads) && self.active == 0 => {
                return self.cancel_or_forget_download();
            }
            Action::Trash if self.active == 0 && self.selected_playlist().is_some() => self.ask_delete_playlist(),
            Action::Trash if self.active == 0 && self.my_playlist_open().is_some() => self.ask_remove_from_playlist(),
            Action::Trash => self.ask_trash(),
            Action::PlaylistDeleted { id, title, result } => self.playlist_deleted(id, title, result),
            Action::Trashed(result) => self.trashed(result),
            Action::EmptyTrash => self.ask_empty_trash(),
            Action::AddToList => return self.ask_add_to_list(),
            Action::MusicListNames(names) => self.music_lists = names,
            Action::PromptStep(delta) if self.folder_prompt() => self.step_folder(delta),
            Action::PromptStep(delta) => self.step_music_list(delta),
            Action::MusicPause => return self.music_pause(),
            Action::MusicPrev => return self.music_command(PlayerCommand::PrevTrack),
            Action::MusicNext => return self.music_command(PlayerCommand::NextTrack),
            Action::MusicStop => return self.music_stop(),
            Action::MusicVolume(delta) => return self.music_command(PlayerCommand::Volume(delta)),
            Action::MusicSeek(second) => return self.music_command(PlayerCommand::SeekTo(second)),
            Action::MusicListChanged(result) => return self.music_list_changed(result),
            Action::TrashChanged(result) => return self.trash_changed(result),
            Action::SubscriptionDone { channel_id, name, result } => {
                return self.subscription_done(channel_id, name, result);
            }
            Action::Rate(rating) => return self.rate(rating),
            Action::Rated { video, title, rating, result } => self.rated(video, title, rating, result),
            Action::Download => return self.start_download(None),
            Action::DownloadAs => {
                if let Some(video) = self.selected_video().cloned() {
                    // The menu offers only what the video has: ask how high it goes.
                    let ask = (!self.originals.contains_key(&video.id)).then(|| Effect::OriginalHeight(video.clone()));
                    self.confirm = Some(Confirm::DownloadAs(video));
                    return ask.into_iter().collect();
                }
            }
            Action::Original(id, result) => {
                if let Ok(height) = result {
                    self.originals.insert(id, height);
                }
            }
            Action::Choose(n) => {
                // Any other question takes a number as a "no".
                let asked = self.confirm.take();
                if let Some(Confirm::DownloadAs(video)) = &asked
                    && let Some(quality) =
                        usize::from(n).checked_sub(1).and_then(|i| self.download_menu(&video.id).get(i).copied())
                {
                    return self.start_download(Some(quality));
                }
            }
            Action::DownloadProgress { id, permille, speed, eta } => {
                if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id)
                    && matches!(d.state, DownloadState::Running { .. })
                {
                    d.state = DownloadState::Running { permille, speed, eta };
                    self.sync_downloads();
                }
            }
            Action::Downloaded { id, result } => return self.downloaded(id, result),
            Action::SubsPolled(result) => return self.subs_polled(result),
            Action::Sized(id, result) => {
                // Failed: remembered as unknown, not asked again.
                self.sizes.insert(id, result.unwrap_or_default());
            }
            Action::OpenChannel => return self.open_channel(),
            Action::Listen => return self.listen(),
            Action::Status(text) => self.status = text,
            Action::NextTab => self.step_tab(1),
            Action::PrevTab => self.step_tab(-1),
            // The song behind the list has no screen of its own: its tab is the list, with the player.
            Action::GoTab(n) if n > 0 && n <= self.tabs.len() && self.music == Some(self.tabs[n - 1].id) => {
                self.active = 0;
                if !matches!(self.listing().map(|l| &l.items), Some(Items::Files(_, MediaKind::Music))) {
                    return self.open_section(Section::MiMusica);
                }
            }
            Action::GoTab(n) if n <= self.tabs.len() => self.active = n,
            Action::GoTab(_) => {}
            Action::CloseTab => {
                if let Some(id) = self.active_tab().map(|t| t.id) {
                    self.remove_tab(id);
                    return vec![Effect::Close(id)];
                }
            }
            Action::LiveSource(id, url) => {
                // The tab may have been closed while streamlink was working.
                let Some(tab) = self.tabs.iter().find(|t| t.id == id) else { return Vec::new() };
                let mut playback = tab.playback.clone();
                if let Some(url) = url {
                    playback.queue = vec![url];
                }
                return vec![Effect::OpenDirect(id, playback)];
            }
            Action::FastSource(id, playback, direct) => {
                // The tab may have been closed, or changed, while waiting.
                let wanted = |t: &Tab| {
                    t.id == id && t.playback.queue == playback.queue && t.playback.audio_only == playback.audio_only
                };
                if !self.tabs.iter().any(wanted) {
                    return Vec::new();
                }
                return vec![Effect::OpenFast(id, playback, direct)];
            }
            Action::PlayerClosed(id, error, finished) => {
                if error.is_none() && finished && (self.config.player.autoplay || !self.queue.is_empty())
                    && let Some(effects) = self.autoplay(id) {
                        return effects;
                    }
                if let Some(reason) = error {
                    if let Some(tab) = self.active_tab_mut().filter(|t| t.id == id && t.playback.video.is_some()) {
                        tab.ended = true;
                        tab.playback_failed = true;
                        tab.on_related = false;
                        self.fullscreen = false;
                    } else {
                        self.remove_tab(id);
                    }
                    self.status = reason;
                    return Vec::new();
                }
                let keep = self.tabs.iter().any(|t| t.id == id && self.details_shown(t));
                if !keep {
                    self.remove_tab(id);
                    return Vec::new();
                }
                let tab = self.tabs.iter_mut().find(|t| t.id == id).expect("kept");
                tab.ended = true;
                tab.on_related = !tab.related_videos().is_empty();
                self.fullscreen = false;
                self.status =
                    self.tr("⏹ Video cerrado · Enter lo vuelve a ver", "⏹ Video closed · Enter plays it again").into();
            }
            Action::PlaybackCompleted { video, generation } if self.config.player.sync_youtube_history => {
                return vec![Effect::SyncYoutubeHistory { video, generation }];
            }
            Action::PlaybackCompleted { .. } => {}
            Action::HistorySyncDone { failed, .. } => {
                if failed {
                    self.status = self
                        .tr(
                            "No se pudo marcar el video como visto en YouTube",
                            "Could not mark the video watched on YouTube",
                        )
                        .into();
                }
            }
            Action::Stopped { video, position, duration } => {
                if !self.config.ui.keep_history {
                    return Vec::new();
                }
                let Some(entry) = self.history.iter_mut().find(|e| e.video.id == video) else { return Vec::new() };
                let point = position.and_then(|p| resume_point(p.into(), duration.map(f64::from)));
                if entry.position == point {
                    return Vec::new();
                }
                entry.position = point;
                self.sync_history();
                return vec![Effect::SaveHistory(self.history.clone())];
            }
            Action::TogglePause if self.active_tab().is_some_and(|t| t.ended) => return self.replay(),
            Action::TogglePause => return self.command(PlayerCommand::TogglePause),
            Action::Seek(seconds) => return self.command(PlayerCommand::Seek(seconds)),
            Action::SeekTo(second) => return self.command(PlayerCommand::SeekTo(second)),
            Action::Chapter(delta) => return self.command(PlayerCommand::Chapter(delta)),
            Action::SegmentsLoaded(id, segments) => {
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                    tab.segments = segments;
                }
            }
            Action::SkipSegment(id, index) => {
                let lang = self.lang();
                let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else { return Vec::new() };
                let Some(segment) = tab.segments.get(index) else { return Vec::new() };
                if !tab.skipped.insert(index) {
                    return Vec::new();
                }
                let end = segment.end.div_ceil(1000) as u32;
                self.status = format!("⏩ {}: {}", lang.pick("Salteado", "Skipped"), segment.label(lang));
                return vec![Effect::Command(id, PlayerCommand::SeekTo(end))];
            }
            Action::Volume(delta) => return self.command(PlayerCommand::Volume(delta)),
            Action::ToggleMute => return self.command(PlayerCommand::ToggleMute),
            Action::CycleSubtitles => return self.command(PlayerCommand::CycleSubtitles),
            Action::NextTrack => return self.command(PlayerCommand::NextTrack),
            Action::PrevTrack => return self.command(PlayerCommand::PrevTrack),
            Action::CycleLanguage => return self.set_language(self.config.player.language.next()),
            Action::SetLanguage(language) => return self.set_language(language),
            Action::LanguageMenu => self.open_language_menu(),
            Action::ChaptersMenu => self.open_chapters_menu(),
            Action::ClipMark => return self.active_tab().map(|t| Effect::ClipPoint(t.id)).into_iter().collect(),
            Action::CopyLink if self.active_tab().is_none() => {
                return self.link_under_cursor().map(Effect::CopyText).into_iter().collect();
            }
            Action::CopyLink => return self.active_tab().map(|t| Effect::CopyLink(t.id)).into_iter().collect(),
            Action::ClipPoint(id, point) => return self.clip_point(id, point),
            Action::TranscriptSearch => return self.transcript_search(),
            Action::Summarize => return self.summarize(),
            Action::GroupMenu => self.open_group_menu(),
            Action::ToggleGroup(name) => return self.toggle_group(&name),
            Action::NewGroup => {
                if let Some((id, ..)) = self.selected_channel() {
                    self.group_for = Some(id);
                    self.prompt = Some(Prompt::NewGroup);
                    self.query.clear();
                }
            }
            Action::CycleGroup => self.cycle_group(),
            Action::SummaryReady(id, result) => {
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                    tab.summarizing = false;
                    match result {
                        Ok(text) => {
                            let title = tab.playback.video.as_ref().map(|v| v.title.clone()).unwrap_or_default();
                            self.status.clear();
                            self.confirm = Some(Confirm::Summary { title, text });
                        }
                        Err(error) => self.status = format!("✨ {}: {error}", self.tr("No se pudo resumir", "Could not summarize")),
                    }
                }
            }
            Action::TranscriptLoaded(id, result) => {
                let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else { return Vec::new() };
                tab.transcribing = false;
                match result {
                    Ok(lines) if tab.summarize_after => {
                        tab.summarize_after = false;
                        tab.transcript = Some(lines);
                        return self.summarize();
                    }
                    Ok(lines) => {
                        tab.transcript = Some(lines);
                        if self.active_tab().is_some_and(|t| t.id == id) {
                            self.prompt = Some(Prompt::Transcript);
                            self.query.clear();
                            self.status.clear();
                        }
                    }
                    Err(_) => {
                        tab.summarize_after = false;
                        self.status = self
                            .tr("Este video no tiene subtítulos para buscar", "This video has no subtitles to search")
                            .into();
                    }
                }
            }
            Action::ToggleRelated => return self.toggle_related(),
            Action::ToggleComments => return self.toggle_comments(),
            Action::StartDrag(divider) => self.drag = Some(divider),
            Action::SetWidth(divider, width) => match divider {
                Divider::Menu => {
                    self.config.ui.sidebar_width = width.clamp(*MENU_WIDTHS.start(), *MENU_WIDTHS.end());
                }
                Divider::Preview => {
                    self.config.ui.preview_width = width.clamp(*PREVIEW_WIDTHS.start(), *PREVIEW_WIDTHS.end());
                }
            },
            Action::EndDrag => {
                let Some(divider) = self.drag.take() else { return Vec::new() };
                let (key, width) = match divider {
                    Divider::Menu => ("sidebar_width", self.config.ui.sidebar_width),
                    Divider::Preview => ("preview_width", self.config.ui.preview_width),
                };
                return vec![Effect::SaveSetting { table: "ui", key, value: SettingValue::Number(width.into()) }];
            }
            Action::ResizeMenu(delta) => {
                let width = &mut self.config.ui.sidebar_width;
                *width = width.saturating_add_signed(delta).clamp(*MENU_WIDTHS.start(), *MENU_WIDTHS.end());
                let value = SettingValue::Number((*width).into());
                return vec![Effect::SaveSetting { table: "ui", key: "sidebar_width", value }];
            }
            Action::ResizePreview(delta) => {
                let width = &mut self.config.ui.preview_width;
                *width = width.saturating_add_signed(delta).clamp(*PREVIEW_WIDTHS.start(), *PREVIEW_WIDTHS.end());
                let value = SettingValue::Number((*width).into());
                return vec![Effect::SaveSetting { table: "ui", key: "preview_width", value }];
            }
            Action::OptionsMenu => self.open_context_menu(MENU_AT.0, MENU_AT.1, true),
            Action::CycleVoice => return self.cycle_voice(),
            Action::AutoVoice(id) => return self.auto_voice(id),
            Action::Translated(id, lang, result) => {
                let ui_lang = self.lang();
                let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else { return Vec::new() };
                tab.translating = false;
                match result {
                    Ok(url) => {
                        tab.voice = Some(lang);
                        self.status = format!(
                            "{} {}  ·  T: {}",
                            ui_lang.pick("🗣 Voz traducida:", "🗣 Translated voice:"),
                            voice_name(lang, ui_lang),
                            ui_lang.pick("cambiar o quitar", "change or turn off")
                        );
                        return vec![Effect::Voice(id, Some(url))];
                    }
                    Err(why) => self.status = why,
                }
            }
            Action::SetSubLang(code) => return self.set_sub_lang(code),
            Action::CycleQuality => {
                let height = next_quality(self.config.player.max_height);
                self.config.player.max_height = height;
                let lang = self.lang();
                self.status = format!(
                    "{}: {} ({})",
                    lang.pick("Calidad máxima", "Maximum quality"),
                    quality_label(height, lang),
                    lang.pick("recargando el video…", "reloading the video…")
                );
                let mut effects = vec![Effect::SaveSetting {
                    table: "player",
                    key: "max_height",
                    value: SettingValue::Number(height.into()),
                }];
                effects.extend(self.command(PlayerCommand::Quality(height)));
                return effects;
            }
            Action::CycleCodec => {
                let codec = next_codec(&self.config.player.prefer_codec);
                self.config.player.prefer_codec = codec.into();
                let lang = self.lang();
                self.status = format!(
                    "{}: {} ({})",
                    lang.pick("Códec preferido", "Preferred codec"),
                    codec_name(codec, lang),
                    lang.pick("recargando el video…", "reloading the video…")
                );
                let mut effects = vec![Effect::SaveSetting {
                    table: "player",
                    key: "prefer_codec",
                    value: SettingValue::Text(codec.into()),
                }];
                effects.extend(self.command(PlayerCommand::Codec(codec)));
                return effects;
            }
            Action::ToggleUiLang => {
                self.home_cache = None;
                return self.toggle_ui_lang();
            }
            Action::Quit if self.downloading() > 0 && !matches!(self.confirm, Some(Confirm::Quit(_))) => {
                self.confirm = Some(Confirm::Quit(self.downloading()));
            }
            Action::Quit => self.quit = true,
        }
        Vec::new()
    }

    /// The video the user is pointing at: the open tab, or the selected list row.
    fn selected_video(&self) -> Option<&Video> {
        if let Some(tab) = self.active_tab() {
            if self.on_related() {
                return tab.related_videos().get(tab.related);
            }
            return tab.playback.video.as_ref();
        }
        match self.stack.last() {
            Some(Listing { items: Items::Videos(videos), selected, .. }) if self.focus == Focus::List => {
                videos.get(*selected)
            }
            Some(Listing { items: Items::Results(hits), selected, .. }) if self.focus == Focus::List => {
                match hits.get(*selected) {
                    Some(Hit::Video(video)) => Some(video),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The video whose weight is worth asking for: the one looked at, then
    /// the ones downloading. Not live ones, nor those already known.
    pub fn size_wanted(&self) -> Option<&Video> {
        let downloading = self.downloads.iter().filter(|d| matches!(d.state, DownloadState::Running { .. }));
        self.selected_video()
            .into_iter()
            .chain(downloading.map(|d| &d.video))
            .find(|v| v.live == crate::domain::Live::No && !self.sizes.contains_key(&v.id))
    }

    /// The selected YouTube video, if its details and skips are worth fetching
    /// ahead so playing it feels instant.
    pub fn prefetch_wanted(&self) -> Option<&Video> {
        let video = self.selected_video()?;
        if self.prefetched.as_ref().is_some_and(|p| p.video == video.id) {
            return None;
        }
        if self.tabs.iter().any(|t| t.playback.video.as_ref().is_some_and(|v| v.id == video.id)) {
            return None;
        }
        Some(video)
    }

    /// The link of the video, channel or playlist the list is pointing at.
    fn link_under_cursor(&self) -> Option<String> {
        // The guide for aMule: the command it shows, to paste in a terminal.
        if self.amule_guide_showing() {
            return self.amule_help.iter().find(|l| l.starts_with("      ")).map(|l| l.trim().to_owned());
        }
        if let Some(video) = self.selected_video() {
            return Some(video.url());
        }
        if let Some(playlist) = self.selected_playlist() {
            return Some(format!("https://www.youtube.com/playlist?list={}", playlist.id));
        }
        self.selected_channel().and_then(|(id, _, url)| url.or_else(|| Some(format!("https://www.youtube.com/channel/{id}"))))
    }

    /// `(id, name, url)` of the channel the user is pointing at.
    pub(crate) fn selected_channel(&self) -> Option<(String, String, Option<String>)> {
        if let Some(v) = self.selected_video() {
            if let Some(id) = v.channel_id.clone() {
                let url = v.channel_url.clone().unwrap_or_else(|| format!("https://www.youtube.com/channel/{id}"));
                return Some((id, v.channel.clone(), Some(url)));
            }
            // A video opened from a link has no channel until its page is read.
            let tab = self.active_tab().filter(|_| !self.on_related())?;
            return tab.watch.as_ref()?.channel.clone().map(|(id, name, url)| (id, name, Some(url)));
        }
        match self.stack.last() {
            Some(Listing { items: Items::Channels(channels), selected, .. }) if self.focus == Focus::List => {
                channels.get(*selected).map(|c| (c.id.clone(), c.name.clone(), Some(c.url.clone())))
            }
            Some(Listing { items: Items::Results(hits), selected, .. }) if self.focus == Focus::List => {
                match hits.get(*selected) {
                    Some(Hit::Channel(c)) => Some((c.id.clone(), c.name.clone(), Some(c.url.clone()))),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn self_update(&mut self, version: String) -> Vec<Effect> {
        self.status = format!("⬇ {} tubetui {version}…", self.tr("Descargando", "Downloading"));
        vec![Effect::SelfUpdate(version)]
    }

}

fn dirs_label(dirs: &[String], default: &str, lang: Lang) -> String {
    if dirs.is_empty() { format!("{default} ({})", lang.pick("del sistema", "system")) } else { dirs.join(", ") }
}

/// The `[effects]` key and flag behind an animation setting.
fn effect_flag(effects: &mut EffectsConfig, setting: Setting) -> Option<(&'static str, &mut bool)> {
    match setting {
        Setting::FxStartup => Some(("startup", &mut effects.startup)),
        Setting::FxPages => Some(("pages", &mut effects.pages)),
        Setting::FxDialogs => Some(("dialogs", &mut effects.dialogs)),
        _ => None,
    }
}

/// "sí"/"no" in both languages.
fn on_off(on: bool) -> (&'static str, &'static str) {
    if on { ("sí", "on") } else { ("no", "off") }
}

/// The status line while a translated voice is being made.
fn translating_voice(code: &str, lang: Lang) -> String {
    format!(
        "{} {}… {}",
        lang.pick("🗣 Traduciendo la voz al", "🗣 Translating the voice to"),
        voice_name(code, lang),
        lang.pick("(la primera vez puede tardar unos minutos)", "(the first time can take a few minutes)")
    )
}

/// The language a voice translation goes to.
pub fn voice_name(code: &str, lang: Lang) -> &'static str {
    match code {
        "ru" => lang.pick("ruso", "Russian"),
        _ => lang.pick("inglés", "English"),
    }
}

pub fn language_label(language: Language, lang: Lang) -> &'static str {
    let (es, en) = match language {
        Language::Subtitles => ("original + subtítulos", "original + subtitles"),
        Language::Original => ("original, sin subtítulos", "original, no subtitles"),
        Language::Dubbed => ("audio doblado", "dubbed audio"),
    };
    lang.pick(es, en)
}

#[cfg(test)]
mod tests;
