//! Keys → actions. Global commands live behind the `Ctrl+y` prefix
//! (tmux style: the prefix waits for exactly one more key); plain keys go to
//! whatever has focus, so the video tab can use space and arrows freely.
//! The help screen is generated from the same tables.

use std::collections::BTreeMap;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::app::Action;
use crate::i18n::{Lang, Text};
use crate::youtube::Rating;

/// The slice of state that decides how a key is read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyContext {
    /// `Ctrl+y` was pressed and the next key is a command.
    pub prefix: bool,
    pub help: bool,
    /// A yes/no question is open.
    pub confirm: bool,
    /// The search box has focus.
    pub typing: bool,
    /// A video tab is active.
    pub in_tab: bool,
    /// ... and its related list has the keys.
    pub related: bool,
    /// The right-click menu is open.
    pub context_menu: bool,
    /// The opening logo is shown: any key skips it.
    pub splash: bool,
}

pub const SEEK_SECONDS: i32 = 5;
pub const VOLUME_STEP: i32 = 5;

/// `Ctrl+y` commands. Digits (`0`–`9`, go to tab) are handled apart.
/// Columns each press of `<` `>` `{` `}` adds or takes.
const RESIZE_STEP: i16 = 4;

pub const PREFIX: &[(char, Action, Text)] = &[
    ('b', Action::ToggleSidebar, Text::new("mostrar / ocultar el menú", "show / hide the menu")),
    ('m', Action::FocusMenu, Text::new("ir al menú", "go to the menu")),
    ('f', Action::ToggleFullscreen, Text::new("pantalla completa", "fullscreen")),
    ('n', Action::NextTab, Text::new("pestaña siguiente", "next tab")),
    ('p', Action::PrevTab, Text::new("pestaña anterior", "previous tab")),
    ('x', Action::CloseTab, Text::new("cerrar la pestaña", "close the tab")),
    ('r', Action::Reload, Text::new("recargar la lista o el video", "reload the list or the video")),
    ('/', Action::FocusSearch, Text::new("buscar en YouTube", "search YouTube")),
    ('l', Action::ToggleUiLang, Text::new("idioma: pasar a English", "language: switch to español")),
    ('?', Action::ToggleHelp, Text::new("esta ayuda", "this help")),
    ('q', Action::Quit, Text::new("salir", "quit")),
];

/// Keys that act on the selected video, in lists and in video tabs.
pub const ON_VIDEO: &[(&str, Text)] = &[
    ("l / w", Text::new("Ver después: de tubetui · de YouTube", "Watch later: tubetui's · YouTube's")),
    ("q  u  U", Text::new("a la cola · grupos de canales · U: ver uno", "queue · channel groups · U: show one")),
    ("s", Text::new("suscribirse / desuscribirse (pide confirmar)", "subscribe / unsubscribe (asks first)")),
    ("g", Text::new("me gusta (otra vez: lo quita)", "like (again: take it back)")),
    ("G", Text::new("no me gusta (otra vez: lo quita)", "dislike (again: take it back)")),
    ("d  D", Text::new("descargar · D elige la calidad", "download · D picks the quality")),
    ("a", Text::new("escuchar solo el audio / volver al video", "sound only / back to the video")),
    ("c", Text::new("ver los videos del canal", "the channel's videos")),
];

pub const IN_MENU: &[(&str, Text)] = &[
    ("↑ ↓  ← →", Text::new("elegir sección y solapa", "choose a section and sub-tab")),
    ("Enter", Text::new("abrir", "open")),
    ("Tab", Text::new("ir a la lista", "go to the list")),
    ("/", Text::new("buscar en YouTube", "search YouTube")),
];

pub const IN_LISTS: &[(&str, Text)] = &[
    ("↑ ↓  j k", Text::new("moverse", "move")),
    ("Enter", Text::new("ver video · abrir canal · cambiar opción", "play · open channel · change option")),
    ("Esc h  ← →", Text::new("volver · ← → cambian de solapa", "back · ← → switch sub-tabs")),
    ("Tab  /  < > { }", Text::new("menú · buscar · ancho de columnas", "menu · search · column widths")),
    ("v  t  o", Text::new("vistos · t: todo o lo mío · o: ordenar", "watched · t: all or mine · o: sort")),
    ("espacio m r p", Text::new("marcar · mover · renombrar · p: lista", "mark · move · rename · p: to a list")),
    ("; , . S + -", Text::new("pausa · ant · sig · parar · volumen", "pause · prev · next · stop · volume")),
    ("x  Supr  E  Y", Text::new("papelera · E vaciar · Y copia el link", "trash · E empty · Y copy the link")),
];

