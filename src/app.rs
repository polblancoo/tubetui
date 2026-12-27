//! Application state and the pure `update` function.
//!
//! Tab 0 is always "Inicio": the section menu plus a stack of lists (opening
//! a channel pushes its videos, `Esc` pops back). Tabs 1.. are open videos,
//! each backed by its own player. The live configuration lives here too, so
//! the settings screen is just state changes plus `SaveSetting` effects.

mod listing;
mod amule;
mod trash;
mod lists;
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

/// Lists that are filtered afterwards ask YouTube for more videos.
pub const FILTERED_LIMIT: u32 = 200;
/// The next page is asked for when the selection gets this close to the end.
const PREFETCH_ROWS: usize = 5;
/// Videos kept in "Historial".
const HISTORY_MAX: usize = 1000;
/// How many of the last watched videos "Según lo que vi" draws from.
const UP_NEXT_FROM: usize = 10;
/// A favorite channel: one I opened at least this many videos of in the last
/// days, among the ones I watch most.
const FAVORITE_DAYS: i64 = 30;
const FAVORITE_MIN: usize = 3;
const FAVORITES_MAX: usize = 10;
/// "My recommendations" is shown again without asking YouTube for this long.
const HOME_KEPT_SECONDS: i64 = 60;
/// Videos of my favorite channels go first in Suscripciones while this recent.
const FAVORITE_FRESH_DAYS: i64 = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Inicio,
    /// What YouTube suggests next to the videos I watched last.
    ParaVos,
    Descubrir,
    Suscripciones,
    VerDespues,
    /// Videos lined up to play one after another.
    Cola,
    /// What I opened in tubetui, newest first; resumes where I left.
    Historial,
    /// My YouTube playlists.
    MisListas,
    Canales,
    /// YouTube's picks from channels I don't follow.
    DescubrirCanales,
    /// A general search: videos, channels, playlists…
    BuscarTodo,
    BuscarVideos,
    BuscarCanales,
    BuscarListas,
    MisVideos,
    MiMusica,
    /// Music playlists, one `.m3u` each.
    ListasMusica,
    /// Running and finished downloads.
    Descargas,
    /// P2P: what is downloading (today through aMule or `amuled`), paused or resumed from here.
    P2pDownloads,
    /// P2P: what already finished, in its folder.
    P2pDone,
    /// P2P: look for files in the network.
    P2pSearch,
    /// P2P: the servers of the network, to connect to one.
    P2pServers,
    /// P2P: the network's state, speeds and the folders.
    P2pSettings,
    /// The system trash: put things back, or free the disk for good.
    Papelera,
    Configuracion,
    AcercaDe,
    Salir,
}

/// Menu groups, drawn with a header each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    YouTube,
    Local,
    App,
}

impl Group {
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::YouTube => "YOUTUBE",
            Self::Local => lang.pick("EN TU EQUIPO", "ON THIS COMPUTER"),
            Self::App => "",
        }
    }
}

impl Section {
    pub const ALL: [Self; 27] = [
        Self::Inicio,
        Self::ParaVos,
        Self::Descubrir,
        Self::Suscripciones,
        Self::VerDespues,
        Self::Cola,
        Self::Historial,
        Self::MisListas,
        Self::Canales,
        Self::DescubrirCanales,
        Self::BuscarTodo,
        Self::BuscarVideos,
        Self::BuscarCanales,
        Self::BuscarListas,
        Self::MisVideos,
        Self::MiMusica,
        Self::ListasMusica,
        Self::Descargas,
        Self::P2pDownloads,
        Self::P2pDone,
        Self::P2pSearch,
        Self::P2pServers,
        Self::P2pSettings,
        Self::Papelera,
        Self::Configuracion,
        Self::AcercaDe,
        Self::Salir,
    ];

    /// Position in `Section::ALL`.
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    /// The menu entry it lives in; "Salir" is only a key now.
    pub fn hub(self) -> Option<Hub> {
        Hub::ALL.into_iter().find(|hub| hub.sections().contains(&self))
    }

    pub fn group(self) -> Group {
        match self {
            Self::MisVideos | Self::MiMusica | Self::ListasMusica | Self::Descargas | Self::P2pDownloads | Self::P2pDone | Self::P2pSearch | Self::P2pServers | Self::P2pSettings | Self::Papelera => Group::Local,
            Self::Configuracion | Self::AcercaDe | Self::Salir => Group::App,
            _ => Group::YouTube,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        let (es, en) = match self {
            Self::Inicio => ("Mis recomendados", "My recommendations"),
            Self::ParaVos => ("Según lo que vi", "From what I watched"),
            Self::Descubrir => ("Descubrir", "Discover"),
            Self::Suscripciones => ("Suscripciones", "Subscriptions"),
            Self::VerDespues => ("Ver después", "Watch later"),
            Self::Cola => ("Cola", "Queue"),
            Self::Historial => ("Historial", "History"),
            Self::MisListas => ("Mis listas", "My playlists"),
            Self::Canales => ("Mis canales", "My channels"),
            Self::DescubrirCanales => ("Descubrir canales", "Discover channels"),
            Self::BuscarVideos => ("Buscar videos", "Search videos"),
            Self::BuscarCanales => ("Buscar canales", "Search channels"),
            Self::BuscarTodo => ("Buscar todo", "Search all"),
            Self::BuscarListas => ("Buscar listas", "Search playlists"),
            Self::MisVideos => ("Mis videos", "My videos"),
            Self::MiMusica => ("Mi música", "My music"),
            Self::Descargas => ("Descargas", "Downloads"),
            Self::P2pDownloads => ("Descargas P2P", "P2P downloads"),
            Self::P2pDone => ("Terminadas P2P", "Finished P2P"),
            Self::P2pSearch => ("Buscar P2P", "P2P search"),
            Self::P2pServers => ("Servidores P2P", "P2P servers"),
            Self::P2pSettings => ("Ajustes P2P", "P2P settings"),
            Self::Papelera => ("Papelera", "Trash"),
            Self::ListasMusica => ("Listas de música", "Music playlists"),
            Self::Configuracion => ("Configuración", "Settings"),
            Self::AcercaDe => ("Acerca de", "About"),
            Self::Salir => ("Salir", "Quit"),
        };
        lang.pick(es, en)
    }
}

/// The entries of the menu. Each holds one or more sections, shown as
/// sub-tabs above the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hub {
    Home,
    Channels,
    Search,
    Library,
    Local,
    /// Downloads from peer-to-peer networks.
    P2p,
    Settings,
}

