use ratatui::crossterm::event::{KeyCode, KeyModifiers};
use super::*;
use crate::config::{IconSet, UiConfig};
use crate::domain::{channel, video};

fn state() -> State {
    State::new(Config::default(), Vec::new())
}

fn section_index(section: Section) -> usize {
    Section::ALL.iter().position(|s| *s == section).unwrap()
}

/// Opens `section` from the menu and returns its effects.
fn open(s: &mut State, section: Section) -> Vec<Effect> {
    s.update(Action::GoTab(0));
    s.prompt = None;
    s.focus = Focus::Menu;
    s.menu = section_index(section);
    s.update(Action::Enter)
}

fn load_id(effects: &[Effect]) -> u64 {
    match effects {
        [Effect::Load { id, .. }, ..] | [Effect::ScanBrowsers { id }] | [Effect::ScanMedia { id, .. }] => *id,
        other => panic!("expected a load, got {other:?}"),
    }
}

fn with_videos(ids: &[&str]) -> State {
    let mut s = state();
    let id = load_id(&open(&mut s, Section::Suscripciones));
    s.update(Action::Loaded(id, Ok(Items::Videos(ids.iter().map(|i| video(i)).collect()))));
    s
}

/// Plays the video at `index` of the current list and returns the new tab id.
fn play(s: &mut State, index: usize) -> TabId {
    s.update(Action::GoTab(0));
    s.stack.last_mut().unwrap().selected = index;
    match s.update(Action::Enter).as_slice() {
        [Effect::Open(id, _), Effect::Watch { tab, .. }, Effect::SaveWatched(_), Effect::SaveHistory(_), ..]
            if tab == id =>
        {
            *id
        }
        other => panic!("expected Open and Watch, got {other:?}"),
    }
}

fn type_text(s: &mut State, text: &str) {
    for c in text.chars() {
        s.update(Action::Input(c));
    }
}

/// Opens Configuración and activates `setting`.
fn change(s: &mut State, setting: Setting) -> Vec<Effect> {
    open(s, Section::Configuracion);
    let group = SettingsGroup::ALL.iter().position(|g| g.settings().contains(&setting)).unwrap();
    s.stack[0].selected = group;
    s.update(Action::Enter);
    let row = SettingsGroup::ALL[group].settings().iter().position(|x| *x == setting).unwrap();
    s.stack[1].selected = row;
    s.update(Action::Enter)
}

fn saved(table: &'static str, key: &'static str, value: SettingValue) -> Effect {
    Effect::SaveSetting { table, key, value }
}

fn text(value: &str) -> SettingValue {
    SettingValue::Text(value.into())
}

/// Inside the channel "name UCx", with one video loaded.
fn inside_channel() -> State {
    let mut s = state();
    let id = load_id(&open(&mut s, Section::Canales));
    s.update(Action::Loaded(id, Ok(Items::Channels(vec![channel("UCx")]))));
    let id = load_id(&s.update(Action::Enter));
    s.update(Action::Loaded(id, Ok(Items::Videos(vec![video("v")]))));
    s
}

#[test]
fn finished_video_history_setting_is_opt_in() {
    let mut s = state();
    let setting = Setting::ALL
        .into_iter()
        .find(|setting| setting.label(Lang::En) == "Mark finished videos watched on YouTube")
        .expect("finished-video history toggle");
    assert_eq!(
        change(&mut s, setting),
        [Effect::SaveSetting { table: "player", key: "sync_youtube_history", value: SettingValue::Bool(true) }]
    );
}

#[test]
fn with_history_off_nothing_new_is_saved() {
    let mut s = with_videos(&["a"]);
    s.config.ui.keep_history = false;
    let effects = s.update(Action::Enter);
    assert!(
        !effects.iter().any(|e| matches!(e, Effect::SaveWatched(_) | Effect::SaveHistory(_))),
        "{effects:?}"
    );
    assert!(s.history.is_empty());
    assert!(!change(&mut s, Setting::KeepHistory).is_empty());
    assert!(s.config.ui.keep_history);
}

#[test]
fn remote_history_requires_opt_in_and_keeps_the_outgoing_autoplay_video() {
    let mut s = with_videos(&["a"]);
    s.video_window = true;
    let id = play(&mut s, 0);
    let completed = Action::PlaybackCompleted { video: "a".into(), generation: 1 };
    assert!(s.update(completed.clone()).is_empty());

    s.config.player.sync_youtube_history = true;
    s.update(Action::Watched(id, Ok(Watch { related: vec![video("b")], ..Watch::default() })));
    let effects = s.update(Action::PlayerClosed(id, None, true));
    assert!(matches!(effects.first(), Some(Effect::Open(tab, p)) if *tab == id && p.video == Some(video("b"))));
    assert_eq!(s.update(completed), [Effect::SyncYoutubeHistory { video: "a".into(), generation: 1 }]);

    // A normal stop still saves just the local resume point.
    let effects = s.update(Action::Stopped { video: "b".into(), position: Some(125), duration: Some(600) });
    assert!(matches!(effects.as_slice(), [Effect::SaveHistory(_)]));
    assert_eq!(s.resume_at("b"), Some(125));
}

#[test]
fn remote_history_attempt_reports_only_definite_failure() {
    let mut s = state();
    let done = |failed| Action::HistorySyncDone { failed };
    let previous = s.status.clone();
    assert!(s.update(done(false)).is_empty());
    assert_eq!(s.status, previous);
    assert!(s.update(done(true)).is_empty());
    assert_eq!(
        s.status,
        s.tr("No se pudo marcar el video como visto en YouTube", "Could not mark the video watched on YouTube",)
    );
    assert!(s.history_entries().is_empty());
}

#[test]
fn playing_remembers_the_video_and_resumes_where_it_stopped() {
    let mut s = with_videos(&["a", "b"]);
    s.clock = 100;
    let tab = play(&mut s, 0);
    assert_eq!(s.history.len(), 1);
    assert_eq!((s.history[0].video.id.as_str(), s.history[0].at, s.history[0].position), ("a", 100, None));
    let effects = s.update(Action::Stopped { video: "a".into(), position: Some(125), duration: Some(600) });
    assert!(matches!(effects.as_slice(), [Effect::SaveHistory(h)] if h[0].position == Some(125)));
    assert_eq!(s.resume_at("a"), Some(125));
    s.update(Action::CloseTab);
    assert!(s.tabs.iter().all(|t| t.id != tab));
    s.stack.last_mut().unwrap().selected = 0;
    s.update(Action::GoTab(0));
    match s.update(Action::Enter).as_slice() {
        [Effect::Open(_, playback), ..] => assert_eq!(playback.start, Some(125)),
        other => panic!("{other:?}"),
    }
    assert!(s.status.contains("2:05"), "{}", s.status);
    // Watched to the end: next time it starts over.
    s.update(Action::Stopped { video: "a".into(), position: Some(590), duration: Some(600) });
    assert_eq!(s.resume_at("a"), None);
    assert!(s.update(Action::Stopped { video: "zz".into(), position: Some(90), duration: None }).is_empty());
}

#[test]
fn history_section_lists_newest_first_and_x_forgets() {
    let mut s = with_videos(&["a", "b"]);
    play(&mut s, 0);
    play(&mut s, 1);
    open(&mut s, Section::Historial);
    let listing = s.listing().unwrap();
    assert_eq!(listing.kind, ListKind::History);
    assert_eq!(listing.items, Items::Videos(vec![video("b"), video("a")]));
    let effects = s.update(Action::Trash);
    assert!(matches!(effects.as_slice(), [Effect::SaveHistory(h)] if h.len() == 1 && h[0].video.id == "a"));
    assert_eq!(s.listing().unwrap().items, Items::Videos(vec![video("a")]));
    assert!(s.confirm.is_none(), "no question for the history");
}

