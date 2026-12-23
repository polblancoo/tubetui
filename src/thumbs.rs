//! Video thumbnails for the preview panel. One background thread downloads
//! YouTube's small JPEGs (320×180, about 15 KB); kitty draws the selected one
//! with its graphics protocol, scaled to the cells the panel leaves free.
//! Besides kitty's protocol, iTerm2's inline images (iTerm2, WezTerm) and
//! Sixel (foot, mlterm, contour, ...) are drawn too.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Write};
use std::sync::mpsc;
use std::time::Duration;

use base64::Engine;
use image::ImageEncoder;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

/// Our image in kitty, apart from the ones mpv draws.
const IMAGE_ID: u32 = 0x7475_6265;
/// Decoded thumbnails kept in memory (about 170 KB each).
const CACHE: usize = 64;
/// kitty takes the image in base64 chunks of at most this many bytes.
const CHUNK: usize = 4096;

/// How the terminal can draw images.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Graphics {
    Kitty,
    Iterm2,
    Sixel,
    /// No image support (or a multiplexer in between): each cell shows two
    /// pixels, as a half block in two colors. Drawn with the text.
    Blocks,
}

impl Graphics {
    /// Picks the protocol from the environment. `TUBETUI_GRAPHICS`
    /// (`kitty`, `iterm2`, `sixel`, `blocks` or `none`) overrides the
    /// detection, even inside a multiplexer; otherwise multiplexers, and
    /// terminals without images, get blocks.
    pub fn detect(env: impl Fn(&str) -> Option<String>) -> Option<Self> {
        if let Some(forced) = env("TUBETUI_GRAPHICS") {
            return match forced.to_lowercase().as_str() {
                "kitty" => Some(Self::Kitty),
                "iterm2" | "iterm" => Some(Self::Iterm2),
                "sixel" => Some(Self::Sixel),
                "blocks" => Some(Self::Blocks),
                _ => None,
            };
        }
        if crate::player::in_multiplexer(&env) {
            return Some(Self::Blocks);
        }
        let term = env("TERM").unwrap_or_default().to_lowercase();
        let program = env("TERM_PROGRAM").unwrap_or_default().to_lowercase();
        if env("KITTY_WINDOW_ID").is_some() || term == "xterm-kitty" {
            Some(Self::Kitty)
        } else if program == "iterm.app" || program == "wezterm" || env("LC_TERMINAL").as_deref() == Some("iTerm2") {
            Some(Self::Iterm2)
        } else if term.starts_with("foot")
            || term.starts_with("mlterm")
            || term.starts_with("contour")
            || term.contains("sixel")
            || term == "yaft-256color"
        {
            Some(Self::Sixel)
        } else if term == "linux" || term == "dumb" {
            // The bare console has neither the colors nor the character.
            None
        } else {
            Some(Self::Blocks)
        }
    }
}

/// `st` draws kitty images only when built with a patch, and nothing in the
/// environment tells: such terminals have to be asked.
pub fn worth_asking(env: impl Fn(&str) -> Option<String>) -> bool {
    let term = env("TERM").unwrap_or_default();
    (term == "st" || term.starts_with("st-"))
        && env("TUBETUI_GRAPHICS").is_none()
        && !crate::player::in_multiplexer(&env)
}

