use super::*;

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
    assert!(s.update(Action::ConfigReloaded(Ok(Box::new(edited.clone())))).is_empty());
    assert_eq!(s.config.player.max_height, 480);
    edited.session.browser = "firefox".into();
    assert_eq!(s.update(Action::ConfigReloaded(Ok(Box::new(edited)))), [Effect::StartSession { force: true }]);
    s.update(Action::ConfigReloaded(Err("línea 3".into())));
    assert_eq!(s.status, "línea 3");
}