pub const WITH_MOUSE: &[(&str, Text)] = &[
    ("clic", Text::new("elegir · en el menú y las pestañas: abrir", "select · menu and tabs: open")),
    ("doble clic", Text::new("ver video · abrir canal · cambiar opción", "play · open channel · change option")),
    ("rueda", Text::new("moverse en la lista · en el video: volumen", "move in the list · on the video: volume")),
    ("clic video", Text::new("pausa (doble clic: pantalla completa)", "pause (double click: fullscreen)")),
    ("clic der.", Text::new("opciones de lo que está debajo", "options for what is under it")),
    ("clic barra", Text::new("saltar a ese momento del video", "jump to that point of the video")),
    ("Shift", Text::new("mantenela para seleccionar y copiar texto", "hold it to select and copy text")),
];

pub const IN_SEARCH: &[(&str, Text)] = &[
    ("Enter", Text::new("buscar / aceptar", "search / accept")),
    ("Tab", Text::new("dónde buscar: todo / mis canales / canal", "where: everywhere / my channels / channel")),
    ("Esc", Text::new("cancelar", "cancel")),
];

pub const IN_TAB: &[(&str, Text)] = &[
    ("espacio", Text::new("pausa", "pause")),
    ("v", Text::new("calidad: 360p → 480p → 720p → 1080p …", "quality: 360p → 480p → 720p → 1080p …")),
    ("b", Text::new("compresión: H.264 → VP9 → AV1 → cualquiera", "codec: H.264 → VP9 → AV1 → any")),
    ("f  Esc", Text::new("pantalla completa / salir", "fullscreen / leave")),
    ("← →  ⇧← ⇧→", Text::new("±5 s · con Shift (o en la lista): pestañas", "seek 5 s · with Shift (or in the list): tabs")),
    ("[ ]", Text::new("capítulo anterior / siguiente", "previous / next chapter")),
    ("↑ ↓  m", Text::new("subir / bajar volumen · silenciar", "volume up / down · mute")),
    ("j", Text::new("subtítulos sí / no", "subtitles on / off")),
    (
        "i",
        Text::new(
            "doblaje: subtítulos → original → doblado",
            "dubbing: subtitles → original → dubbed",
        ),
    ),
    ("o", Text::new("menú de idioma y subtítulos ▾", "language and subtitles menu ▾")),
    ("C F S X Y", Text::new("capítulos · buscar · resumen · recortar", "chapters · search · summary · clip")),
    ("M", Text::new("menú con más opciones ▾", "menu with more options ▾")),
    (
        "T",
        Text::new(
            "voz traducida: tu idioma → otro → no",
            "voice-over: yours → other → off",
        ),
    ),
    (". ,", Text::new("música: siguiente / anterior", "music: next / previous")),
    ("Tab", Text::new("video → relacionados → menú", "video → related → menu")),
    ("PgUp PgDn", Text::new("recorrer los comentarios (en ventana)", "scroll the comments (in a window)")),
];

/// `(keys, description)` rows of a table, in `lang`.
pub fn rows(table: &[(&str, Text)], lang: Lang) -> Vec<(String, &'static str)> {
    table.iter().map(|(k, d)| (space_key(k, lang), d.get(lang))).collect()
}

/// Keys named with words (space bar, mouse) follow the interface language.
/// The tables write them in Spanish.
fn space_key(keys: &str, lang: Lang) -> String {
    let english = match keys {
        "espacio" => "space",
        "espacio m r" => "space m r",
        "espacio m r p" => "space m r p",
        "clic" => "click",
        "doble clic" => "double click",
        "rueda" => "wheel",
        "clic video" => "click video",
        "clic der." => "right click",
        "clic barra" => "click bar",
        other => other,
    };
    lang.pick(keys, english).into()
}

/// `Ctrl+y` commands plus the digits, in `lang`.
pub fn prefix_rows(lang: Lang) -> Vec<(String, &'static str)> {
    // Next and previous tab share a row: the help has to fit a screen.
    let mut commands: Vec<_> = PREFIX
        .iter()
        .filter(|(k, ..)| *k != 'p')
        .map(|(k, _, d)| match k {
            'n' => ("n  p".to_string(), lang.pick("pestaña siguiente · anterior", "next · previous tab")),
            _ => (k.to_string(), d.get(lang)),
        })
        .collect();
    commands.insert(5, ("0-9".into(), lang.pick("ir a la pestaña (0 = Inicio)", "go to tab (0 = Home)")));
    commands
}

