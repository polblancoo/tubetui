//! YouTube access. Feeds come from `yt-dlp`, which already tracks YouTube's
//! changes. Searches, my channels and (un)subscribing use YouTube's internal
//! API ("InnerTube") like the website does: a search page answers in under a
//! second, where starting yt-dlp takes several.

use std::collections::HashSet;
use std::path::Path;
use std::process::Command;

use crate::session::JarCopy;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::domain::{Hit, Channel, Live, Playlist, Video};
use crate::session;

const ORIGIN: &str = "https://www.youtube.com";
const CLIENT_VERSION: &str = "2.20251001.00.00";
const USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36";

#[derive(Debug, thiserror::Error)]
pub enum YoutubeError {
    #[error("no se pudo ejecutar yt-dlp: {0}")]
    Spawn(#[from] std::io::Error),
    #[error("yt-dlp falló: {0}")]
    Failed(String),
    #[error("respuesta inesperada: {0}")]
    Parse(#[from] serde_json::Error),
    #[error("sin sesión: configurala en ⚙ Configuración (o seguí canales en este equipo con s)")]
    NoSession,
    #[error("YouTube: {0}")]
    Http(String),
}

/// Where a list comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The home feed ("Inicio").
    Recommended,
    /// New videos from my channels.
    Subscriptions,
    MyChannels,
    /// My playlists (the lists themselves, not their videos).
    MyPlaylists,
    /// A playlist's videos, by playlist id.
    Playlist(String),
    /// A single video, by video id.
    Video(String),
    Search(String),
    ChannelSearch(String),
    /// A channel's videos, by channel URL.
    Channel(String),
    /// Videos of one channel matching a query.
    SearchInChannel {
        url: String,
        query: String,
    },
    /// This week's videos on my topics, for discovering ("Descubrir").
    Discover(Vec<String>),
    /// The "up next" of these videos (the last ones I watched), taking turns.
    UpNext(Vec<String>),
    /// Videos, Shorts, live streams, channels and playlists matching a query.
    Everything(String),
    PlaylistSearch(String),
    /// The other pages of a channel: its Shorts, live streams or playlists.
    ChannelTab {
        url: String,
        tab: ChannelTab,
    },
    /// New videos from the channels I follow on this computer, without a login.
    LocalSubscriptions(Vec<Channel>),
    /// A page of a channel in the order YouTube gives it (popular, oldest), read through InnerTube.
    ChannelSorted {
        url: String,
        tab: ChannelTab,
        order: ChannelOrder,
    },
}

/// The orders YouTube offers on a channel's Videos, Shorts and Live pages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ChannelOrder {
    #[default]
    Latest,
    Popular,
    Oldest,
}

impl ChannelOrder {
    pub fn next(self) -> Self {
        crate::domain::cycle(&[Self::Latest, Self::Popular, Self::Oldest], self)
    }

    pub fn label(self, lang: crate::i18n::Lang) -> &'static str {
        match self {
            Self::Latest => lang.pick("más nuevos", "latest"),
            Self::Popular => lang.pick("más populares", "popular"),
            Self::Oldest => lang.pick("más viejos", "oldest"),
        }
    }

    /// How YouTube names it (the page is asked for in English).
    fn name(self) -> &'static str {
        match self {
            Self::Latest => "Latest",
            Self::Popular => "Popular",
            Self::Oldest => "Oldest",
        }
    }
}

/// The pages of a channel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ChannelTab {
    #[default]
    Videos,
    Shorts,
    Live,
    Playlists,
}

impl ChannelTab {
    pub const ALL: [Self; 4] = [Self::Videos, Self::Shorts, Self::Live, Self::Playlists];

    pub fn label(self, lang: crate::i18n::Lang) -> &'static str {
        let (es, en) = match self {
            Self::Videos => ("Videos", "Videos"),
            Self::Shorts => ("Shorts", "Shorts"),
            Self::Live => ("En vivo", "Live"),
            Self::Playlists => ("Listas", "Playlists"),
        };
        lang.pick(es, en)
    }

    /// The end of the page's address.
    fn path(self) -> &'static str {
        match self {
            Self::Videos => "videos",
            Self::Shorts => "shorts",
            Self::Live => "streams",
            Self::Playlists => "playlists",
        }
    }
}

impl Source {
    /// Feeds that are empty, or refused, without a working login.
    pub fn needs_login(&self) -> bool {
        matches!(self, Self::Recommended | Self::Subscriptions | Self::MyPlaylists | Self::Playlist(_))
    }

    pub fn lists_channels(&self) -> bool {
        matches!(self, Self::MyChannels | Self::ChannelSearch(_))
    }

    /// Subscriptions and channels read best newest first; the home feed and
    /// searches keep YouTube's order, which is what it thinks I want to see.
    fn newest_first(&self) -> bool {
        matches!(self, Self::Subscriptions | Self::Channel(_))
    }

    fn target(&self, limit: u32) -> String {
        match self {
            Self::Recommended => ":ytrec".into(),
            Self::Subscriptions => ":ytsubs".into(),
            Self::MyChannels => format!("{ORIGIN}/feed/channels"),
            Self::MyPlaylists => String::new(), // read by `my_playlists`, not yt-dlp
            Self::Playlist(id) => format!("{ORIGIN}/playlist?list={id}"),
            Self::Video(id) => format!("{ORIGIN}/watch?v={id}"),
            Self::Search(query) => format!("ytsearch{limit}:{query}"),
            // `sp=EgIQAg==` is the website's "channels only" filter.
            Self::ChannelSearch(query) => {
                format!("{ORIGIN}/results?search_query={}&sp=EgIQAg%3D%3D", percent_encode(query))
            }
            Self::Channel(url) => format!("{}/videos", url.trim_end_matches('/')),
            Self::SearchInChannel { url, query } => {
                format!("{}/search?query={}", url.trim_end_matches('/'), percent_encode(query))
            }
            Self::ChannelTab { url, tab } => format!("{}/{}", url.trim_end_matches('/'), tab.path()),
            // Read through InnerTube, not yt-dlp.
            Self::Discover(_)
            | Self::UpNext(_)
            | Self::Everything(_)
            | Self::PlaylistSearch(_)
            | Self::ChannelSorted { .. }
            | Self::LocalSubscriptions(_) => String::new(),
        }
    }
}

/// What a list holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Items {
    Videos(Vec<Video>),
    Channels(Vec<Channel>),
    /// A general search: a bit of everything.
    Results(Vec<Hit>),
    /// Browser profiles to log in with (`--cookies-from-browser` specs).
    Profiles(Vec<String>),
    Playlists(Vec<Playlist>),
    /// The pages of the settings (`app::SettingsGroup::ALL`).
    Settings,
    /// The rows of one of those pages.
    SettingsGroup(crate::app::SettingsGroup),
    /// The "About" page.
    About,
    /// What the system has and lacks (mpv, yt-dlp…).
    System,
    /// Local media files.
    Files(Vec<crate::media::LocalFile>, crate::media::MediaKind),
    /// "Descargas": running and finished downloads.
    Downloads(Vec<crate::domain::Download>),
    /// "Papelera": what the system trash holds.
    Trash(Vec<crate::trashbin::Entry>),
    /// "aMule": the download queue of an aMule or `amuled`.
    Amule(Vec<crate::amule::Download>),
    /// "aMule", Search tab: what a search of the eD2k network found.
    AmuleSearch(Vec<crate::amule::SearchResult>),
    /// "aMule", Servers tab: the eD2k servers, and the address of the one it is on.
    AmuleServers(Vec<crate::amule::Server>, Option<String>),
    /// P2P: the files in the folder of the finished downloads.
    AmuleDone(Vec<crate::media::LocalFile>),
    /// "aMule", Settings tab: what aMule says (`None` while it is read).
    AmuleSettings(Option<Box<crate::amule::Overview>>),
}

