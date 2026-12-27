//! Rendering. `areas` is the single source of truth for the layout, so the
//! runtime places the embedded video exactly where `draw` leaves room for it.

use std::time::Duration;

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Flex, Layout, Margin, Position, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Clear, List, ListItem, ListState, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, Tabs,
};

use crate::app::SettingsGroup;
use crate::app::{Divider, DownloadQuality, MENU_WIDTHS, PREVIEW_WIDTHS, VideoSort,
    Confirm, ContextMenu, Focus, Hub, ListKind, Listing, Prompt, Section, Setting, State, Tab, language_label,
};
use crate::config::{IconSet, Language, donations};
use crate::doctor::{Manager, Tool};
use crate::domain::{Hit, Channel, Download, DownloadState, Live, Playlist, Size, Video, bytes_label, clock, date_labels};
use crate::i18n::Lang;
use crate::media::{LocalFile, MediaKind};
use crate::thumbs::Picture;
use crate::player::Info;
use crate::sponsorblock::Segment;
use crate::theme::{self, border, palette};
use crate::update::Install;
#[cfg(test)]
use crate::youtube::Watch;
use crate::youtube::{ChannelTab, Items, Rating, compact};
use crate::{keymap, session};

/// Columns a list keeps however wide the preview panel is asked to be.
const LIST_MIN_WIDTH: u16 = 40;
/// Video lists narrower than this show no preview panel.
const PREVIEW_MIN_WIDTH: u16 = 96;
const CHANNEL_WIDTH: usize = 20;
/// Columns of the channel lists; the @handle goes last.
const CHANNEL_NAME_WIDTH: usize = 26;
const FOLLOWERS_WIDTH: usize = 24;
/// Width of the date column: `"10/10/26 hoy   "`.
const DATE_WIDTH: usize = 14;

// Colours by role, from the selected theme.
fn fg() -> Color {
    palette().fg
}
fn muted() -> Color {
    palette().muted
}
fn highlight() -> Color {
    palette().highlight
}
fn rule() -> Color {
    palette().rule
}
fn blue() -> Color {
    palette().blue
}
fn cyan() -> Color {
    palette().cyan
}
fn magenta() -> Color {
    palette().magenta
}
fn green() -> Color {
    palette().green
}
fn orange() -> Color {
    palette().orange
}
fn yellow() -> Color {
    palette().yellow
}
fn red() -> Color {
    palette().red
}
fn teal() -> Color {
    palette().teal
}
fn purple() -> Color {
    palette().purple
}

pub struct Icons {
    /// In `Section::ALL` order.
    pub sections: [&'static str; 27],
    /// In `Setting::ALL` order.
    pub settings: [&'static str; Setting::ALL.len()],
    pub logo: &'static str,
    pub tab: &'static str,
    pub live: &'static str,
    pub upcoming: &'static str,
    pub later: &'static str,
    /// A channel I watch a lot.
    pub favorite: &'static str,
    pub subscribed: &'static str,
    pub liked: &'static str,
    pub disliked: &'static str,
    pub user: &'static str,
    pub language: &'static str,
    pub volume: &'static str,
    pub muted: &'static str,
    /// A video already watched.
    pub watched: &'static str,
}

impl Icons {
    fn section(&self, section: Section) -> &'static str {
        self.sections[Section::ALL.iter().position(|s| *s == section).unwrap_or(0)]
    }

    fn setting(&self, setting: Setting) -> &'static str {
        self.settings[Setting::ALL.iter().position(|s| *s == setting).unwrap_or(0)]
    }
}

const EMOJI: Icons = Icons {
    sections: ["🏠", "🎯", "🧭", "📺", "🕒", "📋", "📜", "📚", "⭐", "💡", "🌍", "🔎", "📡", "📚", "📼", "🎵", "🎼", "📥", "🔗", "✅", "🔎", "🖥", "🔧", "🗑", "🔧", "💜", "🚪"],
    settings: [
        "👤", "📄", "🔄", "🚪", "🌐", "💬", "📐", "🚀", "🎬", "🎧", "⏩", "🎙", "⏭", "📺", "📑", "📜", "🗣", "😀", "🎨", "🔲", "🖼", "🖱", "🎹", "🎞", "✨",
        "🌊", "💥", "📼", "🎵", "📁", "🏷", "🔀", "🧱", "🩺", "👁", "🩳", "🙈", "🤐", "🔔", "⭐", "⬆", "📦", "🤖", "⏪", "📝", "🕘", "🎞", "🔎", "🔢",
        "🗂", "🗑", "🔗", "🔌",
    ],
    logo: "❯_",
    tab: "🎬",
    live: "🔴",
    upcoming: "⏳",
    later: "🕒",
    favorite: "⭐",
    subscribed: "✓",
    liked: "👍",
    disliked: "👎",
    user: "👤",
    language: "🌐",
    volume: "🔊",
    muted: "🔇",
    watched: "👁",
};

const NERD: Icons = Icons {
    sections: [
        "\u{f015}",
        "\u{f140}",
        "\u{f14e}",
        "\u{f05c6}",
        "\u{f017}",
        "\u{f03a}",
        "\u{f1da}",
        "\u{f0cb}",
        "\u{f005}",
        "\u{f0eb}",
        "\u{f0ac}",
        "\u{f002}",
        "\u{f2ce}",
        "\u{f03a}",
        "\u{f03d}",
        "\u{f001}",
        "\u{f0ca}",
        "\u{f019}",
        "\u{f0c1}",
        "\u{f07c}",
        "\u{f002}",
        "\u{f233}",
        "\u{f013}",
        "\u{f1f8}",
        "\u{f013}",
        "\u{f004}",
        "\u{f08b}",
    ],
    settings: [
        "\u{f007}", "\u{f15b}", "\u{f021}", "\u{f08b}", "\u{f1ab}", "\u{f075}", "\u{f1de}", "\u{f135}", "\u{f008}", "\u{f025}",
        "\u{f051}", "\u{f130}", "\u{f04e}", "\u{f26c}", "\u{f2d2}", "\u{f1da}", "\u{f0ac}", "\u{f118}", "\u{f1fc}", "\u{f096}", "\u{f03e}", "\u{f245}", "\u{f11c}", "\u{f04b}", "\u{f0d0}",
        "\u{f0e7}", "\u{f0a1}", "\u{f03d}", "\u{f001}", "\u{f07b}", "\u{f02c}", "\u{f074}", "\u{f132}", "\u{f0f1}", "\u{f06e}", "\u{f10b}",
        "\u{f070}", "\u{f086}", "\u{f0f3}", "\u{f005}", "\u{f01b}", "\u{f019}", "\u{f021}", "\u{f048}", "\u{f044}", "\u{f1da}", "\u{f008}", "\u{f002}", "\u{f0cb}",
        "\u{f0db}", "\u{f1f8}", "\u{f0c1}", "\u{f011}",
    ],
    logo: "\u{f120}",
    tab: "\u{f144}",
    live: "\u{f111}",
    upcoming: "\u{f252}",
    later: "\u{f017}",
    favorite: "\u{f005}",
    subscribed: "\u{f00c}",
    liked: "\u{f164}",
    disliked: "\u{f165}",
    user: "\u{f007}",
    language: "\u{f1ab}",
    volume: "\u{f028}",
    muted: "\u{f026}",
    watched: "\u{f06e}",
};

const UNICODE: Icons = Icons {
    sections: ["⌂", "◈", "◎", "▣", "◷", "☰", "↺", "≣", "★", "✧", "✱", "⌕", "⌁", "≣", "▷", "♫", "☷", "⇩", "⇅", "✓", "⌕", "≣", "⚙", "✗", "⚙", "♥", "⏻"],
    settings: [
        "☺", "▤", "↻", "⏻", "⇄", "≡", "▦", "↯", "▶", "♪", "»", "☊", "↠", "▢", "❐", "↺", "⚑", "☻", "◐", "□", "▨", "➚", "⌘", "◆", "✦", "≈", "✸", "▷", "♫",
        "▭", "#", "⤳", "⇅", "✚", "◉", "▯", "⊘", "❝", "♪", "★", "↑", "⇩", "↻", "↶", "✎", "◔", "▶", "⌕", "#",
        "▭", "⌫", "⇅", "⏻",
    ],
    logo: "❯_",
    tab: "▶",
    live: "●",
    upcoming: "…",
    later: "◷",
    favorite: "★",
    subscribed: "✓",
    liked: "▲",
    disliked: "▼",
    user: "☺",
    language: "⇄",
    volume: "♪",
    muted: "✕",
    watched: "◉",
};

/// `icons = "off"`: no pictures at all; the few marks that carry meaning are plain ASCII.
const OFF: Icons = Icons {
    sections: [""; 27],
    settings: [""; Setting::ALL.len()],
    logo: "",
    tab: "",
    live: "LIVE",
    upcoming: "soon",
    later: "",
    favorite: "*",
    subscribed: "+",
    liked: "+",
    disliked: "-",
    user: "",
    language: "",
    volume: "vol",
    muted: "mute",
    watched: "v",
};

pub fn icons(set: IconSet) -> &'static Icons {
    match set {
        IconSet::Emoji => &EMOJI,
        IconSet::Nerd => &NERD,
        IconSet::Unicode => &UNICODE,
        IconSet::Off => &OFF,
    }
}

/// Rendering options that do not belong to the app state.
pub struct View {
    pub embedded: bool,
    /// Unix time, for "hace 3 días".
    pub now: i64,
    /// How long the current list has been loading.
    pub loading: Option<Duration>,
    /// How long the video of the active tab has been loading, until it plays.
    pub opening: Option<Duration>,
    /// The preview panel leaves room for a thumbnail (the runtime draws it).
    pub thumbnails: bool,
    /// How the selected picture is doing: a logo stands in until it is here.
    pub picture: Picture,
    /// What mpv reports about the video of the active tab.
    pub playing: Option<Info>,
}

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// `"⠹ Cargando Suscripciones… 3 s"`.
fn loading_text(title: &str, elapsed: Duration, lang: Lang) -> String {
    let frame = SPINNER[(elapsed.as_millis() / 100) as usize % SPINNER.len()];
    format!("{frame} {} {title}… {} s", lang.pick("Cargando", "Loading"), elapsed.as_secs())
}

/// A block bouncing inside `width` cells: progress without a known total.
fn bouncing_bar(width: usize, elapsed: Duration) -> String {
    let block = 6.min(width);
    let span = width - block;
    let step = (elapsed.as_millis() / 60) as usize % (2 * span.max(1));
    let left = if step <= span { step } else { 2 * span - step };
    format!("{}{}{}", "░".repeat(left), "█".repeat(block), "░".repeat(span - left))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Areas {
    /// The music player, under the list, while music plays behind it.
    pub player: Option<Rect>,
    pub sidebar: Option<Rect>,
    pub tabs: Rect,
    pub content: Rect,
    pub status: Rect,
    /// Keys that work right now, with what they do.
    pub hints: Rect,
}

pub fn areas(area: Rect, menu_width: u16, tab_bar: bool) -> Areas {
    let [body, status, hints] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(1), Constraint::Length(1)]).areas(area);
    let [side, main] = Layout::horizontal([Constraint::Length(menu_width), Constraint::Fill(1)]).areas(body);
    // The side menu lists the tabs; the bar is for when it is hidden (or asked for).
    let bar = u16::from(tab_bar);
    let [tabs, content] = Layout::vertical([Constraint::Length(bar), Constraint::Fill(1)]).areas(main);
    Areas { player: None, sidebar: (menu_width > 0).then_some(side), tabs, content, status, hints }
}

/// [`areas`], with a line taken from the content for the sub-tabs when they show.
fn layout(state: &State, screen: Rect) -> (Areas, Option<Rect>) {
    let mut areas = areas(screen, state.menu_width(), state.tab_bar());
    let mut bar = None;
    if bar_hub(state).is_some() {
        let [top, content] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(areas.content);
        areas.content = content;
        bar = Some(top);
    }
    // Music playing behind the list: its player under it, when there is room for both.
    if state.music_panel() && areas.content.height >= PLAYER_HEIGHT + 8 {
        let [content, player] =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(PLAYER_HEIGHT)]).areas(areas.content);
        areas.content = content;
        areas.player = Some(player);
    }
    (areas, bar)
}

/// Rows of the music player: its border, the title, three of bars, the progress and the buttons.
const PLAYER_HEIGHT: u16 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicButton {
    Prev,
    Pause,
    Next,
    Stop,
    VolumeDown,
    VolumeUp,
}

/// The buttons of the player's last line: where each is and what it does.
fn music_buttons(line: Rect, paused: bool) -> Vec<(Rect, MusicButton, &'static str)> {
    let all = [
        (MusicButton::Prev, "◀◀"),
        (MusicButton::Pause, if paused { "▶ " } else { "▮▮" }),
        (MusicButton::Next, "▶▶"),
        (MusicButton::Stop, "■ "),
        (MusicButton::VolumeDown, "− "),
        (MusicButton::VolumeUp, "+ "),
    ];
    all.iter()
        .enumerate()
        .map(|(i, (button, glyph))| {
            let gap = if i >= 4 { 3 } else { 0 };
            (Rect { x: line.x + 1 + i as u16 * 5 + gap, width: 4, height: 1, ..line }, *button, *glyph)
        })
        .filter(|(rect, ..)| rect.right() <= line.right())
        .collect()
}

/// The music player under the list: the song, the bars of its spectrum, how far it is and the buttons.
fn draw_player(frame: &mut Frame, state: &State, area: Rect) {
    let lang = state.lang();
    let info = state.music_info.clone().unwrap_or_default();
    let block = panel(lang.pick(" Reproductor ", " Player "), blue());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height < 6 || inner.width < 24 {
        return;
    }
    let row = |n: u16| Rect { y: inner.y + n, height: 1, ..inner };
    let song = if state.now.is_empty() { lang.pick("…", "…").to_owned() } else { state.now.clone() };
    let line = Line::from(vec![
        Span::styled(if info.paused { "⏸ " } else { "♪ " }, Style::new().fg(magenta()).bold()),
        Span::styled(truncate(&song, usize::from(inner.width).saturating_sub(3)), Style::new().fg(fg()).bold()),
    ]);
    frame.render_widget(Paragraph::new(line), row(0));
    // The bars: three rows of eighths, green at the bottom to red at the top.
    let bars = Rect { y: inner.y + 1, height: 3, ..inner };
    let columns = usize::from(bars.width) / 2;
    if state.vis.is_empty() || columns == 0 {
        let note = lang.pick("analizando el audio (hace falta ffmpeg)…", "analysing the audio (needs ffmpeg)…");
        let middle = Rect { y: bars.y + 1, height: 1, ..bars };
        frame.render_widget(Paragraph::new(note).fg(muted()).alignment(Alignment::Center), middle);
    } else {
        const EIGHTHS: [&str; 9] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
        let colors = [red(), yellow(), green()];
        for column in 0..columns {
            let value = state.vis[column * state.vis.len() / columns].clamp(0.0, 1.0);
            let level = (value * 24.0).round() as usize;
            for (line, color) in colors.iter().enumerate() {
                let from_bottom = 2 - line;
                let fill = level.saturating_sub(from_bottom * 8).min(8);
                let x = bars.x + (column * 2) as u16;
                frame.buffer_mut().set_string(x, bars.y + line as u16, EIGHTHS[fill], Style::new().fg(*color));
            }
        }
    }
    // Progress: where it is, the bar, how long it is, and the volume.
    let (position, duration) = (info.position.unwrap_or(0.0), info.duration.unwrap_or(0.0));
    let progress = row(4);
    let volume = format!(" vol {:>3}%", info.volume.unwrap_or(100.0).round() as i64);
    let mut spans = vec![Span::styled(format!(" {} ", clock(position as u32)), muted())];
    if let Some((bar, _)) = music_progress(progress, &info) {
        let filled = ((position / duration.max(1.0)) * f64::from(bar.width)).round() as usize;
        let filled = filled.min(usize::from(bar.width));
        spans.push(Span::styled("━".repeat(filled), Style::new().fg(blue())));
        spans.push(Span::styled("─".repeat(usize::from(bar.width) - filled), Style::new().fg(muted())));
        spans.push(Span::styled(format!(" {} ", clock(duration as u32)), muted()));
    }
    spans.push(Span::styled(volume, Style::new().fg(if info.muted { red() } else { cyan() })));
    frame.render_widget(Paragraph::new(Line::from(spans)), progress);
    // The buttons.
    for (rect, button, glyph) in music_buttons(row(5), info.paused) {
        let style = match button {
            MusicButton::Pause => Style::new().fg(fg()).bg(highlight()).bold(),
            _ => Style::new().fg(blue()).bg(highlight()),
        };
        frame.render_widget(Paragraph::new(format!(" {glyph} ")).style(style), rect);
    }
    let keys = lang.pick(
        "  ; pausa · , anterior · . siguiente · S parar · + − volumen",
        "  ; pause · , previous · . next · S stop · + − volume",
    );
    let used = music_buttons(row(5), info.paused).last().map_or(0, |(r, ..)| r.right() - inner.x);
    if inner.width > used + 8 {
        frame.render_widget(
            Paragraph::new(truncate(keys, usize::from(inner.width - used))).fg(muted()),
            Rect { x: inner.x + used, width: inner.width - used, ..row(5) },
        );
    }
}

/// The progress line's bar: where it is, and the seconds the song lasts.
fn music_progress(line: Rect, info: &Info) -> Option<(Rect, f64)> {
    info.position?;
    let duration = info.duration.filter(|d| *d > 0.0)?;
    let clock_width = clock(duration as u32).len() as u16;
    let before = 1 + clock_width + 1;
    let after = 1 + clock_width + 1 + 9;
    let width = line.width.checked_sub(before + after).filter(|w| *w >= 4)?;
    Some((Rect { x: line.x + before, width, height: 1, ..line }, duration))
}

/// The menu entry whose sub-tabs the bar shows: the open one over a list, and
/// inside a tab the one the menu points at, so the way to the others stays in sight.
fn bar_hub(state: &State) -> Option<Hub> {
    match state.sub_tab() {
        Some(section) => section.hub(),
        None if state.active > 0 => Section::ALL[state.menu].hub(),
        None => None,
    }
}

/// The sub-tabs of the open menu entry: each with its section and its text.
fn sub_tabs(state: &State) -> Vec<(Section, String)> {
    let Some(hub) = bar_hub(state) else { return Vec::new() };
    let icons = icons(state.config.ui.icons);
    hub.sections()
        .iter()
        .map(|s| (*s, format!(" {} {}{} ", icons.section(*s), s.label(state.lang()), badge(state, *s))))
        .collect()
}

/// The tabs open, after the sub-tabs on the same bar: their number (as `Ctrl+y 1…`
/// takes them) and the text of each. The music behind the list is not one.
fn bar_tabs(state: &State) -> Vec<(usize, String)> {
    // The bar of tabs on top, when it shows, already lists them.
    if state.tab_bar() {
        return Vec::new();
    }
    let icons = icons(state.config.ui.icons);
    state
        .tabs
        .iter()
        .enumerate()
        .filter(|(_, t)| Some(t.id) != state.music)
        .map(|(i, t)| (i + 1, format!(" {} {} {} ", i + 1, tab_icon(icons, t), truncate(&t.playback.title, 16))))
        .collect()
}

