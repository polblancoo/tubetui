use super::*;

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
fn the_box_can_be_walked_and_edited_in_the_middle() {
    let mut s = state();
    s.prompt = Some(Prompt::Everything);
    for c in "silent plnet".chars() {
        s.update(Action::Input(c));
    }
    // Back over "net" and "l", then the missing "a".
    for _ in 0..3 {
        s.update(Action::CursorMove(-1));
    }
    s.update(Action::Input('a'));
    assert_eq!(s.query, "silent planet");
    assert_eq!(s.cursor(), 10, "the cursor stays after what was typed");
    // Backspace takes the one before, Delete the one under.
    s.update(Action::Backspace);
    assert_eq!(s.query, "silent plnet");
    s.update(Action::DeleteChar);
    assert_eq!(s.query, "silent plet");
    s.update(Action::CursorHome);
    s.update(Action::DeleteChar);
    s.update(Action::Backspace);
    assert_eq!(s.query, "ilent plet", "nothing before the start");
    s.update(Action::CursorEnd);
    s.update(Action::Input('á'));
    s.update(Action::CursorMove(-1));
    s.update(Action::Backspace);
    assert_eq!(s.query, "ilent pleá", "letters with accents are one character");
    s.update(Action::CursorMove(5));
    assert_eq!(s.cursor(), 10, "it cannot go past the end");
}

#[test]
fn the_arrows_of_a_box_with_text_move_the_cursor_and_do_not_leave_the_box() {
    let mut s = state();
    s.prompt = Some(Prompt::Everything);
    s.update(Action::Input('x'));
    s.update(Action::CursorMove(-1));
    assert_eq!((s.query.as_str(), s.cursor()), ("x", 0));
    assert!(s.prompt.is_some());
}