impl Items {
    pub fn len(&self) -> usize {
        match self {
            Self::Videos(v) => v.len(),
            Self::Channels(c) => c.len(),
            Self::Results(hits) => hits.len(),
            Self::Profiles(p) => p.len(),
            Self::Playlists(p) => p.len(),
            Self::Settings => crate::app::SettingsGroup::ALL.len(),
            Self::SettingsGroup(group) => group.settings().len(),
            Self::About | Self::System => 0,
            Self::Files(files, _) => files.len(),
            Self::Downloads(downloads) => downloads.len(),
            Self::Trash(entries) => entries.len(),
            Self::Amule(downloads) => downloads.len(),
            Self::AmuleSearch(found) => found.len(),
            Self::AmuleServers(servers, _) => servers.len(),
            Self::AmuleDone(files) => files.len(),
            Self::AmuleSettings(_) => crate::app::AMULE_SETTING_ROWS,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

pub fn fetch_args(source: &Source, limit: u32, cookies: Option<&Path>) -> Vec<String> {
    let mut args: Vec<String> =
        ["--flat-playlist", "--dump-single-json", "--no-warnings", "--ignore-errors"].map(String::from).into();
    if matches!(source, Source::Video(_)) {
        args.push("--no-playlist".into());
    } else {
        args.extend(["-I".into(), format!("1:{limit}")]);
    }
    if !source.lists_channels() {
        // Dates like "hace 3 días" without opening every video.
        for extractor in ["youtubetab", "youtube"] {
            args.extend(["--extractor-args".into(), format!("{extractor}:approximate_date")]);
        }
    }
    if let Some(cookies) = cookies {
        args.extend(["--cookies".into(), cookies.display().to_string()]);
    }
    args.push(source.target(limit));
    args
}

/// What a feed brings when the login copy went stale: nothing, or yt-dlp
/// asking for one.
pub fn looks_logged_out(result: &Result<Items, YoutubeError>) -> bool {
    match result {
        Ok(items) => items.is_empty(),
        // yt-dlp asks for a login; YouTube's API answers 401.
        Err(e) => {
            let e = e.to_string();
            e.contains("Login details are needed") || e.contains("status: 401")
        }
    }
}

/// Fetches a list; blocking, run it off the UI thread.
pub fn fetch(source: &Source, limit: u32, cookies: Option<&Path>) -> Result<Items, YoutubeError> {
    if source == &Source::MyChannels {
        return my_channels(cookies.ok_or(YoutubeError::NoSession)?).map(Items::Channels);
    }
    if let Source::Discover(topics) = source {
        return discover(topics).map(Items::Videos);
    }
    if let Source::UpNext(ids) = source {
        return up_next(ids, cookies).map(Items::Videos);
    }
    if let Source::Everything(query) = source {
        let reply = InnerTube::anonymous().call("search", json!({ "query": query }))?;
        return Ok(Items::Results(parse_everything(&reply, unix_now())));
    }
    if let Source::PlaylistSearch(query) = source {
        // `EgIQAw==` is the website's "playlists only" filter.
        let body = json!({ "query": query, "params": "EgIQAw%3D%3D" });
        return Ok(Items::Playlists(collect_playlists(&InnerTube::anonymous().call("search", body)?)));
    }
    if let Source::ChannelSorted { url, tab, order } = source {
        return channel_sorted(url, *tab, *order, limit).map(Items::Videos);
    }
    if let Source::LocalSubscriptions(channels) = source {
        return local_feed(channels, limit).map(Items::Videos);
    }
    if source == &Source::MyPlaylists {
        return my_playlists(cookies.ok_or(YoutubeError::NoSession)?).map(Items::Playlists);
    }
    if cookies.is_none() && source == &Source::Subscriptions {
        return Err(YoutubeError::NoSession);
    }
    if let Source::ChannelTab { tab: ChannelTab::Playlists, url } = source
        && let Ok(playlists) = channel_playlists(url, limit)
        && !playlists.is_empty()
    {
        return Ok(Items::Playlists(playlists));
    }
    let copy = cookies.map(JarCopy::new).transpose()?;
    let json = run_yt_dlp(&fetch_args(source, limit, copy.as_ref().map(JarCopy::path)));
    let json = match (source, json) {
        // Not every channel has every page: that is an empty list, not a failure.
        (Source::ChannelTab { tab, .. }, result) if missing_page(&result) => {
            return Ok(match tab {
                ChannelTab::Playlists => Items::Playlists(Vec::new()),
                _ => Items::Videos(Vec::new()),
            });
        }
        (_, result) => result?,
    };
    if matches!(source, Source::Video(_)) {
        let entry: VideoEntry = serde_json::from_str(&json)?;
        Ok(Items::Videos(video_from_entry(entry).into_iter().collect()))
    } else if let Source::ChannelTab { tab: ChannelTab::Playlists, .. } = source {
        Ok(Items::Playlists(parse_playlist_entries(&json)?))
    } else if source.lists_channels() {
        Ok(Items::Channels(parse_channels(&json)?))
    } else {
        let mut videos = parse_videos(&json)?;
        if let Source::ChannelTab { tab: ChannelTab::Shorts, .. } = source {
            videos.iter_mut().for_each(|v| v.short = true);
        }
        if source.newest_first() {
            videos.sort_by_key(|v| std::cmp::Reverse(v.recency()));
        }
        Ok(Items::Videos(videos))
    }
}

/// The `UC…` id of a channel's URL (`/channel/UC…` or an @handle).
fn channel_id(client: &InnerTube, url: &str) -> Result<String, YoutubeError> {
    match url.split("/channel/").nth(1).map(|rest| rest.split(['/', '?']).next().unwrap_or_default()) {
        Some(id) if id.starts_with("UC") => Ok(id.to_owned()),
        _ => {
            let reply = client.call("navigation/resolve_url", json!({ "url": url }))?;
            let id = reply["endpoint"]["browseEndpoint"]["browseId"].as_str();
            Ok(id.ok_or_else(|| YoutubeError::Failed("channel not found".into()))?.to_owned())
        }
    }
}

/// A channel's playlists with how many videos each has (yt-dlp does not say).
fn channel_playlists(url: &str, limit: u32) -> Result<Vec<Playlist>, YoutubeError> {
    let client = InnerTube::anonymous();
    let id = channel_id(&client, url)?;
    // The channel's "Playlists" page.
    let page = client.call("browse", json!({ "browseId": id, "params": "EglwbGF5bGlzdHPyBgQKAkIA" }))?;
    browse_pages(&client, page, limit, collect_playlists, |p| p.id.clone())
}

/// Follows a browse page's continuations until `limit` items are found, each once (told apart by `id`).
fn browse_pages<T>(
    client: &InnerTube,
    mut page: Value,
    limit: u32,
    mut collect: impl FnMut(&Value) -> Vec<T>,
    id: impl Fn(&T) -> String,
) -> Result<Vec<T>, YoutubeError> {
    let (mut found, mut seen) = (Vec::new(), HashSet::new());
    loop {
        found.extend(collect(&page).into_iter().filter(|item| seen.insert(id(item))));
        match next_page_token(&page) {
            Some(token) if found.len() < limit as usize => page = client.call("browse", json!({ "continuation": token }))?,
            _ => break,
        }
    }
    found.truncate(limit as usize);
    Ok(found)
}

/// A channel page in the order YouTube sorts it: InnerTube gives the other orders as
/// continuations of the page, and the next pages of each.
fn channel_sorted(url: &str, tab: ChannelTab, order: ChannelOrder, limit: u32) -> Result<Vec<Video>, YoutubeError> {
    let params = match tab {
        ChannelTab::Videos => "EgZ2aWRlb3PyBgQKAjoA",
        ChannelTab::Shorts => "EgZzaG9ydHPyBgUKA5oBAA==",
        ChannelTab::Live => "EgdzdHJlYW1z8gYECgJ6AA==",
        ChannelTab::Playlists => return Err(YoutubeError::Failed("playlists have no such order".into())),
    };
    let client = InnerTube::anonymous();
    let id = channel_id(&client, url)?;
    let first = client.call("browse", json!({ "browseId": id, "params": params }))?;
    let meta = &first["metadata"]["channelMetadataRenderer"];
    let (name, channel_url) = (meta["title"].as_str().unwrap_or_default(), meta["channelUrl"].as_str());
    let page = match sort_token(&first, order) {
        Some(token) => client.call("browse", json!({ "continuation": token }))?,
        None if order == ChannelOrder::Latest => first.clone(),
        None => return Err(YoutubeError::Failed("YouTube has no such order for this page".into())),
    };
    let now = unix_now();
    let only_videos = |page: &Value| -> Vec<Video> {
        parse_everything(page, now).into_iter().filter_map(|h| if let Hit::Video(v) = h { Some(v) } else { None }).collect()
    };
    let mut videos = browse_pages(&client, page, limit, only_videos, |v| v.id.clone())?;
    for video in &mut videos {
        if video.channel.is_empty() {
            video.channel = name.to_owned();
            video.channel_id = meta["externalId"].as_str().map(str::to_owned);
            video.channel_url = channel_url.map(str::to_owned);
        }
        video.short |= tab == ChannelTab::Shorts;
    }
    Ok(videos)
}

/// The token that loads a channel page in `order`: a menu entry (Videos) or a chip (Shorts, Live).
fn sort_token(page: &Value, order: ChannelOrder) -> Option<String> {
    let mut found = None;
    walk(page, &mut |map| {
        let (label, holder) = if let Some(chip) = map.get("chipViewModel") {
            (chip["text"].as_str(), chip)
        } else if let Some(item) = map.get("listItemViewModel") {
            (item["title"]["content"].as_str(), item)
        } else {
            return;
        };
        if found.is_none() && label == Some(order.name()) {
            let mut token = None;
            walk(holder, &mut |m| {
                if token.is_none() {
                    token = m.get("continuationCommand").and_then(|c| c["token"].as_str()).map(str::to_owned);
                }
            });
            found = token;
        }
    });
    found
}

/// The token a `continuationItemRenderer` in `object` gives for the next page.
fn continuation_token(object: &serde_json::Map<String, Value>) -> Option<&str> {
    object.get("continuationItemRenderer")?["continuationEndpoint"]["continuationCommand"]["token"].as_str()
}

/// The token of the next page of a list.
fn next_page_token(page: &Value) -> Option<String> {
    let mut found = None;
    walk(page, &mut |map| {
        if let Some(token) = continuation_token(map) {
            found = Some(token.to_owned());
        }
    });
    found
}

/// What yt-dlp says about a page the channel doesn't have: it fails, or with
/// `--ignore-errors` answers `null`.
fn missing_page(result: &Result<String, YoutubeError>) -> bool {
    match result {
        Ok(json) => json.trim() == "null",
        Err(e) => e.to_string().contains("does not have a"),
    }
}

/// A search page with all it has, in YouTube's order.
pub fn parse_everything(reply: &Value, now: i64) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut seen = HashSet::new();
    walk(reply, &mut |map| {
        let found: Vec<Hit> = if let Some(r) = map.get("videoRenderer") {
            video_renderer(r, now).map(Hit::Video).into_iter().collect()
        } else if let Some(r) = map.get("channelRenderer") {
            collect_channels(&json!({ "channelRenderer": r })).into_iter().map(Hit::Channel).collect()
        } else if let Some(short) = map.get("shortsLockupViewModel") {
            short_video(short).map(Hit::Video).into_iter().collect()
        } else if let Some(lockup) = map.get("lockupViewModel") {
            match lockup_video(lockup, now) {
                Some(video) => vec![Hit::Video(video)],
                None => collect_playlists(&json!({ "lockupViewModel": lockup }))
                    .into_iter()
                    .map(Hit::Playlist)
                    .collect(),
            }
        } else if map.contains_key("gridPlaylistRenderer") {
            Vec::new()
        } else {
            return;
        };
        for hit in found {
            if seen.insert(hit.id().to_owned()) {
                hits.push(hit);
            }
        }
    });
    hits
}

/// A Short as search pages list it: only its id and title.
fn short_video(short: &Value) -> Option<Video> {
    Some(Video {
        id: short["onTap"]["innertubeCommand"]["reelWatchEndpoint"]["videoId"].as_str()?.to_owned(),
        title: short["overlayMetadata"]["primaryText"]["content"].as_str()?.to_owned(),
        channel: String::new(),
        channel_id: None,
        channel_url: None,
        duration: None,
        published: None,
        live: Live::No,
        short: true,
        exact: false,
        views: None,
    })
}

/// The newest videos of each channel, all together, newest first. A channel
/// that can't be read contributes nothing; only all of them failing is an error.
fn local_feed(channels: &[Channel], limit: u32) -> Result<Vec<Video>, YoutubeError> {
    /// Each channel's share of the feed.
    const PER_CHANNEL: usize = 10;
    const AT_ONCE: usize = 8;
    let one = |channel: &Channel| -> Result<Vec<Video>, YoutubeError> {
        // `EgZ2aWRlb3PyBgQKAjoA` is the channel's "Videos" page.
        let body = json!({ "browseId": channel.id, "params": "EgZ2aWRlb3PyBgQKAjoA" });
        let page = InnerTube::anonymous().call("browse", body)?;
        Ok(parse_channel_videos(&page, channel, unix_now()).into_iter().take(PER_CHANNEL).collect())
    };
    let mut videos = Vec::new();
    let mut failure = None;
    for group in channels.chunks(AT_ONCE) {
        let results: Vec<_> = std::thread::scope(|scope| {
            let running: Vec<_> = group.iter().map(|c| scope.spawn(move || one(c))).collect();
            running.into_iter().filter_map(|t| t.join().ok()).collect()
        });
        for result in results {
            match result {
                Ok(found) => videos.extend(found),
                Err(e) => failure = Some(e),
            }
        }
    }
    if videos.is_empty()
        && let Some(e) = failure
    {
        return Err(e);
    }
    videos.sort_by_key(|v: &Video| std::cmp::Reverse(v.recency()));
    videos.truncate(limit as usize);
    Ok(videos)
}

/// The videos of a channel's page, which doesn't repeat whose they are.
pub fn parse_channel_videos(page: &Value, channel: &Channel, now: i64) -> Vec<Video> {
    let mut videos = Vec::new();
    walk(page, &mut |map| {
        let Some(lockup) = map.get("lockupViewModel") else { return };
        let Some(mut video) = lockup_video(lockup, now) else { return };
        // Without a channel name in it, the first row is views and age.
        let rows = &lockup["metadata"]["lockupMetadataViewModel"]["metadata"]["contentMetadataViewModel"]["metadataRows"];
        walk(rows, &mut |o| {
            if let Some(age) = o.get("content").and_then(Value::as_str).and_then(|t| parse_age(t, now)) {
                video.published = Some(age);
            }
        });
        video.channel = channel.name.clone();
        video.channel_id = Some(channel.id.clone());
        video.channel_url = Some(channel.url.clone());
        videos.push(video);
    });
    videos
}

/// A channel's playlists, as yt-dlp lists them.
fn parse_playlist_entries(json: &str) -> Result<Vec<Playlist>, serde_json::Error> {
    let list: Value = serde_json::from_str(json)?;
    let entries = list["entries"].as_array().into_iter().flatten();
    Ok(entries
        .filter_map(|e| {
            Some(Playlist {
                id: e["id"].as_str()?.to_owned(),
                title: e["title"].as_str()?.to_owned(),
                count: None,
                thumbnail: video_pictured(e),
            })
        })
        .collect())
}

/// My channels. YouTube caps every listing at about a thousand, so this
/// merges the channels page in each of its sort orders with the sidebar.
pub fn my_channels(cookies: &Path) -> Result<Vec<Channel>, YoutubeError> {
    let client = InnerTube::new(cookies)?;
    let first = client.call("browse", json!({ "browseId": "FEchannels" }))?;
    let mut pages = vec![collect_channels(&first)];
    for token in collect_continuations(&first) {
        // A sort order that fails just contributes nothing.
        if let Ok(page) = client.call("browse", json!({ "continuation": token })) {
            pages.push(collect_channels(&page));
        }
    }
    if let Ok(guide) = client.call("guide", json!({})) {
        pages.push(collect_guide_channels(&guide));
    }
    let mut seen = HashSet::new();
    Ok(pages.into_iter().flatten().filter(|c| seen.insert(c.id.clone())).collect())
}

/// My playlists: "Liked videos" and YouTube's "Watch later" first, then
/// the ones I made or saved.
pub fn my_playlists(cookies: &Path) -> Result<Vec<Playlist>, YoutubeError> {
    let page = InnerTube::new(cookies)?.call("browse", json!({ "browseId": "FEplaylist_aggregation" }))?;
    // Named by `Playlist::name`.
    let fixed = ["LL", "WL"];
    let found = collect_playlists(&page);
    let mut playlists: Vec<Playlist> = fixed
        .iter()
        .map(|id| {
            let thumbnail = found.iter().find(|p| p.id == *id).and_then(|p| p.thumbnail.clone());
            Playlist { id: (*id).into(), title: (*id).into(), count: None, thumbnail }
        })
        .collect();
    playlists.extend(found.into_iter().filter(|p| !fixed.contains(&p.id.as_str())));
    Ok(playlists)
}

/// Playlists of a page, in YouTube's newer "lockup" format and the older grid.
pub fn collect_playlists(page: &Value) -> Vec<Playlist> {
    let mut playlists = Vec::new();
    let mut seen = HashSet::new();
    walk(page, &mut |map| {
        let found = if let Some(lockup) = map.get("lockupViewModel")
            && lockup["contentType"] == "LOCKUP_CONTENT_TYPE_PLAYLIST"
        {
            let mut count = None;
            walk(&lockup["contentImage"], &mut |o| {
                if let Some(text) = o.get("thumbnailBadgeViewModel").and_then(|b| b["text"].as_str())
                    && count.is_none()
                {
                    count = Some(text.to_owned());
                }
            });
            lockup["contentId"]
                .as_str()
                .zip(lockup["metadata"]["lockupMetadataViewModel"]["title"]["content"].as_str())
                .map(|(id, title)| Playlist {
                    id: id.to_owned(),
                    title: title.to_owned(),
                    count,
                    thumbnail: video_pictured(&lockup["contentImage"]),
                })
        } else if let Some(grid) = map.get("gridPlaylistRenderer") {
            grid["playlistId"].as_str().zip(text(&grid["title"])).map(|(id, title)| Playlist {
                id: id.to_owned(),
                title,
                count: text(&grid["videoCountText"]).or_else(|| text(&grid["videoCountShortText"])),
                thumbnail: video_pictured(&grid["thumbnail"]),
            })
        } else {
            None
        };
        if let Some(playlist) = found.filter(|p| seen.insert(p.id.clone())) {
            playlists.push(playlist);
        }
    });
    playlists
}

/// The id of the first video whose thumbnail `value` links to
/// (`https://i.ytimg.com/vi/<id>/…`).
fn video_pictured(value: &Value) -> Option<String> {
    let mut found = None;
    walk(value, &mut |map| {
        if found.is_none()
            && let Some((_, rest)) = map.get("url").and_then(Value::as_str).and_then(|url| url.split_once(".ytimg.com/vi"))
        {
            found = rest.split('/').nth(1).filter(|id| id.len() == 11).map(str::to_owned);
        }
    });
    found
}

/// The profile picture among `thumbnails`, asked for as a small square JPEG.
/// Only from where YouTube keeps them.
fn avatar(thumbnails: &Value) -> Option<String> {
    thumbnails.as_array()?.iter().rev().find_map(|t| {
        let url = t["url"].as_str()?;
        let address = url.strip_prefix("https:").unwrap_or(url).strip_prefix("//")?;
        let (host, path) = address.split_once('/')?;
        if !(host.ends_with(".ggpht.com") || host.ends_with(".googleusercontent.com")) {
            return None;
        }
        let path = path.split('=').next()?;
        Some(format!("https://{host}/{path}=s176-c-k-c0x00ffffff-no-rj"))
    })
}

/// Ids of the videos in my YouTube watch history (its first page, the most
/// recent couple of hundred).
pub fn watch_history(cookies: &Path) -> Result<HashSet<String>, YoutubeError> {
    Ok(history(cookies, None)?.videos.into_iter().map(|(v, _)| v.id).collect())
}

/// One page of my YouTube watch history and the token that asks for the next one.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HistoryPage {
    /// Newest first, each with about when I watched it: YouTube only tells the day.
    pub videos: Vec<(Video, i64)>,
    pub next: Option<String>,
}

/// My YouTube watch history, about 200 videos at a time; `next` continues it.
pub fn history(cookies: &Path, next: Option<&str>) -> Result<HistoryPage, YoutubeError> {
    let body = match next {
        Some(token) => json!({ "continuation": token }),
        None => json!({ "browseId": "FEhistory" }),
    };
    // English, so the days ("Yesterday", "Oct 8") can be read.
    let reply = InnerTube { hl: "en", ..InnerTube::new(cookies)? }.call("browse", body)?;
    parse_history(&reply, unix_now())
}

/// A history page: its videos under each day's heading, and the next-page token.
/// A login YouTube no longer takes gets the "sign in" page: `NoSession`.
pub fn parse_history(reply: &Value, now: i64) -> Result<HistoryPage, YoutubeError> {
    let mut page = HistoryPage::default();
    let mut signed_out = false;
    walk(reply, &mut |object| {
        signed_out |= object.contains_key("signInEndpoint");
        if let Some(section) = object.get("itemSectionRenderer") {
            let day = text(&section["header"]["itemSectionHeaderRenderer"]["title"])
                .and_then(|title| history_day(&title, now))
                .unwrap_or(now);
            for item in section["contents"].as_array().into_iter().flatten() {
                let video = match (item.get("lockupViewModel"), item.get("videoRenderer")) {
                    (Some(lockup), _) => lockup_video(lockup, now),
                    (_, Some(renderer)) => video_renderer(renderer, now),
                    _ => None,
                };
                if let Some(video) = video {
                    // Newest first within the day too.
                    let at = day - page.videos.len() as i64;
                    page.videos.push((video, at));
                }
            }
        }
        if let Some(token) = continuation_token(object) {
            page.next = Some(token.to_owned());
        }
    });
    if signed_out && page.videos.is_empty() {
        return Err(YoutubeError::NoSession);
    }
    Ok(page)
}

const DAY: i64 = 86_400;
const WEEKDAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// A history heading → a time on that day: `"Today"`, `"Yesterday"`, a weekday
/// of this week, `"Oct 8"` of the last twelve months or `"Oct 8, 2024"`.
fn history_day(title: &str, now: i64) -> Option<i64> {
    let today = now.div_euclid(DAY);
    // Midday of an earlier day: YouTube's days are local, these UTC.
    let midday = |day: i64| day * DAY + DAY / 2;
    match title.trim() {
        "Today" => return Some(now),
        "Yesterday" => return Some(now - DAY),
        _ => {}
    }
    if let Some(weekday) = WEEKDAYS.iter().position(|d| *d == title.trim()) {
        // 1970-01-01 was a Thursday.
        let back = (today + 4 - weekday as i64).rem_euclid(7);
        return Some(midday(today - if back < 2 { back + 7 } else { back }));
    }
    let (month_day, year) = match title.split_once(", ") {
        Some((month_day, year)) => (month_day, Some(year.trim().parse::<i64>().ok()?)),
        None => (title, None),
    };
    let (month, day) = month_day.trim().split_once(' ')?;
    let month = MONTHS.iter().position(|m| *m == month)? as u32 + 1;
    let day: u32 = day.parse().ok()?;
    let (this_year, ..) = crate::domain::civil_from_days(today);
    let date = |year| crate::domain::days_from_civil(year, month, day);
    let days = match year {
        Some(year) => date(year),
        None if date(this_year) <= today => date(this_year),
        None => date(this_year - 1),
    };
    Some(midday(days))
}

/// Video ids in a page, in both of YouTube's formats.
pub fn collect_video_ids(page: &Value) -> HashSet<String> {
    let mut ids = HashSet::new();
    walk(page, &mut |map| {
        if let Some(id) = map.get("videoRenderer").and_then(|r| r["videoId"].as_str()) {
            ids.insert(id.to_owned());
        }
        if let Some(lockup) = map.get("lockupViewModel")
            && lockup["contentType"] == "LOCKUP_CONTENT_TYPE_VIDEO"
            && let Some(id) = lockup["contentId"].as_str()
        {
            ids.insert(id.to_owned());
        }
    });
    ids
}

/// Ids of the channels I am subscribed to.
pub fn subscribed_channels(cookies: &Path) -> Result<HashSet<String>, YoutubeError> {
    Ok(my_channels(cookies)?.into_iter().map(|c| c.id).collect())
}

/// Subscribes (or unsubscribes); returns whether I am subscribed afterwards.
pub fn set_subscription(cookies: &Path, channel_id: &str, subscribe: bool) -> Result<bool, YoutubeError> {
    let action = if subscribe { "subscription/subscribe" } else { "subscription/unsubscribe" };
    let reply = InnerTube::new(cookies)?.call(action, json!({ "channelIds": [channel_id] }))?;
    parse_subscription_reply(&reply).ok_or_else(|| YoutubeError::Http("la respuesta no confirma el cambio".into()))
}

/// One page of search results and the token that asks for the next one.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SearchPage {
    pub videos: Vec<Video>,
    pub next: Option<String>,
}

