use super::*;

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