/// Between the sub-tabs and the tabs open.
const BAR_DIVIDER: &str = "│ ";

fn draw_sub_tabs(frame: &mut Frame, state: &State, area: Rect) {
    let mut spans = Vec::new();
    for (section, text) in sub_tabs(state) {
        // The open one is a solid button; the others sit on a soft background.
        let style = if state.sub_tab() == Some(section) {
            Style::new().fg(palette().background.unwrap_or(Color::Black)).bg(magenta()).bold()
        } else {
            Style::new().fg(fg()).bg(highlight())
        };
        spans.push(Span::styled(text, style));
        spans.push(Span::raw(" "));
    }
    let open = bar_tabs(state);
    if !open.is_empty() {
        spans.push(Span::styled(BAR_DIVIDER, Style::new().fg(muted())));
        for (n, text) in open {
            let style = if n == state.active {
                Style::new().fg(palette().background.unwrap_or(Color::Black)).bg(magenta()).bold()
            } else {
                Style::new().fg(blue()).bg(highlight())
            };
            spans.push(Span::styled(text, style));
            spans.push(Span::raw(" "));
        }
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

/// What is under the mouse pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spot {
    /// A section of the menu, in `Section::ALL` order.
    Section(usize),
    /// A tab, in the menu or the tab bar; 0 is Inicio.
    Tab(usize),
    /// A row of the current list.
    Row(usize),
    /// A little tab of the searches of P2P.
    SearchTab(usize),
    /// The picture of the active video tab.
    Video,
    /// A second on the progress bar.
    Progress(u32),
    /// A button of the music player under the list.
    Music(MusicButton),
    /// A second on the music player's progress bar.
    MusicSeek(u32),
    /// A line of the right-click menu.
    MenuItem(usize),
    /// A border between panels, to drag.
    Divider(Divider),
}

/// What is at cell (`x`, `y`), laid out as [`draw`] does it.
pub fn spot(state: &State, playing: Option<&Info>, screen: Rect, x: u16, y: u16) -> Option<Spot> {
    let at = Position::new(x, y);
    if state.splash || state.help || state.confirm.is_some() {
        return None;
    }
    if let Some(menu) = &state.context {
        let inner = Block::bordered().inner(context_area(menu, screen));
        return inner.contains(at).then(|| Spot::MenuItem(usize::from(y - inner.y)));
    }
    if state.fullscreen {
        return Some(Spot::Video);
    }
    let (areas, bar) = layout(state, screen);
    if bar.is_some_and(|bar| bar.contains(at)) {
        let mut start = areas.content.x;
        for (section, text) in sub_tabs(state) {
            let end = start + Span::raw(text.as_str()).width() as u16;
            if x < end {
                return (x >= start).then_some(Spot::Section(section.index()));
            }
            start = end + 1;
        }
        let divider = Span::raw(BAR_DIVIDER).width() as u16;
        if !bar_tabs(state).is_empty() {
            start += divider;
        }
        for (n, text) in bar_tabs(state) {
            let end = start + Span::raw(text.as_str()).width() as u16;
            if x < end {
                return (x >= start).then_some(Spot::Tab(n));
            }
            start = end + 1;
        }
        return None;
    }
    // The two cells of a border: the edge of each panel.
    if let Some(side) = areas.sidebar
        && (side.y..side.bottom()).contains(&y)
        && (x == side.right() - 1 || x == side.right())
    {
        return Some(Spot::Divider(Divider::Menu));
    }
    if let Some((_, preview)) = preview_area(state, screen)
        && (preview.y..preview.bottom()).contains(&y)
        && (x == preview.x || x + 1 == preview.x)
    {
        return Some(Spot::Divider(Divider::Preview));
    }
    if let Some(side) = areas.sidebar.filter(|a| a.contains(at)) {
        let inner = Block::bordered().inner(side);
        let line = usize::from(y.checked_sub(inner.y)?);
        return sidebar_items(state, icons(state.config.ui.icons)).get(line)?.1;
    }
    if let Some(player) = areas.player.filter(|p| p.contains(at)) {
        let inner = Block::bordered().inner(player);
        let paused = state.music_info.as_ref().is_some_and(|i| i.paused);
        let buttons = Rect { y: inner.y + 5, height: 1, ..inner };
        if let Some((_, button, _)) = music_buttons(buttons, paused).into_iter().find(|(r, ..)| r.contains(at)) {
            return Some(Spot::Music(button));
        }
        let line = Rect { y: inner.y + 4, height: 1, ..inner };
        if let Some(info) = &state.music_info
            && let Some((bar, duration)) = music_progress(line, info)
            && bar.contains(at)
        {
            let fraction = (f64::from(x - bar.x) + 0.5) / f64::from(bar.width);
            return Some(Spot::MusicSeek((fraction * duration) as u32));
        }
        return None;
    }
    if areas.tabs.contains(at) {
        // Tabs draws ` title ` and a one-cell divider after each.
        let mut start = areas.tabs.x;
        for (i, title) in tab_titles(state, icons(state.config.ui.icons)).iter().enumerate() {
            let end = start + Span::raw(title.as_str()).width() as u16 + 2;
            if x < end {
                return (x >= start).then_some(Spot::Tab(i));
            }
            start = end + 1;
        }
        return None;
    }
    if !areas.content.contains(at) {
        return None;
    }
    if let Some(tab) = state.active_tab() {
        if let Some((bar, duration)) = playing.and_then(|info| progress_bar(info, areas.content))
            && bar.contains(at)
        {
            let fraction = (f64::from(x - bar.x) + 0.5) / f64::from(bar.width);
            return Some(Spot::Progress((fraction * duration) as u32));
        }
        if state.details_shown(tab) {
            // The video is elsewhere (or not shown): here are its details and the related list.
            state.related_shown()?;
            let list = Block::bordered().inner(watch_layout(Block::bordered().inner(areas.content)).related);
            return list_row(list, tab.related, tab.related_videos().len(), at);
        }
        let inner = Block::bordered().inner(areas.content);
        return (!tab.playback.audio_only && inner.contains(at)).then_some(Spot::Video);
    }
    if state.prompt == Some(Prompt::CookiesFile) {
        return None;
    }
    let listing = state.listing()?;
    let (_, rest) = split_prompt(state, areas.content);
    if matches!(listing.items, Items::AmuleSearch(_))
        && let Some(strip) = search_strip(rest)
    {
        if y == strip.y {
            let mut start = strip.x + 1;
            for (i, label) in search_tab_labels(state).iter().enumerate() {
                let end = start + Span::raw(label.as_str()).width() as u16;
                if x < end {
                    return (x >= start).then_some(Spot::SearchTab(i));
                }
                start = end + 1;
            }
            return None;
        }
        let list = Rect::new(rest.x, rest.y + 1, rest.width, rest.height - 1);
        return list_row(Block::bordered().inner(list), listing.selected, listing.items.len(), at);
    }
    let list = match listing.items {
        Items::Videos(_) | Items::Channels(_) | Items::Results(_) | Items::Playlists(_) => {
            split_preview(state, rest).0
        }
        Items::About | Items::System => return None,
        _ => rest,
    };
    list_row(Block::bordered().inner(list), listing.selected, listing.items.len(), at)
}

/// The page area of a list and its preview panel, when the list has one.
fn preview_area(state: &State, screen: Rect) -> Option<(Rect, Rect)> {
    if state.active_tab().is_some() || state.prompt == Some(Prompt::CookiesFile) {
        return None;
    }
    let listing = state.listing()?;
    if !matches!(listing.items, Items::Videos(_) | Items::Channels(_) | Items::Results(_) | Items::Playlists(_)) {
        return None;
    }
    let (_, rest) = split_prompt(state, layout(state, screen).0.content);
    Some((rest, split_preview(state, rest).1?))
}

/// How wide a panel gets when its `divider` is dragged to column `x`.
pub fn drag_width(state: &State, screen: Rect, divider: Divider, x: u16) -> Option<u16> {
    match divider {
        Divider::Menu => {
            let side = areas(screen, state.menu_width(), state.tab_bar()).sidebar?;
            Some((x + 1).saturating_sub(side.x).clamp(*MENU_WIDTHS.start(), *MENU_WIDTHS.end()))
        }
        Divider::Preview => {
            let (page, _) = preview_area(state, screen)?;
            Some(page.right().saturating_sub(x).clamp(*PREVIEW_WIDTHS.start(), *PREVIEW_WIDTHS.end()))
        }
    }
}

/// The row of a list (drawn in `inner`, `selected` of `len`) at `at`.
fn list_row(inner: Rect, selected: usize, len: usize, at: Position) -> Option<Spot> {
    if !inner.contains(at) || inner.height == 0 {
        return None;
    }
    // A list drawn from offset 0 scrolls just enough to show the selection last.
    let offset = selected.saturating_sub(usize::from(inner.height) - 1);
    let row = offset + usize::from(at.y - inner.y);
    (row < len).then_some(Spot::Row(row))
}

/// The cells the embedded video may cover: the active video tab, unless a
/// dialog is open (kitty draws images above text, it would hide the dialog).
pub fn video_area(state: &State, area: Rect) -> Option<Rect> {
    if state.splash || state.help || state.confirm.is_some() {
        return None;
    }
    state.active_tab().filter(|t| !t.playback.audio_only)?;
    let cells = if state.fullscreen { area } else { Block::bordered().inner(layout(state, area).0.content) };
    under_context_menu(state, area, cells)
}

/// `cells`, unless the right-click menu falls on them (an image would hide it).
fn under_context_menu(state: &State, screen: Rect, cells: Rect) -> Option<Rect> {
    let covered = state.context.as_ref().is_some_and(|menu| context_area(menu, screen).intersects(cells));
    (!covered).then_some(cells)
}

/// Where the right-click menu is drawn: at the pointer, inside the screen.
pub fn context_area(menu: &ContextMenu, screen: Rect) -> Rect {
    let widest = menu.items.iter().map(|i| Span::raw(i.label.as_ref()).width() + Span::raw(i.key).width()).max();
    let width = (widest.unwrap_or(0) as u16 + 7).min(screen.width);
    let height = (menu.items.len() as u16 + 2).min(screen.height);
    // One row below the pointer, so what was clicked stays in sight.
    let (x, y) = menu.at;
    Rect {
        x: x.min(screen.right().saturating_sub(width)),
        y: (y + 1).min(screen.bottom().saturating_sub(height)),
        width,
        height,
    }
}

/// Scripts whose letters join into clusters that terminals measure their own
/// way (kitty draws `हि` in one cell, the width tables say two): the picture
/// and the columns drift apart and leave pieces of text behind.
fn joins_unreliably(c: char) -> bool {
    matches!(c, '\u{0900}'..='\u{0DFF}' | '\u{1000}'..='\u{109F}' | '\u{1780}'..='\u{17FF}')
}

/// Keeps only the base letter of such clusters, so what is drawn takes the
/// cells ratatui counted. Applied to the finished screen, before it is sent.
pub fn terminal_safe(buffer: &mut ratatui::buffer::Buffer) {
    for cell in &mut buffer.content {
        let symbol = cell.symbol();
        if symbol.chars().nth(1).is_some()
            && let Some(base) = symbol.chars().next().filter(|c| joins_unreliably(*c))
        {
            cell.set_char(base);
        }
    }
}

pub fn draw(frame: &mut Frame, state: &State, view: &View) {
    theme::select(state.config.ui.theme, state.config.ui.border);
    if let Some(background) = palette().background {
        frame.render_widget(Block::new().style(Style::new().bg(background).fg(fg())), frame.area());
    }
    let icons = icons(state.config.ui.icons);
    let lang = state.lang();
    if state.splash {
        draw_splash(frame, lang);
        return;
    }
    if state.fullscreen {
        // Nothing but the video (embedded) or a hint (window mode).
        if !view.embedded {
            let note = lang.pick(
                "Pantalla completa en la ventana de mpv · f o Esc para salir",
                "Fullscreen in the mpv window · f or Esc to leave",
            );
            frame.render_widget(Paragraph::new(note).fg(muted()).alignment(Alignment::Center), frame.area());
        }
        if state.help {
            draw_help(frame, lang);
        }
        return;
    }
    let (areas, bar) = layout(state, frame.area());
    if let Some(bar) = bar {
        draw_sub_tabs(frame, state, bar);
    }
    if let Some(side) = areas.sidebar {
        draw_sidebar(frame, state, icons, side);
    }
    if !areas.tabs.is_empty() {
        draw_tabs(frame, state, icons, areas.tabs);
    }
    if let Some(player) = areas.player {
        draw_player(frame, state, player);
    }
    match state.active_tab() {
        None => draw_inicio(frame, state, icons, view, areas.content),
        Some(tab) => {
            let playback = &tab.playback;
            let title = Line::from(vec![
                Span::raw(format!(" {} ", tab_icon(icons, tab))),
                Span::styled(playback.title.clone(), Style::new().fg(fg()).bold()),
                Span::styled(format!(" · {} ", playback.subtitle), magenta()),
            ]);
            let body = if state.details_shown(tab) {
                Paragraph::default() // the details, drawn below
            } else if playback.audio_only {
                let songs = playback.queue.len();
                Paragraph::new(vec![
                    Line::from(""),
                    Line::from(format!("{}  {}", icons.section(Section::MiMusica), playback.title)).fg(fg()).bold(),
                    Line::from(playback.subtitle.clone()).fg(magenta()),
                    Line::from(""),
                    Line::from(format!(
                        "{songs} {}",
                        lang.pick(
                            "canciones en la cola · . siguiente · , anterior",
                            "songs queued · . next · , previous"
                        )
                    ))
                    .fg(muted()),
                ])
                .alignment(Alignment::Center)
            } else if let Some(elapsed) = view.opening {
                // In embedded mode the first video frame covers it.
                Paragraph::new(vec![
                    Line::from(""),
                    Line::from(loading_text(lang.pick("el video", "the video"), elapsed, lang)).fg(yellow()),
                    Line::from(bouncing_bar(30, elapsed)).fg(blue()),
                ])
                .alignment(Alignment::Center)
            } else if view.embedded {
                Paragraph::default() // the video
            } else {
                Paragraph::new(lang.pick("Se reproduce en una ventana de mpv", "Playing in an mpv window")).fg(muted())
            };
            let on_related = state.related_shown().is_some_and(|t| t.on_related);
            let mut block = panel(title, if on_related { muted() } else { blue() });
            if let Some(info) = &view.playing {
                block = block.title_top(Line::from(playing_label(info, icons, dubbed_wanted(state), tab.voice, lang)).fg(cyan()).right_aligned());
                if let Some(progress) = progress_line(info, &tab.segments, areas.content.width) {
                    block = block.title_bottom(progress);
                }
            }
            frame.render_widget(body.block(block), areas.content);
            if state.details_shown(tab) {
                draw_watch(frame, state, icons, view, tab, Block::bordered().inner(areas.content));
            }
        }
    }
    draw_status(frame, state, icons, view, areas.status);
    draw_hints(frame, &hints(state), areas.hints);
    if state.help {
        draw_help(frame, lang);
    }
    if let Some(confirm) = &state.confirm {
        draw_confirm(frame, state, confirm, lang);
    }
    if let Some(menu) = &state.context {
        draw_context_menu(frame, menu, lang);
    }
}

/// Cells of a video tab whose video plays in its own window.
struct WatchLayout {
    thumbnail: Rect,
    details: Rect,
    related: Rect,
    /// Beside "Up next", when there is room.
    comments: Option<Rect>,
}

/// Columns of the thumbnail on a video tab.
const WATCH_THUMBNAIL_WIDTH: u16 = 36;
/// Narrower than this, a video tab shows no comments.
const COMMENTS_MIN_WIDTH: u16 = 100;

fn watch_layout(inner: Rect) -> WatchLayout {
    let width = WATCH_THUMBNAIL_WIDTH.min(inner.width / 3);
    let rows = (u32::from(width) * 9 / 32) as u16;
    let [card, _, below] =
        Layout::vertical([Constraint::Length(rows.max(7)), Constraint::Length(1), Constraint::Fill(1)]).areas(inner);
    let [thumbnail, _, details] =
        Layout::horizontal([Constraint::Length(width), Constraint::Length(2), Constraint::Fill(1)]).areas(card);
    let (related, comments) = if below.width >= COMMENTS_MIN_WIDTH {
        // "Up next" a little wider: its rows carry date, channel, title and length.
        let [related, comments] = Layout::horizontal([Constraint::Fill(11), Constraint::Fill(9)]).areas(below);
        (related, Some(comments))
    } else {
        (below, None)
    };
    WatchLayout { thumbnail: Rect { height: rows.min(card.height), ..thumbnail }, details, related, comments }
}

/// A solid label on the part of the screen the keys act on.
fn focus_label(text: &str) -> Span<'static> {
    let style = Style::new().fg(palette().background.unwrap_or(Color::Black)).bg(magenta()).bold();
    Span::styled(text.to_owned(), style)
}