/// Searches videos, one page (about 20) at a time; `next` continues a search.
pub fn search(query: &str, next: Option<&str>) -> Result<SearchPage, YoutubeError> {
    let body = match next {
        Some(token) => json!({ "continuation": token }),
        // `EgIQAQ==` is the "Videos" filter: no channels, playlists or shorts shelves.
        None => json!({ "query": query, "params": "EgIQAQ==" }),
    };
    let reply = InnerTube::anonymous().call("search", body)?;
    Ok(parse_search(&reply, unix_now()))
}

/// How an Invidious page token starts; the page number follows.
const INVIDIOUS_PAGE: &str = "invidious:";

/// Searches through an Invidious instance when one is set, else on YouTube.
/// An instance that fails is an error, never a quiet search on YouTube.
pub fn search_through(instance: &str, query: &str, next: Option<&str>) -> Result<SearchPage, YoutubeError> {
    let page = next.and_then(|n| n.strip_prefix(INVIDIOUS_PAGE)).and_then(|n| n.parse::<u32>().ok());
    let instance = instance.trim().trim_end_matches('/');
    // A token of YouTube's continues on YouTube.
    if instance.is_empty() || (next.is_some() && page.is_none()) {
        return search(query, next);
    }
    invidious_search(instance, query, page.unwrap_or(1))
}

fn invidious_search(instance: &str, query: &str, page: u32) -> Result<SearchPage, YoutubeError> {
    let url = format!("{instance}/api/v1/search?type=video&page={page}&q={}", percent_encode(query));
    let text = agent()
        .get(&url)
        .header("User-Agent", concat!("tubetui/", env!("CARGO_PKG_VERSION")))
        .call()
        .and_then(|mut reply| reply.body_mut().read_to_string())
        .map_err(|e| YoutubeError::Http(e.to_string()))?;
    let videos = parse_invidious(&serde_json::from_str(&text)?)
        .ok_or_else(|| YoutubeError::Failed("Invidious: unexpected answer".into()))?;
    let next = (!videos.is_empty()).then(|| format!("{INVIDIOUS_PAGE}{}", page + 1));
    Ok(SearchPage { videos, next })
}

/// The videos of Invidious's `/api/v1/search`; `None` if it isn't that.
fn parse_invidious(reply: &Value) -> Option<Vec<Video>> {
    let video = |v: &Value| {
        let id = v["videoId"].as_str()?.to_owned();
        let channel_id = v["authorId"].as_str().map(str::to_owned);
        let live = if v["liveNow"].as_bool() == Some(true) {
            Live::Now
        } else if v["isUpcoming"].as_bool() == Some(true) {
            Live::Upcoming
        } else {
            Live::No
        };
        Some(Video {
            title: v["title"].as_str()?.to_owned(),
            channel: v["author"].as_str().unwrap_or_default().to_owned(),
            channel_url: channel_id.as_ref().map(|c| format!("{ORIGIN}/channel/{c}")),
            channel_id,
            duration: v["lengthSeconds"].as_u64().filter(|s| *s > 0).map(|s| s as u32),
            published: v["published"].as_i64().filter(|t| *t > 0),
            live,
            short: false,
            exact: v["published"].as_i64().is_some_and(|t| t > 0),
            views: v["viewCount"].as_u64(),
            id,
        })
    };
    Some(reply.as_array()?.iter().filter(|v| v["type"] == "video").filter_map(video).collect())
}

/// Search filter "Videos" + "This week".
const THIS_WEEK: &str = "EgQIAxAB";

/// This week's videos on each topic, the most watched of each topic first and
/// the topics taking turns. Anonymous, so neither my history nor my channels
/// shape what comes up.
pub fn discover(topics: &[String]) -> Result<Vec<Video>, YoutubeError> {
    let replies: Vec<Result<Value, YoutubeError>> = std::thread::scope(|scope| {
        let searches: Vec<_> = topics
            .iter()
            .map(|topic| {
                scope.spawn(move || {
                    InnerTube::anonymous().call("search", json!({ "query": topic, "params": THIS_WEEK }))
                })
            })
            .collect();
        searches
            .into_iter()
            .map(|search| search.join().unwrap_or_else(|_| Err(YoutubeError::Http("search failed".into()))))
            .collect()
    });
    let now = unix_now();
    let mut per_topic = Vec::new();
    let mut failure = None;
    for reply in replies {
        match reply {
            Ok(reply) => per_topic.push(parse_discover(&reply, now)),
            Err(e) => failure = Some(e),
        }
    }
    // One topic failing is fine while the others bring something.
    match failure {
        Some(e) if per_topic.iter().all(Vec::is_empty) => Err(e),
        _ => Ok(take_turns(per_topic)),
    }
}

/// The videos of a search reply with their views.
pub fn parse_discover(reply: &Value, now: i64) -> Vec<(Video, u64)> {
    let mut found = Vec::new();
    walk(reply, &mut |object| {
        if let Some(r) = object.get("videoRenderer")
            && let Some(video) = video_renderer(r, now)
        {
            let views = text(&r["viewCountText"]).and_then(|t| first_number(&t)).unwrap_or(0);
            found.push((video, views));
        }
    });
    found
}

/// One video of each topic in turn, each topic's most watched first, so a
/// big topic doesn't bury a small one; without repeats (a video can match two).
/// What YouTube puts next to each of `ids`, one from each in turn, without
/// repeats nor `ids` themselves.
pub fn up_next(ids: &[String], cookies: Option<&Path>) -> Result<Vec<Video>, YoutubeError> {
    let replies: Vec<Result<Watch, YoutubeError>> = std::thread::scope(|scope| {
        let calls: Vec<_> = ids.iter().map(|id| scope.spawn(move || watch(id, cookies))).collect();
        calls.into_iter().map(|c| c.join().unwrap_or_else(|_| Err(YoutubeError::Http("next failed".into())))).collect()
    });
    let mut lists = Vec::new();
    let mut failure = None;
    for reply in replies {
        match reply {
            // In YouTube's order: no views to sort by.
            Ok(watch) => lists.push(watch.related.into_iter().map(|v| (v, 0)).collect()),
            Err(e) => failure = Some(e),
        }
    }
    if let Some(e) = failure.filter(|_| lists.iter().all(Vec::is_empty)) {
        return Err(e);
    }
    let mut videos = take_turns(lists);
    videos.retain(|v| !ids.contains(&v.id));
    Ok(videos)
}

fn take_turns(per_topic: Vec<Vec<(Video, u64)>>) -> Vec<Video> {
    let mut queues: Vec<_> = per_topic
        .into_iter()
        .map(|mut found| {
            found.sort_by_key(|(_, views)| std::cmp::Reverse(*views));
            found.into_iter()
        })
        .collect();
    let mut seen = HashSet::new();
    let mut videos = Vec::new();
    loop {
        let mut any = false;
        for queue in &mut queues {
            if let Some((video, _)) = queue.next() {
                any = true;
                if seen.insert(video.id.clone()) {
                    videos.push(video);
                }
            }
        }
        if !any {
            return videos;
        }
    }
}

/// Videos and the next-page token of a search reply (first page or continuation).
pub fn parse_search(reply: &Value, now: i64) -> SearchPage {
    let mut page = SearchPage::default();
    let mut seen = HashSet::new();
    walk(reply, &mut |object| {
        if let Some(video) = object.get("videoRenderer").and_then(|r| video_renderer(r, now))
            && seen.insert(video.id.clone())
        {
            page.videos.push(video);
        }
        if let Some(token) = continuation_token(object) {
            page.next = Some(token.to_owned());
        }
    });
    page
}

fn video_renderer(r: &Value, now: i64) -> Option<Video> {
    let owner = &r["ownerText"]["runs"][0];
    let channel_id = owner["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str().map(str::to_owned);
    let badges = r["badges"].to_string() + &r["thumbnailOverlays"].to_string();
    // Members-only videos can't be played without joining the channel: left out of the lists.
    if badges.contains("MEMBERS_ONLY") {
        return None;
    }
    let live = if r.get("upcomingEventData").is_some() {
        Live::Upcoming
    } else if badges.contains("LIVE") {
        Live::Now
    } else {
        Live::No
    };
    Some(Video {
        id: r["videoId"].as_str()?.to_owned(),
        title: text(&r["title"])?,
        channel: owner["text"].as_str().unwrap_or_default().to_owned(),
        channel_url: channel_id.as_ref().map(|id| format!("{ORIGIN}/channel/{id}")),
        channel_id,
        duration: text(&r["lengthText"]).and_then(|t| parse_clock(&t)),
        published: text(&r["publishedTimeText"]).and_then(|t| parse_age(&t, now)),
        live,
        short: r["navigationEndpoint"]["commandMetadata"]["webCommandMetadata"]["url"]
            .as_str()
            .is_some_and(|url| url.starts_with("/shorts/")),
        exact: false,
        views: text(&r["viewCountText"]).or_else(|| text(&r["shortViewCountText"])).and_then(|t| parse_views(&t)),
    })
}

/// `"1:52:00"` → 6720 seconds.
/// What the watch page says about a video, and what it suggests next.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Watch {
    pub views: Option<u64>,
    pub likes: Option<u64>,
    /// When it was published, approximately (YouTube says "3 weeks ago").
    pub published: Option<i64>,
    /// `published` is the real day, not an estimate from "3 weeks ago".
    pub date_exact: bool,
    /// Who uploaded it: id, name and address.
    pub channel: Option<(String, String, String)>,
    /// The channel's subscribers, shortened by YouTube: `559K`.
    pub subscribers: Option<String>,
    /// "Up next".
    pub related: Vec<Video>,
    /// What the author wrote under the video.
    pub description: Option<String>,
    /// How I rated it; `None` without a login.
    pub rating: Option<Rating>,
    /// Asks YouTube for the comments (see [`comments`]).
    pub comments_token: Option<String>,
}

/// A top comment of a video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub author: String,
    pub text: String,
    /// As YouTube shortens it: `"1.2K"`.
    pub likes: Option<String>,
    /// `"hace 2 años"`, in the language asked for.
    pub published: Option<String>,
}

/// The first page of a video's top comments, in `hl` (`"es"`, `"en"`).
pub fn comments(token: &str, hl: &'static str) -> Result<Vec<Comment>, YoutubeError> {
    let reply = InnerTube { hl, ..InnerTube::anonymous() }.call("next", json!({ "continuation": token }))?;
    Ok(parse_comments(&reply))
}

/// Comments in YouTube's newer entity format and in the older renderer.
pub fn parse_comments(reply: &Value) -> Vec<Comment> {
    let mut comments = Vec::new();
    walk(reply, &mut |map| {
        if let Some(c) = map.get("commentEntityPayload") {
            let body = c["properties"]["content"]["content"].as_str().unwrap_or_default();
            if !body.is_empty() {
                let some = |v: &Value| v.as_str().filter(|s| !s.is_empty()).map(str::to_owned);
                comments.push(Comment {
                    author: c["author"]["displayName"].as_str().unwrap_or_default().to_owned(),
                    text: body.to_owned(),
                    likes: some(&c["toolbar"]["likeCountNotliked"]).filter(|l| l.trim() != "0"),
                    published: some(&c["properties"]["publishedTime"]),
                });
            }
        } else if let Some(c) = map.get("commentRenderer")
            && let Some(body) = text(&c["contentText"]).filter(|t| !t.is_empty())
        {
            comments.push(Comment {
                author: text_or_empty(&c["authorText"]),
                text: body,
                likes: text(&c["voteCount"]),
                published: text(&c["publishedTimeText"]),
            });
        }
    });
    comments
}

fn text_or_empty(value: &Value) -> String {
    text(value).unwrap_or_default()
}

/// My vote on a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Rating {
    #[default]
    None,
    Like,
    Dislike,
}

impl Rating {
    /// YouTube's `likeStatus`: `LIKE`, `DISLIKE`, `INDIFFERENT`.
    fn from_status(status: &str) -> Self {
        match status {
            "LIKE" => Self::Like,
            "DISLIKE" => Self::Dislike,
            _ => Self::None,
        }
    }

    fn endpoint(self) -> &'static str {
        match self {
            Self::None => "like/removelike",
            Self::Like => "like/like",
            Self::Dislike => "like/dislike",
        }
    }
}

