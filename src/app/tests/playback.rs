use super::*;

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
