use super::*;
use ratatui::crossterm::event::{KeyCode, KeyModifiers};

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
fn list_selection_is_clamped() {
    let mut s = with_videos(&["a", "b"]);
    s.update(Action::Up);
    assert_eq!(s.listing().unwrap().selected, 0);
    s.update(Action::Down);
    s.update(Action::Down);
    assert_eq!(s.listing().unwrap().selected, 1);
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
fn salir_quits() {
    let mut s = state();
    open(&mut s, Section::Salir);
    assert!(s.quit);
}

#[test]
fn o_in_a_channel_asks_youtube_for_its_next_order() {
    use crate::youtube::{ChannelOrder, ChannelTab};
    let mut s = with_videos(&["a"]);
    let channel = ChannelRef { name: "Chan".into(), url: "https://www.youtube.com/@chan".into() };
    s.stack.last_mut().unwrap().kind = ListKind::Channel(channel.clone());
    let effects = s.update(Action::CycleSort);
    assert!(matches!(
        effects.as_slice(),
        [Effect::Load { source: Source::ChannelSorted { tab: ChannelTab::Videos, order: ChannelOrder::Popular, .. }, .. }]
    ), "{effects:?}");
}

#[test]
fn tab_in_a_video_goes_video_then_related_then_the_menu() {
    // Without a related list shown, Tab goes straight to the menu.
    let mut s = with_videos(&["a", "b"]);
    play(&mut s, 0);
    assert_eq!(s.active, 1);
    s.update(Action::NextFocus);
    assert_eq!((s.active, s.focus), (0, Focus::Menu));
    assert_eq!(s.tabs.len(), 1, "the video stays open");
    // With one, the first Tab takes the keys to it, the second to the menu.
    let mut s = with_videos(&["a"]);
    s.video_window = true;
    let a = play(&mut s, 0);
    s.update(Action::Watched(a, Ok(Watch { related: vec![video("r1"), video("r2")], ..Watch::default() })));
    assert!(s.related_shown().is_some());
    assert!(!s.active_tab().unwrap().on_related);
    s.update(Action::NextFocus);
    assert!(s.active_tab().unwrap().on_related, "Tab: to the related list");
    s.update(Action::NextFocus);
    assert_eq!((s.active, s.focus), (0, Focus::Menu), "Tab again: to the menu");
    assert!(!s.tabs[0].on_related);
}

#[test]
fn y_in_a_list_copies_the_link_of_what_is_selected() {
    let mut s = with_videos(&["abc", "def"]);
    s.update(Action::Down);
    let effects = s.update(Action::CopyLink);
    assert_eq!(effects, vec![Effect::CopyText(video("def").url())]);
}