/// The watch page of `id`: details and related videos (about a second).
/// With a login it also says how I rated the video.
pub fn watch(id: &str, cookies: Option<&Path>) -> Result<Watch, YoutubeError> {
    let signed = cookies.and_then(|c| InnerTube::new(c).ok());
    let logged_in = signed.is_some();
    let reply = signed.unwrap_or_else(InnerTube::anonymous).call("next", json!({ "videoId": id }))?;
    let mut watch = parse_watch(&reply, unix_now());
    if !logged_in {
        watch.rating = None;
    }
    Ok(watch)
}

/// Deletes one of my playlists, for good.
pub fn delete_playlist(cookies: &Path, id: &str) -> Result<(), YoutubeError> {
    InnerTube::new(cookies)?.call("playlist/delete", json!({ "playlistId": id }))?;
    Ok(())
}

/// Adds a video to one of my playlists (`WL` is Watch later), or takes it out.
pub fn edit_playlist(cookies: &Path, playlist: &str, video: &str, add: bool) -> Result<(), YoutubeError> {
    let reply = InnerTube::new(cookies)?.call("browse/edit_playlist", playlist_edit(playlist, video, add))?;
    match reply["status"].as_str() {
        Some("STATUS_SUCCEEDED") => Ok(()),
        other => Err(YoutubeError::Http(other.unwrap_or("YouTube no hizo el cambio").to_owned())),
    }
}

fn playlist_edit(playlist: &str, video: &str, add: bool) -> Value {
    let action = if add {
        json!({ "action": "ACTION_ADD_VIDEO", "addedVideoId": video })
    } else {
        json!({ "action": "ACTION_REMOVE_VIDEO_BY_VIDEO_ID", "removedVideoId": video })
    };
    json!({ "playlistId": playlist, "actions": [action] })
}

/// Likes, dislikes or takes my vote back from a video.
pub fn rate(cookies: &Path, video_id: &str, rating: Rating) -> Result<(), YoutubeError> {
    InnerTube::new(cookies)?.call(rating.endpoint(), json!({ "target": { "videoId": video_id } }))?;
    Ok(())
}

pub fn parse_watch(reply: &Value, now: i64) -> Watch {
    let mut watch = Watch::default();
    let mut seen = HashSet::new();
    walk(reply, &mut |object| {
        if let Some(primary) = object.get("videoPrimaryInfoRenderer") {
            // `originalViewCount` is sometimes "0" while the text says "6,984 views".
            let views = &primary["viewCount"]["videoViewCountRenderer"];
            watch.views = text(&views["viewCount"])
                .and_then(|t| first_number(&t))
                .or_else(|| views["originalViewCount"].as_str().and_then(|v| v.parse().ok()).filter(|n| *n > 0));
            // The date text names the day ("Oct 8, 2024"); the relative one only guesses.
            match text(&primary["dateText"]).and_then(|t| parse_date_text(&t)) {
                Some(day) => (watch.published, watch.date_exact) = (Some(day), true),
                None => watch.published = text(&primary["relativeDateText"]).and_then(|t| parse_age(&t, now)),
            }
            let mut likes = None;
            walk(primary, &mut |o| {
                // "like this video along with 733 other people"
                if let Some(label) = o.get("accessibilityText").and_then(Value::as_str)
                    && label.contains("along with")
                {
                    likes = likes.or_else(|| first_number(label));
                }
            });
            watch.likes = likes;
        }
        if watch.rating.is_none()
            && let Some(status) = object.get("likeStatusEntity").and_then(|e| e["likeStatus"].as_str())
        {
            watch.rating = Some(Rating::from_status(status));
        }
        // The comments section starts empty, with the token that fills it.
        if watch.comments_token.is_none()
            && object.get("sectionIdentifier").and_then(Value::as_str) == Some("comment-item-section")
        {
            walk(&object["contents"], &mut |o| {
                if let Some(token) = o
                    .get("continuationCommand")
                    .and_then(|c| c["token"].as_str())
                    .filter(|_| watch.comments_token.is_none())
                {
                    watch.comments_token = Some(token.to_owned());
                }
            });
        }
        if let Some(secondary) = object.get("videoSecondaryInfoRenderer") {
            watch.description = secondary["attributedDescription"]["content"].as_str().map(str::to_owned);
        }
        if let Some(owner) = object.get("videoOwnerRenderer") {
            watch.subscribers =
                text(&owner["subscriberCountText"]).and_then(|t| t.split_whitespace().next().map(str::to_owned));
            let endpoint = &owner["navigationEndpoint"]["browseEndpoint"];
            if let (Some(id), Some(name)) = (endpoint["browseId"].as_str(), text(&owner["title"])) {
                let url = endpoint["canonicalBaseUrl"]
                    .as_str()
                    .map_or_else(|| format!("{ORIGIN}/channel/{id}"), |path| format!("{ORIGIN}{path}"));
                watch.channel = Some((id.to_owned(), name, url));
            }
        }
        if let Some(video) = object.get("lockupViewModel").and_then(|l| lockup_video(l, now))
            && seen.insert(video.id.clone())
        {
            watch.related.push(video);
        }
    });
    watch
}

/// A suggested video in YouTube's newer "lockup" format.
fn lockup_video(lockup: &Value, now: i64) -> Option<Video> {
    if lockup["contentType"] != "LOCKUP_CONTENT_TYPE_VIDEO" {
        return None; // playlists, mixes
    }
    let metadata = &lockup["metadata"]["lockupMetadataViewModel"];
    let rows: Vec<Vec<&str>> = metadata["metadata"]["contentMetadataViewModel"]["metadataRows"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|row| {
            row["metadataParts"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|p| p["text"]["content"].as_str())
                .collect()
        })
        .collect();
    let channel = &metadata["image"]["decoratedAvatarViewModel"]["rendererContext"]["commandContext"]["onTap"]["innertubeCommand"]
        ["browseEndpoint"];
    if metadata["metadata"].to_string().contains("BADGE_MEMBERS_ONLY") {
        return None; // members-only: can't be played without joining the channel
    }
    let mut badges = Vec::new();
    walk(&lockup["contentImage"], &mut |o| {
        if let Some(text) = o.get("thumbnailBadgeViewModel").and_then(|b| b["text"].as_str()) {
            badges.push(text);
        }
    });
    let live = if badges.iter().any(|b| b.eq_ignore_ascii_case("live")) { Live::Now } else { Live::No };
    Some(Video {
        id: lockup["contentId"].as_str()?.to_owned(),
        title: metadata["title"]["content"].as_str()?.to_owned(),
        channel: rows.first().and_then(|r| r.first()).map(|c| (*c).to_owned()).unwrap_or_default(),
        channel_id: channel["browseId"].as_str().map(str::to_owned),
        channel_url: channel["canonicalBaseUrl"].as_str().map(|path| format!("{ORIGIN}{path}")),
        duration: badges.iter().find_map(|b| parse_clock(b)),
        published: rows.get(1).and_then(|r| r.iter().find_map(|part| parse_age(part, now))),
        live,
        short: false, // Shorts come as `shortsLockupViewModel`, not read here
        exact: false,
        views: rows.iter().flatten().find_map(|part| parse_views(part)),
    })
}