impl Hub {
    pub const ALL: [Self; 7] =
        [Self::Home, Self::Channels, Self::Search, Self::Library, Self::Local, Self::P2p, Self::Settings];

    /// Its sections, in sub-tab order; the first one is what it opens.
    pub fn sections(self) -> &'static [Section] {
        use Section::*;
        match self {
            Self::Home => &[Inicio, ParaVos, Descubrir],
            Self::Channels => &[Suscripciones, Canales, DescubrirCanales],
            Self::Search => &[BuscarTodo, BuscarVideos, BuscarCanales, BuscarListas],
            Self::Library => &[VerDespues, Cola, Historial, MisListas],
            Self::Local => &[MisVideos, MiMusica, ListasMusica, Descargas, Papelera],
            Self::P2p => &[P2pDownloads, P2pDone, P2pSearch, P2pServers, P2pSettings],
            Self::Settings => &[Configuracion, AcercaDe],
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        let (es, en) = match self {
            Self::Home => ("Inicio", "Home"),
            Self::Channels => ("Canales", "Channels"),
            Self::Search => ("Buscar", "Search"),
            Self::Library => ("Biblioteca", "Library"),
            Self::Local => ("En tu equipo", "On this computer"),
            Self::P2p => ("Descargas P2P", "P2P downloads"),
            Self::Settings => ("Ajustes", "Settings"),
        };
        lang.pick(es, en)
    }
}

/// Rows of the settings screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Browser,
    ImportCookies,
    Refresh,
    Logout,
    Language,
    SubLang,
    Quality,
    FastPlayback,
    VideoMode,
    BackgroundAudio,
    SponsorBlock,
    Voice,
    Autoplay,
    OneVideo,
    RestoreTabs,
    TabsBar,
    WholeTrash,
    /// Start the aMule daemon by itself when the P2P pages need it.
    AmuleDaemon,
    /// Start the aMule daemon when the computer starts (Linux).
    AmuleBoot,
    SyncYoutubeHistory,
    AppLang,
    Icons,
    Theme,
    Border,
    Thumbnails,
    Mouse,
    Keys,
    Splash,
    FxStartup,
    FxPages,
    FxDialogs,
    VideoDirs,
    MusicDirs,
    DownloadDir,
    DiscoverTopics,
    Invidious,
    Proxy,
    SystemCheck,
    HideWatched,
    HideShorts,
    HideRelated,
    HideComments,
    NotifyNew,
    FavoritesFirst,
    KeepHistory,
    CheckUpdates,
    UpdateNow,
    AutoUpdate,
    Rollback,
    EditFile,
    PreferCodec,
    SearchStart,
    Results,
}

impl Setting {
    pub const ALL: [Self; 53] = [
        Self::Browser,
        Self::ImportCookies,
        Self::Refresh,
        Self::Logout,
        Self::Language,
        Self::SubLang,
        Self::Quality,
        Self::FastPlayback,
        Self::VideoMode,
        Self::BackgroundAudio,
        Self::SponsorBlock,
        Self::Voice,
        Self::Autoplay,
        Self::OneVideo,
        Self::RestoreTabs,
        Self::SyncYoutubeHistory,
        Self::AppLang,
        Self::Icons,
        Self::Theme,
        Self::Border,
        Self::Thumbnails,
        Self::Mouse,
        Self::Keys,
        Self::Splash,
        Self::FxStartup,
        Self::FxPages,
        Self::FxDialogs,
        Self::VideoDirs,
        Self::MusicDirs,
        Self::DownloadDir,
        Self::DiscoverTopics,
        Self::Invidious,
        Self::Proxy,
        Self::SystemCheck,
        Self::HideWatched,
        Self::HideShorts,
        Self::HideRelated,
        Self::HideComments,
        Self::NotifyNew,
        Self::FavoritesFirst,
        Self::CheckUpdates,
        Self::UpdateNow,
        Self::AutoUpdate,
        Self::Rollback,
        Self::EditFile,
        Self::KeepHistory,
        Self::PreferCodec,
        Self::SearchStart,
        Self::Results,
        Self::TabsBar,
        Self::WholeTrash,
        Self::AmuleDaemon,
        Self::AmuleBoot,
    ];