/// What can be given a key of its own in `[keys]`.
pub const NAMED: &[(&str, Action)] = &[
    ("menu_key", Action::Prefix),
    ("sidebar", Action::ToggleSidebar),
    ("go_to_menu", Action::FocusMenu),
    ("fullscreen", Action::ToggleFullscreen),
    ("next_tab", Action::NextTab),
    ("previous_tab", Action::PrevTab),
    ("close_tab", Action::CloseTab),
    ("search", Action::FocusSearch),
    ("help", Action::ToggleHelp),
    ("quit", Action::Quit),
    ("pause", Action::TogglePause),
    ("mute", Action::ToggleMute),
    ("subtitles", Action::CycleSubtitles),
    ("language_menu", Action::LanguageMenu),
    ("options_menu", Action::OptionsMenu),
    ("quality", Action::CycleQuality),
    ("watch_later", Action::ToggleLater),
    ("youtube_watch_later", Action::YoutubeLater),
    ("preview_narrower", Action::ResizePreview(-RESIZE_STEP)),
    ("preview_wider", Action::ResizePreview(RESIZE_STEP)),
    ("menu_narrower", Action::ResizeMenu(-RESIZE_STEP)),
    ("menu_wider", Action::ResizeMenu(RESIZE_STEP)),
    ("subscribe", Action::ToggleSubscription),
    ("download", Action::Download),
    ("download_as", Action::DownloadAs),
    ("sound_only", Action::Listen),
    ("channel", Action::OpenChannel),
];

/// `"x"`, `"X"`, `"ctrl+n"`, `"alt+q"`, `"f5"`, `"space"`, `"tab"`…
pub fn parse_key(text: &str) -> Option<(KeyCode, KeyModifiers)> {
    let mut modifiers = KeyModifiers::NONE;
    let mut rest = text.trim();
    loop {
        let lower = rest.to_ascii_lowercase();
        if lower.starts_with("ctrl+") {
            modifiers |= KeyModifiers::CONTROL;
            rest = &rest[5..];
        } else if lower.starts_with("alt+") {
            modifiers |= KeyModifiers::ALT;
            rest = &rest[4..];
        } else {
            break;
        }
    }
    let mut chars = rest.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return Some((KeyCode::Char(c), modifiers));
    }
    let code = match rest.to_ascii_lowercase().as_str() {
        "space" => KeyCode::Char(' '),
        "tab" => KeyCode::Tab,
        "enter" => KeyCode::Enter,
        "backspace" => KeyCode::Backspace,
        "delete" => KeyCode::Delete,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pageup" => KeyCode::PageUp,
        "pagedown" => KeyCode::PageDown,
        f => KeyCode::F(f.strip_prefix('f')?.parse().ok().filter(|n| (1..=12).contains(n))?),
    };
    Some((code, modifiers))
}

/// What one of my own shortcuts does, if `key` is one. They don't apply while
/// typing or while a question or menu is open.
pub fn custom(key: KeyEvent, keys: &BTreeMap<String, String>, ctx: KeyContext) -> Option<Action> {
    let busy = ctx.splash || ctx.help || ctx.confirm || ctx.context_menu || ctx.typing || ctx.prefix;
    if busy || key.kind == KeyEventKind::Release {
        return None;
    }
    let wanted = KeyModifiers::CONTROL | KeyModifiers::ALT;
    let (name, _) = (keys.iter())
        .find(|(_, text)| parse_key(text) == Some((key.code, key.modifiers & wanted)))?;
    NAMED.iter().find(|(n, _)| n == name).map(|(_, action)| action.clone())
}

pub fn map(key: KeyEvent, ctx: KeyContext) -> Option<Action> {
    if key.kind == KeyEventKind::Release {
        return None;
    }
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    if ctrl && key.code == KeyCode::Char('c') {
        return Some(Action::Quit);
    }
    if ctx.splash {
        return Some(Action::EndSplash);
    }
    if ctx.help {
        return Some(Action::ToggleHelp);
    }
    if ctx.confirm {
        if let KeyCode::Char(c @ '1'..='9') = key.code {
            return Some(Action::Choose(c as u8 - b'0'));
        }
        return Some(Action::Confirm(!ctrl && matches!(key.code, KeyCode::Char('s' | 'S' | 'y' | 'Y'))));
    }
    if ctx.context_menu {
        // Like the yes/no question: any other key closes it.
        return Some(match key.code {
            KeyCode::Up | KeyCode::Char('k') => Action::Up,
            KeyCode::Down | KeyCode::Char('j') => Action::Down,
            KeyCode::Enter | KeyCode::Char(' ') => Action::Enter,
            _ => Action::Back,
        });
    }
    // Also with Ctrl still held down: `Ctrl+y Ctrl+q` is the same as `Ctrl+y q`.
    if ctx.prefix {
        return Some(prefixed(key.code));
    }
    if ctrl {
        return (key.code == KeyCode::Char('y')).then_some(Action::Prefix);
    }
    if ctx.typing {
        return typing(key.code);
    }
    // Shift with the sideways arrows: the next tab, also where they seek.
    if key.modifiers.contains(KeyModifiers::SHIFT) {
        match key.code {
            KeyCode::Left => return Some(Action::PrevTab),
            KeyCode::Right => return Some(Action::NextTab),
            _ => {}
        }
    }
    match key.code {
        KeyCode::Char('l') => return Some(Action::ToggleLater),
        KeyCode::Char('q') => return Some(Action::ToggleQueue),
        KeyCode::Char('u') => return Some(Action::GroupMenu),
        KeyCode::Char('U') => return Some(Action::CycleGroup),
        KeyCode::Char('w') => return Some(Action::YoutubeLater),
        KeyCode::Char('s') => return Some(Action::ToggleSubscription),
        KeyCode::Char('g') => return Some(Action::Rate(Rating::Like)),
        KeyCode::Char('G') => return Some(Action::Rate(Rating::Dislike)),
        KeyCode::Char('d') => return Some(Action::Download),
        KeyCode::Char('D') => return Some(Action::DownloadAs),
        KeyCode::Char('a') => return Some(Action::Listen),
        KeyCode::Char('c') => return Some(Action::OpenChannel),
        KeyCode::Char('<') => return Some(Action::ResizePreview(-RESIZE_STEP)),
        KeyCode::Char('>') => return Some(Action::ResizePreview(RESIZE_STEP)),
        KeyCode::Char('{') => return Some(Action::ResizeMenu(-RESIZE_STEP)),
        KeyCode::Char('}') => return Some(Action::ResizeMenu(RESIZE_STEP)),
        _ => {}
    }
    match (ctx.in_tab, ctx.related) {
        (true, true) => related(key.code).or_else(|| player(key.code)),
        (true, false) => player(key.code),
        _ => lists(key.code),
    }
}

