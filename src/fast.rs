//! Fast playback: asks YouTube for a video's streams directly (one InnerTube
//! request) instead of waiting for yt-dlp. Anything it can't do returns an
//! error, and the video plays through yt-dlp as usual.

use std::time::Duration;

use serde_json::{Value, json};

use crate::config::{Language, PlayerConfig};
use crate::player::Mode;

/// The client that, for now, gets stream addresses that need no signature
/// solving nor proof-of-origin token. When YouTube closes it, fast playback
/// stops working and everything falls back to yt-dlp.
const CLIENT_NAME: &str = "VISIONOS";
const CLIENT_ID: &str = "101";
const CLIENT_VERSION: &str = "1.02";
/// The streams are asked for and played with the same user agent.
pub const USER_AGENT: &str =
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
/// Short: yt-dlp is waiting as the plan B.
const TIMEOUT: Duration = Duration::from_secs(5);

/// What mpv needs to play a video without yt-dlp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Direct {
    /// The sound alone, or an `edl://` joining picture and sound.
    pub source: String,
    pub title: String,
    /// WebVTT subtitles in the configured language.
    pub subtitles: Option<String>,
}

/// Asks YouTube for the streams of `video`, without the login.
pub fn resolve(video: &str, config: &PlayerConfig, mode: Mode, audio_only: bool) -> Result<Direct, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(TIMEOUT)).build().into();
    let visitor = call(&agent, "visitor_id", None, json!({}))?;
    let visitor = visitor["responseContext"]["visitorData"].as_str().ok_or("no visitor data")?;
    let body = json!({ "videoId": video, "contentCheckOk": true, "racyCheckOk": true });
    let response = call(&agent, "player", Some(visitor), body)?;
    pick(&response, config, mode, audio_only)
}

fn call(agent: &ureq::Agent, endpoint: &str, visitor: Option<&str>, mut body: Value) -> Result<Value, String> {
    body["context"] = json!({ "client": {
        "clientName": CLIENT_NAME,
        "clientVersion": CLIENT_VERSION,
        "deviceMake": "Apple",
        "deviceModel": "RealityDevice17,1",
        "osName": "visionOS",
        "osVersion": "26.5.23O471",
        "userAgent": USER_AGENT,
        "hl": "en",
        "visitorData": visitor.unwrap_or_default(),
    } });
    let mut request = agent
        .post(&format!("https://www.youtube.com/youtubei/v1/{endpoint}?prettyPrint=false"))
        .header("Content-Type", "application/json")
        .header("User-Agent", USER_AGENT)
        .header("X-Youtube-Client-Name", CLIENT_ID)
        .header("X-Youtube-Client-Version", CLIENT_VERSION);
    if let Some(visitor) = visitor {
        request = request.header("X-Goog-Visitor-Id", visitor);
    }
    let text = request
        .send(body.to_string())
        .and_then(|mut reply| reply.body_mut().read_to_string())
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// Chooses picture, sound and subtitles from a `player` response, following
/// the same preferences yt-dlp gets.
fn pick(response: &Value, config: &PlayerConfig, mode: Mode, audio_only: bool) -> Result<Direct, String> {
    let status = response["playabilityStatus"]["status"].as_str().unwrap_or("no status");
    if status != "OK" {
        return Err(format!("not playable without login: {status}"));
    }
    let details = &response["videoDetails"];
    if details["isLive"].as_bool() == Some(true) {
        return Err("live stream".into());
    }
    let formats: Vec<&Value> = (response["streamingData"]["adaptiveFormats"].as_array().into_iter().flatten())
        .filter(|f| f["url"].is_string())
        .collect();
    let (sound, sound_lang) = pick_audio(&formats, config).ok_or("no audio stream")?;
    let source = if audio_only {
        sound.to_owned()
    } else {
        edl(pick_video(&formats, config, mode).ok_or("no video stream that fits")?, sound, sound_lang)
    };
    let subtitles = pick_subtitles(response, config)?;
    Ok(Direct { source, title: details["title"].as_str().unwrap_or_default().to_owned(), subtitles })
}

fn mime(format: &Value) -> &str {
    format["mimeType"].as_str().unwrap_or_default()
}

/// The best picture up to `max_height`: embedded video wants 30 fps at most,
/// then the preferred codec, then size.
fn pick_video<'a>(formats: &[&'a Value], config: &PlayerConfig, mode: Mode) -> Option<&'a str> {
    let number = |f: &Value, key: &str| f[key].as_u64().unwrap_or(0);
    (formats.iter())
        .filter(|f| mime(f).starts_with("video/"))
        .filter(|f| (1..=u64::from(config.max_height)).contains(&number(f, "height")))
        .max_by_key(|f| {
            let codec = mime(f).split_once("codecs=\"").map_or("", |(_, c)| c);
            (
                mode != Mode::Embedded || number(f, "fps") <= 30,
                !config.prefer_codec.is_empty() && codec.starts_with(&config.prefer_codec),
                !f["qualityLabel"].as_str().unwrap_or_default().contains("HDR"),
                number(f, "height"),
                number(f, "fps"),
                number(f, "bitrate"),
            )
        })?["url"]
        .as_str()
}

