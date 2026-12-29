use crate::domain::{canonical_url, is_valid_id};
use crate::library::{InstallOutcome, Library};
use crate::runtime::Runtime;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;

pub const PROGRESS_PREFIX: &str = "YLDL ";

/// Target video quality for new downloads.
///
/// The selection uses a *resolution ceiling*: yt-dlp picks the best stream whose
/// height is at most the chosen value, so choosing 720p on a 1080p-only video
/// downloads 720p; when no stream is at or below the ceiling, it falls back to the
/// best available stream instead of failing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoQuality {
    #[default]
    Best,
    P1080,
    P720,
    P480,
    P360,
}

impl VideoQuality {
    /// The ordered list of choices shown in the UI.
    pub const ALL: [VideoQuality; 5] = [
        VideoQuality::Best,
        VideoQuality::P1080,
        VideoQuality::P720,
        VideoQuality::P480,
        VideoQuality::P360,
    ];

    pub fn label(self) -> &'static str {
        match self {
            VideoQuality::Best => "Melhor disponível",
            VideoQuality::P1080 => "1080p",
            VideoQuality::P720 => "720p",
            VideoQuality::P480 => "480p",
            VideoQuality::P360 => "360p",
        }
    }

    fn ceiling(self) -> Option<u32> {
        match self {
            VideoQuality::Best => None,
            VideoQuality::P1080 => Some(1080),
            VideoQuality::P720 => Some(720),
            VideoQuality::P480 => Some(480),
            VideoQuality::P360 => Some(360),
        }
    }

    /// yt-dlp `-f` selector implementing the resolution ceiling.
    pub fn format_selector(self) -> String {
        match self.ceiling() {
            None => "bestvideo+bestaudio/best".to_string(),
            Some(h) => format!("bestvideo[height<={h}]+bestaudio/best[height<={h}]/best"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub percent: Option<f32>,
    pub speed_bps: Option<f64>,
    pub eta_secs: Option<u64>,
}

impl Progress {
    pub fn fraction(&self) -> Option<f32> {
        if let Some(p) = self.percent {
            return Some(p.clamp(0.0, 1.0));
        }
        match (self.downloaded_bytes, self.total_bytes) {
            (Some(done), Some(total)) if total > 0 => {
                Some((done as f32 / total as f32).clamp(0.0, 1.0))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum DownloadEvent {
    Progress { id: String, progress: Progress },
    Finished { id: String },
    Failed { id: String, error: String },
    Cancelled { id: String },
}

#[derive(Clone, Debug)]
pub struct DownloadRequest {
    pub id: String,
    pub url: String,
    pub quality: VideoQuality,
}

/// Kills the downloader process when requested. The worker owns cleanup and final events.
#[derive(Clone)]
pub struct CancelToken {
    stopped: Arc<AtomicBool>,
    child: Arc<Mutex<Option<std::process::Child>>>,
}

impl CancelToken {
    fn new() -> Self {
        Self {
            stopped: Arc::new(AtomicBool::new(false)),
            child: Arc::new(Mutex::new(None)),
        }
    }

    pub fn cancel(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Ok(mut guard) = self.child.lock() {
            if let Some(child) = guard.as_mut() {
                let _ = child.kill();
            }
        }
    }

    fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    fn set_child(&self, child: std::process::Child) {
        if let Ok(mut guard) = self.child.lock() {
            *guard = Some(child);
        }
    }

    fn take_child(&self) -> Option<std::process::Child> {
        self.child.lock().ok().and_then(|mut g| g.take())
    }
}

pub fn start_download(
    request: DownloadRequest,
    runtime: Runtime,
    library: Library,
    tx: Sender<DownloadEvent>,
) -> CancelToken {
    let token = CancelToken::new();
    let worker_token = token.clone();
    let id = request.id.clone();
    thread::spawn(move || {
        let outcome = run_download(&request, &runtime, &library, &tx, &worker_token);
        match outcome {
            Ok(outcome) => {
                if worker_token.is_stopped() {
                    let _ = tx.send(DownloadEvent::Cancelled { id });
                } else if outcome {
                    let _ = tx.send(DownloadEvent::Finished { id });
                }
            }
            Err(error) => {
                if worker_token.is_stopped() {
                    let _ = tx.send(DownloadEvent::Cancelled { id });
                } else {
                    let _ = tx.send(DownloadEvent::Failed { id, error });
                }
            }
        }
    });
    token
}

/// Returns `Ok(true)` when the video is available in the library afterwards.
fn run_download(
    request: &DownloadRequest,
    runtime: &Runtime,
    library: &Library,
    tx: &Sender<DownloadEvent>,
    token: &CancelToken,
) -> Result<bool, String> {
    if !is_valid_id(&request.id) {
        return Err("id de vídeo inválido".into());
    }
    if library.get(&request.id)?.is_some() {
        return Ok(true);
    }

    let yt_dlp = runtime.yt_dlp.clone().ok_or_else(|| {
        "yt-dlp não encontrado. Reinstale o pacote ou defina YOUTUBE_LOCAL_YTDLP.".to_string()
    })?;
    let staging = library.create_staging(&request.id)?;
    let result = run_ytdlp(request, runtime, &yt_dlp, &staging, tx, token, library);
    // The staging folder is never needed after install (install copies into a clean
    // sibling and atomically renames it into place).
    let _ = fs::remove_dir_all(&staging);
    let _ = fs::remove_dir_all(staging.with_file_name(format!(
        ".{}-publish",
        staging.file_name().and_then(|n| n.to_str()).unwrap_or("staging")
    )));
    result
}

fn run_ytdlp(
    request: &DownloadRequest,
    runtime: &Runtime,
    yt_dlp: &PathBuf,
    staging: &std::path::Path,
    tx: &Sender<DownloadEvent>,
    token: &CancelToken,
    library: &Library,
) -> Result<bool, String> {
    let mut command = Command::new(yt_dlp);
    command
        .current_dir(staging)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("NO_COLOR", "1")
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .arg("--ignore-config")
        .arg("--no-playlist")
        .arg("--newline")
        .arg("--merge-output-format")
        .arg("mp4")
        .arg("--write-info-json")
        .arg("--write-thumbnail")
        .arg("-f")
        .arg(request.quality.format_selector())
        .arg("--progress-template")
        .arg(format!(
            "download:{PROGRESS_PREFIX}%(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s %(progress.percent)s %(progress.speed)s %(progress.eta)s"
        ))
        .arg("-o")
        .arg("%(id)s.%(ext)s");
    if let Some(ffmpeg) = &runtime.ffmpeg {
        command.arg("--ffmpeg-location").arg(ffmpeg);
    }
    if runtime.deno.is_some() {
        command.arg("--js-runtimes").arg("deno");
    }
    if let Some(path) = runtime.child_path_env() {
        command.env("PATH", path);
    }
    let url = if request.url.trim().is_empty() {
        canonical_url(&request.id)
    } else {
        request.url.trim().to_string()
    };
    command.arg("--").arg(url);

    let mut child = command
        .spawn()
        .map_err(|e| format!("não foi possível iniciar o yt-dlp: {e}"))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    token.set_child(child);

    if token.is_stopped() {
        if let Some(mut child) = token.take_child() {
            let _ = child.kill();
        }
        return Ok(false);
    }

    let stderr_reader = thread::spawn(move || {
        let mut buf = String::new();
        if let Some(stderr) = stderr {
            let mut reader = BufReader::new(stderr);
            let mut raw = Vec::new();
            let _ = reader.read_to_end(&mut raw);
            buf = String::from_utf8_lossy(&raw).into_owned();
        }
        buf
    });

    let mut recent_log: Vec<String> = Vec::new();
    let mut last_progress: Option<Progress> = None;
    if let Some(stdout) = stdout {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    let trimmed = line.trim_end_matches(['\r', '\n']);
                    if let Some(progress) = parse_progress_line(trimmed) {
                        last_progress = Some(progress.clone());
                        let _ = tx.send(DownloadEvent::Progress {
                            id: request.id.clone(),
                            progress,
                        });
                    } else if !trimmed.trim().is_empty() {
                        if recent_log.len() >= 12 {
                            recent_log.remove(0);
                        }
                        recent_log.push(trimmed.to_string());
                    }
                }
                Err(_) => break,
            }
        }
    }

    let status = match token.take_child() {
        Some(mut child) => child
            .wait()
            .map_err(|e| format!("falha ao aguardar o yt-dlp: {e}"))?,
        None => return Ok(false),
    };
    let stderr_text = stderr_reader.join().unwrap_or_default();

    if token.is_stopped() {
        return Ok(false);
    }
    if !status.success() {
        let mut details = stderr_text.trim().to_string();
        if details.is_empty() {
            details = recent_log.join("\n");
        }
        return Err(clean_error(&details, status.code()));
    }

    // Emit a final 100% state so the UI doesn't freeze at 97% before the merge ends.
    if let Some(progress) = last_progress.as_mut() {
        progress.percent = Some(1.0);
        if let Some(total) = progress.total_bytes {
            progress.downloaded_bytes = Some(total);
        }
        let _ = tx.send(DownloadEvent::Progress {
            id: request.id.clone(),
            progress: progress.clone(),
        });
    }

    match library.install_from_staging(&request.id, staging)? {
        InstallOutcome::Installed(_) | InstallOutcome::AlreadyExists => Ok(true),
    }
}

fn clean_error(details: &str, code: Option<i32>) -> String {
    // Keep the useful tail of yt-dlp's error output; avoid dumping huge traces.
    let tail: String = details
        .lines()
        .rev()
        .take(8)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n");
    let tail = tail.trim();
    if tail.is_empty() {
        format!(
            "yt-dlp terminou com erro{}",
            code.map(|c| format!(" (código {c})")).unwrap_or_default()
        )
    } else {
        format!("Falha no download: {tail}")
    }
}

fn parse_number<T: std::str::FromStr>(token: &str) -> Option<T> {
    if token.eq_ignore_ascii_case("NA") || token.eq_ignore_ascii_case("none") || token == "N/A" {
        None
    } else {
        token.parse::<T>().ok()
    }
}

/// Parses one line emitted by yt-dlp's `--progress-template`.
///
/// Format after the prefix: downloaded total estimate percent speed eta. Any field
/// can be `NA`; bytes fields can arrive as floats in some yt-dlp versions.
pub fn parse_progress_line(line: &str) -> Option<Progress> {
    let rest = line.trim().strip_prefix(PROGRESS_PREFIX)?;
    let parts: Vec<&str> = rest.split_whitespace().collect();
    if parts.len() < 6 {
        return None;
    }
    let bytes = |token: &str| parse_number::<f64>(token).map(|v| v.max(0.0) as u64);
    let downloaded = bytes(parts[0]);
    let total = bytes(parts[1]);
    let estimate = bytes(parts[2]);
    let percent = parse_number::<f32>(parts[3]).map(|p| (p / 100.0).clamp(0.0, 1.0));
    let speed = parse_number::<f64>(parts[4]).filter(|s| *s >= 0.0);
    let eta = parse_number::<f64>(parts[5]).map(|v| v.max(0.0) as u64);
    let total = total.or(estimate);
    let percent = percent.or_else(|| match (downloaded, total) {
        (Some(done), Some(total)) if total > 0 => {
            Some((done as f32 / total as f32).clamp(0.0, 1.0))
        }
        _ => None,
    });
    Some(Progress {
        downloaded_bytes: downloaded,
        total_bytes: total,
        percent,
        speed_bps: speed,
        eta_secs: eta,
    })
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", bytes, UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

pub fn format_speed(bytes_per_sec: f64) -> String {
    if !bytes_per_sec.is_finite() || bytes_per_sec <= 0.0 {
        return String::new();
    }
    format!("{}/s", format_bytes(bytes_per_sec as u64))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_partial_progress_with_estimates() {
        let line = "YLDL 523264 629172 NA NA 24648236.655241348 0";
        let p = parse_progress_line(line).unwrap();
        assert_eq!(p.downloaded_bytes, Some(523264));
        assert_eq!(p.total_bytes, Some(629172));
        assert_eq!(p.speed_bps, Some(24648236.655241348));
        assert_eq!(p.eta_secs, Some(0));
        let frac = p.fraction().unwrap();
        assert!((frac - 0.8316).abs() < 0.002, "{frac}");
    }

    #[test]
    fn parses_first_bytes_before_totals_are_known() {
        let line = "YLDL 1024 NA NA NA NA NA";
        let p = parse_progress_line(line).unwrap();
        assert_eq!(p.downloaded_bytes, Some(1024));
        assert_eq!(p.total_bytes, None);
        assert_eq!(p.percent, None);
        assert_eq!(p.fraction(), None);
        assert_eq!(p.speed_bps, None);
    }

    #[test]
    fn prefers_explicit_percent_and_handles_float_bytes() {
        let line = "YLDL 1048576.0 2000000 NA 52.5 1234.5 10";
        let p = parse_progress_line(line).unwrap();
        assert_eq!(p.downloaded_bytes, Some(1048576));
        assert_eq!(p.total_bytes, Some(2000000));
        assert_eq!(p.percent, Some(0.525));
        assert_eq!(p.eta_secs, Some(10));
    }

    #[test]
    fn ignores_unrelated_ytdlp_output() {
        assert!(parse_progress_line("[download] Destination: abc.mp4").is_none());
        assert!(parse_progress_line("").is_none());
        assert!(parse_progress_line("YLDL only three fields").is_none());
    }

    #[test]
    fn formats_human_readable_units() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1024 * 1024 * 3 / 2), "1.5 MB");
        assert_eq!(format_speed(0.0), "");
        assert_eq!(format_speed(1024.0 * 2.5), "2.5 KB/s");
    }

    #[test]
    fn quality_selectors_use_resolution_ceiling() {
        assert_eq!(
            VideoQuality::Best.format_selector(),
            "bestvideo+bestaudio/best"
        );
        assert_eq!(
            VideoQuality::P1080.format_selector(),
            "bestvideo[height<=1080]+bestaudio/best[height<=1080]/best"
        );
        assert_eq!(
            VideoQuality::P720.format_selector(),
            "bestvideo[height<=720]+bestaudio/best[height<=720]/best"
        );
        assert_eq!(
            VideoQuality::P480.format_selector(),
            "bestvideo[height<=480]+bestaudio/best[height<=480]/best"
        );
        assert_eq!(
            VideoQuality::P360.format_selector(),
            "bestvideo[height<=360]+bestaudio/best[height<=360]/best"
        );
    }

    #[test]
    fn quality_defaults_to_best_and_lists_all_options() {
        assert_eq!(VideoQuality::default(), VideoQuality::Best);
        assert_eq!(
            VideoQuality::ALL,
            [
                VideoQuality::Best,
                VideoQuality::P1080,
                VideoQuality::P720,
                VideoQuality::P480,
                VideoQuality::P360,
            ]
        );
        assert_eq!(VideoQuality::P1080.label(), "1080p");
        assert_eq!(VideoQuality::Best.label(), "Melhor disponível");
    }
}
