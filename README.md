<div align="center">

<img src="https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/logo.png" alt="tubetui logo" width="120">

# tubetui

**YouTube and your own media, in your terminal.**

A fast, keyboard-first TUI written in Rust: search, watch, download and
organize videos and music without opening a browser, and download from the
eD2k network (P2P) through an aMule daemon it sets up for you.

[![crates.io](https://img.shields.io/crates/v/tubetui?color=7aa2f7&logo=rust)](https://crates.io/crates/tubetui)
[![Release](https://img.shields.io/github/v/release/polblancoo/tubetui?color=9ece6a)](https://github.com/polblancoo/tubetui/releases/latest)
[![License: AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-bb9af7)](LICENSE)
[![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-e0af68?logo=rust)](https://rustup.rs)

**English** · [Español](https://github.com/polblancoo/tubetui/blob/main/README.es.md) ·
[Website](https://polblancoo.github.io/tubetui/) ·
[Download](https://github.com/polblancoo/tubetui/releases/latest) ·
[Support the project](#support)

</div>

Videos play through [mpv](https://mpv.io): in their own window by default (its
tab shows the video's details and what to watch next), or drawn **inside the
app** in [kitty](https://sw.kovidgoyal.net/kitty/). Every video opens in its
own tab. The interface comes in English and Spanish (`Ctrl+y l` switches).

![Search results with the preview panel and the selected video's thumbnail](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/preview.png)

![A YouTube video playing inside tubetui, in kitty](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/video.png)

![A video tab with its details and Up next, which has the focus](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/watch.png)

![The keyboard shortcuts help, with the video tab's keys](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/help.png)

![Channel search with the channel's picture and description beside the list](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/channels.png)

![The download menu: pick the quality, or audio only, before downloading](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/download.png)

![Settings: every option in groups, with its current value](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/settings.png)

![Music playing behind the list: covers, tags, the spectrum, progress, volume and buttons](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/music.png)

![Music playlists: made from marked songs, kept as .m3u files](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/music-lists.png)

![The trash: what tubetui deleted, to bring back or delete for good](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/trash.png)

![P2P search: every search opens its own coloured tab on top, with the files found](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/p2p-search.png)

![P2P servers: users, files and ping of each eD2k server, sortable, with the list downloaded by tubetui](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/p2p-servers.png)

![P2P finished downloads: play them here, or mark and send them to the trash](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/p2p-done.png)
![A folder search under every box that asks for a path: type a few letters, pick with the arrows](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/folder-search.png)
![It matches letters that are not together](https://raw.githubusercontent.com/polblancoo/tubetui/main/docs/folder-search-fuzzy.png)

## The menu

Six entries; each one's pages are **sub-tabs** above the list. `↑` `↓` choose
an entry, `←` `→` (or a click) switch sub-tabs, `Esc` goes back.
The tabs you have open (videos) follow the sub-tabs on the same bar: `→` past the
last sub-tab goes to the first of them, `←` before the first to the last one,
and `Shift+←` / `Shift+→` (or `Ctrl+y n` / `p`) go round them from anywhere, also inside a
video, where `←` `→` seek. `Ctrl+y 0`–`9` jump straight there (0 is the list). The bar
stays on top inside a tab too, with the open one highlighted.

| Menu | Sub-tabs |
|---|---|
| **Home** | My recommendations · From what I watched · Discover |
| **Channels** | Subscriptions · My channels · Discover channels |
| **Search** | Search videos · Search channels |
| **Library** | Watch later · History · My playlists |
| **On this computer** | My videos · My music · Music playlists · Downloads · Trash |
| **P2P downloads** | Downloads · Search · Settings (today through aMule; other networks later) |
| **Settings** | Settings · About |

## What it does

**YouTube**
- **My recommendations** (your home feed, in YouTube's own order, only your
  channels; `t` switches to everything YouTube recommends, as in the browser), **Discover** (this week's most watched videos on your topics,
  e.g. `rust, nba, jazz`, outside your channels and your history), **Subscriptions** (newest from your
  channels, live and upcoming first), **My channels**, **Discover channels**
  (YouTube's picks from channels you don't follow yet)
- **From what I watched**: what YouTube puts *Up next* to the last 10 videos you
  watched, all together and taking turns, without the ones you already saw
- **My playlists**: your YouTube playlists, plus *Liked videos* and *Watch
  later*; `Enter` opens one, `x` deletes it from YouTube (after asking)
- **History**: everything you watched, newest first, with the day you
  watched it: in tubetui and, logged in, on YouTube too (the browser, the
  phone), more pages coming as you scroll down (`x` removes one from the list)
- **Mark finished videos watched on YouTube** is off by default. With a login,
  it attempts to mark videos that play to the end. YouTube may show them as
  fully watched. TubeTUI applies its usual local resume rules for partial playback.
- **Resume where you left off**: closing a video remembers the second; opening
  it again starts there, and lists show how far you got. Finished videos (or
  ones you barely started) start from the beginning
- **New videos notice**: every 15 minutes your subscriptions are checked;
  new videos are announced in the status bar, counted in the menu
  (*Subscriptions (3 new)*), marked NEW in the list and, with
  `notify-send`, as a desktop notification
- **Shorts hidden** from every list (a setting turns them back on)
- **Titles in your language**: YouTube shows a video's title in the language it is asked for, so one with a title in yours no longer shows the English one. *Settings → Look and keyboard → Language of YouTube titles* picks Spanish or English (the app's by default; history is always in English)
- **Your favorite channels first**: the channels you watch most (3 videos or
  more in the last 30 days, up to 10) are marked ⭐. Their videos from the last
  week go first in *Subscriptions* (after live ones), they top *My channels*
  with how many of their videos you watched, and new video notices name them
  first
- **Search** videos in all of YouTube (about a second, more results load as
  you scroll), only in your channels, or inside a channel (`Tab` switches the
  scope); search channels (with their description, whole in the side panel)
- A **preview** of the selected video with its **thumbnail** (kitty, iTerm2/WezTerm and Sixel terminals such as foot; `TUBETUI_GRAPHICS=kitty|iterm2|sixel|none` forces one), its
  length and **what it weighs** to download at your quality
  (*💾 Download ≈ 84 MB (1080p)*), asked to yt-dlp once the selection rests
  on it
- With the video in its own window, its tab shows the **video's details**
  (thumbnail, subscribers, views, likes, date) and **Up next**: `Tab` moves
  into it (the part the keys act on is highlighted), `Enter` opens one in a new tab. When the video ends, the first
  unwatched Up next video plays in the same tab (on by default; Settings
  turns it off). Closing it early keeps the tab with its details and
  Up next; `Enter` plays it again where you left it
- A **progress bar** under the video (played, downloaded, rest) and its
  volume, resolution and codec on top
- **Mouse**: click to select, double click to open, wheel to scroll (on the
  video: volume), click the video to pause, the progress bar to jump.
  **Right click** opens a menu with what can be done there: play, sound only,
  watch later, download, like, channel, subscribe, close the tab, delete…
  **Drag the borders** between the menu, the list and the preview panel to
  resize them (also `{` `}` and `<` `>`); the widths are remembered
- **Subscribe / unsubscribe** (`s`, unsubscribing asks first), **like /
  dislike** (`g` / `G`, again takes it back), **watch later** (`l`),
  **download** with subtitles (`d`, or `D` to pick the quality: best, 2160p…360p, audio only), open the **channel** (`c`)
- **Comments**: next to *Up next* when the video plays in its own window or
  as audio only (in terminals 100 columns wide or more); `PgUp` / `PgDn`
  scroll them

**Playback**
- Embedded video in kitty, an mpv window, or an **overlay** (X11): an mpv
  window without borders laid exactly over the app, so it looks embedded
  but plays with the GPU; one tab per video, background audio when you go
  back to browsing
- Volume, mute, seek, **subtitles on/off**, switch **original / subtitles /
  auto-dubbed audio** and the **language** while watching (the video reloads at
  the same second); the video's bar shows the audio language (`ES`, `EN` …) and
  says when YouTube has no dub in yours
- **Live streams** (🔴): played through [streamlink](https://streamlink.github.io)
  when it is installed, yt-dlp otherwise
- **Voice translation** (`T`): the video's voice in English or Russian over the
  original sound, from [vot-cli](https://github.com/FOSWLY/vot-cli) (see
  Requirements). Set a default language (`voice = "ru"`, or Settings) and every
  video whose audio is in another language is translated on its own
- **Fullscreen** (`f`): the video fills the terminal, and on X11 the terminal
  window goes fullscreen too
- **Audio only** (`a`): play a video as sound only, like music; inside its
  tab `a` switches between audio and video at the same second
- **Chapters**: `[` / `]` jump to the previous / next one; they are marked
  `┃` on the progress bar and the current one shows on top
- **[SponsorBlock](https://sponsor.ajay.app)**: sponsors, self promotion and
  "subscribe!" reminders are skipped by themselves (they show green on the
  progress bar). Intros and outros are left alone
- **Autoplay**: when a video ends, the first unwatched **Up next** video plays
  in the same tab (on by default; Settings turns it off)

**On your computer**
- **My videos** and **My music** list the files in the folders you choose
  (several per kind). Music shows its **tags** (artist, album, track) and its
  **cover** (embedded, or `cover.jpg` / `folder.jpg` in the folder; a video
  file shows one of its frames). It plays from the chosen song to the end of
  the list **behind the list**, in a **player** panel under it: a spectrum
  visualizer, progress (click to seek), volume and previous / pause / next /
  stop buttons. Without ffmpeg the player works, just without the spectrum
- **Music playlists**: `p` adds the song (or the marked ones) to a list: a panel
  shows the lists you have (`↑` `↓` or `Tab` pick one), or type a new name; they are plain `.m3u` files in tubetui's data folder. `Enter` opens
  one, `x` takes a song out of it (or deletes the list; the songs stay)
- **P2P downloads** (menu entry, with tabs `←` `→`): downloads from the eD2k
  network through an aMule *daemon* (`amuled`): you do not need aMule's window.
  Install the daemon (a package of your system, or aMule 3.x, which downloads
  much faster) and press `Enter` in the section: tubetui sets it up with its
  own folders and ports (finished files go to `~/.config/tubetui/Incoming`, parts to
  `Temp` beside it; it does not touch an aMule you may already use),
  starts it, and it connects by itself. Its ports are TCP 14662 and UDP 14672; open them
  in your router (or set `tcp_port` and `udp_port` in `[amule]`) or it gets a low ID and
  downloads slowly: the Settings tab says which one you have. Tabs:
  - **Downloads**: the queue with progress, speed and sources, refreshed
    by itself. `Enter` pauses or resumes, and plays a finished video or song in
    tubetui's player; `n` adds an `ed2k://` link, `x` cancels (asks first).
  - **Finished**: what is already in the folder of finished downloads, newest
    first; `Enter` plays a video or song here, or tells you where any other file is;
    `x` sends it to the trash (space marks several), and from the Trash you bring it back or delete it for good.
  - **Search**: each search opens a little coloured tab on top (`[` `]` or a
    click to switch, `x` or the right-click menu to close or edit it): `/` looks for files (`t` picks where: your server, all servers
    or Kad), `o` sorts by sources, size, name or type, `Enter` downloads.
  - **Servers**: the eD2k servers with users, files and ping, the connected
    one marked; `Enter` connects to one, `n` adds one (`ip:port`), `x` removes
    it, `R` downloads the list again, `o` sorts (users, files, ping, name).
  - **Settings**: networks, speeds, and the download and temporary folders
    (`Enter` changes them).

  In *Settings → Files* two switches: start the daemon by itself when tubetui
  needs it, and start it when the computer starts (Linux). If the daemon is not
  there the section shows what to install, step by step. An aMule you already
  run with its remote control on is used as it is. Works with aMule 2.3 and
  3.x (2.3 cannot download the server list by itself). The connection is plain
  TCP: keep it on this computer or a tunnel. Advanced: `[amule]` in `config.toml`
  (`address`, `password`, `incoming_dir`, `temp_dir`)
- **Trash**: what is in the system trash. `Enter` puts it back,
  `x` deletes it for good, `E` empties it, `space` marks several. By default
  it lists everything the system has; turn off *Trash: show everything the
  system has* in the settings to list only what tubetui put there. (Listing
  the trash needs Linux or Windows; on macOS files still go to the trash)
- Organize with the keyboard: `space` marks files, `m` moves them to a folder
  (a new name creates it). Wherever you type a folder or file path, the ones that fit
  show under the box: `↑` `↓` pick, `Tab` goes into one, `Enter` accepts. In any text box
  `←` `→` `Home` `End` move the cursor and `Delete` and `Backspace` edit anywhere in it.
  `Ctrl+y r` reloads the list you are in
- **Downloads**: what you download with `d`, with live progress, speed and
  time left, and its size. `x` cancels one (its half-downloaded pieces are
  deleted) or removes a finished one from the list (the file stays), `Enter`
  plays the file. Quitting with downloads running asks
  first

**Account and settings**
- Log in with any installed browser (Brave, Chrome, Chromium, Vivaldi, Edge,
  Opera, Firefox — profiles are detected), or **import a `cookies.txt`** on
  machines without a browser (servers, SSH)
- A settings screen for everything; changes go to `config.toml`, keeping your
  comments. `$EDITOR` can open the file from the app
- The bottom bar always shows the keys that work right now; `Ctrl+y ?` lists
  them all
- English or Spanish, following the system language until you pick one
- Short animations when pages and dialogs open, each one can be turned off
- An **About** page with links and how to support the project
- On Linux (X11), its own **icon** on the terminal window and in the **system
  tray**; click the tray icon for a menu (show the terminal, pause / resume,
  open a section, settings, quit)

## Supported terminals

Thumbnails and the embedded video depend on the image protocol of your terminal.
tubetui detects it on its own:

| Terminal | Protocol | Thumbnails | Embedded video |
|---|---|---|---|
| kitty | kitty | yes | yes |
| WezTerm, iTerm2 | iTerm2 inline images | yes | no (mpv window) |
| foot, mlterm, contour, xterm `-ti vt340` | Sixel | yes | no (mpv window) |
| alacritty and others | none | no | no (mpv window) |

Inside tmux or screen images are off unless you force a protocol. To force one
(or turn images off), set `TUBETUI_GRAPHICS` to `kitty`, `iterm2`, `sixel` or `none`:

```
TUBETUI_GRAPHICS=sixel xterm -ti vt340 -e tubetui
```

st with the [kitty graphics patch](https://st.suckless.org/patches/kitty-graphics-protocol/)
is not detected on its own (it looks like any other st): run `TUBETUI_GRAPHICS=kitty tubetui`.

## Requirements

- [`mpv`](https://mpv.io) and [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) in `PATH` (on Windows they are
  also found where winget, scoop or the mpv installer leave them)
- For embedded video: the [kitty](https://sw.kovidgoyal.net/kitty/) terminal. Thumbnails also work in other terminals (see below)
- Optional: [`streamlink`](https://streamlink.github.io) plays live streams (🔴) instead of yt-dlp; without it yt-dlp does
- Optional: [`vot-cli`](https://github.com/FOSWLY/vot-cli) for voice translation (key `T`: your default language → the other one →
  off; English first if none is set). It mixes the translated voice over the video, with the original sound low. It uses Yandex's unofficial
  service, which only speaks English, Russian and Kazakh; it does not work on live streams. Use the binary from its
  releases page
- Optional: `ffmpeg` for the music **spectrum** and the covers and frames of local files
- Optional: `wmctrl` (X11) for window fullscreen

tubetui checks this itself: when something needed is missing (or yt-dlp is
too old for YouTube) it opens a **system check** that lists what is there,
what is not and the command that installs it with your package manager
(apt, pacman, dnf, zypper, Homebrew or winget). It is also in Settings →
*Check the system*.

## Install

Ready-made packages for every release are on the
[website](https://polblancoo.github.io/tubetui/#descargas) and in
[GitHub Releases](https://github.com/polblancoo/tubetui/releases/latest):

- **Windows**: `tubetui-x86_64-windows-setup.exe` (installs for your user,
  adds tubetui to the PATH and the Start menu, and can install mpv (the official
  build, `mpv-player.mpv-CI.MSVC`) and yt-dlp with winget), or the portable `.zip`
- **Debian / Ubuntu / Mint**: `sudo apt install ./tubetui_amd64.deb`
- **Other Linux**: `tubetui-x86_64-linux.tar.gz`
- **macOS (Apple Silicon)**: `tubetui-aarch64-macos.tar.gz`

Or from source on Linux / macOS with the installer, which checks the C
compiler, Rust (1.88 or newer), mpv and yt-dlp first and prints the commands
for whatever is missing:

```sh
curl -sSf https://raw.githubusercontent.com/polblancoo/tubetui/main/install.sh | sh
```

or by hand, anywhere Rust 1.88+ runs:

```sh
cargo install tubetui
```

> `feature edition2024 is required` means your Rust is too old — distro
> packages often are (Ubuntu 22.04 ships 1.75). Install a current one with
> [rustup](https://rustup.rs):
>
> ```sh
> curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
> . "$HOME/.cargo/env"
> ```

## Keys

Global commands use a **`Ctrl+y` prefix** (tmux style): press `Ctrl+y`, then:

| Key | Action |
|---|---|
| `b` | show / hide the menu |
| `m` | go to the menu |
| `f` | fullscreen |
| `n` `p` `0-9` | next / previous / numbered tab (`0` = Home) |
| `x` | close the tab |
| `/` | search YouTube |
| `l` | English / Spanish |
| `?` | every shortcut, explained |
| `q` | quit |

With the mouse: click selects (menu entries, sub-tabs and tabs open), double click
plays / opens, the wheel scrolls lists and sets the volume over the video,
a click on the video pauses (double click: fullscreen), a click on the
progress bar jumps there. A right click opens the options of what is under
it (each with its key). Hold Shift to select text.

In lists: `↑↓` / `jk`, `←→` sub-tabs, `Enter`, `Esc` to go back, `Tab` menu ↔ list,
`l` watch later (tubetui's own list), `w` save to YouTube's Watch later, `s` subscribe, `g` / `G` like / dislike, `d` download, `c` channel, `a` play as
audio only. In **My playlists**, `x` takes a video out of the open list, after asking. In **History** `x` removes the video; in **Downloads** it cancels
the download (or forgets a finished one). In **My videos**
and **My music**: `space` marks files, `x` / `Del` moves the marked ones (or
the selected one) to the system trash, after asking. `o` sorts the files by
folder, name, size (largest first) or download date (newest first). With music playing: `;` pause,
`,` previous, `.` next, `S` stop, `+` `-` volume.
While watching: `space` pause, `←→` seek, `↑↓` volume, `m` mute, `j`
subtitles, `i` original / subtitles / dubbed, `o` language and subtitles menu, `M` more options, `T` voice translation, `v` quality
(360p–1440p), `b` codec (H.264 / VP9 / AV1 / any), `f` fullscreen, `.` `,`
next / previous song, `[` `]` previous / next chapter, `a` audio only ⇄ video,
`PgUp` `PgDn` scroll the comments. Quality, codec and language reload the video at the
same second and are remembered. If embedded video looks behind the sound,
the CPU is dropping frames: `v` down to 480p, or try the overlay.

## Overlay mode (X11)

Embedded video goes through the CPU: every frame is decoded, scaled and sent
to kitty as an image (on a 2012 laptop: 134 % CPU, a third of the frames
dropped). `mode = "overlay"` (Settings → Video) instead opens a borderless
mpv window over the video pane: hardware decoding, every frame, about 10 %
CPU, and it still looks part of the app. It follows the terminal window when
it moves, hides when you switch tabs, open the help or focus another
program, and lets clicks and keys through to the app. It needs X11 and
`xdotool`, `xwininfo` and `xprop` (`wmctrl` keeps it off the taskbar);
without them, or on Wayland, it falls back to a separate window.

## Taskbar icon and system tray (X11)

tubetui puts its own icon on the terminal window it runs in (kitty and most
terminals export `$WINDOWID`), so the taskbar and the title bar show it
instead of the terminal's. It also docks an icon in the **system tray**
(any XEmbed tray: Fluxbox, trayer, tint2, most panels) while it runs. A click
opens a menu:

- **Show terminal**: brings the window to the front
- **Pause / resume** the video that plays
- **My recommendations**, **Search videos**, **My Videos**, **My Music**,
  **Downloads** and **Settings**: open that section and show the terminal
- **Quit** (it asks first if there are downloads running)

`Esc` or a click outside closes the menu. Without a tray, on Wayland or inside
tmux, nothing is shown and nothing breaks. The Debian package also installs the
icon and two launchers: `tubetui` (any terminal) and `tubetui (kitty)`, which
opens kitty with its own window class so the taskbar groups it under the
tubetui icon.

## Terminal multiplexers (tmux, zellij, herdr)

Inside a multiplexer, keys and images travel through it, which adds lag and
can break embedded video. When tubetui detects one (`TMUX`, `ZELLIJ`,
`HERDR_ENV`), **automatic mode opens videos in an mpv window** and fullscreen
does not resize the outer terminal window. You can still force embedded video
(`mode = "embedded"`), but for the smoothest experience run tubetui directly in
kitty.

## Configuration

`~/.config/tubetui/config.toml` (or the platform equivalent). Every key is
optional; everything can also be changed from the app (⚙ Settings).

```toml
[session]
browser = "brave+GNOMEKEYRING:Default"  # yt-dlp --cookies-from-browser syntax
cookies_file = ""                       # imported cookies.txt, wins over browser

[search]
# results = 60          # videos/channels per list (30, 60, 100, 200 in Settings); a video search also loads more as you scroll down
# start = "all"          # what `/` searches first: all | videos | channels | playlists (unset: all, or videos with Invidious)

[player]
mode = "window"          # window (default) | auto | embedded | overlay
max_height = 720
prefer_codec = "avc1"    # avc1 (H.264, hardware almost everywhere) | vp (VP9) | av01 (AV1) | "" any; also in Settings, `b` while playing
language = "subtitles"   # subtitles | original | dubbed
sub_lang = "es"          # subtitles and dubbing language
background_audio = true  # keep listening while browsing
sponsorblock = true      # skip sponsors, self promotion and "subscribe!" reminders
voice = ""               # "ru" | "en": translate videos in other languages by itself (needs vot-cli)
autoplay = true          # play the next Up next video when one ends
one_video = false        # playing a video closes the one before it
fast = false             # experimental: start videos without waiting for yt-dlp (it stays as the fallback)
sync_youtube_history = false  # mark naturally finished videos watched on YouTube
# mpv_parameters = "--profile=fast --scale=bilinear"  # extra mpv options for tubetui only, after its own (mpv.conf untouched)

[media]
video_dirs = ["~/Videos"]
music_dirs = ["~/Music", "/mnt/drive/music"]

[ui]
icons = "emoji"          # emoji | nerd | unicode | off (no icons)
lang = "en"              # en | es (unset: the system language)
thumbnails = true        # thumbnail in the preview panel (kitty, iTerm2, Sixel)
mouse = true             # clicks and wheel; hold Shift to select text
splash = true            # the tubetui logo for a moment when it opens (any key skips it)
check_updates = true     # once a day, tell me about new versions and how to install them here
hide_shorts = true       # leave Shorts out of every list
hide_related = false     # a video's page without Up next
hide_comments = false    # without comments (with both hidden: the description)
notify_new = true        # check my subscriptions every 15 minutes and tell me about new videos
favorites_first = true   # my most watched channels first in Subscriptions and My channels
keep_history = true      # false: tubetui writes no history, resume points or watched marks (what is saved stays)
home_all = false         # My recommendations: only my channels, or all YouTube recommends (t switches)

[network]
proxy = ""               # "http://host:port" (or user:pass@host:port) for everything; HTTP only, no SOCKS

[effects]                # animations
startup = true
pages = true
dialogs = true
```

## Your own shortcuts

Any of these can be given a key of its own in a `[keys]` section of `config.toml`
(they work besides the usual ones, and win over them):

```toml
[keys]
quit = "ctrl+q"
close_tab = "x"
fullscreen = "f11"
```

Actions: `menu_key` (instead of `Ctrl+y`), `sidebar`, `go_to_menu`, `fullscreen`,
`next_tab`, `previous_tab`, `close_tab`, `search`, `help`, `quit`, `pause`, `mute`,
`subtitles`, `language_menu`, `options_menu`, `quality`, `watch_later`,
`subscribe`, `download`, `sound_only`, `channel`.

Keys: a letter or sign, `space`, `tab`, `enter`, `backspace`, `delete`, `home`,
`end`, `pageup`, `pagedown`, `f1`–`f12`, with `ctrl+` or `alt+` in front.

## Search, channels and following without an account

`/` searches everything at once: videos, Shorts, live streams, channels and
playlists. The sub-tabs beside it search only videos, only channels or only
playlists.

Inside a channel, `←` `→` go through its **Videos**, **Shorts**, **Live** and
**Playlists** pages, going round; `Esc` leaves the channel.

Without a YouTube login, `s` on a video or a channel subscribes **on this
computer** (kept in `channels.json`); *Channels* then shows them and their
newest videos.

The tabs left open come back the next time, stopped: `Enter` plays them from
where you were (`restore_tabs = false` under `[ui]` turns it off).

The tabs are listed in the side menu; the bar of tabs on top shows when the
menu is hidden (`Ctrl+y b`). `tabs_bar = true` under `[ui]` (or Settings →
Look) shows the bar always.

## Thumbnails

Real pictures in kitty, iTerm2 / WezTerm and Sixel terminals. Everywhere else,
and inside tmux or Zellij, they are drawn with colored half blocks
(`TUBETUI_GRAPHICS=none` turns them off).

Channels show their profile picture and playlists the thumbnail of their first
video.

## Layout and history

`<` and `>` make the preview panel narrower or wider, `{` and `}` the menu; the
widths are remembered. In **History**, `/` searches what you watched, by title
or channel. **Settings → Lists** hides "Up next" and the comments on a video,
each on its own.

YouTube lists only say "3 months ago", so lists show those ages as estimates
(`~3mo`) and never invent a day; the real date appears on the video's own
screen. The preview shows the view count, and `c` goes to the channel of the
video you are watching, as it does in lists.

`o` orders a list of videos (live and newest, oldest, longest, most viewed,
title, then YouTube's own order again). `q` lines a video up in the **Queue**
(Library): the queue plays before what YouTube suggests, even with autoplay off.

In a video tab, `C` lists the chapters the author wrote in the description and
jumps to the one you pick; `F` reads the video's subtitles (yt-dlp) and finds
the moments where a word is said.

## New videos from a script

`tubetui --new` prints the videos your channels uploaded since the last time
it ran (channel, title and link, two lines each) and exits, so a cron job or a
status bar can use it. The first run only learns what is there. It needs the
login chosen in Settings.

## Groups of channels

`u` on a video or a channel opens your groups ("Music", "Talks"…) to put it in
one or take it out, or to make a new one. In a feed such as Subscriptions, `U`
shows one group at a time and then everything again. Groups are kept in
`groups.json` next to your other data and need no login.

## AI summary of a video

`S` in a video tab writes a short summary with timestamps from the video's
subtitles. With the summary open, `s` saves it as `<video title>.md` in your
download folder (a heading, the minutes in bold; it never overwrites a file).
It is **off** until you choose a model in `config.toml`:

```toml
[ai]
model = "llama3.1"                                  # empty keeps it off
url = "http://localhost:11434/v1/chat/completions"  # Ollama on this computer (default)
key_env = ""                                        # e.g. "OPENAI_API_KEY" for a hosted service
```

Anything that speaks the OpenAI chat format works (Ollama, llama.cpp, LM Studio,
or a hosted service). With a hosted `url`, the subtitles of the video you ask
about are sent to that service; with the default, nothing leaves your computer.

## Updates

When there is a new release, tubetui says so. **Settings → Update now** installs
it (or turn on *Install new versions automatically*, `auto_update = true` under
`[ui]`). It works with the tarball and `cargo` installs on Linux x86_64 and Apple
Silicon; the `.deb` and Windows are updated as before.

The version replaced is kept: **Settings → Go back to the previous version**, or
`tubetui --rollback`. If a new version fails to start twice, tubetui goes back by
itself; if it can't even do that, run `tubetui.previous --rollback`.

## Invidious

Video searches can go through an [Invidious](https://docs.invidious.io/instances/)
instance: **Settings → Search through Invidious**, or `invidious = "https://…"`
under `[search]`. The instance must have its API enabled (many public ones
don't); when it fails, tubetui searches YouTube. Playback still comes from
YouTube.

## Proxy

To send everything (search, thumbnails, playback, downloads) through an HTTP
proxy, type its address in **Settings → HTTP proxy**, or add this to
`config.toml`, and restart tubetui:

```toml
[network]
proxy = "http://127.0.0.1:8080"   # or http://user:password@host:port
```

Only `http://` proxies work: mpv can't play through SOCKS, so tubetui refuses
to start with one rather than let the video go around it. Left empty, the usual
`http_proxy` / `https_proxy` environment variables apply.

## Performance

Idle it uses about 25 MB and no CPU. Videos in their own window play with
hardware decoding (8 % CPU on a 2012 laptop); embedded video is scaled on the
CPU, so 480p is the sweet spot there. See the [benchmark](docs/benchmark.md)
against ytfzf and youtube-tui.

## Troubleshooting

If the app closes unexpectedly (for example when launched from a window
manager shortcut, whose terminal closes with it), the error is kept in
`~/.cache/tubetui/crash.log`.

To diagnose lag, run with `TUBETUI_DEBUG=/tmp/tubetui.log tubetui`: every key,
redraw and action is logged with its timing.

## Support

If tubetui is useful to you, the **About** page lists donation
addresses. They live in [`donate.toml`](donate.toml).

Other ways to help, all free: **[star the repository](https://github.com/polblancoo/tubetui)**,
tell a friend, [open an issue](https://github.com/polblancoo/tubetui/issues)
with a bug or an idea, or send a pull request.

### Versions

The same list is on the **About** page (the details of each feature are in the sections above). Full notes for each one are on the
[releases page](https://github.com/polblancoo/tubetui/releases).

| Version | What it brought |
|---|---|
| 0.16 | The language of YouTube titles is chosen in Settings (the app's by default): a video with a title in your language shows it, not the English one; dates and counts are read in Spanish too |
| 0.15 | A folder search under every box that asks for a path; the cursor moves and edits anywhere in a box; local files sort by download date; P2P searches no longer end empty; members-only videos are not listed |
| 0.14 | P2P downloads (eD2k): tubetui sets up and starts an aMule daemon, no window, with tabs for downloads, search, servers and settings, and plays what finishes; a trash with everything the system has; the song's tab opens My music |
| 0.13 | queue, sort, chapters, clips, groups, AI summary, download quality menu, mpv parameters, failure reasons and retry, panels you drag with the mouse, a music player with covers, spectrum and playlists, the trash bin |
| 0.12 | history search, channel pictures, resizable columns |
| 0.11 | thumbnails anywhere, YouTube's Watch later |
| 0.10 | general search, channel pages, in-app updates |

## Disclaimer

tubetui talks to YouTube's unofficial internal API and uses your browser
session. That may go against YouTube's Terms of Service; use it at your own
risk. Cookies give access to your account: never share them.

## License

Licensed under the [GNU Affero General Public License v3.0](LICENSE)
(AGPL-3.0-only).