#[test]
fn the_history_brings_what_i_watched_on_youtube_too() {
    let mut s = with_videos(&["a"]);
    s.clock = 1000;
    play(&mut s, 0);
    s.config.session.browser = "brave".into();
    let id = match open(&mut s, Section::Historial).as_slice() {
        [Effect::YoutubeHistory { id, next: None }] => *id,
        other => panic!("{other:?}"),
    };
    assert_eq!(s.listing().unwrap().items, Items::Videos(vec![video("a")]), "mine while it comes");
    let page = |videos: &[(&str, i64)], next: Option<&str>| HistoryPage {
        videos: videos.iter().map(|(id, at)| (video(id), *at)).collect(),
        next: next.map(str::to_owned),
    };
    s.update(Action::YoutubeHistory(id, Ok(page(&[("y1", 1500), ("a", 900), ("y2", 500)], Some("T")))));
    let ids = |s: &State| match &s.listing().unwrap().items {
        Items::Videos(v) => v.iter().map(|v| v.id.clone()).collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    assert_eq!(ids(&s), ["y1", "a", "y2"], "by date, mine not repeated");
    assert_eq!(s.listing().unwrap().selected, 1, "still on a");
    assert_eq!((s.watched_at("a"), s.watched_at("y1")), (Some(1000), Some(1500)));
    assert!(s.watched.contains("y2"), "hidden from the feeds too");
    let more = match s.update(Action::Down).as_slice() {
        [Effect::YoutubeHistory { id, next: Some(token) }] if token == "T" => *id,
        other => panic!("{other:?}"),
    };
    s.update(Action::YoutubeHistory(more, Ok(page(&[("y3", 100)], None))));
    assert_eq!(ids(&s), ["y1", "a", "y2", "y3"]);
    assert_eq!(s.listing().unwrap().selected, 2, "the selection stays on y2");
    s.listing_mut().selected = 1;
    s.update(Action::Trash);
    assert_eq!(ids(&s), ["y1", "y2", "y3"]);
    s.listing_mut().selected = 0;
    s.update(Action::Trash);
    assert!(s.status.contains("YouTube"), "{}", s.status);
    assert_eq!(ids(&s), ["y2", "y3"]);
}

#[test]
fn the_menu_goes_round_at_its_ends() {
    let mut s = state();
    s.focus = Focus::Menu;
    s.menu = 0;
    s.update(Action::Up);
    assert_eq!(s.menu, Section::Configuracion.index(), "from the top to the bottom");
    s.update(Action::Down);
    assert_eq!(s.menu, 0, "from the bottom to the top");
}

#[test]
fn every_section_but_quit_is_in_one_menu_entry() {
    for section in Section::ALL {
        let entries = Hub::ALL.iter().filter(|h| h.sections().contains(&section)).count();
        assert_eq!(entries, usize::from(section != Section::Salir), "{section:?}");
    }
}

#[test]
fn arrows_walk_the_sub_tabs_and_the_menu_remembers_them() {
    let mut s = state();
    s.update(Action::OpenSection(Section::VerDespues.index()));
    assert_eq!(s.sub_tab(), Some(Section::VerDespues));
    s.update(Action::SubTab(1));
    assert_eq!(s.sub_tab(), Some(Section::Cola));
    s.update(Action::SubTab(1));
    assert_eq!(s.sub_tab(), Some(Section::Historial));
    for _ in 0..3 {
        s.update(Action::SubTab(-1));
    }
    assert_eq!(s.sub_tab(), Some(Section::MisListas), "round to the last one");
    assert_eq!(s.entry(Hub::Library), Section::MisListas);
    assert_eq!(s.entry(Hub::Local), Section::MisVideos);
}

#[test]
fn slash_starts_on_the_kind_of_search_i_chose() {
    let mut s = state();
    for (start, prompt) in [
        (SearchStart::All, Prompt::Everything),
        (SearchStart::Channels, Prompt::Channels),
        (SearchStart::Playlists, Prompt::Playlists),
    ] {
        s.config.search.start = Some(start);
        s.prompt = None;
        s.update(Action::FocusSearch);
        assert_eq!(s.prompt, Some(prompt));
    }
    s.config.search.start = Some(SearchStart::Videos);
    s.prompt = None;
    s.update(Action::FocusSearch);
    assert!(matches!(s.prompt, Some(Prompt::Videos { .. })));
    s.config.search.start = Some(SearchStart::Playlists);
    assert_eq!(
        change(&mut s, Setting::SearchStart),
        [saved("search", "start", SettingValue::Text("all".into()))]
    );
    assert_eq!(
        change(&mut s, Setting::PreferCodec)[0],
        saved("player", "prefer_codec", SettingValue::Text("vp".into()))
    );
}

#[test]
fn invidious_only_decides_slash_when_i_chose_nothing() {
    let mut s = state();
    s.config.search.invidious = "https://inv.example.org".into();
    s.update(Action::FocusSearch);
    assert!(matches!(s.prompt, Some(Prompt::Videos { .. })), "unset: videos");
    s.config.search.start = Some(SearchStart::All);
    s.prompt = None;
    s.update(Action::FocusSearch);
    assert_eq!(s.prompt, Some(Prompt::Everything), "my choice wins over Invidious");
}

#[test]
fn results_per_list_cycles_through_the_sizes() {
    let mut s = state();
    assert_eq!(s.setting_value(Setting::Results), "60");
    assert_eq!(change(&mut s, Setting::Results), [saved("search", "results", SettingValue::Number(100))]);
    change(&mut s, Setting::Results);
    assert_eq!(change(&mut s, Setting::Results), [saved("search", "results", SettingValue::Number(30))]);
}

#[test]
fn arrows_switch_only_an_empty_search() {
    let mut s = state();
    s.update(Action::OpenSection(Section::BuscarVideos.index()));
    s.update(Action::SubTab(1));
    assert_eq!(s.prompt, Some(Prompt::Channels));
    s.update(Action::Input('x'));
    s.update(Action::SubTab(-1));
    assert_eq!((s.prompt.clone(), s.query.as_str()), (Some(Prompt::Channels), "x"));
}

#[test]
fn shorts_are_left_out_unless_wanted() {
    let short = Video { short: true, ..video("s") };
    let mut s = state();
    let id = load_id(&open(&mut s, Section::Suscripciones));
    s.update(Action::Loaded(id, Ok(Items::Videos(vec![video("a"), short.clone()]))));
    assert_eq!(s.listing().unwrap().items, Items::Videos(vec![video("a")]));
    assert_eq!(change(&mut s, Setting::HideShorts), vec![saved("ui", "hide_shorts", SettingValue::Bool(false))]);
    let id = load_id(&open(&mut s, Section::Suscripciones));
    s.update(Action::Loaded(id, Ok(Items::Videos(vec![video("a"), short.clone()]))));
    assert_eq!(s.listing().unwrap().items, Items::Videos(vec![video("a"), short]));
}

#[test]
fn a_plays_sound_only_and_switches_back_in_the_tab() {
    let mut s = with_videos(&["a"]);
    match s.update(Action::Listen).as_slice() {
        [Effect::Open(_, p), ..] => assert!(p.audio_only && p.video.is_some()),
        other => panic!("{other:?}"),
    }
    let tab = s.active_tab().unwrap().clone();
    assert!(s.details_shown(&tab), "no picture: the pane shows the details");
    match s.update(Action::Listen).as_slice() {
        [Effect::Reopen(id, p)] => assert!(*id == tab.id && !p.audio_only),
        other => panic!("{other:?}"),
    }
    assert!(!s.active_tab().unwrap().playback.audio_only);
    assert!(!s.details_shown(s.active_tab().unwrap()), "embedded video: the pane is the video");
}

#[test]
fn sponsor_segments_are_skipped_once() {
    let mut s = with_videos(&["a"]);
    let effects = s.update(Action::Enter);
    let tab = s.active_tab().unwrap().id;
    assert!(effects.contains(&Effect::Segments { tab, video: "a".into() }));
    let sponsor = Segment { start: 10_000, end: 20_400, category: "sponsor".into() };
    s.update(Action::SegmentsLoaded(tab, vec![sponsor]));
    assert_eq!(s.update(Action::SkipSegment(tab, 0)), [Effect::Command(tab, PlayerCommand::SeekTo(21))]);
    assert!(s.status.contains("patrocinio"), "{}", s.status);
    assert!(s.update(Action::SkipSegment(tab, 0)).is_empty(), "once");
    s.config.player.sponsorblock = false;
    s.update(Action::GoTab(0));
    s.stack[0].items = Items::Videos(vec![video("b")]);
    assert!(!s.update(Action::Enter).iter().any(|e| matches!(e, Effect::Segments { .. })));
}

#[test]
fn comments_are_asked_for_once_details_arrive_and_scroll() {
    let mut s = with_videos(&["a"]);
    let tab = play(&mut s, 0);
    let watch = Watch { comments_token: Some("T".into()), ..Watch::default() };
    assert_eq!(s.update(Action::Watched(tab, Ok(watch))), [Effect::Comments { tab, token: "T".into() }]);
    let comment = |n: &str| Comment { author: n.into(), text: "hi".into(), likes: None, published: None };
    s.update(Action::CommentsLoaded(tab, Ok(vec![comment("a"), comment("b")])));
    s.update(Action::ScrollComments(3));
    assert_eq!(s.active_tab().unwrap().comments_from, 1, "stops at the last one");
    s.update(Action::ScrollComments(-3));
    assert_eq!(s.active_tab().unwrap().comments_from, 0);
    s.update(Action::CommentsLoaded(tab, Err("offline".into())));
    assert_eq!(s.active_tab().unwrap().comments, Some(Vec::new()), "failed: none, not loading forever");
}

#[test]
fn my_playlists_open_their_videos() {
    let mut s = state();
    assert!(open(&mut s, Section::MisListas).is_empty(), "needs a login");
    s.config.session.browser = "brave".into();
    let id = match open(&mut s, Section::MisListas).as_slice() {
        [Effect::Load { id, source: Source::MyPlaylists, .. }] => *id,
        other => panic!("{other:?}"),
    };
    let liked = crate::domain::Playlist { id: "LL".into(), title: "LL".into(), count: None, thumbnail: None };
    s.update(Action::Loaded(id, Ok(Items::Playlists(vec![liked]))));
    match s.update(Action::Enter).as_slice() {
        [Effect::Load { source: Source::Playlist(list), .. }] => assert_eq!(list, "LL"),
        other => panic!("{other:?}"),
    }
    assert_eq!(s.loading.as_deref(), Some("👍 Videos que me gustan"));
}

#[test]
fn my_playlists_can_be_deleted_after_asking() {
    let mut s = state();
    s.config.session.browser = "brave".into();
    let id = load_id(&open(&mut s, Section::MisListas));
    let playlist = |id: &str| crate::domain::Playlist { id: id.into(), title: format!("t {id}"), count: None, thumbnail: None };
    s.update(Action::Loaded(id, Ok(Items::Playlists(vec![playlist("LL"), playlist("PLa"), playlist("PLb")]))));
    s.update(Action::Trash);
    assert!(s.confirm.is_none(), "Liked videos is YouTube's");
    s.update(Action::Down);
    s.update(Action::Trash);
    assert!(s.update(Action::Confirm(false)).is_empty());
    s.update(Action::Trash);
    assert_eq!(
        s.update(Action::Confirm(true)),
        [Effect::DeletePlaylist { id: "PLa".into(), title: "t PLa".into() }]
    );
    s.update(Action::PlaylistDeleted { id: "PLa".into(), title: "t PLa".into(), result: Err("401".into()) });
    assert!(matches!(&s.listing().unwrap().items, Items::Playlists(p) if p.len() == 3));
    s.update(Action::PlaylistDeleted { id: "PLa".into(), title: "t PLa".into(), result: Ok(()) });
    assert!(matches!(&s.listing().unwrap().items, Items::Playlists(p) if p.len() == 2));
    assert!(s.status.contains("borrada"));
}

#[test]
fn the_download_menu_picks_the_quality() {
    let mut s = with_videos(&["a"]);
    s.update(Action::DownloadAs);
    assert!(matches!(s.confirm, Some(Confirm::DownloadAs(_))));
    let effects = s.update(Action::Choose(5));
    assert_eq!(effects, [Effect::Download { id: 0, video: video("a"), clip: None, quality: Some(DownloadQuality::Up(720)) }]);
    assert!(s.confirm.is_none());
    s.update(Action::DownloadAs);
    assert!(s.update(Action::Choose(9)).is_empty(), "no such choice");
    assert!(s.confirm.is_none());
    s.update(Action::DownloadAs);
    assert!(s.update(Action::Confirm(false)).is_empty());
    assert!(s.confirm.is_none(), "another key cancels");
    let mut s = with_videos(&["a"]);
    s.update(Action::DownloadAs);
    match s.update(Action::Choose(8)).as_slice() {
        [Effect::Download { quality: Some(DownloadQuality::Audio), .. }] => {}
        other => panic!("{other:?}"),
    }
}

#[test]
fn downloads_show_progress_finish_and_can_be_cancelled() {
    let mut s = with_videos(&["a", "b"]);
    assert_eq!(s.update(Action::Download), [Effect::Download { id: 0, video: video("a"), clip: None, quality: None }]);
    assert!(s.update(Action::Download).is_empty(), "already downloading");
    s.stack.last_mut().unwrap().selected = 1;
    assert_eq!(s.update(Action::Download), [Effect::Download { id: 1, video: video("b"), clip: None, quality: None }]);
    assert_eq!(s.downloading(), 2);
    open(&mut s, Section::Descargas);
    assert_eq!(s.listing().unwrap().kind, ListKind::Downloads);
    s.update(Action::DownloadProgress { id: 0, permille: 453, speed: "1MiB/s".into(), eta: "00:09".into() });
    let shown = |s: &State| match &s.listing().unwrap().items {
        Items::Downloads(d) => d.clone(),
        other => panic!("{other:?}"),
    };
    assert!(matches!(shown(&s)[1].state, DownloadState::Running { permille: 453, .. }), "newest first");
    // Cancel the selected one (b, the newest).
    assert_eq!(s.update(Action::Trash), [Effect::CancelDownload(1)]);
    assert!(s.update(Action::Downloaded { id: 1, result: Err("killed".into()) }).is_empty(), "stays cancelled");
    assert_eq!(shown(&s)[0].state, DownloadState::Cancelled);
    let file = PathBuf::from("/v/title a.mp4");
    let effects = s.update(Action::Downloaded { id: 0, result: Ok(file.clone()) });
    assert!(matches!(effects.as_slice(), [Effect::SaveDownloads(_)]));
    assert!(s.status.contains("/v"), "{}", s.status);
    s.listing_mut().selected = 1;
    match s.update(Action::Enter).as_slice() {
        [Effect::Open(_, p)] => assert_eq!(p.queue, ["/v/title a.mp4"]),
        other => panic!("{other:?}"),
    }
    s.update(Action::GoTab(0));
    assert!(matches!(s.update(Action::Trash).as_slice(), [Effect::SaveDownloads(d)] if d.len() == 1));
    assert_eq!(s.downloading(), 0);
}

#[test]
fn quitting_with_downloads_running_asks_first() {
    let mut s = with_videos(&["a"]);
    s.update(Action::Download);
    s.update(Action::Quit);
    assert_eq!((s.quit, s.confirm.clone()), (false, Some(Confirm::Quit(1))));
    s.update(Action::Confirm(false));
    assert!(!s.quit);
    open(&mut s, Section::Salir);
    assert_eq!(s.confirm, Some(Confirm::Quit(1)), "the menu entry asks too");
    s.update(Action::Confirm(true));
    assert!(s.quit);
}

#[test]
fn new_videos_of_my_channels_are_announced_after_the_first_check() {
    let mut s = state();
    assert!(s.update(Action::SubsPolled(Ok(vec![video("a"), video("b")]))).is_empty(), "first: learns");
    assert!(s.fresh.is_empty());
    s.watched.insert("w".into());
    let short = Video { short: true, ..video("s") };
    let effects = s.update(Action::SubsPolled(Ok(vec![video("c"), video("a"), video("w"), short])));
    assert_eq!(effects, [Effect::Notify("🔔 chan c: title c".into())]);
    assert_eq!(s.fresh, [video("c")], "not the known, watched or Shorts");
    assert!(s.update(Action::SubsPolled(Ok(vec![video("c")]))).is_empty(), "told once");
    assert!(s.update(Action::SubsPolled(Err("offline".into()))).is_empty());
    open(&mut s, Section::Suscripciones);
    assert!(s.fresh.is_empty());
    assert!(s.fresh_shown.contains("c"), "marked in the list");
    assert_eq!(change(&mut s, Setting::NotifyNew), vec![saved("ui", "notify_new", SettingValue::Bool(false))]);
}

#[test]
fn starts_on_the_menu() {
    let s = state();
    assert_eq!((s.active, s.focus, s.menu), (0, Focus::Menu, 0));
    let config = Config { ui: UiConfig { sidebar: false, ..Default::default() }, ..Default::default() };
    assert_eq!(State::new(config, vec![]).focus, Focus::List);
}

#[test]
fn prefix_lasts_one_action() {
    let mut s = state();
    s.update(Action::Prefix);
    assert!(s.prefix);
    let action = s.press(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE)).unwrap();
    s.update(action);
    assert!(!s.prefix);
    assert!(!s.sidebar);
}

#[test]
fn hiding_the_sidebar_moves_focus_to_the_list() {
    let mut s = state();
    s.update(Action::ToggleSidebar);
    assert_eq!(s.focus, Focus::List);
    s.update(Action::ToggleSidebar);
    assert_eq!(s.focus, Focus::Menu);
}

#[test]
fn ui_language_toggles_and_is_saved() {
    let mut s = state();
    assert_eq!(s.lang(), Lang::Es, "Spanish until the runtime picks the system's");
    assert_eq!(s.update(Action::ToggleUiLang), vec![saved("ui", "lang", text("en"))]);
    assert_eq!((s.lang(), s.status.as_str()), (Lang::En, "Language: English"));
    assert_eq!(Section::Inicio.label(s.lang()), "My recommendations");
    assert_eq!(s.update(Action::ToggleUiLang), vec![saved("ui", "lang", text("es"))]);
    assert_eq!(change(&mut s, Setting::AppLang), vec![saved("ui", "lang", text("en"))]);
    assert_eq!(change(&mut s, Setting::FxPages), vec![saved("effects", "pages", SettingValue::Bool(false))]);
    assert!(!s.config.effects.pages && s.config.effects.startup && s.config.effects.dialogs);
    assert_eq!(s.setting_value(Setting::FxPages), "off");
    assert_eq!(s.setting_value(Setting::FxDialogs), "on");
}

#[test]
fn lists_are_titled_in_the_interface_language() {
    let mut s = state();
    s.update(Action::ToggleUiLang);
    open(&mut s, Section::Suscripciones);
    assert_eq!(s.loading.as_deref(), Some("Subscriptions"));
    assert_eq!(s.status, "Loading Subscriptions…");
}

#[test]
fn about_is_a_page_on_inicio() {
    let mut s = state();
    assert!(open(&mut s, Section::AcercaDe).is_empty());
    assert_eq!(s.listing().map(|l| &l.items), Some(&Items::About));
    assert!(s.update(Action::Enter).is_empty());
}

#[test]
fn help_toggles() {
    let mut s = state();
    s.update(Action::ToggleHelp);
    assert!(s.help && s.key_context().help);
    s.update(Action::ToggleHelp);
    assert!(!s.help);
}

#[test]
fn feed_sections_load_their_source() {
    let cases = [
        (Section::DescubrirCanales, Source::Recommended, FILTERED_LIMIT),
        (Section::Suscripciones, Source::Subscriptions, 60),
        (Section::Canales, Source::MyChannels, 60),
    ];
    for (section, expected, expected_limit) in cases {
        let mut s = state();
        match open(&mut s, section).as_slice() {
            [Effect::Load { source, limit, .. }] => {
                assert_eq!((source, *limit), (&expected, expected_limit), "{section:?}");
            }
            other => panic!("{section:?}: {other:?}"),
        }
        assert!(s.loading.is_some(), "{section:?}");
    }
}

#[test]
fn loaded_list_replaces_stack_and_focuses_it() {
    let s = with_videos(&["a", "b"]);
    assert_eq!(s.stack.len(), 1);
    assert_eq!(s.focus, Focus::List);
    assert_eq!(s.loading, None);
    assert_eq!(s.listing().unwrap().items, Items::Videos(vec![video("a"), video("b")]));
}

#[test]
fn stale_results_are_ignored() {
    let mut s = state();
    let first = load_id(&open(&mut s, Section::DescubrirCanales));
    let second = load_id(&open(&mut s, Section::Suscripciones));
    s.update(Action::Loaded(first, Ok(Items::Videos(vec![video("old")]))));
    assert!(s.stack.is_empty());
    s.update(Action::Loaded(second, Ok(Items::Videos(vec![video("new")]))));
    assert_eq!(s.listing().unwrap().title, "Suscripciones");
}

#[test]
fn load_error_is_reported_and_keeps_the_list() {
    let mut s = with_videos(&["a"]);
    let id = load_id(&open(&mut s, Section::Suscripciones));
    s.update(Action::Loaded(id, Err("sin sesión".into())));
    assert_eq!(s.status, "sin sesión");
    assert_eq!(s.listing().unwrap().title, "Suscripciones");
}

#[test]
fn discover_hides_my_channels_and_channelless_entries() {
    let mut s = state();
    s.update(Action::SubsLoaded(HashSet::from(["UCa".to_string()])));
    let id = load_id(&open(&mut s, Section::DescubrirCanales));
    let mix = Video { channel_id: None, ..video("RDmix") };
    s.update(Action::Loaded(id, Ok(Items::Videos(vec![video("a"), video("b"), mix]))));
    assert_eq!(s.listing().unwrap().items, Items::Videos(vec![video("b")]));
}

