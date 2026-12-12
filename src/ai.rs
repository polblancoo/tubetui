//! A summary of a video written by a language model of the user's choice,
//! from the video's subtitles. Off until `[ai] model` is set in `config.toml`.
//! Anything that speaks the OpenAI chat format works: Ollama on this computer
//! (the default address), llama.cpp, LM Studio, or a hosted service with a key.

use std::time::Duration;

use serde_json::{Value, json};

use crate::config::AiConfig;
use crate::domain::clock;

/// What goes to the model: more than this is thinned out evenly.
const MAX_CHARS: usize = 24_000;

/// The subtitles as `[m:ss] line` rows, thinned to fit what a model reads.
pub fn prepare(lines: &[(u32, String)]) -> String {
    let rows: Vec<String> = lines.iter().map(|(second, text)| format!("[{}] {text}", clock(*second))).collect();
    let total: usize = rows.iter().map(|r| r.len() + 1).sum();
    if total <= MAX_CHARS {
        return rows.join("\n");
    }
    let keep_every = total.div_ceil(MAX_CHARS);
    rows.iter().step_by(keep_every).cloned().collect::<Vec<_>>().join("\n")
}

fn request(config: &AiConfig, title: &str, transcript: &str, language: &str) -> Value {
    let system = format!(
        "You summarize YouTube videos from their subtitles. Answer in {language}. \
         Start with one line, the gist. Then 5 to 8 bullet points; each begins with the [m:ss] \
         where the point is discussed. Stay faithful to the text and do not invent anything."
    );
    json!({
        "model": config.model,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": format!("Title: {title}\n\nSubtitles:\n{transcript}") },
        ],
        "temperature": 0.2,
        "stream": false,
    })
}

/// The text of the model's answer.
pub fn parse_answer(reply: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(reply).map_err(|e| e.to_string())?;
    if let Some(error) = value["error"]["message"].as_str().or_else(|| value["error"].as_str()) {
        return Err(error.to_owned());
    }
    value["choices"][0]["message"]["content"]
        .as_str()
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .ok_or_else(|| "the model sent no text".to_owned())
}

/// Asks the model; blocking, it can take a minute with a model on this computer.
pub fn summarize(config: &AiConfig, title: &str, transcript: &str, language: &str) -> Result<String, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(180)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut call = agent.post(&config.url).header("Content-Type", "application/json");
    if !config.key_env.is_empty() {
        let key = std::env::var(&config.key_env).map_err(|_| format!("${} is not set", config.key_env))?;
        call = call.header("Authorization", &format!("Bearer {key}"));
    }
    let body = request(config, title, transcript, language).to_string();
    let reply = call
        .send(body)
        .and_then(|mut reply| reply.body_mut().read_to_string())
        .map_err(|e| e.to_string())?;
    parse_answer(&reply)
}

/// A file name made from a video title: no path separators or characters other systems refuse.
fn file_stem(title: &str) -> String {
    let clean: String =
        title.chars().map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() { ' ' } else { c }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean: String = clean.trim_matches('.').chars().take(120).collect();
    if clean.is_empty() { "summary".into() } else { clean }
}

/// The summary as a small Markdown note: the title as a heading, minutes in bold, a line about where it came from.
pub fn markdown(title: &str, text: &str) -> String {
    let mut out = format!("# {}\n\n> AI summary written by tubetui from the video's subtitles.\n\n", title.trim());
    for line in text.lines() {
        let trimmed = line.trim_start();
        let stamp_end = trimmed.find(|c: char| !(c.is_ascii_digit() || c == ':')).unwrap_or(trimmed.len());
        let stamp = &trimmed[..stamp_end];
        let is_stamp = stamp.contains(':') && stamp.chars().next().is_some_and(|c| c.is_ascii_digit()) && !stamp.ends_with(':') ;
        let is_stamp = is_stamp || (stamp.contains(':') && stamp.ends_with(':') && stamp.len() > 2);
        if is_stamp {
            let stamp = stamp.trim_end_matches(':');
            let rest = trimmed[stamp.len()..].trim_start_matches(':').trim_start();
            out.push_str(&format!("- **{stamp}** {rest}\n"));
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Write the summary to `<dir>/<video title>.md`, never over an existing file. Returns where it went.
pub fn save_markdown(dir: &std::path::Path, title: &str, text: &str) -> std::io::Result<std::path::PathBuf> {
    std::fs::create_dir_all(dir)?;
    let stem = file_stem(title);
    let mut path = dir.join(format!("{stem}.md"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem} ({n}).md"));
        n += 1;
    }
    std::fs::write(&path, markdown(title, text))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtitles_are_timestamped_and_thinned_when_too_long() {
        let short = vec![(5, "hello".to_owned()), (65, "world".to_owned())];
        assert_eq!(prepare(&short), "[0:05] hello\n[1:05] world");
        let long: Vec<(u32, String)> = (0..5000).map(|i| (i, "x".repeat(40))).collect();
        let text = prepare(&long);
        assert!(text.len() <= MAX_CHARS + 100, "{}", text.len());
        assert!(text.starts_with("[0:00]") && text.lines().count() > 100, "still spread over the whole video");
    }

    #[test]
    fn answers_and_errors_are_read() {
        let ok = r#"{"choices":[{"message":{"content":"  The gist.\n- [0:05] point  "}}]}"#;
        assert_eq!(parse_answer(ok).unwrap(), "The gist.\n- [0:05] point");
        let refused = r#"{"error":{"message":"model not found"}}"#;
        assert_eq!(parse_answer(refused).unwrap_err(), "model not found");
        assert!(parse_answer("{}").is_err() && parse_answer("nope").is_err());
    }

    #[test]
    fn the_request_names_the_model_and_the_language() {
        let config = AiConfig { model: "llama3".into(), ..AiConfig::default() };
        let body = request(&config, "T", "[0:00] hi", "Spanish");
        assert_eq!(body["model"], "llama3");
        assert!(body["messages"][0]["content"].as_str().unwrap().contains("Answer in Spanish"));
        assert!(body["messages"][1]["content"].as_str().unwrap().contains("Title: T"));
    }

    #[test]
    fn summary_becomes_a_markdown_note_named_after_the_video() {
        let md = markdown("Rust: in 100 seconds", "Short intro.\n0:46 ownership\n- 1:17 borrowing");
        assert!(md.starts_with("# Rust: in 100 seconds\n"));
        assert!(md.contains("- **0:46** ownership"));
        assert!(md.contains("Short intro."));
        assert_eq!(file_stem("a/b: c?*\"d\""), "a b c d");
        let dir = std::env::temp_dir().join(format!("tubetui-md-{}", std::process::id()));
        let first = save_markdown(&dir, "A/B", "x").unwrap();
        let second = save_markdown(&dir, "A/B", "y").unwrap();
        assert_eq!(first.file_name().unwrap(), "A B.md");
        assert_eq!(second.file_name().unwrap(), "A B (2).md");
        let _ = std::fs::remove_dir_all(dir);
    }
}
