use super::*;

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