    pub fn label(self, lang: Lang) -> &'static str {
        let (es, en) = match self {
            Self::Browser => ("Sesión desde un navegador", "Log in with a browser"),
            Self::ImportCookies => {
                ("Importar cookies.txt (sin navegador / SSH)", "Import cookies.txt (no browser / SSH)")
            }
            Self::Refresh => ("Releer la sesión", "Read the login again"),
            Self::Logout => ("Cerrar sesión", "Log out"),
            Self::Language => ("Audio y subtítulos", "Audio and subtitles"),
            Self::SubLang => ("Idioma del doblaje y los subtítulos", "Dubbing and subtitles language"),
            Self::Quality => ("Calidad máxima", "Maximum quality"),
            Self::FastPlayback => ("Reproducción rápida (experimental)", "Fast playback (experimental)"),
            Self::VideoMode => ("Video", "Video"),
            Self::BackgroundAudio => ("Al salir de la pestaña del video", "When leaving the video tab"),
            Self::SponsorBlock => ("Saltar patrocinios (SponsorBlock)", "Skip sponsors (SponsorBlock)"),
            Self::Voice => ("Traducir la voz solo a…", "Translate the voice automatically to…"),
            Self::Autoplay => ("Reproducir el siguiente video al terminar", "Autoplay the next video"),
            Self::OneVideo => ("Un solo video a la vez, como un televisor", "One video at a time, like a TV"),
            Self::RestoreTabs => ("Recuperar las pestañas al abrir", "Restore tabs on startup"),
            Self::TabsBar => ("Barra de pestañas arriba, también con el menú", "Tab bar on top, also with the menu"),
            Self::WholeTrash => ("Papelera: mostrar todo lo del sistema", "Trash: show everything the system has"),
            Self::AmuleDaemon => ("P2P: arrancar el daemon de aMule solo", "P2P: start the aMule daemon by itself"),
            Self::AmuleBoot => ("P2P: arrancar el daemon al encender la compu", "P2P: start the daemon when the computer starts"),
            Self::Keys => ("Atajos propios (se escriben en config.toml)", "Your own shortcuts (written in config.toml)"),
            Self::SyncYoutubeHistory => {
                ("Marcar como vistos en YouTube los videos terminados", "Mark finished videos watched on YouTube")
            }
            Self::AppLang => ("Idioma de la app (Ctrl+y + l)", "App language (Ctrl+y + l)"),
            Self::Icons => ("Íconos", "Icons"),
            Self::Theme => ("Tema de colores", "Colour theme"),
            Self::Border => ("Bordes de los paneles", "Panel borders"),
            Self::Thumbnails => ("Portadas de los videos (kitty, iTerm2, Sixel)", "Video thumbnails (kitty, iTerm2, Sixel)"),
            Self::Mouse => ("Mouse (para copiar texto: Shift)", "Mouse (to copy text: Shift)"),
            Self::Splash => ("Logo al abrir la app", "Logo when the app opens"),
            Self::FxStartup => ("Animación al abrir la app", "Animation when the app starts"),
            Self::FxPages => ("Animación al cambiar de página", "Animation when the page changes"),
            Self::FxDialogs => ("Animación de ayuda y preguntas", "Animation of help and questions"),
            Self::VideoDirs => ("Carpetas de videos", "Video folders"),
            Self::MusicDirs => ("Carpetas de música", "Music folders"),
            Self::DownloadDir => ("Carpeta de descargas", "Downloads folder"),
            Self::DiscoverTopics => ("Temas de Descubrir", "Discover topics"),
            Self::Proxy => ("Proxy HTTP", "HTTP proxy"),
            Self::Invidious => ("Buscar a través de Invidious", "Search through Invidious"),
            Self::SystemCheck => ("Revisar el sistema (mpv, yt-dlp…)", "Check the system (mpv, yt-dlp…)"),
            Self::HideWatched => {
                ("Ocultar los vistos en Inicio (v los muestra)", "Hide watched in Home (v shows them)")
            }
            Self::HideShorts => ("Ocultar los Shorts", "Hide Shorts"),
            Self::HideRelated => ("Ocultar los recomendados en el video", "Hide Up next on a video"),
            Self::HideComments => ("Ocultar los comentarios en el video", "Hide comments on a video"),
            Self::NotifyNew => ("Avisar de videos nuevos de mis canales", "Tell me about new videos from my channels"),
            Self::FavoritesFirst => ("Primero mis canales más vistos", "My most watched channels first"),
            Self::PreferCodec => ("Códec preferido", "Preferred codec"),
            Self::Results => ("Resultados por lista", "Results per list"),
            Self::SearchStart => ("Qué busca la tecla /", "What the / key searches"),
            Self::KeepHistory => ("Guardar mi historial en este equipo", "Keep my history on this computer"),
            Self::CheckUpdates => ("Buscar versiones nuevas (una vez por día)", "Look for new versions (once a day)"),
            Self::UpdateNow => ("Actualizar ahora", "Update now"),
            Self::AutoUpdate => ("Actualizar sola cuando haya una nueva", "Install new versions automatically"),
            Self::Rollback => ("Volver a la versión anterior", "Go back to the previous version"),
            Self::EditFile => ("Editar config.toml", "Edit config.toml"),
        };
        lang.pick(es, en)
    }
}

/// The pages the settings are split into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsGroup {
    Account,
    Playback,
    Lists,
    Look,
    Files,
    App,
}

impl SettingsGroup {
    pub const ALL: [Self; 6] = [Self::Account, Self::Playback, Self::Lists, Self::Look, Self::Files, Self::App];

    pub fn label(self, lang: Lang) -> &'static str {
        let (es, en) = match self {
            Self::Account => ("Cuenta de YouTube", "YouTube account"),
            Self::Playback => ("Reproducción", "Playback"),
            Self::Lists => ("Listas y búsqueda", "Lists and search"),
            Self::Look => ("Apariencia y teclado", "Look and keyboard"),
            Self::Files => ("Carpetas y red", "Folders and network"),
            Self::App => ("Actualizaciones y sistema", "Updates and system"),
        };
        lang.pick(es, en)
    }

    /// Its rows, in the order shown. Every setting is in exactly one group.
    pub fn settings(self) -> &'static [Setting] {
        use Setting::*;
        match self {
            Self::Account => &[Browser, ImportCookies, Refresh, Logout, SyncYoutubeHistory, KeepHistory],
            Self::Playback => &[
                Language, SubLang, Quality, VideoMode, FastPlayback, OneVideo, RestoreTabs, Autoplay, BackgroundAudio,
                SponsorBlock, Voice, PreferCodec,
            ],
            Self::Lists => &[HideWatched, HideShorts, HideRelated, HideComments, FavoritesFirst, NotifyNew, DiscoverTopics, Invidious, SearchStart, Results],
            Self::Look => &[AppLang, Theme, Icons, Border, TabsBar, Thumbnails, Mouse, Keys, Splash, FxStartup, FxPages, FxDialogs],
            Self::Files => &[VideoDirs, MusicDirs, DownloadDir, WholeTrash, AmuleDaemon, AmuleBoot, Proxy],
            Self::App => &[CheckUpdates, UpdateNow, AutoUpdate, Rollback, SystemCheck, EditFile],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Menu,
    List,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelRef {
    pub name: String,
    pub url: String,
}

/// Where a video search looks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    All,
    Mine,
    Channel(ChannelRef),
}

impl Scope {
    pub fn label(&self, lang: Lang) -> String {
        match self {
            Self::All => lang.pick("todo YouTube", "all of YouTube").into(),
            Self::Mine => lang.pick("mis canales", "my channels").into(),
            Self::Channel(c) => format!("{} {}", lang.pick("canal", "channel"), c.name),
        }
    }
}

/// What the text box is asking for.
/// One search of the Search page: what was asked, where, in what order, and what came back.
#[derive(Debug, Clone)]
pub struct SearchTab {
    pub query: String,
    pub kind: crate::amule::SearchKind,
    pub sort: crate::amule::ResultSort,
    pub found: Vec<crate::amule::SearchResult>,
}

impl Default for SearchTab {
    fn default() -> Self {
        Self { query: String::new(), kind: crate::amule::SearchKind::Global, sort: Default::default(), found: Vec::new() }
    }
}

/// The pages of the aMule section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmuleTab {
    Downloads,
    Done,
    Search,
    Servers,
    Settings,
}