/// The video plays in its own window: the tab shows its details and what to watch next.
fn draw_watch(frame: &mut Frame, state: &State, icons: &Icons, view: &View, tab: &Tab, inner: Rect) {
    let lang = state.lang();
    let Some(video) = &tab.playback.video else { return };
    let layout = watch_layout(inner);
    let details = if view.thumbnails {
        draw_placeholder(frame, view, layout.thumbnail, lang, lang.pick("sin imagen", "no picture"));
        layout.details
    } else {
        Rect { x: inner.x, width: inner.width, ..layout.details }
    };
    let watch = tab.watch.as_ref();
    let mut channel = vec![Span::styled(video.channel.as_str(), magenta())];
    if let Some(subscribers) = watch.and_then(|w| w.subscribers.as_deref()) {
        channel.push(Span::styled(format!(" · {subscribers} {}", lang.pick("suscriptores", "subscribers")), muted()));
    }
    if video.channel_id.as_ref().is_some_and(|c| state.subs.contains(c)) {
        channel.push(Span::styled(format!("  {} {}", icons.subscribed, lang.pick("Suscripto", "Subscribed")), green()));
    }
    let mut numbers = Vec::new();
    if let Some(views) = watch.and_then(|w| w.views).or(video.views) {
        numbers.push(format!("{} {}", compact(views), lang.pick("vistas", "views")));
    }
    if let Some(likes) = watch.and_then(|w| w.likes) {
        numbers.push(format!("👍 {}", compact(likes)));
    }
    let mut when = vec![length_label(state, video)];
    let published = match watch.and_then(|w| w.published.map(|ts| (ts, w.date_exact))) {
        Some(known) => Some(known),
        None => video.published.map(|ts| (ts, video.exact)),
    };
    if let Some((ts, exact)) = published {
        when.push(when_label(ts, exact, view.now, lang));
    }
    let mut lines = vec![Line::from(video.title.as_str()).fg(fg()).bold(), Line::from(""), Line::from(channel)];
    if state.related_shown().is_some_and(|t| !t.on_related) {
        let keys = lang.pick("  Tab: ir a los recomendados", "  Tab: go to Up next");
        let label = lang.pick(" ▶ Estás en el video ", " ▶ You are on the video ");
        lines[1] = Line::from(vec![focus_label(label), Span::styled(keys, muted())]);
    }
    for row in [numbers, when] {
        let row: Vec<String> = row.into_iter().filter(|p| !p.is_empty()).collect();
        if !row.is_empty() {
            lines.push(Line::from(row.join(" · ")).fg(muted()));
        }
    }
    if state.later.iter().any(|l| l.id == video.id) {
        lines.push(Line::from(format!("{} {}", icons.later, lang.pick("En Ver después", "In Watch later"))).fg(cyan()));
    }
    lines.extend(rating_line(state, icons, &video.id));
    lines.extend(size_line(state, video));
    if tab.playback.audio_only {
        let note = lang.pick("🎧 Solo audio · a vuelve al video", "🎧 Sound only · a brings the video back");
        lines.push(Line::from(note).fg(teal()));
    }
    if tab.playback_failed {
        let note = if state.key_context().related {
            lang.pick("Falló la reproducción · Espacio para reintentar", "Playback failed · Space to retry")
        } else {
            lang.pick("Falló la reproducción · Enter para reintentar", "Playback failed · Enter to retry")
        };
        lines.push(Line::from(note).fg(yellow()));
    } else if tab.ended {
        let note = lang.pick("⏹ Video cerrado · Enter lo vuelve a ver", "⏹ Video closed · Enter plays it again");
        lines.push(Line::from(note).fg(yellow()));
    }
    if let Some(elapsed) = view.opening {
        lines.push(Line::from(loading_text(lang.pick("el video", "the video"), elapsed, lang)).fg(yellow()));
    }
    frame.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: true }), details);

    let below = layout.comments.map_or(layout.related, |c| layout.related.union(c));
    match (state.config.ui.hide_related, state.config.ui.comments_hidden()) {
        (true, true) => return draw_description(frame, tab, lang, below),
        (true, false) => return draw_comments(frame, tab, lang, below),
        _ => {}
    }
    let related = tab.related_videos();
    let focused = tab.on_related && !related.is_empty();
    let next = lang.pick("A continuación", "Up next");
    let title = match watch {
        None => Line::from(format!(" {} ", lang.pick("Buscando videos relacionados…", "Looking for related videos…"))),
        Some(_) if related.is_empty() => {
            Line::from(format!(" {} ", lang.pick("Sin videos relacionados", "No related videos")))
        }
        Some(_) if focused => Line::from(vec![
            focus_label(&format!(" ▶ {next} · {} ", related.len())),
            Span::styled(lang.pick(" Tab: volver al video ", " Tab: back to the video "), muted()),
        ]),
        Some(_) => Line::from(format!(" {next} · {} · Tab ", related.len())),
    };
    let highlight = if focused { Style::new().bg(highlight()).add_modifier(Modifier::BOLD) } else { Style::new() };
    let list = List::new(related.iter().map(|v| video_row(state, icons, view, v)))
        .block(panel(title, if focused { magenta() } else { muted() }))
        .highlight_symbol(if focused { "▌" } else { " " })
        .highlight_style(highlight);
    let selected = (!related.is_empty()).then_some(tab.related);
    let comments = layout.comments.filter(|_| !state.config.ui.comments_hidden());
    let area = if comments.is_some() { layout.related } else { below };
    frame.render_stateful_widget(list, area, &mut ListState::default().with_selected(selected));
    if let Some(area) = comments {
        draw_comments(frame, tab, lang, area);
    }
}

/// What the author wrote, from the line scrolled to (PgUp / PgDn).
fn draw_description(frame: &mut Frame, tab: &Tab, lang: Lang, area: Rect) {
    let description = tab.watch.as_ref().and_then(|w| w.description.as_deref());
    let title = match (&tab.watch, description) {
        (None, _) => lang.pick(" Buscando la descripción… ", " Looking for the description… "),
        (_, None) => lang.pick(" Sin descripción ", " No description "),
        _ => lang.pick(" Descripción · PgUp PgDn ", " Description · PgUp PgDn "),
    };
    let lines: Vec<Line> = (description.into_iter().flat_map(str::lines))
        .skip(tab.comments_from)
        .map(|l| Line::from(l.to_owned()).fg(fg()))
        .collect();
    let text = Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }).block(panel(title, muted()));
    frame.render_widget(text, area);
}

/// The video's top comments, from the one scrolled to (PgUp / PgDn).
fn draw_comments(frame: &mut Frame, tab: &Tab, lang: Lang, area: Rect) {
    let title = match &tab.comments {
        None if tab.watch.is_none() || tab.watch.as_ref().is_some_and(|w| w.comments_token.is_some()) => {
            format!(" {} ", lang.pick("Buscando comentarios…", "Looking for comments…"))
        }
        None => format!(" {} ", lang.pick("Comentarios desactivados", "Comments are off")),
        Some(c) if c.is_empty() => format!(" {} ", lang.pick("Sin comentarios", "No comments")),
        Some(c) => format!(
            " {} {}/{} · PgUp PgDn ",
            lang.pick("Comentarios", "Comments"),
            (tab.comments_from + 1).min(c.len()),
            c.len()
        ),
    };
    let mut lines = Vec::new();
    for comment in tab.comments.iter().flatten().skip(tab.comments_from) {
        let mut head = vec![Span::styled(comment.author.clone(), Style::new().fg(magenta()).bold())];
        if let Some(likes) = &comment.likes {
            head.push(Span::styled(format!("  👍 {likes}"), muted()));
        }
        if let Some(published) = &comment.published {
            head.push(Span::styled(format!("  {published}"), muted()));
        }
        lines.push(Line::from(head));
        lines.extend(comment.text.lines().map(|l| Line::from(l.to_owned()).fg(fg())));
        lines.push(Line::from(""));
    }
    let comments = Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: true }).block(panel(title, muted()));
    frame.render_widget(comments, area);
}

fn tab_icon<'a>(icons: &'a Icons, tab: &Tab) -> &'a str {
    if tab.playback.audio_only { icons.section(Section::MiMusica) } else { icons.tab }
}

/// The dubbing language the player is asked for, in dubbed mode.
fn dubbed_wanted(state: &State) -> Option<&str> {
    let player = &state.config.player;
    (player.language == Language::Dubbed).then_some(player.sub_lang.as_str())
}

/// `" 🔊 85 %  720p  H.264  ES "`: what the video keys change, as it is now.
/// In dubbed mode, says when YouTube has no dub in `wanted` and the original plays.
fn playing_label(info: &Info, icons: &Icons, wanted: Option<&str>, voice: Option<&str>, lang: Lang) -> String {
    let mut parts = Vec::new();
    if let Some(title) = info.chapter_title() {
        parts.push(format!("§ {}", truncate(title, 32)));
    }
    if let Some(volume) = info.volume {
        let icon = if info.muted { icons.muted } else { icons.volume };
        parts.push(format!("{icon} {volume:.0} %"));
    }
    if let Some(height) = info.height {
        parts.push(format!("{height}p"));
    }
    if let Some(codec) = &info.codec {
        parts.push(match codec.as_str() {
            "h264" => "H.264".into(),
            "hevc" => "H.265".into(),
            other => other.to_uppercase(),
        });
    }
    if let Some(audio) = &info.audio_lang {
        parts.push(match wanted.filter(|w| !crate::config::same_language(audio, w)) {
            Some(w) => format!("{} · {} {w}", audio.to_uppercase(), lang.pick("sin doblaje en", "no dub in")),
            None => audio.to_uppercase(),
        });
    }
    if let Some(voice) = voice {
        parts.push(format!("🗣 {}", voice.to_uppercase()));
    }
    if parts.is_empty() { String::new() } else { format!(" {} ", parts.join("  ")) }
}

/// Where the progress bar sits in the bottom border of the video tab:
/// the cells of the bar itself and the seconds it spans.
pub fn progress_bar(info: &Info, content: Rect) -> Option<(Rect, f64)> {
    info.position?;
    let duration = info.duration.filter(|d| *d > 0.0)?;
    let clock_width = clock(duration as u32).len() as u16;
    // ` ▶ 1:23 ` before the bar and ` 4:56 ` after it, inside the corners.
    let before = 2 + 2 + clock_width + 1;
    let after = 1 + clock_width + 1;
    let width = content.width.checked_sub(2 + before + after).filter(|w| *w >= 10)?;
    Some((Rect::new(content.x + 1 + before, content.bottom().saturating_sub(1), width, 1), duration))
}

/// ` ▶ 1:23 ━━━━━━━━━━━━──┃───── 4:56 `, the width of the tab's bottom border:
/// played in the gradient, downloaded in grey, the rest dim; the parts SponsorBlock
/// skips in green and where chapters start as `┃`.
fn progress_line(info: &Info, segments: &[Segment], width: u16) -> Option<Line<'static>> {
    let (bar, duration) = progress_bar(info, Rect::new(0, 0, width, 1))?;
    let position = info.position.unwrap_or_default().clamp(0.0, duration);
    let cells = |seconds: f64| ((seconds.clamp(0.0, duration) / duration) * f64::from(bar.width)).round() as usize;
    let done = cells(position);
    let loaded = cells(info.buffered.unwrap_or_default()).max(done);
    let width = usize::from(bar.width);
    // The seconds each cell spans.
    let span = |i: usize| (i as f64 * duration / width as f64, (i + 1) as f64 * duration / width as f64);
    let mut track: Vec<Span<'static>> = Vec::new();
    for i in 0..width {
        let (from, to) = span(i);
        let mut symbol = if i < loaded { "━" } else { "─" };
        let mut color = if i < done {
            gradient(i, usize::from(bar.width))
        } else if i < loaded {
            muted()
        } else {
            rule()
        };
        if segments.iter().any(|s| s.start_secs() < to && s.end_secs() > from) {
            (symbol, color) = ("━", green());
        }
        if info.chapters.iter().any(|(start, _)| *start > 0.0 && *start >= from && *start < to) {
            symbol = "┃";
        }
        match track.last_mut() {
            Some(last) if last.style.fg == Some(color) && last.content.starts_with(symbol) => {
                last.content.to_mut().push_str(symbol);
            }
            _ => track.push(Span::styled(symbol.to_owned(), Style::new().fg(color))),
        }
    }
    let clock_width = clock(duration as u32).len();
    // One cell each: the emoji pause sign takes two in most terminals.
    let icon = if info.paused { "‖" } else { "▶" };
    let mut spans =
        vec![Span::styled(format!(" {icon} {:>clock_width$} ", clock(position as u32)), Style::new().fg(fg()))];
    spans.extend(track);
    spans.push(Span::styled(format!(" {} ", clock(duration as u32)), Style::new().fg(fg())));
    Some(Line::from(spans))
}

fn panel<'a>(title: impl Into<Line<'a>>, color: Color) -> Block<'a> {
    Block::bordered().border_type(border().border_type()).border_style(Style::new().fg(color)).title(title)
}

/// What a section has waiting, shown after its name.
fn badge(state: &State, section: Section) -> String {
    let lang = state.lang();
    match section {
        Section::VerDespues if !state.later.is_empty() => format!(" ({})", state.later.len()),
        Section::Cola if !state.queue.is_empty() => format!(" ({})", state.queue.len()),
        Section::Suscripciones if !state.fresh.is_empty() => {
            format!(" ({} {})", state.fresh.len(), lang.pick("nuevos", "new"))
        }
        Section::Descargas if state.downloading() > 0 => format!(" ({} ⬇)", state.downloading()),
        Section::AcercaDe if state.update.is_some() => " ⬆".into(),
        _ => String::new(),
    }
}

fn hub_icon(icons: &Icons, hub: Hub) -> &'static str {
    icons.section(match hub {
        Hub::Library => Section::MisListas,
        hub => hub.sections()[0],
    })
}

/// The menu's lines, each with what a click on it does.
fn sidebar_items(state: &State, icons: &Icons) -> Vec<(ListItem<'static>, Option<Spot>)> {
    let lang = state.lang();
    let on_inicio = state.active == 0;
    let mut items: Vec<(ListItem, Option<Spot>)> = Vec::new();
    for hub in Hub::ALL {
        // "Ver después" stays a count in its sub-tab; the menu only says what is new.
        let waiting: String =
            hub.sections().iter().filter(|s| **s != Section::VerDespues).map(|s| badge(state, *s)).collect();
        let selected = Section::ALL[state.menu].hub() == Some(hub);
        let focused = selected && on_inicio && state.focus == Focus::Menu;
        let color = magenta();
        let mut style = Style::new().fg(if selected { color } else { fg() });
        if focused {
            style = style.bg(highlight()).add_modifier(Modifier::BOLD);
        } else if selected && on_inicio {
            style = style.bg(highlight());
        }
        let line = Line::from(vec![
            Span::styled(if focused { "▌" } else { " " }, color),
            Span::raw(format!("{} ", hub_icon(icons, hub))),
            Span::raw(format!("{}{waiting}", hub.label(lang))),
        ]);
        items.push((ListItem::new(line).style(style), Some(Spot::Section(state.entry(hub).index()))));
    }
    if !state.tabs.is_empty() {
        items.push((ListItem::new(""), None));
        items.push((ListItem::new(Line::from(lang.pick(" PESTAÑAS", " TABS")).fg(muted()).bold()), None));
        // Tab 0: the list I came from, as it was (Ctrl+y 0). The menu's "Inicio" starts the section again.
        let active = state.active == 0;
        let style = if active { Style::new().fg(magenta()).bg(highlight()).bold() } else { Style::new().fg(fg()) };
        let line = format!(
            "{}0 {} {}",
            if active { "▌" } else { " " },
            icons.section(Section::Inicio),
            lang.pick("La lista", "The list")
        );
        items.push((ListItem::new(line).style(style), Some(Spot::Tab(0))));
        for (i, tab) in state.tabs.iter().enumerate() {
            let active = state.active == i + 1;
            let style = if active { Style::new().fg(magenta()).bg(highlight()).bold() } else { Style::new().fg(fg()) };
            let line =
                format!("{}{} {} {}", if active { "▌" } else { " " }, i + 1, tab_icon(icons, tab), tab.playback.title);
            items.push((ListItem::new(line).style(style), Some(Spot::Tab(i + 1))));
        }
    }
    items
}

fn draw_sidebar(frame: &mut Frame, state: &State, icons: &Icons, area: Rect) {
    let items = sidebar_items(state, icons).into_iter().map(|(item, _)| item);
    let title = Line::from(vec![
        Span::raw(format!(" {} ", icons.logo)),
        Span::styled("tube", Style::new().fg(fg()).bold()),
        Span::styled("tui ", Style::new().fg(magenta()).bold()),
    ]);
    frame.render_widget(List::new(items).block(panel(title, muted())), area);
}

fn tab_titles(state: &State, icons: &Icons) -> Vec<String> {
    let home = state.lang().pick("Inicio", "Home");
    std::iter::once(format!("{} {home}", icons.section(Section::Inicio)))
        .chain(
            state
                .tabs
                .iter()
                .enumerate()
                .map(|(i, t)| format!("{} {} {}", i + 1, tab_icon(icons, t), truncate(&t.playback.title, 20))),
        )
        .collect()
}

fn draw_tabs(frame: &mut Frame, state: &State, icons: &Icons, area: Rect) {
    let tabs = Tabs::new(tab_titles(state, icons))
        .select(state.active)
        .style(Style::new().fg(muted()))
        .highlight_style(Style::new().fg(blue()).add_modifier(Modifier::BOLD));
    frame.render_widget(tabs, area);
}

/// The search box and the rest of Inicio below it.
fn split_prompt(state: &State, area: Rect) -> (Option<Rect>, Rect) {
    match state.prompt {
        Some(_) => {
            // Adding to a playlist: the ones there are, under the box.
            let options = match state.prompt {
                Some(Prompt::AddToList(_)) => state.music_lists.len().clamp(1, 6) as u16 + 2,
                _ => 0,
            };
            let [input, rest] =
                Layout::vertical([Constraint::Length(3 + options), Constraint::Fill(1)]).areas(area);
            (Some(input), rest)
        }
        None => (None, area),
    }
}

/// A video list and, when there is room, the preview panel beside it.
fn split_preview(state: &State, area: Rect) -> (Rect, Option<Rect>) {
    if area.width < PREVIEW_MIN_WIDTH {
        return (area, None);
    }
    let wanted = state.config.ui.preview_width.clamp(*PREVIEW_WIDTHS.start(), *PREVIEW_WIDTHS.end());
    let width = wanted.min(area.width - LIST_MIN_WIDTH);
    let [list, preview] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(width)]).areas(area);
    (list, Some(preview))
}

/// The cells of the thumbnail inside a preview panel: 16:9, taking terminal
/// cells as about twice as tall as wide. A very wide panel keeps room below
/// for the text, with the picture centered.
fn thumbnail_cells(preview: Rect) -> Rect {
    let inner = Block::bordered().inner(preview);
    let full = (inner.width as u32 * 9 / 32) as u16;
    let rows = full.min((u32::from(inner.height) * 2 / 3) as u16);
    let width = if rows < full { (u32::from(rows) * 32 / 9) as u16 } else { inner.width };
    Rect { x: inner.x + (inner.width - width) / 2, width, height: rows, ..inner }
}

/// A channel's picture is square: as tall as a video's would be, centered.
fn avatar_cells(preview: Rect) -> Rect {
    let picture = thumbnail_cells(preview);
    let inner = Block::bordered().inner(preview);
    let rows = picture.height.min(inner.width / 2).min(10);
    Rect { x: inner.x + (inner.width - rows * 2) / 2, width: rows * 2, height: rows, ..picture }
}

/// Where the thumbnail of the selected video goes, with that video's id.
pub fn thumbnail_area(state: &State, screen: Rect) -> Option<(String, Rect)> {
    if state.splash || state.help || state.confirm.is_some() || state.prompt == Some(Prompt::CookiesFile) {
        return None;
    }
    if let Some(tab) = state.active_tab() {
        let video = tab.playback.video.as_ref().filter(|_| state.details_shown(tab) && !state.fullscreen)?;
        let inner = Block::bordered().inner(layout(state, screen).0.content);
        let cells = watch_layout(inner).thumbnail;
        return under_context_menu(state, screen, cells).filter(|c| c.height > 0).map(|c| (video.id.clone(), c));
    }
    let (picture, square) = state.picture_selected()?;
    let (_, list) = split_prompt(state, layout(state, screen).0.content);
    let preview = split_preview(state, list).1?;
    let cells = if square { avatar_cells(preview) } else { thumbnail_cells(preview) };
    Some((picture, under_context_menu(state, screen, cells)?))
}

