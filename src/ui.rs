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

mod style;
use style::*;
mod icons;
pub use icons::*;
mod rows;
use rows::*;
mod p2p;
use p2p::*;
mod hints;
pub use hints::*;
mod dialogs;
pub use dialogs::*;
mod about;
pub use about::*;
mod watch;
pub use watch::*;
mod music;
pub use music::*;
mod listing;
use listing::*;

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
    draw_build_label(frame);
}

/// A test build says which branch it was built from (`TUBETUI_BRANCH` at compile time), top right;
/// releases are built without it and show nothing.
fn draw_build_label(frame: &mut Frame) {
    let Some(branch) = option_env!("TUBETUI_BRANCH").filter(|b| !b.is_empty()) else { return };
    let text = format!(" rama {branch} ");
    let area = frame.area();
    let width = (text.chars().count() as u16).min(area.width);
    let at = Rect { x: area.width.saturating_sub(width + 1), y: area.y, width, height: 1 };
    frame.render_widget(Clear, at);
    frame.render_widget(Paragraph::new(text).style(Style::new().fg(Color::Black).bg(Color::Yellow).bold()), at);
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
                _ if state.folder_prompt() => state.folder_options.len().clamp(1, 8) as u16 + 2,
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
mod tests;