/// Asks the terminal whether it understands kitty's graphics protocol: a
/// query for a 1-pixel image, then one every terminal answers, so that one
/// without graphics doesn't keep us waiting. Call before reading any input.
#[cfg(unix)]
pub fn ask_kitty() -> bool {
    use std::fs::File;
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    let tty = || File::options().read(true).write(true).open("/dev/tty");
    let stty = |args: &[&str]| -> Option<String> {
        let out = Command::new("stty").args(args).stdin(Stdio::from(tty().ok()?)).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    };
    let Some(before) = stty(&["-g"]) else { return false };
    // Reads give up after 1 s instead of waiting for ever.
    if stty(&["raw", "-echo", "min", "0", "time", "10"]).is_none() {
        return false;
    }
    let mut reply = Vec::new();
    if let Ok(mut tty) = tty() {
        let _ = tty.write_all(b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b[c");
        let _ = tty.flush();
        let mut chunk = [0; 256];
        while let Ok(n @ 1..) = tty.read(&mut chunk) {
            reply.extend_from_slice(&chunk[..n]);
            if answered(&reply) || reply.len() > 4096 {
                break;
            }
        }
    }
    let _ = stty(&[&before]);
    says_kitty(&reply)
}

#[cfg(not(unix))]
pub fn ask_kitty() -> bool {
    false
}

/// The reply to the last question (`ESC [ ? … c`) is in.
fn answered(reply: &[u8]) -> bool {
    reply.windows(3).position(|w| w == b"\x1b[?").is_some_and(|at| reply[at..].contains(&b'c'))
}

fn says_kitty(reply: &[u8]) -> bool {
    reply.windows(9).any(|w| w == b"_Gi=31;OK")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumb {
    pub width: u32,
    pub height: u32,
    /// 8-bit RGB, row by row.
    pub rgb: Vec<u8>,
}

/// How a picture is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Picture {
    /// On its way (or not asked for yet).
    #[default]
    Loading,
    /// The file has none, or ffmpeg could not take one.
    Missing,
    Ready,
}

pub struct Thumbnails {
    cache: HashMap<String, Thumb>,
    /// Local pictures that could not be had: not asked for again.
    failed: HashSet<String>,
    order: VecDeque<String>,
    requested: HashSet<String>,
    jobs: mpsc::Sender<String>,
    done: mpsc::Receiver<(String, Option<Thumb>)>,
    /// What is on screen now.
    shown: Option<(String, Rect)>,
    graphics: Graphics,
    /// Pixels of one terminal cell (Sixel draws pixels, not cells).
    cell: (u16, u16),
}

impl Default for Thumbnails {
    fn default() -> Self {
        Self::new(Graphics::Kitty, (10, 20))
    }
}

impl Thumbnails {
    pub fn new(graphics: Graphics, cell: (u16, u16)) -> Self {
        let (jobs, queue) = mpsc::channel::<String>();
        let (finished, done) = mpsc::channel();
        std::thread::spawn(move || {
            for id in queue {
                if finished.send((id.clone(), download(&id).ok())).is_err() {
                    return;
                }
            }
        });
        Self { cache: HashMap::new(), failed: HashSet::new(), order: VecDeque::new(), requested: HashSet::new(), jobs, done, shown: None, graphics, cell }
    }

    pub fn set_graphics(&mut self, graphics: Graphics, cell: (u16, u16)) {
        if (self.graphics, self.cell) != (graphics, cell) {
            self.graphics = graphics;
            self.cell = cell;
            self.shown = None;
        }
    }

    /// Downloads these thumbnails, in order, unless they are here or on the way.
    pub fn want<'a>(&mut self, ids: impl IntoIterator<Item = &'a str>) {
        for id in ids {
            if !self.cache.contains_key(id) && !self.failed.contains(id) && self.requested.insert(id.to_owned()) {
                let _ = self.jobs.send(id.to_owned());
            }
        }
    }

    pub fn picture(&self, id: &str) -> Picture {
        if self.cache.contains_key(id) {
            Picture::Ready
        } else if self.failed.contains(id) {
            Picture::Missing
        } else {
            Picture::Loading
        }
    }

    /// Takes the finished downloads; whether any arrived.
    pub fn receive(&mut self) -> bool {
        let mut any = false;
        while let Ok((id, thumb)) = self.done.try_recv() {
            self.requested.remove(&id);
            if let Some(thumb) = thumb {
                self.order.push_back(id.clone());
                self.cache.insert(id, thumb);
                any = true;
            } else if id.starts_with(COVER) || id.starts_with(FRAME) {
                // A file with no picture stays so: say it, instead of waiting.
                self.failed.insert(id);
                any = true;
            }
        }
        while self.order.len() > CACHE {
            if let Some(old) = self.order.pop_front() {
                self.cache.remove(&old);
            }
        }
        any
    }

    /// Shows the thumbnail of `target` (video id, cells), or none. Writes to
    /// the terminal only when that changes. Returns whether an image that
    /// kitty cannot delete (iTerm2, Sixel) was left on the cells: the caller
    /// must repaint the screen, and call this again.
    pub fn show(&mut self, target: Option<(String, Rect)>) -> bool {
        // Blocks are part of the text: `paint` draws them with each frame.
        if self.graphics == Graphics::Blocks {
            return false;
        }
        let target = target.filter(|(id, _)| self.cache.contains_key(id));
        if target == self.shown {
            return false;
        }
        if self.graphics != Graphics::Kitty {
            let stale = self.shown.as_ref().is_some_and(|(_, old)| target.as_ref().is_none_or(|(_, new)| new != old));
            if stale {
                self.shown = None;
                return true;
            }
        }
        let mut out = if self.graphics == Graphics::Kitty { delete() } else { String::new() };
        if let Some((id, area)) = &target {
            out.push_str(&match self.graphics {
                Graphics::Kitty => place(&self.cache[id], *area),
                Graphics::Iterm2 => place_iterm2(&self.cache[id], *area),
                Graphics::Sixel => place_sixel(&self.cache[id], *area, self.cell),
                Graphics::Blocks => String::new(),
            });
        }
        let mut stdout = std::io::stdout().lock();
        let _ = stdout.write_all(out.as_bytes()).and_then(|()| stdout.flush());
        self.shown = target;
        false
    }

    /// Draws the thumbnail of `target` as blocks, if it is here. `true_color`:
    /// the terminal takes any color, not just its 256.
    pub fn paint(&self, buffer: &mut Buffer, target: Option<(String, Rect)>, true_color: bool) {
        if let Some((id, area)) = target
            && let Some(thumb) = self.cache.get(&id)
        {
            blocks(thumb, buffer, area, true_color);
        }
    }

    /// Something removed every image from the screen: draw it again next time.
    pub fn forget(&mut self) {
        self.shown = None;
    }
}

/// Picture keys of local files: the cover of a music file, a frame of a video.
pub const COVER: &str = "cover:";
pub const FRAME: &str = "frame:";

/// The cover of a music file: the picture in its tags, else a `cover`,
/// `folder` or `front` image beside it.
fn cover(path: &std::path::Path) -> Result<Thumb, String> {
    use lofty::file::TaggedFileExt;
    let embedded = lofty::probe::Probe::open(path)
        .and_then(|probe| probe.options(lofty::config::ParseOptions::new().read_properties(false)).read())
        .ok()
        .and_then(|file| {
            let tag = file.primary_tag().or_else(|| file.first_tag())?;
            let pictures = tag.pictures();
            let picture = pictures.iter().find(|p| p.pic_type() == lofty::picture::PictureType::CoverFront);
            picture.or_else(|| pictures.first()).map(|p| p.data().to_vec())
        });
    if let Some(thumb) = embedded.and_then(|bytes| decode(&bytes).ok()) {
        return Ok(thumb);
    }
    let dir = path.parent().ok_or("no folder")?;
    for name in ["cover", "folder", "front", "album", "artwork"] {
        for ext in ["jpg", "jpeg", "png", "JPG", "PNG"] {
            if let Ok(bytes) = std::fs::read(dir.join(format!("{name}.{ext}"))) {
                return decode(&bytes);
            }
        }
    }
    // A music video has no cover: a frame of it will do.
    if crate::media::has_video_container(path) {
        return frame(path);
    }
    Err("no cover".into())
}

/// A frame of a local video, taken with ffmpeg a little into it (a black
/// first frame says nothing); a very short video gives its first one.
fn frame(path: &std::path::Path) -> Result<Thumb, String> {
    let grab = |at: &str| {
        std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-ss", at, "-i"])
            .arg(path)
            .args(["-frames:v", "1", "-vf", "scale=480:-2", "-f", "image2pipe", "-c:v", "mjpeg", "-"])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .ok()
            .filter(|out| !out.stdout.is_empty())
    };
    let out = grab("10").or_else(|| grab("0")).ok_or("ffmpeg gave no frame")?;
    decode(&out.stdout)
}

/// `id` is a video's, the whole address of a channel's picture, or a local file's.
fn download(id: &str) -> Result<Thumb, String> {
    if let Some(path) = id.strip_prefix(COVER) {
        return cover(std::path::Path::new(path));
    }
    if let Some(path) = id.strip_prefix(FRAME) {
        return frame(std::path::Path::new(path));
    }
    let url = match id.starts_with("https://") {
        true => id.to_owned(),
        false => format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"),
    };
    let agent: ureq::Agent = crate::http::config().timeout_global(Some(Duration::from_secs(10))).build().into();
    let mut jpeg = Vec::new();
    let reply = agent.get(&url).call().map_err(|e| e.to_string())?;
    reply.into_body().into_reader().take(1 << 20).read_to_end(&mut jpeg).map_err(|e| e.to_string())?;
    decode(&jpeg)
}

/// A JPEG, or the PNG some profile pictures are.
fn decode(bytes: &[u8]) -> Result<Thumb, String> {
    let image = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let rgb = image.to_rgb8();
    Ok(Thumb { width: rgb.width(), height: rgb.height(), rgb: rgb.into_raw() })
}

/// The thumbnail in half blocks: the character's color is the upper pixel,
/// its background the lower one.
fn blocks(thumb: &Thumb, buffer: &mut Buffer, area: Rect, true_color: bool) {
    let area = area.intersection(buffer.area);
    let Some(source) = image::RgbImage::from_raw(thumb.width, thumb.height, thumb.rgb.clone()) else { return };
    if area.is_empty() {
        return;
    }
    let size = (u32::from(area.width), u32::from(area.height) * 2);
    let small = image::imageops::resize(&source, size.0, size.1, image::imageops::FilterType::Triangle);
    let color = |x: u16, y: u32| {
        let [r, g, b] = small.get_pixel(u32::from(x), y).0;
        if true_color {
            Color::Rgb(r, g, b)
        } else {
            // The 6×6×6 cube of the 256 colors.
            let step = |v: u8| ((u16::from(v) * 5 + 127) / 255) as u8;
            Color::Indexed(16 + 36 * step(r) + 6 * step(g) + step(b))
        }
    };
    for row in 0..area.height {
        for column in 0..area.width {
            if let Some(cell) = buffer.cell_mut((area.x + column, area.y + row)) {
                let upper = u32::from(row) * 2;
                cell.set_symbol("▀").set_fg(color(column, upper)).set_bg(color(column, upper + 1));
            }
        }
    }
}

/// Removes our image (and frees it in kitty).
fn delete() -> String {
    format!("\x1b_Ga=d,d=I,i={IMAGE_ID},q=2\x1b\\")
}

/// Sends `thumb` and places it scaled to `area`, leaving the cursor where it was.
fn place(thumb: &Thumb, area: Rect) -> String {
    let data = base64::engine::general_purpose::STANDARD.encode(&thumb.rgb);
    let chunks: Vec<&[u8]> = data.as_bytes().chunks(CHUNK).collect();
    let mut out = format!("\x1b7\x1b[{};{}H", area.y + 1, area.x + 1);
    for (i, chunk) in chunks.iter().enumerate() {
        let more = u8::from(i + 1 < chunks.len());
        let chunk = std::str::from_utf8(chunk).unwrap_or_default();
        if i == 0 {
            out.push_str(&format!(
                "\x1b_Ga=T,f=24,s={},v={},i={IMAGE_ID},c={},r={},C=1,q=2,m={more};{chunk}\x1b\\",
                thumb.width, thumb.height, area.width, area.height
            ));
        } else {
            out.push_str(&format!("\x1b_Gm={more};{chunk}\x1b\\"));
        }
    }
    out.push_str("\x1b8");
    out
}

/// iTerm2's inline image protocol: a PNG scaled to the cells.
fn place_iterm2(thumb: &Thumb, area: Rect) -> String {
    let mut png = Vec::new();
    let encoded = image::codecs::png::PngEncoder::new(&mut png).write_image(
        &thumb.rgb,
        thumb.width,
        thumb.height,
        image::ExtendedColorType::Rgb8,
    );
    if encoded.is_err() {
        return String::new();
    }
    let data = base64::engine::general_purpose::STANDARD.encode(&png);
    format!(
        "\x1b7\x1b[{};{}H\x1b]1337;File=inline=1;size={};width={};height={};preserveAspectRatio=0:{data}\x07\x1b8",
        area.y + 1,
        area.x + 1,
        png.len(),
        area.width,
        area.height
    )
}

/// Sixel: the thumbnail scaled to the area's pixels, in 256 colors (3-3-2 bits).
fn place_sixel(thumb: &Thumb, area: Rect, cell: (u16, u16)) -> String {
    let width = (u32::from(area.width) * u32::from(cell.0)).max(1);
    let height = (u32::from(area.height) * u32::from(cell.1)).max(1);
    let Some(source) = image::RgbImage::from_raw(thumb.width, thumb.height, thumb.rgb.clone()) else {
        return String::new();
    };
    let scaled = image::imageops::resize(&source, width, height, image::imageops::FilterType::Triangle);
    let index = |p: &image::Rgb<u8>| (p[0] >> 5) << 5 | (p[1] >> 5) << 2 | p[2] >> 6;
    let mut out = format!("\x1b7\x1b[{};{}H\x1bP0;1;0q\"1;1;{width};{height}", area.y + 1, area.x + 1);
    // Palette: percentages 0-100 per channel.
    for i in 0..=255_u32 {
        let (r, g, b) = ((i >> 5) & 7, (i >> 2) & 7, i & 3);
        out.push_str(&format!("#{i};2;{};{};{}", r * 100 / 7, g * 100 / 7, b * 100 / 3));
    }
    for band in (0..height).step_by(6) {
        let rows = (height - band).min(6);
        // For each color of the band, the sixel bit pattern of every column.
        let mut masks: HashMap<u8, Vec<u8>> = HashMap::new();
        for x in 0..width {
            for dy in 0..rows {
                let color = index(scaled.get_pixel(x, band + dy));
                masks.entry(color).or_insert_with(|| vec![0; width as usize])[x as usize] |= 1 << dy;
            }
        }
        let mut colors: Vec<_> = masks.into_iter().collect();
        colors.sort_by_key(|(c, _)| *c);
        for (n, (color, mask)) in colors.iter().enumerate() {
            out.push_str(&format!("#{color}"));
            let mut x = 0;
            while x < mask.len() {
                let run = mask[x..].iter().take_while(|&&m| m == mask[x]).count();
                let ch = (63 + mask[x]) as char;
                if run > 3 {
                    out.push_str(&format!("!{run}{ch}"));
                } else {
                    out.extend(std::iter::repeat_n(ch, run));
                }
                x += run;
            }
            // `$` returns to the band's start for the next color, `-` goes down.
            out.push(if n + 1 < colors.len() { '$' } else { '-' });
        }
    }
    out.push_str("\x1b\\\x1b8");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thumb(width: u32, height: u32) -> Thumb {
        Thumb { width, height, rgb: vec![7; (width * height * 3) as usize] }
    }

    #[test]
    fn a_song_without_a_picture_takes_the_cover_file_beside_it() {
        let dir = crate::config::temp_dir("cover");
        std::fs::write(dir.join("01.mp3"), "").unwrap();
        assert!(cover(&dir.join("01.mp3")).is_err(), "no cover anywhere");
        image::RgbImage::from_pixel(4, 4, image::Rgb([200, 10, 10])).save(dir.join("cover.png")).unwrap();
        let found = cover(&dir.join("01.mp3")).unwrap();
        assert_eq!((found.width, found.height), (4, 4));
    }

    #[test]
    fn local_pictures_are_asked_by_their_key() {
        let missing = format!("{COVER}/no/such/song.mp3");
        assert!(download(&missing).is_err());
        assert!(download(&format!("{FRAME}/no/such/video.mp4")).is_err());
    }

    #[test]
    fn placing_sends_chunked_rgb_scaled_to_the_cells() {
        let out = place(&thumb(64, 36), Rect::new(10, 4, 40, 11));
        assert!(out.starts_with("\x1b7\x1b[5;11H\x1b_Ga=T,f=24,s=64,v=36,i="), "{out:.60}");
        assert!(out.contains(",c=40,r=11,C=1,q=2,m=1;"), "first chunk says more follow");
        assert!(out.contains("\x1b_Gm=0;"), "last chunk ends it");
        assert!(out.ends_with("\x1b\\\x1b8"), "cursor restored");
        let chunks = out.matches("\x1b_G").count();
        assert_eq!(chunks, (64 * 36 * 3_usize).div_ceil(3) * 4 / CHUNK + 1);
    }

    #[test]
    fn small_images_go_in_one_chunk() {
        let out = place(&thumb(2, 2), Rect::new(0, 0, 4, 2));
        assert!(out.contains(",m=0;"));
        assert_eq!(out.matches("\x1b_G").count(), 1);
    }

    fn env<'a>(vars: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |key| vars.iter().find(|(k, _)| *k == key).map(|(_, v)| (*v).to_owned())
    }

    #[test]
    fn detects_the_protocol_of_the_terminal() {
        assert_eq!(Graphics::detect(env(&[("KITTY_WINDOW_ID", "1")])), Some(Graphics::Kitty));
        assert_eq!(Graphics::detect(env(&[("TERM_PROGRAM", "iTerm.app")])), Some(Graphics::Iterm2));
        assert_eq!(Graphics::detect(env(&[("TERM_PROGRAM", "WezTerm")])), Some(Graphics::Iterm2));
        assert_eq!(Graphics::detect(env(&[("TERM", "foot")])), Some(Graphics::Sixel));
        assert_eq!(Graphics::detect(env(&[("TERM", "xterm-256color")])), Some(Graphics::Blocks));
        assert_eq!(Graphics::detect(env(&[("TERM", "foot"), ("TMUX", "1")])), Some(Graphics::Blocks));
        assert_eq!(Graphics::detect(env(&[("ZELLIJ", "0"), ("KITTY_WINDOW_ID", "1")])), Some(Graphics::Blocks));
        assert_eq!(Graphics::detect(env(&[("TERM", "linux")])), None);
        assert_eq!(Graphics::detect(env(&[("TUBETUI_GRAPHICS", "sixel"), ("TMUX", "1")])), Some(Graphics::Sixel));
        assert_eq!(Graphics::detect(env(&[("TUBETUI_GRAPHICS", "none"), ("TERM", "foot")])), None);
    }

    #[test]
    fn blocks_put_two_pixels_in_each_cell() {
        // Top half red, bottom half blue, into one cell of a 3×2 screen.
        let rgb = [[255, 0, 0], [0, 0, 255]].concat();
        let picture = Thumb { width: 1, height: 2, rgb };
        let mut screen = Buffer::empty(Rect::new(0, 0, 3, 2));
        blocks(&picture, &mut screen, Rect::new(1, 0, 1, 1), true);
        let cell = &screen[(1, 0)];
        assert_eq!((cell.symbol(), cell.fg, cell.bg), ("▀", Color::Rgb(255, 0, 0), Color::Rgb(0, 0, 255)));
        assert_eq!(screen[(0, 0)].symbol(), " ", "only inside its area");
        blocks(&picture, &mut screen, Rect::new(2, 1, 5, 5), false);
        assert!(matches!(screen[(2, 1)].fg, Color::Indexed(_)), "clipped to the screen");
    }

    #[test]
    fn only_st_is_asked_about_graphics() {
        assert!(worth_asking(env(&[("TERM", "st-256color")])));
        assert!(!worth_asking(env(&[("TERM", "screen")])));
        assert!(!worth_asking(env(&[("TERM", "st-256color"), ("TMUX", "1")])));
        assert!(!worth_asking(env(&[("TERM", "st-256color"), ("TUBETUI_GRAPHICS", "none")])));
        assert!(says_kitty(b"\x1b_Gi=31;OK\x1b\\\x1b[?6c"));
        assert!(!says_kitty(b"\x1b[?6c"), "an unpatched st only answers the second");
        assert!(answered(b"\x1b[?6c") && !answered(b"\x1b_Gi=31;OK\x1b\\"));
    }

    #[test]
    fn iterm2_sends_a_png_scaled_to_the_cells() {
        let out = place_iterm2(&thumb(4, 4), Rect::new(1, 2, 20, 5));
        assert!(out.starts_with("\x1b7\x1b[3;2H\x1b]1337;File=inline=1;size="), "{out:.60}");
        assert!(out.contains(";width=20;height=5;preserveAspectRatio=0:"));
        assert!(out.ends_with("\x07\x1b8"));
    }

    #[test]
    fn sixel_draws_bands_of_six_pixels() {
        // 2x1 cells of 4x12 px: 8x12 pixels, two bands.
        let out = place_sixel(&thumb(4, 4), Rect::new(0, 0, 2, 1), (4, 12));
        assert!(out.starts_with("\x1b7\x1b[1;1H\x1bP0;1;0q\"1;1;8;12#0;2;0;0;0"), "{out:.60}");
        assert!(out.ends_with("\x1b\\\x1b8"));
        assert_eq!(out.matches('-').count(), 2, "one line feed per band");
        assert!(out.contains("!8~"), "a flat color is one run of full sixels");
    }

    #[test]
    fn only_downloaded_thumbnails_are_shown() {
        let mut thumbs = Thumbnails::default();
        thumbs.show(Some(("missing".into(), Rect::new(0, 0, 4, 2))));
        assert_eq!(thumbs.shown, None);
        thumbs.cache.insert("a".into(), thumb(2, 2));
        thumbs.show(Some(("a".into(), Rect::new(0, 0, 4, 2))));
        assert_eq!(thumbs.shown, Some(("a".into(), Rect::new(0, 0, 4, 2))));
        thumbs.forget();
        assert_eq!(thumbs.shown, None);
    }

    #[test]
    fn decodes_jpeg() {
        let mut jpeg = Vec::new();
        let image = image::RgbImage::from_pixel(8, 4, image::Rgb([200, 10, 10]));
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg).encode_image(&image).ok();
        if jpeg.is_empty() {
            return; // encoder not built with this feature set
        }
        let thumb = decode(&jpeg).unwrap();
        assert_eq!((thumb.width, thumb.height, thumb.rgb.len()), (8, 4, 96));
    }
}
