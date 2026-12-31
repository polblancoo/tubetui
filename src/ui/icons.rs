//! Rendering: icons.

use super::*;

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
    pub(super) fn section(&self, section: Section) -> &'static str {
        self.sections[Section::ALL.iter().position(|s| *s == section).unwrap_or(0)]
    }

    pub(super) fn setting(&self, setting: Setting) -> &'static str {
        self.settings[Setting::ALL.iter().position(|s| *s == setting).unwrap_or(0)]
    }
}

pub(super) const EMOJI: Icons = Icons {
    sections: ["🏠", "🎯", "🧭", "📺", "🕒", "📋", "📜", "📚", "⭐", "💡", "🌍", "🔎", "📡", "📚", "📼", "🎵", "🎼", "📥", "🔗", "✅", "🔎", "🖥", "🔧", "🗑", "🔧", "💜", "🚪"],
    settings: [
        "👤", "📄", "🔄", "🚪", "🌐", "💬", "📐", "🚀", "🎬", "🎧", "⏩", "🎙", "⏭", "📺", "📑", "📜", "🗣", "😀", "🎨", "🔲", "🖼", "🖱", "🎹", "🎞", "✨",
        "🌊", "💥", "📼", "🎵", "📁", "🏷", "🔀", "🧱", "🩺", "👁", "🩳", "🙈", "🤐", "🔔", "⭐", "⬆", "📦", "🤖", "⏪", "📝", "🕘", "🎞", "🔎", "🔢",
        "🗂", "🗑", "🔗", "🔌", "🔤",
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

pub(super) const NERD: Icons = Icons {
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
        "\u{f0db}", "\u{f1f8}", "\u{f0c1}", "\u{f011}", "\u{f031}",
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

pub(super) const UNICODE: Icons = Icons {
    sections: ["⌂", "◈", "◎", "▣", "◷", "☰", "↺", "≣", "★", "✧", "✱", "⌕", "⌁", "≣", "▷", "♫", "☷", "⇩", "⇅", "✓", "⌕", "≣", "⚙", "✗", "⚙", "♥", "⏻"],
    settings: [
        "☺", "▤", "↻", "⏻", "⇄", "≡", "▦", "↯", "▶", "♪", "»", "☊", "↠", "▢", "❐", "↺", "⚑", "☻", "◐", "□", "▨", "➚", "⌘", "◆", "✦", "≈", "✸", "▷", "♫",
        "▭", "#", "⤳", "⇅", "✚", "◉", "▯", "⊘", "❝", "♪", "★", "↑", "⇩", "↻", "↶", "✎", "◔", "▶", "⌕", "#",
        "▭", "⌫", "⇅", "⏻", "A",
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
pub(super) const OFF: Icons = Icons {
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

pub(super) fn tab_icon<'a>(icons: &'a Icons, tab: &Tab) -> &'a str {
    if tab.playback.audio_only { icons.section(Section::MiMusica) } else { icons.tab }
}

pub(super) fn hub_icon(icons: &Icons, hub: Hub) -> &'static str {
    icons.section(match hub {
        Hub::Library => Section::MisListas,
        hub => hub.sections()[0],
    })
}