fn draw_inicio(frame: &mut Frame, state: &State, icons: &Icons, view: &View, area: Rect) {
    let lang = state.lang();
    let (input, rest) = split_prompt(state, area);
    let area = match (&state.prompt, input) {
        (Some(prompt), Some(input)) => {
            let [input, options] = Layout::vertical([Constraint::Length(3), Constraint::Fill(1)]).areas(input);
            let title = match prompt {
                Prompt::Videos { scope, .. } => Line::from(vec![
                    Span::raw(format!(
                        " {} {} ",
                        icons.section(Section::BuscarVideos),
                        lang.pick("Buscar videos en", "Search videos in")
                    )),
                    Span::styled(scope.label(lang), Style::new().fg(yellow()).bold()),
                    Span::raw(lang.pick(" · Tab cambia · o pega un enlace ", " · Tab changes · or paste a link "))
                        .fg(muted()),
                ]),
                Prompt::Everything => Line::from(vec![
                    Span::raw(format!(
                        " {} {} ",
                        icons.section(Section::BuscarTodo),
                        lang.pick("Buscar en YouTube", "Search YouTube")
                    )),
                    Span::raw(lang.pick("· Tab: mis canales · o pega un enlace ", "· Tab: my channels · or paste a link "))
                        .fg(muted()),
                ]),
                Prompt::Playlists => Line::from(format!(
                    " {} {} ",
                    icons.section(Section::BuscarListas),
                    lang.pick("Buscar listas", "Search playlists")
                )),
                Prompt::Channels => Line::from(format!(
                    " {} {} ",
                    icons.section(Section::BuscarCanales),
                    lang.pick("Buscar canales", "Search channels")
                )),
                Prompt::CookiesFile => Line::from(format!(
                    " {} {} ",
                    icons.setting(Setting::ImportCookies),
                    lang.pick("Ruta del cookies.txt", "cookies.txt path")
                )),
                Prompt::DownloadDir => Line::from(format!(
                    " {} {} ",
                    icons.setting(Setting::DownloadDir),
                    lang.pick("Carpeta de descargas", "Downloads folder")
                )),
                Prompt::MediaDirs(kind) => {
                    let (icon, what) = match kind {
                        MediaKind::Video => {
                            (icons.setting(Setting::VideoDirs), lang.pick("Carpetas de videos", "Video folders"))
                        }
                        MediaKind::Music => {
                            (icons.setting(Setting::MusicDirs), lang.pick("Carpetas de música", "Music folders"))
                        }
                    };
                    let how = lang.pick(
                        "separadas por coma (vacío = la del sistema)",
                        "comma separated (empty = the system one)",
                    );
                    Line::from(format!(" {icon} {what}, {how} "))
                }
                Prompt::Transcript => Line::from(format!(
                    " {} {} ",
                    icons.section(Section::BuscarVideos),
                    lang.pick("Buscar en lo que dice el video", "Search what the video says")
                )),
                Prompt::NewGroup => Line::from(format!(
                    " {} {} ",
                    icons.section(Section::Canales),
                    lang.pick("Nombre del grupo nuevo", "Name of the new group")
                )),
                Prompt::Filter => Line::from(format!(
                    " {} {} ",
                    icons.section(Section::BuscarVideos),
                    lang.pick("Filtrar esta lista", "Filter this list")
                )),
                Prompt::Move(files) => Line::from(format!(
                    " {} {} ",
                    lang.pick("Mover a la carpeta", "Move to the folder"),
                    match files.as_slice() {
                        [one] => one.file_name().map_or_else(String::new, |n| truncate(&n.to_string_lossy(), 40)),
                        many => format!("({} {})", many.len(), lang.pick("archivos", "files")),
                    }
                ) + lang.pick("· un nombre nuevo crea la carpeta ", "· a new name creates the folder ")),
                Prompt::AddToList(files) => Line::from(format!(
                    " {} {} ",
                    lang.pick("Añadir a la lista (nombre nuevo o existente):", "Add to the playlist (new or existing name):"),
                    files.len()
                )),
                Prompt::AmuleServer => Line::from(format!(
                    " {} ",
                    lang.pick("Servidor eD2k a agregar, ip:puerto (Enter):", "eD2k server to add, ip:port (Enter):")
                )),
                Prompt::AmuleSearch => Line::from(format!(
                    " {} ",
                    lang.pick("Buscar en la red de aMule (Enter):", "Search the aMule network (Enter):")
                )),
                Prompt::AmuleIncoming => Line::from(format!(
                    " {} ",
                    lang.pick("Carpeta de descargas terminadas (Enter):", "Folder for finished downloads (Enter):")
                )),
                Prompt::AmuleTemp => Line::from(format!(
                    " {} ",
                    lang.pick("Carpeta de temporales (Enter):", "Folder for temporary parts (Enter):")
                )),
                Prompt::AmuleLink => Line::from(format!(
                    " {} ",
                    lang.pick("Link ed2k:// para aMule (pegalo y Enter):", "ed2k:// link for aMule (paste it, then Enter):")
                )),
                Prompt::Rename(from) => Line::from(format!(
                    " {} {} ",
                    lang.pick("Nuevo nombre de", "New name for"),
                    from.file_name().map_or_else(String::new, |n| truncate(&n.to_string_lossy(), 40))
                )),
                Prompt::Topics => Line::from(format!(
                    " {} {} ",
                    icons.setting(Setting::DiscoverTopics),
                    lang.pick("Temas de Descubrir, separados por coma", "Discover topics, comma separated")
                )),
                Prompt::Invidious => Line::from(format!(
                    " {} {} ",
                    icons.setting(Setting::Invidious),
                    lang.pick("Instancia de Invidious (vacío = YouTube)", "Invidious instance (empty = YouTube)")
                )),
                Prompt::Proxy => Line::from(format!(
                    " {} {} ",
                    icons.setting(Setting::Proxy),
                    lang.pick("Proxy: http://host:puerto (vacío = sin proxy)", "Proxy: http://host:port (empty = none)")
                )),
            };
            frame.render_widget(Paragraph::new(state.query.as_str()).block(panel(title, cyan())), input);
            let x = input.x + 1 + state.query.chars().count() as u16;
            frame.set_cursor_position(Position::new(x.min(input.right().saturating_sub(2)), input.y + 1));
            if matches!(prompt, Prompt::AddToList(_)) && options.height > 2 {
                draw_music_list_options(frame, state, options);
            }
            if *prompt == Prompt::CookiesFile {
                draw_cookies_help(frame, rest, lang);
                return;
            }
            rest
        }
        _ => area,
    };
    match state.listing() {
        Some(listing) => draw_listing(frame, state, icons, view, listing, area),
        None => draw_welcome(frame, state, icons, view, area),
    }
}

/// The playlists there are, under the box that asks which one to add to; the one written is marked.
fn draw_music_list_options(frame: &mut Frame, state: &State, area: Rect) {
    let lang = state.lang();
    let title = lang.pick(" Listas que ya hay · ↑ ↓ Tab eligen ", " Lists you have · ↑ ↓ Tab pick ");
    let typed = state.query.trim();
    let rows = usize::from(area.height.saturating_sub(2));
    let items: Vec<ListItem> = if state.music_lists.is_empty() {
        let none = lang.pick("(ninguna todavía: escribí un nombre y se crea)", "(none yet: type a name to create one)");
        vec![ListItem::new(none).fg(muted())]
    } else {
        let on = state.music_lists.iter().position(|(n, _)| n.eq_ignore_ascii_case(typed));
        let offset = on.map_or(0, |i| i.saturating_sub(rows.saturating_sub(1)));
        state
            .music_lists
            .iter()
            .enumerate()
            .skip(offset)
            .take(rows)
            .map(|(i, (name, count))| {
                let marked = on == Some(i);
                let line = format!(
                    "{}{} · {} {}",
                    if marked { "▌" } else { " " },
                    name,
                    count,
                    lang.pick("canciones", "songs")
                );
                let style = if marked {
                    Style::new().fg(magenta()).bg(highlight()).bold()
                } else {
                    Style::new().fg(fg())
                };
                ListItem::new(line).style(style)
            })
            .collect()
    };
    frame.render_widget(List::new(items).block(panel(title, muted())), area);
}

fn draw_cookies_help(frame: &mut Frame, area: Rect, lang: Lang) {
    let line = |es, en, color| Line::from(lang.pick(es, en)).fg(color);
    let lines = vec![
        Line::from(""),
        line(
            "Para usar tu cuenta en una máquina sin navegador (servidor, SSH):",
            "To use your account on a machine without a browser (server, SSH):",
            fg(),
        ),
        Line::from(""),
        line(
            "  1. En cualquier PC con navegador, entrá a youtube.com con tu cuenta.",
            "  1. On any computer with a browser, log in to youtube.com.",
            fg(),
        ),
        line(
            "  2. Exportá las cookies en formato Netscape (cookies.txt), por ejemplo con",
            "  2. Export the cookies in Netscape format (cookies.txt), for example with",
            fg(),
        ),
        line(
            "     la extensión «Get cookies.txt LOCALLY», o con:",
            "     the “Get cookies.txt LOCALLY” extension, or with:",
            fg(),
        ),
        Line::from("     yt-dlp --cookies-from-browser firefox --cookies cookies.txt --skip-download :ytsubs")
            .fg(cyan()),
        line(
            "  3. Copialo a esta máquina (scp cookies.txt servidor:~/) y escribí la ruta arriba.",
            "  3. Copy it to this machine (scp cookies.txt server:~/) and type its path above.",
            fg(),
        ),
        Line::from(""),
        line(
            "tubetui comprueba que tenga una sesión de YouTube y guarda una copia privada (permisos 600).",
            "tubetui checks it holds a YouTube login and keeps a private copy (mode 600).",
            muted(),
        ),
        line(
            "Las cookies dan acceso a tu cuenta: no las compartas.",
            "Cookies give access to your account: never share them.",
            yellow(),
        ),
    ];
    let title = lang.pick(" Importar sesión ", " Import login ");
    frame.render_widget(Paragraph::new(lines).block(panel(title, muted())), area);
}

fn draw_welcome(frame: &mut Frame, state: &State, icons: &Icons, view: &View, area: Rect) {
    let lang = state.lang();
    let mut lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::raw(format!("{}  ", icons.logo)),
            Span::styled("tube", Style::new().fg(fg()).bold()),
            Span::styled("tui", Style::new().fg(magenta()).bold()),
        ]),
        Line::from(lang.pick("YouTube en tu terminal", "YouTube in your terminal")).fg(muted()),
        Line::from(""),
        Line::from(
            lang.pick("Elegí una sección del menú con ↑ ↓ y Enter", "Pick a section from the menu with ↑ ↓ and Enter"),
        )
        .fg(fg()),
        Line::from(lang.pick(
            "Abajo siempre ves las teclas que sirven en cada momento",
            "The bottom line always shows the keys that work right now",
        ))
        .fg(muted()),
        Line::from(lang.pick(
            "Ctrl+y ?  muestra todos los atajos explicados · Ctrl+y l  English",
            "Ctrl+y ?  shows every shortcut, explained · Ctrl+y l  español",
        ))
        .fg(muted()),
    ];
    if let Some(title) = &state.loading {
        lines.push(Line::from(""));
        lines.push(Line::from(loading_text(title, view.loading.unwrap_or_default(), lang)).fg(yellow()));
        lines.push(Line::from(bouncing_bar(30, view.loading.unwrap_or_default())).fg(blue()));
    }
    frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center).block(panel("", muted())), area);
}

fn draw_listing(frame: &mut Frame, state: &State, icons: &Icons, view: &View, listing: &Listing, area: Rect) {
    if listing.items == Items::About {
        draw_about(frame, state, icons, area);
        return;
    }
    if listing.items == Items::System {
        draw_system(frame, state, area);
        return;
    }
    // The kinds of search as little tabs under the results (`t` goes round them).
    let area = if matches!(listing.items, Items::AmuleSearch(_)) && area.height > 4 {
        let strip = Rect::new(area.x, area.y, area.width, 1);
        // One little tab per search: its number, what was asked and where it looks.
        let mut spans = vec![Span::raw(" ")];
        for (i, label) in search_tab_labels(state).into_iter().enumerate() {
            // Each search has its own colour: full when it is the one on screen, only the letters when not.
            let hue = [cyan(), green(), yellow(), magenta(), purple(), red()][i % 6];
            spans.push(if i == state.amule_tab_at {
                Span::styled(label, Style::new().fg(Color::Black).bg(hue).bold())
            } else {
                Span::styled(label, Style::new().fg(hue).bg(Color::Rgb(40, 42, 60)))
            });
            spans.push(Span::raw(" "));
        }
        frame.render_widget(Paragraph::new(Line::from(spans)), strip);
        Rect::new(area.x, area.y + 1, area.width, area.height - 1)
    } else {
        area
    };
    let breadcrumb: Vec<&str> = state.stack.iter().map(|l| l.title.as_str()).collect();
    let nothing_to_show = match &listing.items {
        Items::Amule(downloads) => downloads.is_empty(),
        Items::AmuleSettings(overview) => overview.is_none(),
        _ => false,
    };
    if nothing_to_show && !state.amule_help.is_empty() {
        let block = panel(format!(" {} ", breadcrumb.join(" › ")), blue());
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let lines: Vec<Line> = state
            .amule_help
            .iter()
            .map(|l| Line::from(l.as_str()).fg(if l.starts_with('⚠') { yellow() } else if l.starts_with('✓') { green() } else { fg() }))
            .collect();
        frame.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }), inner);
        return;
    }
    // "3/50": where the selection is; and what the list is narrowed to.
    let mut count = match listing.items.len() {
        0 => "0".to_owned(),
        len => format!("{}/{len}", listing.selected + 1),
    };
    if listing.next.is_some() {
        count.push_str(&format!(" · ▼ {}", state.lang().pick("más al bajar", "more below")));
    }
    if !listing.filter.is_empty() {
        count.push_str(&format!(" · /{}", listing.filter));
    }
    if let Some((name, _)) = &listing.group {
        count.push_str(&format!(" · 👥 {name}"));
    }
    if listing.sort != VideoSort::Original {
        count.push_str(&format!(" · ↕ {}", listing.sort.label(state.lang())));
    }
    let title = match &state.loading {
        Some(loading) => format!(" {} ", loading_text(loading, view.loading.unwrap_or_default(), state.lang())),
        None if matches!(listing.items, Items::Settings | Items::SettingsGroup(_)) => {
            format!(" {} ", breadcrumb.join(" › "))
        }
        None => match &listing.items {
            Items::Videos(videos) if listing.all.is_some() => {
                let hidden = listing.all.as_ref().map_or(0, Vec::len) - videos.len();
                let note = match (state.show_watched, hidden) {
                    (true, _) => {
                        format!(" · {} {}", icons.watched, state.lang().pick("con los vistos", "watched included"))
                    }
                    (false, 0) => String::new(),
                    (false, n) => {
                        format!(" · {} {n} {}", icons.watched, state.lang().pick("vistos ocultos", "watched hidden"))
                    }
                };
                format!(" {} · {count}{note} ", breadcrumb.join(" › "))
            }
            Items::Files(files, _) if files.iter().any(|f| state.marked.contains(&f.path)) => {
                let marked = files.iter().filter(|f| state.marked.contains(&f.path)).count();
                let label = state.lang().pick("marcados", "marked");
                format!(" {} · {count} · ✗ {marked} {label} ", breadcrumb.join(" › "))
            }
            Items::Amule(downloads) => {
                let speed = downloads.iter().map(|d| d.speed).sum::<u64>();
                format!(" {} · {count} · ⬇ {}/s · {}: {} ", breadcrumb.join(" › "), bytes_label(speed), state.lang().pick("orden", "sort"), state.amule_download_sort.label(state.lang()))
            }
            Items::AmuleDone(_) => format!(" {} · {count} ", breadcrumb.join(" › ")),
            Items::AmuleServers(_, on) => {
                let on = on.as_deref().unwrap_or("—");
                format!(" {} · {count} · {}: {on} · {}: {} ", breadcrumb.join(" › "), state.lang().pick("conectado a", "connected to"), state.lang().pick("orden", "sort"), state.amule_server_sort.label(state.lang()))
            }
            Items::AmuleSearch(_) => {
                let kind = amule_kind_label(state.amule_kind, state.lang());
                format!(" {} · {count} · {kind} · {}: {} ", breadcrumb.join(" › "), state.lang().pick("orden", "sort"), state.amule_sort.label(state.lang()))
            }
            Items::AmuleSettings(_) => {
                format!(" {} ", breadcrumb.join(" › "))
            }
            Items::Trash(entries) => {
                let total = entries.iter().map(|e| e.size).sum::<u64>();
                format!(" {} · {count} · {} ", breadcrumb.join(" › "), bytes_label(total))
            }
            Items::Files(..) => {
                let (sort, by) = (state.file_sort.label(state.lang()), state.lang().pick("orden", "sort"));
                format!(" {} · {count} · {by}: {sort} ", breadcrumb.join(" › "))
            }
            _ => match listing.kind {
                // The channel's pages, the open one in brackets.
                ListKind::Channel(_) => {
                    let tabs: Vec<String> = ChannelTab::ALL
                        .iter()
                        .map(|tab| match *tab == listing.channel_tab {
                            true => format!("[{}]", tab.label(state.lang())),
                            false => tab.label(state.lang()).to_owned(),
                        })
                        .collect();
                    format!(" {} · {count} · ← {} → ", breadcrumb.join(" › "), tabs.join("  "))
                }
                _ => format!(" {} · {count} ", breadcrumb.join(" › ")),
            },
        },
    };
    let items: Vec<ListItem> = match &listing.items {
        Items::Videos(videos) => {
            let history = listing.kind == ListKind::History;
            videos.iter().map(|v| video_row_dated(state, icons, view, v, history)).collect()
        }
        Items::Channels(channels) => {
            // The description goes in the panel when there is one, other details in the row.
            let panel = split_preview(state, area).1.is_some();
            channels.iter().map(|c| channel_row(state, icons, c, panel, false)).collect()
        }
        Items::Results(hits) => {
            let panel = split_preview(state, area).1.is_some();
            hits.iter()
                .map(|hit| match hit {
                    Hit::Video(v) => video_row(state, icons, view, v),
                    Hit::Channel(c) => channel_row(state, icons, c, panel, true),
                    Hit::Playlist(p) => playlist_row(icons, p, state.lang(), true),
                })
                .collect()
        }
        Items::Profiles(profiles) => profiles.iter().map(|p| profile_row(state, icons, p)).collect(),
        Items::Playlists(playlists) => playlists.iter().map(|p| playlist_row(icons, p, state.lang(), false)).collect(),
        Items::Settings => SettingsGroup::ALL.iter().map(|g| group_row(state, icons, *g)).collect(),
        Items::SettingsGroup(group) => {
            group.settings().iter().map(|s| setting_row(state, icons.setting(*s), *s)).collect()
        }
        Items::Files(files, kind) => {
            let folder_width = files.iter().map(|f| Span::raw(f.folder.as_str()).width()).max().unwrap_or(0).min(28);
            // What is left of the row (border, highlight, mark, icon, folder, size) is for the name.
            let name_width = usize::from(area.width).saturating_sub(2 + 1 + 1 + 3 + folder_width + 1 + 10);
            files
                .iter()
                .map(|f| file_row(icons, f, *kind, state.marked.contains(&f.path), folder_width, name_width))
                .collect()
        }
        Items::Downloads(downloads) => downloads.iter().map(|d| download_row(state, d, state.lang())).collect(),
        Items::Amule(downloads) => downloads.iter().map(|d| amule_row(d, state.lang())).collect(),
        Items::AmuleDone(files) if files.is_empty() => vec![ListItem::new(Line::styled(
            format!("  {}", state.lang().pick("Todavía no hay nada terminado en la carpeta de descargas", "Nothing finished in the downloads folder yet")),
            muted(),
        ))],
        Items::AmuleDone(files) => files.iter().map(|f| amule_done_row(f, state.marked.contains(&f.path), state.lang())).collect(),
        Items::AmuleSearch(found) if found.is_empty() => vec![ListItem::new(Line::styled(
            format!("  {}", state.lang().pick("/ buscar archivos en la red eD2k/Kad · t: dónde buscar", "/ look for files in the eD2k/Kad network · t: where to look")),
            muted(),
        ))],
        Items::AmuleSearch(found) => found.iter().map(|f| amule_result_row(f, state.lang())).collect(),
        Items::AmuleServers(servers, on) => servers.iter().map(|s| amule_server_row(s, on.as_deref() == Some(&s.address()), state.lang())).collect(),
        Items::AmuleSettings(overview) => amule_setting_rows(state, overview.as_deref()),
        Items::Trash(entries) => entries
            .iter()
            .map(|e| trash_row(e, view.now, state.lang(), state.marked.contains(&std::path::PathBuf::from(&e.id))))
            .collect(),
        Items::About | Items::System => Vec::new(),
    };
    let focused = state.focus == Focus::List;
    let highlight = if focused { Style::new().bg(highlight()).add_modifier(Modifier::BOLD) } else { Style::new() };
    let list = List::new(items)
        .block(panel(title, if focused { blue() } else { muted() }))
        .highlight_symbol(if focused { "▌" } else { " " })
        .highlight_style(highlight);
    let selected = (!listing.items.is_empty()).then_some(listing.selected);
    let area = match (&listing.items, split_preview(state, area)) {
        (Items::Videos(videos), (left, Some(preview))) => {
            draw_preview(frame, state, icons, view, videos.get(listing.selected), preview);
            left
        }
        (Items::Channels(channels), (left, Some(preview))) => {
            draw_channel_preview(frame, state, icons, view, channels.get(listing.selected), preview);
            left
        }
        (Items::Results(hits), (left, Some(preview))) => {
            match hits.get(listing.selected) {
                Some(Hit::Channel(c)) => draw_channel_preview(frame, state, icons, view, Some(c), preview),
                Some(Hit::Video(v)) => draw_preview(frame, state, icons, view, Some(v), preview),
                Some(Hit::Playlist(p)) => draw_playlist_preview(frame, state, view, Some(p), preview),
                None => draw_preview(frame, state, icons, view, None, preview),
            }
            left
        }
        (Items::Playlists(playlists), (left, Some(preview))) => {
            draw_playlist_preview(frame, state, view, playlists.get(listing.selected), preview);
            left
        }
        (Items::Files(files, kind), (left, Some(preview))) => {
            draw_file_preview(frame, state, view, files.get(listing.selected), *kind, preview);
            left
        }
        _ => area,
    };
    frame.render_stateful_widget(list, area, &mut ListState::default().with_selected(selected));
    draw_scrollbar(frame, area, listing.items.len(), listing.selected);
}