#[test]
fn my_recommendations_keep_only_my_channels() {
    let mut s = state();
    assert!(open(&mut s, Section::Inicio).is_empty());
    assert!(s.status.contains("Sin sesión"), "{}", s.status);
    s.config.session.browser = "brave".into();
    s.update(Action::SubsLoaded(HashSet::from(["UCa".to_string()])));
    let id = match open(&mut s, Section::Inicio).as_slice() {
        [Effect::Load { id, source: Source::Recommended, .. }, ..] => *id,
        other => panic!("{other:?}"),
    };
    s.update(Action::Loaded(id, Ok(Items::Videos(vec![video("a"), video("b")]))));
    assert_eq!(s.listing().unwrap().items, Items::Videos(vec![video("a")]));
    assert_eq!(s.listing().unwrap().title, "Mis recomendados");
}

#[test]
fn t_switches_my_recommendations_to_all_of_youtube_and_back() {
    let mut s = state();
    s.config.session.browser = "brave".into();
    s.update(Action::SubsLoaded(HashSet::from(["UCa".to_string()])));
    let feed = vec![video("a"), Video { channel_id: Some("UCz".into()), ..video("z") }];
    let load = |s: &mut State, effects: Vec<Effect>| {
        let id = match effects.as_slice() {
            [Effect::Load { id, source: Source::Recommended, .. }, ..] => *id,
            other => panic!("{other:?}"),
        };
        s.update(Action::Loaded(id, Ok(Items::Videos(feed.clone()))));
        s.listing().unwrap().items.len()
    };
    let effects = open(&mut s, Section::Inicio);
    assert_eq!(load(&mut s, effects), 1, "only mine");
    assert!(s.status.contains("t: todo"), "{}", s.status);
    let effects = s.update(Action::ToggleHomeAll);
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::SaveSetting { key: "home_all", value: SettingValue::Bool(true), .. }))
    );
    assert_eq!(load(&mut s, effects), 2, "all of YouTube's");
    assert!(s.status.contains("t: solo mis canales"), "{}", s.status);
    let effects = s.update(Action::ToggleHomeAll);
    assert_eq!(load(&mut s, effects), 1);
    let id = match open(&mut s, Section::Suscripciones).as_slice() {
        [Effect::Load { id, .. }, ..] => *id,
        other => panic!("{other:?}"),
    };
    s.update(Action::Loaded(id, Ok(Items::Videos(feed.clone()))));
    assert!(s.update(Action::ToggleHomeAll).is_empty(), "only in Mis recomendados");
}

#[test]
fn my_recommendations_read_my_channels_again_when_none_match() {
    let mut s = state();
    s.config.session.browser = "brave".into();
    s.update(Action::SubsLoaded(HashSet::from(["UCold".to_string()])));
    let id = match open(&mut s, Section::Inicio).as_slice() {
        [Effect::Load { id, .. }, ..] => *id,
        other => panic!("{other:?}"),
    };
    let feed = Items::Videos(vec![video("a"), video("b")]);
    assert_eq!(s.update(Action::Loaded(id, Ok(feed))), [Effect::LoadSubs], "an old copy of my channels");
    assert!(s.status.contains("Releyendo"), "{}", s.status);
    let subs = HashSet::from(["UCb".to_string()]);
    s.update(Action::SessionReady { generation: 0, cookies: None, subs: Ok(subs) });
    assert_eq!(s.listing().unwrap().items, Items::Videos(vec![video("b")]));
    // Only once: still none of mine shows an empty list.
    s.clock += HOME_KEPT_SECONDS;
    let id = match open(&mut s, Section::Inicio).as_slice() {
        [Effect::Load { id, .. }, ..] => *id,
        other => panic!("{other:?}"),
    };
    assert!(s.update(Action::Loaded(id, Ok(Items::Videos(vec![video("a")])))).is_empty());
    assert!(s.listing().unwrap().items.is_empty());
}