fn prefixed(code: KeyCode) -> Action {
    match code {
        KeyCode::Char(c @ '0'..='9') => Action::GoTab(c as usize - '0' as usize),
        KeyCode::Char(c) => {
            PREFIX.iter().find(|(key, ..)| *key == c).map_or(Action::CancelPrefix, |(_, action, _)| action.clone())
        }
        _ => Action::CancelPrefix,
    }
}

fn typing(code: KeyCode) -> Option<Action> {
    match code {
        KeyCode::Char(c) => Some(Action::Input(c)),
        KeyCode::Backspace => Some(Action::Backspace),
        KeyCode::Enter => Some(Action::Enter),
        KeyCode::Esc => Some(Action::Back),
        KeyCode::Tab => Some(Action::CycleScope),
        KeyCode::Up => Some(Action::PromptStep(-1)),
        KeyCode::Down => Some(Action::PromptStep(1)),
        KeyCode::Left => Some(Action::CursorMove(-1)),
        KeyCode::Right => Some(Action::CursorMove(1)),
        KeyCode::Home => Some(Action::CursorHome),
        KeyCode::End => Some(Action::CursorEnd),
        KeyCode::Delete => Some(Action::DeleteChar),
        _ => None,
    }
}

fn player(code: KeyCode) -> Option<Action> {
    match code {
        KeyCode::Char(' ') => Some(Action::TogglePause),
        KeyCode::Left => Some(Action::Seek(-SEEK_SECONDS)),
        KeyCode::Right => Some(Action::Seek(SEEK_SECONDS)),
        KeyCode::Up => Some(Action::Volume(VOLUME_STEP)),
        KeyCode::Down => Some(Action::Volume(-VOLUME_STEP)),
        KeyCode::Char('m') => Some(Action::ToggleMute),
        KeyCode::Char('j') => Some(Action::CycleSubtitles),
        KeyCode::Char('i') => Some(Action::CycleLanguage),
        KeyCode::Char('o') => Some(Action::LanguageMenu),
        KeyCode::Char('C') => Some(Action::ChaptersMenu),
        KeyCode::Char('F') => Some(Action::TranscriptSearch),
        KeyCode::Char('S') => Some(Action::Summarize),
        KeyCode::Char('X') => Some(Action::ClipMark),
        KeyCode::Char('Y') => Some(Action::CopyLink),
        KeyCode::Char('M') => Some(Action::OptionsMenu),
        KeyCode::Char('T') => Some(Action::CycleVoice),
        KeyCode::Char('v') => Some(Action::CycleQuality),
        KeyCode::Char('b') => Some(Action::CycleCodec),
        KeyCode::Char('.') => Some(Action::NextTrack),
        KeyCode::Char('f') => Some(Action::ToggleFullscreen),
        KeyCode::PageDown => Some(Action::ScrollComments(3)),
        KeyCode::PageUp => Some(Action::ScrollComments(-3)),
        KeyCode::Enter => Some(Action::Enter),
        KeyCode::Char('[') => Some(Action::Chapter(-1)),
        KeyCode::Char(']') => Some(Action::Chapter(1)),
        KeyCode::Tab => Some(Action::NextFocus),
        KeyCode::Esc => Some(Action::Back),
        KeyCode::Char(',') => Some(Action::PrevTrack),
        _ => None,
    }
}

