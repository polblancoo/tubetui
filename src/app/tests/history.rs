use super::*;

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
    assert!(s.update(Action::Stopped { video: "a".into(), position: Some(125), duration: Some(600) }).is_empty());
    assert!(s.history.is_empty());
    assert!(!change(&mut s, Setting::KeepHistory).is_empty());
    assert!(s.config.ui.keep_history);
}

#[test]
fn history_off_preserves_saved_resume_points_on_stop_and_completion() {
    let dir = crate::config::temp_dir("history-off");
    let path = dir.join("history.json");
    let mut clip = video("a");
    clip.duration = Some(600);
    let saved = vec![HistoryEntry { video: clip, at: 5, position: Some(70) }];
    crate::store::save_history(&path, &saved).unwrap();

    for position in [125, 600] {
        let mut s = with_videos(&["a"]);
        s.config.ui.keep_history = false;
        s.config.player.sync_youtube_history = true;
        s.history = crate::store::load_history(&path);
        let effects = s.update(Action::Enter);
        assert!(matches!(effects.first(), Some(Effect::Open(_, playback)) if playback.start == Some(70)));
        let stop = Action::Stopped { video: "a".into(), position: Some(position), duration: Some(600) };
        let stopped = s.update(stop);
        for effect in effects.iter().chain(&stopped) {
            if let Effect::SaveHistory(history) = effect {
                crate::store::save_history(&path, history).unwrap();
            }
        }
        assert_eq!(crate::store::load_history(&path), saved);
        assert_eq!(s.history, saved);
        assert!(stopped.is_empty());
        if position == 600 {
            let completed = Action::PlaybackCompleted { video: "a".into(), generation: 1 };
            assert_eq!(s.update(completed), [Effect::SyncYoutubeHistory { video: "a".into(), generation: 1 }]);
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn stopping_uses_the_current_history_setting() {
    let mut s = with_videos(&["a"]);
    play(&mut s, 0);
    let stop = Action::Stopped { video: "a".into(), position: Some(125), duration: Some(600) };
    change(&mut s, Setting::KeepHistory);
    assert!(s.update(stop.clone()).is_empty());
    assert_eq!(s.resume_at("a"), None);
    change(&mut s, Setting::KeepHistory);
    assert!(matches!(s.update(stop).as_slice(), [Effect::SaveHistory(_)]));
    assert_eq!(s.resume_at("a"), Some(125));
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
