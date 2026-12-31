use super::*;
use crate::config::IconSet;

#[test]
fn the_title_language_follows_the_app_until_one_is_picked() {
    let mut s = state();
    assert_eq!(s.titles_lang(), Lang::Es);
    s.config.ui.lang = Some(Lang::En);
    assert_eq!(s.titles_lang(), Lang::En, "as the app");
    assert_eq!(change(&mut s, Setting::TitlesLang), vec![saved("ui", "titles", text("es"))]);
    assert_eq!(s.titles_lang(), Lang::Es, "Spanish titles in an English app");
    assert_eq!(change(&mut s, Setting::TitlesLang), vec![saved("ui", "titles", text("en"))]);
    assert_eq!(change(&mut s, Setting::TitlesLang), vec![saved("ui", "titles", text("app"))]);
    assert_eq!(s.titles_lang(), Lang::En);
}

#[test]
fn ui_language_toggles_and_is_saved() {
    let mut s = state();
    assert_eq!(s.lang(), Lang::Es, "Spanish until the runtime picks the system's");
    assert_eq!(s.update(Action::ToggleUiLang), vec![saved("ui", "lang", text("en"))]);
    assert_eq!((s.lang(), s.status.as_str()), (Lang::En, "Language: English"));
    assert_eq!(Section::Inicio.label(s.lang()), "My recommendations");
    assert_eq!(s.update(Action::ToggleUiLang), vec![saved("ui", "lang", text("es"))]);
    assert_eq!(change(&mut s, Setting::AppLang), vec![saved("ui", "lang", text("en"))]);
    assert_eq!(change(&mut s, Setting::FxPages), vec![saved("effects", "pages", SettingValue::Bool(false))]);
    assert!(!s.config.effects.pages && s.config.effects.startup && s.config.effects.dialogs);
    assert_eq!(s.setting_value(Setting::FxPages), "off");
    assert_eq!(s.setting_value(Setting::FxDialogs), "on");
}

fn check(tool: crate::doctor::Tool, found: bool) -> Check {
    let found = found.then(|| (format!("/usr/bin/{}", tool.program()), Some("1.0".to_string())));
    Check { tool, found, outdated: false, fix: None }
}

#[test]
fn the_system_check_opens_by_itself_only_when_something_needed_is_missing() {
    use crate::doctor::Tool;
    let mut s = state();
    s.update(Action::SystemChecked(
        Manager::Apt,
        vec![check(Tool::Mpv, true), check(Tool::YtDlp, true), check(Tool::Ffmpeg, false)],
    ));
    assert!(s.stack.is_empty(), "all needed is there: no page");
    assert!(s.status.starts_with("1 opcionales"), "{}", s.status);
    s.update(Action::SystemChecked(Manager::Apt, vec![check(Tool::Mpv, false), check(Tool::YtDlp, true)]));
    assert_eq!(s.listing().unwrap().items, Items::System);
    assert!(s.status.contains("mpv"), "{}", s.status);
    assert_eq!(s.update(Action::Enter), [Effect::CheckSystem], "Enter checks again");
    assert_eq!(s.stack.len(), 1, "not opened twice");
    assert_eq!(s.setting_value(Setting::SystemCheck), "falta algo necesario");
}

#[test]
fn settings_screen_lists_every_setting() {
    let mut s = state();
    assert!(open(&mut s, Section::Configuracion).is_empty());
    assert_eq!(s.listing().unwrap().kind, ListKind::Settings);
    assert_eq!(s.listing().unwrap().items.len(), SettingsGroup::ALL.len());
    assert_eq!(s.setting_value(Setting::Quality), "720p");
    assert_eq!(s.setting_value(Setting::DownloadDir), "~/Videos");
    assert_eq!(s.setting_value(Setting::Browser), "sin sesión");
}