/// The related videos of a tab: move and open; the rest still drives the player.
fn related(code: KeyCode) -> Option<Action> {
    match code {
        KeyCode::Char('j') | KeyCode::Down => Some(Action::Down),
        KeyCode::Char('k') | KeyCode::Up => Some(Action::Up),
        KeyCode::Enter => Some(Action::Enter),
        KeyCode::Tab => Some(Action::NextFocus),
        KeyCode::Esc => Some(Action::ToggleFocus),
        // Not on the video, so nothing to seek: the sideways arrows go round the tabs.
        KeyCode::Left => Some(Action::PrevTab),
        KeyCode::Right => Some(Action::NextTab),
        _ => None,
    }
}

fn lists(code: KeyCode) -> Option<Action> {
    match code {
        KeyCode::Char(' ') => Some(Action::ToggleMark),
        KeyCode::Char('x') | KeyCode::Delete => Some(Action::Trash),
        KeyCode::Char('E') => Some(Action::EmptyTrash),
        KeyCode::Char('Y') => Some(Action::CopyLink),
        KeyCode::Char('p') => Some(Action::AddToList),
        KeyCode::Char('n') => Some(Action::AddEd2kLink),
        KeyCode::Char('R') => Some(Action::UpdateAmuleServers),
        KeyCode::Char('[') => Some(Action::AmuleSearchTab(-1)),
        KeyCode::Char(']') => Some(Action::AmuleSearchTab(1)),
        // The music playing behind the list.
        KeyCode::Char(';') => Some(Action::MusicPause),
        KeyCode::Char(',') => Some(Action::MusicPrev),
        KeyCode::Char('.') => Some(Action::MusicNext),
        KeyCode::Char('S') => Some(Action::MusicStop),
        KeyCode::Char('+') | KeyCode::Char('=') => Some(Action::MusicVolume(5)),
        KeyCode::Char('-') => Some(Action::MusicVolume(-5)),
        KeyCode::Char('v') => Some(Action::ToggleWatched),
        KeyCode::Char('t') => Some(Action::ToggleHomeAll),
        KeyCode::Char('o') => Some(Action::CycleSort),
        KeyCode::Char('m') => Some(Action::MoveFiles),
        KeyCode::Char('r') => Some(Action::Rename),
        KeyCode::Char('j') | KeyCode::Down => Some(Action::Down),
        KeyCode::Char('k') | KeyCode::Up => Some(Action::Up),
        KeyCode::Enter => Some(Action::Enter),
        KeyCode::Esc | KeyCode::Char('h') | KeyCode::Backspace => Some(Action::Back),
        KeyCode::Left => Some(Action::SubTab(-1)),
        KeyCode::Right => Some(Action::SubTab(1)),
        KeyCode::Char('/') => Some(Action::FocusSearch),
        KeyCode::Tab => Some(Action::ToggleFocus),
        _ => None,
    }
}