/// What the "Settings" tab of aMule lists: address, networks, speeds, the two folders, connect, clear.
pub const AMULE_SETTING_ROWS: usize = 7;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prompt {
    /// The general search.
    Everything,
    Playlists,
    /// `channel` is the channel offered as a scope, when there is one.
    Videos {
        scope: Scope,
        channel: Option<ChannelRef>,
    },
    Channels,
    CookiesFile,
    DownloadDir,
    /// Comma-separated folders for local videos or music.
    MediaDirs(MediaKind),
    /// Comma-separated topics for "Descubrir".
    Topics,
    /// The HTTP proxy; empty takes it away.
    Proxy,
    /// The Invidious instance to search through; empty goes straight to YouTube.
    Invidious,
    /// Narrows a list of local files or downloads as I type.
    Filter,
    /// A word to look for in what the video says.
    Transcript,
    /// The name of a new group of channels.
    NewGroup,
    /// The folder these files go to.
    Move(Vec<PathBuf>),
    /// The new name of this file.
    Rename(PathBuf),
    /// The playlist these songs go to (made if new).
    AddToList(Vec<PathBuf>),
    /// An `ed2k://` link for aMule to download.
    AmuleLink,
    /// What to look for in the eD2k network.
    AmuleSearch,
    /// `ip:port` of an eD2k server to add.
    AmuleServer,
    /// The folder aMule puts finished downloads in.
    AmuleIncoming,
    /// The folder aMule keeps the parts of unfinished downloads in.
    AmuleTemp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListKind {
    Plain,
    /// "Ver después", kept in sync with `State::later`.
    Later,
    /// "Cola", kept in sync with `State::queue`.
    Queue,
    /// "Historial", kept in sync with `State::history`.
    History,
    /// "Descargas", kept in sync with `State::downloads`.
    Downloads,
    /// My music playlists (`.m3u` files).
    MusicLists,
    /// The songs of one of them: `x` takes one out of the list.
    MusicList(PathBuf),
    /// A channel's videos; `/` searches inside it.
    Channel(ChannelRef),
    /// The videos of one of my YouTube playlists, by id: `x` takes one out.
    MyPlaylist(String),
    /// "Mis canales": unsubscribing takes the channel out.
    MyChannels,
    /// Inicio, Descubrir, Suscripciones, Descubrir canales: videos already watched can be hidden.
    Feed,
    Settings,
}

/// Sizes offered for "Results per list" (channel pages, playlists…).
const RESULTS: [u32; 4] = [30, 60, 100, 200];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub title: String,
    pub items: Items,
    pub selected: usize,
    pub kind: ListKind,
    /// Token for the next page of a search.
    pub next: Option<String>,
    /// The request loading that page.
    pub more: Option<u64>,
    /// Feeds: every video, watched ones included (`items` may leave them out).
    pub all: Option<Vec<Video>>,
    /// "Mis recomendados": `t` switches between my channels and all of YouTube's.
    pub home: bool,
    /// Files and downloads: the whole list, while `items` shows what matches `filter`.
    pub source: Option<Items>,
    /// What the list is narrowed to (lowercase); empty when it shows everything.
    pub filter: String,
    /// Which page of a channel it is.
    pub channel_tab: ChannelTab,
    /// In which order YouTube gives that page (`o`).
    pub channel_order: ChannelOrder,
    /// How it was loaded: what `Ctrl+y r` asks again.
    origin: Option<Pending>,
    /// The group of channels a feed is narrowed to (`U`), with its channel ids.
    pub group: Option<(String, HashSet<String>)>,
    /// How its videos are ordered (`o`), and the ids in the order YouTube gave them.
    pub sort: VideoSort,
    rank: Vec<String>,
}

impl Listing {
    pub fn new(title: String, items: Items, kind: ListKind) -> Self {
        Self {
            group: None,
            sort: VideoSort::Original,
            rank: Vec::new(),
            channel_tab: ChannelTab::default(),
            channel_order: ChannelOrder::default(),
            origin: None,
            title,
            items,
            selected: 0,
            kind,
            next: None,
            more: None,
            all: None,
            home: false,
            source: None,
            filter: String::new(),
        }
    }
}

/// A proxy address as shown on screen: `user:password@host` without the password.
fn hide_password(proxy: &str) -> String {
    let Some((login, host)) = proxy.rsplit_once('@') else { return proxy.into() };
    let Some((scheme, login)) = login.split_once("://") else { return proxy.into() };
    match login.split_once(':') {
        Some((user, _)) => format!("{scheme}://{user}:***@{host}"),
        None => proxy.into(),
    }
}

/// The `folder` column of `file` once it lives at `to`: relative to the folder
/// it was scanned from when it still is below it, else just the folder's name.
fn folder_after(file: &LocalFile, to: &Path) -> String {
    let Some(parent) = to.parent() else { return String::new() };
    let depth = Path::new(&file.folder).components().count();
    let root = file.path.parent().filter(|p| p.ends_with(&file.folder)).and_then(|p| p.ancestors().nth(depth));
    match root.and_then(|root| parent.strip_prefix(root).ok()).filter(|rel| !rel.as_os_str().is_empty()) {
        Some(rel) => rel.display().to_string(),
        None => parent.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
    }
}

/// How narrow and how wide the menu and the preview panel can get.
/// A border the mouse can drag to resize a panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Divider {
    /// Between the menu and the page.
    Menu,
    /// Between a list and its preview panel.
    Preview,
}

pub const MENU_WIDTHS: std::ops::RangeInclusive<u16> = 16..=50;
pub const PREVIEW_WIDTHS: std::ops::RangeInclusive<u16> = 30..=100;

/// What the download menu (`D`) offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadQuality {
    /// The best picture up to this height (9999: the best there is).
    Up(u32),
    /// Sound only.
    Audio,
}

impl DownloadQuality {
    /// The choices of the menu, in the order of the keys `1`, `2`…
    pub const ALL: [DownloadQuality; 9] = [
        Self::Up(9999),
        Self::Up(2160),
        Self::Up(1440),
        Self::Up(1080),
        Self::Up(720),
        Self::Up(480),
        Self::Up(360),
        Self::Up(240),
        Self::Audio,
    ];

    /// The choices for a video whose best picture is `original` pixels high: that one or
    /// lower (the best there is, and sound, always); every one while it is not known.
    pub fn menu(original: Option<u32>) -> Vec<Self> {
        let fits = |q: &Self| match (q, original) {
            (Self::Up(height), Some(original)) if *height != 9999 => *height <= original,
            _ => true,
        };
        Self::ALL.into_iter().filter(fits).collect()
    }

    pub fn label(self, lang: Lang) -> String {
        match self {
            Self::Up(9999) => lang.pick("Lo mejor disponible", "Best available").into(),
            Self::Up(height) => format!("{height}p"),
            Self::Audio => lang.pick("Solo audio", "Audio only").into(),
        }
    }
}