/// A thin bar on the right border when the list does not fit.
fn draw_scrollbar(frame: &mut Frame, area: Rect, len: usize, selected: usize) {
    let rows = usize::from(area.height.saturating_sub(2));
    if len <= rows || rows == 0 {
        return;
    }
    let mut state = ScrollbarState::new(len - rows).position(selected.saturating_sub(rows - 1));
    let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
        .begin_symbol(None)
        .end_symbol(None)
        .track_symbol(None)
        .thumb_symbol("┃")
        .thumb_style(Style::new().fg(blue()));
    frame.render_stateful_widget(bar, area.inner(Margin::new(0, 1)), &mut state);
}

/// The selected video: thumbnail (drawn by the runtime over the empty cells
/// left here) and its details.
fn draw_preview(frame: &mut Frame, state: &State, icons: &Icons, view: &View, video: Option<&Video>, area: Rect) {
    let lang = state.lang();
    let block = panel(lang.pick(" Vista previa ", " Preview "), muted());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let Some(v) = video else { return };
    let text_area = if view.thumbnails { under_picture(frame, view, thumbnail_cells(area), inner, lang, lang.pick("sin imagen", "no picture")) } else { inner };
    let mut details = vec![length_label(state, v)];
    if let Some(views) = v.views {
        details.push(format!("{} {}", compact(views), lang.pick("vistas", "views")));
    }
    if let Some(ts) = v.published {
        details.push(when_label(ts, v.exact, view.now, lang));
    }
    let mut lines = vec![
        Line::from(v.title.as_str()).fg(fg()).bold(),
        Line::from(""),
        Line::from(v.channel.as_str()).fg(magenta()),
        Line::from(details.into_iter().filter(|d| !d.is_empty()).collect::<Vec<_>>().join(" · ")).fg(muted()),
    ];
    lines.extend(size_line(state, v));
    match v.live {
        Live::Now => lines.push(Line::from(format!("{} {}", icons.live, lang.pick("en vivo", "live"))).fg(red())),
        Live::Upcoming => {
            lines.push(Line::from(format!("{} {}", icons.upcoming, lang.pick("próximo", "upcoming"))).fg(yellow()))
        }
        Live::No => {}
    }
    if let Some(at) = state.resume_at(&v.id) {
        lines.push(Line::from(format!("⏯ {} {}", lang.pick("Sigue desde", "Resumes at"), clock(at))).fg(yellow()));
    }
    if state.later.iter().any(|l| l.id == v.id) {
        lines.push(Line::from(format!("{} {}", icons.later, lang.pick("En Ver después", "In Watch later"))).fg(cyan()));
    }
    if v.channel_id.as_ref().is_some_and(|c| state.subs.contains(c)) {
        lines.push(Line::from(format!("{} {}", icons.subscribed, lang.pick("Suscripto", "Subscribed"))).fg(green()));
    }
    lines.extend(rating_line(state, icons, &v.id));
    frame.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: true }), text_area);
}

/// Marks where the runtime draws a picture, and gives what is left of the
/// panel below it. Until the picture is here the tubetui mark stands in, with
/// a line saying whether it is coming or there is none (`missing`).
fn under_picture(frame: &mut Frame, view: &View, picture: Rect, inner: Rect, lang: Lang, missing: &str) -> Rect {
    draw_placeholder(frame, view, picture, lang, missing);
    Rect { y: picture.bottom() + 1, height: inner.bottom().saturating_sub(picture.bottom() + 1), ..inner }
}

fn draw_placeholder(frame: &mut Frame, view: &View, picture: Rect, lang: Lang, missing: &str) {
    if view.picture != Picture::Ready {
        let mark = mark();
        let (mark_height, mark_width) = (mark.len() as u16, 20);
        let fits = picture.height > mark_height + 1 && picture.width >= mark_width;
        let note = match view.picture {
            Picture::Missing => missing.to_owned(),
            _ => format!("{}…", lang.pick("cargando", "loading")),
        };
        let note = Line::from(note).fg(muted()).centered();
        if fits {
            let top = picture.y + (picture.height - mark_height - 1) / 2;
            let logo = Rect { y: top, height: mark_height, ..picture };
            frame.render_widget(Paragraph::new(mark).alignment(Alignment::Center), logo);
            frame.render_widget(Paragraph::new(note), Rect { y: logo.bottom(), height: 1, ..picture });
        } else {
            // Too small for the whole mark: its short form and the line.
            let short = Line::from(vec![
                Span::styled(" ❯_ ", Style::new().fg(Color::White).bg(magenta())),
                Span::raw(" tubetui").bold(),
            ]);
            let mid = picture.y + picture.height.saturating_sub(2) / 2;
            frame.render_widget(Paragraph::new(short).centered(), Rect { y: mid, height: 1, ..picture });
            frame.render_widget(Paragraph::new(note), Rect { y: (mid + 1).min(picture.bottom().saturating_sub(1)), height: 1, ..picture });
        }
    }
}

/// The selected playlist: the thumbnail of its first video, name and size.
fn draw_playlist_preview(frame: &mut Frame, state: &State, view: &View, playlist: Option<&Playlist>, area: Rect) {
    let lang = state.lang();
    let block = panel(lang.pick(" Lista ", " Playlist "), muted());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let Some(p) = playlist else { return };
    let pictured = view.thumbnails && p.thumbnail.is_some();
    let text_area = if pictured { under_picture(frame, view, thumbnail_cells(area), inner, lang, lang.pick("sin imagen", "no picture")) } else { inner };
    let mut lines = vec![Line::from(p.name(lang)).fg(fg()).bold(), Line::from("")];
    if let Some(count) = &p.count {
        lines.push(Line::from(count.as_str()).fg(muted()));
    }
    frame.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: true }), text_area);
}

/// The selected local file: its cover (music) or a frame (video), and where it is.
fn draw_file_preview(
    frame: &mut Frame,
    state: &State,
    view: &View,
    file: Option<&LocalFile>,
    kind: MediaKind,
    area: Rect,
) {
    let lang = state.lang();
    let block = panel(lang.pick(" Vista previa ", " Preview "), muted());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let Some(f) = file else { return };
    let cells = if kind == MediaKind::Music { avatar_cells(area) } else { thumbnail_cells(area) };
    let text_area = if view.thumbnails { under_picture(frame, view, cells, inner, lang, lang.pick(if kind == MediaKind::Music { "sin portada" } else { "sin imagen" }, if kind == MediaKind::Music { "no cover" } else { "no picture" })) } else { inner };
    let mut lines = vec![Line::from(f.name.as_str()).fg(fg()).bold(), Line::from(""), Line::from(f.folder.as_str()).fg(magenta())];
    if f.size > 0 {
        lines.push(Line::from(bytes_label(f.size)).fg(muted()));
    }
    frame.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: true }), text_area);
}

/// "Te gusta" / "No te gusta" when I voted on the video.
fn rating_line(state: &State, icons: &Icons, id: &str) -> Option<Line<'static>> {
    let lang = state.lang();
    match state.ratings.get(id)? {
        Rating::Like => Some(Line::from(format!("{} {}", icons.liked, lang.pick("Te gusta", "Liked"))).fg(green())),
        Rating::Dislike => {
            Some(Line::from(format!("{} {}", icons.disliked, lang.pick("No te gusta", "Disliked"))).fg(red()))
        }
        Rating::None => None,
    }
}

/// The selected channel: name, subscribers and its whole description.
fn draw_channel_preview(
    frame: &mut Frame,
    state: &State,
    icons: &Icons,
    view: &View,
    channel: Option<&Channel>,
    area: Rect,
) {
    let lang = state.lang();
    let block = panel(lang.pick(" Canal ", " Channel "), muted());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let Some(c) = channel else { return };
    let pictured = view.thumbnails && c.avatar.is_some();
    let inner = if pictured { under_picture(frame, view, avatar_cells(area), inner, lang, lang.pick("sin imagen", "no picture")) } else { inner };
    let mut lines = vec![Line::from(c.name.as_str()).fg(magenta()).bold()];
    if let Some(handle) = &c.handle {
        lines.push(Line::from(handle.as_str()).fg(cyan()));
    }
    if let Some(followers) = &c.followers {
        lines.push(Line::from(followers.as_str()).fg(muted()));
    }
    if state.subs.contains(&c.id) {
        lines.push(Line::from(format!("{} {}", icons.subscribed, lang.pick("Suscripto", "Subscribed"))).fg(green()));
    }
    lines.push(Line::from(""));
    match &c.description {
        Some(description) => lines.extend(description.lines().map(|l| Line::from(l).fg(fg()))),
        None => lines.push(Line::from(lang.pick("Sin descripción", "No description")).fg(muted())),
    }
    frame.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: true }), inner);
}

fn video_row<'a>(state: &State, icons: &Icons, view: &View, v: &'a Video) -> ListItem<'a> {
    video_row_dated(state, icons, view, v, false)
}

/// How old a video is: with its day when the day is known, else only the
/// age, marked as an estimate (`~3mo`).
fn when_label(ts: i64, exact: bool, now: i64, lang: Lang) -> String {
    let (date, age) = date_labels(ts, now, lang);
    if exact { format!("{age} ({date})") } else { format!("~{age}") }
}

/// `watched_date`: the date column says when I watched it (Historial).
fn video_row_dated<'a>(state: &State, icons: &Icons, view: &View, v: &'a Video, watched_date: bool) -> ListItem<'a> {
    let lang = state.lang();
    let watched_at = watched_date.then(|| state.watched_at(&v.id)).flatten();
    let live = if watched_at.is_some() { Live::No } else { v.live };
    let mut spans = match (live, watched_at.or(v.published)) {
        (Live::Now, _) => {
            // Just the mark (a red dot): shorter, and it says the same.
            vec![Span::styled(pad_cells(icons.live, DATE_WIDTH), red())]
        }
        (Live::Upcoming, _) => {
            let upcoming = format!("{} {}", icons.upcoming, lang.pick("próximo", "upcoming"));
            vec![Span::styled(pad_cells(&upcoming, DATE_WIDTH), yellow())]
        }
        (Live::No, Some(ts)) => {
            let (date, age) = date_labels(ts, view.now, lang);
            if v.exact || watched_at.is_some() {
                vec![Span::styled(date, green()), Span::styled(format!(" {age:<5}"), muted())]
            } else {
                // "3 months ago" says nothing about the day: show only the age.
                let age = format!("~{age}");
                vec![Span::styled(format!("{age:>width$}", width = DATE_WIDTH - 6), muted()), Span::raw(" ".repeat(6))]
            }
        }
        (Live::No, None) => vec![Span::raw(" ".repeat(DATE_WIDTH))],
    };
    spans.push(Span::styled(format!(" {} ", pad(&v.channel, CHANNEL_WIDTH)), magenta()));
    if state.fresh_shown.contains(&v.id) {
        spans.push(Span::styled(format!("{} ", lang.pick("NUEVO", "NEW")), Style::new().fg(green()).bold()));
    }
    if state.is_favorite(v) {
        spans.push(Span::raw(format!("{} ", icons.favorite)));
    }
    if state.later.iter().any(|l| l.id == v.id) {
        spans.push(Span::raw(format!("{} ", icons.later)));
    }
    if state.watched.contains(&v.id) {
        // Already seen: marked and dimmed.
        spans.push(Span::styled(format!("{} ", icons.watched), muted()));
        spans.push(Span::styled(v.title.as_str(), muted()));
    } else {
        spans.push(Span::styled(v.title.as_str(), fg()));
    }
    spans.push(Span::styled(format!("  {}", v.duration_label()), muted()));
    if let Some(views) = v.views {
        // A members-only video shows 0: worth seeing in the list.
        spans.push(Span::styled(format!(" · {}", compact(views)), muted()));
    }
    if let Some(at) = state.resume_at(&v.id) {
        spans.extend(resume_bar(at, v.duration));
    }
    ListItem::new(Line::from(spans))
}

/// `from` to `to`, `t` of the way (colors that are not RGB do not blend).
fn blend(from: Color, to: Color, t: f64) -> Color {
    match (from, to) {
        (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) => {
            let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * t).round() as u8;
            Color::Rgb(mix(r1, r2), mix(g1, g2), mix(b1, b2))
        }
        _ => from,
    }
}

/// Cell `i` of `cells` on the blue-to-magenta gradient of the progress bars.
fn gradient(i: usize, cells: usize) -> Color {
    blend(blue(), magenta(), i as f64 / cells.saturating_sub(1).max(1) as f64)
}

/// A bar of `cells`, `done` of them filled with the gradient and the rest a quiet track.
fn bar(done: usize, cells: usize) -> Vec<Span<'static>> {
    let done = done.min(cells);
    let mut spans: Vec<Span<'static>> = (0..done).map(|i| Span::styled("━", gradient(i, cells))).collect();
    spans.push(Span::styled("─".repeat(cells - done), rule()));
    spans
}

/// How far I got: `  ━━━━─────` (or `  ⏯ 12:34` when the length is unknown).
fn resume_bar(at: u32, duration: Option<u32>) -> Vec<Span<'static>> {
    const CELLS: usize = 10;
    match duration.filter(|d| *d > 0) {
        Some(d) => {
            let done = ((u64::from(at) * CELLS as u64 / u64::from(d)) as usize).clamp(1, CELLS);
            let mut spans = vec![Span::raw("  ")];
            spans.extend(bar(done, CELLS));
            spans
        }
        None => vec![Span::styled(format!("  ⏯ {}", clock(at)), yellow())],
    }
}

/// Name, subscribers and @handle in columns; the description too unless
/// the side panel shows it. `among_videos`: the name lines up with the
/// channel column of the videos listed with it.
fn channel_row<'a>(state: &State, icons: &Icons, c: &'a Channel, panel: bool, among_videos: bool) -> ListItem<'a> {
    let mark = if state.subs.contains(&c.id) { icons.subscribed } else { " " };
    let column = |text: &str, width: usize| pad_cells(&truncate(text, width - 2), width);
    let mut spans = if among_videos {
        vec![
            Span::styled(pad_cells(&format!(" {mark} "), DATE_WIDTH), green()),
            Span::styled(format!(" {} ", pad_cells(&truncate(&c.name, CHANNEL_WIDTH), CHANNEL_WIDTH)), magenta()),
            Span::styled(column(c.followers.as_deref().unwrap_or(""), FOLLOWERS_WIDTH), muted()),
        ]
    } else {
        vec![
            Span::styled(format!(" {mark} "), green()),
            Span::styled(column(&c.name, CHANNEL_NAME_WIDTH), magenta()),
            Span::styled(column(c.followers.as_deref().unwrap_or(""), FOLLOWERS_WIDTH), muted()),
        ]
    };
    if let Some(n) = state.channel_views.get(&c.id).filter(|_| state.config.ui.favorites_first) {
        let star = if state.favorites.contains(&c.id) { icons.favorite } else { " " };
        let word = if *n == 1 { state.lang().pick("visto", "watched") } else { state.lang().pick("vistos", "watched") };
        let seen = format!("{star} {n} {word}");
        spans.push(Span::styled(pad_cells(&seen, 14), yellow()));
    }
    if let Some(handle) = &c.handle {
        spans.push(Span::styled(handle.as_str(), cyan()));
    }
    if let Some(description) = c.description.as_ref().filter(|_| !panel) {
        spans.push(Span::styled(
            format!("  {}", description.replace('\n', " ")),
            Style::new().fg(fg()).add_modifier(Modifier::DIM),
        ));
    }
    ListItem::new(Line::from(spans))
}

/// `among_videos`: the title lines up with the video titles listed with it.
fn playlist_row<'a>(icons: &Icons, playlist: &'a Playlist, lang: Lang, among_videos: bool) -> ListItem<'a> {
    let icon = format!(" {} ", icons.section(Section::MisListas));
    let mut spans = if among_videos {
        vec![Span::raw(pad_cells(&icon, DATE_WIDTH + CHANNEL_WIDTH + 2))]
    } else {
        vec![Span::raw(icon)]
    };
    spans.push(Span::styled(pad_cells(&truncate(playlist.name(lang), 48), 50), fg()));
    if let Some(count) = &playlist.count {
        spans.push(Span::styled(count.as_str(), muted()));
    }
    ListItem::new(Line::from(spans))
}

/// `⬇  45.3% ━━━━━─────  2.1MiB/s  00:12   title · channel`.
/// How long `video` is, from the list or, when it did not say, from yt-dlp.
fn length_label(state: &State, video: &Video) -> String {
    video.duration.or_else(|| state.sizes.get(&video.id).and_then(|s| s.duration)).map(clock).unwrap_or_default()
}

