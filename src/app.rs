//! Application state and the pure `update` function.
//!
//! Tab 0 is always "Inicio": the section menu plus a stack of lists (opening
//! a channel pushes its videos, `Esc` pops back). Tabs 1.. are open videos,
//! each backed by its own player. The live configuration lives here too, so
//! the settings screen is just state changes plus `SaveSetting` effects.

mod listing;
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
    ConfigReloaded(Result<Config, String>),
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

    /// The finished downloads of earlier sessions.
    pub fn set_downloads(&mut self, downloads: Vec<Download>) {
        self.next_download = downloads.iter().map(|d| d.id + 1).max().unwrap_or(0);
        self.downloads = downloads;
    }

    /// Downloads still running.
    pub fn downloading(&self) -> usize {
        self.downloads.iter().filter(|d| matches!(d.state, DownloadState::Running { .. })).count()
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

    /// The first look at a restored tab asks for its details.
    fn wake_tab(&mut self) -> Vec<Effect> {
        let sponsorblock = self.config.player.sponsorblock;
        let Some(tab) = self.active_tab_mut().filter(|t| t.restored) else { return Vec::new() };
        tab.restored = false;
        let id = tab.id;
        let Some(video) = tab.playback.video.as_ref().map(|v| v.id.clone()) else { return Vec::new() };
        let mut effects = vec![Effect::Watch { tab: id, video: video.clone() }];
        if sponsorblock {
            effects.push(Effect::Segments { tab: id, video });
        }
        effects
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

    /// Current value of a setting, for the settings screen.
    pub fn setting_value(&self, setting: Setting) -> String {
        let player = &self.config.player;
        let lang = self.lang();
        match setting {
            Setting::Browser | Setting::Logout => self.session_label(),
            Setting::ImportCookies | Setting::Refresh | Setting::EditFile => String::new(),
            Setting::Language => {
                let mode = language_label(player.language, lang);
                match player.language {
                    Language::Original => mode.into(),
                    _ => format!("{mode} · {}", language_name(&player.sub_lang, lang)),
                }
            }
            Setting::SubLang => language_name(&player.sub_lang, lang),
            Setting::Quality => quality_label(player.max_height, lang),
            Setting::FastPlayback => {
                let (es, en) = on_off(player.fast);
                self.tr(es, en).into()
            }
            Setting::VideoMode => match player.mode {
                PlayerMode::Auto => self.tr("automático (integrado en kitty)", "automatic (embedded in kitty)").into(),
                PlayerMode::Embedded => self.tr("integrado", "embedded").into(),
                PlayerMode::Window => self.tr("ventana aparte", "separate window").into(),
                PlayerMode::Overlay => {
                    self.tr("superpuesto: ventana sobre la app (X11)", "overlay: a window over the app (X11)").into()
                }
            },
            Setting::BackgroundAudio => {
                if player.background_audio {
                    self.tr("sigue sonando", "keeps playing").into()
                } else {
                    self.tr("se pausa", "pauses").into()
                }
            }
            Setting::SponsorBlock => {
                let (es, en) = on_off(player.sponsorblock);
                self.tr(es, en).into()
            }
            Setting::Voice => match player.voice.as_str() {
                "" => self.tr("no (con T a mano)", "no (with T by hand)").into(),
                code => voice_name(code, lang).into(),
            },
            Setting::RestoreTabs => {
                let (es, en) = on_off(self.config.ui.restore_tabs);
                self.tr(es, en).into()
            }
            Setting::TabsBar => {
                let (es, en) = on_off(self.config.ui.tabs_bar);
                self.tr(es, en).into()
            }
            Setting::WholeTrash => {
                let (es, en) = on_off(self.config.ui.whole_trash);
                self.tr(es, en).into()
            }
            Setting::AmuleDaemon => {
                let (es, en) = on_off(self.config.amule.start_daemon);
                self.tr(es, en).into()
            }
            Setting::AmuleBoot => {
                let (es, en) = on_off(self.config.amule.boot);
                self.tr(es, en).into()
            }
            Setting::OneVideo => {
                let (es, en) = on_off(player.one_video);
                self.tr(es, en).into()
            }
            Setting::Keys => match self.config.keys.len() {
                0 => self.tr("ninguno", "none").into(),
                n => n.to_string(),
            },
            Setting::Autoplay => {
                let (es, en) = on_off(player.autoplay);
                self.tr(es, en).into()
            }
            Setting::SyncYoutubeHistory => {
                let (es, en) = on_off(player.sync_youtube_history);
                self.tr(es, en).into()
            }
            Setting::AppLang => lang.name().into(),
            Setting::Icons => self.config.ui.icons.as_str().into(),
            Setting::Theme => self.config.ui.theme.name().into(),
            Setting::Border => match self.config.ui.border {
                Border::Rounded => self.tr("redondeados", "rounded"),
                Border::Plain => self.tr("rectos", "plain"),
                Border::Double => self.tr("dobles", "double"),
                Border::Thick => self.tr("gruesos", "thick"),
            }
            .into(),
            Setting::Thumbnails => {
                let (es, en) = on_off(self.config.ui.thumbnails);
                self.tr(es, en).into()
            }
            Setting::Mouse => {
                let (es, en) = on_off(self.config.ui.mouse);
                self.tr(es, en).into()
            }
            Setting::Splash => {
                let (es, en) = on_off(self.config.ui.splash);
                self.tr(es, en).into()
            }
            Setting::UpdateNow => match &self.update {
                Some(update) => format!("{} {}", self.tr("hay la", "new:"), update.version),
                None => env!("CARGO_PKG_VERSION").into(),
            },
            Setting::AutoUpdate => {
                let (es, en) = on_off(self.config.ui.auto_update);
                self.tr(es, en).into()
            }
            Setting::Rollback => String::new(),
            Setting::CheckUpdates => {
                let (es, en) = on_off(self.config.ui.check_updates);
                self.tr(es, en).into()
            }
            Setting::SystemCheck => match &self.system {
                None => String::new(),
                Some((_, checks)) if checks.iter().any(|c| c.tool.required() && !c.ok()) => {
                    self.tr("falta algo necesario", "something needed is missing").into()
                }
                Some((_, checks)) if checks.iter().all(Check::ok) => self.tr("todo instalado", "all installed").into(),
                Some(_) => self.tr("lo necesario está", "the essentials are there").into(),
            },
            Setting::HideWatched => {
                let (es, en) = on_off(self.config.ui.hide_watched);
                self.tr(es, en).into()
            }
            Setting::HideRelated => {
                let (es, en) = on_off(self.config.ui.hide_related);
                self.tr(es, en).into()
            }
            Setting::HideComments => {
                let (es, en) = on_off(self.config.ui.comments_hidden());
                self.tr(es, en).into()
            }
            Setting::HideShorts => {
                let (es, en) = on_off(self.config.ui.hide_shorts);
                self.tr(es, en).into()
            }
            Setting::NotifyNew => {
                let (es, en) = on_off(self.config.ui.notify_new);
                self.tr(es, en).into()
            }
            Setting::FavoritesFirst => {
                let (es, en) = on_off(self.config.ui.favorites_first);
                self.tr(es, en).into()
            }
            Setting::Results => self.config.search.results.to_string(),
            Setting::PreferCodec => codec_name(&player.prefer_codec, lang).into(),
            Setting::SearchStart => match self.search_start() {
                SearchStart::All => self.tr("todo", "everything"),
                SearchStart::Videos => self.tr("videos", "videos"),
                SearchStart::Channels => self.tr("canales", "channels"),
                SearchStart::Playlists => self.tr("listas", "playlists"),
            }
            .into(),
            Setting::KeepHistory => {
                let (es, en) = on_off(self.config.ui.keep_history);
                self.tr(es, en).into()
            }
            Setting::FxStartup | Setting::FxPages | Setting::FxDialogs => {
                let mut effects = self.config.effects.clone();
                let on = effect_flag(&mut effects, setting).is_some_and(|(_, on)| *on);
                let (es, en) = on_off(on);
                self.tr(es, en).into()
            }
            Setting::VideoDirs => dirs_label(&self.config.media.video_dirs, "~/Videos", lang),
            Setting::MusicDirs => dirs_label(&self.config.media.music_dirs, "~/Música", lang),
            Setting::DownloadDir => match self.config.download.dir.as_str() {
                "" => "~/Videos".into(),
                dir => dir.into(),
            },
            Setting::DiscoverTopics => match self.config.search.topics.as_slice() {
                [] => self.tr("ninguno", "none").into(),
                topics => topics.join(", "),
            },
            Setting::Invidious => match self.config.search.invidious.as_str() {
                "" => self.tr("no", "off").into(),
                instance => instance.into(),
            },
            Setting::Proxy => match self.config.network.proxy.trim() {
                "" => self.tr("ninguno", "none").into(),
                proxy => hide_password(proxy),
            },
        }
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
                self.config = config;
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
                if error.is_none() && finished && (self.config.player.autoplay || !self.queue.is_empty()) {
                    if let Some(effects) = self.autoplay(id) {
                        return effects;
                    }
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

    fn move_selection(&mut self, delta: isize) -> Vec<Effect> {
        let step = |value: usize, len: usize| value.saturating_add_signed(delta).min(len.saturating_sub(1));
        if self.on_related() {
            if let Some(tab) = self.active_tab_mut() {
                tab.related = step(tab.related, tab.related_videos().len());
            }
            return Vec::new();
        }
        match self.focus {
            // One step past an end goes round to the other end; jumps stop there.
            Focus::Menu => {
                let hub = Section::ALL[self.menu].hub().unwrap_or(Hub::Home);
                let at = Hub::ALL.iter().position(|h| *h == hub).unwrap_or(0);
                let next = if delta.abs() == 1 {
                    (at as isize + delta).rem_euclid(Hub::ALL.len() as isize) as usize
                } else {
                    step(at, Hub::ALL.len())
                };
                self.menu = self.entry(Hub::ALL[next]).index();
            }
            Focus::List => {
                if let Some(l) = self.stack.last_mut() {
                    l.selected = step(l.selected, l.items.len());
                }
                return self.more_if_near_the_end();
            }
        }
        Vec::new()
    }

    /// Asks for the next page of a search before the selection reaches its end.
    fn more_if_near_the_end(&mut self) -> Vec<Effect> {
        let id = self.next_request;
        let Some(listing) = self.stack.last_mut() else { return Vec::new() };
        if listing.more.is_some() || listing.selected + PREFETCH_ROWS < listing.items.len() {
            return Vec::new();
        }
        let Some(next) = listing.next.clone() else { return Vec::new() };
        listing.more = Some(id);
        self.next_request += 1;
        if listing.kind == ListKind::History {
            return vec![Effect::YoutubeHistory { id, next: Some(next) }];
        }
        vec![Effect::Search { id, query: String::new(), next: Some(next) }]
    }

    fn enter(&mut self) -> Vec<Effect> {
        if let Some(prompt) = self.prompt.clone() {
            return self.submit(prompt);
        }
        if self.on_related() {
            let video = self.active_tab().and_then(|t| t.related_videos().get(t.related)).cloned();
            return video.map(|v| self.play(Playback::youtube(v))).unwrap_or_default();
        }
        if self.active_tab().is_some() {
            return self.replay();
        }
        if self.focus == Focus::Menu {
            return self.open_section(Section::ALL[self.menu]);
        }
        let Some(listing) = self.stack.last() else { return Vec::new() };
        let selected = listing.selected;
        match &listing.items {
            Items::Videos(videos) => match videos.get(selected).cloned() {
                Some(video) => self.play(Playback::youtube(video)),
                None => Vec::new(),
            },
            // The guide: Enter does its step.
            Items::Amule(_) | Items::AmuleServers(..) | Items::AmuleSettings(None) if self.amule_guide_showing() => vec![Effect::AmuleSetup],
            // A finished one plays here, in tubetui's player.
            Items::Amule(downloads)
                if downloads.get(selected).is_some_and(|d| d.status == crate::amule::DownloadStatus::Complete) =>
            {
                let name = downloads[selected].name.clone();
                self.status = format!("{} {name}…", self.tr("Buscando", "Looking for"));
                vec![Effect::AmulePlay(name)]
            }
            Items::Amule(downloads) => match downloads.get(selected).and_then(|d| Some((d.hash?, d.paused, d.name.clone()))) {
                Some((hash, paused, name)) => {
                    let (op, verb) = if paused {
                        (crate::amule::Op::Resume, self.tr("Reanudando", "Resuming"))
                    } else {
                        (crate::amule::Op::Pause, self.tr("Pausando", "Pausing"))
                    };
                    self.status = format!("{verb} {name}…");
                    vec![Effect::AmuleDo { op, hashes: vec![hash] }]
                }
                None => Vec::new(),
            },
            // A finished file: video and music play here, anything else is only located.
            Items::AmuleDone(files) => match files.get(selected) {
                Some(file) => {
                    let path = file.path.clone();
                    self.amule_file(Ok(path))
                }
                None => Vec::new(),
            },
            Items::AmuleSearch(found) => match found.get(selected) {
                Some(file) if file.known => {
                    self.status = self.tr("aMule ya la tiene o la está bajando", "aMule already has it or is downloading it").into();
                    Vec::new()
                }
                Some(file) => {
                    self.status = format!("{} {}…", self.tr("Pidiéndole a aMule", "Asking aMule for"), file.name);
                    vec![Effect::AmuleGet(file.hash)]
                }
                None => Vec::new(),
            },
            Items::AmuleServers(servers, _) => match servers.get(selected).cloned() {
                Some(server) => {
                    self.status = format!("{} {}…", self.tr("Conectando a", "Connecting to"), server.name);
                    vec![Effect::AmuleServerOp(crate::amule::ServerOp::Connect(server))]
                }
                None => Vec::new(),
            },
            Items::AmuleSettings(_) => self.amule_setting_enter(selected),
            Items::Trash(entries) => {
                let marked = self.marked_trash();
                let ids = match (marked.is_empty(), entries.get(selected)) {
                    (false, _) => marked,
                    (true, Some(entry)) => vec![entry.id.clone()],
                    (true, None) => return Vec::new(),
                };
                self.status = format!("{} {}…", self.tr("Restaurando", "Restoring"), ids.len());
                vec![Effect::RestoreTrash(ids)]
            }
            Items::Files(files, kind) => match Playback::local(files, selected, *kind) {
                Some(playback) => self.play(playback),
                None => Vec::new(),
            },
            Items::Channels(channels) => match channels.get(selected).cloned() {
                Some(c) => self.open_channel_list(c.name, c.url),
                None => Vec::new(),
            },
            Items::Playlists(playlists) if listing.kind == ListKind::MusicLists => match playlists.get(selected) {
                Some(list) => {
                    let (path, title) = (PathBuf::from(&list.id), list.title.clone());
                    let id = self.request(title, Filter::None, true, ListKind::MusicList(path.clone()));
                    vec![Effect::ReadMusicList { id, path }]
                }
                None => Vec::new(),
            },
            Items::Playlists(playlists) => match playlists.get(selected).cloned() {
                Some(p) => self.open_playlist(p),
                None => Vec::new(),
            },
            Items::Results(hits) => match hits.get(selected).cloned() {
                Some(Hit::Video(video)) => self.play(Playback::youtube(video)),
                Some(Hit::Channel(c)) => self.open_channel_list(c.name, c.url),
                Some(Hit::Playlist(p)) => self.open_playlist(p),
                None => Vec::new(),
            },
            Items::Profiles(profiles) => match profiles.get(selected).cloned() {
                Some(spec) => {
                    self.config.session.asked = true;
                    let mut effects =
                        vec![Effect::SaveSetting { table: "session", key: "asked", value: SettingValue::Bool(true) }];
                    self.status = if spec.is_empty() {
                        self.tr("Cerrando sesión…", "Logging out…").into()
                    } else {
                        let label = crate::session::label(&spec);
                        let reading = self.tr("Leyendo la sesión de", "Reading the login of");
                        if cfg!(target_os = "linux") && !spec.starts_with("firefox") {
                            // Chromium's cookie key is in the keyring, which may ask to be unlocked.
                            let note = self
                                .tr("puede pedir la contraseña del llavero", "the keyring may ask for its password");
                            format!("{reading} {label}… ({note})")
                        } else {
                            format!("{reading} {label}…")
                        }
                    };
                    effects.extend(self.set_session(spec, String::new()));
                    effects
                }
                None => Vec::new(),
            },
            Items::Downloads(downloads) => match downloads.get(selected).map(|d| &d.state) {
                Some(DownloadState::Done(path)) => {
                    let file = LocalFile {
                        name: path.file_stem().map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                        folder: path.parent().map_or_else(String::new, |p| p.display().to_string()),
                        size: std::fs::metadata(path).map_or(0, |m| m.len()),
                        path: path.clone(),
                    };
                    Playback::local(&[file], 0, MediaKind::Video).map(|p| self.play(p)).unwrap_or_default()
                }
                _ => Vec::new(),
            },
            Items::Settings => {
                if let Some(group) = SettingsGroup::ALL.get(selected) {
                    let title = group.label(self.lang()).to_owned();
                    self.stack.push(Listing::new(title, Items::SettingsGroup(*group), ListKind::Settings));
                }
                Vec::new()
            }
            Items::SettingsGroup(group) => match group.settings().get(selected) {
                Some(setting) => self.change_setting(*setting),
                None => Vec::new(),
            },
            Items::About => Vec::new(),
            // Check again, after installing something.
            Items::System => vec![Effect::CheckSystem],
        }
    }

    /// What a menu entry opens: the sub-tab in use if it is one of its own.
    pub fn entry(&self, hub: Hub) -> Section {
        self.opened.filter(|s| s.hub() == Some(hub)).unwrap_or(hub.sections()[0])
    }

    /// The highlighted sub-tab, when the sub-tabs are shown: on Inicio, not
    /// inside a channel or a playlist.
    pub fn sub_tab(&self) -> Option<Section> {
        if self.active != 0 || self.stack.len() > 1 {
            return None;
        }
        let section = match self.prompt {
            Some(Prompt::Videos { .. }) => Section::BuscarVideos,
            Some(Prompt::Channels) => Section::BuscarCanales,
            Some(Prompt::Everything) => Section::BuscarTodo,
            Some(Prompt::Playlists) => Section::BuscarListas,
            Some(_) => return None,
            None => self.opened?,
        };
        section.hub().map(|_| section)
    }

    /// `←` / `→`: the sub-tab beside this one. Without sub-tabs, `←` goes back.
    /// The next tab round the ring (the list is 0), without the music's, which has no page.
    fn step_tab(&mut self, delta: isize) {
        let count = self.tabs.len() as isize + 1;
        for _ in 0..count {
            self.active = (self.active as isize + delta).rem_euclid(count) as usize;
            if self.active == 0 || self.active_tab().is_some_and(|t| Some(t.id) != self.music) {
                return;
            }
        }
    }

    fn switch_sub_tab(&mut self, delta: isize) -> Vec<Effect> {
        // Typing: the arrows switch only an empty search, and never close a box.
        if self.prompt.is_some() && (self.sub_tab().is_none() || !self.query.is_empty()) {
            return Vec::new();
        }
        // Inside a channel they go round its pages (`Esc` leaves).
        if self.active == 0
            && self.focus == Focus::List
            && let Some(Listing { kind: ListKind::Channel(channel), channel_tab, .. }) = self.stack.last()
        {
            let at = ChannelTab::ALL.iter().position(|t| t == channel_tab).unwrap_or(0);
            let to = (at as isize + delta).rem_euclid(ChannelTab::ALL.len() as isize) as usize;
            let channel = channel.clone();
            return self.open_channel_tab(channel, ChannelTab::ALL[to]);
        }
        let Some((current, hub)) = self.sub_tab().and_then(|s| Some((s, s.hub()?))) else {
            if delta < 0 {
                self.back();
            }
            return Vec::new();
        };
        let sections = hub.sections();
        let at = sections.iter().position(|s| *s == current).unwrap_or(0);
        // The bar goes round: past the last sub-tab are the tabs open, and back.
        let open: Vec<usize> =
            self.tabs.iter().enumerate().filter(|(_, t)| Some(t.id) != self.music).map(|(i, _)| i + 1).collect();
        if self.active == 0 && !open.is_empty() {
            if delta > 0 && at == sections.len() - 1 {
                return self.apply(Action::GoTab(open[0]));
            }
            if delta < 0 && at == 0 {
                return self.apply(Action::GoTab(open[open.len() - 1]));
            }
        }
        let next = sections[(at as isize + delta).rem_euclid(sections.len() as isize) as usize];
        self.apply(Action::OpenSection(next.index()))
    }

    fn open_section(&mut self, section: Section) -> Vec<Effect> {
        self.opened = Some(section);
        let title = section.label(self.lang()).to_owned();
        match section {
            // YouTube's home feed, only my channels; "Descubrir canales" has the rest.
            Section::Inicio if !self.logged_in() => {
                let hint = self
                    .tr("Sin sesión: elegí un navegador en Configuración", "Not logged in: pick a browser in Settings");
                self.status = hint.into();
                Vec::new()
            }
            Section::Inicio if self.home_is_fresh() => {
                let Some((_, mut listing)) = self.home_cache.clone() else { return Vec::new() };
                filter_watched(&mut listing, &self.watched, self.show_watched);
                self.pending = None;
                self.loading = None;
                self.status = format!("{} · {}", listing.title, listing.items.len());
                self.show(listing);
                Vec::new()
            }
            Section::Inicio => {
                let filter = if self.config.ui.home_all { Filter::None } else { Filter::Mine };
                let mut effects = self.load_feed(Source::Recommended, title, filter);
                if let Some(pending) = &mut self.pending {
                    pending.home = true;
                }
                // As many as for my channels only, so "all" is never shorter.
                for effect in &mut effects {
                    if let Effect::Load { limit, .. } = effect {
                        *limit = FILTERED_LIMIT;
                    }
                }
                effects
            }
            Section::Descubrir => self.discover(),
            Section::ParaVos => self.up_next(title),
            Section::DescubrirCanales => self.load_feed(Source::Recommended, title, Filter::NotMine),
            Section::Suscripciones if self.uses_local_channels() => {
                let source = Source::LocalSubscriptions(self.local_channels.clone());
                self.load_feed(source, title, Filter::None)
            }
            Section::Canales if self.uses_local_channels() => {
                let items = Items::Channels(self.local_channels.clone());
                self.show(Listing::new(title, items, ListKind::MyChannels));
                Vec::new()
            }
            Section::Suscripciones => {
                self.fresh_shown = self.fresh.drain(..).map(|v| v.id).collect();
                self.load_feed(Source::Subscriptions, title, Filter::None)
            }
            Section::Canales => self.load(Source::MyChannels, title, Filter::None, false, ListKind::MyChannels),
            Section::MisListas if !self.logged_in() => {
                let hint = self
                    .tr("Sin sesión: elegí un navegador en Configuración", "Not logged in: pick a browser in Settings");
                self.status = hint.into();
                Vec::new()
            }
            Section::MisListas => self.load(Source::MyPlaylists, title, Filter::None, false, ListKind::Plain),
            Section::VerDespues => {
                let items = Items::Videos(self.later.clone());
                self.show(Listing::new(title, items, ListKind::Later));
                Vec::new()
            }
            Section::Cola => {
                let items = Items::Videos(self.queue.clone());
                self.show(Listing::new(title, items, ListKind::Queue));
                Vec::new()
            }
            Section::Historial => {
                let items = Items::Videos(self.history_entries().into_iter().map(|e| e.video).collect());
                let mut listing = Listing::new(title, items, ListKind::History);
                let effects = if self.logged_in() {
                    let id = self.next_request;
                    self.next_request += 1;
                    listing.more = Some(id);
                    self.status = self.tr("Trayendo tu historial de YouTube…", "Fetching your YouTube history…").into();
                    vec![Effect::YoutubeHistory { id, next: None }]
                } else {
                    if self.history.is_empty() {
                        self.status =
                            self.tr("Todavía no viste nada en tubetui", "Nothing watched in tubetui yet").into();
                    }
                    Vec::new()
                };
                self.show(listing);
                effects
            }
            Section::BuscarVideos => {
                self.search_videos();
                Vec::new()
            }
            Section::BuscarCanales => {
                self.start_prompt(Prompt::Channels, String::new());
                Vec::new()
            }
            Section::BuscarTodo => {
                self.start_prompt(Prompt::Everything, String::new());
                Vec::new()
            }
            Section::BuscarListas => {
                self.start_prompt(Prompt::Playlists, String::new());
                Vec::new()
            }
            Section::ListasMusica => {
                let id = self.request(title, Filter::None, false, ListKind::MusicLists);
                vec![Effect::ListMusicLists { id }]
            }
            Section::Papelera => {
                let id = self.request(title, Filter::None, false, ListKind::Plain);
                vec![Effect::ListTrash { id }]
            }
            Section::P2pDownloads => {
                let id = self.request(title, Filter::None, false, ListKind::Plain);
                vec![Effect::ListAmule { id }]
            }
            Section::P2pSearch => {
                let found = self.amule_tabs.get(self.amule_tab_at).map(|t| t.found.clone()).unwrap_or_default();
                self.show(Listing::new(title, Items::AmuleSearch(found), ListKind::Plain));
                self.status = self.tr("/: buscar · t: dónde buscar", "/: search · t: where to look").into();
                Vec::new()
            }
            Section::P2pDone => {
                let id = self.request(title, Filter::None, false, ListKind::Plain);
                vec![Effect::ListAmuleDone { id }]
            }
            Section::P2pServers => {
                let id = self.request(title, Filter::None, false, ListKind::Plain);
                vec![Effect::ListAmuleServers { id }]
            }
            Section::P2pSettings => {
                self.show(Listing::new(title, Items::AmuleSettings(None), ListKind::Plain));
                self.status.clear();
                vec![Effect::AmuleOverview]
            }
            Section::Descargas => {
                let items = Items::Downloads(self.downloads.clone());
                self.show(Listing::new(title, items, ListKind::Downloads));
                if self.downloads.is_empty() {
                    self.status = self
                        .tr(
                            "Sin descargas: d descarga el video elegido",
                            "No downloads: d downloads the selected video",
                        )
                        .into();
                }
                Vec::new()
            }
            Section::MisVideos => self.scan_media(title, MediaKind::Video),
            Section::MiMusica => self.scan_media(title, MediaKind::Music),
            Section::Configuracion => {
                self.show(Listing::new(title, Items::Settings, ListKind::Settings));
                Vec::new()
            }
            Section::AcercaDe => {
                self.show(Listing::new(title, Items::About, ListKind::Plain));
                Vec::new()
            }
            Section::Salir => self.apply(Action::Quit),
        }
    }

    fn scan_media(&mut self, title: String, kind: MediaKind) -> Vec<Effect> {
        let id = self.request(title, Filter::None, false, ListKind::Plain);
        vec![Effect::ScanMedia { id, kind }]
    }

    fn home_is_fresh(&self) -> bool {
        self.home_cache.as_ref().is_some_and(|(at, _)| self.clock - at < HOME_KEPT_SECONDS)
    }

    fn show(&mut self, listing: Listing) {
        // Leaving "My recommendations": remember where I was in it.
        if let (Some(home), Some((_, kept))) = (self.stack.first().filter(|l| l.home), &mut self.home_cache) {
            *kept = home.clone();
        }
        self.stack = vec![listing];
        self.focus = Focus::List;
    }

    fn change_setting(&mut self, setting: Setting) -> Vec<Effect> {
        self.home_cache = None;
        let save = |table, key, value| vec![Effect::SaveSetting { table, key, value }];
        let player = &mut self.config.player;
        match setting {
            Setting::Browser => {
                let id = self.request(self.tr("Navegadores", "Browsers").into(), Filter::None, true, ListKind::Plain);
                vec![Effect::ScanBrowsers { id }]
            }
            Setting::ImportCookies => {
                self.start_prompt(Prompt::CookiesFile, String::new());
                Vec::new()
            }
            Setting::Refresh => {
                self.status = format!(
                    "{} ({})…",
                    self.tr("Releyendo la sesión", "Reading the login again"),
                    self.session_label()
                );
                vec![Effect::StartSession { force: true }]
            }
            Setting::Logout => {
                self.status = self.tr("Sesión cerrada", "Logged out").into();
                self.set_session(String::new(), String::new())
            }
            Setting::Language => {
                player.language = player.language.next();
                save("player", "language", SettingValue::Text(player.language.as_str().into()))
            }
            Setting::SubLang => {
                self.open_language_menu();
                Vec::new()
            }
            Setting::PreferCodec => {
                player.prefer_codec = next_codec(&player.prefer_codec).into();
                self.status = self.tr("Se aplica a los próximos videos", "Applies to the next videos").into();
                save("player", "prefer_codec", SettingValue::Text(self.config.player.prefer_codec.clone()))
            }
            Setting::Results => {
                let at = RESULTS.iter().position(|n| *n == self.config.search.results);
                let next = RESULTS[at.map_or(0, |i| (i + 1) % RESULTS.len())];
                self.config.search.results = next;
                self.status = self.tr("Se aplica a las próximas listas", "Applies to the next lists").into();
                save("search", "results", SettingValue::Number(next.into()))
            }
            Setting::SearchStart => {
                let next = self.search_start().next();
                self.config.search.start = Some(next);
                save("search", "start", SettingValue::Text(next.as_str().into()))
            }
            Setting::Quality => {
                player.max_height = next_quality(player.max_height);
                save("player", "max_height", SettingValue::Number(player.max_height.into()))
            }
            Setting::FastPlayback => {
                player.fast = !player.fast;
                self.status = self.tr("Se aplica a los próximos videos", "Applies to the next videos").into();
                save("player", "fast", SettingValue::Bool(self.config.player.fast))
            }
            Setting::VideoMode => {
                player.mode = player.mode.next();
                self.status = self.tr("Se aplica a los próximos videos", "Applies to the next videos").into();
                save("player", "mode", SettingValue::Text(self.config.player.mode.as_str().into()))
            }
            Setting::BackgroundAudio => {
                player.background_audio = !player.background_audio;
                save("player", "background_audio", SettingValue::Bool(player.background_audio))
            }
            Setting::SponsorBlock => {
                player.sponsorblock = !player.sponsorblock;
                self.status = self.tr("Se aplica a los próximos videos", "Applies to the next videos").into();
                save("player", "sponsorblock", SettingValue::Bool(self.config.player.sponsorblock))
            }
            Setting::Voice => {
                player.voice = match player.voice.as_str() {
                    "" => "ru",
                    "ru" => "en",
                    _ => "",
                }
                .into();
                self.status = self
                    .tr("Se aplica a los próximos videos (hace falta vot-cli)", "Applies to the next videos (needs vot-cli)")
                    .into();
                save("player", "voice", SettingValue::Text(self.config.player.voice.clone()))
            }
            Setting::WholeTrash => {
                self.config.ui.whole_trash = !self.config.ui.whole_trash;
                save("ui", "whole_trash", SettingValue::Bool(self.config.ui.whole_trash))
            }
            Setting::AmuleBoot => {
                self.status = self.tr("Configurando el arranque…", "Setting up the start…").into();
                return vec![Effect::AmuleBoot(!self.config.amule.boot)];
            }
            Setting::AmuleDaemon => {
                self.config.amule.start_daemon = !self.config.amule.start_daemon;
                save("amule", "start_daemon", SettingValue::Bool(self.config.amule.start_daemon))
            }
            Setting::TabsBar => {
                self.config.ui.tabs_bar = !self.config.ui.tabs_bar;
                save("ui", "tabs_bar", SettingValue::Bool(self.config.ui.tabs_bar))
            }
            Setting::RestoreTabs => {
                self.config.ui.restore_tabs = !self.config.ui.restore_tabs;
                save("ui", "restore_tabs", SettingValue::Bool(self.config.ui.restore_tabs))
            }
            Setting::OneVideo => {
                player.one_video = !player.one_video;
                self.status = self.tr("Se aplica al próximo video", "Applies to the next video").into();
                save("player", "one_video", SettingValue::Bool(self.config.player.one_video))
            }
            Setting::Keys => {
                self.status = self
                    .tr(
                        "Agregá una sección [keys], por ejemplo: close_tab = \"x\"  (la lista está en el README)",
                        "Add a [keys] section, e.g. close_tab = \"x\"  (the list is in the README)",
                    )
                    .into();
                vec![Effect::EditConfig]
            }
            Setting::Autoplay => {
                player.autoplay = !player.autoplay;
                self.status = self.tr("Se aplica al terminar el video", "Applies when the video ends").into();
                save("player", "autoplay", SettingValue::Bool(self.config.player.autoplay))
            }
            Setting::SyncYoutubeHistory => {
                player.sync_youtube_history = !player.sync_youtube_history;
                let enabled = player.sync_youtube_history;
                self.status = if enabled {
                    self.tr(
                        "YouTube puede mostrar el video como visto por completo",
                        "YouTube may show the video as fully watched",
                    )
                } else {
                    self.tr("Marcado en YouTube desactivado", "YouTube watch marking is off")
                }
                .into();
                save("player", "sync_youtube_history", SettingValue::Bool(enabled))
            }
            Setting::AppLang => self.toggle_ui_lang(),
            Setting::Icons => {
                self.config.ui.icons = self.config.ui.icons.next();
                save("ui", "icons", SettingValue::Text(self.config.ui.icons.as_str().into()))
            }
            Setting::Theme => {
                self.config.ui.theme = self.config.ui.theme.next();
                save("ui", "theme", SettingValue::Text(self.config.ui.theme.as_str().into()))
            }
            Setting::Border => {
                self.config.ui.border = self.config.ui.border.next();
                save("ui", "border", SettingValue::Text(self.config.ui.border.as_str().into()))
            }
            Setting::Thumbnails => {
                self.config.ui.thumbnails = !self.config.ui.thumbnails;
                save("ui", "thumbnails", SettingValue::Bool(self.config.ui.thumbnails))
            }
            Setting::Mouse => {
                self.config.ui.mouse = !self.config.ui.mouse;
                save("ui", "mouse", SettingValue::Bool(self.config.ui.mouse))
            }
            Setting::SystemCheck => {
                self.show_system();
                vec![Effect::CheckSystem]
            }
            Setting::HideWatched => {
                self.config.ui.hide_watched = !self.config.ui.hide_watched;
                self.show_watched = !self.config.ui.hide_watched;
                self.refilter_watched();
                save("ui", "hide_watched", SettingValue::Bool(self.config.ui.hide_watched))
            }
            Setting::Splash => {
                self.config.ui.splash = !self.config.ui.splash;
                save("ui", "splash", SettingValue::Bool(self.config.ui.splash))
            }
            Setting::NotifyNew => {
                self.config.ui.notify_new = !self.config.ui.notify_new;
                save("ui", "notify_new", SettingValue::Bool(self.config.ui.notify_new))
            }
            Setting::KeepHistory => {
                self.config.ui.keep_history = !self.config.ui.keep_history;
                if !self.config.ui.keep_history {
                    self.status = self
                        .tr(
                            "No se guarda más historial. Lo ya guardado sigue (se borra con Quitar del historial)",
                            "No more history is kept. What is already saved stays (remove it with Remove from history)",
                        )
                        .into();
                }
                save("ui", "keep_history", SettingValue::Bool(self.config.ui.keep_history))
            }
            Setting::FavoritesFirst => {
                self.config.ui.favorites_first = !self.config.ui.favorites_first;
                self.refresh_favorites();
                save("ui", "favorites_first", SettingValue::Bool(self.config.ui.favorites_first))
            }
            Setting::HideRelated => self.toggle_related(),
            Setting::HideComments => self.toggle_comments(),
            Setting::HideShorts => {
                self.config.ui.hide_shorts = !self.config.ui.hide_shorts;
                self.status = self.tr("Se aplica a las próximas listas", "Applies to the next lists").into();
                save("ui", "hide_shorts", SettingValue::Bool(self.config.ui.hide_shorts))
            }
            Setting::UpdateNow => match &self.update {
                Some(update) if update.automatic => self.self_update(update.version.clone()),
                // It can't be replaced from here: show the command or installer.
                Some(_) => {
                    let title = Section::AcercaDe.label(self.lang()).to_owned();
                    self.stack.push(Listing::new(title, Items::About, ListKind::Plain));
                    self.status = self.tr("Acá se actualiza a mano, así:", "Here you update by hand, like this:").into();
                    Vec::new()
                }
                None => {
                    self.status = self.tr("No hay una versión nueva", "There is no newer version").into();
                    Vec::new()
                }
            },
            Setting::AutoUpdate => {
                self.config.ui.auto_update = !self.config.ui.auto_update;
                save("ui", "auto_update", SettingValue::Bool(self.config.ui.auto_update))
            }
            Setting::Rollback => vec![Effect::Rollback],
            Setting::CheckUpdates => {
                self.config.ui.check_updates = !self.config.ui.check_updates;
                save("ui", "check_updates", SettingValue::Bool(self.config.ui.check_updates))
            }
            Setting::FxStartup | Setting::FxPages | Setting::FxDialogs => {
                match effect_flag(&mut self.config.effects, setting) {
                    Some((key, on)) => {
                        *on = !*on;
                        save("effects", key, SettingValue::Bool(*on))
                    }
                    None => Vec::new(),
                }
            }
            Setting::VideoDirs => {
                let current = self.config.media.video_dirs.join(", ");
                self.start_prompt(Prompt::MediaDirs(MediaKind::Video), current);
                Vec::new()
            }
            Setting::MusicDirs => {
                let current = self.config.media.music_dirs.join(", ");
                self.start_prompt(Prompt::MediaDirs(MediaKind::Music), current);
                Vec::new()
            }
            Setting::DownloadDir => {
                let current = self.config.download.dir.clone();
                self.start_prompt(Prompt::DownloadDir, current);
                Vec::new()
            }
            Setting::DiscoverTopics => {
                let current = self.config.search.topics.join(", ");
                self.start_prompt(Prompt::Topics, current);
                Vec::new()
            }
            Setting::Invidious => {
                let current = self.config.search.invidious.clone();
                self.start_prompt(Prompt::Invidious, current);
                Vec::new()
            }
            Setting::Proxy => {
                let current = self.config.network.proxy.clone();
                self.start_prompt(Prompt::Proxy, current);
                Vec::new()
            }
            Setting::EditFile => vec![Effect::EditConfig],
        }
    }

    /// This week's videos on my topics, out of my channels; without topics,
    /// asks for them first.
    fn discover(&mut self) -> Vec<Effect> {
        let topics = self.config.search.topics.clone();
        if topics.is_empty() {
            self.status = self
                .tr(
                    "Escribí qué te interesa descubrir, separado por coma: rust, nba, jazz",
                    "Type what you'd like to discover, comma separated: rust, nba, jazz",
                )
                .into();
            self.start_prompt(Prompt::Topics, String::new());
            return Vec::new();
        }
        let title = Section::Descubrir.label(self.lang()).to_owned();
        self.load_feed(Source::Discover(topics), title, Filter::NotMine)
    }

    /// "Up next" of the last videos I watched, all together.
    fn up_next(&mut self, title: String) -> Vec<Effect> {
        let ids: Vec<String> = self.history.iter().take(UP_NEXT_FROM).map(|e| e.video.id.clone()).collect();
        if ids.is_empty() {
            self.status = self
                .tr("Mirá algunos videos y acá aparece qué sigue", "Watch a few videos and what's next shows up here")
                .into();
            return Vec::new();
        }
        self.load_feed(Source::UpNext(ids), title, Filter::None)
    }

    /// Switches the login to a browser profile or an imported file (both empty = none).
    fn set_session(&mut self, browser: String, cookies_file: String) -> Vec<Effect> {
        self.config.session.browser = browser.clone();
        self.config.session.cookies_file = cookies_file.clone();
        vec![
            Effect::SaveSetting { table: "session", key: "browser", value: SettingValue::Text(browser) },
            Effect::SaveSetting { table: "session", key: "cookies_file", value: SettingValue::Text(cookies_file) },
            Effect::StartSession { force: true },
        ]
    }

    /// Opens the search box; inside a channel the search starts scoped to it.
    /// `/`: a general search. Inside a channel it searches that channel, and
    /// with an Invidious instance set, videos (what the instance is for).
    fn search(&mut self) {
        let in_channel =
            self.active == 0 && matches!(self.stack.last(), Some(Listing { kind: ListKind::Channel(_), .. }));
        if in_channel {
            self.search_videos();
            return;
        }
        // Unset, an Invidious instance means videos (what it is for); a choice always wins.
        match self.search_start() {
            SearchStart::All => self.start_prompt(Prompt::Everything, String::new()),
            SearchStart::Videos => self.search_videos(),
            SearchStart::Channels => self.start_prompt(Prompt::Channels, String::new()),
            SearchStart::Playlists => self.start_prompt(Prompt::Playlists, String::new()),
        }
    }

    /// What `/` starts with: my choice, else everything (videos with Invidious).
    fn search_start(&self) -> SearchStart {
        self.config.search.start.unwrap_or(if self.config.search.invidious.is_empty() {
            SearchStart::All
        } else {
            SearchStart::Videos
        })
    }

    fn search_videos(&mut self) {
        let channel = match self.stack.last() {
            Some(Listing { kind: ListKind::Channel(c), .. }) if self.active == 0 => Some(c.clone()),
            _ => None,
        };
        let scope = channel.clone().map_or(Scope::All, Scope::Channel);
        self.start_prompt(Prompt::Videos { scope, channel }, String::new());
    }

    fn cycle_scope(&mut self) {
        if matches!(self.prompt, Some(Prompt::AddToList(_))) {
            return self.step_music_list(1);
        }
        // Narrowing a general search means looking for videos among my channels.
        if self.prompt == Some(Prompt::Everything) {
            self.prompt = Some(Prompt::Videos { scope: Scope::Mine, channel: None });
        } else if let Some(Prompt::Videos { scope, channel }) = &mut self.prompt {
            *scope = match (&*scope, channel) {
                (Scope::All, _) => Scope::Mine,
                (Scope::Mine, Some(c)) => Scope::Channel(c.clone()),
                (Scope::Mine, None) | (Scope::Channel(_), _) => Scope::All,
            };
        }
    }

    fn start_prompt(&mut self, prompt: Prompt, query: String) {
        self.active = 0;
        self.prompt = Some(prompt);
        self.query = query;
    }

    fn submit(&mut self, prompt: Prompt) -> Vec<Effect> {
        let query = self.query.trim().to_owned();
        if query.is_empty()
            && !matches!(prompt, Prompt::DownloadDir | Prompt::MediaDirs(_) | Prompt::Topics | Prompt::Proxy | Prompt::Invidious | Prompt::Filter | Prompt::AmuleIncoming | Prompt::AmuleTemp)
        {
            return Vec::new();
        }
        self.prompt = None;
        match prompt {
            Prompt::Videos { .. } => self.opened = Some(Section::BuscarVideos),
            Prompt::Channels => self.opened = Some(Section::BuscarCanales),
            Prompt::Everything => self.opened = Some(Section::BuscarTodo),
            Prompt::Playlists => self.opened = Some(Section::BuscarListas),
            _ => {}
        }
        if matches!(prompt, Prompt::Videos { .. } | Prompt::Everything)
            && let Some(id) = crate::youtube::video_id_from_link(&query)
        {
            let source = Source::Video(id.to_owned());
            let title = self.tr("Video de YouTube", "YouTube video").to_owned();
            return self.load(source, title, Filter::None, false, ListKind::Plain);
        }
        match prompt {
            Prompt::Videos { scope: Scope::All, .. } => {
                let id = self.request(query.clone(), Filter::None, false, ListKind::Plain);
                vec![Effect::Search { id, query, next: None }]
            }
            Prompt::Videos { scope: Scope::Mine, .. } => {
                let title = format!("{query} · {}", self.tr("mis canales", "my channels"));
                self.load(Source::Search(query), title, Filter::Mine, false, ListKind::Plain)
            }
            Prompt::Videos { scope: Scope::Channel(c), .. } => {
                let title = format!("«{query}»");
                let source = Source::SearchInChannel { url: c.url, query };
                self.load(source, title, Filter::None, true, ListKind::Plain)
            }
            Prompt::Channels => {
                self.load(Source::ChannelSearch(query.clone()), query, Filter::None, false, ListKind::Plain)
            }
            Prompt::Everything => {
                self.load(Source::Everything(query.clone()), query, Filter::None, false, ListKind::Plain)
            }
            Prompt::Playlists => {
                self.load(Source::PlaylistSearch(query.clone()), query, Filter::None, false, ListKind::Plain)
            }
            Prompt::CookiesFile => {
                self.status = self.tr("Importando cookies.txt…", "Importing cookies.txt…").into();
                vec![Effect::ImportCookies(query)]
            }
            Prompt::DownloadDir => {
                self.config.download.dir = query.clone();
                vec![Effect::SaveSetting { table: "download", key: "dir", value: SettingValue::Text(query) }]
            }
            Prompt::MediaDirs(kind) => {
                let dirs = parse_dirs(&query);
                let key = match kind {
                    MediaKind::Video => {
                        self.config.media.video_dirs = dirs.clone();
                        "video_dirs"
                    }
                    MediaKind::Music => {
                        self.config.media.music_dirs = dirs.clone();
                        "music_dirs"
                    }
                };
                vec![Effect::SaveSetting { table: "media", key, value: SettingValue::List(dirs) }]
            }
            Prompt::Filter => Vec::new(),
            Prompt::Transcript => {
                self.transcript_matches(&query);
                Vec::new()
            }
            Prompt::NewGroup => {
                let Some(channel) = self.group_for.take() else { return Vec::new() };
                self.groups.entry(query.clone()).or_default().push(channel);
                self.status = format!("👥 {}: {query}", self.tr("Grupo nuevo", "New group"));
                vec![Effect::SaveGroups(self.groups.clone())]
            }
            Prompt::Invidious => {
                if !(query.is_empty() || query.starts_with("https://") || query.starts_with("http://")) {
                    self.prompt = Some(Prompt::Invidious);
                    self.status = self
                        .tr(
                            "Escribí la dirección completa, por ejemplo https://inv.ejemplo.org",
                            "Type the whole address, e.g. https://inv.example.org",
                        )
                        .into();
                    return Vec::new();
                }
                self.config.search.invidious = query.clone();
                vec![Effect::SaveSetting { table: "search", key: "invidious", value: SettingValue::Text(query) }]
            }
            Prompt::Proxy => {
                let network = NetworkConfig { proxy: query.clone() };
                if network.proxy().is_err() {
                    // The box stays open with what was typed, to fix it.
                    self.prompt = Some(Prompt::Proxy);
                    self.status = self
                        .tr(
                            "Solo sirven proxies http://, por ejemplo http://127.0.0.1:8080",
                            "Only http:// proxies work, e.g. http://127.0.0.1:8080",
                        )
                        .into();
                    return Vec::new();
                }
                self.config.network = network;
                self.status =
                    self.tr("Cerrá y volvé a abrir tubetui para aplicarlo", "Restart tubetui to apply it").into();
                vec![Effect::SaveSetting { table: "network", key: "proxy", value: SettingValue::Text(query) }]
            }
            Prompt::Move(files) => {
                self.status = format!("{} {}…", self.tr("Moviendo", "Moving"), files.len());
                vec![Effect::MoveFiles { files, dir: query }]
            }
            Prompt::Rename(from) => vec![Effect::RenameFile { from, name: query }],
            Prompt::AmuleSearch => {
                self.amule_query = query.clone();
                self.amule_sync();
                self.status = self.tr("Buscando en la red de aMule…", "Searching the aMule network…").into();
                vec![Effect::AmuleSearch { text: query, kind: self.amule_kind }]
            }
            Prompt::AmuleServer => vec![Effect::AmuleServerOp(crate::amule::ServerOp::Add(query))],
            Prompt::AmuleIncoming | Prompt::AmuleTemp => {
                let (key, field) = match prompt {
                    Prompt::AmuleIncoming => ("incoming_dir", &mut self.config.amule.incoming_dir),
                    _ => ("temp_dir", &mut self.config.amule.temp_dir),
                };
                *field = query.clone();
                vec![Effect::SaveSetting { table: "amule", key, value: SettingValue::Text(query) }, Effect::AmuleFolders]
            }
            Prompt::AmuleLink => {
                self.status = self.tr("Pasándole el link a aMule…", "Handing the link to aMule…").into();
                vec![Effect::AmuleAdd(query)]
            }
            Prompt::AddToList(files) => vec![Effect::AddToMusicList { name: query, files }],
            Prompt::Topics => {
                let topics = parse_dirs(&query);
                self.config.search.topics = topics.clone();
                let mut effects =
                    vec![Effect::SaveSetting { table: "search", key: "topics", value: SettingValue::List(topics) }];
                if !self.config.search.topics.is_empty() {
                    effects.extend(self.discover());
                }
                effects
            }
        }
    }

    fn load(&mut self, source: Source, title: String, filter: Filter, push: bool, kind: ListKind) -> Vec<Effect> {
        let limit = if filter == Filter::None { self.config.search.results } else { FILTERED_LIMIT };
        let id = self.request(title, filter, push, kind);
        if let Some(pending) = &mut self.pending {
            pending.favorites_first = matches!(source, Source::Subscriptions | Source::MyChannels | Source::LocalSubscriptions(_));
            pending.keep_shorts = matches!(source, Source::Video(_));
        }
        vec![Effect::Load { id, source, limit }]
    }

    /// Registers a pending list; only the latest request is shown when it lands.
    fn request(&mut self, title: String, filter: Filter, push: bool, kind: ListKind) -> u64 {
        let id = self.next_request;
        self.next_request += 1;
        self.status = format!("{} {title}…", self.tr("Cargando", "Loading"));
        self.loading = Some(title.clone());
        self.pending = Some(Pending { id, effect: None, title, filter, push, kind, favorites_first: false, home: false, tab: None, order: ChannelOrder::Latest, keep_shorts: false });
        id
    }

    /// A search page: the first one of a new list, or the next one of a shown list.
    fn page(&mut self, id: u64, result: Result<SearchPage, String>) -> Vec<Effect> {
        if self.pending.as_ref().is_some_and(|p| p.id == id) {
            let next = result.as_ref().ok().and_then(|p| p.next.clone());
            return self.loaded(id, result.map(|p| Items::Videos(p.videos)), next);
        }
        let Some(listing) = self.stack.iter_mut().find(|l| l.more == Some(id)) else { return Vec::new() };
        listing.more = None;
        match result {
            Ok(page) => {
                let hide_shorts = self.config.ui.hide_shorts;
                if let Items::Videos(videos) = &mut listing.items {
                    let seen: HashSet<String> = videos.iter().map(|v| v.id.clone()).collect();
                    let unwanted = |v: &Video| seen.contains(&v.id) || (hide_shorts && v.short);
                    videos.extend(page.videos.into_iter().filter(|v| !unwanted(v)));
                }
                listing.resort();
                listing.next = page.next;
                self.status = format!("{} · {}", listing.title, listing.items.len());
            }
            Err(error) => self.status = error,
        }
        Vec::new()
    }

    /// A page of my YouTube history: the first replaces what came before, the
    /// next ones add to it.
    fn youtube_history_page(&mut self, id: u64, result: Result<HistoryPage, String>) {
        let Some(listing) = self.stack.iter_mut().find(|l| l.more == Some(id)) else { return };
        let first = listing.next.is_none();
        listing.more = None;
        match result {
            Ok(page) => {
                listing.next = page.next;
                if first {
                    self.youtube_history.clear();
                }
                self.watched.extend(page.videos.iter().map(|(v, _)| v.id.clone()));
                let entries = page.videos.into_iter().map(|(video, at)| HistoryEntry { video, at, position: None });
                self.youtube_history.extend(entries);
                self.sync_history();
                self.refilter_watched();
                let count = self.listing().map_or(0, |l| l.items.len());
                self.status = format!("{} · {count}", self.tr("Historial", "History"));
            }
            Err(error) => self.status = error,
        }
    }

    fn loaded(&mut self, id: u64, result: Result<Items, String>, next: Option<String>) -> Vec<Effect> {
        let Some(pending) = self.pending.take_if(|p| p.id == id) else {
            return Vec::new(); // superseded by a newer request
        };
        self.loading = None;
        let mut items = match result {
            Ok(items) => items,
            Err(error) => {
                self.status = error;
                return Vec::new();
            }
        };
        // None of my channels in a whole feed: my channels are likely an old
        // copy of a stale login. Read them again once and filter again.
        if pending.filter == Filter::Mine
            && pending.kind == ListKind::Feed
            && !items.is_empty()
            && !self.subs_rechecked
            && self.logged_in()
            && let Items::Videos(videos) = &items
            && !videos.iter().any(|v| v.channel_id.as_ref().is_some_and(|c| self.subs.contains(c)))
        {
            self.subs_rechecked = true;
            self.loading = Some(pending.title.clone());
            self.status = self.tr("Releyendo tus canales…", "Reading your channels again…").into();
            self.recheck = Some((pending, items, next));
            return vec![Effect::LoadSubs];
        }
        if let Items::Results(hits) = &mut items
            && self.config.ui.hide_shorts
        {
            hits.retain(|h| !matches!(h, Hit::Video(v) if v.short));
        }
        if let Items::Videos(videos) = &mut items {
            // Not on a channel's Shorts page: they were asked for.
            let wanted = pending.keep_shorts || pending.tab == Some(ChannelTab::Shorts);
            if self.config.ui.hide_shorts && !wanted {
                videos.retain(|v| !v.short);
            }
            let mine = |v: &Video| v.channel_id.as_ref().is_some_and(|c| self.subs.contains(c));
            match pending.filter {
                Filter::None => {}
                Filter::Mine => videos.retain(mine),
                Filter::NotMine => videos.retain(|v| v.channel_id.is_some() && !mine(v)),
            }
            if pending.favorites_first {
                self.favorites_first(videos);
            }
        }
        if let Items::Channels(channels) = &mut items
            && pending.favorites_first
            && self.config.ui.favorites_first
        {
            // Most watched first; the rest keep their order.
            channels.sort_by_key(|c| std::cmp::Reverse(self.channel_views.get(&c.id).copied().unwrap_or(0)));
        }
        if let Items::Files(files, _) = &mut items
            && !matches!(pending.kind, ListKind::MusicList(_))
        {
            // A playlist keeps its own order.
            self.file_sort.sort(files);
        }
        self.status = if items.is_empty() {
            self.tr("Sin resultados", "No results").into()
        } else if let Items::Profiles(profiles) = &items {
            if profiles.iter().all(String::is_empty) {
                self.tr(
                    "No encontré navegadores: iniciá sesión en youtube.com con tu navegador, navegá un poco y \
                     volvé a Configuración → Sesión desde un navegador; o importá un cookies.txt",
                    "No browsers found: log in to youtube.com in your browser, browse a little and come back \
                     to Settings → Log in with a browser; or import a cookies.txt",
                )
                .into()
            } else {
                self.tr(
                    "Elegí con Enter el navegador donde entrás a YouTube",
                    "Press Enter on the browser you use YouTube in",
                )
                .into()
            }
        } else {
            format!("{} · {}", pending.title, items.len())
        };
        let origin = pending.effect.is_some().then(|| pending.clone());
        let mut listing = Listing { next, home: pending.home, origin, ..Listing::new(pending.title, items, pending.kind) };
        if listing.kind == ListKind::Feed
            && let Items::Videos(videos) = &listing.items
        {
            listing.all = Some(videos.clone());
            let hidden = filter_watched(&mut listing, &self.watched, self.show_watched);
            if hidden > 0 {
                let note = self.tr("vistos ocultos (v los muestra)", "watched hidden (v shows them)");
                self.status = format!("{} · {} · {hidden} {note}", listing.title, listing.items.len());
            }
        }
        if listing.home {
            self.status = format!("{} · {}", self.status, self.home_mode());
        }
        let keep = (listing.home && !listing.items.is_empty()).then(|| listing.clone());
        let music = matches!(listing.items, Items::Files(_, MediaKind::Music));
        let mut effects = Vec::new();
        if music && !self.logged_in() && !self.config.session.music_hinted {
            // Once: the music of a service needs a login, and Settings is where it is made.
            self.config.session.music_hinted = true;
            self.status = format!(
                "{} · {}",
                self.status,
                self.tr(
                    "no iniciaste sesión: en Ajustes → Cuenta podés conectarla para sumar tu música de YouTube",
                    "you are not logged in: connect your account in Settings → Account to add your YouTube music",
                )
            );
            effects.push(Effect::SaveSetting { table: "session", key: "music_hinted", value: SettingValue::Bool(true) });
        }
        if let Some(tab) = pending.tab {
            listing.channel_tab = tab;
            listing.channel_order = pending.order;
            if pending.order != ChannelOrder::Latest {
                self.status = format!("{} · {}", self.status, pending.order.label(self.lang()));
            }
            if let Some(last) = self.stack.last_mut() {
                *last = listing;
            }
        } else if pending.push {
            self.stack.push(listing);
            self.focus = Focus::List;
        } else {
            self.show(listing);
        }
        if let Some(listing) = keep {
            self.home_cache = Some((self.clock, listing));
        }
        effects
    }

    fn show_system(&mut self) {
        let title = self.tr("Revisión del sistema", "System check").to_owned();
        if self.stack.last().is_none_or(|l| l.items != Items::System) {
            self.active = 0;
            self.stack.push(Listing::new(title, Items::System, ListKind::Plain));
            self.focus = Focus::List;
        }
    }

    /// Something needed missing (or yt-dlp too old): the check opens by
    /// itself with what to install; missing extras only get a line.
    fn system_checked(&mut self, manager: Manager, checks: Vec<Check>) {
        let lacking: Vec<&str> =
            checks.iter().filter(|c| c.tool.required() && !c.ok()).map(|c| c.tool.program()).collect();
        let extras = checks.iter().filter(|c| !c.tool.required() && !c.ok()).count();
        let on_screen = self.stack.last().is_some_and(|l| l.items == Items::System);
        if !lacking.is_empty() {
            self.status =
                format!("⚠ {}: {}", self.tr("Falta o hay que actualizar", "Missing or outdated"), lacking.join(", "));
            self.show_system();
        } else if !on_screen && extras > 0 {
            let note = self.tr(
                "opcionales sin instalar · Configuración → Revisar el sistema",
                "optional tools not installed · Settings → Check the system",
            );
            self.status = format!("{extras} {note}");
        } else if on_screen {
            self.status = self.tr("Sistema revisado", "System checked").into();
        }
        self.system = Some((manager, checks));
    }

    /// A feed, and my YouTube history to hide what I already watched.
    fn load_feed(&mut self, source: Source, title: String, filter: Filter) -> Vec<Effect> {
        let mut effects = self.load(source, title, filter, false, ListKind::Feed);
        if self.logged_in() && !self.show_watched {
            effects.push(Effect::LoadHistory);
        }
        effects
    }

    /// Hides or shows the watched videos of every feed.
    fn refilter_watched(&mut self) {
        for listing in &mut self.stack {
            filter_watched(listing, &self.watched, self.show_watched);
        }
    }

    fn back(&mut self) {
        if let Some(prompt) = self.prompt.take() {
            if prompt == Prompt::Filter {
                self.apply_filter("");
            }
            return;
        }
        if self.focus == Focus::List && self.listing().is_some_and(|l| !l.filter.is_empty()) {
            // The filter goes first; the next Esc leaves the list.
            self.apply_filter("");
            return;
        }
        if self.fullscreen {
            self.fullscreen = false;
            return;
        }
        if self.focus == Focus::List {
            if self.stack.len() > 1 {
                self.stack.pop();
            } else if self.sidebar {
                self.focus = Focus::Menu;
            }
        }
    }

    fn session_ready(&mut self, subs: Result<HashSet<String>, String>) -> Vec<Effect> {
        self.home_cache = None;
        match subs {
            Ok(subs) => {
                self.status = if self.logged_in() {
                    let (session, channels) = (self.tr("Sesión", "Login"), self.tr("canales", "channels"));
                    format!("{session}: {} · {} {channels}", self.session_label(), subs.len())
                } else {
                    self.tr("Sin sesión", "Not logged in").into()
                };
                self.subs = if !self.logged_in() && subs.is_empty() { self.local_ids() } else { subs };
                let mut effects = vec![Effect::SaveSubs(self.subs.clone())];
                // The feed waiting for them, unless something else is loading now.
                if let Some((pending, items, next)) = self.recheck.take()
                    && self.pending.is_none()
                    && self.loading.as_ref() == Some(&pending.title)
                {
                    let id = pending.id;
                    self.pending = Some(pending);
                    effects.extend(self.loaded(id, Ok(items), next));
                }
                effects
            }
            Err(error) => {
                self.status = error;
                if let Some((pending, ..)) = self.recheck.take()
                    && self.loading.as_ref() == Some(&pending.title)
                {
                    self.loading = None;
                }
                Vec::new()
            }
        }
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

    /// What the download menu offers for this video.
    pub fn download_menu(&self, id: &str) -> Vec<DownloadQuality> {
        DownloadQuality::menu(self.originals.get(id).copied())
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

    /// While the right-click menu is open it takes the moves, Enter and Esc;
    /// the rest (what arrives from the background) goes on as usual.
    fn in_context_menu(&mut self, action: &Action) -> Option<Vec<Effect>> {
        let menu = self.context.as_mut()?;
        let last = menu.items.len().saturating_sub(1);
        match *action {
            Action::Up => menu.selected = menu.selected.checked_sub(1).unwrap_or(last),
            Action::Down => menu.selected = if menu.selected >= last { 0 } else { menu.selected + 1 },
            Action::Select(i) => menu.selected = i.min(last),
            Action::Back => self.context = None,
            Action::Enter | Action::MenuPick(_) => {
                let i = if let Action::MenuPick(i) = *action { i } else { menu.selected };
                let item = self.context.take().and_then(|m| m.items.into_iter().nth(i));
                return Some(item.map(|item| self.update(item.action)).unwrap_or_default());
            }
            _ => return None,
        }
        Some(Vec::new())
    }

    fn open_context_menu(&mut self, x: u16, y: u16, row: bool) {
        // The video of the tab, not its related list.
        if !row && let Some(tab) = self.active_tab_mut() {
            tab.on_related = false;
        }
        let items = self.context_items();
        self.context = (!items.is_empty()).then_some(ContextMenu { at: (x, y), items, selected: 0 });
    }

    /// What the right-click menu offers for the selection (or the tab's video).
    fn context_items(&self) -> Vec<MenuItem> {
        let item = |es, en, key, action| MenuItem { label: self.tr(es, en).into(), key, action };
        let mut items = Vec::new();
        if self.amule_tab() == Some(AmuleTab::Search) {
            if matches!(self.listing().map(|l| &l.items), Some(Items::AmuleSearch(found)) if !found.is_empty()) {
                items.push(item("Descargar", "Download", "Enter", Action::Enter));
            }
            items.push(item("Editar la búsqueda", "Edit the search", "", Action::AmuleEditSearch));
            items.push(item("Búsqueda nueva", "New search", "/", Action::FocusSearch));
            items.push(item("Dónde buscar", "Where to look", "t", Action::ToggleHomeAll));
            items.push(item("Ordenar", "Sort", "o", Action::CycleSort));
            items.push(item("Cerrar la búsqueda", "Close the search", "x", Action::Trash));
            return items;
        }
        if let Some(tab) = self.active_tab() {
            if self.on_related() {
                items.push(item("Ver", "Play", "Enter", Action::Enter));
                items.push(item("Solo audio", "Sound only", "a", Action::Listen));
                items.extend(self.video_items());
                return items;
            }
            if tab.playback_failed {
                items.push(item("Reintentar", "Retry", "Enter", Action::Enter));
            } else if tab.ended {
                items.push(item("Volver a verlo", "Play it again", "Enter", Action::Enter));
            } else {
                items.push(item("Pausa / seguir", "Pause / resume", self.tr("espacio", "space"), Action::TogglePause));
                if !tab.playback.audio_only {
                    items.push(item("Pantalla completa", "Fullscreen", "f", Action::ToggleFullscreen));
                }
                items.push(item("Silenciar", "Mute", "m", Action::ToggleMute));
                items.push(item("Subtítulos sí / no", "Subtitles on / off", "j", Action::CycleSubtitles));
                items.push(item("Idioma y doblaje…", "Language and dubbing…", "o", Action::LanguageMenu));
                items.push(item("Cambiar la calidad", "Change the quality", "v", Action::CycleQuality));
                if tab.playback.video.is_some() {
                    items.push(item("Capítulos…", "Chapters…", "C", Action::ChaptersMenu));
                    items.push(item("Buscar lo que dice el video…", "Search what the video says…", "F", Action::TranscriptSearch));
                items.push(item("Resumen con IA", "AI summary", "S", Action::Summarize));
                    items.push(if tab.clip_start.is_some() {
                        item("Recortar: marcar el final", "Clip: mark the end", "X", Action::ClipMark)
                    } else {
                        item("Recortar un tramo: marcar el inicio", "Clip a part: mark the start", "X", Action::ClipMark)
                    });
                    items.push(item("Copiar el link en este minuto", "Copy the link at this moment", "Y", Action::CopyLink));
                }
            }
            if tab.playback.video.is_some() {
                items.push(if tab.playback.audio_only {
                    item("Volver al video", "Back to the video", "a", Action::Listen)
                } else {
                    item("Solo audio", "Sound only", "a", Action::Listen)
                });
                items.extend(self.video_items());
                if self.details_shown(tab) {
                    items.push(if self.config.ui.hide_related {
                        item("Mostrar los recomendados", "Show Up next", "", Action::ToggleRelated)
                    } else {
                        item("Ocultar los recomendados", "Hide Up next", "", Action::ToggleRelated)
                    });
                    items.push(if self.config.ui.comments_hidden() {
                        item("Mostrar los comentarios", "Show comments", "", Action::ToggleComments)
                    } else {
                        item("Ocultar los comentarios", "Hide comments", "", Action::ToggleComments)
                    });
                }
            }
            items.push(item("Cerrar la pestaña", "Close the tab", "Ctrl+y x", Action::CloseTab));
            return items;
        }
        let Some(listing) = self.listing().filter(|_| self.focus == Focus::List) else { return items };
        let selected = listing.selected;
        match &listing.items {
            Items::Videos(videos) if videos.get(selected).is_some() => {
                if listing.kind == ListKind::History {
                    items.push(item("Ver (sigue donde quedó)", "Play (resumes)", "Enter", Action::Enter));
                } else {
                    items.push(item("Ver", "Play", "Enter", Action::Enter));
                }
                items.push(item("Solo audio", "Sound only", "a", Action::Listen));
                items.extend(self.video_items());
                if listing.sortable() {
                    items.push(item("Ordenar la lista", "Sort the list", "o", Action::CycleSort));
                }
                if listing.kind == ListKind::Feed {
                    items.push(item("Ver un grupo de canales", "Show a group of channels", "U", Action::CycleGroup));
                }
                if listing.home && self.config.ui.home_all {
                    items.push(item("Solo de mis canales", "Only my channels", "t", Action::ToggleHomeAll));
                } else if listing.home {
                    items.push(item("Todo, como YouTube", "All, as on YouTube", "t", Action::ToggleHomeAll));
                }
                if listing.kind == ListKind::History {
                    items.push(item("Quitar del historial", "Remove from history", "x", Action::Trash));
                }
                if matches!(listing.kind, ListKind::MyPlaylist(_)) {
                    items.push(item("Quitar de esta lista", "Remove from this list", "x", Action::Trash));
                }
                if self.logged_in() {
                    let save = ("Ver más tarde (YouTube)", "Watch later (YouTube)");
                    items.push(item(save.0, save.1, "w", Action::YoutubeLater));
                }
            }
            Items::Results(hits) if hits.get(selected).is_some() => {
                items.push(item("Abrir", "Open", "Enter", Action::Enter));
            }
            Items::Channels(channels) if channels.get(selected).is_some() => {
                items.push(item("Ver sus videos", "Its videos", "Enter", Action::Enter));
                items.extend(self.subscribe_item());
            }
            Items::Playlists(playlists) if playlists.get(selected).is_some() => {
                items.push(item("Ver sus videos", "Its videos", "Enter", Action::Enter));
                if self.my_playlists_shown() {
                    items.push(item("Borrar la lista", "Delete the playlist", "x", Action::Trash));
                }
            }
            Items::Files(files, kind) if files.get(selected).is_some() => {
                items.push(match kind {
                    MediaKind::Music => item("Escuchar desde acá", "Play from here", "Enter", Action::Enter),
                    MediaKind::Video => item("Ver", "Play", "Enter", Action::Enter),
                });
                items.push(item("Marcar / desmarcar", "Mark / unmark", self.tr("espacio", "space"), Action::ToggleMark));
                items.push(item("Mover a otra carpeta", "Move to another folder", "m", Action::MoveFiles));
                items.push(item("Renombrar", "Rename", "r", Action::Rename));
                items.push(item("Filtrar la lista", "Filter the list", "/", Action::FocusSearch));
                items.push(item("Cambiar el orden", "Change the sort order", "o", Action::CycleSort));
                items.push(item("A la papelera", "To the trash", "x", Action::Trash));
            }
            Items::Downloads(downloads) => match downloads.get(selected).map(|d| &d.state) {
                Some(DownloadState::Done(_)) => {
                    items.push(item("Ver", "Play", "Enter", Action::Enter));
                    items.push(item("Mover a otra carpeta", "Move to another folder", "m", Action::MoveFiles));
                    items.push(item("Renombrar", "Rename", "r", Action::Rename));
                    items.push(item("Quitar de la lista", "Remove from the list", "x", Action::Trash));
                }
                Some(_) => items.push(item("Cancelar / quitar", "Cancel / remove", "x", Action::Trash)),
                None => {}
            },
            Items::Profiles(profiles) if profiles.get(selected).is_some() => {
                items.push(item("Usar esta sesión", "Use this login", "Enter", Action::Enter));
            }
            Items::Settings => items.push(item("Abrir", "Open", "Enter", Action::Enter)),
            Items::SettingsGroup(_) => items.push(item("Cambiar", "Change", "Enter", Action::Enter)),
            _ => {}
        }
        if self.stack.len() > 1 {
            items.push(item("Volver", "Back", "Esc", Action::Back));
        }
        items
    }

    /// What can be done with the selected YouTube video.
    fn video_items(&self) -> Vec<MenuItem> {
        let item = |es, en, key, action| MenuItem { label: self.tr(es, en).into(), key, action };
        let Some(video) = self.selected_video() else { return Vec::new() };
        let mut items = vec![
            if self.later.iter().any(|v| v.id == video.id) {
                item("Quitar de Ver después", "Remove from Watch later", "l", Action::ToggleLater)
            } else {
                item("Ver después", "Watch later", "l", Action::ToggleLater)
            },
            if self.queue.iter().any(|v| v.id == video.id) {
                item("Quitar de la cola", "Remove from the queue", "q", Action::ToggleQueue)
            } else {
                item("A la cola", "Add to the queue", "q", Action::ToggleQueue)
            },
            item("Descargar", "Download", "d", Action::Download),
            if self.ratings.get(&video.id) == Some(&Rating::Like) {
                item("Quitar el me gusta", "Remove the like", "g", Action::Rate(Rating::Like))
            } else {
                item("Me gusta", "Like", "g", Action::Rate(Rating::Like))
            },
        ];
        if self.selected_channel().is_some_and(|(_, _, url)| url.is_some()) {
            items.push(item("Ir al canal", "Go to the channel", "c", Action::OpenChannel));
        }
        items.push(item("Grupos de canales…", "Channel groups…", "u", Action::GroupMenu));
        items.extend(self.subscribe_item());
        items
    }

    /// Subscribe to (or leave) the selected channel, if there is one.
    fn subscribe_item(&self) -> Option<MenuItem> {
        let (id, ..) = self.selected_channel()?;
        let (es, en) = if self.subs.contains(&id) {
            ("Desuscribirse (pide confirmar)", "Unsubscribe (asks first)")
        } else {
            ("Suscribirse", "Subscribe")
        };
        Some(MenuItem { label: self.tr(es, en).into(), key: "s", action: Action::ToggleSubscription })
    }

    fn toggle_later(&mut self) -> Vec<Effect> {
        let Some(video) = self.selected_video().cloned() else { return Vec::new() };
        if let Some(i) = self.later.iter().position(|v| v.id == video.id) {
            self.later.remove(i);
            self.status =
                format!("🗑 {}: {}", self.tr("Quitado de Ver después", "Removed from Watch later"), video.title);
        } else {
            self.status = format!("🕒 {}: {}", self.tr("Guardado para después", "Saved for later"), video.title);
            self.later.insert(0, video);
        }
        for listing in self.stack.iter_mut().filter(|l| l.kind == ListKind::Later) {
            listing.items = Items::Videos(self.later.clone());
            listing.selected = listing.selected.min(self.later.len().saturating_sub(1));
        }
        vec![Effect::SaveLater(self.later.clone())]
    }

    fn toggle_queue(&mut self) {
        let Some(video) = self.selected_video().cloned() else { return };
        if let Some(i) = self.queue.iter().position(|v| v.id == video.id) {
            self.queue.remove(i);
            self.status = format!("🗑 {}: {}", self.tr("Quitado de la cola", "Removed from the queue"), video.title);
        } else {
            self.status = format!(
                "➕ {} ({}): {}",
                self.tr("En la cola", "Queued"),
                self.queue.len() + 1,
                video.title
            );
            self.queue.push(video);
        }
        self.sync_queue();
    }

    fn sync_queue(&mut self) {
        for listing in self.stack.iter_mut().filter(|l| l.kind == ListKind::Queue) {
            listing.items = Items::Videos(self.queue.clone());
            listing.selected = listing.selected.min(self.queue.len().saturating_sub(1));
        }
    }

    fn toggle_subscription(&mut self) -> Vec<Effect> {
        let Some((channel_id, name, _)) = self.selected_channel() else {
            if self.selected_video().is_some() {
                self.status = self.tr("Este video no tiene canal", "This video has no channel").into();
            }
            return Vec::new();
        };
        if self.subs.contains(&channel_id) {
            self.confirm = Some(Confirm::Unsubscribe { channel_id, name });
            Vec::new()
        } else if !self.logged_in() {
            let url = format!("https://www.youtube.com/channel/{channel_id}");
            self.status = format!("✓ {} {name}", self.tr("Suscripto en este equipo a", "Subscribed on this computer to"));
            self.subs.insert(channel_id.clone());
            self.local_channels.push(Channel { id: channel_id, name, url, ..Channel::default() });
            vec![Effect::SaveLocalChannels(self.local_channels.clone())]
        } else {
            self.status = format!("{} {name}…", self.tr("Suscribiendo a", "Subscribing to"));
            vec![Effect::Subscribe { channel_id, name, subscribe: true }]
        }
    }

    /// Without a login, the channels followed on this computer stand in.
    fn uses_local_channels(&self) -> bool {
        !self.logged_in() && !self.local_channels.is_empty()
    }

    fn local_ids(&self) -> HashSet<String> {
        self.local_channels.iter().map(|c| c.id.clone()).collect()
    }

    fn unsubscribe_locally(&mut self, channel_id: String, name: String) -> Vec<Effect> {
        self.local_channels.retain(|c| c.id != channel_id);
        let mut effects = self.apply(Action::SubscriptionDone { channel_id, name, result: Ok(false) });
        effects.push(Effect::SaveLocalChannels(self.local_channels.clone()));
        effects
    }

    /// The selected file of a local files list.
    fn selected_file(&self) -> Option<&LocalFile> {
        match self.stack.last() {
            Some(Listing { items: Items::Files(files, _) | Items::AmuleDone(files), selected, .. }) if self.active == 0 => files.get(*selected),
            _ => None,
        }
    }

    fn toggle_mark(&mut self) -> Vec<Effect> {
        if let Some(Listing { items: Items::Trash(entries), selected, .. }) = self.stack.last().filter(|_| self.active == 0) {
            let Some(entry) = entries.get(*selected) else { return Vec::new() };
            let key = PathBuf::from(&entry.id);
            if !self.marked.remove(&key) {
                self.marked.insert(key);
            }
            let marked = self.marked_trash().len();
            self.status = format!(
                "{marked} {}",
                self.tr("marcados · Enter: devolver · x: borrar para siempre", "marked · Enter: put back · x: delete for good")
            );
            return self.move_selection(1);
        }
        let Some(path) = self.selected_file().map(|f| f.path.clone()) else { return Vec::new() };
        if !self.marked.remove(&path) {
            self.marked.insert(path);
        }
        let marked = self.marked_files().len();
        self.status =
            format!("{marked} {}", self.tr("marcados · m: mover a una carpeta · x: a la papelera", "marked · m: move to a folder · x: to the trash"));
        self.move_selection(1)
    }

    /// The ids of the marked things of the trash on screen, in its order.
    pub(crate) fn marked_trash(&self) -> Vec<String> {
        match self.stack.last() {
            Some(Listing { items: Items::Trash(entries), .. }) if self.active == 0 => entries
                .iter()
                .filter(|e| self.marked.contains(&PathBuf::from(&e.id)))
                .map(|e| e.id.clone())
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The marked files of the shown list, in its order.
    pub(crate) fn marked_files(&self) -> Vec<PathBuf> {
        match self.stack.last() {
            Some(Listing { items: Items::Files(files, _) | Items::AmuleDone(files), .. }) if self.active == 0 => {
                files.iter().filter(|f| self.marked.contains(&f.path)).map(|f| f.path.clone()).collect()
            }
            _ => Vec::new(),
        }
    }

    /// The list of local files or downloads in front of me, if that is what is shown.
    fn local_list(&self) -> Option<&Listing> {
        self.stack.last().filter(|l| {
            self.active == 0 && self.focus == Focus::List && matches!(l.items, Items::Files(..) | Items::Downloads(..))
        })
    }

    /// The file of the selected row: a local file, or a finished download.
    fn selected_path(&self) -> Option<PathBuf> {
        let listing = self.local_list()?;
        match &listing.items {
            Items::Files(files, _) => files.get(listing.selected).map(|f| f.path.clone()),
            Items::Downloads(downloads) => match downloads.get(listing.selected).map(|d| &d.state) {
                Some(DownloadState::Done(path)) => Some(path.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    /// The history is on screen, with the keys: `/` searches in it.
    fn history_open(&self) -> bool {
        self.active == 0 && self.focus == Focus::List && self.listing().is_some_and(|l| l.kind == ListKind::History)
    }

    fn apply_filter(&mut self, query: &str) {
        if let Some(listing) = self.stack.last_mut().filter(|_| self.active == 0) {
            listing.set_filter(query);
        }
    }

    /// While the filter box is open the list follows what I type.
    fn narrow(&mut self) {
        if self.prompt == Some(Prompt::Filter) {
            let query = self.query.clone();
            self.apply_filter(&query);
        }
    }

    fn ask_move(&mut self) {
        let mut paths = self.marked_files();
        if paths.is_empty() {
            paths.extend(self.selected_path());
        }
        let Some(dir) = paths.first().and_then(|p| p.parent()).map(|p| p.display().to_string()) else {
            self.note_no_file();
            return;
        };
        self.start_prompt(Prompt::Move(paths), dir);
    }

    fn ask_rename(&mut self) {
        let Some(path) = self.selected_path() else {
            self.note_no_file();
            return;
        };
        let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.start_prompt(Prompt::Rename(path), name);
    }

    /// Only on a list of files, or on a finished download.
    fn note_no_file(&mut self) {
        if self.local_list().is_some() {
            self.status = self.tr("No hay un archivo para esto", "There is no file for this").into();
        }
    }

    /// Files moved or renamed: the lists, the marks and the downloads follow them.
    fn relocated(&mut self, outcome: Outcome) -> Vec<Effect> {
        let Outcome { moved, error } = outcome;
        for listing in &mut self.stack {
            listing.for_each_files(|files| {
                for file in files.iter_mut() {
                    if let Some((_, to)) = moved.iter().find(|(from, _)| *from == file.path) {
                        file.folder = folder_after(file, to);
                        file.name = to.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        file.path = to.clone();
                    }
                }
            });
        }
        let mut downloads_changed = false;
        for download in &mut self.downloads {
            if let DownloadState::Done(path) = &mut download.state
                && let Some((_, to)) = moved.iter().find(|(from, _)| from == path)
            {
                *path = to.clone();
                downloads_changed = true;
            }
        }
        for (from, to) in &moved {
            if self.marked.remove(from) {
                self.marked.insert(to.clone());
            }
        }
        let sort = self.file_sort;
        let selected_path = moved.first().map(|(_, to)| to.clone());
        for listing in &mut self.stack {
            listing.for_each_files(|files| sort.sort(files));
            if let (Some(path), Items::Files(files, _)) = (&selected_path, &listing.items)
                && let Some(i) = files.iter().position(|f| f.path == *path)
            {
                listing.selected = i;
            }
        }
        self.status = match error {
            Some(error) => format!("❌ {error}"),
            None => {
                let (done, one, many) =
                    (self.tr("Listo:", "Done:"), self.tr("archivo", "file"), self.tr("archivos", "files"));
                format!("✓ {done} {} {}", moved.len(), if moved.len() == 1 { one } else { many })
            }
        };
        if downloads_changed {
            self.sync_downloads();
            return vec![Effect::SaveDownloads(self.downloads.clone())];
        }
        Vec::new()
    }

    /// `p` on songs: asks which playlist they go to.
    /// `↑` `↓` / `Tab` in the prompt that adds to a playlist: take the name of the one
    /// before or after the one written (the first, or the last, when none is).
    fn step_music_list(&mut self, delta: i32) {
        if !matches!(self.prompt, Some(Prompt::AddToList(_))) || self.music_lists.is_empty() {
            return;
        }
        let count = self.music_lists.len() as i32;
        let current = self.music_lists.iter().position(|(n, _)| n.eq_ignore_ascii_case(self.query.trim()));
        let next = match current {
            Some(i) => (i as i32 + delta).rem_euclid(count),
            None if delta > 0 => 0,
            None => count - 1,
        };
        self.query = self.music_lists[next as usize].0.clone();
    }

    fn ask_add_to_list(&mut self) -> Vec<Effect> {
        let mut files = self.marked_files();
        if files.is_empty() {
            files.extend(self.selected_file().map(|f| f.path.clone()));
        }
        let music = matches!(self.listing(), Some(Listing { items: Items::Files(_, MediaKind::Music), .. }));
        if files.is_empty() || !music || self.active != 0 {
            self.status = self.tr("p: elegí canciones de Mi música", "p: pick songs in My music").into();
            return Vec::new();
        }
        self.start_prompt(Prompt::AddToList(files), String::new());
        vec![Effect::MusicListNames]
    }

    fn ask_delete_music_list(&mut self) {
        if let Some(Listing { items: Items::Playlists(lists), selected, .. }) = self.stack.last()
            && let Some(list) = lists.get(*selected)
        {
            self.confirm = Some(Confirm::DeleteMusicList { path: PathBuf::from(&list.id), name: list.title.clone() });
        }
    }

    /// `x` inside a playlist: the song leaves the list (its file stays).
    fn remove_from_music_list(&mut self) -> Vec<Effect> {
        let Some(Listing { kind: ListKind::MusicList(path), items: Items::Files(files, _), selected, .. }) = self.stack.last()
        else {
            return Vec::new();
        };
        match files.get(*selected) {
            Some(file) => vec![Effect::RemoveFromMusicList { path: path.clone(), file: file.path.clone() }],
            None => Vec::new(),
        }
    }

    fn music_list_changed(&mut self, result: Result<String, String>) -> Vec<Effect> {
        match result {
            Ok(done) => {
                // The songs that were marked are done with.
                self.marked.clear();
                let shown = self.active == 0
                    && self.stack.last().is_some_and(|l| matches!(l.kind, ListKind::MusicLists | ListKind::MusicList(_)));
                let again = if shown { self.reload() } else { Vec::new() };
                self.status = format!("✓ {done}");
                again
            }
            Err(error) => {
                self.status = format!("❌ {error}");
                Vec::new()
            }
        }
    }

    /// The aMule list is what is on screen.
    pub fn amule_on_screen(&self) -> bool {
        self.active == 0
            && self.prompt.is_none()
            && self.confirm.is_none()
            && self.stack.last().is_some_and(|l| matches!(l.items, Items::Amule(_)))
    }

    /// Which page of aMule is on screen, if any.
    pub fn amule_tab(&self) -> Option<AmuleTab> {
        if self.active != 0 || self.prompt.is_some() || self.confirm.is_some() {
            return None;
        }
        match self.stack.last()?.items {
            Items::Amule(_) => Some(AmuleTab::Downloads),
            Items::AmuleSearch(_) => Some(AmuleTab::Search),
            Items::AmuleServers(..) => Some(AmuleTab::Servers),
            Items::AmuleDone(_) => Some(AmuleTab::Done),
            Items::AmuleSettings(_) => Some(AmuleTab::Settings),
            _ => None,
        }
    }

    fn amule_servers_read(&mut self, result: Result<(Vec<crate::amule::Server>, Option<String>), String>) {
        let Some(listing) = self.stack.last_mut().filter(|l| matches!(l.items, Items::AmuleServers(..))) else { return };
        match result {
            Ok((mut servers, on)) => {
                crate::amule::sort_servers(&mut servers, self.amule_server_sort);
                self.amule_help.clear();
                listing.selected = listing.selected.min(servers.len().saturating_sub(1));
                listing.items = Items::AmuleServers(servers, on);
            }
            Err(_) if !self.amule_help.is_empty() => {}
            Err(error) => self.status = format!("❌ {error}"),
        }
    }

    /// What the list on screen needs to be read again (the downloads and the servers change on their own).
    pub fn amule_poll_effect(&self) -> Option<Effect> {
        match self.amule_tab()? {
            AmuleTab::Downloads => Some(Effect::PollAmule),
            AmuleTab::Servers => Some(Effect::ReadAmuleServers),
            _ => None,
        }
    }

    /// A finished download was found on disk: video or music plays in the player, other things are only located.
    fn amule_file(&mut self, result: Result<PathBuf, String>) -> Vec<Effect> {
        let path = match result {
            Ok(path) => path,
            Err(error) => {
                self.status = format!("❌ {error}");
                return Vec::new();
            }
        };
        let Some(kind) = crate::media::kind_of(&path) else {
            self.status = format!("{} {}", self.tr("No es video ni música; está en", "Not a video or music; it is in"), path.display());
            return Vec::new();
        };
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let size = std::fs::metadata(&path).map_or(0, |m| m.len());
        let file = LocalFile { path, name, folder: "P2P".into(), size };
        match Playback::local(&[file], 0, kind) {
            Some(playback) => self.play(playback),
            None => Vec::new(),
        }
    }

    /// The step-by-step guide is what is on screen (aMule does not answer).
    pub fn amule_guide_showing(&self) -> bool {
        !self.amule_help.is_empty()
            && match self.stack.last().map(|l| &l.items) {
                Some(Items::Amule(downloads)) => downloads.is_empty(),
                Some(Items::AmuleServers(servers, _)) => servers.is_empty(),
                Some(Items::AmuleSettings(overview)) => overview.is_none(),
                _ => false,
            }
    }

    /// What the tab on screen has now goes into its place in the list of tabs.
    fn amule_sync(&mut self) {
        let found = match self.stack.last().map(|l| &l.items) {
            Some(Items::AmuleSearch(found)) => Some(found.clone()),
            _ => None,
        };
        if self.amule_tab_at >= self.amule_tabs.len() {
            self.amule_tab_at = 0;
        }
        let tab = &mut self.amule_tabs[self.amule_tab_at];
        tab.query = self.amule_query.clone();
        tab.kind = self.amule_kind;
        tab.sort = self.amule_sort;
        if let Some(found) = found {
            tab.found = found;
        }
    }

    /// The tab at `amule_tab_at` takes the screen: its search, where it looks, its order and its results.
    fn amule_load(&mut self) {
        let tab = self.amule_tabs[self.amule_tab_at].clone();
        self.amule_query = tab.query;
        self.amule_kind = tab.kind;
        self.amule_sort = tab.sort;
        if let Some(listing) = self.stack.last_mut().filter(|l| matches!(l.items, Items::AmuleSearch(_))) {
            let n = tab.found.len();
            listing.items = Items::AmuleSearch(tab.found);
            listing.selected = 0;
            self.status = if n == 0 {
                String::new()
            } else {
                format!("{n} {}", self.tr("resultados · Enter descarga", "results · Enter downloads"))
            };
        }
    }

    /// Every search has a tab of its own, so the ones before stay there: a tab that has not
    /// searched anything yet is used again, any other one is left and a new one opens.
    fn start_amule_search(&mut self) {
        if !self.amule_query.is_empty() {
            self.amule_sync();
            self.amule_tabs.push(SearchTab { kind: self.amule_kind, ..SearchTab::default() });
            self.amule_tab_at = self.amule_tabs.len() - 1;
            self.amule_load();
        }
        self.start_prompt(Prompt::AmuleSearch, String::new());
    }

    fn amule_searched(&mut self, result: Result<Vec<crate::amule::SearchResult>, String>) {
        let Some(listing) = self.stack.last_mut().filter(|l| matches!(l.items, Items::AmuleSearch(_))) else { return };
        match result {
            Ok(mut found) => {
                crate::amule::sort_results(&mut found, self.amule_sort);
                let n = found.len();
                listing.selected = 0;
                listing.items = Items::AmuleSearch(found);
                self.amule_sync();
                self.status = if n == 0 {
                    self.tr("aMule no encontró nada (¿está conectado a la red?)", "aMule found nothing (is it connected to the network?)").into()
                } else {
                    format!("{n} {}", self.tr("resultados · Enter descarga", "results · Enter downloads"))
                };
            }
            Err(error) => self.status = format!("❌ {error}"),
        }
    }

    fn amule_overview(&mut self, result: Result<crate::amule::Overview, String>) {
        let Some(listing) = self.stack.last_mut().filter(|l| matches!(l.items, Items::AmuleSettings(_))) else { return };
        match result {
            Ok(overview) => listing.items = Items::AmuleSettings(Some(Box::new(overview))),
            Err(error) => self.status = format!("❌ {error}"),
        }
    }

    /// Enter on a row of the Settings tab: the two folders are typed, the last two rows act.
    fn amule_setting_enter(&mut self, row: usize) -> Vec<Effect> {
        let connected = match self.stack.last().map(|l| &l.items) {
            Some(Items::AmuleSettings(Some(o))) => o.status.connection.ed2k_connected || o.status.connection.kad_connected,
            _ => false,
        };
        match row {
            3 => {
                let now = match self.stack.last().map(|l| &l.items) {
                    Some(Items::AmuleSettings(Some(o))) => o.dirs.incoming.clone(),
                    _ => self.config.amule.incoming_dir.clone(),
                };
                self.start_prompt(Prompt::AmuleIncoming, now);
                Vec::new()
            }
            4 => {
                let now = match self.stack.last().map(|l| &l.items) {
                    Some(Items::AmuleSettings(Some(o))) => o.dirs.temp.clone(),
                    _ => self.config.amule.temp_dir.clone(),
                };
                self.start_prompt(Prompt::AmuleTemp, now);
                Vec::new()
            }
            5 => vec![Effect::AmuleNetworks(!connected)],
            6 => vec![Effect::AmuleClear],
            _ => Vec::new(),
        }
    }

    /// `x` in the aMule list: the selected download, out of the queue (asks first).
    fn ask_cancel_amule(&mut self) {
        let Some(Listing { items: Items::Amule(downloads), selected, .. }) = self.stack.last() else { return };
        if let Some(download) = downloads.get(*selected)
            && let Some(hash) = download.hash
        {
            self.confirm = Some(Confirm::CancelAmule { hash, name: download.name.clone() });
        }
    }

    /// Paused, resumed, cancelled or a link added: say it and read the queue again.
    fn amule_changed(&mut self, result: Result<String, String>) -> Vec<Effect> {
        match result {
            Ok(done) => {
                self.status = format!("✓ {done}");
                // Read quietly, so the selection stays where it was.
                if self.amule_on_screen() {
                    return vec![Effect::PollAmule];
                }
                if self.amule_tab() == Some(AmuleTab::Settings) {
                    return vec![Effect::AmuleOverview];
                }
                if self.amule_tab() == Some(AmuleTab::Servers) {
                    return vec![Effect::ReadAmuleServers];
                }
            }
            Err(error) => self.status = format!("❌ {error}"),
        }
        Vec::new()
    }

    /// The queue came back from a background read: the list on screen takes it, keeping its place.
    fn amule_polled(&mut self, result: Result<Vec<crate::amule::Download>, String>) {
        let Some(listing) = self.stack.last_mut().filter(|l| matches!(l.items, Items::Amule(_))) else { return };
        match result {
            Ok(mut downloads) => {
                crate::amule::sort_downloads(&mut downloads, self.amule_download_sort);
                self.amule_help.clear();
                listing.selected = listing.selected.min(downloads.len().saturating_sub(1));
                listing.items = Items::Amule(downloads);
            }
            // The guide is up: the reason is on screen already, and the list comes by itself once aMule answers.
            Err(_) if !self.amule_help.is_empty() => {}
            Err(error) => self.status = format!("❌ {error}"),
        }
    }

    /// `x` in the trash: the selected thing, for good (asks first).
    fn ask_purge_selected(&mut self) {
        let Some(Listing { items: Items::Trash(entries), selected, .. }) = self.stack.last() else { return };
        let marked = self.marked_trash();
        if !marked.is_empty() {
            let bytes = entries.iter().filter(|e| marked.contains(&e.id)).map(|e| e.size).sum();
            let what = format!("{} {}", marked.len(), self.tr("marcados", "marked"));
            self.confirm = Some(Confirm::PurgeTrash { ids: marked, what, bytes });
        } else if let Some(entry) = entries.get(*selected) {
            self.confirm =
                Some(Confirm::PurgeTrash { ids: vec![entry.id.clone()], what: entry.name.clone(), bytes: entry.size });
        }
    }

    /// `E` in the trash: all of it, for good (asks first).
    fn ask_empty_trash(&mut self) {
        let Some(Listing { items: Items::Trash(entries), .. }) = self.stack.last().filter(|_| self.active == 0) else {
            return;
        };
        if entries.is_empty() {
            self.status = self.tr("La papelera ya está vacía", "The trash is already empty").into();
            return;
        }
        let what = format!("{} {}", entries.len(), self.tr("cosas (toda la papelera)", "items (the whole trash)"));
        self.confirm = Some(Confirm::PurgeTrash {
            ids: entries.iter().map(|e| e.id.clone()).collect(),
            what,
            bytes: entries.iter().map(|e| e.size).sum(),
        });
    }

    /// Restored or purged: say it and read the trash again.
    fn trash_changed(&mut self, result: Result<String, String>) -> Vec<Effect> {
        match result {
            Ok(done) => {
                self.marked.clear();
                let again = if self.active == 0 && self.stack.last().is_some_and(|l| matches!(l.items, Items::Trash(_))) {
                    self.reload()
                } else {
                    Vec::new()
                };
                self.status = format!("✓ {done}");
                return again;
            }
            Err(error) => self.status = format!("❌ {error}"),
        }
        Vec::new()
    }

    fn ask_trash(&mut self) {
        let mut paths = self.marked_files();
        if paths.is_empty() {
            paths.extend(self.selected_file().map(|f| f.path.clone()));
        }
        if !paths.is_empty() {
            self.confirm = Some(Confirm::Trash(paths));
        }
    }

    fn selected_playlist(&self) -> Option<&crate::domain::Playlist> {
        match self.listing() {
            Some(Listing { items: Items::Playlists(playlists), selected, .. }) if self.focus == Focus::List => {
                playlists.get(*selected)
            }
            _ => None,
        }
    }

    /// The id of my playlist whose videos are on screen.
    pub(crate) fn my_playlist_open(&self) -> Option<&str> {
        match self.listing() {
            Some(Listing { kind: ListKind::MyPlaylist(id), .. }) if self.active == 0 => Some(id),
            _ => None,
        }
    }

    fn ask_remove_from_playlist(&mut self) {
        let Some(playlist) = self.my_playlist_open().map(str::to_owned) else { return };
        let Some(video) = self.selected_video() else { return };
        let (video, title) = (video.id.clone(), video.title.clone());
        self.confirm = Some(Confirm::RemoveFromPlaylist { playlist, video, title });
    }

    fn youtube_later(&mut self) -> Vec<Effect> {
        let Some(video) = self.selected_video() else { return Vec::new() };
        let (video, title) = (video.id.clone(), video.title.clone());
        if !self.logged_in() {
            self.status = self
                .tr(
                    "Sin sesión: l lo guarda en el Ver después de tubetui",
                    "Not logged in: l saves it to tubetui's own Watch later",
                )
                .into();
            return Vec::new();
        }
        self.status = format!("{} {title}…", self.tr("Guardando en YouTube:", "Saving on YouTube:"));
        vec![Effect::EditPlaylist { playlist: "WL".into(), video, title, add: true }]
    }

    fn playlist_edited(&mut self, playlist: String, video: String, title: String, added: bool, result: Result<(), String>) {
        if let Err(e) = result {
            self.status = format!("{}: {e}", self.tr("No se pudo cambiar la lista", "Couldn't change the list"));
            return;
        }
        self.status = match added {
            true => format!("✓ {} {title}", self.tr("En Ver más tarde de YouTube:", "In YouTube's Watch later:")),
            false => format!("✓ {} {title}", self.tr("Quitado de la lista:", "Removed from the list:")),
        };
        if added {
            return;
        }
        for listing in &mut self.stack {
            if matches!(&listing.kind, ListKind::MyPlaylist(id) if *id == playlist)
                && let Items::Videos(videos) = &mut listing.items
            {
                videos.retain(|v| v.id != video);
                listing.selected = listing.selected.min(videos.len().saturating_sub(1));
            }
        }
    }

    /// The list on screen is "My playlists": a channel's or a search's aren't mine to delete.
    pub(crate) fn my_playlists_shown(&self) -> bool {
        self.opened == Some(Section::MisListas) && self.stack.len() == 1
    }

    fn ask_delete_playlist(&mut self) {
        if !self.my_playlists_shown() {
            return;
        }
        let Some(playlist) = self.selected_playlist() else { return };
        // Liked videos and Watch later are YouTube's own: they can't go.
        if matches!(playlist.id.as_str(), "LL" | "WL") {
            self.status = self
                .tr("Esa lista es de YouTube: no se puede borrar", "That list is YouTube's: it can't be deleted")
                .into();
            return;
        }
        let (id, title) = (playlist.id.clone(), playlist.title.clone());
        self.confirm = Some(Confirm::DeletePlaylist { id, title });
    }

    fn playlist_deleted(&mut self, id: String, title: String, result: Result<(), String>) {
        if let Err(error) = result {
            self.status = format!("❌ {} {title}: {error}", self.tr("No se pudo borrar", "Could not delete"));
            return;
        }
        for listing in &mut self.stack {
            if let Items::Playlists(playlists) = &mut listing.items {
                playlists.retain(|p| p.id != id);
                listing.selected = listing.selected.min(playlists.len().saturating_sub(1));
            }
        }
        self.status = format!("🗑 {} {title}", self.tr("Lista borrada:", "Playlist deleted:"));
    }

    fn trashed(&mut self, result: Result<Vec<PathBuf>, String>) {
        let paths = match result {
            Ok(paths) => paths,
            Err(error) => {
                self.status = format!(
                    "❌ {} {error}",
                    self.tr("No se pudo mandar a la papelera:", "Could not move to the trash:")
                );
                return;
            }
        };
        for listing in &mut self.stack {
            listing.for_each_files(|files| files.retain(|f| !paths.contains(&f.path)));
            let shown = listing.items.len();
            listing.selected = listing.selected.min(shown.saturating_sub(1));
        }
        self.marked.retain(|p| !paths.contains(p));
        let (sent, recover) = (
            self.tr("a la papelera", "moved to the trash"),
            self.tr("(siguen ocupando disco: se recuperan o se borran en Papelera)", "(they still use disk: restore or delete them in Trash)"),
        );
        self.status = format!("🗑 {} {sent} {recover}", paths.len());
    }

    fn rate(&mut self, rating: Rating) -> Vec<Effect> {
        let Some(video) = self.selected_video() else { return Vec::new() };
        if !self.logged_in() {
            let hint =
                self.tr("Sin sesión: elegí un navegador en Configuración", "Not logged in: pick a browser in Settings");
            self.status = hint.into();
            return Vec::new();
        }
        let (id, title) = (video.id.clone(), video.title.clone());
        let current = self.ratings.get(&id).copied().unwrap_or_default();
        let rating = if current == rating { Rating::None } else { rating };
        vec![Effect::Rate { video: id, title, rating }]
    }

    fn rated(&mut self, video: String, title: String, rating: Rating, result: Result<(), String>) {
        if let Err(error) = result {
            self.status = format!("❌ {} {title}: {error}", self.tr("No se pudo votar", "Could not vote on"));
            return;
        }
        let done = match rating {
            Rating::Like => self.tr("👍 Te gusta", "👍 Liked"),
            Rating::Dislike => self.tr("👎 No te gusta", "👎 Disliked"),
            Rating::None => self.tr("Voto quitado", "Vote taken back"),
        };
        self.status = format!("{done}: {title}");
        self.ratings.insert(video, rating);
    }

    fn subscription_done(&mut self, channel_id: String, name: String, result: Result<bool, String>) -> Vec<Effect> {
        match result {
            Ok(true) => {
                self.subs.insert(channel_id);
                self.status = format!("🔔 {}: {name}", self.tr("Suscripto", "Subscribed"));
            }
            Ok(false) => {
                self.subs.remove(&channel_id);
                self.status = format!("🔕 {}: {name}", self.tr("Desuscripto", "Unsubscribed"));
                for listing in self.stack.iter_mut().filter(|l| l.kind == ListKind::MyChannels) {
                    if let Items::Channels(channels) = &mut listing.items {
                        channels.retain(|c| c.id != channel_id);
                        listing.selected = listing.selected.min(channels.len().saturating_sub(1));
                    }
                }
            }
            Err(error) => {
                let failed = self.tr("No se pudo cambiar la suscripción a", "Could not change the subscription to");
                self.status = format!("❌ {failed} {name}: {error}");
                return Vec::new();
            }
        }
        vec![Effect::SaveSubs(self.subs.clone())]
    }

    fn listen(&mut self) -> Vec<Effect> {
        if !self.on_related()
            && let Some(tab) = self.active_tab_mut().filter(|t| t.playback.video.is_some())
        {
            tab.playback.audio_only = !tab.playback.audio_only;
            if tab.ended {
                return self.replay();
            }
            let (id, playback) = (tab.id, tab.playback.clone());
            self.fullscreen = false;
            self.status = if playback.audio_only {
                self.tr("🎧 Solo audio · a vuelve al video", "🎧 Sound only · a brings the video back")
            } else {
                self.tr("Volviendo al video…", "Bringing the video back…")
            }
            .into();
            return vec![Effect::Reopen(id, playback)];
        }
        let Some(video) = self.selected_video().cloned() else { return Vec::new() };
        self.play(Playback { audio_only: true, ..Playback::youtube(video) })
    }

    fn open_playlist(&mut self, playlist: crate::domain::Playlist) -> Vec<Effect> {
        let title = playlist.name(self.lang()).to_owned();
        // "Liked videos" is changed by liking, not by editing the list.
        let kind = match self.my_playlists_shown() && playlist.id != "LL" {
            true => ListKind::MyPlaylist(playlist.id.clone()),
            false => ListKind::Plain,
        };
        let effects = self.load(Source::Playlist(playlist.id), title, Filter::None, true, kind);
        if let Some(pending) = &mut self.pending {
            pending.keep_shorts = true;
        }
        effects
    }

    /// Another page of the channel on screen (Videos, Shorts, Live, Playlists).
    fn open_channel_tab(&mut self, channel: ChannelRef, tab: ChannelTab) -> Vec<Effect> {
        self.open_channel_tab_as(channel, tab, ChannelOrder::Latest)
    }

    /// The same, in the order YouTube offers (`o`): popular and oldest are asked to InnerTube.
    fn open_channel_tab_as(&mut self, channel: ChannelRef, tab: ChannelTab, order: ChannelOrder) -> Vec<Effect> {
        let url = channel.url.clone();
        let source = match (tab, order) {
            (ChannelTab::Videos, ChannelOrder::Latest) => Source::Channel(url),
            (tab, ChannelOrder::Latest) | (tab @ ChannelTab::Playlists, _) => Source::ChannelTab { url, tab },
            _ => Source::ChannelSorted { url, tab, order },
        };
        let name = channel.name.clone();
        let effects = self.load(source, name, Filter::None, false, ListKind::Channel(channel));
        if let Some(pending) = &mut self.pending {
            pending.tab = Some(tab);
            pending.order = order;
        }
        effects
    }

    fn open_channel(&mut self) -> Vec<Effect> {
        match self.selected_channel() {
            Some((_, name, Some(url))) => {
                self.active = 0;
                self.open_channel_list(name, url)
            }
            _ => {
                if self.selected_video().is_some() {
                    self.status = self.tr("Este video no tiene canal", "This video has no channel").into();
                }
                Vec::new()
            }
        }
    }

    fn open_channel_list(&mut self, name: String, url: String) -> Vec<Effect> {
        let kind = ListKind::Channel(ChannelRef { name: name.clone(), url: url.clone() });
        self.load(Source::Channel(url), name, Filter::None, true, kind)
    }

    fn play(&mut self, mut playback: Playback) -> Vec<Effect> {
        // Local music plays behind the list, in the player panel: no tab to go to.
        let music = playback.video.is_none() && playback.audio_only;
        if let Some(i) = self.tabs.iter().position(|t| t.playback.queue.first() == playback.queue.first()) {
            if !music {
                self.active = i + 1;
            }
            return Vec::new();
        }
        // Like a TV: the new video takes the place of whatever was playing.
        let mut closed = Vec::new();
        if music && let Some(old) = self.music.take() {
            self.remove_tab(old);
            closed.push(Effect::Close(old));
        }
        let before = self.active_tab().map(|t| t.id);
        if self.config.player.one_video && !music {
            for id in self.tabs.iter().map(|t| t.id).collect::<Vec<_>>() {
                self.remove_tab(id);
                closed.push(Effect::Close(id));
            }
        }
        // Full of tabs: one that already ended (its window was closed, or it
        // reached the end) makes room, the oldest first.
        if self.tabs.len() >= self.config.ui.max_tabs
            && let Some(old) = self.tabs.iter().find(|t| t.ended && Some(t.id) != self.music).map(|t| t.id)
        {
            self.remove_tab(old);
            closed.push(Effect::Close(old));
        }
        if self.tabs.len() >= self.config.ui.max_tabs {
            let (max, close) = (
                self.tr("Máximo de", "At most"),
                self.tr("pestañas: cerrá una con Ctrl+y + x", "tabs: close one with Ctrl+y + x"),
            );
            self.status = format!("{max} {} {close}", self.config.ui.max_tabs);
            return Vec::new();
        }
        let id = TabId(self.next_tab);
        self.next_tab += 1;
        let mut history = Vec::new();
        if let Some(video) = &playback.video {
            playback.start = playback.start.or_else(|| self.resume_at(&video.id));
            if let Some(start) = playback.start {
                self.status = format!("⏯ {} {}", self.tr("Sigue desde", "Resuming at"), clock(start));
            }
            history = self.remember(video.clone(), playback.start);
        }
        self.tabs.push(Tab::new(id, playback.clone()));
        self.active = self.tabs.len();
        if music {
            self.music = Some(id);
            self.active = before.and_then(|b| self.tabs.iter().position(|t| t.id == b)).map_or(0, |i| i + 1);
        }
        let mut effects = closed;
        effects.push(Effect::Open(id, playback.clone()));
        // Details fetched ahead while the selection rested on the video.
        let prefetched = playback.video.as_ref().and_then(|v| self.prefetched.take_if(|p| p.video == v.id));
        let has_prefetch = prefetched.is_some();
        if let Some(video) = &playback.video {
            self.watched.insert(video.id.clone());
            if prefetched.as_ref().is_none_or(|p| p.watch.is_none()) {
                effects.push(Effect::Watch { tab: id, video: video.id.clone() });
            }
            if self.config.ui.keep_history {
                effects.push(Effect::SaveWatched(video.id.clone()));
            }
        }
        if let Some(p) = prefetched {
            if let Some(watch) = p.watch {
                if let Some(rating) = watch.rating {
                    if let Some(video) = &playback.video {
                        self.ratings.insert(video.id.clone(), rating);
                    }
                }
                let token = watch.comments_token.clone();
                if let Some(tab) = self.tabs.last_mut() {
                    tab.watch = Some(watch);
                    tab.segments = p.segments;
                }
                if let Some(token) = token {
                    effects.push(Effect::Comments { tab: id, token });
                }
            } else if let Some(tab) = self.tabs.last_mut() {
                tab.segments = p.segments;
            }
        }
        effects.extend(history);
        if !has_prefetch {
            if let Some(video) = playback.video.as_ref().filter(|_| self.config.player.sponsorblock) {
                effects.push(Effect::Segments { tab: id, video: video.id.clone() });
            }
        }
        effects
    }

    /// The tab of the music playing behind the list, if it is still there.
    fn music_tab(&self) -> Option<&Tab> {
        let id = self.music?;
        self.tabs.iter().find(|t| t.id == id)
    }

    /// The player panel shows: music is playing and the list is what is on screen.
    pub fn music_panel(&self) -> bool {
        // "Mis videos" has no use for it: the music plays on, out of sight.
        let videos = matches!(self.listing().map(|l| &l.items), Some(Items::Files(_, MediaKind::Video)));
        self.active == 0 && !videos && self.music_tab().is_some()
    }

    fn music_command(&mut self, command: PlayerCommand) -> Vec<Effect> {
        self.music_tab().map(|t| Effect::Command(t.id, command)).into_iter().collect()
    }

    /// Pause or resume; a finished queue starts again from the top.
    fn music_pause(&mut self) -> Vec<Effect> {
        let Some(tab) = self.music_tab() else { return Vec::new() };
        if tab.ended {
            let (id, playback) = (tab.id, tab.playback.clone());
            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                tab.ended = false;
            }
            return vec![Effect::Open(id, playback)];
        }
        self.music_command(PlayerCommand::TogglePause)
    }

    /// Stop: the music ends and the panel goes away.
    fn music_stop(&mut self) -> Vec<Effect> {
        let Some(id) = self.music_tab().map(|t| t.id) else { return Vec::new() };
        self.remove_tab(id);
        self.vis.clear();
        vec![Effect::Close(id)]
    }

    /// `Ctrl+y r`: the video of the tab starts again at the same second, or the
    /// list on screen is asked for again.
    fn reload(&mut self) -> Vec<Effect> {
        if self.active_tab().is_some() {
            if self.active_tab().is_some_and(|t| t.ended) {
                return self.replay();
            }
            self.status = self.tr("Recargando el video…", "Reloading the video…").into();
            return self.command(PlayerCommand::Quality(self.config.player.max_height));
        }
        let Some(listing) = self.stack.last() else {
            self.status = self.tr("No hay nada que recargar", "Nothing to reload").into();
            return Vec::new();
        };
        let Some(origin) = listing.origin.clone() else {
            self.status = self.tr("Esta vista no se recarga", "This view cannot be reloaded").into();
            return Vec::new();
        };
        let (tab, order) = (listing.channel_tab, listing.channel_order);
        let id = self.next_request;
        self.next_request += 1;
        self.status = format!("{} {}…", self.tr("Recargando", "Reloading"), origin.title);
        self.loading = Some(origin.title.clone());
        // `tab` makes the new list take the place of this one, with the stack under it kept.
        self.pending = Some(Pending { id, tab: Some(tab), order, push: false, ..origin.clone() });
        let effect = match origin.effect {
            Some(Effect::Load { source, limit, .. }) => Effect::Load { id, source, limit },
            Some(Effect::ScanMedia { kind, .. }) => Effect::ScanMedia { id, kind },
            Some(Effect::ListTrash { .. }) => Effect::ListTrash { id },
            Some(Effect::ListAmule { .. }) => Effect::ListAmule { id },
            Some(Effect::ListMusicLists { .. }) => Effect::ListMusicLists { id },
            Some(Effect::ReadMusicList { path, .. }) => Effect::ReadMusicList { id, path },
            Some(Effect::Search { query, .. }) => Effect::Search { id, query, next: None },
            _ => return Vec::new(),
        };
        vec![effect]
    }

    /// Plays the closed video of the active tab again, from where it was left.
    fn replay(&mut self) -> Vec<Effect> {
        let resume = self.active_tab().and_then(|t| t.playback.video.as_ref()).and_then(|v| self.resume_at(&v.id));
        let Some(tab) = self.active_tab_mut().filter(|t| t.ended) else { return Vec::new() };
        let retry = std::mem::take(&mut tab.playback_failed);
        tab.ended = false;
        tab.on_related = false;
        tab.skipped.clear();
        tab.playback.start = if retry { resume.or(tab.playback.start) } else { resume };
        let (id, playback) = (tab.id, tab.playback.clone());
        if retry {
            self.status.clear();
        } else if let Some(start) = resume {
            self.status = format!("⏯ {} {}", self.tr("Sigue desde", "Resuming at"), clock(start));
        }
        vec![Effect::Open(id, playback)]
    }

    /// Plays the first unwatched Up next video in the same tab, if any.
    fn autoplay(&mut self, id: TabId) -> Option<Vec<Effect>> {
        let index = self.tabs.iter().position(|t| t.id == id)?;
        if self.tabs[index].playback.video.is_none() {
            return None;
        }
        let current = self.tabs[index].playback.video.as_ref().map(|v| v.id.clone());
        let open: Vec<String> =
            self.tabs.iter().filter_map(|t| t.playback.video.as_ref().map(|v| v.id.clone())).collect();
        // What I lined up goes before what YouTube suggests.
        let queued = self.queue.iter().find(|v| Some(&v.id) != current.as_ref() && !open.contains(&v.id)).cloned();
        let next = match queued {
            Some(video) => video,
            None if !self.config.player.autoplay => return None,
            None => self.tabs[index]
                .related_videos()
                .iter()
                .filter(|v| Some(&v.id) != current.as_ref())
                .filter(|v| !open.contains(&v.id))
                .find(|v| !self.watched.contains(&v.id))
                .or_else(|| self.tabs[index].related_videos().first())
                .cloned()?,
        };
        let start = self.resume_at(&next.id);
        let status = format!("▶ {}: {}", self.tr("A continuación", "Up next"), next.title);
        let history = self.remember(next.clone(), start);
        self.watched.insert(next.id.clone());
        let sponsorblock = self.config.player.sponsorblock;
        self.fullscreen = false;
        // Details fetched ahead while the video was up next.
        let prefetched = self.prefetched.take_if(|p| p.video == next.id);
        if let Some(rating) = prefetched.as_ref().and_then(|p| p.watch.as_ref()).and_then(|w| w.rating) {
            self.ratings.insert(next.id.clone(), rating);
        }
        let has_prefetch = prefetched.is_some();
        let (token, watch, segments) = match prefetched {
            Some(p) => (p.watch.as_ref().and_then(|w| w.comments_token.clone()), p.watch, p.segments),
            None => (None, None, Vec::new()),
        };
        let has_watch = watch.is_some();
        let playback = {
            let tab = &mut self.tabs[index];
            tab.playback = Playback::youtube(next.clone());
            tab.playback.start = start;
            tab.related = 0;
            tab.on_related = false;
            tab.skipped.clear();
            tab.comments = None;
            tab.comments_from = 0;
            tab.ended = false;
            tab.watch = watch;
            tab.segments = segments;
            tab.playback.clone()
        };
        self.status = status;
        let mut effects = vec![Effect::Open(id, playback)];
        if has_watch {
            if let Some(token) = token {
                effects.push(Effect::Comments { tab: id, token });
            }
        } else {
            effects.push(Effect::Watch { tab: id, video: next.id.clone() });
        }
        if self.config.ui.keep_history {
            effects.push(Effect::SaveWatched(next.id.clone()));
        }
        effects.extend(history);
        if !has_prefetch && sponsorblock {
            effects.push(Effect::Segments { tab: id, video: next.id });
        }
        Some(effects)
    }

    /// Where I left `id`, if it is worth resuming.
    pub fn resume_at(&self, id: &str) -> Option<u32> {
        self.history.iter().find(|e| e.video.id == id).and_then(|e| e.position)
    }

    /// Puts `video` first in the history.
    fn remember(&mut self, video: Video, position: Option<u32>) -> Vec<Effect> {
        // Playing a queued video takes it off the queue.
        if self.queue.iter().any(|v| v.id == video.id) {
            self.queue.retain(|v| v.id != video.id);
            self.sync_queue();
        }
        if !self.config.ui.keep_history {
            return Vec::new();
        }
        self.history.retain(|e| e.video.id != video.id);
        self.history.insert(0, HistoryEntry { video, at: self.clock, position });
        self.history.truncate(HISTORY_MAX);
        self.sync_history();
        vec![Effect::SaveHistory(self.history.clone())]
    }

    /// Takes the selected video out of the history.
    fn forget_selected(&mut self) -> Vec<Effect> {
        let Some(video) = self.selected_video().cloned() else { return Vec::new() };
        let on_youtube = self.youtube_history.iter().any(|e| e.video.id == video.id);
        self.history.retain(|e| e.video.id != video.id);
        self.youtube_history.retain(|e| e.video.id != video.id);
        self.sync_history();
        self.status = format!("🗑 {}: {}", self.tr("Quitado del historial", "Removed from history"), video.title);
        if on_youtube {
            let note = self.tr("(en YouTube sigue en tu historial)", "(still in your YouTube history)");
            self.status = format!("{} {note}", self.status);
        }
        vec![Effect::SaveHistory(self.history.clone())]
    }

    /// What "Mis recomendados" shows, and how to switch.
    fn home_mode(&self) -> &'static str {
        if self.config.ui.home_all {
            self.tr(
                "todo lo que recomienda YouTube (t: solo mis canales)",
                "all YouTube recommends (t: only my channels)",
            )
        } else {
            self.tr("solo de mis canales (t: todo, como YouTube)", "only my channels (t: all, as on YouTube)")
        }
    }

    /// "Historial": what I watched in tubetui and on YouTube, newest first.
    pub fn history_entries(&self) -> Vec<HistoryEntry> {
        let mut entries = self.history.clone();
        let mine: HashSet<&str> = self.history.iter().map(|e| e.video.id.as_str()).collect();
        entries.extend(self.youtube_history.iter().filter(|e| !mine.contains(e.video.id.as_str())).cloned());
        entries.sort_by_key(|e| std::cmp::Reverse(e.at));
        entries
    }

    /// When I last watched `id`, in tubetui or on YouTube.
    pub fn watched_at(&self, id: &str) -> Option<i64> {
        let local = self.history.iter().find(|e| e.video.id == id).map(|e| e.at);
        local.or_else(|| self.youtube_history.iter().find(|e| e.video.id == id).map(|e| e.at))
    }

    /// Shown history lists follow `self.history`, the selection staying on its video.
    /// Live videos, then the recent ones of my favorite channels, then the rest.
    fn favorites_first(&self, videos: &mut [Video]) {
        let recent = self.clock - FAVORITE_FRESH_DAYS * 86_400;
        videos.sort_by_key(|v| match v.live {
            crate::domain::Live::Now => 0,
            _ if self.is_favorite(v) && v.published.is_some_and(|t| t >= recent) => 1,
            _ => 2,
        });
    }

    /// A video from one of the channels I watch most.
    pub fn is_favorite(&self, video: &Video) -> bool {
        video.channel_id.as_ref().is_some_and(|c| self.favorites.contains(c))
    }

    /// Counts again what I watched of each channel (after the history changes).
    pub fn refresh_favorites(&mut self) {
        self.channel_views = crate::domain::channel_views(&self.history, self.clock - FAVORITE_DAYS * 86_400);
        self.favorites = if self.config.ui.favorites_first {
            crate::domain::favorite_channels(&self.channel_views, FAVORITE_MIN, FAVORITES_MAX)
        } else {
            HashSet::new()
        };
    }

    fn sync_history(&mut self) {
        self.refresh_favorites();
        let videos: Vec<Video> = self.history_entries().into_iter().map(|e| e.video).collect();
        for listing in self.stack.iter_mut().filter(|l| l.kind == ListKind::History) {
            let current = match &listing.items {
                Items::Videos(shown) => shown.get(listing.selected).map(|v| v.id.clone()),
                _ => None,
            };
            let at = listing.selected;
            let filter = std::mem::take(&mut listing.filter);
            listing.source = None;
            listing.items = Items::Videos(videos.clone());
            listing.set_filter(&filter);
            let Items::Videos(shown) = &listing.items else { continue };
            listing.selected = current
                .and_then(|id| shown.iter().position(|v| v.id == id))
                .unwrap_or(at.min(shown.len().saturating_sub(1)));
        }
    }

    /// The first check only learns what is there; later ones tell what is new.
    fn subs_polled(&mut self, result: Result<Vec<Video>, String>) -> Vec<Effect> {
        let Ok(videos) = result else { return Vec::new() };
        let videos: Vec<Video> = videos
            .into_iter()
            .filter(|v| v.live != crate::domain::Live::Upcoming && !(self.config.ui.hide_shorts && v.short))
            .collect();
        let Some(known) = &mut self.known_subs else {
            self.known_subs = Some(videos.into_iter().map(|v| v.id).collect());
            return Vec::new();
        };
        let mut new: Vec<Video> =
            videos.into_iter().filter(|v| known.insert(v.id.clone()) && !self.watched.contains(&v.id)).collect();
        if new.is_empty() {
            return Vec::new();
        }
        // My favorite channels are named first.
        new.sort_by_key(|v| !self.is_favorite(v));
        let star = |v: &Video| if self.is_favorite(v) { "⭐ " } else { "" };
        let message = match new.as_slice() {
            [one] => format!("🔔 {}{}: {}", star(one), one.channel, one.title),
            [first, ..] if self.is_favorite(first) => format!(
                "🔔 ⭐ {}: {} (+{} {})",
                first.channel,
                first.title,
                new.len() - 1,
                self.tr("más de tus canales", "more from your channels")
            ),
            many => format!(
                "🔔 {} {}",
                many.len(),
                self.tr("videos nuevos de tus canales", "new videos from your channels")
            ),
        };
        self.status = format!("{message} · {}", self.tr("mirá Suscripciones", "see Subscriptions"));
        self.fresh.extend(new);
        vec![Effect::Notify(message)]
    }

    fn start_download(&mut self, quality: Option<DownloadQuality>) -> Vec<Effect> {
        let Some(video) = self.selected_video().cloned() else { return Vec::new() };
        let running = |d: &Download| d.video.id == video.id && matches!(d.state, DownloadState::Running { .. });
        if self.downloads.iter().any(running) {
            self.status = format!("⬇ {}: {}", self.tr("Ya se está descargando", "Already downloading"), video.title);
            return Vec::new();
        }
        let id = self.next_download;
        self.next_download += 1;
        let state = DownloadState::Running { permille: 0, speed: String::new(), eta: String::new() };
        self.downloads.insert(0, Download { id, video: video.clone(), state });
        self.sync_downloads();
        let see = self.tr("mirá Descargas", "see Downloads");
        self.status = format!("⬇ {}: {} · {see}", self.tr("Descargando", "Downloading"), video.title);
        vec![Effect::Download { id, video, clip: None, quality }]
    }

    fn downloaded(&mut self, id: u64, result: Result<PathBuf, String>) -> Vec<Effect> {
        let lang = self.lang();
        let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) else { return Vec::new() };
        if d.state == DownloadState::Cancelled {
            return Vec::new();
        }
        self.status = match &result {
            Ok(path) => format!(
                "✅ {} {}: {}",
                lang.pick("Descarga lista en", "Downloaded to"),
                path.parent().map_or_else(String::new, |p| p.display().to_string()),
                d.video.title
            ),
            Err(e) => format!("❌ {} {}: {e}", lang.pick("Falló la descarga de", "Download failed:"), d.video.title),
        };
        d.state = match result {
            Ok(path) => DownloadState::Done(path),
            Err(e) => DownloadState::Failed(e),
        };
        self.sync_downloads();
        vec![Effect::SaveDownloads(self.downloads.clone())]
    }

    /// `x` in "Descargas": stops the selected download, or takes a finished
    /// one off the list (the file stays).
    fn cancel_or_forget_download(&mut self) -> Vec<Effect> {
        let Some(Listing { items: Items::Downloads(shown), selected, .. }) = self.stack.last() else {
            return Vec::new();
        };
        let Some(id) = shown.get(*selected).map(|d| d.id) else { return Vec::new() };
        let Some(i) = self.downloads.iter().position(|d| d.id == id) else { return Vec::new() };
        let title = self.downloads[i].video.title.clone();
        let effects = if matches!(self.downloads[i].state, DownloadState::Running { .. }) {
            self.downloads[i].state = DownloadState::Cancelled;
            self.status = format!("⏹ {}: {title}", self.tr("Descarga cancelada", "Download cancelled"));
            vec![Effect::CancelDownload(id)]
        } else {
            self.downloads.remove(i);
            let note = self.tr("(el archivo queda)", "(the file stays)");
            self.status = format!("🗑 {}: {title} {note}", self.tr("Quitado de la lista", "Taken off the list"));
            vec![Effect::SaveDownloads(self.downloads.clone())]
        };
        self.sync_downloads();
        effects
    }

    /// Shown download lists follow `self.downloads`.
    fn sync_downloads(&mut self) {
        for listing in self.stack.iter_mut().filter(|l| l.kind == ListKind::Downloads) {
            let all = Items::Downloads(self.downloads.clone());
            if listing.filter.is_empty() {
                listing.items = all;
            } else {
                listing.items = filter_items(&all, &listing.filter);
                listing.source = Some(all);
            }
            let shown = listing.items.len();
            listing.selected = listing.selected.min(shown.saturating_sub(1));
        }
    }

    /// Removes a tab; the active one moves to its right neighbour, like browsers do.
    fn remove_tab(&mut self, id: TabId) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        self.tabs.remove(i);
        if self.music == Some(id) {
            self.music = None;
        }
        let index = i + 1;
        if self.active > index {
            self.active -= 1;
        } else if self.active == index {
            self.active = index.min(self.tabs.len());
        }
    }

    fn toggle_ui_lang(&mut self) -> Vec<Effect> {
        let lang = self.lang().next();
        self.config.ui.lang = Some(lang);
        self.status = lang.pick("Idioma: español", "Language: English").into();
        vec![Effect::SaveSetting { table: "ui", key: "lang", value: SettingValue::Text(lang.as_str().into()) }]
    }

    /// `T`: the next voice translation for the active video, or none.
    fn cycle_voice(&mut self) -> Vec<Effect> {
        let lang = self.lang();
        let Some((id, video, translating, voice)) =
            self.active_tab().map(|t| (t.id, t.playback.video.clone(), t.translating, t.voice))
        else {
            return Vec::new();
        };
        let Some(video) = video else {
            self.status =
                lang.pick("Solo los videos de YouTube se traducen", "Only YouTube videos can be translated").into();
            return Vec::new();
        };
        if video.live != crate::domain::Live::No {
            self.status = lang.pick("Un directo no se puede traducir", "A live stream can't be translated").into();
            return Vec::new();
        }
        if translating {
            self.status = lang.pick("Ya se está traduciendo…", "Already translating…").into();
            return Vec::new();
        }
        // The configured language comes first, then the other one, then none.
        let first = if self.config.player.voice == "en" { "en" } else { "ru" };
        let first = if self.config.player.voice.is_empty() { "en" } else { first };
        let second = if first == "en" { "ru" } else { "en" };
        let next = match voice {
            None => Some(first),
            Some(v) if v == first => Some(second),
            Some(_) => None,
        };
        if let Some(tab) = self.active_tab_mut() {
            tab.voice = None;
            tab.voice_tried = true;
            tab.translating = next.is_some();
        }
        match next {
            Some(code) => {
                self.status = format!(
                    "{} {}… {}",
                    lang.pick("🗣 Traduciendo la voz al", "🗣 Translating the voice to"),
                    voice_name(code, lang),
                    lang.pick("(la primera vez puede tardar unos minutos)", "(the first time can take a few minutes)")
                );
                vec![Effect::Voice(id, None), Effect::Translate { tab: id, url: video.url(), lang: code }]
            }
            None => {
                self.status = lang.pick("Voz traducida quitada", "Translated voice off").into();
                vec![Effect::Voice(id, None)]
            }
        }
    }

    /// The video of tab `id` plays in another language than the configured
    /// voice: translate it, once.
    fn auto_voice(&mut self, id: TabId) -> Vec<Effect> {
        let lang = self.lang();
        let code = match self.config.player.voice.as_str() {
            "en" => "en",
            "ru" => "ru",
            _ => return Vec::new(),
        };
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else { return Vec::new() };
        let Some(video) = tab.playback.video.clone().filter(|v| v.live == crate::domain::Live::No) else {
            return Vec::new();
        };
        if tab.voice_tried || tab.translating || tab.voice.is_some() {
            return Vec::new();
        }
        tab.voice_tried = true;
        tab.translating = true;
        self.status = format!(
            "{} {}… {}",
            lang.pick("🗣 Traduciendo la voz al", "🗣 Translating the voice to"),
            voice_name(code, lang),
            lang.pick("(la primera vez puede tardar unos minutos)", "(the first time can take a few minutes)")
        );
        vec![Effect::Translate { tab: id, url: video.url(), lang: code }]
    }

    fn self_update(&mut self, version: String) -> Vec<Effect> {
        self.status = format!("⬇ {} tubetui {version}…", self.tr("Descargando", "Downloading"));
        vec![Effect::SelfUpdate(version)]
    }

    fn toggle_related(&mut self) -> Vec<Effect> {
        // The comments stay as they are, even if they were following this.
        let comments = self.config.ui.comments_hidden();
        let pinned = self.config.ui.hide_comments.is_none();
        self.config.ui.hide_comments = Some(comments);
        let hide = !self.config.ui.hide_related;
        self.config.ui.hide_related = hide;
        // The scroll position means something else now.
        for tab in &mut self.tabs {
            tab.comments_from = 0;
            tab.on_related = false;
        }
        let mut effects =
            vec![Effect::SaveSetting { table: "ui", key: "hide_related", value: SettingValue::Bool(hide) }];
        if pinned {
            let value = SettingValue::Bool(comments);
            effects.push(Effect::SaveSetting { table: "ui", key: "hide_comments", value });
        }
        effects
    }

    fn toggle_comments(&mut self) -> Vec<Effect> {
        let hide = !self.config.ui.comments_hidden();
        self.config.ui.hide_comments = Some(hide);
        for tab in &mut self.tabs {
            tab.comments_from = 0;
        }
        vec![Effect::SaveSetting { table: "ui", key: "hide_comments", value: SettingValue::Bool(hide) }]
    }

    fn set_language(&mut self, language: Language) -> Vec<Effect> {
        self.config.player.language = language;
        let lang = self.lang();
        self.status = format!(
            "{}: {} ({})",
            lang.pick("Idioma", "Language"),
            language_label(language, lang),
            lang.pick("recargando el video…", "reloading the video…")
        );
        let mut effects = vec![Effect::SaveSetting {
            table: "player",
            key: "language",
            value: SettingValue::Text(language.as_str().into()),
        }];
        effects.extend(self.command(PlayerCommand::Language(language)));
        effects
    }

    fn set_sub_lang(&mut self, code: &'static str) -> Vec<Effect> {
        self.config.player.sub_lang = code.into();
        let lang = self.lang();
        let when = if self.active_tab().is_some() {
            lang.pick("recargando el video…", "reloading the video…")
        } else {
            lang.pick("se aplica a los próximos videos", "applies to the next videos")
        };
        self.status = format!(
            "{} {} ({when})",
            lang.pick("Subtítulos y doblaje en", "Subtitles and dubbing in"),
            language_name(code, lang),
        );
        let mut effects = vec![Effect::SaveSetting { table: "player", key: "sub_lang", value: SettingValue::Text(code.into()) }];
        effects.extend(self.command(PlayerCommand::SubLang(code)));
        effects
    }

    /// Every language to pick from, the current one marked; on a video, also
    /// whether to dub it, subtitle it or leave it alone.
    /// `u`: my groups, marking those the selected channel is in.
    fn open_group_menu(&mut self) {
        let Some((id, ..)) = self.selected_channel() else {
            self.status = self.tr("Elegí un video o un canal", "Pick a video or a channel").into();
            return;
        };
        let mut items: Vec<MenuItem> = self
            .groups
            .iter()
            .map(|(name, members)| MenuItem {
                label: name.clone().into(),
                key: if members.contains(&id) { "●" } else { "" },
                action: Action::ToggleGroup(name.clone()),
            })
            .collect();
        items.push(MenuItem { label: self.tr("Grupo nuevo…", "New group…").into(), key: "+", action: Action::NewGroup });
        self.context = Some(ContextMenu { at: MENU_AT, items, selected: 0 });
    }

    fn toggle_group(&mut self, name: &str) -> Vec<Effect> {
        let Some((id, channel, _)) = self.selected_channel() else { return Vec::new() };
        let Some(members) = self.groups.get_mut(name) else { return Vec::new() };
        let added = if let Some(i) = members.iter().position(|m| *m == id) {
            members.remove(i);
            false
        } else {
            members.push(id);
            true
        };
        if members.is_empty() {
            self.groups.remove(name);
        }
        let (es, en) = if added { ("agregado a", "added to") } else { ("sacado de", "removed from") };
        self.status = format!("👥 {channel} {} {name}", self.tr(es, en));
        // A feed narrowed to this group follows the change.
        let ids: Option<HashSet<String>> = self.groups.get(name).map(|m| m.iter().cloned().collect());
        for listing in &mut self.stack {
            if listing.group.as_ref().is_some_and(|(n, _)| n == name) {
                listing.group = ids.clone().map(|ids| (name.to_owned(), ids));
            }
        }
        self.refilter_watched();
        vec![Effect::SaveGroups(self.groups.clone())]
    }

    /// `U`: the feed shows one of my groups, the next on each press, then all again.
    fn cycle_group(&mut self) {
        if self.active != 0 || !self.listing().is_some_and(|l| l.kind == ListKind::Feed && l.all.is_some()) {
            return;
        }
        if self.groups.is_empty() {
            self.status = self
                .tr("Sin grupos: con u metés un canal en uno", "No groups yet: press u to put a channel in one")
                .into();
            return;
        }
        let names: Vec<String> = self.groups.keys().cloned().collect();
        let current = self.listing().and_then(|l| l.group.as_ref().map(|(n, _)| n.clone()));
        let next = match current.and_then(|c| names.iter().position(|n| *n == c)) {
            None if self.listing().is_some_and(|l| l.group.is_none()) => names.first().cloned(),
            Some(i) => names.get(i + 1).cloned(),
            None => names.first().cloned(),
        };
        let group = next.map(|name| {
            let ids: HashSet<String> = self.groups.get(&name).map(|m| m.iter().cloned().collect()).unwrap_or_default();
            (name, ids)
        });
        self.status = match &group {
            Some((name, ids)) => format!("👥 {name} ({} {})", ids.len(), self.tr("canales", "channels")),
            None => self.tr("👥 Todos los canales", "👥 All channels").into(),
        };
        if let Some(listing) = self.stack.last_mut() {
            listing.group = group;
        }
        self.refilter_watched();
    }

    /// `S`: a summary of the video from its subtitles, written by the model in `[ai]`.
    fn summarize(&mut self) -> Vec<Effect> {
        if self.config.ai.model.trim().is_empty() {
            self.status = self
                .tr(
                    "Resumen con IA apagado: poné [ai] model = \"…\" en config.toml (ver el README)",
                    "AI summary is off: set [ai] model = \"…\" in config.toml (see the README)",
                )
                .into();
            return Vec::new();
        }
        let language = if self.lang() == Lang::Es { "Spanish" } else { "English" };
        let ai = self.config.ai.clone();
        let languages = [self.config.player.sub_lang.clone(), "en".to_owned()];
        let Some(tab) = self.active_tab_mut() else { return Vec::new() };
        let Some(video) = tab.playback.video.clone() else { return Vec::new() };
        if tab.summarizing {
            return Vec::new();
        }
        let Some(lines) = tab.transcript.clone() else {
            if tab.transcribing {
                tab.summarize_after = true;
                return Vec::new();
            }
            tab.transcribing = true;
            tab.summarize_after = true;
            let id = tab.id;
            let mut langs = languages.to_vec();
            langs.dedup();
            self.status = self.tr("✨ Leyendo los subtítulos…", "✨ Reading the subtitles…").into();
            return vec![Effect::Transcript { tab: id, video: video.id, langs }];
        };
        tab.summarizing = true;
        let id = tab.id;
        self.status = self.tr("✨ Escribiendo el resumen…", "✨ Writing the summary…").into();
        vec![Effect::Summarize {
            tab: id,
            title: video.title,
            transcript: crate::ai::prepare(&lines),
            ai,
            language,
        }]
    }

    /// `F`: asks for what the video says the first time, then asks what to look for.
    fn transcript_search(&mut self) -> Vec<Effect> {
        let languages = [self.config.player.sub_lang.clone(), "en".to_owned()];
        let Some(tab) = self.active_tab_mut() else { return Vec::new() };
        let Some(video) = tab.playback.video.as_ref().map(|v| v.id.clone()) else { return Vec::new() };
        if tab.transcript.is_some() {
            self.prompt = Some(Prompt::Transcript);
            self.query.clear();
            return Vec::new();
        }
        if tab.transcribing {
            return Vec::new();
        }
        tab.transcribing = true;
        let id = tab.id;
        self.status = self.tr("Leyendo lo que dice el video…", "Reading what the video says…").into();
        let mut langs = languages.to_vec();
        langs.dedup();
        vec![Effect::Transcript { tab: id, video, langs }]
    }

    /// The lines of the video that have `query`, as a menu that jumps to each.
    fn transcript_matches(&mut self, query: &str) {
        let query = query.to_lowercase();
        let Some(lines) = self.active_tab().and_then(|t| t.transcript.as_ref()) else { return };
        let items: Vec<MenuItem> = lines
            .iter()
            .filter(|(_, line)| line.to_lowercase().contains(&query))
            .take(60)
            .map(|(second, line)| MenuItem {
                label: format!("{}  {line}", clock(*second)).into(),
                key: "",
                action: Action::SeekTo(*second),
            })
            .collect();
        if items.is_empty() {
            self.status = self.tr("No lo dice en ningún momento", "Nobody says it in this video").into();
        } else {
            self.context = Some(ContextMenu { at: MENU_AT, items, selected: 0 });
        }
    }

    /// The first mark starts a clip; the second ends it and downloads that part.
    fn clip_point(&mut self, id: TabId, point: Option<u32>) -> Vec<Effect> {
        let Some(point) = point else { return Vec::new() };
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else { return Vec::new() };
        let Some(video) = tab.playback.video.clone() else { return Vec::new() };
        let Some(start) = tab.clip_start.take() else {
            tab.clip_start = Some(point);
            self.status = format!(
                "✂ {} {} · {}",
                self.tr("Desde", "From"),
                clock(point),
                self.tr("X otra vez marca el final", "press X again to mark the end")
            );
            return Vec::new();
        };
        if point <= start {
            self.status = self.tr("✂ El final va después del inicio: marcá de nuevo", "✂ The end comes after the start: mark again").into();
            return Vec::new();
        }
        let id = self.next_download;
        self.next_download += 1;
        let shown = Video { title: format!("{} ✂ {}–{}", video.title, clock(start), clock(point)), ..video };
        let state = DownloadState::Running { permille: 0, speed: String::new(), eta: String::new() };
        self.downloads.insert(0, Download { id, video: shown.clone(), state });
        self.sync_downloads();
        self.status = format!(
            "✂ {} {}–{} · {}",
            self.tr("Recortando", "Clipping"),
            clock(start),
            clock(point),
            self.tr("mirá Descargas", "see Downloads")
        );
        vec![Effect::Download { id, video: shown, clip: Some((start, point)), quality: None }]
    }

    fn open_chapters_menu(&mut self) {
        let chapters = self
            .active_tab()
            .and_then(|t| t.watch.as_ref()?.description.as_deref())
            .map(crate::domain::chapters_in)
            .unwrap_or_default();
        if chapters.is_empty() {
            self.status = self.tr("Este video no trae capítulos en la descripción", "This video lists no chapters in its description").into();
            return;
        }
        let width = chapters.last().map_or(0, |(second, _)| clock(*second).len());
        let items = chapters
            .into_iter()
            .map(|(second, title)| MenuItem {
                label: format!("{:>width$}  {title}", clock(second)).into(),
                key: "",
                action: Action::SeekTo(second),
            })
            .collect();
        self.context = Some(ContextMenu { at: MENU_AT, items, selected: 0 });
    }

    fn open_language_menu(&mut self) {
        let lang = self.lang();
        let player = &self.config.player;
        let mark = |on: bool| if on { "●" } else { "" };
        let mut items = Vec::new();
        if self.active_tab().is_some() {
            for (mode, es, en) in [
                (Language::Subtitles, "Audio original + subtítulos", "Original audio + subtitles"),
                (Language::Original, "Audio original, sin subtítulos", "Original audio, no subtitles"),
                (Language::Dubbed, "Audio doblado", "Dubbed audio"),
            ] {
                let label = lang.pick(es, en);
                items.push(MenuItem { label: label.into(), key: mark(player.language == mode), action: Action::SetLanguage(mode) });
            }
        }
        let first_language = items.len();
        let mut selected = 0;
        for (code, name) in LANGUAGES {
            if player.sub_lang == code {
                selected = items.len() - first_language;
            }
            items.push(MenuItem { label: name.get(lang).into(), key: mark(player.sub_lang == code), action: Action::SetSubLang(code) });
        }
        self.context = Some(ContextMenu { at: MENU_AT, items, selected: first_language + selected });
    }

    fn command(&mut self, command: PlayerCommand) -> Vec<Effect> {
        // Reloading the video drops the voice that was added to it.
        if matches!(
            command,
            PlayerCommand::Language(_) | PlayerCommand::SubLang(_) | PlayerCommand::Quality(_) | PlayerCommand::Codec(_)
        ) && let Some(tab) = self.active_tab_mut()
        {
            tab.voice = None;
        }
        self.active_tab().map(|t| Effect::Command(t.id, command)).into_iter().collect()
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
