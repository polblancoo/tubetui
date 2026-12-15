use super::*;
use crate::config::UiConfig;
use crate::domain::{channel, video};

mod autoplay;
mod channels;
mod downloads;
mod feeds;
mod history;
mod local_media;
mod navigation;
mod playback;
mod playlists;
mod search;
mod session;
mod settings;
mod tabs;

fn state() -> State {
    State::new(Config::default(), Vec::new())
}

fn section_index(section: Section) -> usize {
    Section::ALL.iter().position(|s| *s == section).unwrap()
}

/// Opens `section` from the menu and returns its effects.
fn open(s: &mut State, section: Section) -> Vec<Effect> {
    s.update(Action::GoTab(0));
    s.prompt = None;
    s.focus = Focus::Menu;
    s.menu = section_index(section);
    s.update(Action::Enter)
}

fn load_id(effects: &[Effect]) -> u64 {
    match effects {
        [Effect::Load { id, .. }, ..] | [Effect::ScanBrowsers { id }] | [Effect::ScanMedia { id, .. }] => *id,
        other => panic!("expected a load, got {other:?}"),
    }
}

fn with_videos(ids: &[&str]) -> State {
    let mut s = state();
    let id = load_id(&open(&mut s, Section::Suscripciones));
    s.update(Action::Loaded(id, Ok(Items::Videos(ids.iter().map(|i| video(i)).collect()))));
    s
}

/// Plays the video at `index` of the current list and returns the new tab id.
fn play(s: &mut State, index: usize) -> TabId {
    s.update(Action::GoTab(0));
    s.stack.last_mut().unwrap().selected = index;
    match s.update(Action::Enter).as_slice() {
        [Effect::Open(id, _), Effect::Watch { tab, .. }, Effect::SaveWatched(_), Effect::SaveHistory(_), ..]
            if tab == id =>
        {
            *id
        }
        other => panic!("expected Open and Watch, got {other:?}"),
    }
}

fn type_text(s: &mut State, text: &str) {
    for c in text.chars() {
        s.update(Action::Input(c));
    }
}

/// Opens Configuración and activates `setting`.
fn change(s: &mut State, setting: Setting) -> Vec<Effect> {
    open(s, Section::Configuracion);
    let group = SettingsGroup::ALL.iter().position(|g| g.settings().contains(&setting)).unwrap();
    s.stack[0].selected = group;
    s.update(Action::Enter);
    let row = SettingsGroup::ALL[group].settings().iter().position(|x| *x == setting).unwrap();
    s.stack[1].selected = row;
    s.update(Action::Enter)
}

fn saved(table: &'static str, key: &'static str, value: SettingValue) -> Effect {
    Effect::SaveSetting { table, key, value }
}

fn text(value: &str) -> SettingValue {
    SettingValue::Text(value.into())
}

/// Inside the channel "name UCx", with one video loaded.
fn inside_channel() -> State {
    let mut s = state();
    let id = load_id(&open(&mut s, Section::Canales));
    s.update(Action::Loaded(id, Ok(Items::Channels(vec![channel("UCx")]))));
    let id = load_id(&s.update(Action::Enter));
    s.update(Action::Loaded(id, Ok(Items::Videos(vec![video("v")]))));
    s
}