/// A yes/no question before something hard to undo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirm {
    Unsubscribe {
        channel_id: String,
        name: String,
    },
    /// Local files to move to the trash.
    Trash(Vec<PathBuf>),
    /// Things in the system trash to delete for good; `what` says which.
    PurgeTrash { ids: Vec<String>, what: String, bytes: u64 },
    /// An aMule download taken out of the queue, with what it had downloaded.
    CancelAmule { hash: [u8; 16], name: String },
    /// A music playlist, deleted (its songs stay).
    DeleteMusicList { path: PathBuf, name: String },
    /// Quitting stops this many downloads.
    Quit(usize),
    /// One of my YouTube playlists, deleted for good.
    DeletePlaylist {
        id: String,
        title: String,
    },
    /// A summary of a video, to read; any key closes it.
    Summary {
        title: String,
        text: String,
    },
    /// Pick how to download this video (number keys).
    DownloadAs(Video),
    /// Take a video out of one of my playlists.
    RemoveFromPlaylist {
        playlist: String,
        video: String,
        title: String,
    },
}

/// The right-click menu: what can be done with what is under the pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextMenu {
    /// The cell clicked: the menu opens there.
    pub at: (u16, u16),
    pub items: Vec<MenuItem>,
    pub selected: usize,
}

/// One line of the right-click menu: what it says, its key, what it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    pub label: std::borrow::Cow<'static, str>,
    pub key: &'static str,
    pub action: Action,
}

/// Where a menu opened from the keyboard goes.
const MENU_AT: (u16, u16) = (30, 3);