/// `733` in "along with 733 other people"; `1,234` counts as 1234.
fn first_number(text: &str) -> Option<u64> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let digits: String =
        text[start..].chars().take_while(|c| c.is_ascii_digit() || *c == ',').filter(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// What is said in a video, with the second each line starts at: the
/// subtitles yt-dlp finds in `langs` (manual ones before automatic ones).
pub fn transcript(video: &str, langs: &[&str]) -> Result<Vec<(u32, String)>, YoutubeError> {
    if !is_video_id(video) {
        return Err(YoutubeError::Failed("not a video".into()));
    }
    let dir = std::env::temp_dir().join(format!("tubetui-transcript-{}-{video}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let result = (|| {
        let output = Command::new(crate::doctor::program("yt-dlp"))
            .args(["--ignore-config", "--skip-download", "--write-subs", "--write-auto-subs", "--no-playlist"])
            .args(["--sub-format", "vtt", "--sub-langs", &langs.join(",")])
            .arg("-o")
            .arg(dir.join("%(id)s.%(ext)s"))
            .arg("--")
            .arg(format!("{ORIGIN}/watch?v={video}"))
            .stdin(std::process::Stdio::null())
            .output()?;
        if !output.status.success() {
            return Err(YoutubeError::Failed(String::from_utf8_lossy(&output.stderr).trim().to_owned()));
        }
        for lang in langs {
            if let Ok(text) = std::fs::read_to_string(dir.join(format!("{video}.{lang}.vtt"))) {
                return Ok(parse_vtt(&text));
            }
        }
        Err(YoutubeError::Failed("no subtitles".into()))
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

/// WebVTT → `(second, line)`. YouTube's automatic captions repeat the
/// previous line in every cue, so only the last line of a cue counts.
pub fn parse_vtt(text: &str) -> Vec<(u32, String)> {
    let mut lines: Vec<(u32, String)> = Vec::new();
    for cue in text.replace("\r\n", "\n").split("\n\n") {
        let mut rows = cue.lines().skip_while(|l| !l.contains("-->"));
        let Some(timing) = rows.next() else { continue };
        let Some(start) = timing.split("-->").next().and_then(|t| parse_vtt_time(t.trim())) else { continue };
        let said = rows.filter_map(|row| {
            let mut plain = String::new();
            let mut tag = false;
            for c in row.chars() {
                match c {
                    '<' => tag = true,
                    '>' => tag = false,
                    c if !tag => plain.push(c),
                    _ => {}
                }
            }
            let plain = plain.replace("&amp;", "&").replace("&gt;", ">").replace("&lt;", "<").replace("&nbsp;", " ");
            let plain = plain.trim().to_owned();
            (!plain.is_empty()).then_some(plain)
        });
        let Some(said) = said.last() else { continue };
        if lines.last().is_some_and(|(_, last)| *last == said) {
            continue;
        }
        lines.push((start, said));
    }
    lines
}

/// `00:01:02.500` or `01:02.500` → seconds.
fn parse_vtt_time(text: &str) -> Option<u32> {
    let seconds = text.split('.').next()?;
    parse_clock(seconds)
}

/// `"1,234 views"`, `"1.2M views"`, `"1,2 M de vistas"`, `"No views"` → a count.
/// Live counts ("1,234 watching") are not views.
fn parse_views(text: &str) -> Option<u64> {
    let lower = text.trim().to_lowercase();
    if !["view", "vista", "visualiz"].iter().any(|word| lower.contains(word)) {
        return None;
    }
    if lower.starts_with("no ") || lower.starts_with("sin ") {
        return Some(0);
    }
    let start = lower.find(|c: char| c.is_ascii_digit())?;
    let number: String = lower[start..].chars().take_while(|c| c.is_ascii_digit() || matches!(c, ',' | '.')).collect();
    let rest = lower[start + number.len()..].trim_start();
    let scale = if rest.starts_with("mill") {
        1e6
    } else if rest.starts_with("mil") || rest.starts_with('k') {
        1e3
    } else if rest.starts_with('m') {
        1e6
    } else if rest.starts_with('b') {
        1e9
    } else {
        // `5,771` and `81.605.110` both write thousands with a separator.
        return number.chars().filter(char::is_ascii_digit).collect::<String>().parse().ok();
    };
    let value: f64 = number.replace(',', ".").parse().ok()?;
    Some((value * scale).round() as u64)
}

/// `"Oct 8, 2024"`, `"Premiered Oct 8, 2024"`, `"8 oct 2024"`, `"8 de octubre de 2024"`
/// → midday of that day. Without a month, a day and a year it is not a date.
fn parse_date_text(text: &str) -> Option<i64> {
    const NAMES: [[&str; 2]; 12] = [
        ["jan", "ene"],
        ["feb", "feb"],
        ["mar", "mar"],
        ["apr", "abr"],
        ["may", "may"],
        ["jun", "jun"],
        ["jul", "jul"],
        ["aug", "ago"],
        ["sep", "sep"],
        ["oct", "oct"],
        ["nov", "nov"],
        ["dec", "dic"],
    ];
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let month = words.iter().find_map(|w| {
        let w = w.get(..3).filter(|_| w.chars().all(|c| c.is_alphabetic()))?;
        NAMES.iter().position(|names| names.contains(&w))
    })? as u32
        + 1;
    let numbers: Vec<i64> = words.iter().filter_map(|w| w.parse().ok()).collect();
    let year = *numbers.iter().find(|n| (1990..=2100).contains(*n))?;
    let day = *numbers.iter().find(|n| (1..=31).contains(*n))?;
    Some(crate::domain::days_from_civil(year, month, day as u32) * DAY + DAY / 2)
}

fn parse_clock(text: &str) -> Option<u32> {
    text.split(':').try_fold(0u32, |total, part| Some(total * 60 + part.trim().parse::<u32>().ok()?))
}

/// `"3 weeks ago"`, `"Streamed 1 year ago"`, and the short form of suggested
/// videos, `"3h ago"`, `"2mo ago"` → an approximate Unix time.
fn parse_age(text: &str, now: i64) -> Option<i64> {
    if let Some((_, after)) = text.split_once("hace ") {
        return parse_age_es(after, now);
    }
    let text = text.trim_start_matches("Streamed ");
    let digits = text.find(|c: char| !c.is_ascii_digit()).filter(|end| *end > 0)?;
    let n: i64 = text[..digits].parse().ok()?;
    let rest = text[digits..].trim_start();
    if !rest.ends_with(" ago") {
        return None;
    }
    let unit = match rest.split_whitespace().next()?.trim_end_matches('s') {
        "second" => 1,
        "minute" | "m" | "min" => 60,
        "hour" | "h" => 3_600,
        "day" | "d" => 86_400,
        "week" | "w" | "wk" => 7 * 86_400,
        "month" | "mo" => 30 * 86_400,
        "year" | "y" | "yr" => 365 * 86_400,
        _ => return None,
    };
    Some(now - n * unit)
}

/// `"3 semanas"`, `"1 año"`, `"5 h"` (what follows "hace ") → an approximate Unix time.
fn parse_age_es(text: &str, now: i64) -> Option<i64> {
    let digits = text.find(|c: char| !c.is_ascii_digit()).filter(|end| *end > 0)?;
    let n: i64 = text[..digits].parse().ok()?;
    let unit = match text[digits..].split_whitespace().next()?.to_lowercase().as_str() {
        "segundo" | "segundos" | "s" => 1,
        "minuto" | "minutos" | "min" => 60,
        "hora" | "horas" | "h" => 3_600,
        "día" | "días" | "dia" | "dias" | "d" => 86_400,
        "semana" | "semanas" | "sem" => 7 * 86_400,
        "mes" | "meses" => 30 * 86_400,
        "año" | "años" | "ano" | "anos" | "a" => 365 * 86_400,
        _ => return None,
    };
    Some(now - n * unit)
}

fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// The `hl` YouTube is asked for: Spanish or English (see [`speak`]).
fn spoken() -> &'static str {
    if SPANISH.load(std::sync::atomic::Ordering::Relaxed) { "es" } else { "en" }
}

/// Whether requests ask for Spanish (see [`speak`]).
static SPANISH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The language YouTube answers in: the one chosen for titles, so a video
/// with a title in that language shows it and not the English one.
pub fn speak(lang: crate::i18n::Lang) {
    SPANISH.store(lang == crate::i18n::Lang::Es, std::sync::atomic::Ordering::Relaxed);
}

/// Client for `youtubei/v1`: signed with the session cookies, or anonymous.
struct InnerTube {
    agent: ureq::Agent,
    cookie_header: String,
    jar: std::collections::HashMap<String, String>,
    /// Interface language of the answers: the one chosen for titles (see
    /// [`speak`]); the history is always asked in English to read its days.
    hl: &'static str,
}

impl InnerTube {
    fn new(cookies: &Path) -> Result<Self, YoutubeError> {
        let text = std::fs::read_to_string(cookies).map_err(|_| YoutubeError::NoSession)?;
        let jar = session::parse_cookies(&text);
        session::authorization(&jar, 0).ok_or(YoutubeError::NoSession)?;
        let cookie_header = jar.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ");
        let hl = spoken();
        Ok(Self { agent: agent(), cookie_header, jar, hl })
    }

    /// Without login, for public data like searches.
    fn anonymous() -> Self {
        Self { agent: agent(), cookie_header: String::new(), jar: Default::default(), hl: spoken() }
    }

    fn call(&self, endpoint: &str, mut body: Value) -> Result<Value, YoutubeError> {
        body["context"] = json!({ "client": { "clientName": "WEB", "clientVersion": CLIENT_VERSION, "hl": self.hl } });
        let mut request = self
            .agent
            .post(&format!("{ORIGIN}/youtubei/v1/{endpoint}?prettyPrint=false"))
            .header("Content-Type", "application/json")
            .header("Origin", ORIGIN)
            .header("X-Origin", ORIGIN)
            .header("User-Agent", USER_AGENT);
        if !self.jar.is_empty() {
            let auth = session::authorization(&self.jar, unix_now() as u64).ok_or(YoutubeError::NoSession)?;
            request = request
                .header("Authorization", &auth)
                .header("X-Goog-AuthUser", "0")
                .header("Cookie", &self.cookie_header);
        }
        let text = request
            .send(body.to_string())
            .and_then(|mut reply| reply.body_mut().read_to_string())
            .map_err(|e| YoutubeError::Http(e.to_string()))?;
        Ok(serde_json::from_str(&text)?)
    }
}

fn agent() -> ureq::Agent {
    crate::http::config().timeout_global(Some(Duration::from_secs(20))).build().into()
}

/// Calls `visit` on every object in a JSON tree.
fn walk<'a>(value: &'a Value, visit: &mut impl FnMut(&'a serde_json::Map<String, Value>)) {
    match value {
        Value::Object(map) => {
            visit(map);
            map.values().for_each(|v| walk(v, visit));
        }
        Value::Array(items) => items.iter().for_each(|v| walk(v, visit)),
        _ => {}
    }
}

fn text(value: &Value) -> Option<String> {
    value["simpleText"].as_str().map(str::to_owned).or_else(|| {
        let runs = value["runs"].as_array()?;
        Some(runs.iter().filter_map(|r| r["text"].as_str()).collect())
    })
}

/// `channelRenderer`s of a channels page.
pub fn collect_channels(page: &Value) -> Vec<Channel> {
    let mut channels = Vec::new();
    walk(page, &mut |map| {
        let Some(r) = map.get("channelRenderer") else { return };
        let Some(id) = r["channelId"].as_str() else { return };
        // YouTube puts the subscriber count in either field depending on the page.
        let followers = [&r["videoCountText"], &r["subscriberCountText"]]
            .into_iter()
            .filter_map(text)
            .find(|t| t.contains("suscript") || t.contains("subscri"));
        // And the @handle in the other one.
        let handle =
            [&r["subscriberCountText"], &r["videoCountText"]].into_iter().filter_map(text).find(|t| t.starts_with('@'));
        channels.push(Channel {
            id: id.to_owned(),
            name: text(&r["title"]).unwrap_or_else(|| id.to_owned()),
            url: format!("{ORIGIN}/channel/{id}"),
            followers,
            handle,
            description: text(&r["descriptionSnippet"]).and_then(description),
            avatar: avatar(&r["thumbnail"]["thumbnails"]),
        });
    });
    channels
}

/// Continuation tokens of a channels page (one per sort order).
pub fn collect_continuations(page: &Value) -> Vec<String> {
    let mut tokens = Vec::new();
    walk(page, &mut |map| {
        if let Some(token) = map.get("continuationCommand").and_then(|c| c["token"].as_str()) {
            tokens.push(token.to_owned());
        }
    });
    tokens
}

/// Channels listed in the sidebar ("guide").
pub fn collect_guide_channels(guide: &Value) -> Vec<Channel> {
    let mut channels = Vec::new();
    walk(guide, &mut |map| {
        let Some(entry) = map.get("guideEntryRenderer") else { return };
        let Some(id) = entry["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str() else { return };
        if id.starts_with("UC") {
            channels.push(Channel {
                id: id.to_owned(),
                name: text(&entry["formattedTitle"]).unwrap_or_else(|| id.to_owned()),
                url: format!("{ORIGIN}/channel/{id}"),
                followers: None,
                handle: None,
                description: None,
                avatar: avatar(&entry["thumbnail"]["thumbnails"]),
            });
        }
    });
    channels
}

/// Reads `updateSubscribeButtonAction.subscribed` from the API reply.
pub fn parse_subscription_reply(reply: &Value) -> Option<bool> {
    reply["actions"].as_array()?.iter().find_map(|a| a["updateSubscribeButtonAction"]["subscribed"].as_bool())
}

/// What `url` weighs in `format`, and how long it is. Blocking, a few seconds.
pub fn size(url: &str, format: &str, cookies: Option<&Path>) -> Result<crate::domain::Size, YoutubeError> {
    let mut args: Vec<String> =
        ["--no-warnings", "--skip-download", "--no-playlist", "-f", format].map(String::from).into();
    args.extend(["--print", "%(filesize,filesize_approx)s|%(duration)s|%(height)s"].map(String::from));
    if let Some(cookies) = cookies {
        args.extend(["--cookies".into(), cookies.display().to_string()]);
    }
    args.push(url.to_owned());
    Ok(crate::domain::parse_size(&run_yt_dlp(&args)?))
}

pub fn is_video_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

/// Recognizes YouTube video links, including links copied without a scheme.
pub fn video_id_from_link(link: &str) -> Option<&str> {
    if link.chars().any(char::is_whitespace) {
        return None;
    }
    let link = link.strip_prefix("https://").or_else(|| link.strip_prefix("http://")).unwrap_or(link);
    let (host, address) = link.split_once('/')?;
    let address = address.split('#').next()?;
    let (path, query) = address.split_once('?').unwrap_or((address, ""));
    let path = path.trim_end_matches('/');
    let id = if host.eq_ignore_ascii_case("youtu.be") {
        path
    } else if ["youtube.com", "www.youtube.com", "m.youtube.com", "music.youtube.com"]
        .iter()
        .any(|domain| host.eq_ignore_ascii_case(domain))
    {
        match path {
            "watch" => query.split('&').filter_map(|field| field.split_once('=')).find(|(key, _)| *key == "v")?.1,
            _ => match path.split_once('/')? {
                ("shorts" | "live" | "embed", id) => id,
                _ => return None,
            },
        }
    } else {
        return None;
    };
    is_video_id(id).then_some(id)
}

/// Attempts to mark a completed video. A successful exit only confirms that
/// yt-dlp finished. Tracking failures may be nonfatal and history can be paused.
pub fn mark_watched(cookies: &Path, id: &str, permit: &session::WritePermit) -> std::io::Result<()> {
    let mut command = Command::new(crate::doctor::program("yt-dlp"));
    mark_watched_with(&mut command, cookies, id, permit)
}

fn mark_watched_with(
    command: &mut Command,
    cookies: &Path,
    id: &str,
    permit: &session::WritePermit,
) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    use std::process::Stdio;

    if !is_video_id(id) || !session::has_login(&std::fs::read_to_string(cookies)?) {
        return Err(Error::new(ErrorKind::InvalidInput, "a YouTube video and login are required"));
    }
    let copy = JarCopy::new(cookies)?;
    command
        .args(["--ignore-config", "--mark-watched", "--simulate", "--no-playlist", "--cookies"])
        .arg(copy.path())
        .arg("--")
        .arg(format!("{ORIGIN}/watch?v={id}"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let child = permit.while_current(|| command.spawn())?;
    wait_for_history(child, permit, Duration::from_secs(45))
}

fn wait_for_history(
    mut child: std::process::Child,
    permit: &session::WritePermit,
    timeout: Duration,
) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    let deadline = std::time::Instant::now() + timeout;
    let error = loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => return Err(Error::other("yt-dlp failed to mark the video")),
            Ok(None) => {}
            Err(error) => break error,
        }
        if !permit.is_current() {
            break ErrorKind::Interrupted.into();
        }
        if std::time::Instant::now() >= deadline {
            break ErrorKind::TimedOut.into();
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let _ = child.kill();
    child.wait()?;
    Err(error)
}

fn run_yt_dlp(args: &[String]) -> Result<String, YoutubeError> {
    let output = Command::new(crate::doctor::program("yt-dlp")).args(crate::doctor::js_runtime_args()).args(args).output()?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    // With --ignore-errors a partial list still comes back on stdout.
    if !output.status.success() && stdout.trim().is_empty() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let reason = stderr.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("sin detalle");
        return Err(YoutubeError::Failed(reason.trim().to_owned()));
    }
    Ok(stdout)
}

#[derive(Deserialize)]
struct FlatList<T> {
    #[serde(default = "Vec::new")]
    entries: Vec<Option<T>>,
}

#[derive(Deserialize)]
struct VideoEntry {
    id: String,
    title: Option<String>,
    channel: Option<String>,
    uploader: Option<String>,
    channel_id: Option<String>,
    channel_url: Option<String>,
    uploader_url: Option<String>,
    duration: Option<f64>,
    timestamp: Option<i64>,
    live_status: Option<String>,
    view_count: Option<u64>,
    /// `https://www.youtube.com/shorts/…` for Shorts.
    url: Option<String>,
    /// `subscriber_only` for a members-only video.
    availability: Option<String>,
}

#[derive(Deserialize)]
struct ChannelEntry {
    id: String,
    title: Option<String>,
    url: Option<String>,
    channel_follower_count: Option<u64>,
    /// The @handle.
    uploader_id: Option<String>,
    description: Option<String>,
    thumbnails: Option<Value>,
}

/// Parses `yt-dlp --flat-playlist -J` video lists. Entries without a title
/// (private or deleted videos) are skipped.
pub fn parse_videos(json: &str) -> Result<Vec<Video>, serde_json::Error> {
    let playlist: FlatList<VideoEntry> = serde_json::from_str(json)?;
    Ok(playlist.entries.into_iter().flatten().filter_map(video_from_entry).collect())
}

fn video_from_entry(e: VideoEntry) -> Option<Video> {
    if e.availability.as_deref() == Some("subscriber_only") {
        return None;
    }
    Some(Video {
        title: e.title?,
        channel: e.channel.or(e.uploader).unwrap_or_default(),
        channel_id: e.channel_id,
        channel_url: e.channel_url.or(e.uploader_url),
        duration: e.duration.map(|d| d.round() as u32),
        published: e.timestamp,
        live: match e.live_status.as_deref() {
            Some("is_live") => Live::Now,
            Some("is_upcoming") => Live::Upcoming,
            _ => Live::No,
        },
        short: e.url.as_deref().is_some_and(|url| url.contains("/shorts/")),
        // A flat listing dates its entries from "3 weeks ago" too.
        exact: false,
        views: e.view_count,
        id: e.id,
    })
}

/// A channel description without its blank lines and padding; none if empty.
fn description(text: String) -> Option<String> {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// Parses yt-dlp channel lists (channel search).
pub fn parse_channels(json: &str) -> Result<Vec<Channel>, serde_json::Error> {
    let playlist: FlatList<ChannelEntry> = serde_json::from_str(json)?;
    Ok(playlist
        .entries
        .into_iter()
        .flatten()
        .filter(|e| e.id.starts_with("UC"))
        .map(|e| Channel {
            url: e.url.unwrap_or_else(|| format!("{ORIGIN}/channel/{}", e.id)),
            name: e.title.unwrap_or_else(|| e.id.clone()),
            followers: e.channel_follower_count.map(|n| format!("{} suscriptores", compact(n))),
            handle: e.uploader_id.filter(|h| h.starts_with('@')),
            description: e.description.and_then(description),
            avatar: e.thumbnails.as_ref().and_then(avatar),
            id: e.id,
        })
        .collect())
}

/// `950`, `12 k`, `1,2 M`.
pub fn compact(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => format!("{} k", n / 1_000),
        _ => format!("{},{} M", n / 1_000_000, n % 1_000_000 / 100_000),
    }
}

/// Starts the progress lines yt-dlp prints, `tubetui 45.3%|1.12MiB/s|00:12`
/// (read by `domain::parse_progress`).
pub const PROGRESS_PREFIX: &str = "tubetui ";

/// Pieces go to `temp` (one folder per download) and only the finished files
/// to `dir`: a cancelled download leaves nothing behind once `temp` is gone.
pub fn download_args(
    url: &str,
    format: &str,
    sort: Option<&str>,
    sub_lang: &str,
    dir: &Path,
    temp: &Path,
    cookies: Option<&Path>,
) -> Vec<String> {
    let mut args: Vec<String> = vec!["-f".into(), format.into(), "--no-playlist".into()];
    if let Some(sort) = sort {
        args.extend(["-S".into(), sort.into()]);
    }
    // Progress lines, then the final file, on stdout.
    args.extend(["--newline", "--progress", "--progress-template"].map(String::from));
    args.push(format!(
        "download:{PROGRESS_PREFIX}%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s"
    ));
    args.extend(["--print", "after_move:filepath"].map(String::from));
    args.extend(["--write-subs", "--write-auto-subs", "--sub-langs"].map(String::from));
    args.push(crate::config::sub_langs(sub_lang));
    args.extend(["-P".into(), format!("home:{}", dir.display())]);
    args.extend(["-P".into(), format!("temp:{}", temp.display())]);
    args.extend(["-o".into(), "%(title)s.%(ext)s".into()]);
    if let Some(cookies) = cookies {
        args.extend(["--cookies".into(), cookies.display().to_string()]);
    }
    args.push(url.into());
    args
}

/// `args` of a download, for only the part between two seconds.
pub fn clip_args(mut args: Vec<String>, start: u32, end: u32) -> Vec<String> {
    let url = args.pop();
    for arg in &mut args {
        if arg == "%(title)s.%(ext)s" {
            *arg = "%(title)s [%(section_start)s-%(section_end)s].%(ext)s".into();
        }
    }
    // Not `--force-keyframes-at-cuts`: re-encoding the cuts failed with some ffmpeg builds.
    args.extend(["--download-sections".into(), format!("*{start}-{end}")]);
    args.extend(url);
    args
}

/// The link of a video at a second: `https://www.youtube.com/watch?v=ID&t=83s`.
pub fn link_at(video: &str, second: u32) -> String {
    format!("{ORIGIN}/watch?v={video}&t={second}s")
}

/// Downloads with subtitles, calling `progress` on every progress line;
/// blocking. The yt-dlp process waits in `slot` meanwhile, so another thread
/// can kill it (cancel). Returns the downloaded file.
///
/// yt-dlp gives up on the whole video when a subtitle fails, which YouTube
/// causes often with the translated ones: then it tries again asking for less.
pub fn download(
    args: &[String],
    slot: &std::sync::Mutex<Option<std::process::Child>>,
    mut progress: impl FnMut(u16, String, String),
) -> Result<std::path::PathBuf, YoutubeError> {
    let mut args = args.to_vec();
    loop {
        match download_once(&args, slot, &mut progress) {
            Err(YoutubeError::Failed(why)) if why.contains("subtitles") => match fewer_subtitles(&args) {
                Some(fewer) => args = fewer,
                None => return Err(YoutubeError::Failed(why)),
            },
            result => return result,
        }
    }
}

/// The same download without the automatic subtitles, or then without any;
/// `None` when there are none left to drop.
fn fewer_subtitles(args: &[String]) -> Option<Vec<String>> {
    let mut fewer = args.to_vec();
    if let Some(i) = fewer.iter().position(|a| a == "--write-auto-subs") {
        fewer.remove(i);
        return Some(fewer);
    }
    let i = fewer.iter().position(|a| a == "--write-subs")?;
    fewer.remove(i);
    if let Some(i) = fewer.iter().position(|a| a == "--sub-langs") {
        fewer.drain(i..(i + 2).min(fewer.len()));
    }
    Some(fewer)
}

fn download_once(
    args: &[String],
    slot: &std::sync::Mutex<Option<std::process::Child>>,
    progress: &mut impl FnMut(u16, String, String),
) -> Result<std::path::PathBuf, YoutubeError> {
    use std::io::{BufRead, BufReader, Read};
    use std::process::Stdio;
    let mut child = Command::new(crate::doctor::program("yt-dlp"))
        .args(crate::doctor::js_runtime_args())
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (Some(stdout), Some(mut stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(YoutubeError::Failed("yt-dlp sin salida".into()));
    };
    // Read apart, or a chatty yt-dlp would block on a full pipe.
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(child);
    }
    let mut file = None;
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        match line.strip_prefix(PROGRESS_PREFIX) {
            Some(rest) => {
                if let Some((permille, speed, eta)) = crate::domain::parse_progress(rest) {
                    progress(permille, speed, eta);
                }
            }
            None if !line.trim().is_empty() => file = Some(std::path::PathBuf::from(line.trim())),
            None => {}
        }
    }
    let status = slot.lock().ok().and_then(|mut s| s.take()).map(|mut child| child.wait()).transpose()?;
    let stderr = errors.join().unwrap_or_default();
    match file {
        Some(file) if status.is_some_and(|s| s.success()) => Ok(file),
        _ => Err(YoutubeError::Failed(failure_reason(&stderr))),
    }
}

/// The last `ERROR:` yt-dlp printed (warnings come after it sometimes), or its last line.
fn failure_reason(stderr: &str) -> String {
    let lines = || stderr.lines().rev().map(str::trim).filter(|l| !l.is_empty());
    let line = lines().find(|l| l.starts_with("ERROR:")).or_else(|| lines().next()).unwrap_or("sin detalle");
    line.trim_start_matches("ERROR:").trim().to_owned()
}

fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn finds_the_pictures_of_channels_and_playlists() {
        let thumbnails = json!([{ "url": "//yt3.googleusercontent.com/ytc/abc=s88-c-k-c0x00ffffff-no-rj-mo" }]);
        assert_eq!(
            avatar(&thumbnails).as_deref(),
            Some("https://yt3.googleusercontent.com/ytc/abc=s176-c-k-c0x00ffffff-no-rj")
        );
        assert_eq!(avatar(&json!([{ "url": "https://example.com/a.jpg" }])), None, "only YouTube's");
        let image = json!({ "a": { "sources": [{ "url": "https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg?x=1" }] } });
        assert_eq!(video_pictured(&image).as_deref(), Some("abcdefghijk"));
        assert_eq!(video_pictured(&json!({ "url": "https://i.ytimg.com/img/no_thumbnail.jpg" })), None);
    }

    #[test]
    fn playlist_edits_name_the_video_and_the_action() {
        let add = playlist_edit("WL", "abc", true);
        assert_eq!(add["actions"][0]["action"], "ACTION_ADD_VIDEO");
        assert_eq!((add["playlistId"].as_str(), add["actions"][0]["addedVideoId"].as_str()), (Some("WL"), Some("abc")));
        let remove = playlist_edit("PLa", "abc", false);
        assert_eq!(remove["actions"][0]["removedVideoId"], "abc");
    }

    #[test]
    fn mark_watched_uses_one_canonical_url_and_cleans_up_its_cookie_copy() {
        let dir = crate::config::temp_dir("mark-watched");
        let jar = dir.join("source.txt");
        std::fs::write(&jar, ".youtube.com\tTRUE\t/\tTRUE\t0\tSAPISID\tsynthetic\n").unwrap();
        let mut fake = Command::new("sh");
        fake.current_dir(&dir).args([
            "-c",
            r#"
            [ "$#" = 8 ] &&
            [ "$1" = --ignore-config ] && [ "$2" = --mark-watched ] &&
            [ "$3" = --simulate ] && [ "$4" = --no-playlist ] &&
            [ "$5" = --cookies ] && [ "$6" != source.txt ] && [ -s "$6" ] &&
            [ "$7" = -- ] && [ "$8" = 'https://www.youtube.com/watch?v=abcdefghijk' ] || exit 3
            printf '%s' "$6" > copy-path
            "#,
            "fake-yt-dlp",
        ]);
        let permit = session::WriteEpoch::default().permit();
        mark_watched_with(&mut fake, &jar, "abcdefghijk", &permit).unwrap();
        let copy = std::fs::read_to_string(dir.join("copy-path")).unwrap();
        assert_ne!(Path::new(&copy), jar);
        assert!(!Path::new(&copy).exists());

        let mut fail = Command::new("sh");
        fail.args(["-c", "echo private-diagnostic >&2; exit 1"]);
        let error = mark_watched_with(&mut fail, &jar, "abcdefghijk", &permit).unwrap_err();
        assert!(!error.to_string().contains("private-diagnostic"));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "failed runs also clean up");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn history_revocation_prevents_spawn_and_reaps_a_started_child() {
        use std::io::ErrorKind;

        let epoch = session::WriteEpoch::default();
        let permit = epoch.permit();
        let mut command = Command::new("sh");
        command.args(["-c", "while :; do :; done"]);
        let child = permit.while_current(|| command.spawn()).unwrap();
        let pid = child.id();
        epoch.revoke();
        assert_eq!(permit.while_current(|| command.spawn()).unwrap_err().kind(), ErrorKind::Interrupted);
        assert_eq!(
            wait_for_history(child, &permit, Duration::from_secs(5)).unwrap_err().kind(),
            ErrorKind::Interrupted
        );
        let result = Command::new("sh").args(["-c", "kill -0 \"$1\"", "verify", &pid.to_string()]).output().unwrap();
        assert!(!result.status.success(), "the direct child must be reaped");
        let permit = epoch.permit();
        let child = permit.while_current(|| command.spawn()).unwrap();
        assert_eq!(wait_for_history(child, &permit, Duration::ZERO).unwrap_err().kind(), ErrorKind::TimedOut);
    }

    const SEARCH: &str = include_str!("../tests/fixtures/search.json");

    #[test]
    fn recognizes_youtube_video_links() {
        for link in [
            "https://www.youtube.com/watch?list=PL123&v=dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ?si=abc",
            "m.youtube.com/shorts/dQw4w9WgXcQ#fragment",
            "https://youtube.com/live/dQw4w9WgXcQ",
            "https://youtube.com/embed/dQw4w9WgXcQ",
        ] {
            assert_eq!(video_id_from_link(link), Some("dQw4w9WgXcQ"), "{link}");
        }
        for query in [
            "lofi music",
            "https://youtube.com.evil.example/watch?v=dQw4w9WgXcQ",
            "https://youtube.com/watch?v=bad",
            "https://youtube.com/playlist?list=PL123",
        ] {
            assert_eq!(video_id_from_link(query), None, "{query}");
        }
    }

    #[test]
    fn a_flat_listing_keeps_the_views_it_gives() {
        let json = r#"{"entries":[{"id":"a","title":"A","view_count":36414},{"id":"b","title":"B","view_count":null}]}"#;
        let videos = parse_videos(json).unwrap();
        assert_eq!(videos[0].views, Some(36414));
        assert_eq!(videos[1].views, None);
    }

    #[test]
    fn parses_real_search_output() {
        let videos = parse_videos(SEARCH).unwrap();
        assert_eq!(videos.len(), 3);
        assert_eq!(videos[0].id, "f7NwyBnIRTE");
        assert_eq!(videos[0].channel, "AnimalsReview");
        assert_eq!(videos[0].channel_id.as_deref(), Some("UCYDivYxr2sFafehywijfzuA"));
        assert_eq!(videos[0].duration, Some(635));
        assert!(videos[0].title.contains("Big Buck Bunny"));
    }

    #[test]
    fn missing_channel_falls_back_to_uploader() {
        let videos = parse_videos(SEARCH).unwrap();
        assert_eq!(videos[2].channel, "Benny Wollin");
        assert_eq!(videos[2].duration, None);
    }

    #[test]
    fn video_entries_carry_dates_live_status_and_urls() {
        let json = r#"{"entries":[
            {"id":"a","title":"A","timestamp":100,"uploader_url":"https://www.youtube.com/@a"},
            {"id":"b","title":"B","live_status":"is_live"},
            {"id":"c","title":"C","live_status":"is_upcoming"},
            {"id":"d","title":null},
            null,
            {"id":"e","title":"E","duration":59.6,"url":"https://www.youtube.com/shorts/e"}]}"#;
        let videos = parse_videos(json).unwrap();
        assert_eq!(videos.len(), 4);
        assert!(videos[3].short && !videos[0].short);
        assert_eq!(videos[0].published, Some(100));
        assert_eq!(videos[0].channel_url.as_deref(), Some("https://www.youtube.com/@a"));
        assert_eq!(videos[1].live, Live::Now);
        assert_eq!(videos[2].live, Live::Upcoming);
        assert_eq!(videos[3].duration, Some(60));
    }

    #[test]
    fn parses_channel_search_and_skips_non_channels() {
        let json = r#"{"entries":[
            {"id":"UCabc","title":"Canal","url":"https://www.youtube.com/channel/UCabc","channel_follower_count":1234567,"description":"Un canal","uploader_id":"@canal"},
            {"id":"UCdef"},
            {"id":"PLxyz","title":"Una playlist"}]}"#;
        let channels = parse_channels(json).unwrap();
        assert_eq!(channels.len(), 2);
        assert_eq!(channels[0].followers.as_deref(), Some("1,2 M suscriptores"));
        assert_eq!(channels[1].name, "UCdef");
        assert_eq!(channels[1].url, "https://www.youtube.com/channel/UCdef");
    }

    #[test]
    fn empty_playlist_is_ok() {
        assert!(parse_videos(r#"{"id":"x"}"#).unwrap().is_empty());
        assert!(parse_videos("not json").is_err());
    }

    /// Same shape as the real `browse FEchannels` reply (trimmed).
    fn channels_page() -> Value {
        json!({ "contents": { "twoColumnBrowseResultsRenderer": { "tabs": [{ "tabRenderer": { "content": {
            "sectionListRenderer": {
                "header": { "chipBarViewModel": { "chips": [
                    { "chipViewModel": { "tapCommand": { "innertubeCommand": { "continuationCommand": { "token": "AZ" } } } } },
                    { "chipViewModel": { "tapCommand": { "innertubeCommand": { "continuationCommand": { "token": "NEW" } } } } }
                ] } },
                "contents": [{ "itemSectionRenderer": { "contents": [{ "shelfRenderer": { "content": {
                    "expandedShelfContentsRenderer": { "items": [
                        { "channelRenderer": {
                            "channelId": "UCa",
                            "title": { "simpleText": "María" },
                            "videoCountText": { "simpleText": "358 mil suscriptores" },
                            "subscriberCountText": { "simpleText": "@maria" },
                            "descriptionSnippet": { "runs": [{ "text": "  Música y charlas.\n\n Todos los viernes " }] } } },
                        { "channelRenderer": { "channelId": "UCb", "title": { "runs": [{ "text": "Ca" }, { "text": "nal" }] } } }
                    ] } } } }] } }]
            } } } }] } }
        })
    }

    #[test]
    fn collects_channels_and_sort_order_tokens() {
        let page = channels_page();
        let channels = collect_channels(&page);
        assert_eq!(channels.len(), 2);
        assert_eq!(channels[0].name, "María");
        assert_eq!(channels[0].followers.as_deref(), Some("358 mil suscriptores"));
        assert_eq!(channels[0].url, "https://www.youtube.com/channel/UCa");
        assert_eq!(channels[1].name, "Canal");
        assert_eq!(channels[1].followers, None);
        assert_eq!(channels[0].description.as_deref(), Some("Música y charlas.\nTodos los viernes"));
        assert_eq!(channels[1].description, None);
        assert_eq!(channels[0].handle.as_deref(), Some("@maria"));
        assert_eq!(channels[1].handle, None);
        assert_eq!(collect_continuations(&page), ["AZ", "NEW"]);
    }

    #[test]
    fn collects_channels_from_the_sidebar_only() {
        let guide = json!({ "items": [
            { "guideEntryRenderer": { "formattedTitle": { "simpleText": "Inicio" },
                "navigationEndpoint": { "browseEndpoint": { "browseId": "FEwhat_to_watch" } } } },
            { "guideEntryRenderer": { "formattedTitle": { "simpleText": "Canal X" },
                "navigationEndpoint": { "browseEndpoint": { "browseId": "UCx" } } } }
        ] });
        let channels = collect_guide_channels(&guide);
        assert_eq!(channels.len(), 1);
        assert_eq!((channels[0].id.as_str(), channels[0].name.as_str()), ("UCx", "Canal X"));
    }

    fn search_reply() -> Value {
        let video = |id: &str, age: &str, extra: Value| {
            let mut renderer = json!({ "videoRenderer": {
                "videoId": id,
                "title": { "runs": [{ "text": format!("title {id}") }] },
                "ownerText": { "runs": [{ "text": "Codynn",
                    "navigationEndpoint": { "browseEndpoint": { "browseId": "UCcod", "canonicalBaseUrl": "/@codynn" } } }] },
                "lengthText": { "simpleText": "1:52:00" },
                "publishedTimeText": { "simpleText": age } } });
            if let Value::Object(extra) = extra {
                renderer["videoRenderer"].as_object_mut().unwrap().extend(extra);
            }
            renderer
        };
        json!({ "contents": { "sectionListRenderer": { "contents": [
            { "itemSectionRenderer": { "contents": [
                video("a", "1 day ago", json!({})),
                video("b", "Streamed 2 years ago", json!({})),
                video("live", "", json!({ "badges": [{ "metadataBadgeRenderer": { "style": "BADGE_STYLE_TYPE_LIVE_NOW", "label": "LIVE" } }] })),
                video("soon", "", json!({ "upcomingEventData": { "startTime": "1791900000" } })),
                video("a", "1 day ago", json!({})),
                { "shelfRenderer": { "title": { "simpleText": "People also watched" } } }
            ] } },
            { "continuationItemRenderer": { "continuationEndpoint": { "continuationCommand": { "token": "NEXT" } } } }
        ] } } })
    }

    #[test]
    fn parses_search_pages() {
        let now = 1_791_590_400;
        let page = parse_search(&search_reply(), now);
        let ids: Vec<&str> = page.videos.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "live", "soon"], "deduplicated, in order");
        let a = &page.videos[0];
        assert_eq!((a.title.as_str(), a.channel.as_str()), ("title a", "Codynn"));
        assert_eq!(a.channel_id.as_deref(), Some("UCcod"));
        assert_eq!(a.channel_url.as_deref(), Some("https://www.youtube.com/channel/UCcod"));
        assert_eq!(a.duration, Some(6720));
        assert_eq!(a.published, Some(now - 86_400));
        assert_eq!(page.videos[1].published, Some(now - 2 * 365 * 86_400));
        assert_eq!((page.videos[2].live, page.videos[3].live), (Live::Now, Live::Upcoming));
        assert_eq!(page.next.as_deref(), Some("NEXT"));
        assert_eq!(parse_search(&json!({}), now), SearchPage::default());
    }

    #[test]
    fn clock_and_age_texts() {
        assert_eq!(parse_clock("0:25"), Some(25));
        assert_eq!(parse_clock("LIVE"), None);
        assert_eq!(parse_age("3 weeks ago", 1_000_000_000), Some(1_000_000_000 - 21 * 86_400));
        assert_eq!(parse_age("1 hour ago", 100_000), Some(96_400));
        assert_eq!(parse_age("Premieres soon", 0), None);
        assert_eq!(parse_age("3h ago", 100_000), Some(100_000 - 3 * 3_600));
        assert_eq!(parse_age("2mo ago", 100_000_000), Some(100_000_000 - 60 * 86_400));
        assert_eq!(parse_age("8.2K", 100), None, "view counts are not ages");
        assert_eq!(parse_age("hace 3 semanas", 1_000_000_000), Some(1_000_000_000 - 21 * 86_400));
        assert_eq!(parse_age("Transmitido hace 1 año", 1_000_000_000), Some(1_000_000_000 - 365 * 86_400));
        assert_eq!(parse_age("hace 5 h", 100_000), Some(100_000 - 5 * 3_600));
        assert_eq!(parse_age("hace 2 meses", 100_000_000), Some(100_000_000 - 60 * 86_400));
        assert_eq!(parse_age("hace un rato", 0), None);
    }

    #[test]
    fn targets() {
        assert_eq!(Source::Recommended.target(60), ":ytrec");
        assert!(!Source::Recommended.newest_first(), "the home feed keeps YouTube's ranking");
        assert!(Source::Subscriptions.newest_first());
        assert_eq!(Source::Subscriptions.target(60), ":ytsubs");
        assert_eq!(Source::Search("lofi".into()).target(20), "ytsearch20:lofi");
        assert_eq!(
            Source::ChannelSearch("café & tango".into()).target(20),
            "https://www.youtube.com/results?search_query=caf%C3%A9%20%26%20tango&sp=EgIQAg%3D%3D"
        );
        assert_eq!(
            Source::Channel("https://www.youtube.com/@a/".into()).target(1),
            "https://www.youtube.com/@a/videos"
        );
        let inside = Source::SearchInChannel { url: "https://www.youtube.com/@a".into(), query: "rust tui".into() };
        assert_eq!(inside.target(1), "https://www.youtube.com/@a/search?query=rust%20tui");
    }

    #[test]
    fn fetch_args_limit_dates_and_cookies() {
        let args = fetch_args(&Source::Subscriptions, 60, Some(Path::new("/c.txt")));
        let joined = args.join(" ");
        assert!(joined.contains("-I 1:60"), "{joined}");
        assert!(joined.contains("youtubetab:approximate_date"));
        assert!(joined.contains("--cookies /c.txt"));
        assert_eq!(args.last().unwrap(), ":ytsubs");
        let channels = fetch_args(&Source::ChannelSearch("x".into()), 10, None).join(" ");
        assert!(!channels.contains("approximate_date"));
        assert!(!channels.contains("--cookies"));
    }

    #[test]
    fn personal_lists_need_a_session() {
        assert!(matches!(fetch(&Source::Subscriptions, 1, None), Err(YoutubeError::NoSession)));
        assert!(matches!(fetch(&Source::MyChannels, 1, None), Err(YoutubeError::NoSession)));
        assert!(matches!(my_channels(Path::new("/no/such/cookies.txt")), Err(YoutubeError::NoSession)));
    }

    #[test]
    fn subscription_reply() {
        let yes = json!({"actions":[{"other":{}},{"updateSubscribeButtonAction":{"subscribed":true}}]});
        assert_eq!(parse_subscription_reply(&yes), Some(true));
        let no = json!({"actions":[{"updateSubscribeButtonAction":{"subscribed":false}}]});
        assert_eq!(parse_subscription_reply(&no), Some(false));
        assert_eq!(parse_subscription_reply(&json!({"error":{}})), None);
    }

    #[test]
    fn download_args_include_subs_and_output_dir() {
        let args = download_args("URL", "best", None, "es", Path::new("/v"), Path::new("/v/.tubetui-3"), None);
        assert_eq!(args.last().unwrap(), "URL");
        let joined = args.join(" ");
        assert!(joined.contains("-f best"));
        assert!(joined.contains("--sub-langs es,es-[A-Z][A-Z],es-419"));
        assert!(joined.contains("-P home:/v -P temp:/v/.tubetui-3 -o %(title)s.%(ext)s"), "pieces apart");
        assert!(joined.contains("--print after_move:filepath"), "the final file, to play it");
        assert!(joined.contains(&format!("--progress-template download:{PROGRESS_PREFIX}%(progress._percent_str)s|")));
    }

    #[test]
    fn a_clip_asks_yt_dlp_for_only_that_part() {
        let args = download_args("URL", "best", None, "es", Path::new("/v"), Path::new("/t"), None);
        let clip = clip_args(args, 83, 125);
        assert_eq!(clip.last().unwrap(), "URL", "the address stays last");
        let joined = clip.join(" ");
        assert!(joined.contains("--download-sections *83-125"), "{joined}");
        assert!(joined.contains("%(title)s [%(section_start)s-%(section_end)s].%(ext)s"));
        assert_eq!(link_at("abc", 83), "https://www.youtube.com/watch?v=abc&t=83s");
    }

    #[test]
    fn a_refused_subtitle_does_not_cost_the_download() {
        let args = download_args("URL", "best", None, "es", Path::new("/v"), Path::new("/t"), None);
        let written = fewer_subtitles(&args).unwrap();
        assert!(written.contains(&"--write-subs".into()) && !written.contains(&"--write-auto-subs".into()));
        let none = fewer_subtitles(&written).unwrap();
        assert!(!none.iter().any(|a| a.contains("sub") || a.starts_with("es,")), "{none:?}");
        assert_eq!(none.last().unwrap(), "URL");
        assert_eq!(fewer_subtitles(&none), None);
    }

    #[test]
    fn a_failing_invidious_instance_is_an_error_not_a_youtube_search() {
        // Nothing listens on port 1: the error comes back and YouTube is never asked.
        let found = search_through("http://127.0.0.1:1", "rust", None);
        assert!(matches!(found, Err(YoutubeError::Http(_))));
    }

    #[test]
    fn reads_invidious_search_results() {
        let reply = json!([
            { "type": "video", "videoId": "abc", "title": "T", "author": "A", "authorId": "UCx",
              "lengthSeconds": 61, "published": 100, "liveNow": false },
            { "type": "channel", "author": "not a video" },
            { "type": "video", "videoId": "live", "title": "L", "lengthSeconds": 0, "liveNow": true }
        ]);
        let videos = parse_invidious(&reply).unwrap();
        assert_eq!(videos.len(), 2);
        assert_eq!((videos[0].id.as_str(), videos[0].duration, videos[0].published), ("abc", Some(61), Some(100)));
        assert_eq!(videos[0].channel_id.as_deref(), Some("UCx"));
        assert_eq!((videos[1].live, videos[1].duration), (Live::Now, None));
        assert_eq!(parse_invidious(&json!({ "error": "API disabled" })), None);
    }

    #[test]
    fn members_only_videos_are_left_out_of_the_lists() {
        let lockup = |id: &str, badges: Value| {
            json!({ "contentId": id, "contentType": "LOCKUP_CONTENT_TYPE_VIDEO",
                "metadata": { "lockupMetadataViewModel": { "title": { "content": "t" },
                    "metadata": { "contentMetadataViewModel": { "metadataRows": [{ "badges": badges }] } } } } })
        };
        let members = json!([{ "badgeViewModel": { "badgeStyle": "BADGE_MEMBERS_ONLY", "badgeText": "Members only" } }]);
        assert!(lockup_video(&lockup("a", members), 0).is_none());
        assert!(lockup_video(&lockup("b", json!([])), 0).is_some());
        let renderer = |badge: &str| json!({ "videoId": "c", "title": { "simpleText": "t" }, "badges": [{ "metadataBadgeRenderer": { "style": badge } }] });
        assert!(video_renderer(&renderer("BADGE_STYLE_TYPE_MEMBERS_ONLY"), 0).is_none());
        assert!(video_renderer(&renderer("BADGE_STYLE_TYPE_SIMPLE"), 0).is_some());
    }

    #[test]
    fn yt_dlp_entries_of_members_only_videos_are_left_out() {
        let json = r#"{"entries":[
            {"id":"a","title":"open"},
            {"id":"b","title":"for members","availability":"subscriber_only"},
            {"id":"c","title":"public","availability":"public"}]}"#;
        let ids: Vec<String> = parse_videos(json).unwrap().into_iter().map(|v| v.id).collect();
        assert_eq!(ids, ["a", "c"]);
    }

    #[test]
    #[ignore = "needs network"]
    fn spanish_titles_come_with_their_dates_and_views() {
        speak(crate::i18n::Lang::Es);
        let page = search("mr beast", None).unwrap();
        speak(crate::i18n::Lang::En);
        let dated = page.videos.iter().filter(|v| v.published.is_some()).count();
        let viewed = page.videos.iter().filter(|v| v.views.is_some()).count();
        eprintln!("{:?}", page.videos.iter().take(4).map(|v| (&v.title, v.published, v.views)).collect::<Vec<_>>());
        assert!(page.videos.len() > 10 && dated * 2 > page.videos.len() && viewed * 2 > page.videos.len(), "{dated}/{viewed}/{}", page.videos.len());
    }

    #[test]
    #[ignore = "needs network"]
    fn a_channel_page_through_yt_dlp_lists_no_members_only_videos() {
        let source = Source::ChannelTab { tab: ChannelTab::Videos, url: "https://www.youtube.com/channel/UCXrqdGL4wIIfBVrrjQuu6jw".into() };
        let Items::Videos(videos) = fetch(&source, 40, None).unwrap() else { panic!("videos") };
        assert!(!videos.is_empty());
        assert!(videos.iter().all(|v| !v.title.ends_with("- Members") && !v.title.contains("Boss Members")), "{:?}", videos.iter().map(|v| &v.title).collect::<Vec<_>>());
    }

    #[test]
    #[ignore = "needs network"]
    fn a_channel_with_members_only_videos_lists_none_of_them() {
        let videos = channel_sorted("https://www.youtube.com/channel/UCXrqdGL4wIIfBVrrjQuu6jw", ChannelTab::Videos, ChannelOrder::Latest, 60).unwrap();
        assert!(!videos.is_empty());
        assert!(videos.iter().all(|v| !v.title.ends_with("- Members")), "{:?}", videos.iter().map(|v| &v.title).collect::<Vec<_>>());
    }

    /// Same shape as a real `next` reply (trimmed).
    fn watch_reply() -> Value {
        let lockup = |id: &str, kind: &str, rows: Value, badge: &str| {
            json!({ "lockupViewModel": {
                "contentId": id, "contentType": kind,
                "contentImage": { "thumbnailViewModel": { "overlays": [{ "thumbnailBottomOverlayViewModel": {
                    "badges": [{ "thumbnailBadgeViewModel": { "text": badge } }] } }] } },
                "metadata": { "lockupMetadataViewModel": {
                    "title": { "content": format!("title {id}") },
                    "image": { "decoratedAvatarViewModel": { "rendererContext": { "commandContext": { "onTap": {
                        "innertubeCommand": { "browseEndpoint": { "browseId": "UCx", "canonicalBaseUrl": "/@x" } } } } } } },
                    "metadata": { "contentMetadataViewModel": { "metadataRows": rows } } } } } })
        };
        let parts = |texts: &[&str]| json!({ "metadataParts": texts.iter().map(|t| json!({ "text": { "content": t } })).collect::<Vec<_>>() });
        json!({ "contents": { "twoColumnWatchNextResults": {
            "results": { "results": { "contents": [
                { "videoPrimaryInfoRenderer": {
                    "viewCount": { "videoViewCountRenderer": {
                        "viewCount": { "simpleText": "5,771 views" }, "originalViewCount": "0" } },
                    "relativeDateText": { "simpleText": "3 hours ago" },
                    "videoActions": { "menuRenderer": { "topLevelButtons": [{ "segmentedLikeDislikeButtonViewModel": {
                        "likeButtonViewModel": {
                            "likeStatusEntity": { "likeStatus": "LIKE" },
                            "toggleButtonViewModel": { "defaultButtonViewModel": { "buttonViewModel": {
                            "accessibilityText": "like this video along with 1,733 other people" } } } } } }] } } } },
                { "videoSecondaryInfoRenderer": { "owner": { "videoOwnerRenderer": {
                    "subscriberCountText": { "simpleText": "559K subscribers" } } },
                    "attributedDescription": { "content": "About this video\nSecond line" } } },
                { "itemSectionRenderer": { "sectionIdentifier": "comment-item-section", "contents": [
                    { "continuationItemRenderer": { "continuationEndpoint": {
                        "continuationCommand": { "token": "COMMENTS" } } } }] } }
            ] } },
            "secondaryResults": { "secondaryResults": { "results": [
                lockup("a", "LOCKUP_CONTENT_TYPE_VIDEO", json!([parts(&["Chan A"]), parts(&["8.2K", "2d ago"])]), "19:42"),
                lockup("mix", "LOCKUP_CONTENT_TYPE_PLAYLIST", json!([]), "50 videos"),
                lockup("b", "LOCKUP_CONTENT_TYPE_VIDEO", json!([parts(&["Chan B"]), parts(&["1K watching"])]), "LIVE"),
                lockup("a", "LOCKUP_CONTENT_TYPE_VIDEO", json!([]), "1:00"),
                { "continuationItemRenderer": {} }
            ] } } } } })
    }

    #[test]
    fn reads_the_history_by_day() {
        let now = 1_791_936_000 + 3_600; // Wednesday 2026-10-14 01:00 UTC
        let day =
            |title: &str| history_day(title, now).map(|t| crate::domain::date_labels(t, now, crate::i18n::Lang::Es).0);
        assert_eq!(history_day("Today", now), Some(now));
        assert_eq!(day("Yesterday").as_deref(), Some("13/10/26"));
        assert_eq!(day("Monday").as_deref(), Some("12/10/26"));
        assert_eq!(day("Wednesday").as_deref(), Some("07/10/26"), "a week ago, not today");
        assert_eq!(day("Oct 8").as_deref(), Some("08/10/26"));
        assert_eq!(day("Dec 24").as_deref(), Some("24/12/25"), "not yet this year");
        assert_eq!(day("Feb 29, 2024").as_deref(), Some("29/02/24"));
        assert_eq!(history_day("Someday", now), None);

        let section = |title: &str, ids: &[&str]| {
            json!({ "itemSectionRenderer": {
            "header": { "itemSectionHeaderRenderer": { "title": { "simpleText": title } } },
            "contents": ids.iter().map(|id| json!({ "videoRenderer": { "videoId": id, "title": { "simpleText": id } } }))
                .collect::<Vec<_>>() } })
        };
        let reply = json!({ "onResponseReceivedActions": [{ "appendContinuationItemsAction": { "continuationItems": [
            section("Yesterday", &["a", "b"]),
            section("Oct 8", &["c"]),
            { "continuationItemRenderer": { "continuationEndpoint": { "continuationCommand": { "token": "NEXT" } } } }
        ] } }] });
        let page = parse_history(&reply, now).unwrap();
        let got: Vec<(&str, i64)> = page.videos.iter().map(|(v, at)| (v.id.as_str(), *at)).collect();
        let oct8 = 1_791_417_600 + 43_200;
        assert_eq!(got, [("a", now - 86_400), ("b", now - 86_400 - 1), ("c", oct8 - 2)]);
        assert_eq!(page.next.as_deref(), Some("NEXT"));
        let signed_out = json!({ "contents": [{ "messageRenderer": { "button": { "signInEndpoint": {} } } }] });
        assert!(matches!(parse_history(&signed_out, now), Err(YoutubeError::NoSession)));
    }

    #[test]
    fn collects_history_ids_in_both_formats() {
        let page = json!({ "contents": [
            { "videoRenderer": { "videoId": "old" } },
            { "lockupViewModel": { "contentId": "new", "contentType": "LOCKUP_CONTENT_TYPE_VIDEO" } },
            { "lockupViewModel": { "contentId": "PLx", "contentType": "LOCKUP_CONTENT_TYPE_PLAYLIST" } }
        ] });
        assert_eq!(collect_video_ids(&page), HashSet::from(["old".to_string(), "new".to_string()]));
    }

    #[test]
    fn parses_watch_details_and_related_videos() {
        let now = 1_000_000;
        let watch = parse_watch(&watch_reply(), now);
        assert_eq!(watch.views, Some(5771));
        assert_eq!(watch.likes, Some(1733));
        assert_eq!(watch.published, Some(now - 3 * 3600));
        assert_eq!(watch.subscribers.as_deref(), Some("559K"));
        assert_eq!(watch.rating, Some(Rating::Like));
        assert_eq!(watch.comments_token.as_deref(), Some("COMMENTS"));
        let ids: Vec<&str> = watch.related.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, ["a", "b"], "no playlists, no repeats");
        let a = &watch.related[0];
        assert_eq!((a.title.as_str(), a.channel.as_str()), ("title a", "Chan A"));
        assert_eq!(a.channel_id.as_deref(), Some("UCx"));
        assert_eq!(a.channel_url.as_deref(), Some("https://www.youtube.com/@x"));
        assert_eq!((a.duration, a.published, a.live), (Some(19 * 60 + 42), Some(now - 2 * 86_400), Live::No));
        assert_eq!((watch.related[1].duration, watch.related[1].live), (None, Live::Now));
        assert_eq!(first_number("no digits"), None);
    }

    #[test]
    fn discover_takes_turns_between_topics() {
        let renderer = |id: &str, views: &str| {
            json!({ "videoRenderer": {
                "videoId": id, "title": { "runs": [{ "text": format!("title {id}") }] },
                "ownerText": { "runs": [{ "text": "Chan", "navigationEndpoint": {
                    "browseEndpoint": { "browseId": "UCx" } } }] },
                "viewCountText": { "simpleText": views } } })
        };
        let rust = json!({ "contents": [renderer("a", "1,200 views"), renderer("b", "52,577 views")] });
        let nba = json!({ "contents": [renderer("c", "9,000 views"), renderer("d", "90,000 views"), renderer("b", "1 view")] });
        let per_topic = vec![parse_discover(&rust, 0), parse_discover(&nba, 0)];
        assert_eq!(per_topic[0][1].1, 52_577);
        let ids: Vec<String> = take_turns(per_topic).into_iter().map(|v| v.id).collect();
        assert_eq!(ids, ["b", "d", "a", "c"], "rust, nba, rust, nba; b only once");
        assert!(!Source::Discover(vec!["rust".into()]).newest_first());
    }

    #[test]
    fn captions_become_lines_with_their_second() {
        let vtt = "WEBVTT\nKind: captions\n\n00:00:01.000 --> 00:00:03.000 align:start\nhello <00:00:01.500><c>world</c>\n\n\
                   00:00:03.000 --> 00:00:03.010\nhello world\n\n\
                   00:00:03.010 --> 00:00:05.000\nhello world\nthis &amp; that\n\n\
                   01:02:03.000 --> 01:02:04.000\nthe end\n";
        assert_eq!(
            parse_vtt(vtt),
            [(1, "hello world".into()), (3, "this & that".into()), (3723, "the end".into())]
        );
    }

    #[test]
    fn views_are_read_in_both_languages() {
        for (text, views) in [
            ("1,234 views", Some(1234)),
            ("1 view", Some(1)),
            ("No views", Some(0)),
            ("81.605.110 visualizaciones", Some(81_605_110)),
            ("81\u{a0}M de visualizaciones", Some(81_000_000)),
            ("1.2M views", Some(1_200_000)),
            ("52K views", Some(52_000)),
            ("1,2 M de vistas", Some(1_200_000)),
            ("15 mil visualizaciones", Some(15_000)),
            ("2.5B views", Some(2_500_000_000)),
            ("1,234 watching", None),
            ("3 weeks ago", None),
        ] {
            assert_eq!(parse_views(text), views, "{text}");
        }
    }

    #[test]
    fn date_text_names_the_day() {
        let day = |y, m, d| crate::domain::days_from_civil(y, m, d) * DAY + DAY / 2;
        assert_eq!(parse_date_text("Oct 8, 2024"), Some(day(2024, 10, 8)));
        assert_eq!(parse_date_text("Premiered Dec 1, 2023"), Some(day(2023, 12, 1)));
        assert_eq!(parse_date_text("Streamed live on Jan 31, 2022"), Some(day(2022, 1, 31)));
        assert_eq!(parse_date_text("8 oct 2024"), Some(day(2024, 10, 8)));
        assert_eq!(parse_date_text("8 de octubre de 2024"), Some(day(2024, 10, 8)));
        assert_eq!(parse_date_text("3 weeks ago"), None);
    }

    #[test]
    fn a_watch_page_gives_the_exact_day_and_the_channel() {
        let reply = json!({ "contents": [
            { "videoPrimaryInfoRenderer": {
                "dateText": { "simpleText": "Oct 8, 2024" },
                "relativeDateText": { "simpleText": "3 months ago" } } },
            { "videoOwnerRenderer": {
                "title": { "runs": [{ "text": "Ana" }] },
                "navigationEndpoint": { "browseEndpoint": { "browseId": "UCana", "canonicalBaseUrl": "/@ana" } } } },
        ] });
        let now = 1_800_000_000;
        let watch = parse_watch(&reply, now);
        assert!(watch.date_exact);
        assert_eq!(watch.published, parse_date_text("Oct 8, 2024"));
        assert_eq!(watch.channel, Some(("UCana".into(), "Ana".into(), "https://www.youtube.com/@ana".into())));
        let guess = parse_watch(&json!({ "contents": [{ "videoPrimaryInfoRenderer": {
            "relativeDateText": { "simpleText": "3 months ago" } } }] }), now);
        assert!(!guess.date_exact && guess.published.is_some());
    }

    #[test]
    fn a_stale_login_shows_as_an_empty_or_refused_feed() {
        assert!(looks_logged_out(&Ok(Items::Videos(Vec::new()))));
        assert!(!looks_logged_out(&Ok(Items::Profiles(vec!["brave".into()]))));
        let refused = YoutubeError::Http("ERROR: [youtube:subscriptions] Login details are needed".into());
        assert!(looks_logged_out(&Err(refused)));
        assert!(looks_logged_out(&Err(YoutubeError::Http("http status: 401".into()))), "the API refuses it");
        assert!(!looks_logged_out(&Err(YoutubeError::Http("http status: 500".into()))));
        assert!(Source::Recommended.needs_login() && !Source::Search("x".into()).needs_login());
        assert!(Source::MyPlaylists.needs_login());
    }

    #[test]
    fn ratings_map_to_youtube() {
        assert_eq!(Rating::from_status("DISLIKE"), Rating::Dislike);
        assert_eq!(Rating::from_status("INDIFFERENT"), Rating::None);
        assert_eq!(Rating::Like.endpoint(), "like/like");
        assert_eq!(Rating::None.endpoint(), "like/removelike");
    }

    #[test]
    fn parses_comments_in_both_formats() {
        let reply = json!({ "frameworkUpdates": { "entityBatchUpdate": { "mutations": [
            { "payload": { "commentEntityPayload": {
                "properties": { "content": { "content": "Great\nsong" }, "publishedTime": "hace 6 años" },
                "author": { "displayName": "@ana" },
                "toolbar": { "likeCountNotliked": "568 K" } } } },
            { "payload": { "commentEntityPayload": {
                "properties": { "content": { "content": "meh" } }, "author": { "displayName": "@bo" },
                "toolbar": { "likeCountNotliked": " 0 " } } } },
            { "payload": { "commentEntityPayload": { "properties": { "content": { "content": "" } } } } },
            { "commentRenderer": { "authorText": { "simpleText": "@old" },
                "contentText": { "runs": [{ "text": "first " }, { "text": "comment" }] },
                "publishedTimeText": { "runs": [{ "text": "1 year ago" }] }, "voteCount": { "simpleText": "12" } } }
        ] } } });
        assert_eq!(
            parse_comments(&reply),
            [
                Comment {
                    author: "@ana".into(),
                    text: "Great\nsong".into(),
                    likes: Some("568 K".into()),
                    published: Some("hace 6 años".into())
                },
                Comment { author: "@bo".into(), text: "meh".into(), likes: None, published: None },
                Comment {
                    author: "@old".into(),
                    text: "first comment".into(),
                    likes: Some("12".into()),
                    published: Some("1 year ago".into())
                },
            ]
        );
    }

    #[test]
    fn download_failures_name_the_error_not_a_warning() {
        assert_eq!(failure_reason("ERROR: HTTP Error 403\nWARNING: no impersonate target\n"), "HTTP Error 403");
        assert_eq!(failure_reason("something odd\n\n"), "something odd");
        assert_eq!(failure_reason(""), "sin detalle");
    }

    #[test]
    fn collects_playlists_in_both_formats() {
        let page = json!({ "contents": [
            { "lockupViewModel": {
                "contentId": "PLnew", "contentType": "LOCKUP_CONTENT_TYPE_PLAYLIST",
                "contentImage": { "collectionThumbnailViewModel": { "primaryThumbnail": { "thumbnailViewModel": {
                    "overlays": [{ "thumbnailOverlayBadgeViewModel": { "thumbnailBadges": [
                        { "thumbnailBadgeViewModel": { "text": "12 videos" } }] } }] } } } },
                "metadata": { "lockupMetadataViewModel": { "title": { "content": "Jazz" } } } } },
            { "lockupViewModel": { "contentId": "vid", "contentType": "LOCKUP_CONTENT_TYPE_VIDEO" } },
            { "gridPlaylistRenderer": { "playlistId": "PLold", "title": { "runs": [{ "text": "Rust" }] },
                "videoCountShortText": { "simpleText": "3" } } },
            { "gridPlaylistRenderer": { "playlistId": "PLold", "title": { "simpleText": "Rust" } } }
        ]});
        assert_eq!(
            collect_playlists(&page),
            [
                Playlist { id: "PLnew".into(), title: "Jazz".into(), count: Some("12 videos".into()), thumbnail: None },
                Playlist { id: "PLold".into(), title: "Rust".into(), count: Some("3".into()), thumbnail: None },
            ]
        );
        assert_eq!(Source::Playlist("PLx".into()).target(10), "https://www.youtube.com/playlist?list=PLx");
    }

    #[test]
    fn channel_orders_are_found_as_menu_entries_or_chips() {
        let token = |t: &str| json!({ "continuationCommand": { "token": t } });
        let menu = json!({ "listItemViewModel": { "title": { "content": "Popular" },
            "rendererContext": { "onTap": { "innertubeCommand": token("POP") } } } });
        let chips = json!([
            { "chipViewModel": { "text": "Latest", "tapCommand": { "innertubeCommand": token("LAT") } } },
            { "chipViewModel": { "text": "Oldest", "tapCommand": { "innertubeCommand": token("OLD") } } }
        ]);
        assert_eq!(sort_token(&menu, ChannelOrder::Popular).as_deref(), Some("POP"));
        assert_eq!(sort_token(&menu, ChannelOrder::Oldest), None);
        assert_eq!(sort_token(&chips, ChannelOrder::Oldest).as_deref(), Some("OLD"));
        let page = json!([{ "continuationItemRenderer": { "continuationEndpoint": token("NEXT") } }]);
        assert_eq!(next_page_token(&page).as_deref(), Some("NEXT"));
        assert_eq!(next_page_token(&menu), None);
        assert_eq!(ChannelOrder::Oldest.next(), ChannelOrder::Latest);
    }

    /// Needs the network: a channel's most popular videos come back in YouTube's order.
    #[test]
    #[ignore]
    fn a_channel_in_popular_and_oldest_order() {
        let url = "https://www.youtube.com/@LinusTechTips";
        for tab in [ChannelTab::Videos, ChannelTab::Shorts, ChannelTab::Live] {
            let popular = channel_sorted(url, tab, ChannelOrder::Popular, 40).unwrap();
            let oldest = channel_sorted(url, tab, ChannelOrder::Oldest, 40).unwrap();
            assert!(popular.len() > 30 && oldest.len() > 30, "{tab:?}: {} {}", popular.len(), oldest.len());
            assert_ne!(popular[0].id, oldest[0].id);
            assert!(!popular[0].channel.is_empty());
        }
    }

    /// Needs the network: a channel's playlists, each once. (Today only the first page,
    /// 30: the continuation of that page is not found yet.)
    #[test]
    #[ignore]
    fn a_channels_playlists_come_each_once() {
        let found = channel_playlists("https://www.youtube.com/@LinusTechTips", 60).unwrap();
        assert!(!found.is_empty());
        let ids: HashSet<_> = found.iter().map(|p| &p.id).collect();
        assert_eq!(ids.len(), found.len());
    }

    #[test]
    fn compact_numbers() {
        assert_eq!(compact(950), "950");
        assert_eq!(compact(12_345), "12 k");
        assert_eq!(compact(1_234_567), "1,2 M");
    }
}