/// `"💾 Descarga ≈ 30 MB (720p)"`, or that it is being worked out.
fn size_line(state: &State, video: &Video) -> Option<Line<'static>> {
    let lang = state.lang();
    let text = match state.sizes.get(&video.id) {
        Some(size) if size.bytes.is_some() => format!("💾 {} {}", lang.pick("Descarga", "Download"), size.label()),
        Some(_) => return None,
        None if video.live == Live::No => format!("💾 {}", lang.pick("Calculando el peso…", "Working out the size…")),
        None => return None,
    };
    Some(Line::from(text).fg(muted()))
}

fn download_row(state: &State, download: &Download, lang: Lang) -> ListItem<'static> {
    const BAR: usize = 12;
    let mut spans = match &download.state {
        DownloadState::Running { permille, speed, eta } => {
            let done = usize::from(*permille) * BAR / 1000;
            vec![Span::styled(format!(" ⬇ {:>5.1}% ", f64::from(*permille) / 10.0), Style::new().fg(yellow()).bold())]
                .into_iter()
                .chain(bar(done, BAR))
                .chain([Span::styled(format!(" {speed:>10} {eta:>8}  "), muted())])
                .collect()
        }
        DownloadState::Done(_) => {
            vec![Span::styled(pad_cells(&format!(" ✓ {}", lang.pick("lista", "done")), 41), green())]
        }
        DownloadState::Failed(_) => {
            vec![Span::styled(pad_cells(&format!(" ✗ {}", lang.pick("falló", "failed")), 41), red())]
        }
        DownloadState::Cancelled => {
            vec![Span::styled(pad_cells(&format!(" ⏹ {}", lang.pick("cancelada", "cancelled")), 41), muted())]
        }
    };
    spans.push(Span::styled(download.video.title.clone(), fg()));
    spans.push(Span::styled(format!(" · {}", download.video.channel), magenta()));
    let size = match &download.state {
        DownloadState::Done(path) => std::fs::metadata(path).ok().map(|m| crate::domain::bytes_label(m.len())),
        _ => state.sizes.get(&download.video.id).map(Size::label).filter(|l| !l.is_empty()),
    };
    if let Some(size) = size {
        spans.push(Span::styled(format!("  {size}"), yellow()));
    }
    match &download.state {
        DownloadState::Done(path) => spans.push(Span::styled(format!("  {}", path.display()), muted())),
        DownloadState::Failed(error) => spans.push(Span::styled(format!("  {error}"), red())),
        _ => {}
    }
    ListItem::new(Line::from(spans))
}

fn profile_row<'a>(state: &State, icons: &Icons, spec: &'a str) -> ListItem<'a> {
    let current = if spec == state.config.session.browser && state.config.session.cookies_file.is_empty() {
        "● "
    } else {
        "  "
    };
    let label = if spec.is_empty() {
        state.lang().pick("Sin sesión", "Not logged in").to_owned()
    } else {
        session::label(spec)
    };
    let mut spans = vec![
        Span::styled(format!(" {current}"), green()),
        Span::raw(format!("{} ", icons.user)),
        Span::styled(label, fg()),
    ];
    if let Some(&used) = state.browsers_used.get(spec) {
        let (date, age) = date_labels(used, state.clock, state.lang());
        let last = state.lang().pick("último uso", "last used");
        spans.push(Span::styled(format!("  · {last} {date} ({age})"), muted()));
    }
    ListItem::new(Line::from(spans))
}

/// The text of each little search tab: its number, what was asked and where it looks.
fn search_tab_labels(state: &State) -> Vec<String> {
    state
        .amule_tabs
        .iter()
        .enumerate()
        .map(|(i, tab)| {
            let (query, kind) = if i == state.amule_tab_at { (&state.amule_query, state.amule_kind) } else { (&tab.query, tab.kind) };
            let query = if query.is_empty() { state.lang().pick("nueva", "new").to_owned() } else { truncate(query, 18) };
            format!(" {} {query} · {} ", i + 1, amule_kind_label(kind, state.lang()))
        })
        .collect()
}

/// The row of little search tabs on top of the results, when there is room for it.
fn search_strip(rest: Rect) -> Option<Rect> {
    (rest.height > 4).then(|| Rect::new(rest.x, rest.y, rest.width, 1))
}

fn amule_kind_label(kind: crate::amule::SearchKind, lang: Lang) -> &'static str {
    use crate::amule::SearchKind as K;
    match kind {
        K::Local => lang.pick("mi servidor", "my server"),
        K::Global => lang.pick("todos los servidores", "all servers"),
        K::Kad => "Kad",
    }
}

/// 54874 → "54.9k", 24787884 → "24.8M".
fn short(n: u64) -> String {
    match n {
        0..=9_999 => n.to_string(),
        10_000..=999_999 => format!("{:.1}k", n as f64 / 1e3),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

/// An eD2k server: a mark if the daemon is on it, its people, files, answer time and address, then its name.
fn amule_server_row(server: &crate::amule::Server, on: bool, lang: Lang) -> ListItem<'static> {
    let (mark, style) = if on { ("●", green()) } else { ("○", muted()) };
    ListItem::new(Line::from(vec![
        Span::styled(format!(" {mark} "), Style::new().fg(style).bold()),
        Span::styled(format!("{:>6} {} ", short(server.users), lang.pick("usuarios", "users")), fg()),
        Span::styled(format!("{:>6} {} ", short(server.files), lang.pick("archivos", "files")), muted()),
        Span::styled(format!("{:>5}ms ", server.ping), if server.ping == 0 { muted() } else if server.ping < 300 { green() } else { yellow() }),
        Span::styled(format!("{:<22}", server.address()), muted()),
        Span::styled(server.name.clone(), if on { green() } else { fg() }),
    ]))
}

/// A file a search found: how many have it, its size and name.
/// A finished file: what kind it is, how big, and its name.
fn amule_done_row(file: &crate::media::LocalFile, marked: bool, lang: Lang) -> ListItem<'static> {
    ListItem::new(Line::from(vec![
        if marked { Span::styled(" ✗ ", Style::new().fg(red()).bold()) } else { Span::styled(" ✓ ", Style::new().fg(green()).bold()) },
        Span::styled(format!("{:>10}  ", bytes_label(file.size)), muted()),
        Span::styled(format!("{:<7}", crate::amule::FileType::of(&file.name).label(lang)), Style::new().fg(cyan())),
        Span::styled(file.name.clone(), fg()),
    ]))
}

fn amule_result_row(file: &crate::amule::SearchResult, lang: Lang) -> ListItem<'static> {
    let (mark, style) = if file.known { ("✓", muted()) } else { (" ", fg()) };
    ListItem::new(Line::from(vec![
        Span::styled(format!(" {mark} "), Style::new().fg(green()).bold()),
        Span::styled(
            format!("{:>5} {} ", file.sources, lang.pick("fuentes", "sources")),
            if file.sources >= 5 { green() } else { muted() },
        ),
        Span::styled(format!("{:>10}  ", bytes_label(file.size)), muted()),
        Span::styled(format!("{:<7}", crate::amule::FileType::of(&file.name).label(lang)), Style::new().fg(cyan())),
        Span::styled(file.name.clone(), style),
    ]))
}

/// The Settings tab of aMule: what it says about itself, the two folders to change, two actions.
fn amule_setting_rows(state: &State, overview: Option<&crate::amule::Overview>) -> Vec<ListItem<'static>> {
    let lang = state.lang();
    let unknown = lang.pick("(leyendo…)", "(reading…)").to_owned();
    let row = |label: &str, value: String, editable: bool| {
        ListItem::new(Line::from(vec![
            Span::styled(format!(" {label:<30}"), if editable { fg() } else { muted() }),
            Span::styled(value, if editable { green() } else { fg() }),
        ]))
    };
    let yes_no = |on: bool| if on { lang.pick("sí", "yes") } else { lang.pick("no", "no") };
    let limit = |kib: u64| if kib == 0 { lang.pick("sin límite", "unlimited").to_owned() } else { format!("{kib} KiB/s") };
    let (networks, speeds, incoming, temp, connected) = match overview {
        Some(o) => {
            let c = &o.status.connection;
            (
                format!("ed2k: {}{} · Kad: {}", yes_no(c.ed2k_connected), c.server.as_ref().map_or(String::new(), |s| format!(" ({})", s.name)), yes_no(c.kad_connected)),
                format!(
                    "⬇ {}/s ({})  ⬆ {}/s ({})",
                    bytes_label(o.status.download_speed),
                    limit(o.status.download_limit),
                    bytes_label(o.status.upload_speed),
                    limit(o.status.upload_limit)
                ),
                o.dirs.incoming.clone(),
                o.dirs.temp.clone(),
                c.ed2k_connected || c.kad_connected,
            )
        }
        None => (unknown.clone(), unknown.clone(), unknown.clone(), unknown, false),
    };
    vec![
        row(lang.pick("Dirección (config.toml)", "Address (config.toml)"), state.config.amule.address.clone(), false),
        row(lang.pick("Redes", "Networks"), networks, false),
        row(lang.pick("Velocidad (límite)", "Speed (limit)"), speeds, false),
        row(lang.pick("Carpeta de descargas  ✎", "Download folder  ✎"), incoming, true),
        row(lang.pick("Carpeta de temporales  ✎", "Temporary folder  ✎"), temp, true),
        row(
            if connected { lang.pick("▶ Desconectar de las redes", "▶ Disconnect from the networks") } else { lang.pick("▶ Conectar a las redes", "▶ Connect to the networks") },
            String::new(),
            true,
        ),
        row(lang.pick("▶ Quitar las terminadas de la lista", "▶ Clear the finished ones from the list"), String::new(), true),
    ]
}

/// A download of aMule: how far it is, a bar, size, speed and sources, then its name.
fn amule_row(download: &crate::amule::Download, lang: Lang) -> ListItem<'static> {
    use crate::amule::DownloadStatus as S;
    const BAR: usize = 24;
    let (icon, color) = match download.status {
        S::Complete => ("✓", green()),
        S::Paused => ("⏸", muted()),
        S::Error | S::Insufficient => ("✗", red()),
        S::Hashing | S::WaitingForHash | S::Completing => ("…", yellow()),
        _ if download.speed > 0 => ("⬇", yellow()),
        _ => ("·", muted()),
    };
    let done = (download.progress() * BAR as f64) as usize;
    let eta = download.eta().map_or_else(String::new, |s| clock(s.min(359_999) as u32));
    let mut spans = vec![Span::styled(format!(" {icon} {:>5.1}% ", download.progress() * 100.0), Style::new().fg(color).bold())];
    // A thick bar: full blocks for what is done, light ones for what is left.
    spans.extend((0..done.min(BAR)).map(|i| Span::styled("█", gradient(i, BAR))));
    spans.push(Span::styled("░".repeat(BAR - done.min(BAR)), rule()));
    spans.push(Span::styled(
        format!(
            " {:>9} {:>10} {:>8} {}{} ",
            bytes_label(download.size),
            if download.speed > 0 { format!("{}/s", bytes_label(download.speed)) } else { String::new() },
            eta,
            download.sources,
            lang.pick(" fuentes", " sources"),
        ),
        muted(),
    ));
    spans.push(Span::styled(download.name.clone(), if download.paused { muted() } else { fg() }));
    ListItem::new(Line::from(spans))
}

/// A thing in the trash: how much room it takes, when it went in, its name and where it came from.
fn trash_row(entry: &crate::trashbin::Entry, now: i64, lang: Lang, marked: bool) -> ListItem<'_> {
    let (_, age) = date_labels(entry.deleted, now, lang);
    let size = if entry.size > 0 { bytes_label(entry.size) } else { "—".into() };
    ListItem::new(Line::from(vec![
        Span::styled(if marked { "✗" } else { " " }, Style::new().fg(red()).bold()),
        Span::styled(format!("{size:>9}  "), size_color(entry.size)),
        Span::styled(format!("{age:<6} "), muted()),
        Span::styled(entry.name.as_str(), fg()),
        Span::styled(format!("  ← {}", entry.folder), muted()),
    ]))
}

fn file_row<'a>(
    icons: &Icons,
    file: &'a LocalFile,
    kind: MediaKind,
    marked: bool,
    folder_width: usize,
    name_width: usize,
) -> ListItem<'a> {
    let icon = match kind {
        MediaKind::Video => icons.section(Section::MisVideos),
        MediaKind::Music => icons.section(Section::MiMusica),
    };
    ListItem::new(Line::from(vec![
        Span::styled(if marked { "✗" } else { " " }, Style::new().fg(red()).bold()),
        Span::raw(format!("{icon} ")),
        Span::styled(format!("{} ", pad(&file.folder, folder_width)), muted()),
        Span::styled(
            format!("{:>8}  ", if file.size > 0 { bytes_label(file.size) } else { String::new() }),
            size_color(file.size),
        ),
        Span::styled(readable_name(&file.name, name_width), fg()),
    ]))
}

/// Light files green, then yellow, orange and red for the heavy ones.
fn size_color(bytes: u64) -> Color {
    const MB: u64 = 1 << 20;
    match bytes {
        0 => muted(),
        b if b < 500 * MB => green(),
        b if b < 2048 * MB => yellow(),
        b if b < 4096 * MB => orange(),
        _ => red(),
    }
}

/// A release name (`Show.1x01.Title.WEB-DL`) with spaces instead of dots, cut
/// in the middle with `…` to fit `width` cells, so the end still shows.
fn readable_name(name: &str, width: usize) -> String {
    let name =
        if !name.contains(' ') && name.matches('.').count() >= 3 { name.replace('.', " ") } else { name.to_owned() };
    let chars: Vec<char> = name.chars().collect();
    if width < 8 || chars.len() <= width {
        return name;
    }
    let keep = width - 1;
    let head = keep * 3 / 5;
    let tail = keep - head;
    let (start, end): (String, String) = (chars[..head].iter().collect(), chars[chars.len() - tail..].iter().collect());
    format!("{}…{}", start.trim_end(), end.trim_start())
}

/// A page of the settings: its name and what is inside.
fn group_row(state: &State, icons: &Icons, group: SettingsGroup) -> ListItem<'static> {
    let lang = state.lang();
    let icon = icons.setting(match group {
        SettingsGroup::Account => Setting::Browser,
        SettingsGroup::Playback => Setting::VideoMode,
        SettingsGroup::Lists => Setting::HideWatched,
        SettingsGroup::Look => Setting::Theme,
        SettingsGroup::Files => Setting::DownloadDir,
        SettingsGroup::App => Setting::CheckUpdates,
    });
    let inside: Vec<&str> = group.settings().iter().take(3).map(|s| s.label(lang)).collect();
    ListItem::new(Line::from(vec![
        Span::raw(format!(" {icon} ")),
        Span::styled(pad_cells(group.label(lang), 28), Style::new().fg(fg()).bold()),
        Span::styled(format!("{} …", inside.join(" · ")), muted()),
    ]))
}

fn setting_row(state: &State, icon: &str, setting: Setting) -> ListItem<'static> {
    let value = state.setting_value(setting);
    let label = setting.label(state.lang());
    let width = (Span::raw(label).width() + 1).max(44);
    let mut spans = vec![Span::raw(format!(" {icon} ")), Span::styled(pad_cells(label, width), fg())];
    if !value.is_empty() {
        spans.push(Span::styled(value, Style::new().fg(yellow()).bold()));
    }
    ListItem::new(Line::from(spans))
}

fn draw_status(frame: &mut Frame, state: &State, icons: &Icons, view: &View, area: Rect) {
    // Stays until it is installed: the message at start is soon replaced.
    let news = state.update.as_ref().map_or_else(String::new, |u| format!("⬆ {}  ", u.version));
    let right = format!(
        "{news}{} {}  {} {} ",
        icons.user,
        state.session_label(),
        icons.language,
        language_label(state.config.player.language, state.lang())
    );
    let right_width = Span::raw(right.as_str()).width() as u16 + 1;
    let [left_area, right_area] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(right_width)]).areas(area);
    let left = match &state.loading {
        Some(title) => {
            Paragraph::new(format!(" {}", loading_text(title, view.loading.unwrap_or_default(), state.lang())))
                .fg(yellow())
        }
        None => Paragraph::new(format!(" {}", state.status)).fg(fg()),
    };
    // A shaded bar, so it reads apart from the keys below it.
    frame.render_widget(Block::new().bg(highlight()), area);
    frame.render_widget(left, left_area);
    frame.render_widget(Paragraph::new(right).fg(blue()).alignment(Alignment::Right), right_area);
}