/// The best sound, in the dubbing language when that is the mode and the video
/// has it, else the original. Also says its language, when YouTube does.
fn pick_audio<'a>(formats: &[&'a Value], config: &PlayerConfig) -> Option<(&'a str, Option<&'a str>)> {
    // `es.3`, `en-US.4`
    let language = |f: &'a Value| f["audioTrack"]["id"].as_str().and_then(|id| id.split('.').next());
    let best = (formats.iter().copied())
        .filter(|f| mime(f).starts_with("audio/") && f["isDrc"].as_bool() != Some(true))
        .max_by_key(|f| {
            let track = &f["audioTrack"];
            let dubbed = config.language == Language::Dubbed
                && language(f).is_some_and(|l| l.starts_with(&config.sub_lang));
            (
                dubbed,
                track["displayName"].as_str().is_some_and(|name| name.contains("original")),
                track["audioIsDefault"].as_bool() == Some(true),
                f["bitrate"].as_u64().unwrap_or(0),
            )
        })?;
    Some((best["url"].as_str()?, language(best)))
}

/// Subtitles written for `sub_lang`, or else YouTube's automatic ones. When
/// subtitles are wanted and only a translation would do, that is yt-dlp's job:
/// YouTube refuses translations asked this way.
fn pick_subtitles(response: &Value, config: &PlayerConfig) -> Result<Option<String>, String> {
    let tracks = response["captions"]["playerCaptionsTracklistRenderer"]["captionTracks"].as_array();
    let Some(tracks) = tracks.filter(|t| !t.is_empty()) else { return Ok(None) };
    let found = (tracks.iter())
        .filter(|t| t["languageCode"].as_str().is_some_and(|l| l.starts_with(&config.sub_lang)))
        .min_by_key(|t| t["kind"].as_str() == Some("asr"))
        .and_then(|t| t["baseUrl"].as_str());
    match found {
        Some(url) => Ok(Some(format!("{url}&fmt=vtt"))),
        None if config.language == Language::Subtitles => Err("subtitles need translating".into()),
        None => Ok(None),
    }
}

