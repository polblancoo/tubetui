use super::*;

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
fn a_playlist_keeps_its_shorts() {
    let mut s = state();
    s.config.ui.hide_shorts = true;
    let list = crate::domain::Playlist { id: "PLa".into(), title: "shorts".into(), count: None, thumbnail: None };
    let id = load_id(&s.open_playlist(list));
    s.update(Action::Loaded(id, Ok(Items::Videos(vec![Video { short: true, ..video("a") }]))));
    assert_eq!(s.listing().unwrap().items.len(), 1);
}
