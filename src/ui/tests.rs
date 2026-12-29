use super::*;
use crate::app::{Action, Effect};
use crate::config::Config;
use crate::domain::{channel, video};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

const VIEW: View =
    View { embedded: true, now: 1_791_590_400, loading: None, opening: None, thumbnails: true, picture: Picture::Loading, playing: None };

fn render_with(state: &State, view: &View) -> String {
    render_sized(state, view, 130)
}

fn render_sized(state: &State, view: &View, width: u16) -> String {
    render_at(state, view, width, 40)
}

fn render_at(state: &State, view: &View, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw(f, state, view)).unwrap();
    let buffer = terminal.backend().buffer();
    buffer
        .content
        .chunks(buffer.area.width as usize)
        .map(|row| row.iter().map(|c| c.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn render(state: &State) -> String {
    render_with(state, &VIEW)
}

/// Plain-Unicode icons keep every symbol one cell wide in the test buffer.
fn state() -> State {
    let mut config = Config::default();
    config.ui.icons = IconSet::Unicode;
    State::new(config, Vec::new())
}

/// Opens "Suscripciones" from the menu and fills it with `items`.
fn with_items(items: Items) -> State {
    let mut s = state();
    s.menu = Section::ALL.iter().position(|x| *x == Section::Suscripciones).unwrap();
    let id = match s.update(Action::Enter).as_slice() {
        [Effect::Load { id, .. }] => *id,
        other => panic!("{other:?}"),
    };
    s.update(Action::Loaded(id, Ok(items)));
    s
}

fn with_tab() -> State {
    let mut s = with_items(Items::Videos(vec![video("a"), video("b")]));
    s.update(Action::Enter);
    s
}

fn open_settings() -> State {
    let mut s = state();
    s.menu = Section::ALL.iter().position(|x| *x == Section::Configuracion).unwrap();
    s.update(Action::Enter);
    s
}

fn hint_keys(state: &State) -> Vec<String> {
    hints(state).into_iter().map(|(k, _)| k).collect()
}

#[test]
fn layout_reserves_status_and_hint_lines() {
    let area = Rect::new(0, 0, 100, 30);
    let with = areas(area, 26, false);
    assert_eq!(with.sidebar.unwrap().width, 26);
    assert_eq!(with.content.x, 26);
    assert_eq!(with.content.y, 0, "the side menu lists the tabs: no bar above the content");
    let without = areas(area, 0, true);
    assert_eq!(without.sidebar, None);
    assert_eq!(without.tabs, Rect::new(0, 0, 100, 1), "the bar takes the menu's place");
    assert_eq!(without.content, Rect::new(0, 1, 100, 27));
    assert_eq!(without.status, Rect::new(0, 28, 100, 1));
    assert_eq!(without.hints, Rect::new(0, 29, 100, 1));
}

#[test]
fn video_area_only_for_video_tabs_without_dialogs() {
    let area = Rect::new(0, 0, 100, 30);
    let mut s = with_tab();
    // The bar of tabs and sub-tabs takes the first row of the page.
    assert_eq!(video_area(&s, area), Some(Block::bordered().inner(layout(&s, area).0.content)));
    assert_eq!(video_area(&s, area).map(|r| r.y), Some(2));
    s.update(Action::ToggleHelp);
    assert_eq!(video_area(&s, area), None);
    s.update(Action::ToggleHelp);
    s.update(Action::GoTab(0));
    assert_eq!(video_area(&s, area), None);
}

#[test]
fn menu_shows_every_section_with_icons_and_later_count() {
    let mut s = state();
    s.later = vec![video("x"), video("y")];
    let screen = render(&s);
    for hub in Hub::ALL {
        let entry = format!("{} {}", hub_icon(&UNICODE, hub), hub.label(Lang::Es));
        assert!(screen.contains(&entry), "{hub:?}\n{screen}");
    }
    assert!(!screen.contains("Salir"), "{screen}");
    s.update(Action::OpenSection(Section::VerDespues.index()));
    let screen = render(&s);
    assert!(screen.contains("Ver después (2)") && screen.contains("Historial"), "{screen}");
    let s = state();
    let screen = render(&s);
    assert!(screen.contains("Elegí una sección"));
}

#[test]
fn icon_set_follows_the_config() {
    let mut s = state();
    s.config.ui.icons = IconSet::Nerd;
    assert!(render(&s).contains(&format!("{} Inicio", NERD.sections[0])));
}

#[test]
fn video_rows_show_date_channel_title_duration_and_later_mark() {
    let dated = Video { published: Some(VIEW.now - 3 * 86_400), exact: true, ..video("a") };
    let live = Video { live: Live::Now, ..video("b") };
    let mut s = with_items(Items::Videos(vec![dated, live]));
    s.later = vec![video("a")];
    let screen = render(&s);
    assert!(screen.contains("07/10/26 3d"), "{screen}");
    assert!(screen.contains("●              chan b"), "{screen}");
    assert!(screen.contains("chan a"));
    assert!(screen.contains("◷ title a"));
    assert!(screen.contains("1:00"));
    assert!(screen.contains("Suscripciones · 2"));
}

#[test]
fn video_rows_end_with_the_views_when_known() {
    let seen = Video { views: Some(1_200_000), ..video("a") };
    let members = Video { views: Some(0), ..video("b") };
    let unknown = video("c");
    let screen = render(&with_items(Items::Videos(vec![seen, members, unknown])));
    let row = |id: &str| screen.lines().find(|l| l.contains(&format!("title {id}"))).unwrap().to_string();
    assert!(row("a").contains("1:00 · 1,2"), "{screen}");
    assert!(row("b").contains("1:00 · 0"), "{screen}");
    assert!(!row("c").contains('·'), "{screen}");
}

#[test]
fn an_estimated_date_shows_only_the_age_and_views_go_in_the_preview() {
    let guess = Video { published: Some(VIEW.now - 90 * 86_400), views: Some(1_200_000), ..video("a") };
    let s = with_items(Items::Videos(vec![guess]));
    let screen = render(&s);
    assert!(screen.contains("~3m "), "{screen}");
    assert!(!screen.contains("/26 3m"), "no invented day: {screen}");
    assert!(screen.contains("1,2 M vistas"), "{screen}");
}

#[test]
fn mixed_results_line_up_channels_and_playlists_with_the_videos() {
    let mut v = video("a");
    v.title = "VTITLE".into();
    v.channel = "VCHAN".into();
    let hits = vec![
        Hit::Video(v),
        Hit::Channel(channel("CCHAN")),
        Hit::Playlist(Playlist { id: "PL1".into(), title: "PTITLE".into(), count: None, thumbnail: None }),
    ];
    let screen = render(&with_items(Items::Results(hits)));
    let col = |needle: &str| {
        let line = screen.lines().find(|l| l.contains(needle)).unwrap_or_else(|| panic!("{needle}\n{screen}"));
        line[..line.find(needle).unwrap()].chars().count()
    };
    assert_eq!(col("name CCHAN"), col("VCHAN"), "{screen}");
    assert_eq!(col("PTITLE"), col("VTITLE"), "{screen}");
}

#[test]
fn the_release_list_is_current_and_the_same_in_about_and_both_readmes() {
    let version = env!("CARGO_PKG_VERSION");
    let line = version.rsplit_once('.').unwrap().0;
    assert_eq!(RELEASES[0].0, line, "add this release to RELEASES (ui.rs), README.md and README.es.md");
    let (en, es) = (include_str!("../../README.md"), include_str!("../../README.es.md"));
    for (v, spanish, english) in RELEASES {
        assert!(en.contains(&format!("| {v} | {english} |")), "README.md: {v}");
        assert!(es.contains(&format!("| {v} | {spanish} |")), "README.es.md: {v}");
    }
}

#[test]
fn the_borders_of_the_panels_can_be_found_and_dragged() {
    let screen = Rect::new(0, 0, 140, 40);
    let mut s = with_items(Items::Videos(vec![video("a")]));
    s.update(Action::GoTab(0));
    let side = areas(screen, s.menu_width(), s.tab_bar()).sidebar.unwrap();
    let at = |s: &State, x, y| spot(s, None, screen, x, y);
    assert_eq!(at(&s, side.right() - 1, 10), Some(Spot::Divider(Divider::Menu)));
    assert_eq!(at(&s, side.right(), 10), Some(Spot::Divider(Divider::Menu)));
    assert_eq!(drag_width(&s, screen, Divider::Menu, 29), Some(30));
    assert_eq!(drag_width(&s, screen, Divider::Menu, 2), Some(*MENU_WIDTHS.start()));
    let (page, preview) = preview_area(&s, screen).expect("a wide screen has a preview");
    assert_eq!(at(&s, preview.x, preview.y + 3), Some(Spot::Divider(Divider::Preview)));
    assert_eq!(at(&s, preview.x - 1, preview.y + 3), Some(Spot::Divider(Divider::Preview)));
    assert_eq!(drag_width(&s, screen, Divider::Preview, page.right() - 50), Some(50));
    assert_eq!(drag_width(&s, screen, Divider::Preview, 0), Some(*PREVIEW_WIDTHS.end()));
}

#[test]
fn clusters_that_terminals_measure_differently_keep_only_their_base_letter() {
    let area = Rect::new(0, 0, 14, 1);
    let mut buffer = ratatui::buffer::Buffer::empty(area);
    ratatui::widgets::Widget::render(Span::raw("हि|नमस्ते|é|한"), area, &mut buffer);
    terminal_safe(&mut buffer);
    let line: String = (0..area.width).map(|x| buffer[(x, 0)].symbol().to_string()).collect();
    assert_eq!(line.trim_end(), "ह |नमस |é|한", "{line:?}");
    // The width of everything else is as ratatui counted it.
    assert_eq!(buffer[(0, 0)].symbol(), "ह");
    assert_eq!(buffer[(2, 0)].symbol(), "|");
}

#[test]
fn channel_rows_mark_my_channels() {
    let followed = Channel {
        followers: Some("358 mil suscriptores".into()),
        handle: Some("@x".into()),
        description: Some("Música\ny charlas".into()),
        ..channel("UCx")
    };
    let mut s = with_items(Items::Channels(vec![followed, channel("UCy")]));
    s.subs.insert("UCx".into());
    let name = pad_cells("name UCx", CHANNEL_NAME_WIDTH);
    let row = format!("✓ {name}{}@x", pad_cells("358 mil suscriptores", FOLLOWERS_WIDTH));
    let wide = render(&s);
    let line = wide.lines().find(|l| l.contains("✓ name UCx")).unwrap();
    assert!(line.contains(&row), "{line}");
    assert!(!line.contains("Música"), "the panel shows it: {line}");
    let narrow = render_sized(&s, &VIEW, 110);
    assert!(narrow.contains(&format!("{row}  Música y charlas")), "{narrow}");
    assert!(wide.contains("   name UCy"));
}

#[test]
fn profile_rows_mark_current_session() {
    let mut s = with_items(Items::Profiles(vec!["brave:Default".into(), String::new()]));
    s.config.session.browser = "brave:Default".into();
    let screen = render(&s);
    assert!(screen.contains("● ☺ brave · Default"), "{screen}");
    assert!(!screen.contains("último uso"), "unknown: nothing");
    s.clock = 1_791_590_400 + 3_600;
    s.browsers_used.insert("brave:Default".into(), 1_791_590_400 - 40 * 86_400);
    assert!(render(&s).contains("brave · Default  · último uso 31/08/26 (1m)"), "{}", render(&s));
    assert!(screen.contains("☺ Sin sesión"));
}

#[test]
fn settings_screen_shows_labels_and_values() {
    let mut screens = String::new();
    for (i, group) in SettingsGroup::ALL.iter().enumerate() {
        let mut s = open_settings();
        assert!(render(&s).contains(group.label(Lang::Es)));
        s.stack[0].selected = i;
        s.update(Action::Enter);
        let screen = render_at(&s, &VIEW, 130, 30);
        for setting in group.settings() {
            let label = setting.label(Lang::Es);
            assert!(screen.contains(label), "{setting:?}\n{screen}");
        }
        screens.push_str(&screen);
    }
    assert!(screens.contains("720p"));
    assert!(screens.contains("~/Videos"));
    assert!(screens.contains("original + subtítulos"));
}

#[test]
fn search_box_shows_scope_and_query() {
    let mut s = state();
    s.update(Action::FocusSearch);
    assert!(render(&s).contains("Buscar en YouTube"));
    s.update(Action::OpenSection(Section::BuscarVideos.index()));
    for c in "lofi".chars() {
        s.update(Action::Input(c));
    }
    let screen = render(&s);
    assert!(screen.contains("Buscar videos en todo YouTube"), "{screen}");
    assert!(screen.contains("lofi"));
    s.update(Action::CycleScope);
    assert!(render(&s).contains("Buscar videos en mis canales"));
}

#[test]
fn cookies_prompt_explains_how_to_export() {
    let mut s = open_settings();
    s.update(Action::Enter); // the account page comes first
    let account = SettingsGroup::Account.settings();
    s.stack[1].selected = account.iter().position(|x| *x == Setting::ImportCookies).unwrap();
    s.update(Action::Enter);
    let screen = render(&s);
    assert!(screen.contains("Ruta del cookies.txt"));
    assert!(screen.contains("scp cookies.txt"));
}

#[test]
fn tabs_appear_in_the_sidebar_and_in_a_bar_only_without_it() {
    let screen = render(&with_tab());
    assert!(screen.contains("PESTAÑAS"));
    // In the side list, and in the bar over the page (with the sub-tabs).
    assert_eq!(screen.matches("1 ▶ title a").count(), 2, "{screen}");
    // And a way back to the list I came from: tab 0, a click or Ctrl+y 0.
    let s = with_tab();
    let at = find(&screen, "0 ⌂ La lista");
    assert_eq!(spot(&s, None, Rect::new(0, 0, 130, 40), at.0, at.1), Some(Spot::Tab(0)), "{screen}");
}

#[test]
fn the_bar_over_the_list_has_the_sub_tabs_and_then_the_tabs_open() {
    let mut s = with_items(Items::Videos(vec![]));
    s.update(Action::OpenSection(Section::Suscripciones.index()));
    let area = Rect::new(0, 0, 150, 40);
    assert!(!render(&s).contains("│ 1"), "no tabs open: only the sub-tabs");
    let mut s = with_tab();
    s.update(Action::GoTab(0));
    s.update(Action::OpenSection(Section::Suscripciones.index()));
    let screen = render(&s);
    let line = screen.lines().next().unwrap_or_default();
    assert!(line.contains("Suscripciones") && line.contains("│ ") && line.contains("1 ▶ title a"), "{screen}");
    // A click on it goes to that tab; one on a sub-tab to its section.
    let (x, y) = find(&screen, "1 ▶ title a");
    assert_eq!(spot(&s, None, area, x, y), Some(Spot::Tab(1)), "{screen}");
    let (x, y) = find(&screen, "Suscripciones");
    assert_eq!(spot(&s, None, area, x, y), Some(Spot::Section(Section::Suscripciones.index())));
}

#[test]
fn the_bar_stays_inside_a_tab_so_the_others_can_be_clicked() {
    let mut s = with_tab();
    s.update(Action::Enter);
    s.update(Action::GoTab(0));
    s.update(Action::Down);
    s.update(Action::Enter);
    assert_eq!(s.active, 2);
    let screen = render(&s);
    let line = screen.lines().next().unwrap_or_default();
    assert!(line.contains("Suscripciones") && line.contains("1 ▶ title a") && line.contains("2 ▶ title b"), "{screen}");
    let (x, y) = find(&screen, "1 ▶ title a");
    assert_eq!(spot(&s, None, Rect::new(0, 0, 150, 40), x, y), Some(Spot::Tab(1)), "{screen}");
    let (x, y) = find(&screen, "Mis canales");
    assert_eq!(spot(&s, None, Rect::new(0, 0, 150, 40), x, y), Some(Spot::Section(Section::Canales.index())));
}

#[test]
fn the_prompt_to_add_songs_lists_the_playlists_and_marks_the_one_written() {
    let file =
        |n: &str| LocalFile { path: format!("/m/{n}.mp3").into(), name: n.into(), folder: "Disco".into(), size: 0 };
    let mut s = with_items(Items::Files(vec![file("uno"), file("dos")], MediaKind::Music));
    s.update(Action::AddToList);
    let screen = render(&s);
    assert!(screen.contains("ninguna todavía"), "{screen}");
    s.update(Action::MusicListNames(vec![("Cena".into(), 3), ("Correr".into(), 5)]));
    s.update(Action::PromptStep(1));
    s.update(Action::PromptStep(1));
    let screen = render(&s);
    assert!(screen.contains("Cena · 3 canciones") && screen.contains("▌Correr · 5 canciones"), "{screen}");
    // The songs list is still there under it.
    assert!(screen.contains("uno"), "{screen}");
}

#[test]
fn a_folder_prompt_lists_the_folders_that_fit_and_marks_the_one_the_arrows_are_on() {
    let root = crate::config::temp_dir("pick-folder");
    for dir in ["Videos", "Videoteca", "Musica"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    let mut s = with_items(Items::Videos(Vec::new()));
    s.prompt = Some(Prompt::AmuleIncoming);
    s.query = format!("{}/vi", root.display());
    s.update(Action::CursorEnd);
    s.update(Action::Input('d'));
    let screen = render(&s);
    assert!(screen.contains("Videos/") && screen.contains("Videoteca/") && !screen.contains("Musica/"), "{screen}");
    s.update(Action::PromptStep(1));
    s.update(Action::PromptStep(1));
    assert!(render(&s).contains("▌") && render(&s).contains("Videoteca/"));
    s.update(Action::CycleScope);
    assert_eq!(s.query, format!("{}/Videoteca/", root.display()), "Tab goes into the folder on");
}

#[test]
fn the_tab_bar_can_be_asked_for_with_the_menu_showing() {
    let mut s = with_tab();
    assert!(!s.tab_bar());
    s.config.ui.tabs_bar = true;
    assert!(s.tab_bar());
    let screen = render(&s);
    // Once in the side list and once in the bar.
    assert_eq!(screen.matches("1 ▶ title a").count(), 2, "{screen}");
    assert!(areas(Rect::new(0, 0, 100, 30), 26, s.tab_bar()).sidebar.is_some());
}

#[test]
fn window_mode_tab_explains_where_video_is() {
    assert!(render_with(&with_tab(), &View { embedded: false, ..VIEW }).contains("ventana de mpv"));
    assert!(!render(&with_tab()).contains("ventana de mpv"));
}

#[test]
fn the_logo_shows_alone_when_the_app_opens() {
    let mut s = state();
    s.splash = true;
    let screen = render(&s);
    assert!(screen.contains("YouTube en tu terminal") && screen.contains("▐███"), "{screen}");
    assert!(!screen.contains("Inicio"), "only the logo");
    assert_eq!(spot(&s, None, Rect::new(0, 0, 120, 40), 5, 5), None);
    s.update(Action::EndSplash);
    assert!(render(&s).contains("Inicio"));
}

#[test]
fn help_shows_every_section_with_explanations() {
    let mut s = state();
    s.update(Action::ToggleHelp);
    let screen = render(&s);
    for (title, rows) in keymap::help(Lang::Es) {
        assert!(screen.contains(title), "{title}\n{screen}");
        for (_, description) in rows {
            assert!(screen.contains(description), "{description}\n{screen}");
        }
    }
}

#[test]
fn hints_follow_the_context() {
    let mut s = state();
    assert_eq!(hint_keys(&s), ["↑ ↓  ← →", "Enter", "Tab", "/", "Ctrl+y + ?"]);
    s.update(Action::Prefix);
    assert!(hint_keys(&s).contains(&"b".to_string()) && hint_keys(&s).contains(&"0-9".to_string()));
    let tab = with_tab();
    assert!(hint_keys(&tab).contains(&"espacio".to_string()) && hint_keys(&tab).contains(&"[ ]".to_string()));
    let list = with_items(Items::Videos(vec![video("a")]));
    assert_eq!(
        hint_keys(&list),
        ["Enter", "v", "l / w", "a", "s", "g", "d", "c", "/", "Esc", "Ctrl+y + ?"],
        "Inicio: a feed"
    );
    let mut search = state();
    search.update(Action::FocusSearch);
    assert!(hint_keys(&search).contains(&"Tab".to_string()));
    search.update(Action::CycleScope);
    assert!(hint_keys(&search).contains(&"Tab".to_string()));
}

#[test]
fn hints_explain_two_step_keys() {
    let hint = |s: &State, k: &str| hints(s).into_iter().find(|(key, _)| key == k).map(|(_, d)| d);
    let mut s = state();
    s.update(Action::Prefix);
    assert_eq!(hints(&s)[0].0, "Ctrl+y +", "says the key comes next");
    let mut list = with_items(Items::Videos(vec![video("a")]));
    assert_eq!(hint(&list, "s"), Some("suscribirse"));
    list.subs.insert("UCa".into());
    assert_eq!(hint(&list, "s"), Some("desuscribirse (pide confirmar)"));
    let file =
        |n: &str| LocalFile { path: format!("/m/{n}.mp3").into(), name: n.into(), folder: "D".into(), size: 0 };
    let mut files = with_items(Items::Files(vec![file("a"), file("b")], MediaKind::Music));
    assert_eq!(hint(&files, "espacio"), Some("marcar varios"));
    assert_eq!(hint(&files, "x"), Some("este a la papelera (pide confirmar)"));
    files.update(Action::ToggleMark);
    assert_eq!(hint(&files, "x"), Some("los marcados a la papelera (pide confirmar)"));
    files.update(Action::Trash);
    assert_eq!(hint(&files, "s"), Some("sí, a la papelera"));
}

#[test]
fn release_names_read_as_words_and_keep_their_end() {
    assert_eq!(readable_name("Ahsoka.1x01.Maestro.y.aprendiz", 80), "Ahsoka 1x01 Maestro y aprendiz");
    assert_eq!(readable_name("A video with spaces.v2", 80), "A video with spaces.v2", "only release names");
    let cut = readable_name("Ahsoka.1x01.Maestro.y.aprendiz.WEB-DL.1080p.x264", 30);
    assert_eq!(cut.chars().count(), 30, "{cut}");
    assert!(cut.starts_with("Ahsoka 1x01") && cut.ends_with("x264") && cut.contains('…'), "{cut}");
}

#[test]
fn sizes_go_from_green_to_red() {
    let colors: Vec<Color> = [0, 100 << 20, 1 << 30, 3 << 30, 8 << 30].map(size_color).into();
    assert_eq!(colors, [muted(), green(), yellow(), orange(), red()]);
}

#[test]
fn hint_bar_shows_keys_with_descriptions() {
    let screen = render(&with_items(Items::Videos(vec![video("a")])));
    assert!(screen.contains("l / w  ver después / en YouTube"), "{screen}");
    assert!(screen.contains("Ctrl+y + ?  todos los atajos"));
}

#[test]
fn confirm_dialog_names_the_channel() {
    let mut s = with_items(Items::Videos(vec![video("a")]));
    s.subs.insert("UCa".into());
    s.update(Action::ToggleSubscription);
    let screen = render(&s);
    assert!(screen.contains("¿Desuscribirte de chan a?"));
    assert!(screen.contains("sí, desuscribirme"));
}

#[test]
fn status_bar_shows_session_and_language() {
    let mut s = state();
    s.config.session.browser = "brave:Default".into();
    let screen = render(&s);
    assert!(screen.contains("brave · Default"), "{screen}");
    assert!(screen.contains("original + subtítulos"));
}

#[test]
fn the_little_search_tabs_can_be_clicked() {
    let mut s = state();
    s.update(Action::OpenSection(Section::P2pSearch.index()));
    for text in ["ubuntu", "debian"] {
        s.update(Action::FocusSearch);
        s.query = text.into();
        s.update(Action::Enter);
    }
    let screen = render(&s);
    let (x, y) = find(&screen, "ubuntu");
    assert_eq!(spot(&s, None, Rect::new(0, 0, 130, 40), x, y), Some(Spot::SearchTab(0)), "{screen}");
    let (x, y) = find(&screen, "debian");
    assert_eq!(spot(&s, None, Rect::new(0, 0, 130, 40), x, y), Some(Spot::SearchTab(1)), "{screen}");
}

#[test]
fn sub_tabs_can_be_clicked() {
    let mut s = state();
    s.update(Action::OpenSection(Section::VerDespues.index()));
    let screen = render(&s);
    let (x, y) = find(&screen, "Historial");
    let spot = spot(&s, None, Rect::new(0, 0, 130, 40), x, y);
    assert_eq!(spot, Some(Spot::Section(Section::Historial.index())), "{screen}");
}

#[test]
fn music_tab_shows_the_song_and_takes_no_video_area() {
    let file =
        |n: &str| LocalFile { path: format!("/m/{n}.mp3").into(), name: n.into(), folder: "Disco".into(), size: 0 };
    let mut s = with_items(Items::Files(vec![file("Tema uno"), file("Tema dos")], MediaKind::Music));
    let screen = render(&s);
    assert!(screen.contains("♫ Disco"), "{screen}");
    assert!(screen.contains("escuchar desde esta canción"));
    s.update(Action::Enter);
    let screen = render(&s);
    // The song plays behind the list, with its player under it.
    assert!(screen.contains("Reproductor"), "{screen}");
    assert!(screen.contains("Tema uno") && screen.contains("◀◀") && screen.contains("▮▮"), "{screen}");
    assert_eq!(video_area(&s, Rect::new(0, 0, 100, 30)), None);
}

#[test]
fn the_player_buttons_are_clickable_and_the_bar_seeks() {
    let file =
        |n: &str| LocalFile { path: format!("/m/{n}.mp3").into(), name: n.into(), folder: "Disco".into(), size: 0 };
    let mut s = with_items(Items::Files(vec![file("uno"), file("dos")], MediaKind::Music));
    s.update(Action::Enter);
    s.music_info = Some(Info { position: Some(30.0), duration: Some(200.0), volume: Some(80.0), ..Info::default() });
    let screen = render(&s);
    let area = Rect::new(0, 0, 130, 40);
    let at = |needle: &str| {
        let (x, y) = find(&screen, needle);
        spot(&s, None, area, x, y)
    };
    assert_eq!(at("◀◀"), Some(Spot::Music(MusicButton::Prev)), "{screen}");
    assert_eq!(at("▮▮"), Some(Spot::Music(MusicButton::Pause)));
    assert_eq!(at("▶▶"), Some(Spot::Music(MusicButton::Next)));
    assert!(screen.contains("vol  80%") && screen.contains("0:30"), "{screen}");
    // A click on the bar seeks to that part of the song.
    let (x, y) = find(&screen, "━");
    assert!(matches!(spot(&s, None, area, x, y), Some(Spot::MusicSeek(_))));
    // No player when the screen is too short for it, or inside a video tab.
    assert!(layout(&s, Rect::new(0, 0, 130, 14)).0.player.is_none());
    s.update(Action::GoTab(1));
    assert!(s.active == 0 && layout(&s, area).0.player.is_some(), "the song's tab is the list with its player");
    // Nor in My videos, where the song plays on out of sight.
    let mut v = with_items(Items::Files(vec![], MediaKind::Video));
    v.music = s.music;
    v.tabs = s.tabs.clone();
    assert!(!v.music_panel());
}

#[test]
fn fullscreen_gives_the_whole_terminal_to_the_video() {
    let mut s = with_tab();
    s.update(Action::ToggleFullscreen);
    let area = Rect::new(0, 0, 100, 30);
    assert_eq!(video_area(&s, area), Some(area));
    assert!(!render(&s).contains("tubetui"), "no sidebar or bars");
}

#[test]
fn loading_shows_spinner_seconds_and_a_moving_bar() {
    let mut s = state();
    s.menu = Section::ALL.iter().position(|x| *x == Section::Suscripciones).unwrap();
    s.update(Action::Enter); // Suscripciones starts loading
    let view = View { loading: Some(Duration::from_millis(3_250)), ..VIEW };
    let screen = render_with(&s, &view);
    assert!(screen.contains("Cargando Suscripciones… 3 s"), "{screen}");
    assert!(screen.contains("█"));
    let later = View { loading: Some(Duration::from_millis(3_550)), ..VIEW };
    let (now, then) = (view.loading.unwrap(), later.loading.unwrap());
    assert_ne!(bouncing_bar(30, now), bouncing_bar(30, then), "the bar moves");
    assert_eq!(bouncing_bar(30, now).chars().count(), 30);
}

#[test]
fn video_tab_shows_a_loading_bar_until_the_video_plays() {
    let opening = View { opening: Some(Duration::from_millis(2_400)), ..VIEW };
    let screen = render_with(&with_tab(), &opening);
    assert!(screen.contains("Cargando el video… 2 s"), "{screen}");
    assert!(screen.contains("█"));
    assert!(!render(&with_tab()).contains("Cargando"), "playing: nothing under the video");
    let window = View { embedded: false, ..VIEW };
    assert!(render_with(&with_tab(), &window).contains("ventana de mpv"));
}

#[test]
fn english_interface() {
    let mut s = with_tab();
    s.update(Action::ToggleUiLang);
    s.update(Action::GoTab(0));
    let screen = render(&s);
    for text in ["Home", "Library", "On this computer", "Settings", "TABS", "every shortcut"] {
        assert!(screen.contains(text), "{text} missing\n{screen}");
    }
    assert!(!screen.contains("Ver después"), "{screen}");
    s.update(Action::ToggleHelp);
    assert!(render(&s).contains("Keyboard shortcuts"));
}

#[test]
fn about_shows_version_and_links() {
    let mut s = state();
    s.menu = Section::ALL.iter().position(|x| *x == Section::AcercaDe).unwrap();
    s.update(Action::Enter);
    let screen = render(&s);
    assert!(screen.contains(env!("CARGO_PKG_VERSION")), "{screen}");
    assert!(screen.contains("github.com/polblancoo/tubetui"), "{screen}");
}

#[test]
fn hints_fit_whole_and_keep_the_help_key() {
    let mut terminal = Terminal::new(TestBackend::new(60, 1)).unwrap();
    let hints = hints(&with_tab());
    terminal.draw(|f| draw_hints(f, &hints, f.area())).unwrap();
    let line: String = terminal.backend().buffer().content.iter().map(|c| c.symbol()).collect();
    assert!(line.contains("Ctrl+y + ?  todos los atajos"), "{line}");
    assert!(line.contains("espacio  pausa"), "{line}");
    assert!(!line.contains("silenciar"), "does not fit, left out whole: {line}");
}

#[test]
fn wide_video_lists_show_a_preview_of_the_selection() {
    let mut s = with_items(Items::Videos(vec![video("a"), video("b")]));
    s.update(Action::Down);
    let screen = render(&s); // 130 columns: room for the panel
    assert!(screen.contains("Vista previa"), "{screen}");
    let screen_area = Rect::new(0, 0, 130, 40);
    let (id, cells) = thumbnail_area(&s, screen_area).unwrap();
    assert_eq!(id, "b", "the selected video");
    assert_eq!(cells.width, 46 - 2);
    assert_eq!(cells.height, (46 - 2) * 9 / 32);
    s.update(Action::ToggleHelp);
    assert_eq!(thumbnail_area(&s, screen_area), None, "kitty would draw it over the help");
    s.update(Action::ToggleHelp);
    assert_eq!(thumbnail_area(&s, Rect::new(0, 0, 100, 40)), None, "too narrow");
    assert!(!render_with(&s, &View { thumbnails: false, ..VIEW }).contains("⏳"));
}

#[test]
fn wide_channel_lists_show_the_whole_description() {
    let described = Channel { description: Some("Primera línea\nSegunda línea".into()), ..channel("UCx") };
    let s = with_items(Items::Channels(vec![described, channel("UCy")]));
    let screen = render(&s);
    assert!(screen.contains(" Canal "), "{screen}");
    assert!(screen.contains("│Primera línea"), "{screen}");
    assert!(screen.contains("│Segunda línea"), "kept on its own line: {screen}");
    assert_eq!(thumbnail_area(&s, Rect::new(0, 0, 130, 40)), None, "channels have no thumbnail");
}

#[test]
fn video_tab_shows_volume_quality_and_codec() {
    let mut s = with_items(Items::Videos(vec![video("a")]));
    s.update(Action::Enter);
    let info =
        Info { volume: Some(85.0), muted: false, height: Some(480), codec: Some("h264".into()), ..Info::default() };
    let screen = render_with(&s, &View { playing: Some(info.clone()), ..VIEW });
    assert!(screen.contains("♪ 85 %  480p  H.264"), "{screen}");
    let muted = Info { muted: true, codec: Some("vp9".into()), ..info };
    assert_eq!(playing_label(&muted, icons(IconSet::Unicode), None, None, Lang::Es), " ✕ 85 %  480p  VP9 ");
    assert_eq!(playing_label(&Info::default(), icons(IconSet::Unicode), None, None, Lang::Es), "");
    let dub = Info { audio_lang: Some("en".into()), ..Info::default() };
    let label = |wanted, lang| playing_label(&dub, icons(IconSet::Unicode), wanted, None, lang);
    assert_eq!(label(None, Lang::Es), " EN ");
    assert_eq!(label(Some("en"), Lang::Es), " EN ", "the dub is there");
    assert_eq!(label(Some("es"), Lang::Es), " EN · sin doblaje en es ");
    assert_eq!(label(Some("es"), Lang::En), " EN · no dub in es ");
    let spanish = Info { audio_lang: Some("spa".into()), ..Info::default() };
    assert_eq!(playing_label(&spanish, icons(IconSet::Unicode), Some("es"), None, Lang::Es), " SPA ");
    let voice = playing_label(&dub, icons(IconSet::Unicode), None, Some("ru"), Lang::Es);
    assert_eq!(voice, " EN  🗣 RU ");
}

#[test]
fn video_tab_shows_a_progress_bar() {
    let mut s = with_items(Items::Videos(vec![video("a")]));
    s.update(Action::Enter);
    let info = Info { position: Some(30.0), duration: Some(120.0), buffered: Some(60.0), ..Info::default() };
    let screen = render_with(&s, &View { playing: Some(info.clone()), ..VIEW });
    let bottom = screen.lines().find(|l| l.contains("2:00")).unwrap_or_default();
    assert!(bottom.contains("▶ 0:30 ━"), "{screen}");
    let content = areas(Rect::new(0, 0, 130, 40), s.menu_width(), s.tab_bar()).content;
    let (bar, duration) = progress_bar(&info, content).unwrap();
    assert_eq!(duration, 120.0);
    let track = bottom.split("0:30 ").nth(1).and_then(|t| t.split(" 2:00").next()).unwrap();
    assert_eq!(track.chars().count(), bar.width as usize, "{bottom}");
    let thick = track.chars().filter(|c| *c == '━').count();
    assert_eq!(thick, (f64::from(bar.width) / 2.0).round() as usize, "a quarter played, another downloaded");
    let line = progress_line(&info, &[], content.width).unwrap();
    // Neighbouring cells of the same colour share a span.
    let played: Vec<_> = line.spans[1..].iter().take_while(|s| s.style.fg != Some(muted())).collect();
    let cells: usize = played.iter().map(|s| s.content.chars().count()).sum();
    assert_eq!(cells, (f64::from(bar.width) / 4.0).round() as usize);
    assert_eq!(line.spans[1].style.fg, Some(gradient(0, usize::from(bar.width))));
    assert_eq!(line.spans[1 + played.len()].style.fg, Some(muted()));
    assert_eq!(bar.y, content.bottom() - 1);
    let paused = progress_line(&Info { paused: true, ..info.clone() }, &[], 60).unwrap();
    assert!(paused.to_string().starts_with(" ‖ 0:30 "));
    assert!(progress_line(&Info { duration: None, ..info }, &[], 60).is_none(), "live: no total");
}

#[test]
fn progress_bar_marks_sponsors_and_chapters() {
    let info = Info {
        position: Some(0.0),
        duration: Some(100.0),
        chapters: vec![(0.0, "Intro".into()), (50.0, "Second half".into())],
        chapter: Some(1),
        ..Info::default()
    };
    let sponsor = Segment { start: 10_000, end: 20_000, category: "sponsor".into() };
    let line = progress_line(&info, std::slice::from_ref(&sponsor), 40).unwrap();
    let (bar, _) = progress_bar(&info, Rect::new(0, 0, 40, 1)).unwrap();
    let track: String = line.spans[1..line.spans.len() - 1].iter().map(|s| s.content.as_ref()).collect();
    assert_eq!(track.chars().count(), bar.width as usize);
    let green: usize =
        line.spans.iter().filter(|s| s.style.fg == Some(green())).map(|s| s.content.chars().count()).sum();
    assert!(green >= 2, "{line:?}");
    assert_eq!(track.matches('┃').count(), 1, "only the chapter that starts after 0: {track}");
    assert!(playing_label(&info, icons(IconSet::Unicode), None, None, Lang::Es).contains("§ Second half"));
}

/// The first cell whose row contains `text`, at the start of `text`.
fn find(screen: &str, text: &str) -> (u16, u16) {
    let (y, line) = screen.lines().enumerate().find(|(_, l)| l.contains(text)).unwrap();
    let x = line[..line.find(text).unwrap()].chars().count();
    (x as u16, y as u16)
}

#[test]
fn spots_under_the_pointer() {
    let screen_area = Rect::new(0, 0, 130, 40);
    let videos: Vec<Video> = (0..60).map(|i| video(&i.to_string())).collect();
    let mut s = with_items(Items::Videos(videos));
    let screen = render(&s);
    let spot_at = |s: &State, (x, y): (u16, u16)| spot(s, None, screen_area, x, y);
    let local = Section::MisVideos.index();
    assert_eq!(spot_at(&s, find(&screen, Hub::Local.label(Lang::Es))), Some(Spot::Section(local)));
    assert_eq!(spot_at(&s, find(&screen, "title 2  1:00")), Some(Spot::Row(2)));
    assert_eq!(spot_at(&s, (0, 39)), None, "the key hints");
    // Scrolled: the selection is the last visible row.
    for _ in 0..50 {
        s.update(Action::Down);
    }
    let screen = render(&s);
    assert_eq!(spot_at(&s, find(&screen, "title 50  1:00")), Some(Spot::Row(50)));
    assert_eq!(spot_at(&s, find(&screen, "title 30  1:00")), Some(Spot::Row(30)));
    s.update(Action::Enter); // plays video 50 in tab 1
    let screen = render(&s);
    assert_eq!(spot_at(&s, find(&screen, "1 ▶ title 50")), Some(Spot::Tab(1)));
    // The side menu has the tabs and the way home; the bar above only shows without it.
    assert_eq!(spot_at(&s, find(&screen, "Inicio ")), Some(Spot::Section(0)));
    assert_eq!(spot_at(&s, (80, 20)), Some(Spot::Video));
    let info = Info { position: Some(0.0), duration: Some(100.0), ..Info::default() };
    let content = areas(screen_area, s.menu_width(), s.tab_bar()).content;
    let (bar, _) = progress_bar(&info, content).unwrap();
    assert_eq!(spot(&s, Some(&info), screen_area, bar.x, bar.y), Some(Spot::Progress(0)));
    let middle = spot(&s, Some(&info), screen_area, bar.x + bar.width / 2, bar.y);
    assert!(matches!(middle, Some(Spot::Progress(49..=51))), "{middle:?}");
    s.update(Action::ToggleHelp);
    assert_eq!(spot_at(&s, (80, 20)), None, "the help covers everything");
}

#[test]
fn video_tab_in_window_mode_shows_details_and_related() {
    let mut s = with_items(Items::Videos(vec![video("a")]));
    s.video_window = true;
    s.update(Action::Enter);
    let tab = s.active_tab().unwrap().id;
    let screen = render_with(&s, &View { embedded: false, ..VIEW });
    assert!(screen.contains("Buscando videos relacionados"), "{screen}");
    let watch = Watch {
        description: None,
        views: Some(5771),
        likes: Some(739),
        published: None,
        date_exact: false,
        channel: None,
        subscribers: Some("559K".into()),
        related: vec![video("r1"), video("r2")],
        rating: Some(Rating::Like),
        comments_token: Some("T".into()),
    };
    s.update(Action::Watched(tab, Ok(watch)));
    assert!(render_with(&s, &View { embedded: false, ..VIEW }).contains("Buscando comentarios"));
    let comment = crate::youtube::Comment {
        author: "@ana".into(),
        text: "Qué temazo".into(),
        likes: Some("12".into()),
        published: Some("hace 1 año".into()),
    };
    s.update(Action::CommentsLoaded(tab, Ok(vec![comment])));
    let view = View { embedded: false, ..VIEW };
    let screen = render_with(&s, &view);
    for text in
        ["title a", "chan a · 559K suscriptores", "5 k vistas", "Te gusta", "A continuación · 2 · Tab", "title r2"]
            .into_iter()
            .chain(["Comentarios 1/1", "@ana  👍", "12  hace 1 año", "Qué temazo"])
    {
        assert!(screen.contains(text), "{text}\n{screen}");
    }
    assert!(!screen.contains("ventana de mpv"));
    let screen_area = Rect::new(0, 0, 130, 40);
    let (id, cells) = thumbnail_area(&s, screen_area).unwrap();
    assert_eq!(id, "a");
    assert_eq!((cells.width, cells.height), (34, 34 * 9 / 32), "a third of the tab, at most 36 columns");
    let (x, y) = find(&screen, "title r2  1:00");
    assert_eq!(spot(&s, None, screen_area, x, y), Some(Spot::Row(1)));
    assert_eq!(hints(&s)[0].0, "Tab");
    s.update(Action::ToggleFocus);
    let screen = render_with(&s, &view);
    assert!(screen.contains("A continuación · 2 "), "{screen}");
    assert_eq!(hints(&s)[0].1, "ver");
    s.video_window = false;
    assert_eq!(thumbnail_area(&s, screen_area), None, "embedded: the video covers the tab");
}

#[test]
fn failed_video_offers_retry_until_enter_is_pressed() {
    let mut s = with_tab();
    let id = s.active_tab().unwrap().id;
    s.update(Action::PlayerClosed(id, Some("HTTP 403 Forbidden".into()), false));
    let screen = render(&s);
    assert!(screen.contains("HTTP 403 Forbidden") && screen.contains("Enter para reintentar"), "{screen}");
    assert_eq!(hints(&s)[0].1, "reintentar");
    s.update(Action::Enter);
    assert!(!render(&s).contains("reintentar"));
}

#[test]
fn the_video_tab_says_where_the_keys_go() {
    let mut s = with_tab();
    s.video_window = true;
    let id = s.active_tab().unwrap().id;
    let watch = crate::youtube::Watch { related: vec![video("next")], ..Default::default() };
    s.update(Action::Watched(id, Ok(watch)));
    let screen = render(&s);
    assert!(screen.contains("Estás en el video") && !screen.contains("volver al video"), "{screen}");
    s.update(Action::ToggleFocus);
    let screen = render(&s);
    assert!(!screen.contains("Estás en el video") && screen.contains("volver al video"), "{screen}");
}

#[test]
fn a_new_version_is_announced_with_how_to_get_it() {
    let mut s = state();
    let update =
        crate::update::Update { version: "9.9.9".into(), how: Install::Command("cargo install tubetui".into()), automatic: false };
    s.update(Action::UpdateFound(update));
    assert!(s.status.contains("⬆ tubetui 9.9.9 disponible"), "{}", s.status);
    let screen = render(&s);
    assert!(screen.contains("Ajustes ⬆"), "{screen}");
    s.update(Action::Status("otra cosa".into()));
    assert!(render(&s).contains("⬆ 9.9.9"), "the notice stays");
    let about = Section::ALL.iter().position(|x| *x == Section::AcercaDe).unwrap();
    s.update(Action::OpenSection(about));
    let screen = render(&s);
    assert!(screen.contains("Hay una versión nueva: 9.9.9"), "{screen}");
    assert!(screen.contains("cargo install tubetui"));
}

#[test]
fn feeds_say_how_many_watched_videos_they_hide() {
    let mut s = state();
    s.watched.insert("b".into());
    s.menu = Section::ALL.iter().position(|x| *x == Section::Suscripciones).unwrap();
    let id = match s.update(Action::Enter).as_slice() {
        [Effect::Load { id, .. }, ..] => *id,
        other => panic!("{other:?}"),
    };
    s.update(Action::Loaded(id, Ok(Items::Videos(vec![video("a"), video("b")]))));
    let screen = render(&s);
    assert!(screen.contains("Suscripciones · 1/1 · ◉ 1 vistos ocultos"), "{screen}");
    assert!(hints(&s).iter().any(|(k, d)| k == "v" && *d == "mostrar vistos"));
    s.update(Action::ToggleWatched);
    let screen = render(&s);
    assert!(screen.contains("◉ con los vistos"), "{screen}");
    assert!(screen.contains("◉ title b"), "marked: {screen}");
}

#[test]
fn system_check_page_says_what_to_install() {
    use crate::doctor::Check;
    let mut s = state();
    let missing = Check { tool: Tool::Mpv, found: None, outdated: false, fix: Some("sudo apt install mpv".into()) };
    let old = Check {
        tool: Tool::YtDlp,
        found: Some(("/usr/bin/yt-dlp".into(), Some("2024.04.09".into()))),
        outdated: true,
        fix: Some("sudo apt install pipx && pipx install yt-dlp".into()),
    };
    let fine = Check {
        tool: Tool::Kitty,
        found: Some(("/usr/bin/kitty".into(), Some("0.39.1".into()))),
        outdated: false,
        fix: None,
    };
    let keyring = Check {
        tool: Tool::Keyring,
        found: Some(("GNOMEKEYRING".into(), Some("GNOMEKEYRING".into()))),
        outdated: true,
        fix: Some("pipx inject yt-dlp secretstorage".into()),
    };
    s.update(Action::SystemChecked(Manager::Apt, vec![missing, old, fine, keyring]));
    let screen = render(&s);
    for text in [
        "✗ mpv",
        "falta · necesario",
        "sudo apt install mpv",
        "⚠ yt-dlp",
        "2024.04.09",
        "pipx install yt-dlp",
        "✓ kitty",
        "⚠ keyring",
        "falta: secretstorage",
        "pipx inject yt-dlp secretstorage",
        "Comandos para: apt",
    ] {
        assert!(screen.contains(text), "{text}\n{screen}");
    }
}

#[test]
fn helpers() {
    assert_eq!(truncate("ñandú", 3), "ñan…");
    assert_eq!(truncate("abc", 3), "abc");
    assert_eq!(pad("ab", 4), "ab  ");
    assert_eq!(pad("abcdef", 4), "abcd");
    assert_eq!(pad_cells("🔴 en vivo", 14), "🔴 en vivo    ");
    assert_eq!(pad_cells("● en vivo", 14), "● en vivo     ");
}