#[test]
fn cycling_settings_saves_them() {
    let mut s = state();
    assert_eq!(change(&mut s, Setting::Language), [saved("player", "language", text("original"))]);
    assert_eq!(s.config.player.language, Language::Original);
    assert_eq!(change(&mut s, Setting::Quality), [saved("player", "max_height", SettingValue::Number(1080))]);
    assert_eq!(
        change(&mut s, Setting::VideoMode),
        [saved("player", "mode", text("overlay"))],
        "from the default, window"
    );
    assert_eq!(s.config.player.mode, PlayerMode::Overlay);
    assert_eq!(change(&mut s, Setting::Icons), [saved("ui", "icons", text("nerd"))]);
    assert_eq!(s.config.ui.icons, IconSet::Nerd);
    assert_eq!(change(&mut s, Setting::Theme), [saved("ui", "theme", text("catppuccin"))]);
    assert_eq!(change(&mut s, Setting::Border), [saved("ui", "border", text("plain"))]);
    assert_eq!(change(&mut s, Setting::EditFile), [Effect::EditConfig]);
}

#[test]
fn subtitle_language_is_picked_from_a_list() {
    let mut s = state();
    assert_eq!(s.setting_value(Setting::SubLang), "español (es)");
    assert!(change(&mut s, Setting::SubLang).is_empty());
    let menu = s.context.as_ref().unwrap();
    assert_eq!(menu.items.len(), LANGUAGES.len(), "only languages: no video to dub");
    assert_eq!((menu.selected, menu.items[0].key), (0, "●"), "on the current one");
    s.update(Action::Down);
    assert_eq!(s.update(Action::Enter), [saved("player", "sub_lang", text("en"))]);
    assert!(s.context.is_none());
    assert_eq!(s.setting_value(Setting::SubLang), "inglés (en)");
    s.config.player.language = Language::Dubbed;
    assert_eq!(s.setting_value(Setting::Language), "audio doblado · inglés (en)");
    s.config.player.language = Language::Original;
    assert_eq!(s.setting_value(Setting::Language), "original, sin subtítulos");
}

#[test]
fn related_videos_and_comments_can_be_hidden() {
    let mut s = with_videos(&["a"]);
    s.video_window = true;
    let a = play(&mut s, 0);
    let watch = Watch {
        related: vec![video("r")],
        description: Some("one\ntwo\nthree".into()),
        ..Watch::default()
    };
    s.update(Action::Watched(a, Ok(watch)));
    assert!(s.related_shown().is_some());
    assert_eq!(
        s.update(Action::ToggleRelated),
        [saved("ui", "hide_related", SettingValue::Bool(true)), saved("ui", "hide_comments", SettingValue::Bool(false))],
        "the comments stay"
    );
    assert!(s.related_shown().is_none());
    assert_eq!(s.update(Action::ToggleComments), [saved("ui", "hide_comments", SettingValue::Bool(true))]);
    s.update(Action::ToggleFocus);
    assert!(!s.key_context().related, "Tab has nowhere to go");
    s.update(Action::ScrollComments(9));
    assert_eq!(s.active_tab().unwrap().comments_from, 2, "scrolls the description, to its last line");
}

#[test]
fn an_old_hide_related_still_hides_the_comments_too() {
    let mut s = state();
    s.config.ui.hide_related = true;
    assert!(s.config.ui.comments_hidden());
    s.update(Action::ToggleComments);
    assert!(s.config.ui.hide_related && !s.config.ui.comments_hidden());
}

#[test]
fn the_columns_widen_and_narrow_within_limits() {
    let mut s = state();
    assert_eq!(s.update(Action::ResizePreview(4)), [saved("ui", "preview_width", SettingValue::Number(50))]);
    for _ in 0..40 {
        s.update(Action::ResizePreview(4));
        s.update(Action::ResizeMenu(-4));
    }
    assert_eq!((s.config.ui.preview_width, s.config.ui.sidebar_width), (100, 16));
}

