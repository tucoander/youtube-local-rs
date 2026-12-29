use crate::domain::{is_valid_id, parse_video_id, SearchResult};
use crate::runtime::Runtime;
use serde_json::Value;
use std::process::Command;

pub const SEARCH_LIMIT: usize = 12;

/// Searches YouTube with yt-dlp's `ytsearch` extractor. No Google API key is needed.
pub fn search_videos(query: &str, runtime: &Runtime) -> Result<Vec<SearchResult>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("Digite um termo para pesquisar.".into());
    }
    let yt_dlp = runtime.yt_dlp.clone().ok_or_else(|| {
        "yt-dlp não encontrado. Reinstale o pacote ou defina YOUTUBE_LOCAL_YTDLP.".to_string()
    })?;

    let mut command = Command::new(yt_dlp);
    command
        .env("NO_COLOR", "1")
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .arg("--ignore-config")
        .arg("--flat-playlist")
        .arg("--dump-json")
        .arg("--playlist-end")
        .arg(SEARCH_LIMIT.to_string())
        .arg("--no-warnings")
        .arg("--")
        .arg(format!("ytsearch{SEARCH_LIMIT}:{query}"));
    if let Some(path) = runtime.child_path_env() {
        command.env("PATH", path);
    }
    let output = command
        .output()
        .map_err(|e| format!("não foi possível iniciar a busca: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let details: String = stderr
            .lines()
            .rev()
            .take(6)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n");
        return Err(if details.trim().is_empty() {
            "A busca falhou. Verifique sua conexão com a internet.".to_string()
        } else {
            format!("A busca falhou: {}", details.trim())
        });
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut results: Vec<SearchResult> = Vec::new();
    for line in stdout.lines() {
        if let Some(item) = parse_search_item(line) {
            if !results.iter().any(|existing| existing.id == item.id) {
                results.push(item);
            }
            if results.len() >= SEARCH_LIMIT {
                break;
            }
        }
    }
    if results.is_empty() {
        Err("Nenhum vídeo encontrado para essa busca.".into())
    } else {
        Ok(results)
    }
}

pub fn parse_search_item(line: &str) -> Option<SearchResult> {
    let value: Value = serde_json::from_str(line).ok()?;
    let mut id = value
        .get("id")
        .and_then(Value::as_str)
        .map(str::to_string)?;
    if !is_valid_id(&id) {
        // Some extractors put the URL in `id`; recover the canonical id when possible.
        id = value
            .get("url")
            .and_then(Value::as_str)
            .and_then(parse_video_id)?;
    }
    if !is_valid_id(&id) {
        return None;
    }
    let title = value
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&id)
        .to_string();
    let channel = value
        .get("channel")
        .or_else(|| value.get("uploader"))
        .or_else(|| value.get("creator"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let duration_secs = value
        .get("duration")
        .and_then(|d| d.as_u64().or_else(|| d.as_f64().map(|f| f.max(0.0) as u64)));
    Some(SearchResult {
        thumbnail_url: format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"),
        id,
        title,
        channel,
        duration_secs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ytdlp_flat_search_entry() {
        let line = r#"{"_type":"url","ie_key":"Youtube","id":"dQw4w9WgXcQ","url":"https://www.youtube.com/watch?v=dQw4w9WgXcQ","title":"Never Gonna Give You Up","duration":213,"channel":"Rick Astley","uploader":"Rick Astley","thumbnails":[]}"#;
        let item = parse_search_item(line).unwrap();
        assert_eq!(item.id, "dQw4w9WgXcQ");
        assert_eq!(item.title, "Never Gonna Give You Up");
        assert_eq!(item.channel, "Rick Astley");
        assert_eq!(item.duration_secs, Some(213));
        assert_eq!(
            item.thumbnail_url,
            "https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg"
        );
    }

    #[test]
    fn handles_missing_duration_and_legacy_channel_field() {
        let line =
            r#"{"id":"jNQXAC9IVRw","title":"Me at the zoo","channel":"jawed","duration":null}"#;
        let item = parse_search_item(line).unwrap();
        assert_eq!(item.duration_secs, None);
        assert_eq!(item.channel, "jawed");
    }

    #[test]
    fn rejects_invalid_entries() {
        assert!(parse_search_item("not json").is_none());
        assert!(parse_search_item(r#"{"id":"short","title":"x"}"#).is_none());
        assert!(parse_search_item(r#"{"title":"missing id"}"#).is_none());
        assert!(
            parse_search_item(r#"{"id":"https://example.com/watch?v=abc","title":"x"}"#).is_none()
        );
    }

    #[test]
    fn recovers_id_from_url_when_needed() {
        let line = r#"{"id":"https://youtu.be/dQw4w9WgXcQ","url":"https://youtu.be/dQw4w9WgXcQ","title":"From URL"}"#;
        let item = parse_search_item(line).unwrap();
        assert_eq!(item.id, "dQw4w9WgXcQ");
    }
}
