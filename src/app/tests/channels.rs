use super::*;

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