#[test]
fn new_versions_install_only_when_wanted() {
    let found = |automatic| {
        let how = crate::update::Install::Command("x".into());
        Action::UpdateFound(Update { version: "9.0.0".into(), how, automatic })
    };
    let mut s = state();
    assert!(s.update(found(true)).is_empty(), "off by default: it only says so");
    assert_eq!(change(&mut s, Setting::UpdateNow), [Effect::SelfUpdate("9.0.0".into())]);
    s.config.ui.auto_update = true;
    assert_eq!(s.update(found(true)), [Effect::SelfUpdate("9.0.0".into())]);
    assert!(s.update(found(false)).is_empty(), "can't replace itself here");
    assert_eq!(
        s.update(Action::RolledBack(Ok(()))),
        [saved("ui", "auto_update", SettingValue::Bool(false))],
        "or it would install it again"
    );
}

#[test]
fn the_invidious_instance_is_typed_in() {
    let mut s = state();
    change(&mut s, Setting::Invidious);
    type_text(&mut s, "inv.example.org");
    assert!(s.update(Action::Enter).is_empty(), "not an address");
    s.query = "https://inv.example.org".into();
    assert_eq!(s.update(Action::Enter), [saved("search", "invidious", text("https://inv.example.org"))]);
}

#[test]
fn every_setting_is_in_one_group() {
    let grouped: Vec<Setting> = SettingsGroup::ALL.iter().flat_map(|g| g.settings().iter().copied()).collect();
    assert_eq!(grouped.len(), Setting::ALL.len());
    assert!(Setting::ALL.iter().all(|s| grouped.contains(s)));
}

#[test]
fn the_proxy_is_edited_in_place() {
    let mut s = state();
    assert_eq!(s.setting_value(Setting::Proxy), "ninguno");
    assert!(change(&mut s, Setting::Proxy).is_empty());
    assert_eq!(s.prompt, Some(Prompt::Proxy));
    type_text(&mut s, "socks5://host:1080");
    assert!(s.update(Action::Enter).is_empty(), "not saved");
    assert_eq!(s.prompt, Some(Prompt::Proxy), "still there to fix it");
    assert!(s.status.contains("http://"));
    s.query = "http://ana:secreto@host:8080".into();
    assert_eq!(s.update(Action::Enter), [saved("network", "proxy", text("http://ana:secreto@host:8080"))]);
    assert_eq!(s.setting_value(Setting::Proxy), "http://ana:***@host:8080");
    change(&mut s, Setting::Proxy);
    s.query.clear();
    assert_eq!(s.update(Action::Enter), [saved("network", "proxy", text(""))]);
    assert_eq!(s.setting_value(Setting::Proxy), "ninguno");
}

#[test]
fn dragging_a_border_resizes_live_and_saves_when_it_lets_go() {
    let mut s = state();
    assert!(s.update(Action::StartDrag(Divider::Preview)).is_empty());
    assert!(s.update(Action::SetWidth(Divider::Preview, 55)).is_empty(), "nothing saved mid-drag");
    assert_eq!(s.config.ui.preview_width, 55);
    s.update(Action::SetWidth(Divider::Preview, 500));
    assert_eq!(s.config.ui.preview_width, *PREVIEW_WIDTHS.end(), "clamped");
    s.update(Action::SetWidth(Divider::Preview, 60));
    assert_eq!(
        s.update(Action::EndDrag),
        [Effect::SaveSetting { table: "ui", key: "preview_width", value: SettingValue::Number(60) }]
    );
    assert!(s.drag.is_none());
    assert!(s.update(Action::EndDrag).is_empty(), "nothing held: nothing to save");
    s.update(Action::StartDrag(Divider::Menu));
    s.update(Action::SetWidth(Divider::Menu, 33));
    assert_eq!(
        s.update(Action::EndDrag),
        [Effect::SaveSetting { table: "ui", key: "sidebar_width", value: SettingValue::Number(33) }]
    );
}
