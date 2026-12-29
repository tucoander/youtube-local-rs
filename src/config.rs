use crate::downloader::VideoQuality;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Config {
    /// Optional custom library folder. Relative paths are resolved against the app data root.
    #[serde(default)]
    pub library_dir: Option<String>,
    /// Default video quality applied to new downloads.
    #[serde(default)]
    pub video_quality: VideoQuality,
}

pub fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
}

/// Resolves the writable application data root without requiring any installer.
///
/// - `YOUTUBE_LOCAL_DATA_DIR` always wins (used by tests and advanced users).
/// - On Windows, a `portable.txt` marker or an existing `data/` folder next to the
///   executable switches to portable mode: the whole app folder can be moved.
/// - Otherwise platform conventions are used.
pub fn data_root() -> Result<PathBuf, String> {
    if let Some(custom) = std::env::var_os("YOUTUBE_LOCAL_DATA_DIR") {
        if !custom.is_empty() {
            return Ok(PathBuf::from(custom));
        }
    }

    let exe = exe_dir();

    #[cfg(target_os = "windows")]
    {
        if let Some(dir) = &exe {
            if dir.join("portable.txt").exists() || dir.join("data").is_dir() {
                return Ok(dir.join("data"));
            }
        }
        if let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) {
            return Ok(PathBuf::from(appdata).join("YouTubeLocal"));
        }
        if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
            return Ok(PathBuf::from(profile)
                .join("AppData")
                .join("Roaming")
                .join("YouTubeLocal"));
        }
        Err("não foi possível descobrir a pasta de dados do usuário".into())
    }

    #[cfg(target_os = "macos")]
    {
        let _ = exe;
        let home = std::env::var_os("HOME").ok_or("pasta HOME não definida")?;
        Ok(PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("YouTubeLocal"))
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = exe;
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            let path = PathBuf::from(xdg);
            if path.is_absolute() {
                return Ok(path.join("youtube-local"));
            }
        }
        let home = std::env::var_os("HOME").ok_or("pasta HOME não definida")?;
        Ok(PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("youtube-local"))
    }

    #[cfg(not(any(unix, target_os = "windows")))]
    {
        let _ = exe;
        Err("plataforma não suportada".into())
    }
}

pub fn config_path(root: &Path) -> PathBuf {
    root.join("config.json")
}

pub fn load_config(root: &Path) -> Result<Config, String> {
    let path = config_path(root);
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|e| format!("configuração inválida em {}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(format!("não foi possível ler {}: {e}", path.display())),
    }
}

pub fn save_config(root: &Path, config: &Config) -> Result<(), String> {
    fs::create_dir_all(root)
        .map_err(|e| format!("não foi possível criar {}: {e}", root.display()))?;
    let path = config_path(root);
    let tmp = root.join("config.json.tmp");
    let text = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
    fs::write(&tmp, text).map_err(|e| format!("não foi possível gravar {}: {e}", tmp.display()))?;
    fs::rename(&tmp, &path).map_err(|e| format!("não foi possível salvar {}: {e}", path.display()))
}

pub fn resolve_library_dir(root: &Path, config: &Config) -> PathBuf {
    match config.library_dir.as_deref().map(str::trim) {
        Some(value) if !value.is_empty() => {
            let path = PathBuf::from(value);
            if path.is_absolute() {
                path
            } else {
                root.join(path)
            }
        }
        _ => root.join("library"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_library_dir_resolution() {
        let root = Path::new("/tmp/yl-root");
        let empty = Config::default();
        assert_eq!(resolve_library_dir(root, &empty), root.join("library"));

        let relative = Config {
            library_dir: Some("minha-biblioteca".into()),
            video_quality: VideoQuality::default(),
        };
        assert_eq!(
            resolve_library_dir(root, &relative),
            root.join("minha-biblioteca")
        );

        let absolute = Config {
            library_dir: Some("/mnt/videos".into()),
            video_quality: VideoQuality::default(),
        };
        assert_eq!(
            resolve_library_dir(root, &absolute),
            PathBuf::from("/mnt/videos")
        );
    }

    #[test]
    fn video_quality_defaults_to_best_when_absent() {
        assert_eq!(Config::default().video_quality, VideoQuality::Best);
        // A config.json that predates the field stays valid (no video_quality key).
        let old = r#"{"library_dir":"/tmp/videos"}"#;
        let parsed: Config = serde_json::from_str(old).unwrap();
        assert_eq!(parsed.video_quality, VideoQuality::Best);
        assert_eq!(parsed.library_dir.as_deref(), Some("/tmp/videos"));
    }

    #[test]
    fn video_quality_roundtrips() {
        let c = Config {
            library_dir: None,
            video_quality: VideoQuality::P720,
        };
        let json = serde_json::to_string(&c).unwrap();
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(back.video_quality, VideoQuality::P720);
    }
}