#[test]
fn discover_asks_for_topics_then_searches_them() {
    let mut s = state();
    assert!(open(&mut s, Section::Descubrir).is_empty());
    assert_eq!(s.prompt, Some(Prompt::Topics));
    type_text(&mut s, "rust, nba");
    let topics = vec!["rust".to_string(), "nba".into()];
    match s.update(Action::Enter).as_slice() {
        [Effect::SaveSetting { table: "search", key: "topics", value }, Effect::Load { source, .. }] => {
            assert_eq!(value, &SettingValue::List(topics.clone()));
            assert_eq!(source, &Source::Discover(topics.clone()));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(s.setting_value(Setting::DiscoverTopics), "rust, nba");
    match open(&mut s, Section::Descubrir).as_slice() {
        [Effect::Load { source, .. }, ..] => assert_eq!(source, &Source::Discover(topics)),
        other => panic!("{other:?}"),
    }
    assert_eq!(s.pending.as_ref().map(|p| p.filter), Some(Filter::NotMine), "out of my channels");
}

#[test]
fn pasted_video_links_load_a_single_result_in_both_search_modes() {
    let mut s = state();
    for section in [Section::BuscarTodo, Section::BuscarVideos] {
        open(&mut s, section);
        s.update(Action::CycleScope);
        s.update(Action::Paste(" https://youtu.be/dQw4w9WgXcQ?t=10\n".into()));
        assert!(matches!(
            s.update(Action::Enter).as_slice(),
            [Effect::Load { source: Source::Video(id), .. }] if id == "dQw4w9WgXcQ"
        ));
        assert!(s.prompt.is_none());
        assert!(s.pending.as_ref().unwrap().keep_shorts);
    }
}

#[test]
fn search_all_youtube_by_default() {
    let mut s = state();
    assert!(open(&mut s, Section::BuscarVideos).is_empty());
    assert_eq!(s.prompt, Some(Prompt::Videos { scope: Scope::All, channel: None }));
    type_text(&mut s, "rust x");
    s.update(Action::Backspace);
    s.update(Action::Backspace);
    match s.update(Action::Enter).as_slice() {
        [Effect::Search { query, next: None, .. }] => assert_eq!(query, "rust"),
        other => panic!("{other:?}"),
    }
    assert_eq!(s.prompt, None);
}

#[test]
fn videos_from_the_selection_feed_the_thumbnails() {
    let mut s = with_videos(&["a", "b", "c", "d"]);
    s.update(Action::Down);
    let ids = |s: &State, n| s.videos_from_selection(n).iter().map(|v| v.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&s, 2), ["b", "c", "d"]);
    assert_eq!(ids(&s, 10), ["b", "c", "d"]);
    play(&mut s, 0);
    assert!(s.videos_from_selection(3).is_empty(), "not while watching");
}

#[test]
fn search_results_come_in_pages_loaded_while_scrolling() {
    let mut s = state();
    open(&mut s, Section::BuscarVideos);
    type_text(&mut s, "rust");
    let id = match s.update(Action::Enter).as_slice() {
        [Effect::Search { id, .. }] => *id,
        other => panic!("{other:?}"),
    };
    let page = |ids: &[&str], next: Option<&str>| SearchPage {
        videos: ids.iter().map(|i| video(i)).collect(),
        next: next.map(str::to_owned),
    };
    let first: Vec<String> = (0..8).map(|i| format!("v{i}")).collect();
    let first: Vec<&str> = first.iter().map(String::as_str).collect();
    s.update(Action::Page(id, Ok(page(&first, Some("T1")))));
    assert_eq!(s.listing().unwrap().items.len(), 8);
    assert!(s.update(Action::Down).is_empty(), "far from the end");
    assert!(s.update(Action::Down).is_empty(), "far from the end");
    let more = match s.update(Action::Down).as_slice() {
        [Effect::Search { id, next: Some(token), .. }] => {
            assert_eq!(token, "T1");
            *id
        }
        other => panic!("{other:?}"),
    };
    assert!(s.update(Action::Down).is_empty(), "one request at a time");
    s.update(Action::Page(more, Ok(page(&["v7", "v8", "v9"], None))));
    let listing = s.listing().unwrap();
    assert_eq!(listing.items.len(), 10, "appended without duplicates");
    assert_eq!((listing.selected, listing.next.as_deref(), listing.more), (4, None, None));
    for _ in 0..10 {
        assert!(s.update(Action::Down).is_empty(), "no more pages");
    }
}

#[test]
fn search_in_my_channels_filters_results() {
    let mut s = state();
    s.update(Action::SubsLoaded(HashSet::from(["UCa".to_string()])));
    s.update(Action::FocusSearch);
    s.update(Action::CycleScope);
    type_text(&mut s, "rust");
    let id = match s.update(Action::Enter).as_slice() {
        [Effect::Load { id, source: Source::Search(_), limit: FILTERED_LIMIT }] => *id,
        other => panic!("{other:?}"),
    };
    s.update(Action::Loaded(id, Ok(Items::Videos(vec![video("a"), video("b")]))));
    assert_eq!(s.listing().unwrap().items, Items::Videos(vec![video("a")]));
    assert_eq!(s.listing().unwrap().title, "rust · mis canales");
}

#[test]
fn search_inside_a_channel_starts_scoped_and_cycles() {
    let mut s = inside_channel();
    s.update(Action::FocusSearch);
    let here = ChannelRef { name: "name UCx".into(), url: "https://www.youtube.com/channel/UCx".into() };
    assert_eq!(s.prompt, Some(Prompt::Videos { scope: Scope::Channel(here.clone()), channel: Some(here.clone()) }));
    type_text(&mut s, "tui");
    match s.update(Action::Enter).as_slice() {
        [Effect::Load { source: Source::SearchInChannel { url, query }, .. }] => {
            assert_eq!((url.as_str(), query.as_str()), (here.url.as_str(), "tui"));
        }
        other => panic!("{other:?}"),
    }
    // Tab cycles: canal → todo → mis canales → canal.
    s.update(Action::FocusSearch);
    let scopes: Vec<String> = (0..3)
        .map(|_| {
            s.update(Action::CycleScope);
            match &s.prompt {
                Some(Prompt::Videos { scope, .. }) => scope.label(Lang::Es),
                other => panic!("{other:?}"),
            }
        })
        .collect();
    assert_eq!(scopes, ["todo YouTube", "mis canales", "canal name UCx"]);
}

#[test]
fn without_a_channel_scope_cycles_between_two() {
    let mut s = state();
    s.update(Action::FocusSearch);
    s.update(Action::CycleScope);
    s.update(Action::CycleScope);
    assert_eq!(s.prompt, Some(Prompt::Videos { scope: Scope::All, channel: None }));
}

#[test]
fn channel_search_prompt() {
    let mut s = state();
    open(&mut s, Section::BuscarCanales);
    type_text(&mut s, "tango");
    assert!(matches!(s.update(Action::Enter).as_slice(), [Effect::Load { source: Source::ChannelSearch(_), .. }]));
}

#[test]
fn blank_search_does_nothing_and_esc_cancels() {
    let mut s = state();
    s.update(Action::FocusSearch);
    s.update(Action::Input(' '));
    assert!(s.update(Action::Enter).is_empty());
    s.update(Action::Back);
    assert_eq!(s.prompt, None);
    assert_eq!(s.focus, Focus::Menu);
}

#[test]
fn search_from_a_tab_goes_home() {
    let mut s = with_videos(&["a"]);
    play(&mut s, 0);
    s.update(Action::FocusSearch);
    assert_eq!(s.active, 0);
    assert!(s.prompt.is_some());
}

#[test]
fn list_selection_is_clamped() {
    let mut s = with_videos(&["a", "b"]);
    s.update(Action::Up);
    assert_eq!(s.listing().unwrap().selected, 0);
    s.update(Action::Down);
    s.update(Action::Down);
    assert_eq!(s.listing().unwrap().selected, 1);
}

#[test]
fn channel_list_pushes_and_esc_pops() {
    let mut s = inside_channel();
    assert_eq!(s.stack.len(), 2);
    assert_eq!(s.listing().unwrap().title, "name UCx");
    assert!(matches!(s.listing().unwrap().kind, ListKind::Channel(_)));
    s.update(Action::Back);
    assert_eq!((s.stack.len(), s.focus), (1, Focus::List));
    s.update(Action::Back);
    assert_eq!(s.focus, Focus::Menu);
}

#[test]
fn open_channel_from_a_video() {
    let mut s = with_videos(&["a"]);
    match s.update(Action::OpenChannel).as_slice() {
        [Effect::Load { source: Source::Channel(url), .. }] => assert!(url.ends_with("UCa")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn c_goes_to_the_channel_while_playing_even_for_a_pasted_link() {
    let mut s = with_videos(&["a"]);
    s.stack[0].items = Items::Videos(vec![Video { channel_id: None, channel_url: None, ..video("a") }]);
    let id = play(&mut s, 0);
    s.update(Action::OpenChannel);
    assert!(s.status.contains("no tiene canal"), "{}", s.status);
    let watch = crate::youtube::Watch {
        channel: Some(("UCz".into(), "Zoe".into(), "https://www.youtube.com/@zoe".into())),
        ..Default::default()
    };
    s.update(Action::Watched(id, Ok(watch)));
    match s.update(Action::OpenChannel).as_slice() {
        [Effect::Load { source: Source::Channel(url), .. }] => assert!(url.ends_with("@zoe")),
        other => panic!("{other:?}"),
    }
    assert_eq!(s.active, 0, "the list of the channel is shown");
}

#[test]
fn o_orders_a_list_of_videos_and_goes_back_to_youtubes_order() {
    let mut s = with_videos(&["a", "b", "c"]);
    let with = |id: &str, duration, published, views| Video {
        duration: Some(duration),
        published: Some(published),
        views: Some(views),
        ..video(id)
    };
    s.stack[0].items = Items::Videos(vec![with("a", 60, 20, 5), with("b", 600, 30, 1), with("c", 300, 10, 9)]);
    let ids = |s: &State| match &s.stack[0].items {
        Items::Videos(v) => v.iter().map(|v| v.id.clone()).collect::<Vec<_>>().join(""),
        _ => String::new(),
    };
    s.stack[0].selected = 2; // c
    let mut seen = Vec::new();
    for _ in 0..5 {
        s.update(Action::CycleSort);
        seen.push(ids(&s));
    }
    // newest, oldest, longest, most viewed, title
    assert_eq!(seen, ["bac", "cab", "bca", "cab", "abc"]);
    assert_eq!(s.stack[0].items.len(), 3);
    s.update(Action::CycleSort);
    assert_eq!(ids(&s), "abc", "back to the order YouTube gave");
    assert_eq!(s.stack[0].sort, VideoSort::Original);
    let selected = match &s.stack[0].items {
        Items::Videos(v) => v[s.stack[0].selected].id.clone(),
        _ => String::new(),
    };
    assert_eq!(selected, "c", "the video under the cursor stays under it");
}

#[test]
fn the_queue_plays_before_what_youtube_suggests_even_without_autoplay() {
    let mut s = with_videos(&["a", "b", "c"]);
    s.video_window = true;
    s.stack[0].selected = 1;
    s.update(Action::ToggleQueue);
    s.stack[0].selected = 2;
    s.update(Action::ToggleQueue);
    assert_eq!(s.queue.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), ["b", "c"]);
    let a = play(&mut s, 0);
    s.update(Action::Watched(a, Ok(Watch { related: vec![video("r1")], ..Watch::default() })));
    s.config.player.autoplay = false;
    match s.update(Action::PlayerClosed(a, None, true)).as_slice() {
        [Effect::Open(_, p), ..] => assert_eq!(p.video.as_ref().unwrap().id, "b"),
        other => panic!("expected b, got {other:?}"),
    }
    assert_eq!(s.queue.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), ["c"], "b left the queue");
    s.update(Action::OpenSection(Section::Cola.index()));
    assert_eq!(s.listing().unwrap().kind, ListKind::Queue);
    assert_eq!(s.listing().unwrap().items.len(), 1);
}

#[test]
fn f_reads_what_the_video_says_then_finds_words_in_it() {
    let mut s = with_videos(&["a"]);
    s.video_window = true;
    let id = play(&mut s, 0);
    match s.update(Action::TranscriptSearch).as_slice() {
        [Effect::Transcript { tab, video, langs }] => {
            assert_eq!((*tab, video.as_str()), (id, "a"));
            assert!(langs.contains(&"en".to_owned()));
        }
        other => panic!("{other:?}"),
    }
    assert!(s.update(Action::TranscriptSearch).is_empty(), "asked once while waiting");
    let lines = vec![(5, "Welcome to Rust".to_owned()), (65, "now closures".to_owned()), (125, "more rust".to_owned())];
    s.update(Action::TranscriptLoaded(id, Ok(lines)));
    assert_eq!(s.prompt, Some(Prompt::Transcript));
    s.query = "RUST".into();
    s.update(Action::Enter);
    let menu = s.context.as_ref().expect("a menu of matches");
    assert_eq!(menu.items.iter().map(|i| i.action.clone()).collect::<Vec<_>>(), [Action::SeekTo(5), Action::SeekTo(125)]);
    s.context = None;
    s.update(Action::TranscriptSearch);
    s.query = "nothing".into();
    s.update(Action::Enter);
    assert!(s.context.is_none() && s.status.contains("Nadie") || s.status.contains("ningún"), "{}", s.status);
}

#[test]
fn x_marks_a_clip_and_the_second_mark_downloads_that_part() {
    let mut s = with_videos(&["a"]);
    s.video_window = true;
    let id = play(&mut s, 0);
    assert_eq!(s.update(Action::ClipMark), [Effect::ClipPoint(id)]);
    assert!(s.update(Action::ClipPoint(id, Some(83))).is_empty());
    assert_eq!(s.active_tab().unwrap().clip_start, Some(83));
    assert!(s.update(Action::ClipPoint(id, Some(60))).is_empty(), "the end must come after the start");
    assert_eq!(s.active_tab().unwrap().clip_start, None, "and marking starts over");
    s.update(Action::ClipPoint(id, Some(83)));
    match s.update(Action::ClipPoint(id, Some(125))).as_slice() {
        [Effect::Download { video, clip: Some((83, 125)), .. }] => assert!(video.title.contains("✂"), "{}", video.title),
        other => panic!("{other:?}"),
    }
    assert_eq!(s.downloads.len(), 1);
    assert_eq!(s.update(Action::CopyLink), [Effect::CopyLink(id)]);
}

#[test]
fn the_right_click_menus_offer_the_new_features() {
    let mut s = with_videos(&["a"]);
    s.video_window = true;
    let actions = |s: &State| s.context_items().into_iter().map(|i| i.action).collect::<Vec<_>>();
    let in_list = actions(&s);
    assert!(in_list.contains(&Action::ToggleQueue) && in_list.contains(&Action::CycleSort));
    play(&mut s, 0);
    let in_tab = actions(&s);
    for wanted in [Action::ChaptersMenu, Action::TranscriptSearch, Action::ClipMark, Action::CopyLink, Action::ToggleQueue] {
        assert!(in_tab.contains(&wanted), "{wanted:?}");
    }
}

#[test]
fn s_summarizes_with_the_model_from_the_config_and_shows_the_text() {
    let mut s = with_videos(&["a"]);
    s.video_window = true;
    let id = play(&mut s, 0);
    assert!(s.update(Action::Summarize).is_empty());
    assert!(s.status.contains("[ai]"), "tells how to turn it on: {}", s.status);
    s.config.ai.model = "llama3".into();
    assert!(matches!(s.update(Action::Summarize).as_slice(), [Effect::Transcript { .. }]), "subtitles first");
    let lines = vec![(5, "hello".to_owned()), (65, "world".to_owned())];
    match s.update(Action::TranscriptLoaded(id, Ok(lines))).as_slice() {
        [Effect::Summarize { transcript, ai, .. }] => {
            assert_eq!(transcript, "[0:05] hello\n[1:05] world");
            assert_eq!(ai.model, "llama3");
        }
        other => panic!("{other:?}"),
    }
    assert!(s.prompt.is_none(), "the word search does not open by itself");
    s.update(Action::SummaryReady(id, Ok("The gist.".into())));
    assert!(matches!(&s.confirm, Some(Confirm::Summary { text, .. }) if text == "The gist."));
    s.update(Action::Confirm(false));
    assert!(s.confirm.is_none());
    s.update(Action::SummaryReady(id, Err("model not found".into())));
    assert!(s.status.contains("model not found"));
}

#[test]
fn play_opens_a_tab_and_switches_to_it() {
    let mut s = with_videos(&["a", "b"]);
    let id = play(&mut s, 1);
    assert_eq!(s.active, 1);
    assert_eq!(s.active_tab().unwrap(), &Tab::new(id, Playback::youtube(video("b"))));
}

#[test]
fn playing_an_open_video_reuses_its_tab() {
    let mut s = with_videos(&["a", "b"]);
    play(&mut s, 0);
    play(&mut s, 1);
    s.update(Action::GoTab(0));
    s.stack[0].selected = 0;
    assert!(s.update(Action::Enter).is_empty());
    assert_eq!((s.tabs.len(), s.active), (2, 1));
}

#[test]
fn max_tabs_is_enforced() {
    let config = Config { ui: UiConfig { max_tabs: 1, ..Default::default() }, ..Default::default() };
    let mut s = State::new(config, vec![]);
    let id = load_id(&open(&mut s, Section::Suscripciones));
    s.update(Action::Loaded(id, Ok(Items::Videos(vec![video("a"), video("b")]))));
    play(&mut s, 0);
    s.update(Action::GoTab(0));
    s.stack[0].selected = 1;
    assert!(s.update(Action::Enter).is_empty());
    assert!(s.status.contains("Máximo"));
}

#[test]
fn tabs_navigate_and_close_like_a_browser() {
    let mut s = with_videos(&["a", "b", "c"]);
    play(&mut s, 0);
    let b = play(&mut s, 1);
    play(&mut s, 2);
    s.update(Action::NextTab);
    assert_eq!(s.active, 0);
    s.update(Action::PrevTab);
    assert_eq!(s.active, 3);
    s.update(Action::GoTab(9));
    assert_eq!(s.active, 3);
    s.update(Action::GoTab(2));
    assert_eq!(s.update(Action::CloseTab), vec![Effect::Close(b)]);
    assert_eq!(s.active_tab().unwrap().playback.video, Some(video("c")));
    s.update(Action::CloseTab);
    s.update(Action::CloseTab);
    assert_eq!(s.active, 0);
    assert!(s.update(Action::CloseTab).is_empty());
}

#[test]
fn player_closed_drops_tab_without_closing_again() {
    let mut s = with_videos(&["a", "b"]);
    let a = play(&mut s, 0);
    play(&mut s, 1);
    assert!(s.update(Action::PlayerClosed(a, Some("mpv no está".into()), false)).is_empty());
    assert_eq!(s.active_tab().unwrap().playback.video, Some(video("b")));
    assert_eq!(s.status, "mpv no está");
    s.update(Action::PlayerClosed(TabId(99), None, false));
    assert_eq!(s.tabs.len(), 1);
}

#[test]
fn player_commands_target_the_active_tab() {
    let mut s = with_videos(&["a"]);
    let a = play(&mut s, 0);
    for (action, command) in [
        (Action::TogglePause, PlayerCommand::TogglePause),
        (Action::Seek(-5), PlayerCommand::Seek(-5)),
        (Action::SeekTo(90), PlayerCommand::SeekTo(90)),
        (Action::Volume(5), PlayerCommand::Volume(5)),
        (Action::ToggleMute, PlayerCommand::ToggleMute),
        (Action::CycleSubtitles, PlayerCommand::CycleSubtitles),
    ] {
        assert_eq!(s.update(action), vec![Effect::Command(a, command)]);
    }
    s.update(Action::GoTab(0));
    assert!(s.update(Action::Volume(5)).is_empty());
}

#[test]
fn later_toggles_from_list_and_tab_and_persists() {
    let mut s = with_videos(&["a", "b"]);
    assert_eq!(s.update(Action::ToggleLater), vec![Effect::SaveLater(vec![video("a")])]);
    play(&mut s, 1);
    assert_eq!(s.update(Action::ToggleLater), vec![Effect::SaveLater(vec![video("b"), video("a")])]);
    s.update(Action::ToggleLater);
    assert_eq!(s.later, vec![video("a")]);
    assert!(s.status.contains("Quitado"));
}

#[test]
fn later_section_shows_and_tracks_the_list() {
    let mut s = State::new(Config::default(), vec![video("a"), video("b")]);
    assert!(open(&mut s, Section::VerDespues).is_empty());
    assert_eq!(s.listing().unwrap().kind, ListKind::Later);
    s.update(Action::Down);
    s.update(Action::ToggleLater);
    assert_eq!(s.listing().unwrap().items, Items::Videos(vec![video("a")]));
    assert_eq!(s.listing().unwrap().selected, 0);
}

#[test]
fn later_needs_a_video() {
    let mut s = state();
    assert!(s.update(Action::ToggleLater).is_empty());
}

#[test]
fn subscribe_directly_but_confirm_unsubscribe() {
    let mut s = with_videos(&["a"]);
    s.config.session.browser = "brave".into();
    let subscribe = Effect::Subscribe { channel_id: "UCa".into(), name: "chan a".into(), subscribe: true };
    assert_eq!(s.update(Action::ToggleSubscription), vec![subscribe]);
    s.update(Action::SubscriptionDone { channel_id: "UCa".into(), name: "chan a".into(), result: Ok(true) });
    assert!(s.subs.contains("UCa"));

    assert!(s.update(Action::ToggleSubscription).is_empty());
    assert!(s.key_context().confirm);
    assert!(s.update(Action::Confirm(false)).is_empty());
    assert_eq!(s.confirm, None);

    s.update(Action::ToggleSubscription);
    let unsubscribe = Effect::Subscribe { channel_id: "UCa".into(), name: "chan a".into(), subscribe: false };
    assert_eq!(s.update(Action::Confirm(true)), vec![unsubscribe]);
    let effects =
        s.update(Action::SubscriptionDone { channel_id: "UCa".into(), name: "chan a".into(), result: Ok(false) });
    assert_eq!(effects, vec![Effect::SaveSubs(HashSet::new())]);
}

#[test]
fn subscription_failure_keeps_state() {
    let mut s = with_videos(&["a"]);
    let done = Action::SubscriptionDone { channel_id: "UCa".into(), name: "n".into(), result: Err("403".into()) };
    assert!(s.update(done).is_empty());
    assert!(s.subs.is_empty());
    assert!(s.status.contains("403"));
}

fn check(tool: crate::doctor::Tool, found: bool) -> Check {
    let found = found.then(|| (format!("/usr/bin/{}", tool.program()), Some("1.0".to_string())));
    Check { tool, found, outdated: false, fix: None }
}

#[test]
fn the_system_check_opens_by_itself_only_when_something_needed_is_missing() {
    use crate::doctor::Tool;
    let mut s = state();
    s.update(Action::SystemChecked(
        Manager::Apt,
        vec![check(Tool::Mpv, true), check(Tool::YtDlp, true), check(Tool::Ffmpeg, false)],
    ));
    assert!(s.stack.is_empty(), "all needed is there: no page");
    assert!(s.status.starts_with("1 opcionales"), "{}", s.status);
    s.update(Action::SystemChecked(Manager::Apt, vec![check(Tool::Mpv, false), check(Tool::YtDlp, true)]));
    assert_eq!(s.listing().unwrap().items, Items::System);
    assert!(s.status.contains("mpv"), "{}", s.status);
    assert_eq!(s.update(Action::Enter), [Effect::CheckSystem], "Enter checks again");
    assert_eq!(s.stack.len(), 1, "not opened twice");
    assert_eq!(s.setting_value(Setting::SystemCheck), "falta algo necesario");
}

#[test]
fn groups_of_channels_narrow_a_feed() {
    let mut s = state();
    let id = load_id(&open(&mut s, Section::Suscripciones));
    s.update(Action::Loaded(id, Ok(Items::Videos(vec![video("a"), video("b"), video("c")]))));
    let ids = |s: &State| match &s.listing().unwrap().items {
        Items::Videos(v) => v.iter().map(|v| v.id.clone()).collect::<Vec<_>>(),
        _ => panic!(),
    };
    s.update(Action::CycleGroup);
    assert!(s.status.contains("Sin grupos"), "{}", s.status);
    // a is in "Rust" (made on the spot); b joins it later; c stays out.
    s.stack[0].selected = 0;
    s.update(Action::GroupMenu);
    assert!(s.context.is_some());
    s.context = None;
    s.update(Action::NewGroup);
    assert_eq!(s.prompt, Some(Prompt::NewGroup));
    s.query = "Rust".into();
    assert_eq!(s.update(Action::Enter), [Effect::SaveGroups(s.groups.clone())]);
    assert_eq!(s.groups["Rust"], ["UCa"]);
    s.stack[0].selected = 1;
    s.update(Action::ToggleGroup("Rust".into()));
    assert_eq!(s.groups["Rust"], ["UCa", "UCb"]);
    s.update(Action::CycleGroup);
    assert_eq!(ids(&s), ["a", "b"], "only the group");
    assert_eq!(s.listing().unwrap().group.as_ref().map(|g| g.0.as_str()), Some("Rust"));
    s.stack[0].selected = 1;
    s.update(Action::ToggleGroup("Rust".into()));
    assert_eq!(ids(&s), ["a"], "b left the group: gone from the feed");
    s.update(Action::CycleGroup);
    assert_eq!(ids(&s), ["a", "b", "c"], "after the last group, everything again");
    s.stack[0].selected = 0;
    s.update(Action::ToggleGroup("Rust".into()));
    assert!(s.groups.is_empty(), "an empty group disappears");
}

#[test]
fn feeds_hide_watched_videos_and_v_shows_them() {
    let mut s = state();
    s.watched.insert("b".into());
    let id = load_id(&open(&mut s, Section::Suscripciones));
    s.update(Action::Loaded(id, Ok(Items::Videos(vec![video("a"), video("b"), video("c")]))));
    let ids = |s: &State| match &s.listing().unwrap().items {
        Items::Videos(v) => v.iter().map(|v| v.id.clone()).collect::<Vec<_>>(),
        _ => panic!(),
    };
    assert_eq!(ids(&s), ["a", "c"]);
    assert!(s.status.contains("1 vistos ocultos"), "{}", s.status);
    // My YouTube history arrives later: c goes too, the selection stays on a.
    s.update(Action::HistoryLoaded(HashSet::from(["c".to_string()])));
    assert_eq!(ids(&s), ["a"]);
    s.update(Action::ToggleWatched);
    assert_eq!(ids(&s), ["a", "b", "c"]);
    assert_eq!(s.listing().unwrap().selected, 0, "still on a");
    s.stack[0].selected = 2;
    s.update(Action::ToggleWatched);
    assert_eq!(ids(&s), ["a"]);
    assert_eq!(s.listing().unwrap().selected, 0, "c is hidden: clamped");
}

#[test]
fn playing_marks_the_video_watched() {
    let mut s = with_videos(&["a"]);
    let effects = s.update(Action::Enter);
    assert!(effects.contains(&Effect::SaveWatched("a".into())));
    assert!(s.watched.contains("a"));
    let mut logged = state();
    logged.config.session.browser = "brave".into();
    assert!(open(&mut logged, Section::Inicio).contains(&Effect::LoadHistory), "my history, to hide it");
    assert!(!open(&mut logged, Section::Canales).contains(&Effect::LoadHistory));
}

#[test]
fn marked_files_go_to_the_trash_after_asking() {
    let mut s = state();
    let id = load_id(&open(&mut s, Section::MiMusica));
    s.update(Action::Loaded(id, Ok(Items::Files(files(&["a", "b", "c"]), MediaKind::Music))));
    s.update(Action::ToggleMark); // a, and moves to b
    s.update(Action::Down); // c
    s.update(Action::ToggleMark);
    assert_eq!(s.marked.len(), 2);
    assert!(s.status.starts_with("2 marcados"), "{}", s.status);
    s.update(Action::Trash);
    let marked = vec![PathBuf::from("/m/a.mp3"), PathBuf::from("/m/c.mp3")];
    assert_eq!(s.confirm, Some(Confirm::Trash(marked.clone())));
    assert!(s.key_context().confirm);
    assert_eq!(s.update(Action::Confirm(true)), [Effect::Trash(marked.clone())]);
    s.update(Action::Trashed(Ok(marked)));
    assert_eq!(s.listing().unwrap().items, Items::Files(files(&["b"]), MediaKind::Music));
    assert!(s.marked.is_empty());
    assert!(s.status.contains("2 a la papelera"), "{}", s.status);
    // Nothing marked: the selected file; saying no keeps it.
    s.update(Action::Trash);
    assert_eq!(s.confirm, Some(Confirm::Trash(vec![PathBuf::from("/m/b.mp3")])));
    assert!(s.update(Action::Confirm(false)).is_empty());
    s.update(Action::Trashed(Err("permiso denegado".into())));
    assert!(s.status.contains("permiso denegado"));
    assert_eq!(s.listing().unwrap().items.len(), 1);
}

fn music_list(names: &[&str]) -> State {
    let mut s = state();
    let id = load_id(&open(&mut s, Section::MiMusica));
    s.update(Action::Loaded(id, Ok(Items::Files(files(names), MediaKind::Music))));
    s
}

#[test]
fn slash_filters_a_file_list_as_i_type_and_esc_brings_it_back() {
    let mut s = music_list(&["Tema uno", "Otro", "tema dos"]);
    s.update(Action::FocusSearch);
    assert_eq!(s.prompt, Some(Prompt::Filter));
    for c in "TEMA".chars() {
        s.update(Action::Input(c));
    }
    assert_eq!(s.listing().unwrap().items.len(), 2, "any case, live");
    s.update(Action::Backspace);
    s.update(Action::Backspace);
    assert_eq!(s.listing().unwrap().items.len(), 2, "'te' still matches both");
    s.update(Action::Input('x'));
    assert_eq!(s.listing().unwrap().items.len(), 0);
    s.update(Action::Backspace);
    s.update(Action::Enter);
    assert_eq!(s.prompt, None);
    assert_eq!(s.listing().unwrap().filter, "te", "Enter keeps it");
    s.update(Action::Back);
    assert_eq!(s.listing().unwrap().items.len(), 3, "the first Esc only lifts the filter");
    assert_eq!(s.stack.len(), 1);
    s.update(Action::FocusSearch);
    s.update(Action::Input('o'));
    s.update(Action::Back);
    assert_eq!(s.listing().unwrap().items.len(), 3, "Esc in the box clears it too");
}

#[test]
fn slash_still_searches_youtube_outside_file_lists() {
    let mut s = with_videos(&["a"]);
    s.update(Action::FocusSearch);
    assert_eq!(s.prompt, Some(Prompt::Everything));
}

#[test]
fn moving_asks_for_a_folder_and_the_list_follows() {
    let mut s = music_list(&["a", "b", "c"]);
    s.update(Action::ToggleMark);
    s.update(Action::Down);
    s.update(Action::ToggleMark);
    s.update(Action::MoveFiles);
    let marked = vec![PathBuf::from("/m/a.mp3"), PathBuf::from("/m/c.mp3")];
    assert_eq!(s.prompt, Some(Prompt::Move(marked.clone())));
    assert_eq!(s.query, "/m", "starts at the folder they are in");
    s.query = "/otra".into();
    assert_eq!(s.update(Action::Enter), [Effect::MoveFiles { files: marked.clone(), dir: "/otra".into() }]);
    let moved = vec![(marked[0].clone(), PathBuf::from("/otra/a.mp3"))];
    s.update(Action::Relocated(Outcome { moved, error: Some("ya existe".into()) }));
    assert!(s.status.contains("ya existe"), "{}", s.status);
    let Items::Files(files, _) = &s.listing().unwrap().items else { panic!() };
    assert!(files.iter().any(|f| f.path == Path::new("/otra/a.mp3")));
    assert!(s.marked.contains(&PathBuf::from("/m/c.mp3")) && !s.marked.contains(&marked[0]));
}

#[test]
fn renaming_starts_from_the_current_name() {
    let mut s = music_list(&["a", "b"]);
    s.update(Action::Down);
    s.update(Action::Rename);
    assert_eq!(s.prompt, Some(Prompt::Rename(PathBuf::from("/m/b.mp3"))));
    assert_eq!(s.query, "b");
    s.update(Action::Input('2'));
    assert_eq!(
        s.update(Action::Enter),
        [Effect::RenameFile { from: PathBuf::from("/m/b.mp3"), name: "b2".into() }]
    );
    let moved = vec![(PathBuf::from("/m/b.mp3"), PathBuf::from("/m/b2.mp3"))];
    s.update(Action::Relocated(Outcome { moved, error: None }));
    let Items::Files(files, _) = &s.listing().unwrap().items else { panic!() };
    assert_eq!(files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["a", "b2"]);
    assert_eq!(s.listing().unwrap().selected, 1, "the selection stays on the renamed file");
}

#[test]
fn moving_and_renaming_need_a_file() {
    let mut s = with_videos(&["a"]);
    s.update(Action::MoveFiles);
    s.update(Action::Rename);
    assert_eq!(s.prompt, None);
}

#[test]
fn a_finished_download_can_be_renamed_and_the_list_remembers() {
    let mut s = state();
    let video = crate::domain::video("a");
    s.downloads.push(Download { id: 1, video, state: DownloadState::Done("/d/a.mp4".into()) });
    s.update(Action::OpenSection(Section::ALL.iter().position(|x| *x == Section::Descargas).unwrap()));
    s.update(Action::Rename);
    assert_eq!(s.prompt, Some(Prompt::Rename(PathBuf::from("/d/a.mp4"))));
    let moved = vec![(PathBuf::from("/d/a.mp4"), PathBuf::from("/d/nuevo.mp4"))];
    let effects = s.update(Action::Relocated(Outcome { moved, error: None }));
    assert!(matches!(effects.as_slice(), [Effect::SaveDownloads(d)]
        if d[0].state == DownloadState::Done("/d/nuevo.mp4".into())));
}

#[test]
fn marking_does_nothing_outside_file_lists() {
    let mut s = with_videos(&["a"]);
    assert!(s.update(Action::ToggleMark).is_empty());
    s.update(Action::Trash);
    assert_eq!(s.confirm, None);
}

#[test]
fn unsubscribing_takes_the_channel_out_of_my_channels() {
    let mut s = state();
    s.config.session.browser = "brave".into();
    let id = load_id(&open(&mut s, Section::Canales));
    s.update(Action::Loaded(id, Ok(Items::Channels(vec![channel("UCa"), channel("UCb")]))));
    s.subs.extend(["UCa".to_string(), "UCb".to_string()]);
    s.stack[0].selected = 1;
    assert!(s.update(Action::ToggleSubscription).is_empty(), "asks first");
    assert!(matches!(s.update(Action::Confirm(true)).as_slice(), [Effect::Subscribe { subscribe: false, .. }]));
    s.update(Action::SubscriptionDone { channel_id: "UCb".into(), name: "b".into(), result: Ok(false) });
    assert_eq!(s.listing().unwrap().items, Items::Channels(vec![channel("UCa")]));
    assert_eq!(s.listing().unwrap().selected, 0);
}

#[test]
fn subscribe_from_channel_list() {
    let mut s = state();
    s.config.session.browser = "brave".into();
    let id = load_id(&open(&mut s, Section::Canales));
    s.update(Action::Loaded(id, Ok(Items::Channels(vec![channel("UCx")]))));
    assert!(matches!(s.update(Action::ToggleSubscription).as_slice(), [Effect::Subscribe { subscribe: true, .. }]));
}

#[test]
fn video_without_channel_cannot_subscribe() {
    let mut s = state();
    let id = load_id(&open(&mut s, Section::Suscripciones));
    s.update(Action::Loaded(id, Ok(Items::Videos(vec![Video { channel_id: None, ..video("a") }]))));
    assert!(s.update(Action::ToggleSubscription).is_empty());
    assert_eq!(s.status, "Este video no tiene canal");
}

#[test]
fn download_selected_video() {
    let mut s = with_videos(&["a"]);
    assert_eq!(s.update(Action::Download), vec![Effect::Download { id: 0, video: video("a"), clip: None, quality: None }]);
    s.focus = Focus::Menu;
    assert!(s.update(Action::Download).is_empty());
}

#[test]
fn settings_screen_lists_every_setting() {
    let mut s = state();
    assert!(open(&mut s, Section::Configuracion).is_empty());
    assert_eq!(s.listing().unwrap().kind, ListKind::Settings);
    assert_eq!(s.listing().unwrap().items.len(), SettingsGroup::ALL.len());
    assert_eq!(s.setting_value(Setting::Quality), "720p");
    assert_eq!(s.setting_value(Setting::DownloadDir), "~/Videos");
    assert_eq!(s.setting_value(Setting::Browser), "sin sesión");
}

#[test]
fn cycling_settings_saves_them() {
    let mut s = state();
    assert_eq!(change(&mut s, Setting::Language), [saved("player", "language", text("original"))]);
    assert_eq!(s.config.player.language, Language::Original);
    assert_eq!(change(&mut s, Setting::Quality), [saved("player", "max_height", SettingValue::Number(1080))]);
    assert_eq!(
        change(&mut s, Setting::VideoMode),
        [saved("player", "mode", text("overlay"))],
        "from the default, window"
    );
    assert_eq!(s.config.player.mode, PlayerMode::Overlay);
    assert_eq!(change(&mut s, Setting::Icons), [saved("ui", "icons", text("nerd"))]);
    assert_eq!(s.config.ui.icons, IconSet::Nerd);
    assert_eq!(change(&mut s, Setting::Theme), [saved("ui", "theme", text("catppuccin"))]);
    assert_eq!(change(&mut s, Setting::Border), [saved("ui", "border", text("plain"))]);
    assert_eq!(change(&mut s, Setting::EditFile), [Effect::EditConfig]);
}

#[test]
fn subtitle_language_is_picked_from_a_list() {
    let mut s = state();
    assert_eq!(s.setting_value(Setting::SubLang), "español (es)");
    assert!(change(&mut s, Setting::SubLang).is_empty());
    let menu = s.context.as_ref().unwrap();
    assert_eq!(menu.items.len(), LANGUAGES.len(), "only languages: no video to dub");
    assert_eq!((menu.selected, menu.items[0].key), (0, "●"), "on the current one");
    s.update(Action::Down);
    assert_eq!(s.update(Action::Enter), [saved("player", "sub_lang", text("en"))]);
    assert!(s.context.is_none());
    assert_eq!(s.setting_value(Setting::SubLang), "inglés (en)");
    s.config.player.language = Language::Dubbed;
    assert_eq!(s.setting_value(Setting::Language), "audio doblado · inglés (en)");
    s.config.player.language = Language::Original;
    assert_eq!(s.setting_value(Setting::Language), "original, sin subtítulos");
}

#[test]
fn related_videos_and_comments_can_be_hidden() {
    let mut s = with_videos(&["a"]);
    s.video_window = true;
    let a = play(&mut s, 0);
    let watch = Watch {
        related: vec![video("r")],
        description: Some("one\ntwo\nthree".into()),
        ..Watch::default()
    };
    s.update(Action::Watched(a, Ok(watch)));
    assert!(s.related_shown().is_some());
    assert_eq!(
        s.update(Action::ToggleRelated),
        [saved("ui", "hide_related", SettingValue::Bool(true)), saved("ui", "hide_comments", SettingValue::Bool(false))],
        "the comments stay"
    );
    assert!(s.related_shown().is_none());
    assert_eq!(s.update(Action::ToggleComments), [saved("ui", "hide_comments", SettingValue::Bool(true))]);
    s.update(Action::ToggleFocus);
    assert!(!s.key_context().related, "Tab has nowhere to go");
    s.update(Action::ScrollComments(9));
    assert_eq!(s.active_tab().unwrap().comments_from, 2, "scrolls the description, to its last line");
}

#[test]
fn an_old_hide_related_still_hides_the_comments_too() {
    let mut s = state();
    s.config.ui.hide_related = true;
    assert!(s.config.ui.comments_hidden());
    s.update(Action::ToggleComments);
    assert!(s.config.ui.hide_related && !s.config.ui.comments_hidden());
}

#[test]
fn the_columns_widen_and_narrow_within_limits() {
    let mut s = state();
    assert_eq!(s.update(Action::ResizePreview(4)), [saved("ui", "preview_width", SettingValue::Number(50))]);
    for _ in 0..40 {
        s.update(Action::ResizePreview(4));
        s.update(Action::ResizeMenu(-4));
    }
    assert_eq!((s.config.ui.preview_width, s.config.ui.sidebar_width), (100, 16));
}

#[test]
fn channels_and_playlists_have_a_picture_too() {
    let followed = crate::domain::Channel { avatar: Some("https://yt3.ggpht.com/a".into()), ..crate::domain::channel("UCa") };
    let list = crate::domain::Playlist {
        id: "PLa".into(),
        title: "mix".into(),
        count: None,
        thumbnail: Some("abcdefghijk".into()),
    };
    let mut s = with_videos(&["a"]);
    assert_eq!(s.picture_selected(), Some(("a".into(), false)));
    s.stack.last_mut().unwrap().items = Items::Results(vec![Hit::Channel(followed), Hit::Playlist(list)]);
    assert_eq!(s.picture_selected(), Some(("https://yt3.ggpht.com/a".into(), true)));
    s.stack.last_mut().unwrap().selected = 1;
    assert_eq!(s.picture_selected(), Some(("abcdefghijk".into(), false)));
}

#[test]
fn slash_searches_the_history() {
    let mut s = state();
    let entry = |id: &str, at| HistoryEntry { video: video(id), at, position: None };
    s.history = vec![entry("rust", 3), entry("jazz", 2), entry("rusty", 1)];
    open(&mut s, Section::Historial);
    s.update(Action::FocusSearch);
    assert_eq!(s.prompt, Some(Prompt::Filter));
    for c in "RUST".chars() {
        s.update(Action::Input(c));
    }
    assert_eq!(s.listing().unwrap().items, Items::Videos(vec![video("rust"), video("rusty")]));
    s.update(Action::Enter);
    s.update(Action::Trash);
    assert_eq!(s.listing().unwrap().items, Items::Videos(vec![video("rusty")]), "still filtered");
    s.update(Action::Back);
    assert_eq!(s.listing().unwrap().items.len(), 2, "Esc shows all that is left");
}

#[test]
fn new_versions_install_only_when_wanted() {
    let found = |automatic| {
        let how = crate::update::Install::Command("x".into());
        Action::UpdateFound(Update { version: "9.0.0".into(), how, automatic })
    };
    let mut s = state();
    assert!(s.update(found(true)).is_empty(), "off by default: it only says so");
    assert_eq!(change(&mut s, Setting::UpdateNow), [Effect::SelfUpdate("9.0.0".into())]);
    s.config.ui.auto_update = true;
    assert_eq!(s.update(found(true)), [Effect::SelfUpdate("9.0.0".into())]);
    assert!(s.update(found(false)).is_empty(), "can't replace itself here");
    assert_eq!(
        s.update(Action::RolledBack(Ok(()))),
        [saved("ui", "auto_update", SettingValue::Bool(false))],
        "or it would install it again"
    );
}

#[test]
fn the_invidious_instance_is_typed_in() {
    let mut s = state();
    change(&mut s, Setting::Invidious);
    type_text(&mut s, "inv.example.org");
    assert!(s.update(Action::Enter).is_empty(), "not an address");
    s.query = "https://inv.example.org".into();
    assert_eq!(s.update(Action::Enter), [saved("search", "invidious", text("https://inv.example.org"))]);
}

#[test]
fn background_news_does_not_cancel_ctrl_y() {
    let key = |c, m| KeyEvent::new(KeyCode::Char(c), m);
    let mut s = state();
    let prefix = s.press(key('y', KeyModifiers::CONTROL)).unwrap();
    s.update(prefix);
    s.update(Action::Status("a download moved on".into()));
    assert_eq!(s.press(key('q', KeyModifiers::NONE)), Some(Action::Quit));
    assert!(!s.key_context().prefix, "used up");
}

#[test]
fn without_a_login_channels_are_followed_on_this_computer() {
    let mut s = with_videos(&["a"]);
    let saved = s.update(Action::ToggleSubscription);
    assert!(matches!(saved.as_slice(), [Effect::SaveLocalChannels(c)] if c[0].id == "UCa"), "{saved:?}");
    assert!(s.subs.contains("UCa"));
    // The feed and the channel list come from them.
    let feed = open(&mut s, Section::Suscripciones);
    assert!(matches!(feed.first(), Some(Effect::Load { source: Source::LocalSubscriptions(c), .. }) if c.len() == 1));
    open(&mut s, Section::Canales);
    assert_eq!(s.listing().unwrap().items.len(), 1);
    assert!(s.update(Action::ToggleSubscription).is_empty(), "asks first");
    let gone = s.update(Action::Confirm(true));
    assert!(gone.contains(&Effect::SaveLocalChannels(Vec::new())), "{gone:?}");
    assert!(s.subs.is_empty() && s.listing().unwrap().items.is_empty());
}

#[test]
fn arrows_go_through_the_pages_of_a_channel() {
    let mut s = with_videos(&["a"]);
    let id = load_id(&s.update(Action::OpenChannel));
    s.update(Action::Loaded(id, Ok(Items::Videos(vec![video("b")]))));
    assert_eq!(s.stack.len(), 2);
    let shorts = s.update(Action::SubTab(1));
    assert!(
        matches!(shorts.as_slice(), [Effect::Load { source: Source::ChannelTab { tab: ChannelTab::Shorts, .. }, .. }]),
        "{shorts:?}"
    );
    let short = Video { short: true, ..video("c") };
    s.config.ui.hide_shorts = true;
    s.update(Action::Loaded(load_id(&shorts), Ok(Items::Videos(vec![short]))));
    let top = s.listing().unwrap();
    assert_eq!((s.stack.len(), top.channel_tab, top.items.len()), (2, ChannelTab::Shorts, 1), "same place");
    let videos = s.update(Action::SubTab(-1));
    s.update(Action::Loaded(load_id(&videos), Ok(Items::Videos(vec![video("b")]))));
    let last = s.update(Action::SubTab(-1));
    assert!(
        matches!(last.as_slice(), [Effect::Load { source: Source::ChannelTab { tab: ChannelTab::Playlists, .. }, .. }]),
        "left of the first page is the last one: {last:?}"
    );
    s.update(Action::Loaded(load_id(&last), Ok(Items::Playlists(Vec::new()))));
    let first = s.update(Action::SubTab(1));
    s.update(Action::Loaded(load_id(&first), Ok(Items::Videos(vec![video("b")]))));
    assert_eq!(s.listing().unwrap().channel_tab, ChannelTab::Videos, "and back again");
    s.update(Action::Back);
    assert_eq!(s.stack.len(), 1, "Esc leaves");
}

#[test]
fn only_my_own_playlists_can_be_deleted() {
    let mut s = state();
    open(&mut s, Section::BuscarListas);
    type_text(&mut s, "x");
    let id = load_id(&s.update(Action::Enter));
    let list = crate::domain::Playlist { id: "PLa".into(), title: "theirs".into(), count: None, thumbnail: None };
    s.update(Action::Loaded(id, Ok(Items::Playlists(vec![list]))));
    s.update(Action::Trash);
    assert!(s.confirm.is_none());
}

#[test]
fn w_saves_to_youtubes_watch_later() {
    let mut s = with_videos(&["a"]);
    assert!(s.update(Action::YoutubeLater).is_empty(), "needs a login");
    s.config.session.browser = "brave".into();
    let effects = s.update(Action::YoutubeLater);
    assert!(
        matches!(effects.as_slice(), [Effect::EditPlaylist { playlist, video, add: true, .. }] if playlist == "WL" && video == "a"),
        "{effects:?}"
    );
}

#[test]
fn x_takes_a_video_out_of_my_playlist_after_asking() {
    let mut s = state();
    s.config.session.browser = "brave".into();
    let id = load_id(&open(&mut s, Section::MisListas));
    let list = crate::domain::Playlist { id: "WL".into(), title: "WL".into(), count: None, thumbnail: None };
    s.update(Action::Loaded(id, Ok(Items::Playlists(vec![list]))));
    let id = load_id(&s.update(Action::Enter));
    s.update(Action::Loaded(id, Ok(Items::Videos(vec![video("a"), video("b")]))));
    assert!(s.update(Action::Trash).is_empty(), "asks first");
    let effects = s.update(Action::Confirm(true));
    assert!(matches!(effects.as_slice(), [Effect::EditPlaylist { add: false, video, .. }] if video == "a"));
    let done = |result| Action::PlaylistEdited {
        playlist: "WL".into(),
        video: "a".into(),
        title: "a".into(),
        added: false,
        result,
    };
    s.update(done(Err("401".into())));
    assert_eq!(s.listing().unwrap().items.len(), 2, "stays if YouTube says no");
    s.update(done(Ok(())));
    assert_eq!(s.listing().unwrap().items.len(), 1);
}

#[test]
fn a_general_search_opens_whatever_is_picked() {
    let mut s = state();
    s.update(Action::FocusSearch);
    type_text(&mut s, "lofi");
    let search = s.update(Action::Enter);
    assert!(matches!(search.as_slice(), [Effect::Load { source: Source::Everything(q), .. }] if q == "lofi"));
    let list = crate::domain::Playlist { id: "PL1".into(), title: "mix".into(), count: None, thumbnail: None };
    let hits = vec![Hit::Video(video("a")), Hit::Channel(channel("UCx")), Hit::Playlist(list)];
    s.update(Action::Loaded(load_id(&search), Ok(Items::Results(hits))));
    s.update(Action::Select(1));
    assert!(matches!(
        s.update(Action::Enter).as_slice(),
        [Effect::Load { source: Source::Channel(_), .. }]
    ));
    s.update(Action::Select(2));
    assert!(matches!(
        s.update(Action::Enter).as_slice(),
        [Effect::Load { source: Source::Playlist(id), .. }] if id == "PL1"
    ));
    s.update(Action::Select(0));
    assert!(matches!(s.update(Action::Enter).first(), Some(Effect::Open(..))));
}

#[test]
fn a_playlist_keeps_its_shorts() {
    let mut s = state();
    s.config.ui.hide_shorts = true;
    let list = crate::domain::Playlist { id: "PLa".into(), title: "shorts".into(), count: None, thumbnail: None };
    let id = load_id(&s.open_playlist(list));
    s.update(Action::Loaded(id, Ok(Items::Videos(vec![Video { short: true, ..video("a") }]))));
    assert_eq!(s.listing().unwrap().items.len(), 1);
}

#[test]
fn my_recommendations_are_kept_for_a_minute() {
    let mut s = state();
    s.config.session.browser = "brave".into();
    s.config.ui.home_all = true;
    s.clock = 1000;
    let id = load_id(&open(&mut s, Section::Inicio));
    s.update(Action::Loaded(id, Ok(Items::Videos(vec![video("a"), video("b")]))));
    s.update(Action::Down);
    open(&mut s, Section::VerDespues);
    s.clock += 59;
    assert!(open(&mut s, Section::Inicio).is_empty(), "nothing is asked");
    assert_eq!((s.listing().unwrap().items.len(), s.listing().unwrap().selected), (2, 1));
    s.clock += 1;
    assert!(matches!(open(&mut s, Section::Inicio).first(), Some(Effect::Load { .. })));
}

#[test]
fn tabs_come_back_stopped_and_load_when_looked_at() {
    let mut s = with_videos(&["a"]);
    s.update(Action::Enter);
    let kept = s.tabs_to_keep();
    assert_eq!(kept.len(), 1);
    let mut next = state();
    next.restore_tabs(kept.clone());
    assert_eq!((next.tabs.len(), next.active, next.tabs[0].ended), (1, 0, true));
    let first = next.update(Action::GoTab(1));
    assert!(matches!(first.first(), Some(Effect::Watch { video, .. }) if video == "a"), "{first:?}");
    next.update(Action::GoTab(0));
    assert!(next.update(Action::GoTab(1)).is_empty(), "only once");
    assert!(matches!(next.update(Action::Enter).as_slice(), [Effect::Open(..)]), "Enter plays it");
    next.config.ui.restore_tabs = false;
    assert!(next.tabs_to_keep().is_empty());
}

#[test]
fn every_setting_is_in_one_group() {
    let grouped: Vec<Setting> = SettingsGroup::ALL.iter().flat_map(|g| g.settings().iter().copied()).collect();
    assert_eq!(grouped.len(), Setting::ALL.len());
    assert!(Setting::ALL.iter().all(|s| grouped.contains(s)));
}

#[test]
fn one_video_at_a_time_replaces_what_was_playing() {
    let mut s = with_videos(&["a", "b"]);
    s.config.player.one_video = true;
    let a = play(&mut s, 0);
    s.update(Action::GoTab(0));
    s.update(Action::Select(1));
    let effects = s.update(Action::Enter);
    assert!(matches!(effects.as_slice(), [Effect::Close(old), Effect::Open(..), ..] if *old == a), "{effects:?}");
    assert_eq!(s.tabs.len(), 1);
}

#[test]
fn fast_playback_is_off_until_turned_on() {
    let mut s = state();
    assert!(!s.config.player.fast);
    assert_eq!(change(&mut s, Setting::FastPlayback), [saved("player", "fast", SettingValue::Bool(true))]);
    assert!(s.config.player.fast);
}

#[test]
fn fast_streams_are_dropped_if_the_tab_is_gone() {
    let mut s = with_videos(&["a"]);
    let a = play(&mut s, 0);
    let playback = s.tabs[0].playback.clone();
    assert!(matches!(
        s.update(Action::FastSource(a, playback.clone(), None)).as_slice(),
        [Effect::OpenFast(id, _, None)] if *id == a
    ));
    assert!(s.update(Action::FastSource(TabId(99), playback, None)).is_empty());
}

#[test]
fn background_audio_toggles_and_saves() {
    let mut s = state();
    assert_eq!(s.setting_value(Setting::BackgroundAudio), "sigue sonando");
    assert_eq!(
        change(&mut s, Setting::BackgroundAudio),
        [saved("player", "background_audio", SettingValue::Bool(false))]
    );
    assert_eq!(s.setting_value(Setting::BackgroundAudio), "se pausa");
}

#[test]
fn language_changes_the_current_video_and_is_saved() {
    let mut s = with_videos(&["a"]);
    let a = play(&mut s, 0);
    assert_eq!(
        s.update(Action::CycleLanguage),
        [
            saved("player", "language", text("original")),
            Effect::Command(a, PlayerCommand::Language(Language::Original)),
        ]
    );
    assert!(s.status.contains("recargando"));
    s.update(Action::GoTab(0));
    assert_eq!(s.update(Action::CycleLanguage), [saved("player", "language", text("dubbed"))]);
}

#[test]
fn related_videos_take_the_keys_with_tab() {
    let mut s = with_videos(&["a"]);
    s.video_window = true;
    let a = play(&mut s, 0);
    s.update(Action::Watched(TabId(99), Ok(Watch::default())));
    assert_eq!(s.update(Action::ToggleFocus), [], "nothing related yet");
    assert!(!s.key_context().related);
    let watch = Watch { related: vec![video("r1"), video("r2"), video("r3")], ..Watch::default() };
    s.update(Action::Watched(a, Ok(watch)));
    s.update(Action::ToggleFocus);
    assert!(s.key_context().related);
    s.update(Action::Down);
    s.update(Action::Down);
    s.update(Action::Down);
    assert_eq!(s.active_tab().unwrap().related, 2, "stops at the end");
    s.update(Action::Up);
    assert_eq!(s.selected_video().unwrap().id, "r2", "l / s / d / c act on it");
    let effects = s.update(Action::Enter);
    assert!(
        matches!(effects.as_slice(), [Effect::Open(_, p), Effect::Watch { video, .. }, Effect::SaveWatched(_), Effect::SaveHistory(_), ..]
        if p.video.as_ref().unwrap().id == "r2" && video == "r2"),
        "{effects:?}"
    );
    assert_eq!(s.tabs.len(), 2);
    s.update(Action::GoTab(1));
    s.update(Action::Select(0));
    assert_eq!(s.active_tab().unwrap().related, 0);
    s.update(Action::ToggleFocus);
    assert!(!s.key_context().related, "Tab goes back to the player keys");
    s.video_window = false;
    s.update(Action::ToggleFocus);
    assert!(!s.key_context().related, "embedded: the list is under the video");
}

#[test]
fn from_what_i_watched_asks_for_the_up_next_of_the_last_ones() {
    let mut s = state();
    assert!(open(&mut s, Section::ParaVos).is_empty(), "nothing watched yet");
    assert!(s.status.contains("Mirá algunos"), "{}", s.status);
    for id in ["a", "b", "c"] {
        s.remember(video(id), None);
    }
    match open(&mut s, Section::ParaVos).as_slice() {
        [Effect::Load { source: Source::UpNext(ids), .. }, ..] => assert_eq!(ids, &["c", "b", "a"]),
        other => panic!("{other:?}"),
    }
}

#[test]
fn my_most_watched_channels_go_first() {
    const DAY: i64 = 86_400;
    let mut s = state();
    s.clock = 100 * DAY;
    let of = |id: &str, channel: &str, published: Option<i64>| Video {
        channel_id: Some(channel.into()),
        published,
        ..video(id)
    };
    for id in ["f1", "f2", "f3"] {
        s.remember(of(id, "UCfav", None), None);
    }
    s.remember(of("x", "UCone", None), None);
    assert!(s.favorites.contains("UCfav") && !s.favorites.contains("UCone"), "3 videos or more");

    let id = load_id(&open(&mut s, Section::Suscripciones));
    let live = Video { live: crate::domain::Live::Now, ..of("live", "UCother", None) };
    let videos = vec![
        live,
        of("other", "UCother", Some(99 * DAY)),
        of("fav", "UCfav", Some(98 * DAY)),
        of("fav-old", "UCfav", Some(80 * DAY)),
    ];
    s.update(Action::Loaded(id, Ok(Items::Videos(videos))));
    let ids = |s: &State| match &s.listing().unwrap().items {
        Items::Videos(v) => v.iter().map(|v| v.id.clone()).collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    assert_eq!(ids(&s), ["live", "fav", "other", "fav-old"], "an old one waits its turn");

    let id = load_id(&open(&mut s, Section::Canales));
    s.update(Action::Loaded(id, Ok(Items::Channels(vec![channel("UCone"), channel("UCx"), channel("UCfav")]))));
    match &s.listing().unwrap().items {
        Items::Channels(c) => {
            assert_eq!(c.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["UCfav", "UCone", "UCx"])
        }
        other => panic!("{other:?}"),
    }

    s.update(Action::SubsPolled(Ok(Vec::new())));
    let fresh = vec![of("n1", "UCother", Some(DAY)), of("n2", "UCfav", Some(DAY))];
    match s.update(Action::SubsPolled(Ok(fresh))).as_slice() {
        [Effect::Notify(message)] => assert!(message.starts_with("🔔 ⭐ chan n2"), "{message}"),
        other => panic!("{other:?}"),
    }

    change(&mut s, Setting::FavoritesFirst);
    assert!(s.favorites.is_empty(), "turned off");
}

#[test]
fn the_selected_video_is_weighed_once() {
    let mut s = with_videos(&["a", "b"]);
    s.update(Action::GoTab(0));
    assert_eq!(s.size_wanted().unwrap().id, "a");
    s.update(Action::Sized("a".into(), Ok(Size { bytes: Some(1), ..Size::default() })));
    assert!(s.size_wanted().is_none(), "known");
    s.update(Action::Down);
    assert_eq!(s.size_wanted().unwrap().id, "b");
    s.update(Action::Sized("b".into(), Err("falló".into())));
    assert!(s.size_wanted().is_none(), "failed: not asked again");
}

#[test]
fn a_closed_video_keeps_its_details_and_up_next() {
    let mut s = with_videos(&["a"]);
    s.video_window = true;
    let a = play(&mut s, 0);
    s.update(Action::Watched(a, Ok(Watch { related: vec![video("r1"), video("r2")], ..Watch::default() })));
    s.update(Action::Stopped { video: "a".into(), position: Some(125), duration: Some(600) });
    assert!(s.update(Action::PlayerClosed(a, None, false)).is_empty());
    let tab = s.active_tab().unwrap();
    assert!(tab.ended && tab.on_related, "the tab stays, on its up next list");
    s.update(Action::Down);
    let effects = s.update(Action::Enter);
    assert!(matches!(effects.as_slice(), [Effect::Open(_, p), ..] if p.video.as_ref().unwrap().id == "r2"));
    s.update(Action::GoTab(1));
    s.update(Action::ToggleFocus);
    match s.update(Action::Enter).as_slice() {
        [Effect::Open(id, p)] => assert!(*id == a && p.start == Some(125), "again, where it was left"),
        other => panic!("expected Open, got {other:?}"),
    }
    assert!(!s.active_tab().unwrap().ended);
    s.update(Action::PlayerClosed(a, Some("falló".into()), false));
    assert_eq!(s.tabs.len(), 1, "errors still close the tab");
    s.video_window = false;
    let r1 = s.tabs[0].id;
    s.update(Action::PlayerClosed(r1, None, false));
    assert!(s.tabs.is_empty(), "embedded: nothing left to show");
}

#[test]
fn finished_video_autoplays_up_next_in_the_same_tab() {
    let mut s = with_videos(&["a"]);
    s.video_window = true;
    assert!(s.config.player.autoplay, "on by default");
    let a = play(&mut s, 0);
    s.update(Action::Watched(a, Ok(Watch { related: vec![video("r1"), video("r2")], ..Watch::default() })));
    let effects = s.update(Action::PlayerClosed(a, None, true));
    match effects.as_slice() {
        [Effect::Open(id, p), Effect::Watch { video, .. }, ..] if *id == a && video == "r1" => {
            assert_eq!(p.video.as_ref().unwrap().id, "r1");
        }
        other => panic!("expected autoplay of r1, got {other:?}"),
    }
    assert!(!s.active_tab().unwrap().ended);
    assert!(s.watched.contains("r1"));
}

#[test]
fn autoplay_skips_watched_and_respects_the_switch() {
    let mut s = with_videos(&["a"]);
    s.video_window = true;
    let a = play(&mut s, 0);
    s.watched.insert("r1".into());
    s.update(Action::Watched(a, Ok(Watch { related: vec![video("r1"), video("r2")], ..Watch::default() })));
    match s.update(Action::PlayerClosed(a, None, true)).as_slice() {
        [Effect::Open(_, p), ..] => assert_eq!(p.video.as_ref().unwrap().id, "r2"),
        other => panic!("expected r2, got {other:?}"),
    }
    s.config.player.autoplay = false;
    let effects = s.update(Action::PlayerClosed(a, None, true));
    assert!(effects.is_empty(), "off: falls back to ended");
    assert!(s.active_tab().unwrap().ended);
}

#[test]
fn prefetched_details_fill_the_tab_on_play() {
    let mut s = with_videos(&["a"]);
    let watch =
        Watch { related: vec![video("r1")], comments_token: Some("T".into()), ..Watch::default() };
    let segment = Segment { start: 10_000, end: 20_000, category: "sponsor".into() };
    assert!(s.update(Action::Prefetched { video: "a".into(), watch: Ok(watch), segments: vec![segment] }).is_empty());
    assert!(s.prefetch_wanted().is_none(), "already fetched for the selection");
    match s.update(Action::Enter).as_slice() {
        [Effect::Open(_, p), Effect::SaveWatched(_), Effect::Comments { tab: _, token }, Effect::SaveHistory(_)] => {
            assert_eq!(p.video.as_ref().unwrap().id, "a");
            assert_eq!(token, "T");
        }
        other => panic!("expected Open, SaveWatched, Comments and SaveHistory, got {other:?}"),
    }
    let tab = s.active_tab().unwrap();
    assert_eq!(tab.watch.as_ref().unwrap().related, vec![video("r1")]);
    assert_eq!(tab.segments.len(), 1);
    assert!(s.prefetch_wanted().is_none(), "already open in a tab");
}

#[test]
fn failed_prefetch_still_asks_for_details_on_play() {
    let mut s = with_videos(&["a"]);
    assert!(s.update(Action::Prefetched { video: "a".into(), watch: Err("offline".into()), segments: vec![] }).is_empty());
    match s.update(Action::Enter).as_slice() {
        [Effect::Open(_, _), Effect::Watch { video, .. }, Effect::SaveWatched(_), Effect::SaveHistory(_), ..] => {
            assert_eq!(video, "a");
        }
        other => panic!("expected Open and Watch, got {other:?}"),
    }
    assert!(s.active_tab().unwrap().watch.is_none());
}

#[test]
fn a_right_click_offers_what_can_be_done_there() {
    let mut s = with_videos(&["a", "b"]);
    s.update(Action::GoTab(0));
    s.update(Action::Select(1));
    s.update(Action::ContextMenu { x: 3, y: 4, row: true });
    let menu = s.context.as_ref().expect("a menu");
    assert_eq!(menu.at, (3, 4));
    assert_eq!(menu.items[0].action, Action::Enter);
    assert!(menu.items.iter().any(|i| i.action == Action::Download));
    // Moves stay in the menu; the background goes on.
    s.update(Action::Down);
    s.update(Action::Sized("a".into(), Err("falló".into())));
    assert_eq!(s.context.as_ref().unwrap().selected, 1);
    assert_eq!(s.listing().unwrap().selected, 1, "the list did not move");
    let later = s.context.as_ref().unwrap().items.iter().position(|i| i.action == Action::ToggleLater).unwrap();
    s.update(Action::MenuPick(later));
    assert!(s.context.is_none());
    assert_eq!(s.later[0].id, "b", "done to the clicked video");
    s.update(Action::ContextMenu { x: 0, y: 0, row: true });
    assert_eq!(s.context.as_ref().unwrap().items[1].label, "Solo audio");
    assert!(s.context.as_ref().unwrap().items.iter().any(|i| i.label == "Quitar de Ver después"));
    s.update(Action::Back);
    assert!(s.context.is_none() && s.listing().is_some(), "Esc closes only the menu");

    let a = play(&mut s, 0);
    s.update(Action::ContextMenu { x: 0, y: 0, row: false });
    let actions: Vec<_> = s.context.as_ref().unwrap().items.iter().map(|i| i.action.clone()).collect();
    assert_eq!(actions[0], Action::TogglePause);
    assert_eq!(actions.last(), Some(&Action::CloseTab));
    assert_eq!(s.update(Action::MenuPick(actions.len() - 1)), [Effect::Close(a)]);
}

#[test]
fn mouse_actions_open_select_and_scroll() {
    let mut s = with_videos(&["a", "b", "c"]);
    s.focus = Focus::Menu;
    assert!(s.update(Action::Select(2)).is_empty());
    assert_eq!((s.listing().unwrap().selected, s.focus), (2, Focus::List));
    s.update(Action::Select(99));
    assert_eq!(s.listing().unwrap().selected, 2, "clamped to the list");
    s.update(Action::Scroll(-3));
    assert_eq!(s.listing().unwrap().selected, 0);
    let settings = Section::ALL.iter().position(|x| *x == Section::Configuracion).unwrap();
    s.update(Action::OpenSection(settings));
    assert_eq!((s.menu, s.listing().unwrap().items.clone()), (settings, Items::Settings));
    assert!(s.update(Action::OpenSection(99)).is_empty());
}

#[test]
fn configured_voice_goes_first_and_translates_on_its_own() {
    let mut s = with_videos(&["a"]);
    let id = play(&mut s, 0);
    assert!(s.update(Action::AutoVoice(id)).is_empty(), "off by default");
    s.config.player.voice = "ru".into();
    let fx = s.update(Action::AutoVoice(id));
    assert!(matches!(fx.as_slice(), [Effect::Translate { lang: "ru", .. }]), "{fx:?}");
    assert!(s.update(Action::AutoVoice(id)).is_empty(), "only once");
    s.update(Action::Translated(id, "ru", Err("x".into())));
    let fx = s.update(Action::CycleVoice);
    assert!(matches!(fx.as_slice(), [_, Effect::Translate { lang: "ru", .. }]), "T starts with the default: {fx:?}");
}

#[test]
fn voice_cycles_english_russian_off_and_waits_for_vot_cli() {
    let mut s = with_videos(&["a"]);
    let id = play(&mut s, 0);
    let fx = s.update(Action::CycleVoice);
    assert!(matches!(fx.as_slice(), [Effect::Voice(_, None), Effect::Translate { lang: "en", .. }]), "{fx:?}");
    assert!(s.update(Action::CycleVoice).is_empty(), "still working");
    let fx = s.update(Action::Translated(id, "en", Ok("https://v/x.mp3".into())));
    assert_eq!(fx, [Effect::Voice(id, Some("https://v/x.mp3".into()))]);
    assert_eq!(s.active_tab().unwrap().voice, Some("en"));
    let fx = s.update(Action::CycleVoice);
    assert!(matches!(fx.as_slice(), [_, Effect::Translate { lang: "ru", .. }]));
    s.update(Action::Translated(id, "ru", Err("Falta vot-cli".into())));
    assert_eq!((s.active_tab().unwrap().voice, s.status.as_str()), (None, "Falta vot-cli"));
    s.update(Action::CycleVoice);
    s.update(Action::Translated(id, "en", Ok("u".into())));
    s.update(Action::CycleVoice);
    s.update(Action::Translated(id, "ru", Ok("u".into())));
    assert_eq!(s.update(Action::CycleVoice), [Effect::Voice(id, None)], "ru → off");
}

#[test]
fn sub_language_changes_the_current_video_and_is_saved() {
    let mut s = with_videos(&["a"]);
    let a = play(&mut s, 0);
    assert_eq!(
        s.update(Action::SetSubLang("en")),
        [saved("player", "sub_lang", text("en")), Effect::Command(a, PlayerCommand::SubLang("en"))]
    );
    assert_eq!(s.config.player.sub_lang, "en");
}

#[test]
fn the_language_menu_of_a_video_also_offers_dubbing() {
    let mut s = with_videos(&["a"]);
    let a = play(&mut s, 0);
    s.update(Action::LanguageMenu);
    let menu = s.context.as_ref().unwrap();
    assert_eq!(menu.items.len(), 3 + LANGUAGES.len());
    let dubbed = menu.items.iter().position(|i| i.action == Action::SetLanguage(Language::Dubbed)).unwrap();
    assert_eq!(
        s.update(Action::MenuPick(dubbed)),
        [saved("player", "language", text("dubbed")), Effect::Command(a, PlayerCommand::Language(Language::Dubbed))]
    );
    s.update(Action::OptionsMenu);
    assert!(s.context.as_ref().unwrap().items.iter().any(|i| i.action == Action::LanguageMenu));
}

#[test]
fn quality_and_codec_change_the_current_video_and_are_saved() {
    let mut s = with_videos(&["a"]);
    let a = play(&mut s, 0);
    assert_eq!(
        s.update(Action::CycleQuality),
        [
            saved("player", "max_height", SettingValue::Number(1080)),
            Effect::Command(a, PlayerCommand::Quality(1080))
        ]
    );
    assert!(s.status.contains("1080p"), "{}", s.status);
    assert_eq!(
        s.update(Action::CycleCodec),
        [saved("player", "prefer_codec", text("vp")), Effect::Command(a, PlayerCommand::Codec("vp"))]
    );
    assert!(s.status.contains("VP9"), "{}", s.status);
    assert_eq!(s.config.player.prefer_codec, "vp");
}

fn files(names: &[&str]) -> Vec<LocalFile> {
    names
        .iter()
        .map(|n| LocalFile {
            path: format!("/m/{n}.mp3").into(),
            name: n.to_string(),
            folder: "Disco".into(),
            size: 0,
        })
        .collect()
}

#[test]
fn menu_is_grouped() {
    let groups: Vec<Group> = Section::ALL.iter().map(|s| s.group()).collect();
    assert_eq!(groups[0], Group::YouTube);
    assert_eq!(Section::MisVideos.group(), Group::Local);
    assert_eq!(Section::MiMusica.group(), Group::Local);
    assert_eq!(groups.last(), Some(&Group::App));
    // Groups are contiguous, so each header appears once.
    assert!(groups.windows(2).filter(|w| w[0] != w[1]).count() == 2);
}

#[test]
fn local_sections_scan_their_kind() {
    let mut s = state();
    assert!(matches!(
        open(&mut s, Section::MisVideos).as_slice(),
        [Effect::ScanMedia { kind: MediaKind::Video, .. }]
    ));
    assert!(matches!(
        open(&mut s, Section::MiMusica).as_slice(),
        [Effect::ScanMedia { kind: MediaKind::Music, .. }]
    ));
}

#[test]
fn music_plays_from_the_chosen_song_to_the_end() {
    let mut s = state();
    let id = match open(&mut s, Section::MiMusica).as_slice() {
        [Effect::ScanMedia { id, .. }] => *id,
        other => panic!("{other:?}"),
    };
    s.update(Action::Loaded(id, Ok(Items::Files(files(&["a", "b", "c"]), MediaKind::Music))));
    s.update(Action::Down);
    let playback = match s.update(Action::Enter).as_slice() {
        [Effect::Open(_, playback)] => playback.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(playback.queue, ["/m/b.mp3", "/m/c.mp3"]);
    assert!(playback.audio_only);
    assert_eq!((playback.title.as_str(), playback.video), ("b", None));
    let tab = s.active_tab().unwrap().id;
    assert_eq!(s.update(Action::NextTrack), [Effect::Command(tab, PlayerCommand::NextTrack)]);
    // No YouTube video: watch later / subscribe do nothing.
    assert!(s.update(Action::ToggleLater).is_empty());
}

#[test]
fn a_local_video_plays_alone() {
    let playback = Playback::local(&files(&["a", "b"]), 0, MediaKind::Video).unwrap();
    assert_eq!(playback.queue, ["/m/a.mp3"]);
    assert!(!playback.audio_only);
    assert!(Playback::local(&files(&["a"]), 5, MediaKind::Video).is_none());
}

#[test]
fn media_folders_are_edited_as_a_list() {
    let mut s = state();
    assert_eq!(s.setting_value(Setting::MusicDirs), "~/Música (del sistema)");
    assert!(change(&mut s, Setting::MusicDirs).is_empty());
    assert_eq!(s.prompt, Some(Prompt::MediaDirs(MediaKind::Music)));
    type_text(&mut s, "~/Música, /mnt/discos");
    let list = SettingValue::List(vec!["~/Música".into(), "/mnt/discos".into()]);
    assert_eq!(s.update(Action::Enter), [saved("media", "music_dirs", list)]);
    assert_eq!(s.setting_value(Setting::MusicDirs), "~/Música, /mnt/discos");
}

#[test]
fn menu_is_reachable_from_anywhere() {
    let mut s = with_videos(&["a"]);
    play(&mut s, 0);
    s.update(Action::ToggleSidebar);
    s.update(Action::FocusMenu);
    assert_eq!((s.active, s.focus, s.sidebar), (0, Focus::Menu, true));
}

#[test]
fn tab_switches_between_menu_and_list() {
    let mut s = state();
    s.update(Action::ToggleFocus);
    assert_eq!(s.focus, Focus::Menu, "nothing to focus yet");
    let mut s = with_videos(&["a"]);
    s.update(Action::ToggleFocus);
    assert_eq!(s.focus, Focus::Menu);
    s.update(Action::ToggleFocus);
    assert_eq!(s.focus, Focus::List);
}

#[test]
fn fullscreen_only_for_a_video_and_esc_leaves_it() {
    let mut s = with_videos(&["a"]);
    s.update(Action::ToggleFullscreen);
    assert!(!s.fullscreen, "no video on Inicio");
    let a = play(&mut s, 0);
    assert_eq!(s.update(Action::ToggleFullscreen), [Effect::Command(a, PlayerCommand::Fullscreen(true))]);
    assert!(s.fullscreen);
    s.update(Action::Back);
    assert!(!s.fullscreen);
    s.update(Action::ToggleFullscreen);
    s.update(Action::GoTab(0));
    assert!(!s.fullscreen, "leaving the tab ends fullscreen");
}

#[test]
fn download_dir_is_edited_in_place() {
    let mut s = state();
    assert!(change(&mut s, Setting::DownloadDir).is_empty());
    assert_eq!(s.prompt, Some(Prompt::DownloadDir));
    type_text(&mut s, "~/Descargas");
    assert_eq!(s.update(Action::Enter), [saved("download", "dir", text("~/Descargas"))]);
    assert_eq!(s.config.download.dir, "~/Descargas");
}

#[test]
fn the_proxy_is_edited_in_place() {
    let mut s = state();
    assert_eq!(s.setting_value(Setting::Proxy), "ninguno");
    assert!(change(&mut s, Setting::Proxy).is_empty());
    assert_eq!(s.prompt, Some(Prompt::Proxy));
    type_text(&mut s, "socks5://host:1080");
    assert!(s.update(Action::Enter).is_empty(), "not saved");
    assert_eq!(s.prompt, Some(Prompt::Proxy), "still there to fix it");
    assert!(s.status.contains("http://"));
    s.query = "http://ana:secreto@host:8080".into();
    assert_eq!(s.update(Action::Enter), [saved("network", "proxy", text("http://ana:secreto@host:8080"))]);
    assert_eq!(s.setting_value(Setting::Proxy), "http://ana:***@host:8080");
    change(&mut s, Setting::Proxy);
    s.query.clear();
    assert_eq!(s.update(Action::Enter), [saved("network", "proxy", text(""))]);
    assert_eq!(s.setting_value(Setting::Proxy), "ninguno");
}

#[test]
fn browser_session_is_picked_from_the_scan() {
    let mut s = state();
    let id = load_id(&change(&mut s, Setting::Browser));
    s.update(Action::Loaded(id, Ok(Items::Profiles(vec!["brave:Default".into(), String::new()]))));
    assert_eq!(s.stack.len(), 3, "settings, account, profiles");
    assert_eq!(
        s.update(Action::Enter),
        [
            saved("session", "asked", SettingValue::Bool(true)),
            saved("session", "browser", text("brave:Default")),
            saved("session", "cookies_file", text("")),
            Effect::StartSession { force: true },
        ]
    );
    assert_eq!(s.session_label(), "brave · Default");
    if cfg!(target_os = "linux") {
        assert!(s.status.contains("llavero"), "{}", s.status);
    }
}

#[test]
fn cookies_file_import_replaces_the_browser() {
    let mut s = state();
    s.config.session.browser = "brave".into();
    assert!(change(&mut s, Setting::ImportCookies).is_empty());
    assert_eq!(s.prompt, Some(Prompt::CookiesFile));
    type_text(&mut s, "~/cookies.txt");
    assert_eq!(s.update(Action::Enter), [Effect::ImportCookies("~/cookies.txt".into())]);
    let effects = s.update(Action::CookiesImported(Ok("/cache/cookies-imported.txt".into())));
    assert_eq!(effects[0], saved("session", "browser", text("")));
    assert_eq!(effects[1], saved("session", "cookies_file", text("/cache/cookies-imported.txt")));
    assert_eq!(s.session_label(), "cookies.txt importado");
    s.update(Action::CookiesImported(Err("no tiene sesión".into())));
    assert_eq!(s.status, "no tiene sesión");
}

#[test]
fn like_toggles_and_needs_a_login() {
    let mut s = with_videos(&["a"]);
    assert!(s.update(Action::Rate(Rating::Like)).is_empty());
    assert!(s.status.contains("Sin sesión"), "{}", s.status);
    s.config.session.browser = "brave".into();
    let rate = |rating| Effect::Rate { video: "a".into(), title: "title a".into(), rating };
    assert_eq!(s.update(Action::Rate(Rating::Like)), [rate(Rating::Like)]);
    let done = |rating, result| Action::Rated { video: "a".into(), title: "title a".into(), rating, result };
    s.update(done(Rating::Like, Ok(())));
    assert_eq!(s.ratings["a"], Rating::Like);
    assert!(s.status.contains("Te gusta: title a"), "{}", s.status);
    assert_eq!(s.update(Action::Rate(Rating::Like)), [rate(Rating::None)], "again takes it back");
    assert_eq!(s.update(Action::Rate(Rating::Dislike)), [rate(Rating::Dislike)]);
    s.update(done(Rating::None, Err("HTTP 401".into())));
    assert_eq!(s.ratings["a"], Rating::Like, "a failed vote changes nothing");
    assert!(s.status.contains("HTTP 401"), "{}", s.status);
}

#[test]
fn logout_and_refresh() {
    let mut s = state();
    s.config.session.browser = "brave".into();
    let effects = change(&mut s, Setting::Logout);
    assert_eq!(effects.last(), Some(&Effect::StartSession { force: true }));
    assert_eq!(s.session_label(), "sin sesión");
    assert_eq!(change(&mut s, Setting::Refresh), [Effect::StartSession { force: true }]);
}

#[test]
fn first_start_asks_for_a_browser_once() {
    let mut s = state();
    let id = match s.update(Action::AskBrowser).as_slice() {
        [Effect::ScanBrowsers { id }] => *id,
        other => panic!("{other:?}"),
    };
    s.update(Action::Loaded(id, Ok(Items::Profiles(vec!["firefox:x".into(), String::new()]))));
    assert!(s.status.contains("Elegí"), "{}", s.status);
    let effects = s.update(Action::Enter);
    assert_eq!(effects[0], saved("session", "asked", SettingValue::Bool(true)));
    assert!(effects.contains(&Effect::StartSession { force: true }));
    assert!(s.status.contains("firefox · x"), "{}", s.status);
    assert!(s.update(Action::AskBrowser).is_empty(), "asked already");
    let mut logged = state();
    logged.config.session.browser = "brave".into();
    assert!(logged.update(Action::AskBrowser).is_empty());
    let mut bare = state();
    let id = match bare.update(Action::AskBrowser).as_slice() {
        [Effect::ScanBrowsers { id }] => *id,
        other => panic!("{other:?}"),
    };
    bare.update(Action::Loaded(id, Ok(Items::Profiles(vec![String::new()]))));
    assert!(bare.status.contains("cookies.txt"), "{}", bare.status);
    assert!(bare.status.contains("iniciá sesión en youtube.com"), "{}", bare.status);
}

#[test]
fn session_ready_updates_channels() {
    let mut s = state();
    s.config.session.browser = "brave:Default".into();
    let subs = HashSet::from(["UCa".to_string()]);
    let effects = s.update(Action::SessionReady { generation: 0, cookies: None, subs: Ok(subs.clone()) });
    assert_eq!(effects, vec![Effect::SaveSubs(subs)]);
    assert!(s.status.contains("1 canales"));
    assert!(
        s.update(Action::SessionReady { generation: 0, cookies: None, subs: Err("keyring".into()) }).is_empty()
    );
    assert_eq!(s.status, "keyring");
}

#[test]
fn reloaded_config_restarts_session_only_when_it_changed() {
    let mut s = state();
    let mut edited = Config::default();
    edited.player.max_height = 480;
    assert!(s.update(Action::ConfigReloaded(Ok(edited.clone()))).is_empty());
    assert_eq!(s.config.player.max_height, 480);
    edited.session.browser = "firefox".into();
    assert_eq!(s.update(Action::ConfigReloaded(Ok(edited))), [Effect::StartSession { force: true }]);
    s.update(Action::ConfigReloaded(Err("línea 3".into())));
    assert_eq!(s.status, "línea 3");
}

#[test]
fn salir_quits() {
    let mut s = state();
    open(&mut s, Section::Salir);
    assert!(s.quit);
}
