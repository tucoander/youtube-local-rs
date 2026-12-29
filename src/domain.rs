use std::path::PathBuf;

/// A video that exists locally and is ready to play offline.
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct Video {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub duration_secs: Option<f64>,
    pub thumbnail_url: Option<String>,
    /// Local thumbnail file (managed folders or flat legacy folders).
    pub thumbnail_path: Option<PathBuf>,
    pub media_path: PathBuf,
    pub info_path: Option<PathBuf>,
    /// True when the video lives as loose `<id>.mp4` files in the library root,
    /// which is how the legacy backend stored its downloads.
    pub flat: bool,
    pub modified: u64,
}

/// A normalized YouTube search result. Nothing is downloaded yet.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchResult {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub duration_secs: Option<u64>,
    pub thumbnail_url: String,
}

pub const VIDEO_EXTENSIONS: &[&str] = &["mp4", "webm", "mkv", "mov", "m4v"];
pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp"];

pub fn is_valid_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Extracts a YouTube video id from the common URL shapes accepted by the app.
///
/// Supported: watch?v=, youtu.be/, /shorts/, /embed/, /live/, /v/ and
/// youtube-nocookie embeds. Playlist, channel and arbitrary URLs are rejected.
pub fn parse_video_id(input: &str) -> Option<String> {
    let input = input.trim().trim_matches(|c| c == '<' || c == '>');
    if input.is_empty() || input.chars().any(char::is_whitespace) {
        return None;
    }

    let without_scheme = if let Some((scheme, rest)) = input.split_once("://") {
        let lower = scheme.to_ascii_lowercase();
        if lower != "http" && lower != "https" {
            return None;
        }
        rest
    } else {
        input
    };

    let without_fragment = without_scheme.split('#').next().unwrap_or("");
    let (authority, path_and_query) = match without_fragment.find('/') {
        Some(i) => (&without_fragment[..i], &without_fragment[i..]),
        None => (without_fragment, ""),
    };
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = host_port
        .split(':')
        .next()
        .unwrap_or(host_port)
        .to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);

    let (path, query) = match path_and_query.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (path_and_query, None),
    };

    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

    let candidate = if host == "youtu.be" {
        segments.first().copied()
    } else if host == "youtube.com"
        || host == "m.youtube.com"
        || host == "music.youtube.com"
        || host.ends_with(".youtube.com")
        || host == "youtube-nocookie.com"
        || host.ends_with(".youtube-nocookie.com")
    {
        match segments.first().copied() {
            Some("watch") => query.and_then(|q| query_param(q, "v")),
            Some("shorts") | Some("embed") | Some("live") | Some("v") => segments.get(1).copied(),
            _ => None,
        }
    } else {
        None
    }?;

    if is_valid_id(candidate) {
        Some(candidate.to_string())
    } else {
        None
    }
}

fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        if k == key {
            Some(v)
        } else {
            None
        }
    })
}

pub fn canonical_url(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
}

/// `83` -> `"1:23"`, `3723` -> `"1:02:03"`.
pub fn format_time_secs(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return "0:00".to_string();
    }
    let total = secs.floor() as u64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let seconds = total % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

pub fn format_duration(secs: Option<u64>) -> String {
    match secs {
        Some(s) => format_time_secs(s as f64),
        None => "--:--".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_youtube_urls() {
        let cases = [
            ("https://www.youtube.com/watch?v=dQw4w9WgXcQ", "dQw4w9WgXcQ"),
            (
                "https://youtube.com/watch?v=dQw4w9WgXcQ&t=42s",
                "dQw4w9WgXcQ",
            ),
            (
                "https://m.youtube.com/watch?feature=share&v=dQw4w9WgXcQ",
                "dQw4w9WgXcQ",
            ),
            ("https://youtu.be/dQw4w9WgXcQ?si=abc", "dQw4w9WgXcQ"),
            ("https://www.youtube.com/shorts/dQw4w9WgXcQ", "dQw4w9WgXcQ"),
            ("https://www.youtube.com/embed/dQw4w9WgXcQ", "dQw4w9WgXcQ"),
            (
                "https://www.youtube.com/live/dQw4w9WgXcQ?feature=share",
                "dQw4w9WgXcQ",
            ),
            (
                "https://music.youtube.com/watch?v=dQw4w9WgXcQ",
                "dQw4w9WgXcQ",
            ),
            ("youtube.com/watch?v=dQw4w9WgXcQ", "dQw4w9WgXcQ"),
            (
                "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ",
                "dQw4w9WgXcQ",
            ),
            ("  https://youtu.be/dQw4w9WgXcQ  ", "dQw4w9WgXcQ"),
        ];
        for (url, id) in cases {
            assert_eq!(parse_video_id(url).as_deref(), Some(id), "{url}");
        }
    }

    #[test]
    fn rejects_non_video_urls_and_bad_ids() {
        let cases = [
            "https://www.youtube.com/playlist?list=PL123",
            "https://www.youtube.com/watch?v=short",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQextra",
            "https://example.com/watch?v=dQw4w9WgXcQ",
            "https://notyoutube.com/watch?v=dQw4w9WgXcQ",
            "https://evil-youtube.com/watch?v=dQw4w9WgXcQ",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "dQw4w9WgXcQ",
            "lofi hip hop",
            "",
            "https://www.youtube.com/watch",
            "https://youtu.be/",
        ];
        for url in cases {
            assert_eq!(parse_video_id(url), None, "{url}");
        }
    }

    #[test]
    fn validates_ids_strictly() {
        assert!(is_valid_id("dQw4w9WgXcQ"));
        assert!(is_valid_id("a_b-cD12345"));
        assert!(!is_valid_id("../../etc/p"));
        assert!(!is_valid_id("dQw4w9WgXc"));
        assert!(!is_valid_id("dQw4w9WgXcQ!"));
    }

    #[test]
    fn formats_times() {
        assert_eq!(format_time_secs(0.0), "0:00");
        assert_eq!(format_time_secs(83.9), "1:23");
        assert_eq!(format_time_secs(3723.0), "1:02:03");
        assert_eq!(format_duration(None), "--:--");
        assert_eq!(format_duration(Some(65)), "1:05");
    }
}