/// Keys that work right now, each with what it does.
pub fn hints(state: &State) -> Vec<(String, &'static str)> {
    let lang = state.lang();
    let rows = |table| keymap::rows(table, lang);
    let key = |k: &str, es, en| (k.to_string(), lang.pick(es, en));
    // Global commands are two keys: Ctrl+y, let go, then the letter.
    let all_keys = key("Ctrl+y + ?", "todos los atajos", "every shortcut");
    // `s` asks before unsubscribing; it says so when it will.
    let subscribe = if state.selected_channel().is_some_and(|(id, ..)| state.subs.contains(&id)) {
        key("s", "desuscribirse (pide confirmar)", "unsubscribe (asks first)")
    } else {
        key("s", "suscribirse", "subscribe")
    };
    let mut hints = if let Some(Confirm::DownloadAs(_)) = &state.confirm {
        vec![
            key("1-8", "elegir la calidad", "pick the quality"),
            key(lang.pick("otra tecla", "other key"), "cancelar", "cancel"),
        ]
    } else if let Some(Confirm::Summary { .. }) = &state.confirm {
        vec![
            key(lang.pick("s", "y"), "guardar como .md", "save as .md"),
            key(lang.pick("otra tecla", "other key"), "cerrar", "close"),
        ]
    } else if let Some(confirm) = &state.confirm {
        let yes = match confirm {
            Confirm::Summary { .. } | Confirm::DownloadAs(_) => unreachable!("handled above"),
            Confirm::Unsubscribe { .. } => key(lang.pick("s", "y"), "sí, desuscribirme", "yes, unsubscribe"),
            Confirm::Trash(_) => key(lang.pick("s", "y"), "sí, a la papelera", "yes, to the trash"),
            Confirm::PurgeTrash { .. } => key(lang.pick("s", "y"), "sí, borrar para siempre", "yes, delete for good"),
            Confirm::CancelAmule { .. } => key(lang.pick("s", "y"), "sí, cancelarla y borrar lo bajado", "yes, cancel it and delete what it has"),
            Confirm::DeleteMusicList { .. } => key(lang.pick("s", "y"), "sí, borrar la lista", "yes, delete the list"),
            Confirm::Quit(_) => key(lang.pick("s", "y"), "sí, salir y cortarlas", "yes, quit and stop them"),
            Confirm::DeletePlaylist { .. } => key(lang.pick("s", "y"), "sí, borrarla", "yes, delete it"),
            Confirm::RemoveFromPlaylist { .. } => key(lang.pick("s", "y"), "sí, quitarlo", "yes, remove it"),
        };
        vec![yes, key(lang.pick("otra tecla", "other key"), "no", "no")]
    } else if state.help {
        vec![key(lang.pick("cualquier tecla", "any key"), "cerrar la ayuda", "close the help")]
    } else if state.context.is_some() {
        vec![
            key("↑ ↓", "elegir", "choose"),
            key(lang.pick("Enter / clic", "Enter / click"), "hacerlo", "do it"),
            key("Esc", "cerrar", "close"),
        ]
    } else if state.prefix {
        let mut keys = vec![key("Ctrl+y +", "ahora la tecla:", "now the key:")];
        keys.extend(keymap::prefix_rows(lang));
        return keys;
    } else if let Some(prompt) = &state.prompt {
        match prompt {
            Prompt::Videos { .. } | Prompt::Everything => rows(keymap::IN_SEARCH),
            Prompt::Filter => vec![
                key("Enter", "dejar el filtro", "keep the filter"),
                key("Esc", "quitar el filtro", "clear the filter"),
            ],
            _ => vec![key("Enter", "aceptar", "accept"), key("Esc", "cancelar", "cancel")],
        }
    } else if state.key_context().related {
        vec![
            key("Enter", "ver", "play"),
            key("↑ ↓", "elegir", "choose"),
            key("Tab", "volver al video", "back to the video"),
            key("l / w", "ver después / en YouTube", "watch later / on YouTube"),
            key("c", "canal", "channel"),
            if state.active_tab().is_some_and(|t| t.playback_failed) {
                key(lang.pick("espacio", "space"), "reintentar", "retry")
            } else if state.active_tab().is_some_and(|t| t.ended) {
                key(lang.pick("espacio", "space"), "volver a verlo", "play it again")
            } else {
                key(lang.pick("espacio", "space"), "pausa", "pause")
            },
        ]
    } else if state.active_tab().is_some() {
        let mut keys = rows(keymap::IN_TAB);
        // The two menus go first: they lead to everything else.
        let menus = |k: &(String, &str)| k.0 == "o" || k.0 == "M";
        let (first, rest): (Vec<_>, Vec<_>) = keys.drain(..).partition(menus);
        keys = rest;
        keys.splice(1..1, first);
        keys.insert(3, key("Ctrl+y + x", "cerrar la pestaña", "close the tab"));
        if state.related_shown().is_some() {
            keys.insert(0, key("Tab", "A continuación", "Up next"));
        }
        if state.active_tab().is_some_and(|t| t.playback_failed) {
            keys.insert(0, key("Enter", "reintentar", "retry"));
        } else if state.active_tab().is_some_and(|t| t.ended) {
            keys.insert(0, key("Enter", "volver a verlo", "play it again"));
        }
        keys.extend(rows(keymap::ON_VIDEO));
        keys
    } else if state.focus == Focus::Menu || state.listing().is_none() {
        rows(keymap::IN_MENU)
    } else {
        let back = key("Esc", "volver", "back");
        match state.listing().map(|l| &l.items) {
            Some(Items::Videos(_)) if state.listing().is_some_and(|l| l.all.is_some()) => {
                let home = state.listing().filter(|l| l.home).map(|_| {
                    if state.config.ui.home_all {
                        key("t", "solo mis canales", "only my channels")
                    } else {
                        key("t", "todo, como YouTube", "all, as on YouTube")
                    }
                });
                let mut keys = vec![
                    key("Enter", "ver", "play"),
                    if state.show_watched {
                        key("v", "ocultar vistos", "hide watched")
                    } else {
                        key("v", "mostrar vistos", "show watched")
                    },
                    key("l / w", "ver después / en YouTube", "watch later / on YouTube"),
                    key("a", "solo audio", "sound only"),
                    subscribe.clone(),
                    key("g", "me gusta", "like"),
                    key("d", "descargar", "download"),
                    key("c", "canal", "channel"),
                    key("/", "buscar", "search"),
                    back,
                ];
                if let Some(home) = home {
                    keys.insert(1, home);
                }
                keys
            }
            Some(Items::Videos(_)) if state.listing().is_some_and(|l| l.kind == ListKind::History) => vec![
                key("Enter", "ver (sigue donde lo dejaste)", "play (resumes where you left)"),
                key("/", "buscar en el historial", "search the history"),
                key("x", "quitar del historial", "remove from history"),
                key("l / w", "ver después / en YouTube", "watch later / on YouTube"),
                key("c", "canal", "channel"),
                back,
            ],
            Some(Items::Videos(_)) if state.my_playlist_open().is_some() => vec![
                key("Enter", "ver", "play"),
                key("x", "quitar de la lista (pide confirmar)", "remove from the list (asks first)"),
                key("l / w", "ver después / en YouTube", "watch later / on YouTube"),
                back,
            ],
            Some(Items::Videos(_)) => vec![
                key("Enter", "ver", "play"),
                key("l / w", "ver después / en YouTube", "watch later / on YouTube"),
                key("a", "solo audio", "sound only"),
                subscribe.clone(),
                key("g", "me gusta", "like"),
                key("d", "descargar", "download"),
                key("c", "canal", "channel"),
                key("/", "buscar", "search"),
                back,
            ],
            Some(Items::Channels(_)) => vec![key("Enter", "ver sus videos", "its videos"), subscribe, back],
            Some(Items::Results(_)) => vec![key("Enter", "abrir", "open"), subscribe, back],
            Some(Items::Profiles(_)) => vec![key("Enter", "usar esta sesión", "use this login"), back],
            Some(Items::Playlists(_)) if state.listing().is_some_and(|l| l.kind == ListKind::MusicLists) => vec![
                key("Enter", "abrir la lista", "open the playlist"),
                key("x", "borrar la lista (las canciones quedan)", "delete the list (the songs stay)"),
                back,
            ],
            Some(Items::Playlists(_)) if !state.my_playlists_shown() => {
                vec![key("Enter", "ver sus videos", "its videos"), back]
            }
            Some(Items::Playlists(_)) => vec![
                key("Enter", "ver sus videos", "its videos"),
                key("x", "borrar la lista (pide confirmar)", "delete the playlist (asks first)"),
                back,
            ],
            Some(Items::Files(..)) if state.listing().is_some_and(|l| matches!(l.kind, ListKind::MusicList(_))) => vec![
                key("Enter", "escuchar desde esta canción", "play from this song"),
                key("x", "quitar de la lista (el archivo queda)", "take off the list (the file stays)"),
                key("p", "añadir a otra lista", "add to another playlist"),
                back,
            ],
            Some(Items::Files(_, kind)) => {
                let mut keys = vec![
                match kind {
                    MediaKind::Music => key("Enter", "escuchar desde esta canción", "play from this song"),
                    MediaKind::Video => key("Enter", "ver", "play"),
                },
                key("m", "mover a otra carpeta", "move to another folder"),
                key("r", "renombrar", "rename"),
                key("/", "filtrar la lista", "filter the list"),
                key("o", "ordenar: carpeta / nombre / peso", "sort: folder / name / size"),
                // Several files: mark them first, then `x` sends them all.
                if state.marked_files().is_empty() {
                    key(lang.pick("espacio", "space"), "marcar varios", "mark several")
                } else {
                    key(lang.pick("espacio", "space"), "marcar / desmarcar", "mark / unmark")
                },
                if state.marked_files().is_empty() {
                    key("x", "este a la papelera (pide confirmar)", "this one to the trash (asks first)")
                } else {
                    key("x", "los marcados a la papelera (pide confirmar)", "the marked ones to the trash (asks first)")
                },
                back,
            ];
                if *kind == MediaKind::Music {
                    keys.insert(1, key("p", "añadir a una lista de música", "add to a music playlist"));
                }
                keys
            }
            Some(Items::AmuleDone(_)) => vec![
                key("Enter", "reproducirlo acá (video o música) o ver dónde está", "play it here (video or music), or see where it is"),
                key("x", "mandarlo a la papelera (se rescata o se borra allá)", "send it to the trash (restore or delete it there)"),
                key("espacio", "marcar varios", "mark several"),
                back,
            ],
            Some(Items::AmuleSearch(_)) => vec![
                key("/", "buscar archivos (eD2k o Kad)", "search for files (eD2k or Kad)"),
                key("/", "cada búsqueda abre su solapa abajo", "each search opens its own tab below"),
                key("[ ]", "cambiar de búsqueda", "switch search"),
                key("x", "cerrar esta búsqueda", "close this search"),
                key("t", "dónde buscar: mi servidor, todos o Kad", "where to look: my server, all or Kad"),
                key("o", "ordenar: fuentes, tamaño, nombre o tipo", "sort: sources, size, name or type"),
                key("Enter", "descargar el archivo elegido", "download the selected file"),
                back,
            ],
            Some(Items::AmuleServers(..)) if !state.amule_guide_showing() => vec![
                key("Enter", "conectarse a este servidor", "connect to this server"),
                key("R", "bajar la lista de servidores otra vez", "download the server list again"),
                key("o", "ordenar: usuarios, archivos, ping o nombre", "sort: users, files, ping or name"),
                key("n", "agregar un servidor (ip:puerto)", "add a server (ip:port)"),
                key("x", "quitar el servidor de la lista", "remove the server from the list"),
                back,
            ],
            Some(Items::AmuleSettings(_)) => vec![
                key("Enter", "cambiar la carpeta, conectar o limpiar", "change the folder, connect or clear"),
                back,
            ],
            Some(Items::Amule(_) | Items::AmuleServers(..)) if state.amule_guide_showing() => vec![
                key("Enter", "configurar y arrancar el daemon de aMule", "set up and start the aMule daemon"),
                key("Y", "copiar el comando para pegarlo en una terminal", "copy the command to paste in a terminal"),
                key("Ctrl+y r", "revisar de nuevo", "check again"),
                back,
            ],
            Some(Items::Amule(_)) => vec![
                key("Enter", "pausar o reanudar; si terminó, la reproduce acá", "pause or resume; once finished, plays it here"),
                key("n", "añadir un link ed2k://", "add an ed2k:// link"),
                key("o", "ordenar: la cola, avance, velocidad o nombre", "sort: the queue, progress, speed or name"),
                key("x", "cancelar la descarga (pide confirmar)", "cancel the download (asks first)"),
                key("Ctrl+y r", "leerla otra vez (se refresca sola)", "read it again (it refreshes by itself)"),
                back,
            ],
            Some(Items::Trash(_)) => vec![
                key("espacio", "marcar varios", "mark several"),
                key("Enter", "devolver a su lugar", "put back where it was"),
                key("x", "borrar esto para siempre (pide confirmar)", "delete this for good (asks first)"),
                key("E", "vaciar toda la papelera (pide confirmar)", "empty the whole trash (asks first)"),
                key("Ctrl+y r", "leerla otra vez", "read it again"),
                back,
            ],
            Some(Items::Downloads(downloads)) => {
                let selected = state.listing().and_then(|l| downloads.get(l.selected)).map(|d| &d.state);
                let mut keys = Vec::new();
                match selected {
                    Some(DownloadState::Running { .. }) => {
                        keys.push(key("x", "cancelar la descarga", "cancel the download"))
                    }
                    Some(DownloadState::Done(_)) => {
                        keys.push(key("Enter", "ver", "play"));
                        keys.push(key("m", "mover a otra carpeta", "move to another folder"));
                        keys.push(key("r", "renombrar", "rename"));
                        keys.push(key(
                            "x",
                            "quitar de la lista (el archivo queda)",
                            "take off the list (the file stays)",
                        ));
                    }
                    Some(_) => keys.push(key("x", "quitar de la lista", "take off the list")),
                    None => {}
                }
                keys.push(key("/", "filtrar la lista", "filter the list"));
                keys.push(back);
                keys
            }
            Some(Items::About) => vec![back],
            Some(Items::System) => vec![key("Enter", "revisar de nuevo", "check again"), back],
            _ => vec![key("Enter", "cambiar / abrir", "change / open"), back],
        }
    };
    hints.push(all_keys);
    hints
}

/// As many hints as fit in the line, whole; the last one (`Ctrl+y + ?`, every
/// shortcut) is always kept.
fn draw_hints(frame: &mut Frame, hints: &[(String, &str)], area: Rect) {
    let hint = |(key, description): &(String, &str)| {
        [
            Span::styled(format!(" {key} "), Style::new().fg(cyan()).bg(highlight()).bold()),
            Span::styled(format!(" {description}  "), muted()),
        ]
    };
    let width = |spans: &[Span]| spans.iter().map(Span::width).sum::<usize>();
    let Some((last, rest)) = hints.split_last() else { return };
    let last = hint(last);
    let mut spans = vec![Span::raw(" ")];
    let room = (area.width as usize).saturating_sub(width(&last) + 1);
    for h in rest {
        let next = hint(h);
        if width(&spans) + width(&next) > room {
            break;
        }
        spans.extend(next);
    }
    spans.extend(last);
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

/// Where the help or the confirmation dialog is drawn, if one is open.
pub fn dialog_area(state: &State, screen: Rect) -> Option<Rect> {
    if state.help {
        Some(help_area(screen, state.lang()))
    } else {
        state.confirm.as_ref().map(|_| centered(screen, 56, 5))
    }
}

/// The help screen's two balanced columns, so everything fits on a laptop screen.
type HelpSection = (&'static str, Vec<(String, &'static str)>);

/// The help's sections in two columns of about the same height.
fn help_columns(lang: Lang) -> (Vec<HelpSection>, Vec<HelpSection>) {
    let mut sections = keymap::help(lang);
    let sizes: Vec<usize> = sections.iter().map(|(_, rows)| help_box_height(rows.len()) as usize).collect();
    let split =
        (1..sections.len()).min_by_key(|&k| sizes[..k].iter().sum::<usize>().max(sizes[k..].iter().sum())).unwrap_or(1);
    let right = sections.split_off(split);
    (sections, right)
}

/// A section's box: its rows between two border lines.
fn help_box_height(rows: usize) -> u16 {
    rows as u16 + 2
}

fn help_column_height(sections: &[HelpSection]) -> u16 {
    sections.iter().map(|(_, rows)| help_box_height(rows.len())).sum()
}

/// The help's size: the taller column inside the outer border.
fn help_area(screen: Rect, lang: Lang) -> Rect {
    let (left, right) = help_columns(lang);
    centered(screen, 118, help_column_height(&left).max(help_column_height(&right)) + 2)
}

fn draw_help(frame: &mut Frame, lang: Lang) {
    let (left, right) = help_columns(lang);
    let area = help_area(frame.area(), lang);
    frame.render_widget(Clear, area);
    let title =
        lang.pick(" ⌨  Atajos de teclado · cualquier tecla cierra ", " ⌨  Keyboard shortcuts · any key closes ");
    let block = panel(title, magenta());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let columns: [Rect; 2] = Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)]).spacing(1).areas(inner);
    for (sections, column) in [left, right].iter().zip(columns) {
        let heights = sections.iter().map(|(_, rows)| Constraint::Length(help_box_height(rows.len())));
        for ((title, rows), cell) in sections.iter().zip(Layout::vertical(heights).split(column).iter()) {
            draw_help_section(frame, title, rows, *cell);
        }
    }
    // Under the panel, when the screen has room: the latest improvements and where to help.
    let below = Rect { x: area.x, y: area.bottom(), width: area.width, height: 1 };
    if below.bottom() <= frame.area().bottom() {
        let line = Line::from(vec![
            Span::styled(format!(" ★ {} ", RELEASES[0].0), Style::new().fg(green()).bold()),
            Span::styled(
                lang.pick(
                    "clips · grupos · resumen IA · calidad al descargar · reintento",
                    "clips · groups · AI summary · download quality · retry",
                ),
                fg(),
            ),
            Span::styled("   ⭐ ", Style::new().fg(yellow()).bold()),
            Span::styled(env!("CARGO_PKG_REPOSITORY"), cyan()),
            Span::styled(lang.pick("  · más en Acerca de", "  · more in About"), muted()),
        ]);
        frame.render_widget(Paragraph::new(line).alignment(Alignment::Center), below);
    }
}

/// One section of the help in its own box: keys aligned, then what they do.
fn draw_help_section(frame: &mut Frame, title: &str, rows: &[(String, &'static str)], area: Rect) {
    let width = rows.iter().map(|(keys, _)| Span::raw(keys.as_str()).width()).max().unwrap_or(0) + 2;
    let lines: Vec<Line> = rows
        .iter()
        .map(|(keys, description)| {
            Line::from(vec![
                Span::styled(format!(" {}", pad_cells(keys, width)), Style::new().fg(cyan()).bold()),
                Span::styled(*description, fg()),
            ])
        })
        .collect();
    let block = Block::bordered()
        .border_type(border().border_type())
        .border_style(Style::new().fg(rule()))
        .title(Line::from(format!(" {title} ")).fg(blue()).bold());
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

/// The summary of a video: wrapped text on a wide panel.
fn draw_summary(frame: &mut Frame, title: &str, text: &str, lang: Lang) {
    let screen = frame.area();
    let width = screen.width.min(100);
    let inner = usize::from(width.saturating_sub(4)).max(1);
    let mut lines: Vec<Line> = text.lines().map(|l| Line::from(l.to_owned())).collect();
    let wrapped: usize = text.lines().map(|l| l.chars().count().max(1).div_ceil(inner)).sum();
    lines.push(Line::from(""));
    lines.push(Line::from(lang.pick("s guarda como .md · otra tecla cierra", "y saves as .md · other key closes")).fg(muted()));
    let height = (wrapped as u16 + 4).min(screen.height);
    let area = centered(screen, width, height);
    let block = panel(format!(" ✨ {} ", truncate(title, usize::from(width).saturating_sub(10))), magenta());
    frame.render_widget(Clear, area);
    frame.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }).block(block), area);
}

/// `D`: the qualities a video can be downloaded in, one number key each.
fn draw_download_menu(frame: &mut Frame, video: &Video, choices: &[DownloadQuality], known: bool, lang: Lang) {
    let mut lines = vec![Line::from(truncate(&video.title, 50)).fg(magenta()), Line::from("")];
    lines.extend(choices.iter().enumerate().map(|(i, q)| {
        Line::from(vec![Span::styled(format!(" {} ", i + 1), Style::new().fg(yellow()).bold()), Span::raw(q.label(lang))])
    }));
    lines.push(Line::from(""));
    if !known {
        lines.push(Line::from(lang.pick("buscando qué resoluciones tiene…", "looking up its resolutions…")).fg(muted()));
    }
    lines.push(Line::from(lang.pick("número elige · otra tecla cancela", "number picks · other key cancels")).fg(muted()));
    let area = centered(frame.area(), 56, lines.len() as u16 + 2);
    let title = format!(" ⬇ {} ", lang.pick("Descargar como", "Download as"));
    frame.render_widget(Clear, area);
    frame.render_widget(Paragraph::new(lines).block(panel(title, blue())), area);
}

