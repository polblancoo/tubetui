use super::*;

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
fn enter_retries_the_failed_video_instead_of_the_previous_tab_or_up_next() {
    let mut s = with_videos(&["a", "b"]);
    s.video_window = true;
    let a = play(&mut s, 0);
    s.update(Action::PlayerClosed(a, None, false));
    let b = play(&mut s, 1);
    s.update(Action::Watched(b, Ok(Watch { related: vec![video("c")], ..Watch::default() })));
    for _ in 0..2 {
        assert!(s.update(Action::PlayerClosed(b, Some("HTTP 403 Forbidden".into()), false)).is_empty());
        assert_eq!(s.active_tab().unwrap().id, b);
        assert!(s.status.contains("HTTP 403 Forbidden"));
        assert!(matches!(
            s.update(Action::Enter).as_slice(),
            [Effect::Open(id, p)] if *id == b && p.video == Some(video("b"))
        ));
        assert!(!s.status.contains("403"));
        assert!(s.update(Action::Enter).is_empty());
    }
    assert_eq!(s.tabs.len(), 2);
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
    s.update(Action::CloseTab);
    assert_eq!(s.tabs.len(), 1);
    s.video_window = false;
    let r1 = s.tabs[0].id;
    s.update(Action::PlayerClosed(r1, None, false));
    assert!(s.tabs.is_empty(), "embedded: nothing left to show");
}

#[test]
fn a_full_set_of_tabs_makes_room_by_closing_the_oldest_ended_one() {
    let ids: Vec<String> = (0..11).map(|n| format!("v{n}")).collect();
    let mut s = with_videos(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    let max = s.config.ui.max_tabs;
    for n in 0..max {
        if n > 0 {
            s.update(Action::GoTab(0));
            s.update(Action::Down);
        }
        s.update(Action::Enter);
    }
    assert_eq!(s.tabs.len(), max);
    // Everything open and playing: no room, and it says so.
    s.update(Action::GoTab(0));
    s.update(Action::Down);
    assert!(s.update(Action::Enter).is_empty());
    assert_eq!(s.tabs.len(), max);
    // The window of the second one was closed: its tab ended and makes room.
    let ended = s.tabs[1].id;
    s.tabs[1].ended = true;
    let effects = s.update(Action::Enter);
    assert!(effects.contains(&Effect::Close(ended)), "{effects:?}");
    assert!(effects.iter().any(|e| matches!(e, Effect::Open(..))));
    assert_eq!(s.tabs.len(), max);
    assert!(s.tabs.iter().all(|t| t.id != ended));
}

#[test]
fn the_arrows_go_round_the_sub_tabs_and_the_tabs_open() {
    let mut s = with_videos(&["a", "b", "c"]);
    s.update(Action::Enter);
    s.update(Action::GoTab(0));
    s.update(Action::Down);
    s.update(Action::Enter);
    s.update(Action::GoTab(0));
    assert_eq!(s.tabs.len(), 2);
    let section = s.sub_tab().expect("sub-tabs over the list");
    let hub = section.hub().expect("a menu entry");
    let (first, last) = (hub.sections()[0], *hub.sections().last().unwrap());
    // Past the last sub-tab: the first tab open.
    s.update(Action::OpenSection(last.index()));
    s.update(Action::SubTab(1));
    assert_eq!(s.active, 1);
    // Before the first sub-tab: the last tab open.
    s.update(Action::GoTab(0));
    s.update(Action::OpenSection(first.index()));
    s.update(Action::SubTab(-1));
    assert_eq!(s.active, 2);
    // In the middle they still only switch the sub-tab.
    s.update(Action::GoTab(0));
    let next = hub.sections()[1];
    s.update(Action::OpenSection(first.index()));
    s.update(Action::SubTab(1));
    assert_eq!((s.active, s.sub_tab()), (0, Some(next)));
    // Ctrl+y n goes round the tabs and back to the list.
    s.update(Action::NextTab);
    assert_eq!(s.active, 1);
    s.update(Action::NextTab);
    s.update(Action::NextTab);
    assert_eq!(s.active, 0);
    s.update(Action::PrevTab);
    assert_eq!(s.active, 2);
}