/// A value written to `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingValue {
    Text(String),
    Number(i64),
    Bool(bool),
    List(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Prefix,
    CancelPrefix,
    ToggleSidebar,
    ToggleHelp,
    Up,
    Down,
    Enter,
    Back,
    /// `←` / `→`: the previous or next sub-tab.
    SubTab(isize),
    /// Search videos from anywhere (`/`, `C-y /`).
    FocusSearch,
    /// Next search scope (Tab in the search box).
    CycleScope,
    Input(char),
    Paste(String),
    Backspace,
    /// A list requested with `Effect::Load` / `Effect::ScanBrowsers` arrived.
    Loaded(u64, Result<Items, String>),
    /// A page requested with `Effect::Search`: a new list, or more of one.
    Page(u64, Result<SearchPage, String>),
    /// A page of my YouTube history requested with `Effect::YoutubeHistory`.
    YoutubeHistory(u64, Result<HistoryPage, String>),
    /// Cached channel ids, read at startup.
    SubsLoaded(HashSet<String>),
    LocalChannelsLoaded(Vec<Channel>),
    /// When each browser profile last wrote its cookies, by spec (the browser picker).
    BrowsersUsed(HashMap<String, i64>),
    /// The watch page of a tab's video arrived.
    Watched(TabId, Result<Watch, String>),
    /// Details fetched ahead for a video, before any tab plays it.
    Prefetched {
        video: String,
        watch: Result<Watch, String>,
        segments: Vec<Segment>,
    },
    /// The login was (re)read. `cookies` is for the runtime; `subs` are my channels.
    SessionReady {
        generation: u64,
        cookies: Option<PathBuf>,
        subs: Result<HashSet<String>, String>,
    },
    /// Subscription reads can refresh the channel list without replacing the login.
    SubscriptionsRefreshed {
        generation: u64,
        subs: Result<HashSet<String>, String>,
    },
    /// A `cookies.txt` was validated and copied; carries its new path.
    CookiesImported(Result<String, String>),
    /// `config.toml` was edited outside the app.
    ConfigReloaded(Result<Box<Config>, String>),
    ToggleLater,
    /// Adds the video to the queue, or takes it out.
    ToggleQueue,
    /// Save the video to YouTube's own Watch later.
    YoutubeLater,
    PlaylistEdited { playlist: String, video: String, title: String, added: bool, result: Result<(), String> },
    ToggleSubscription,
    /// Answer to "¿Desuscribirte?".
    Confirm(bool),
    SubscriptionDone {
        channel_id: String,
        name: String,
        result: Result<bool, String>,
    },
    /// Like or dislike the selected video; the same again takes it back.
    Rate(Rating),
    Rated {
        video: String,
        title: String,
        rating: Rating,
        result: Result<(), String>,
    },
    /// A playlist deleted on YouTube, or why not.
    PlaylistDeleted {
        id: String,
        title: String,
        result: Result<(), String>,
    },
    Download,
    /// `D`: choose the quality of the download first.
    DownloadAs,
    /// A number key in the download menu.
    Choose(u8),
    /// How a download is going.
    DownloadProgress {
        id: u64,
        permille: u16,
        speed: String,
        eta: String,
    },
    /// A download ended: the file, or why not.
    Downloaded {
        id: u64,
        result: Result<PathBuf, String>,
    },
    /// Play the selected video as sound only; in its tab, switch between sound and video.
    Listen,
    OpenChannel,
    Status(String),
    NextTab,
    PrevTab,
    /// 0 is Inicio, n is the n-th video tab.
    GoTab(usize),
    CloseTab,
    /// The player went away on its own (window closed, video ended, failed to start).
    /// `finished` is true when the video played to the end.
    PlayerClosed(TabId, Option<String>, bool),
    /// MPV reached EOF for the outgoing video, with the write permission it started with.
    PlaybackCompleted {
        video: String,
        generation: u64,
    },
    /// A finished-video history attempt ended. A successful process exit is unverified.
    HistorySyncDone {
        failed: bool,
    },
    /// streamlink's answer for a live stream: the address to play, or `None` to use yt-dlp.
    LiveSource(TabId, Option<String>),
    /// Fast playback's answer: the streams of this playback, or `None` to use yt-dlp.
    FastSource(TabId, Playback, Option<Direct>),
    /// The player of a YouTube video stopped here (seconds), to resume it later.
    Stopped {
        video: String,
        position: Option<u32>,
        duration: Option<u32>,
    },
    TogglePause,
    Seek(i32),
    /// Jump to this second (a click on the progress bar).
    SeekTo(u32),
    /// Previous / next chapter.
    Chapter(i32),
    /// The SponsorBlock segments of a tab's video arrived.
    SegmentsLoaded(TabId, Vec<Segment>),
    /// A tab's video reached this segment: jump over it.
    SkipSegment(TabId, usize),
    /// A tab's video plays in another language than the configured voice:
    /// translate it.
    AutoVoice(TabId),
    /// The newest videos of my channels, checked in the background.
    SubsPolled(Result<Vec<Video>, String>),
    /// What a video weighs (and lasts), asked to yt-dlp in the background.
    Sized(String, Result<Size, String>),
    /// How high the best picture of a video goes (its id, pixels), for the download menu.
    Original(String, Result<u32, String>),
    /// The top comments of a tab's video arrived.
    CommentsLoaded(TabId, Result<Vec<Comment>, String>),
    /// Move through the comments of the active tab by this many.
    ScrollComments(i32),
    Volume(i32),
    ToggleMute,
    CycleSubtitles,
    /// `Ctrl+y r`: reload the video, or the list, wherever I am.
    Reload,
    /// The player panel's buttons: pause or resume, previous, next, stop, volume, a second to seek to.
    MusicPause,
    MusicPrev,
    MusicNext,
    MusicStop,
    MusicVolume(i32),
    MusicSeek(u32),
    /// `p`: the marked songs (or the selected one) go to a playlist.
    AddToList,
    /// A music playlist changed: what to say, or why not.
    MusicListChanged(Result<String, String>),
    /// The playlists there are (name, songs), for the prompt that adds to one.
    MusicListNames(Vec<(String, usize)>),
    /// `↑` `↓` in the prompt that adds to a playlist: the list before or after.
    PromptStep(i32),
    /// `E` in the trash: delete everything in it for good (asks first).
    EmptyTrash,
    /// Something was restored or purged from the trash: what to say, or why not.
    TrashChanged(Result<String, String>),
    /// `n` in the aMule list: asks for an `ed2k://` link.
    AddEd2kLink,
    /// A pause, resume, cancel or new link was done (or failed); the list is read again.
    AmuleChanged(Result<String, String>),
    /// The queue read again in the background, for the list on screen.
    AmulePolled(Result<Vec<crate::amule::Download>, String>),
    /// What a search of the eD2k network found.
    AmuleSearched(Result<Vec<crate::amule::SearchResult>, String>),
    /// What the Settings tab of aMule shows, read again.
    AmuleOverview(Result<crate::amule::Overview, String>),
    /// The servers read again in the background, for the list on screen.
    AmuleServersRead(Result<(Vec<crate::amule::Server>, Option<String>), String>),
    /// `R` in the servers: download the list again.
    UpdateAmuleServers,
    /// `[` `]` in Search: the previous or next search.
    AmuleSearchTab(i32),
    /// A click on a little search tab.
    AmuleSearchTabTo(usize),
    /// "Edit search": the box with what was asked, to ask it again in the same tab.
    AmuleEditSearch,
    /// How to get aMule going, or nothing once it answers.
    AmuleHelp(Vec<String>),
    /// The daemon was set to start with the computer (or not): what to say, or why not.
    AmuleBootDone { enable: bool, result: Result<String, String> },
    /// The step of the guide was tried: turned on, already on, or why not.
    AmuleSetupDone(Result<crate::amule::Setup, String>),
    /// Where a finished download is (asked to play it).
    AmuleFile(Result<PathBuf, String>),
    /// `t` in the aMule search: eD2k server, all servers or Kad.
    CycleAmuleKind,
    NextTrack,
    PrevTrack,
    /// Next language mode (subtitles → original → dubbed) for this and later videos.
    CycleLanguage,
    /// Next subtitle / dubbing language (es → en → pt …) for this and later videos.
    /// `o`: the list of subtitle / dubbing languages (and, on a video, the modes).
    LanguageMenu,
    /// The chapters the author listed in the description, to jump to one.
    ChaptersMenu,
    /// Marks the start of a clip, then its end, and downloads that part.
    ClipMark,
    /// Where the player is, for the clip being marked.
    ClipPoint(TabId, Option<u32>),
    /// Copy the link of the video at this moment.
    CopyLink,
    /// A menu of my groups, to put the channel in or take it out of one.
    GroupMenu,
    ToggleGroup(String),
    NewGroup,
    /// Narrow a feed to one of my groups, then the next, then all again.
    CycleGroup,
    /// A summary of the video from its subtitles, written by the model in `[ai]`.
    Summarize,
    SummaryReady(TabId, Result<String, String>),
    /// Search what is said in the video.
    TranscriptSearch,
    /// The subtitles of a tab's video, as lines with their second.
    TranscriptLoaded(TabId, Result<Vec<(u32, String)>, String>),
    /// `M`: what the right-click menu offers, from the keyboard.
    OptionsMenu,
    SetSubLang(&'static str),
    SetLanguage(Language),
    /// Show or hide "Up next" and the comments on a video's page.
    ToggleRelated,
    ToggleComments,
    /// Make the menu, or the preview panel, wider (positive) or narrower.
    ResizeMenu(i16),
    /// The mouse took hold of a border.
    StartDrag(Divider),
    /// The dragged border is now here: this wide (not saved until it lets go).
    SetWidth(Divider, u16),
    /// The mouse let go: keep the widths.
    EndDrag,
    ResizePreview(i16),
    /// A new version was installed (its number), or why not.
    SelfUpdated(Result<String, String>),
    RolledBack(Result<(), String>),
    /// Voice translation of the video (vot-cli): off → English → Russian → off.
    CycleVoice,
    /// vot-cli's answer for a tab: the address of the translated voice, or why not.
    Translated(TabId, &'static str, Result<String, String>),
    /// Next maximum height (360p → 480p → …) for this and later videos.
    CycleQuality,
    /// Next preferred video codec (H.264 → VP9 → AV1 → any) for this and later videos.
    CycleCodec,
    /// Jump to the section menu from anywhere.
    FocusMenu,
    /// Switch the interface between Spanish and English.
    ToggleUiLang,
    /// Switch focus between the menu and the list.
    ToggleFocus,
    /// `Tab` in a video: its related list, then the menu.
    NextFocus,
    /// First start without a login: offer the browsers found.
    AskBrowser,
    /// What the system has (mpv, yt-dlp…), with its package manager.
    SystemChecked(Manager, Vec<Check>),
    /// Ids of watched videos: my YouTube history, or the local one at start.
    HistoryLoaded(HashSet<String>),
    /// Feeds: show / hide the videos already watched.
    ToggleWatched,
    /// "Mis recomendados": only my channels, or everything YouTube recommends.
    ToggleHomeAll,
    /// Local files: sort by folder, name or size (largest first).
    CycleSort,
    /// GitHub has a newer version (and how to get it here).
    UpdateFound(Update),
    /// Mark / unmark the selected local file and go to the next one.
    ToggleMark,
    /// Ask where to move the marked files (or the selected one).
    MoveFiles,
    /// Ask for a new name for the selected file.
    Rename,
    /// Files moved or renamed (and the reason it stopped, if it did).
    Relocated(Outcome),
    /// Ask to move the marked files (or the selected one) to the trash.
    Trash,
    /// The files went to the trash (or the reason they did not).
    Trashed(Result<Vec<PathBuf>, String>),
    /// Open this section of the menu (a click on it).
    OpenSection(usize),
    /// Select this row of the list (a click on it).
    Select(usize),
    /// Move the list selection by this many rows (the mouse wheel).
    Scroll(isize),
    /// Right click at this cell: the options of what was there. `row`: a row
    /// of a list was clicked (else the video of the tab).
    ContextMenu {
        x: u16,
        y: u16,
        row: bool,
    },
    /// Do this line of the right-click menu.
    MenuPick(usize),
    /// The opening logo goes away (a key, a click or its time).
    EndSplash,
    /// The video fills the whole terminal (or screen, in window mode).
    ToggleFullscreen,
    Quit,
}

/// Side effects requested by `update`, performed by the runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Look for mpv, yt-dlp and the optional helpers.
    CheckSystem,
    /// Fetch my YouTube watch history (to hide what I watched).
    LoadHistory,
    SyncYoutubeHistory {
        video: String,
        generation: u64,
    },
    /// A page of my YouTube watch history, for "Historial": the first, or the next one.
    YoutubeHistory {
        id: u64,
        next: Option<String>,
    },
    /// Remember a video as watched.
    SaveWatched(String),
    /// Move these files to the system trash.
    Trash(Vec<PathBuf>),
    /// Move these files into a folder (`~/` and relative paths allowed).
    MoveFiles {
        files: Vec<PathBuf>,
        dir: String,
    },
    /// Give this file another name.
    RenameFile {
        from: PathBuf,
        name: String,
    },
    /// Fetch the top comments of a tab's video.
    Comments {
        tab: TabId,
        token: String,
    },
    /// Ask the language model for a summary of a tab's video.
    /// Write an AI summary to `<video title>.md` in the download folder.
    SaveSummary {
        title: String,
        text: String,
    },
    Summarize {
        tab: TabId,
        title: String,
        transcript: String,
        ai: crate::config::AiConfig,
        language: &'static str,
    },
    /// Fetch what is said in a tab's video, from its subtitles.
    Transcript {
        tab: TabId,
        video: String,
        langs: Vec<String>,
    },
    /// Fetch the SponsorBlock segments of a tab's video.
    Segments {
        tab: TabId,
        video: String,
    },
    /// Fetch the details and related videos of a tab's video.
    Watch {
        tab: TabId,
        video: String,
    },
    Load {
        id: u64,
        source: Source,
        limit: u32,
    },
    /// The names of my music playlists, to offer when adding songs to one.
    MusicListNames,
    /// My music playlists.
    ListMusicLists {
        id: u64,
    },
    /// The songs of one playlist.
    ReadMusicList {
        id: u64,
        path: PathBuf,
    },
    AddToMusicList {
        name: String,
        files: Vec<PathBuf>,
    },
    RemoveFromMusicList {
        path: PathBuf,
        file: PathBuf,
    },
    DeleteMusicList(PathBuf),
    /// Read what the system trash holds.
    ListTrash {
        id: u64,
    },
    /// Put these (by the system's id) back where they were.
    RestoreTrash(Vec<String>),
    /// Delete these from the trash for good.
    PurgeTrash(Vec<String>),
    /// Read aMule's download queue.
    ListAmule { id: u64 },
    /// Read the servers the daemon knows.
    ListAmuleServers { id: u64 },
    ListAmuleDone { id: u64 },
    /// The same, quietly, for the list on screen.
    ReadAmuleServers,
    /// Connect to a server, remove one, add one or update the list.
    AmuleServerOp(crate::amule::ServerOp),
    /// Read it again for the list on screen, quietly.
    PollAmule,
    /// Pause, resume or cancel these downloads (by hash).
    AmuleDo { op: crate::amule::Op, hashes: Vec<[u8; 16]> },
    /// Hand aMule an `ed2k://` link.
    AmuleAdd(String),
    /// Look for this in the eD2k network.
    AmuleSearch { text: String, kind: crate::amule::SearchKind },
    /// Download a file a search found.
    AmuleGet([u8; 16]),
    /// Read what the Settings tab shows.
    AmuleOverview,
    /// Send the folders of `config.toml` to aMule now.
    AmuleFolders,
    /// Connect aMule to its networks, or disconnect it.
    AmuleNetworks(bool),
    /// Take the finished downloads off aMule's list.
    AmuleClear,
    /// Find a finished download on disk, to play it.
    AmulePlay(String),
    /// Set the daemon up and start it (the step of the guide).
    AmuleSetup,
    /// Start the daemon with the computer, or stop doing it.
    AmuleBoot(bool),
    ScanBrowsers {
        id: u64,
    },
    /// One page of a video search; `next` continues an earlier one.
    Search {
        id: u64,
        query: String,
        next: Option<String>,
    },
    /// List local media from the configured folders.
    ScanMedia {
        id: u64,
        kind: MediaKind,
    },
    /// (Re)read the login described by `config.session`.
    StartSession {
        force: bool,
    },
    SaveSetting {
        table: &'static str,
        key: &'static str,
        value: SettingValue,
    },
    ImportCookies(String),
    EditConfig,
    SaveLater(Vec<Video>),
    SaveHistory(Vec<HistoryEntry>),
    SaveSubs(HashSet<String>),
    SaveLocalChannels(Vec<Channel>),
    SaveGroups(std::collections::BTreeMap<String, Vec<String>>),
    /// Read my channels again with the current login (no browser).
    LoadSubs,
    Subscribe {
        channel_id: String,
        name: String,
        subscribe: bool,
    },
    DeletePlaylist {
        id: String,
        title: String,
    },
    /// Add a video to one of my playlists, or take it out.
    EditPlaylist {
        playlist: String,
        video: String,
        title: String,
        add: bool,
    },
    Rate {
        video: String,
        title: String,
        rating: Rating,
    },
    /// Ask yt-dlp how high the best picture of this video goes (`Action::Original`).
    OriginalHeight(Video),
    Download {
        id: u64,
        video: Video,
        /// Only this part, from second to second.
        clip: Option<(u32, u32)>,
        /// What was chosen in the download menu; `None`: the playback quality.
        quality: Option<DownloadQuality>,
    },
    /// Ask the player where it is, for a clip (`Action::ClipPoint`).
    ClipPoint(TabId),
    /// Copy the link of the video at the second it is at.
    CopyLink(TabId),
    /// Copy a link (or any text) as it is.
    CopyText(String),
    /// Stop a running download.
    CancelDownload(u64),
    /// A desktop notification (best effort).
    Notify(String),
    SaveDownloads(Vec<Download>),
    Open(TabId, Playback),
    /// Start the player as given, without looking for a better source (a live
    /// stream already went through streamlink, or streamlink was no help).
    OpenDirect(TabId, Playback),
    /// Download and install this version over the running one.
    SelfUpdate(String),
    /// Put back the version the last update replaced.
    Rollback,
    /// Start the player with what fast playback found (`None`: through yt-dlp).
    OpenFast(TabId, Playback, Option<Direct>),
    /// Restart a tab's player with a changed playback, at the second it was at.
    Reopen(TabId, Playback),
    Close(TabId),
    Command(TabId, PlayerCommand),
    /// Ask vot-cli for the translated voice of a video (`lang` is `en` or `ru`).
    Translate { tab: TabId, url: String, lang: &'static str },
    /// Mix the translated voice at that address over the video, or take it off.
    Voice(TabId, Option<String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerCommand {
    TogglePause,
    Seek(i32),
    SeekTo(u32),
    Chapter(i32),
    Volume(i32),
    ToggleMute,
    CycleSubtitles,
    NextTrack,
    PrevTrack,
    /// Reload the video with other audio / subtitles, at the same second.
    Language(Language),
    /// Same, with another subtitle / dubbing language code.
    SubLang(&'static str),
    /// Same, with another maximum height.
    Quality(u32),
    /// Same, with another preferred codec.
    Codec(&'static str),
    /// Only meaningful for the mpv window.
    Fullscreen(bool),
}

/// What a tab plays.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Playback {
    pub title: String,
    /// Channel or folder.
    pub subtitle: String,
    /// The YouTube video, which enables `l`/`s`/`d`/`c`; `None` for local files.
    pub video: Option<Video>,
    /// URLs or paths, played in order.
    pub queue: Vec<String>,
    /// Music: no video output, `.`/`,` move through the queue.
    pub audio_only: bool,
    /// Second to start at (resuming).
    #[serde(skip)]
    pub start: Option<u32>,
}

impl Playback {
    pub fn youtube(video: Video) -> Self {
        Self {
            title: video.title.clone(),
            subtitle: video.channel.clone(),
            queue: vec![video.url()],
            video: Some(video),
            audio_only: false,
            start: None,
        }
    }

    /// `files[start]` and, for music, everything after it.
    pub fn local(files: &[LocalFile], start: usize, kind: MediaKind) -> Option<Self> {
        let first = files.get(start)?;
        let queue = match kind {
            MediaKind::Video => vec![first.path.display().to_string()],
            MediaKind::Music => files[start..].iter().map(|f| f.path.display().to_string()).collect(),
        };
        Some(Self {
            title: first.name.clone(),
            subtitle: first.folder.clone(),
            video: None,
            queue,
            audio_only: kind == MediaKind::Music,
            start: None,
        })
    }
}

/// Details fetched ahead for the selected video, consumed when it is played
/// so its tab shows up next and skips without another round trip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prefetched {
    pub video: String,
    pub watch: Option<Watch>,
    pub segments: Vec<Segment>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    pub id: TabId,
    pub playback: Playback,
    /// Details and "up next" of its YouTube video, once fetched.
    pub watch: Option<Watch>,
    /// Selected row of `watch.related`.
    pub related: usize,
    /// The keys move in the related list instead of driving the player.
    pub on_related: bool,
    /// SponsorBlock segments of its video, and those already skipped.
    pub segments: Vec<Segment>,
    pub skipped: HashSet<usize>,
    /// Top comments of its video, once fetched; the first one shown.
    pub comments: Option<Vec<Comment>>,
    pub comments_from: usize,
    /// Its player is gone, but the details and "up next" stay; Enter plays again.
    pub ended: bool,
    /// The last attempt failed. Keep Enter on this video for a manual retry.
    pub playback_failed: bool,
    /// Language of the translated voice playing over it.
    pub voice: Option<&'static str>,
    /// What is said in it, once asked for (`F`), and whether it is being fetched.
    pub transcript: Option<Vec<(u32, String)>>,
    pub transcribing: bool,
    /// A summary is wanted as soon as the subtitles arrive.
    pub summarize_after: bool,
    /// The model is writing one.
    pub summarizing: bool,
    /// The second a clip starts at, once marked.
    pub clip_start: Option<u32>,
    /// vot-cli is working on one.
    pub translating: bool,
    /// The automatic translation was already tried (or declined with `T`).
    pub voice_tried: bool,
    /// Back from the last run, its details not asked for yet.
    restored: bool,
}

impl Tab {
    fn new(id: TabId, playback: Playback) -> Self {
        Self {
            id,
            playback,
            watch: None,
            related: 0,
            on_related: false,
            segments: Vec::new(),
            skipped: HashSet::new(),
            comments: None,
            comments_from: 0,
            ended: false,
            playback_failed: false,
            voice: None,
            transcript: None,
            transcribing: false,
            summarize_after: false,
            summarizing: false,
            clip_start: None,
            translating: false,
            voice_tried: false,
            restored: false,
        }
    }

    pub fn related_videos(&self) -> &[Video] {
        self.watch.as_ref().map_or(&[], |w| &w.related)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filter {
    None,
    /// Keep only videos from my channels.
    Mine,
    /// Drop videos from my channels ("Descubrir", "Descubrir canales").
    NotMine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Pending {
    id: u64,
    /// What was asked for, to ask again (`Ctrl+y r`).
    effect: Option<Effect>,
    title: String,
    filter: Filter,
    push: bool,
    kind: ListKind,
    /// My favorite channels go first (Suscripciones, Mis canales).
    favorites_first: bool,
    /// "Mis recomendados".
    home: bool,
    /// Another page of the channel on screen: it takes that one's place.
    tab: Option<ChannelTab>,
    /// The order of that page (`o`).
    order: ChannelOrder,
    /// A playlist is shown whole, even with "Hide Shorts" on.
    keep_shorts: bool,
}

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
                self.query.push(c);
                self.narrow();
            }
            Action::Paste(text) if self.prompt.is_some() => {
                self.query.extend(text.chars().filter(|c| !c.is_control()));
                self.narrow();
            }
            Action::Paste(_) => {}
            Action::Backspace => {
                self.query.pop();
                self.narrow();
            }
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