fn draw_confirm(frame: &mut Frame, state: &State, confirm: &Confirm, lang: Lang) {
    if let Confirm::Summary { title, text } = confirm {
        return draw_summary(frame, title, text, lang);
    }
    if let Confirm::DownloadAs(video) = confirm {
        return draw_download_menu(frame, video, &state.download_menu(&video.id), state.originals.contains_key(&video.id), lang);
    }
    let area = centered(frame.area(), 56, 5);
    let question = match confirm {
        Confirm::Summary { .. } | Confirm::DownloadAs(_) => unreachable!("drawn above"),
        Confirm::Unsubscribe { name, .. } => Line::from(vec![
            Span::raw(lang.pick("¿Desuscribirte de ", "Unsubscribe from ")),
            Span::styled(name.as_str(), Style::new().fg(magenta()).bold()),
            Span::raw("?"),
        ]),
        Confirm::Quit(n) => Line::from(vec![
            Span::raw(lang.pick("Hay ", "There are ")),
            Span::styled(n.to_string(), Style::new().fg(magenta()).bold()),
            Span::raw(lang.pick(" descargas en curso. ¿Salir igual?", " downloads running. Quit anyway?")),
        ]),
        Confirm::DeletePlaylist { title, .. } => Line::from(vec![
            Span::raw(lang.pick("¿Borrar de YouTube la lista ", "Delete the playlist ")),
            Span::styled(truncate(title, 24), Style::new().fg(magenta()).bold()),
            Span::raw(lang.pick("?", " from YouTube?")),
        ]),
        Confirm::RemoveFromPlaylist { title, .. } => Line::from(vec![
            Span::raw(lang.pick("¿Quitar de la lista ", "Remove from the list ")),
            Span::styled(truncate(title, 24), Style::new().fg(magenta()).bold()),
            Span::raw("?"),
        ]),
        Confirm::DeleteMusicList { name, .. } => Line::from(vec![
            Span::raw(lang.pick("¿Borrar la lista ", "Delete the playlist ")),
            Span::styled(truncate(name, 30), Style::new().fg(magenta()).bold()),
            Span::raw(lang.pick(" (las canciones quedan)?", " (the songs stay)?")),
        ]),
        Confirm::CancelAmule { name, .. } => Line::from(vec![
            Span::raw(lang.pick("¿Cancelar la descarga ", "Cancel the download ")),
            Span::styled(truncate(name, 28), Style::new().fg(red()).bold()),
            Span::raw("?"),
        ]),
        Confirm::PurgeTrash { what, bytes, .. } => Line::from(vec![
            Span::raw(lang.pick("¿Borrar para siempre ", "Delete for good ")),
            Span::styled(truncate(what, 28), Style::new().fg(red()).bold()),
            Span::raw(if *bytes > 0 { format!(" ({})?", bytes_label(*bytes)) } else { "?".into() }),
        ]),
        Confirm::Trash(paths) => {
            let what = match paths.as_slice() {
                [one] => one.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                many => format!("{} {}", many.len(), lang.pick("archivos", "files")),
            };
            Line::from(vec![
                Span::raw(lang.pick("¿Mandar a la papelera ", "Move to the trash ")),
                Span::styled(truncate(&what, 30), Style::new().fg(magenta()).bold()),
                Span::raw("?"),
            ])
        }
    };
    let lines = vec![
        Line::from(""),
        question,
        Line::from(lang.pick("s = sí · cualquier otra tecla = no", "y = yes · any other key = no")).fg(muted()),
    ];
    let title = lang.pick(" Confirmar ", " Confirm ");
    frame.render_widget(Clear, area);
    frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center).block(panel(title, red())), area);
}

/// "tubetui" in big letters (toilet's smmono12 font, 5 cells a letter).
const LOGO: [&str; 7] = [
    "          ▗▖                    █  ",
    " ▐▌       ▐▌         ▐▌         ▀  ",
    "▐███ ▐▌ ▐▌▐▙█▙  ▟█▙ ▐███ ▐▌ ▐▌ ██  ",
    " ▐▌  ▐▌ ▐▌▐▛ ▜▌▐▙▄▟▌ ▐▌  ▐▌ ▐▌  █  ",
    " ▐▌  ▐▌ ▐▌▐▌ ▐▌▐▛▀▀▘ ▐▌  ▐▌ ▐▌  █  ",
    " ▐▙▄ ▐▙▄█▌▐█▄█▘▝█▄▄▌ ▐▙▄ ▐▙▄█▌▗▄█▄▖",
    "  ▀▀  ▀▀▝▘▝▘▀▘  ▝▀▀   ▀▀  ▀▀▝▘▝▀▀▀▘",
];
/// tubetui's mark: a terminal window with a play triangle and a prompt.
fn mark() -> Vec<Line<'static>> {
    const INNER: usize = 18;
    let edge =
        |left: &'static str, right: &'static str| Line::from(format!("{left}{}{right}", "─".repeat(INNER))).fg(blue());
    let side = |mut spans: Vec<Span<'static>>| {
        let used: usize = spans.iter().map(Span::width).sum();
        spans.push(Span::raw(" ".repeat(INNER.saturating_sub(used))));
        spans.insert(0, Span::styled("│", blue()));
        spans.push(Span::styled("│", blue()));
        Line::from(spans)
    };
    let dots = side(vec![
        Span::raw(" "),
        Span::styled("●", red()),
        Span::raw(" "),
        Span::styled("●", yellow()),
        Span::raw(" "),
        Span::styled("●", green()),
    ]);
    // The triangle in half blocks, three rows: top / bottom half widths 2-4, 6-6, 4-2.
    let triangle = [("██▄▄  ", cyan()), ("██████", blue()), ("██▀▀  ", magenta())];
    let mut lines = vec![edge("╭", "╮"), dots, edge("├", "┤")];
    for (row, (shape, color)) in triangle.into_iter().enumerate() {
        let mut spans = vec![Span::raw("   "), Span::styled(shape, color)];
        if row == 1 {
            spans.extend([
                Span::raw("  "),
                Span::styled("❯", Style::new().fg(magenta()).bold()),
                Span::styled("_", fg()),
            ]);
        }
        lines.push(side(spans));
    }
    lines.push(edge("╰", "╯"));
    lines
}

/// The logo for a moment when the app opens.
fn draw_splash(frame: &mut Frame, lang: Lang) {
    let area = frame.area();
    let tagline = lang.pick("YouTube en tu terminal", "YouTube in your terminal");
    let version = format!("v{}", env!("CARGO_PKG_VERSION"));
    let skip = lang.pick("cualquier tecla para seguir", "any key to go on");
    let text_width = LOGO.iter().map(|l| Span::raw(*l).width()).max().unwrap_or(0);
    let width = 20 + 2 + text_width as u16;
    if area.width < width || area.height < 12 {
        let line = Line::from(vec![
            Span::styled(" ❯_ ", Style::new().fg(Color::White).bg(magenta())),
            Span::raw(" tubetui").bold(),
        ]);
        frame.render_widget(Paragraph::new(line).alignment(Alignment::Center), centered(area, area.width, 1));
        return;
    }
    let mut lines: Vec<Line> = mark()
        .into_iter()
        .zip(LOGO)
        .map(|(button, text)| {
            // "tube" in the theme's text color, "tui" in the accent.
            let cut = text.char_indices().nth(20).map_or(text.len(), |(i, _)| i);
            let mut spans = button.spans.into_iter().map(|s| s.patch_style(button.style)).collect::<Vec<_>>();
            spans.push(Span::raw("  "));
            spans.push(Span::styled(&text[..cut], Style::new().fg(fg()).bold()));
            spans.push(Span::styled(&text[cut..], Style::new().fg(magenta()).bold()));
            Line::from(spans)
        })
        .collect();
    lines.push(Line::from(""));
    lines.push(
        Line::from(vec![
            Span::styled(tagline, Style::new().fg(blue())),
            Span::styled(format!("  {version}"), Style::new().fg(muted())),
        ])
        .centered(),
    );
    lines.push(Line::from(""));
    lines.push(Line::from(skip).fg(muted()).centered());
    let height = lines.len() as u16;
    frame.render_widget(Paragraph::new(lines), centered(area, width, height));
}

/// The right-click menu: each option with its key, the chosen one lit.
fn draw_context_menu(frame: &mut Frame, menu: &ContextMenu, lang: Lang) {
    let area = context_area(menu, frame.area());
    let block = panel(lang.pick(" Opciones ", " Options "), magenta());
    let width = usize::from(block.inner(area).width);
    let lines: Vec<Line> = menu
        .items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let gap = width.saturating_sub(Span::raw(item.label.as_ref()).width() + Span::raw(item.key).width() + 2);
            let line = Line::from(vec![
                Span::raw(format!(" {}{}", item.label, " ".repeat(gap))),
                Span::styled(format!("{} ", item.key), Style::new().fg(muted())),
            ]);
            if i == menu.selected { line.style(Style::new().bg(highlight()).fg(blue()).bold()) } else { line }
        })
        .collect();
    // A long menu (chapters, matches) scrolls to keep the selected line in sight.
    let rows = usize::from(block.inner(area).height).max(1);
    let offset = (menu.selected + 1).saturating_sub(rows) as u16;
    frame.render_widget(Clear, area);
    frame.render_widget(Paragraph::new(lines).block(block).scroll((offset, 0)), area);
}

/// What the system has and lacks, with the command that installs it.
fn draw_system(frame: &mut Frame, state: &State, area: Rect) {
    let lang = state.lang();
    let title = format!(" {} ", lang.pick("Revisión del sistema", "System check"));
    let block = panel(title, blue());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let Some((manager, checks)) = &state.system else {
        let wait = lang.pick("Revisando…", "Checking…");
        frame.render_widget(Paragraph::new(wait).fg(yellow()).alignment(Alignment::Center), inner);
        return;
    };
    let mut lines = vec![Line::from("")];
    let width = checks.iter().map(|c| c.tool.program().len()).max().unwrap_or(0) + 2;
    for check in checks {
        let (mark, color, note) = match (&check.found, check.outdated) {
            (Some(_), false) => ("✓", green(), String::new()),
            (Some((keyring, _)), true) if check.tool == Tool::Keyring => {
                let missing = if keyring.starts_with("KWALLET") { "kwallet-query" } else { "secretstorage" };
                (
                    "⚠",
                    yellow(),
                    format!(
                        "{}: {missing}",
                        lang.pick("yt-dlp no lo puede abrir, falta", "yt-dlp can't open it, missing")
                    ),
                )
            }
            (Some(_), true) => {
                ("⚠", yellow(), lang.pick("viejo: YouTube cambia seguido", "too old: YouTube changes often").into())
            }
            (None, _) if check.tool.required() => {
                ("✗", red(), lang.pick("falta · necesario", "missing · needed").into())
            }
            (None, _) => ("·", muted(), lang.pick("no está · opcional", "not installed · optional").into()),
        };
        let version = check.found.as_ref().and_then(|(_, v)| v.clone()).unwrap_or_default();
        let mut row = vec![
            Span::styled(format!("  {mark} "), Style::new().fg(color).bold()),
            Span::styled(pad(check.tool.program(), width), Style::new().fg(fg()).bold()),
            Span::styled(pad(&version, 16), muted()),
            Span::styled(check.tool.purpose().get(lang), fg()),
        ];
        if !note.is_empty() {
            row.push(Span::styled(format!("  ({note})"), color));
        }
        lines.push(Line::from(row));
        if let Some(fix) = &check.fix {
            lines.push(Line::from(vec![Span::raw(" ".repeat(width + 5)), Span::styled(fix.as_str(), cyan())]));
        } else if check.found.is_none() && check.tool != Tool::Amuled {
            let how =
                lang.pick("instalalo con el gestor de paquetes de tu sistema", "install it with your package manager");
            lines.push(Line::from(vec![Span::raw(" ".repeat(width + 5)), Span::styled(how, muted())]));
        }
    }
    if let Some(amuled) = checks.iter().find(|c| c.tool == Tool::Amuled) {
        lines.push(Line::from(""));
        let path = amuled.found.as_ref().map_or("$(command -v amuled)", |(p, _)| p.as_str());
        let version = amuled.found.as_ref().and_then(|(_, v)| v.as_deref()).unwrap_or("");
        let indent = |text: String| Line::from(vec![Span::raw("  "), Span::styled(text, cyan())]);
        if amuled.found.is_none() || version.starts_with("2.") {
            lines.push(indent(format!("aMule 3.x ({}): https://github.com/amule-org/amule/releases", lang.pick("mucho más rápido", "much faster"))));
        }
        let _ = path;
        lines.push(Line::from(format!("  {}", lang.pick("Para que arranque solo: Configuración → Archivos → P2P.", "To have it start by itself: Settings → Files → P2P."))).fg(muted()));
    }
    lines.push(Line::from(""));
    let footer = match manager {
        Manager::Unknown => lang.pick("Gestor de paquetes no reconocido", "Package manager not recognized").to_owned(),
        manager => format!("{}: {}", lang.pick("Comandos para", "Commands for"), manager.name()),
    };
    lines.push(
        Line::from(format!(
            "  {footer} · {}",
            lang.pick("Shift + arrastrar copia · Enter revisa de nuevo", "Shift + drag copies · Enter checks again",)
        ))
        .fg(muted()),
    );
    frame.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }), inner);
}

/// Version, links and the donation addresses from `donate.toml`.
fn draw_about(frame: &mut Frame, state: &State, icons: &Icons, area: Rect) {
    let lang = state.lang();
    let label = |text: &'static str| Span::styled(format!("{text:>12}  "), muted());
    let mut lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::raw(format!("{}  ", icons.logo)),
            Span::styled("tube", Style::new().fg(red()).bold()),
            Span::styled("tui", Style::new().fg(fg()).bold()),
            Span::styled(format!("  v{}", env!("CARGO_PKG_VERSION")), muted()),
        ]),
        Line::from(lang.pick(
            "YouTube, tus videos y música y descargas P2P, en la terminal",
            "YouTube, your own videos and music and P2P downloads, in the terminal",
        ))
        .fg(fg()),
        Line::from(""),
        Line::from(vec![label("GitHub"), Span::styled(env!("CARGO_PKG_REPOSITORY"), cyan())]),
        Line::from(vec![label("crates.io"), Span::styled("https://crates.io/crates/tubetui", cyan())]),
        Line::from(vec![label(lang.pick("Licencia", "License")), Span::styled("AGPL-3.0", fg())]),
        Line::from(vec![
            label(lang.pick("Errores", "Bugs")),
            Span::styled(concat!(env!("CARGO_PKG_REPOSITORY"), "/issues"), cyan()),
        ]),
    ];
    if let Some(update) = &state.update {
        lines.push(Line::from(""));
        lines.push(
            Line::from(format!(
                "⬆ {} {}",
                lang.pick("Hay una versión nueva:", "A new version is out:"),
                update.version
            ))
            .fg(green())
            .bold(),
        );
        let (how, value) = match &update.how {
            Install::Command(command) => (lang.pick("Actualizá con:", "Update with:"), command),
            Install::Link(url) => (lang.pick("Bajá el instalador:", "Get the installer:"), url),
        };
        lines.push(Line::from(how).fg(fg()));
        lines.push(Line::from(value.as_str()).fg(cyan()));
        lines.push(
            Line::from(lang.pick("(Shift + arrastrar para seleccionar y copiar)", "(Shift + drag to select and copy)"))
                .fg(muted()),
        );
    }
    let wallets = donations();
    if !wallets.is_empty() {
        lines.push(Line::from(""));
        lines.push(
            Line::from(lang.pick(
                "☕ ¿Te sirve? Podés apoyar el proyecto con una donación:",
                "☕ Find it useful? You can support the project with a donation:",
            ))
            .fg(yellow())
            .bold(),
        );
        for wallet in wallets {
            lines.push(Line::from(vec![
                Span::styled(format!("{:>12}  ", wallet.network), magenta()),
                Span::styled(wallet.address, Style::new().fg(green()).bold()),
            ]));
        }
    }
    // Under the donation addresses: what changed, newest first, and how to help.
    lines.push(Line::from(""));
    lines.push(Line::from(lang.pick("── Novedades ──", "── What's new ──")).fg(yellow()).bold());
    for (n, (version, es, en)) in RELEASES.iter().enumerate() {
        let what: &str = lang.pick(es, en);
        let (tag, text) = if n == 0 { (Style::new().fg(green()).bold(), Style::new().fg(green())) } else { (Style::new().fg(magenta()), Style::new().fg(fg())) };
        lines.push(Line::from(vec![Span::styled(format!("{version:>12}  "), tag), Span::styled(what, text)]));
    }
    lines.push(Line::from(vec![label(lang.pick("Versiones", "Releases")), Span::styled(concat!(env!("CARGO_PKG_REPOSITORY"), "/releases"), cyan())]));
    lines.push(Line::from(""));
    lines.push(
        Line::from(lang.pick(
            "⭐ ¿Querés ayudar? Dale una estrella, contá tu idea o reportá un error:",
            "⭐ Want to help? Star it, share an idea or report a bug:",
        ))
        .fg(yellow())
        .bold(),
    );
    lines.push(Line::from(Span::styled(env!("CARGO_PKG_REPOSITORY"), cyan())));
    let title = format!(" {} {} ", icons.section(Section::AcercaDe), Section::AcercaDe.label(lang));
    // Wrapped: the update command can be longer than the panel.
    let about = Paragraph::new(lines).alignment(Alignment::Center).wrap(ratatui::widgets::Wrap { trim: false });
    frame.render_widget(about.block(panel(title, purple())), area);
}

/// What each release line brought, newest first: the About page, `README.md`
/// (English) and `README.es.md` (Spanish) all show this list, and a test keeps
/// them equal. A new `0.N` goes on top; a patch release adds to its line.
pub const RELEASES: &[(&str, &str, &str)] = &[
    (
        "0.14",
        "Descargas P2P (eD2k): tubetui configura y arranca un daemon de aMule, sin su ventana, con solapas de descargas, búsqueda, servidores y ajustes, y reproduce lo terminado; la papelera con todo lo del sistema; la pestaña de la canción abre Mi música",
        "P2P downloads (eD2k): tubetui sets up and starts an aMule daemon, no window, with tabs for downloads, search, servers and settings, and plays what finishes; a trash with everything the system has; the song's tab opens My music",
    ),
    (
        "0.13",
        "cola, orden, capítulos, clips, grupos, resumen con IA, menú de calidad al descargar, parámetros de mpv, motivo de fallo y reintento, paneles que se arrastran con el mouse, reproductor de música con portadas, espectro y listas, papelera",
        "queue, sort, chapters, clips, groups, AI summary, download quality menu, mpv parameters, failure reasons and retry, panels you drag with the mouse, a music player with covers, spectrum and playlists, the trash bin",
    ),
    (
        "0.12",
        "buscar en el historial, fotos de canales, columnas ajustables",
        "history search, channel pictures, resizable columns",
    ),
    (
        "0.11",
        "miniaturas en cualquier terminal, Ver más tarde de YouTube",
        "thumbnails anywhere, YouTube's Watch later",
    ),
    (
        "0.10",
        "búsqueda general, páginas de canal, actualizar desde la app",
        "general search, channel pages, in-app updates",
    ),
];

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let [row] = Layout::vertical([Constraint::Length(height.min(area.height))]).flex(Flex::Center).areas(area);
    let [cell] = Layout::horizontal([Constraint::Length(width.min(area.width))]).flex(Flex::Center).areas(row);
    cell
}

fn truncate(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((cut, _)) => format!("{}…", &text[..cut]),
        None => text.to_owned(),
    }
}

/// Truncates or pads to exactly `width` characters, for aligned columns.
fn pad(text: &str, width: usize) -> String {
    let text: String = text.chars().take(width).collect();
    format!("{text:<width$}")
}

/// Pads to `width` terminal cells; emoji take two cells, so `{:<w}` is not enough.
fn pad_cells(text: &str, width: usize) -> String {
    let used = Span::raw(text).width();
    format!("{text}{}", " ".repeat(width.saturating_sub(used)))
}

#[cfg(test)]
mod tests {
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
        let (en, es) = (include_str!("../README.md"), include_str!("../README.es.md"));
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
}