/// Sections of the help screen: title and `(keys, description)` rows.
pub fn help(lang: Lang) -> Vec<(&'static str, Vec<(String, &'static str)>)> {
    vec![
        (lang.pick("Comandos: Ctrl+y y después una tecla", "Commands: Ctrl+y, then a key"), prefix_rows(lang)),
        (lang.pick("Menú", "Menu"), rows(IN_MENU, lang)),
        (lang.pick("Listas", "Lists"), rows(IN_LISTS, lang)),
        (lang.pick("Sobre un video (lista o pestaña)", "On a video (list or tab)"), rows(ON_VIDEO, lang)),
        (lang.pick("Pestaña de video", "Video tab"), rows(IN_TAB, lang)),
        (lang.pick("Cuadro de búsqueda", "Search box"), rows(IN_SEARCH, lang)),
        ("Mouse", rows(WITH_MOUSE, lang)),
        (lang.pick("Siempre", "Always"), vec![("Ctrl+c".into(), lang.pick("salir", "quit"))]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_the_help_names_does_something() {
        let check = |context: KeyContext, chars: &str, codes: &[KeyCode]| {
            for c in chars.chars() {
                assert!(map(char(c), context).is_some(), "{c:?} {context:?}");
            }
            for code in codes {
                assert!(map(KeyEvent::new(*code, KeyModifiers::NONE), context).is_some(), "{code:?} {context:?}");
            }
        };
        use KeyCode::*;
        // Lists, and what works on a selected video.
        check(LISTS, "jkh/vto mrxlwsgGdac<>{}", &[Up, Down, Left, Right, Enter, Esc, Tab, Delete]);
        let tab = KeyContext { in_tab: true, ..LISTS };
        check(tab, " vbfmjioMT.,[]lsgGdac", &[Up, Down, Left, Right, Esc, Tab, PageUp, PageDown, Enter]);
        check(KeyContext { related: true, ..tab }, "jk", &[Up, Down, Enter, Esc, Tab]);
        check(KeyContext { typing: true, ..LISTS }, "a", &[Enter, Esc, Tab, Backspace]);
        check(KeyContext { prefix: true, ..LISTS }, "bmfnpxr/l?q0123456789", &[]);
    }

    /// A key that means one thing in a table must mean it on screen: the keys
    /// every context shares (`l`, `s`, `d`…) must not hide a list's or a tab's own.
    #[test]
    fn no_shared_key_hides_one_of_a_list_or_a_video_tab() {
        let tab = KeyContext { in_tab: true, ..LISTS };
        for c in (0x20u8..0x7f).map(char::from) {
            let code = KeyCode::Char(c);
            if let Some(own) = lists(code) {
                assert_eq!(map(char(c), LISTS), Some(own), "{c:?} in lists is hidden by a shared key");
            }
            if let Some(own) = player(code) {
                assert_eq!(map(char(c), tab), Some(own), "{c:?} in a video tab is hidden by a shared key");
            }
        }
    }

    #[test]
    fn tab_in_a_video_and_in_its_related_list_goes_on_to_the_next_place() {
        let tab = KeyContext { in_tab: true, ..LISTS };
        assert_eq!(map(key(KeyCode::Tab), tab), Some(Action::NextFocus));
        assert_eq!(map(key(KeyCode::Tab), KeyContext { related: true, ..tab }), Some(Action::NextFocus));
        // Esc from the related list is still the way back to the video.
        assert_eq!(map(key(KeyCode::Esc), KeyContext { related: true, ..tab }), Some(Action::ToggleFocus));
    }

    #[test]
    fn shift_with_the_sideways_arrows_changes_tab_also_where_they_seek() {
        let shifted = |code| KeyEvent::new(code, KeyModifiers::SHIFT);
        let tab = KeyContext { in_tab: true, ..LISTS };
        for ctx in [LISTS, tab] {
            assert_eq!(map(shifted(KeyCode::Right), ctx), Some(Action::NextTab));
            assert_eq!(map(shifted(KeyCode::Left), ctx), Some(Action::PrevTab));
        }
        assert_eq!(map(key(KeyCode::Right), tab), Some(Action::Seek(SEEK_SECONDS)));
    }

    #[test]
    fn on_the_list_below_a_video_the_sideways_arrows_change_tab_and_on_the_video_they_seek() {
        let tab = KeyContext { in_tab: true, ..LISTS };
        let below = KeyContext { related: true, ..tab };
        assert_eq!(map(key(KeyCode::Right), below), Some(Action::NextTab));
        assert_eq!(map(key(KeyCode::Left), below), Some(Action::PrevTab));
        assert_eq!(map(key(KeyCode::Right), tab), Some(Action::Seek(SEEK_SECONDS)));
        assert_eq!(map(key(KeyCode::Left), tab), Some(Action::Seek(-SEEK_SECONDS)));
    }

    #[test]
    fn the_prefix_commands_have_one_key_each_and_none_is_a_digit() {
        let mut seen = std::collections::HashSet::new();
        for (key, ..) in PREFIX {
            assert!(seen.insert(*key), "{key:?} twice in Ctrl+y commands");
            assert!(!key.is_ascii_digit(), "{key:?} is the tab number");
        }
    }

    #[test]
    fn every_menu_key_works_with_ctrl_held_or_not() {
        let waiting = KeyContext { prefix: true, ..LISTS };
        for (key, action, _) in PREFIX {
            assert_eq!(map(char(*key), waiting), Some(action.clone()), "{key}");
            assert_eq!(map(ctrl(*key), waiting), Some(action.clone()), "ctrl+{key}");
        }
    }

    #[test]
    fn ctrl_y_does_not_answer_yes() {
        let asking = KeyContext { confirm: true, ..LISTS };
        assert_eq!(map(ctrl('y'), asking), Some(Action::Confirm(false)));
        assert_eq!(map(char('y'), asking), Some(Action::Confirm(true)));
    }

    #[test]
    fn my_own_shortcuts_come_first_but_not_while_typing() {
        let keys: BTreeMap<String, String> =
            [("close_tab".into(), "x".into()), ("quit".into(), "ctrl+q".into())].into();
        assert_eq!(custom(char('x'), &keys, LISTS), Some(Action::CloseTab));
        assert_eq!(custom(ctrl('q'), &keys, LISTS), Some(Action::Quit));
        assert_eq!(custom(char('q'), &keys, LISTS), None, "without ctrl it is another key");
        assert_eq!(custom(char('x'), &keys, KeyContext { typing: true, ..LISTS }), None);
        assert_eq!(parse_key("F5"), Some((KeyCode::F(5), KeyModifiers::NONE)));
        assert_eq!(parse_key("space"), Some((KeyCode::Char(' '), KeyModifiers::NONE)));
        assert_eq!(parse_key("ctrl+"), None);
        assert_eq!(parse_key("nope"), None);
    }
    use ratatui::crossterm::event::KeyEventState;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn char(c: char) -> KeyEvent {
        key(KeyCode::Char(c))
    }

    fn ctrl(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
    }

    const LISTS: KeyContext = KeyContext {
        prefix: false,
        help: false,
        confirm: false,
        typing: false,
        in_tab: false,
        related: false,
        context_menu: false,
        splash: false,
    };
    const TYPING: KeyContext = KeyContext { typing: true, ..LISTS };
    const TAB: KeyContext = KeyContext { in_tab: true, ..LISTS };
    const PREFIXED: KeyContext = KeyContext { prefix: true, ..LISTS };
    const HELP: KeyContext = KeyContext { help: true, ..LISTS };
    const CONFIRM: KeyContext = KeyContext { confirm: true, ..LISTS };

    #[test]
    fn ctrl_y_starts_prefix_everywhere_but_dialogs() {
        for ctx in [LISTS, TYPING, TAB] {
            assert_eq!(map(ctrl('y'), ctx), Some(Action::Prefix), "{ctx:?}");
        }
        assert_eq!(map(ctrl('y'), HELP), Some(Action::ToggleHelp));
    }

    #[test]
    fn prefix_commands_come_from_the_table() {
        for (c, action, _) in PREFIX {
            assert_eq!(map(char(*c), PREFIXED).as_ref(), Some(action), "{c}");
        }
        assert_eq!(map(char('0'), PREFIXED), Some(Action::GoTab(0)));
        assert_eq!(map(char('3'), PREFIXED), Some(Action::GoTab(3)));
        assert_eq!(map(char('?'), PREFIXED), Some(Action::ToggleHelp));
    }

    #[test]
    fn the_english_help_has_no_spanish_key_names() {
        for (_, rows) in help(Lang::En) {
            for (keys, _) in rows {
                assert!(!["espacio", "clic ", "rueda"].iter().any(|w| keys.contains(w)) && keys != "clic", "{keys}");
            }
        }
    }

    #[test]
    fn unknown_key_after_prefix_cancels_it() {
        assert_eq!(map(char('z'), PREFIXED), Some(Action::CancelPrefix));
        assert_eq!(map(key(KeyCode::Esc), PREFIXED), Some(Action::CancelPrefix));
    }

    #[test]
    fn prefix_wins_over_typing() {
        assert_eq!(map(char('b'), KeyContext { typing: true, ..PREFIXED }), Some(Action::ToggleSidebar));
    }

    #[test]
    fn any_key_closes_help() {
        assert_eq!(map(char('x'), HELP), Some(Action::ToggleHelp));
        assert_eq!(map(key(KeyCode::Esc), HELP), Some(Action::ToggleHelp));
    }

    #[test]
    fn confirm_only_accepts_yes() {
        assert_eq!(map(char('s'), CONFIRM), Some(Action::Confirm(true)));
        assert_eq!(map(char('y'), CONFIRM), Some(Action::Confirm(true)));
        assert_eq!(map(char('n'), CONFIRM), Some(Action::Confirm(false)));
        assert_eq!(map(key(KeyCode::Enter), CONFIRM), Some(Action::Confirm(false)));
    }

    #[test]
    fn typing_edits_the_query() {
        assert_eq!(map(char('l'), TYPING), Some(Action::Input('l')));
        assert_eq!(map(KeyEvent::new(KeyCode::Char('A'), KeyModifiers::SHIFT), TYPING), Some(Action::Input('A')));
        assert_eq!(map(key(KeyCode::Backspace), TYPING), Some(Action::Backspace));
        assert_eq!(map(key(KeyCode::Enter), TYPING), Some(Action::Enter));
        assert_eq!(map(key(KeyCode::Esc), TYPING), Some(Action::Back));
        assert_eq!(map(key(KeyCode::Tab), TYPING), Some(Action::CycleScope));
    }

    #[test]
    fn typing_moves_the_cursor_and_deletes_under_it() {
        assert_eq!(map(key(KeyCode::Left), TYPING), Some(Action::CursorMove(-1)));
        assert_eq!(map(key(KeyCode::Right), TYPING), Some(Action::CursorMove(1)));
        assert_eq!(map(key(KeyCode::Home), TYPING), Some(Action::CursorHome));
        assert_eq!(map(key(KeyCode::End), TYPING), Some(Action::CursorEnd));
        assert_eq!(map(key(KeyCode::Delete), TYPING), Some(Action::DeleteChar));
    }

    #[test]
    fn list_navigation() {
        assert_eq!(map(char('j'), LISTS), Some(Action::Down));
        assert_eq!(map(key(KeyCode::Down), LISTS), Some(Action::Down));
        assert_eq!(map(char('k'), LISTS), Some(Action::Up));
        assert_eq!(map(key(KeyCode::Enter), LISTS), Some(Action::Enter));
        assert_eq!(map(key(KeyCode::Esc), LISTS), Some(Action::Back));
        assert_eq!(map(char('h'), LISTS), Some(Action::Back));
        assert_eq!(map(char('/'), LISTS), Some(Action::FocusSearch));
        assert_eq!(map(key(KeyCode::Tab), LISTS), Some(Action::ToggleFocus));
    }

    #[test]
    fn video_keys_work_in_lists_and_tabs() {
        for ctx in [LISTS, TAB] {
            assert_eq!(map(char('l'), ctx), Some(Action::ToggleLater));
            assert_eq!(map(char('s'), ctx), Some(Action::ToggleSubscription));
            assert_eq!(map(char('g'), ctx), Some(Action::Rate(Rating::Like)));
            assert_eq!(map(char('G'), ctx), Some(Action::Rate(Rating::Dislike)));
            assert_eq!(map(char('d'), ctx), Some(Action::Download));
            assert_eq!(map(char('a'), ctx), Some(Action::Listen));
            assert_eq!(map(char('c'), ctx), Some(Action::OpenChannel));
        }
    }

    #[test]
    fn player_controls_in_tab() {
        assert_eq!(map(char(' '), TAB), Some(Action::TogglePause));
        assert_eq!(map(key(KeyCode::Left), TAB), Some(Action::Seek(-SEEK_SECONDS)));
        assert_eq!(map(key(KeyCode::Right), TAB), Some(Action::Seek(SEEK_SECONDS)));
        assert_eq!(map(key(KeyCode::Up), TAB), Some(Action::Volume(VOLUME_STEP)));
        assert_eq!(map(key(KeyCode::Down), TAB), Some(Action::Volume(-VOLUME_STEP)));
        assert_eq!(map(char('m'), TAB), Some(Action::ToggleMute));
        assert_eq!(map(char('j'), TAB), Some(Action::CycleSubtitles));
        assert_eq!(map(char('i'), TAB), Some(Action::CycleLanguage));
        assert_eq!(map(char('o'), TAB), Some(Action::LanguageMenu));
        assert_eq!(map(char('M'), TAB), Some(Action::OptionsMenu));
        assert_eq!(map(char('T'), TAB), Some(Action::CycleVoice));
        assert_eq!(map(char('v'), TAB), Some(Action::CycleQuality));
        assert_eq!(map(char(' '), LISTS), Some(Action::ToggleMark));
        assert_eq!(map(char('x'), LISTS), Some(Action::Trash));
        assert_eq!(map(key(KeyCode::Delete), LISTS), Some(Action::Trash));
        assert_eq!(map(char('b'), TAB), Some(Action::CycleCodec));
        assert_eq!(map(char('.'), TAB), Some(Action::NextTrack));
        assert_eq!(map(char('f'), TAB), Some(Action::ToggleFullscreen));
        assert_eq!(map(key(KeyCode::Esc), TAB), Some(Action::Back));
        assert_eq!(map(char(','), TAB), Some(Action::PrevTrack));
        assert_eq!(map(char('['), TAB), Some(Action::Chapter(-1)));
        assert_eq!(map(char(']'), TAB), Some(Action::Chapter(1)));
        assert_eq!(map(key(KeyCode::Enter), TAB), Some(Action::Enter), "plays a closed video again");
    }

    #[test]
    fn plain_q_does_not_quit_but_ctrl_c_always_does() {
        assert_eq!(map(char('q'), LISTS), Some(Action::ToggleQueue), "q lines a video up, it does not quit");
        for ctx in [LISTS, TYPING, TAB, PREFIXED, HELP, CONFIRM] {
            assert_eq!(map(ctrl('c'), ctx), Some(Action::Quit), "{ctx:?}");
        }
    }

    #[test]
    fn key_releases_are_ignored() {
        // Windows reports both press and release.
        let release = KeyEvent { kind: KeyEventKind::Release, state: KeyEventState::NONE, ..ctrl('y') };
        assert_eq!(map(release, LISTS), None);
    }

    #[test]
    fn help_lists_every_prefix_command() {
        for lang in [Lang::Es, Lang::En] {
            let help = help(lang);
            let (_, commands) = &help[0];
            for (c, ..) in PREFIX {
                assert!(commands.iter().any(|(k, _)| k.split_whitespace().any(|part| part == c.to_string())), "{c} missing from help");
            }
            assert!(commands.iter().any(|(k, _)| k == "0-9"));
        }
    }

    #[test]
    fn help_is_translated() {
        assert_eq!(help(Lang::En)[0].1.iter().find(|(k, _)| k == "q").unwrap().1, "quit");
        assert_eq!(help(Lang::Es)[0].1.iter().find(|(k, _)| k == "q").unwrap().1, "salir");
        assert_eq!(rows(IN_TAB, Lang::En)[0].0, "space");
        assert_eq!(map(char('l'), PREFIXED), Some(Action::ToggleUiLang));
    }
}