/// Picture and sound as one thing for mpv, the way its yt-dlp hook does it.
/// `%N%` says how long the address that follows is, so it needs no escaping.
fn edl(video: &str, audio: &str, audio_lang: Option<&str>) -> String {
    let lang = audio_lang
        .filter(|l| l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        .map_or_else(String::new, |l| format!("!track_meta,lang={l};"));
    format!(
        "edl://!no_clip;!no_chapters;%{}%{video};!new_stream;!no_clip;!no_chapters;{lang}%{}%{audio}",
        video.len(),
        audio.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(url: &str, height: u32, fps: u32, codec: &str) -> Value {
        json!({ "url": url, "height": height, "fps": fps, "mimeType": format!("video/mp4; codecs=\"{codec}\"") })
    }

    fn audio(url: &str, bitrate: u32, track: Option<(&str, &str)>) -> Value {
        let mut format = json!({ "url": url, "bitrate": bitrate, "mimeType": "audio/webm; codecs=\"opus\"" });
        if let Some((id, name)) = track {
            format["audioTrack"] = json!({ "id": id, "displayName": name });
        }
        format
    }

    fn response(formats: Vec<Value>, captions: &[(&str, &str)]) -> Value {
        let tracks: Vec<Value> = (captions.iter())
            .map(|(lang, kind)| json!({ "languageCode": lang, "kind": kind, "baseUrl": format!("s:{lang}{kind}?x") }))
            .collect();
        json!({
            "playabilityStatus": { "status": "OK" },
            "videoDetails": { "title": "T" },
            "streamingData": { "adaptiveFormats": formats },
            "captions": { "playerCaptionsTracklistRenderer": { "captionTracks": tracks } },
        })
    }

    fn config(language: Language) -> PlayerConfig {
        PlayerConfig { language, ..PlayerConfig::default() }
    }

    fn dubbed_video() -> Value {
        response(
            vec![
                video("v1080", 1080, 30, "avc1.64"),
                video("v720", 720, 60, "avc1.4d"),
                video("v720vp9", 720, 30, "vp9"),
                video("v480", 480, 30, "avc1.4d"),
                audio("en", 140, Some(("en-US.4", "English (US) original"))),
                audio("es-low", 50, Some(("es.3", "Spanish"))),
                audio("es", 130, Some(("es.3", "Spanish"))),
                audio("fr", 200, Some(("fr.3", "French"))),
            ],
            &[],
        )
    }

    #[test]
    fn picture_follows_height_codec_and_frame_rate() {
        let r = dubbed_video();
        let source = |c: &PlayerConfig, mode| pick(&r, c, mode, false).unwrap().source;
        let mut c = config(Language::Original);
        assert!(source(&c, Mode::Window).contains("%v720;"), "720p, avc1");
        assert!(source(&c, Mode::Embedded).contains("%v480;"), "embedded: avc1 at 30 fps");
        c.prefer_codec = "vp9".into();
        assert!(source(&c, Mode::Window).contains("%v720vp9;"));
        c.max_height = 144;
        assert!(pick(&r, &c, Mode::Window, false).is_err(), "nothing fits: yt-dlp decides");
    }

    #[test]
    fn sound_is_dubbed_only_when_asked() {
        let r = dubbed_video();
        let sound = |language| pick(&r, &config(language), Mode::Window, true).unwrap().source;
        assert_eq!(sound(Language::Dubbed), "es");
        assert_eq!(sound(Language::Original), "en");
        assert_eq!(sound(Language::Subtitles), "en");
    }

    #[test]
    fn picture_and_sound_travel_together() {
        let r = dubbed_video();
        assert_eq!(
            pick(&r, &config(Language::Dubbed), Mode::Window, false).unwrap().source,
            "edl://!no_clip;!no_chapters;%4%v720;!new_stream;!no_clip;!no_chapters;!track_meta,lang=es;%2%es"
        );
    }

    #[test]
    fn written_subtitles_go_before_automatic_ones() {
        let r = response(vec![audio("a", 1, None)], &[("es", "asr"), ("es", ""), ("en", "")]);
        let direct = pick(&r, &config(Language::Subtitles), Mode::Window, true).unwrap();
        assert_eq!(direct.subtitles.as_deref(), Some("s:es?x&fmt=vtt"));
    }

    #[test]
    fn translated_subtitles_are_left_to_yt_dlp() {
        let r = response(vec![audio("a", 1, None)], &[("en", "asr")]);
        assert!(pick(&r, &config(Language::Subtitles), Mode::Window, true).is_err());
        assert_eq!(pick(&r, &config(Language::Original), Mode::Window, true).unwrap().subtitles, None);
    }

    #[test]
    fn what_needs_the_login_or_is_live_is_left_to_yt_dlp() {
        let mut r = dubbed_video();
        r["videoDetails"]["isLive"] = true.into();
        assert!(pick(&r, &config(Language::Original), Mode::Window, false).is_err());
        r["playabilityStatus"]["status"] = "LOGIN_REQUIRED".into();
        assert!(pick(&r, &config(Language::Original), Mode::Window, false).unwrap_err().contains("LOGIN_REQUIRED"));
    }
}
