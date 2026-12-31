//! The types of the application state: sections, settings, prompts, listings, actions and effects.

use super::*;

/// Lists that are filtered afterwards ask YouTube for more videos.
pub const FILTERED_LIMIT: u32 = 200;
/// The next page is asked for when the selection gets this close to the end.
pub(super) const PREFETCH_ROWS: usize = 5;
/// Videos kept in "Historial".
pub(super) const HISTORY_MAX: usize = 1000;
/// How many of the last watched videos "Según lo que vi" draws from.
pub(super) const UP_NEXT_FROM: usize = 10;
/// A favorite channel: one I opened at least this many videos of in the last
/// days, among the ones I watch most.
pub(super) const FAVORITE_DAYS: i64 = 30;
pub(super) const FAVORITE_MIN: usize = 3;
pub(super) const FAVORITES_MAX: usize = 10;
/// "My recommendations" is shown again without asking YouTube for this long.
pub(super) const HOME_KEPT_SECONDS: i64 = 60;
/// Videos of my favorite channels go first in Suscripciones while this recent.
pub(super) const FAVORITE_FRESH_DAYS: i64 = 7;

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
    /// The language of the video titles YouTube answers in.
    TitlesLang,
}

impl Setting {
    pub const ALL: [Self; 54] = [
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
        Self::TitlesLang,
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
            Self::TitlesLang => ("Idioma de los títulos de YouTube", "Language of YouTube titles"),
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
            Self::Look => &[AppLang, TitlesLang, Theme, Icons, Border, TabsBar, Thumbnails, Mouse, Keys, Splash, FxStartup, FxPages, FxDialogs],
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
pub(super) const RESULTS: [u32; 4] = [30, 60, 100, 200];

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
    pub(super) origin: Option<Pending>,
    /// The group of channels a feed is narrowed to (`U`), with its channel ids.
    pub group: Option<(String, HashSet<String>)>,
    /// How its videos are ordered (`o`), and the ids in the order YouTube gave them.
    pub sort: VideoSort,
    pub(super) rank: Vec<String>,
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
pub(super) fn hide_password(proxy: &str) -> String {
    let Some((login, host)) = proxy.rsplit_once('@') else { return proxy.into() };
    let Some((scheme, login)) = login.split_once("://") else { return proxy.into() };
    match login.split_once(':') {
        Some((user, _)) => format!("{scheme}://{user}:***@{host}"),
        None => proxy.into(),
    }
}

/// The `folder` column of `file` once it lives at `to`: relative to the folder
/// it was scanned from when it still is below it, else just the folder's name.
pub(super) fn folder_after(file: &LocalFile, to: &Path) -> String {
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
pub(super) const MENU_AT: (u16, u16) = (30, 3);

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
    /// `Delete` in a box: the character under the cursor.
    DeleteChar,
    /// `←` / `→` in a box: the cursor moves (with the box empty they switch the sub-tab).
    CursorMove(isize),
    CursorHome,
    CursorEnd,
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
    pub(super) restored: bool,
}

impl Tab {
    pub(super) fn new(id: TabId, playback: Playback) -> Self {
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
pub(super) enum Filter {
    None,
    /// Keep only videos from my channels.
    Mine,
    /// Drop videos from my channels ("Descubrir", "Descubrir canales").
    NotMine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Pending {
    pub(super) id: u64,
    /// What was asked for, to ask again (`Ctrl+y r`).
    pub(super) effect: Option<Effect>,
    pub(super) title: String,
    pub(super) filter: Filter,
    pub(super) push: bool,
    pub(super) kind: ListKind,
    /// My favorite channels go first (Suscripciones, Mis canales).
    pub(super) favorites_first: bool,
    /// "Mis recomendados".
    pub(super) home: bool,
    /// Another page of the channel on screen: it takes that one's place.
    pub(super) tab: Option<ChannelTab>,
    /// The order of that page (`o`).
    pub(super) order: ChannelOrder,
    /// A playlist is shown whole, even with "Hide Shorts" on.
    pub(super) keep_shorts: bool,
}

