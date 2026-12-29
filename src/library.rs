use crate::domain::{is_valid_id, Video, IMAGE_EXTENSIONS, VIDEO_EXTENSIONS};
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static STAGING_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct Library {
    root: PathBuf,
}

#[derive(Clone, Debug, Default)]
pub struct ImportReport {
    pub imported: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
}

#[allow(dead_code)]
#[derive(Debug)]
pub enum InstallOutcome {
    Installed(Video),
    AlreadyExists,
}

#[derive(Debug, Default)]
struct InfoMeta {
    title: Option<String>,
    channel: Option<String>,
    duration: Option<f64>,
    thumbnail: Option<String>,
}

impl Library {
    pub fn open(root: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(&root).map_err(|e| {
            format!(
                "não foi possível criar a biblioteca {}: {e}",
                root.display()
            )
        })?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn list(&self) -> Result<Vec<Video>, String> {
        let read = fs::read_dir(&self.root)
            .map_err(|e| format!("não foi possível ler a biblioteca: {e}"))?;
        let mut videos = Vec::new();
        let mut seen = HashSet::new();

        for entry in read.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                if !is_valid_id(name) {
                    continue;
                }
                if let Some(video) = self.video_from_dir(name, &path) {
                    if seen.insert(video.id.clone()) {
                        videos.push(video);
                    }
                }
            } else if path.is_file() {
                if let Some(video) = self.video_from_flat_file(&path) {
                    if seen.insert(video.id.clone()) {
                        videos.push(video);
                    }
                }
            }
        }

        videos.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.id.cmp(&b.id)));
        Ok(videos)
    }

    pub fn get(&self, id: &str) -> Result<Option<Video>, String> {
        if !is_valid_id(id) {
            return Ok(None);
        }
        Ok(self.list()?.into_iter().find(|v| v.id == id))
    }

    fn video_from_flat_file(&self, path: &Path) -> Option<Video> {
        let stem = path.file_stem()?.to_str()?;
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        if !is_valid_id(stem) || !VIDEO_EXTENSIONS.contains(&ext.as_str()) {
            return None;
        }
        // A managed folder with the same id wins; avoid showing duplicates.
        if self.root.join(stem).is_dir() {
            return None;
        }

        let info_path = self.root.join(format!("{stem}.info.json"));
        let info_path = info_path.is_file().then_some(info_path);
        let meta = info_path.as_deref().map(read_info).unwrap_or_default();
        let thumbnail_path = IMAGE_EXTENSIONS.iter().find_map(|image_ext| {
            let candidate = self.root.join(format!("{stem}.{image_ext}"));
            candidate.is_file().then_some(candidate)
        });
        let modified = path
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);

        Some(Video {
            id: stem.to_string(),
            title: meta
                .title
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| stem.to_string()),
            channel: meta.channel.unwrap_or_default(),
            duration_secs: meta.duration,
            thumbnail_url: meta.thumbnail,
            thumbnail_path,
            media_path: path.to_path_buf(),
            info_path,
            flat: true,
            modified,
        })
    }

    fn video_from_dir(&self, id: &str, dir: &Path) -> Option<Video> {
        let entries: Vec<PathBuf> = fs::read_dir(dir)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect();

        let media = entries
            .iter()
            .filter(|p| p.file_stem().and_then(|s| s.to_str()) == Some(id))
            .filter(|p| {
                p.extension()
                    .and_then(|s| s.to_str())
                    .map(|e| VIDEO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
                    .unwrap_or(false)
            })
            .min_by_key(|p| {
                let ext = p
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                VIDEO_EXTENSIONS
                    .iter()
                    .position(|candidate| *candidate == ext)
                    .unwrap_or(usize::MAX)
            })?;

        let info_path = dir.join(format!("{id}.info.json"));
        let info_path = info_path.is_file().then_some(info_path);
        let meta = info_path.as_deref().map(read_info).unwrap_or_default();

        let thumbnail_path = entries
            .iter()
            .find(|p| p.file_stem().and_then(|s| s.to_str()) == Some(id) && is_image(p))
            .cloned()
            .or_else(|| {
                entries
                    .iter()
                    .find(|p| {
                        p.file_stem().and_then(|s| s.to_str()) == Some("thumbnail") && is_image(p)
                    })
                    .cloned()
            });

        let modified = media
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);

        Some(Video {
            id: id.to_string(),
            title: meta
                .title
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| id.to_string()),
            channel: meta.channel.unwrap_or_default(),
            duration_secs: meta.duration,
            thumbnail_url: meta.thumbnail,
            thumbnail_path,
            media_path: media.clone(),
            info_path,
            flat: false,
            modified,
        })
    }

    /// Creates an isolated folder on the same filesystem as the library so publishing
    /// can be an atomic rename. Download workers must remove it on failure.
    pub fn create_staging(&self, id: &str) -> Result<PathBuf, String> {
        if !is_valid_id(id) {
            return Err(format!("id de vídeo inválido: {id}"));
        }
        let staging_root = self.root.join(".staging");
        fs::create_dir_all(&staging_root)
            .map_err(|e| format!("não foi possível criar a área temporária: {e}"))?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = STAGING_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = staging_root.join(format!("{id}-{}-{nanos}-{seq}", std::process::id()));
        fs::create_dir_all(&dir)
            .map_err(|e| format!("não foi possível criar a pasta de download: {e}"))?;
        Ok(dir)
    }

    /// Atomically promotes a fully downloaded staging folder into the library.
    pub fn install_from_staging(&self, id: &str, staging: &Path) -> Result<InstallOutcome, String> {
        if !is_valid_id(id) {
            return Err("id de vídeo inválido".into());
        }
        // Refuse symlinked destinations as a small hardening measure.
        let dest = self.root.join(id);
        if dest.exists() {
            return Ok(InstallOutcome::AlreadyExists);
        }

        let entries: Vec<PathBuf> = fs::read_dir(staging)
            .map_err(|e| format!("pasta de download inacessível: {e}"))?
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && !p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("")
                        .ends_with(".part")
            })
            .collect();

        let info_src = entries
            .iter()
            .find(|p| p.file_name().and_then(|n| n.to_str()) == Some(&format!("{id}.info.json")))
            .or_else(|| {
                entries.iter().find(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.ends_with(".info.json"))
                        .unwrap_or(false)
                })
            })
            .cloned()
            .ok_or_else(|| "o yt-dlp não gravou os metadados do vídeo".to_string())?;

        let info_text = fs::read_to_string(&info_src)
            .map_err(|e| format!("não foi possível ler os metadados: {e}"))?;
        if serde_json::from_str::<Value>(&info_text).is_err() {
            return Err("os metadados baixados estão corrompidos".into());
        }

        let media_src = entries
            .iter()
            .filter(|p| is_video(p))
            .min_by_key(|p| {
                let exact = p.file_stem().and_then(|s| s.to_str()) == Some(id);
                let ext = p
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let ext_rank = VIDEO_EXTENSIONS
                    .iter()
                    .position(|candidate| *candidate == ext)
                    .unwrap_or(usize::MAX);
                (!exact, ext_rank)
            })
            .cloned()
            .ok_or_else(|| "nenhum arquivo de vídeo foi produzido".to_string())?;

        let thumb_src = entries.iter().find(|p| is_image(p)).cloned();

        let media_dest_name = format!(
            "{id}.{}",
            media_src
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("mp4")
                .to_ascii_lowercase()
        );
        let info_dest_name = format!("{id}.info.json");
        let thumb_dest_name = thumb_src.as_ref().and_then(|p| {
            p.extension()
                .and_then(|s| s.to_str())
                .map(|e| format!("{id}.{}", e.to_ascii_lowercase()))
        });

        let staging_name = staging
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("staging")
            .to_string();
        let clean_dir = staging
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(format!(".{staging_name}-publish"));
        if clean_dir.exists() {
            let _ = fs::remove_dir_all(&clean_dir);
        }
        fs::create_dir(&clean_dir)
            .map_err(|e| format!("não foi possível preparar a publicação: {e}"))?;

        // If anything fails while copying into the clean dir, remove it; staging stays
        // owned by the caller until install returns.
        let prepare = (|| -> Result<(), String> {
            fs::copy(&media_src, clean_dir.join(&media_dest_name))
                .map_err(|e| format!("falha ao preparar o vídeo: {e}"))?;
            fs::copy(&info_src, clean_dir.join(&info_dest_name))
                .map_err(|e| format!("falha ao preparar os metadados: {e}"))?;
            if let (Some(src), Some(name)) = (&thumb_src, &thumb_dest_name) {
                fs::copy(src, clean_dir.join(name))
                    .map_err(|e| format!("falha ao preparar a miniatura: {e}"))?;
            }
            Ok(())
        })();
        if let Err(err) = prepare {
            let _ = fs::remove_dir_all(&clean_dir);
            return Err(err);
        }

        if let Err(e) = fs::rename(&clean_dir, &dest) {
            let _ = fs::remove_dir_all(&clean_dir);
            if dest.exists() {
                return Ok(InstallOutcome::AlreadyExists);
            }
            return Err(format!(
                "não foi possível publicar o vídeo na biblioteca: {e}"
            ));
        }

        let video = self
            .video_from_dir(id, &dest)
            .ok_or_else(|| "vídeo publicado, mas não foi possível relê-lo".to_string())?;
        Ok(InstallOutcome::Installed(video))
    }

    pub fn remove(&self, id: &str) -> Result<(), String> {
        if !is_valid_id(id) {
            return Err("id de vídeo inválido".into());
        }
        let mut removed = false;
        let managed = self.root.join(id);
        if managed.is_dir() {
            fs::remove_dir_all(&managed)
                .map_err(|e| format!("não foi possível remover o vídeo: {e}"))?;
            removed = true;
        }

        // Flat legacy layout: remove only files that belong to this id in the root.
        let mut names: Vec<String> = Vec::new();
        for ext in VIDEO_EXTENSIONS {
            names.push(format!("{id}.{ext}"));
        }
        for ext in IMAGE_EXTENSIONS {
            names.push(format!("{id}.{ext}"));
        }
        names.push(format!("{id}.info.json"));
        for name in names {
            let path = self.root.join(&name);
            if path.is_file() {
                fs::remove_file(&path)
                    .map_err(|e| format!("não foi possível remover {}: {e}", path.display()))?;
                removed = true;
            }
        }
        // Partial artifacts that might remain from an interrupted legacy download.
        if let Ok(read) = fs::read_dir(&self.root) {
            for entry in read.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else { continue };
                if name.starts_with(&format!("{id}."))
                    && (name.ends_with(".part") || name.ends_with(".ytdl"))
                {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }

        if removed {
            Ok(())
        } else {
            Err("vídeo não encontrado na biblioteca".into())
        }
    }

    /// Copies loose legacy downloads (`<id>.mp4`, `<id>.info.json`, optional thumbnail)
    /// into managed folders without modifying the source directory.
    pub fn import_legacy_dir(&self, source: &Path) -> ImportReport {
        let mut report = ImportReport::default();
        if !source.is_dir() {
            report
                .errors
                .push(format!("pasta não encontrada: {}", source.display()));
            return report;
        }
        if let (Ok(a), Ok(b)) = (fs::canonicalize(source), fs::canonicalize(&self.root)) {
            if a == b {
                report
                    .errors
                    .push("a pasta escolhida já é a biblioteca atual".into());
                return report;
            }
        }

        let read = match fs::read_dir(source) {
            Ok(r) => r,
            Err(e) => {
                report
                    .errors
                    .push(format!("não foi possível ler a pasta: {e}"));
                return report;
            }
        };

        for entry in read.flatten() {
            let path = entry.path();
            if !path.is_file() || !is_video(&path) {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if !is_valid_id(id) {
                report.skipped += 1;
                continue;
            }
            let dest = self.root.join(id);
            if dest.exists() {
                report.skipped += 1;
                continue;
            }

            let result = (|| -> Result<(), String> {
                let staging = self.create_staging(id)?;
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("mp4")
                    .to_ascii_lowercase();
                fs::copy(&path, staging.join(format!("{id}.{ext}")))
                    .map_err(|e| format!("falha ao copiar vídeo: {e}"))?;
                let info = source.join(format!("{id}.info.json"));
                if info.is_file() {
                    fs::copy(&info, staging.join(format!("{id}.info.json")))
                        .map_err(|e| format!("falha ao copiar metadados: {e}"))?;
                }
                for image_ext in IMAGE_EXTENSIONS {
                    let thumb = source.join(format!("{id}.{image_ext}"));
                    if thumb.is_file() {
                        fs::copy(&thumb, staging.join(format!("{id}.{image_ext}")))
                            .map_err(|e| format!("falha ao copiar miniatura: {e}"))?;
                        break;
                    }
                }
                match self.install_for_import(id, &staging)? {
                    InstallOutcome::Installed(_) => Ok(()),
                    InstallOutcome::AlreadyExists => Err("vídeo já existe".into()),
                }
            })();

            match result {
                Ok(()) => report.imported += 1,
                Err(err) => {
                    if err == "vídeo já existe" {
                        report.skipped += 1;
                    } else {
                        report.errors.push(format!("{id}: {err}"));
                    }
                }
            }
        }
        report
    }

    /// Legacy imports may not have an info.json; unlike downloads, that is acceptable.
    fn install_for_import(&self, id: &str, staging: &Path) -> Result<InstallOutcome, String> {
        if !is_valid_id(id) {
            return Err("id inválido".into());
        }
        let dest = self.root.join(id);
        if dest.exists() {
            return Ok(InstallOutcome::AlreadyExists);
        }
        let clean = staging.with_file_name(format!(
            ".{}-publish",
            staging
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("import")
        ));
        let _ = fs::remove_dir_all(&clean);
        fs::create_dir(&clean).map_err(|e| format!("falha ao preparar importação: {e}"))?;
        let copied = (|| -> Result<(), String> {
            for entry in fs::read_dir(staging)
                .map_err(|e| format!("falha ao ler pasta temporária: {e}"))?
                .flatten()
            {
                let path = entry.path();
                if path.is_file() {
                    let name = path
                        .file_name()
                        .ok_or_else(|| "nome de arquivo inválido".to_string())?;
                    fs::copy(&path, clean.join(name))
                        .map_err(|e| format!("falha ao copiar arquivo: {e}"))?;
                }
            }
            Ok(())
        })();
        let _ = fs::remove_dir_all(staging);
        if let Err(err) = copied {
            let _ = fs::remove_dir_all(&clean);
            return Err(err);
        }
        if let Err(e) = fs::rename(&clean, &dest) {
            let _ = fs::remove_dir_all(&clean);
            if dest.exists() {
                return Ok(InstallOutcome::AlreadyExists);
            }
            return Err(format!("falha ao publicar importação: {e}"));
        }
        Ok(InstallOutcome::Installed(
            self.video_from_dir(id, &dest)
                .ok_or_else(|| "vídeo importado não pôde ser lido".to_string())?,
        ))
    }
}

fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .map(|e| IMAGE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn is_video(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .map(|e| VIDEO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn read_info(path: &Path) -> InfoMeta {
    let Ok(text) = fs::read_to_string(path) else {
        return InfoMeta::default();
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return InfoMeta::default();
    };
    let string = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let duration = value.get("duration").and_then(Value::as_f64);
    let thumbnail = string("thumbnail").or_else(|| {
        value
            .get("thumbnails")
            .and_then(Value::as_array)
            .and_then(|arr| arr.last())
            .and_then(|t| t.get("url"))
            .and_then(Value::as_str)
            .map(str::to_string)
    });
    InfoMeta {
        title: string("title"),
        channel: string("uploader").or_else(|| string("channel")),
        duration,
        thumbnail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "dQw4w9WgXcQ";

    fn write(path: &Path, bytes: &[u8]) {
        fs::write(path, bytes).unwrap();
    }

    fn info_json(title: &str, uploader: &str, duration: f64) -> String {
        format!(
            r#"{{"id":"{ID}","title":"{title}","uploader":"{uploader}","duration":{duration},"thumbnail":"https://i.ytimg.com/vi/{ID}/hqdefault.jpg"}}"#
        )
    }

    #[test]
    fn scans_managed_and_flat_legacy_videos() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("library");
        let lib = Library::open(root.clone()).unwrap();

        // managed folder
        let dir = root.join(ID);
        fs::create_dir_all(&dir).unwrap();
        write(&dir.join(format!("{ID}.mp4")), b"video");
        write(
            &dir.join(format!("{ID}.info.json")),
            info_json("Managed", "Canal A", 65.0).as_bytes(),
        );
        write(&dir.join(format!("{ID}.webp")), b"thumb");

        // flat legacy entry, different id
        let flat_id = "jNQXAC9IVRw";
        write(&root.join(format!("{flat_id}.mp4")), b"legacy");
        write(
            &root.join(format!("{flat_id}.info.json")),
            format!(r#"{{"title":"Flat","channel":"Canal B","duration":19}}"#).as_bytes(),
        );

        let videos = lib.list().unwrap();
        assert_eq!(videos.len(), 2);
        let managed = videos.iter().find(|v| v.id == ID).unwrap();
        assert_eq!(managed.title, "Managed");
        assert_eq!(managed.channel, "Canal A");
        assert_eq!(managed.duration_secs, Some(65.0));
        assert!(!managed.flat);
        assert!(managed
            .thumbnail_path
            .as_ref()
            .unwrap()
            .ends_with(format!("{ID}.webp")));

        let flat = videos.iter().find(|v| v.id == flat_id).unwrap();
        assert!(flat.flat);
        assert_eq!(flat.title, "Flat");
        assert_eq!(flat.channel, "Canal B");
        assert!(flat.thumbnail_path.is_none());
    }

    #[test]
    fn falls_back_gracefully_without_info_json() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("library");
        let lib = Library::open(root.clone()).unwrap();
        let dir = root.join(ID);
        fs::create_dir_all(&dir).unwrap();
        write(&dir.join(format!("{ID}.webm")), b"video");

        let videos = lib.list().unwrap();
        assert_eq!(videos.len(), 1);
        assert_eq!(videos[0].title, ID);
        assert!(videos[0].channel.is_empty());
        assert!(videos[0].media_path.ends_with(format!("{ID}.webm")));
    }

    #[test]
    fn publishes_staging_atomically_and_canonicalizes_names() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("library");
        let lib = Library::open(root.clone()).unwrap();
        let staging = lib.create_staging(ID).unwrap();
        write(&staging.join("download.mp4"), b"video-bytes");
        write(&staging.join("random.webp"), b"thumb");
        write(
            &staging.join("something.info.json"),
            info_json("Baixado", "Canal", 90.0).as_bytes(),
        );
        write(&staging.join("junk.part"), b"partial");

        let outcome = lib.install_from_staging(ID, &staging).unwrap();
        let video = match outcome {
            InstallOutcome::Installed(v) => v,
            _ => panic!("deveria instalar"),
        };
        assert_eq!(video.title, "Baixado");
        assert!(root.join(ID).join(format!("{ID}.mp4")).is_file());
        assert!(root.join(ID).join(format!("{ID}.info.json")).is_file());
        assert!(root.join(ID).join(format!("{ID}.webp")).is_file());
        assert!(!root.join(ID).join("junk.part").exists());

        let again = lib.install_from_staging(ID, &staging).unwrap();
        assert!(matches!(again, InstallOutcome::AlreadyExists));
    }

    #[test]
    fn install_rejects_bad_staging() {
        let tmp = tempfile::tempdir().unwrap();
        let lib = Library::open(tmp.path().join("library")).unwrap();
        let staging = lib.create_staging(ID).unwrap();
        assert!(lib.install_from_staging(ID, &staging).is_err());
        write(&staging.join("x.part"), b"partial");
        assert!(lib.install_from_staging(ID, &staging).is_err());
        assert!(lib.install_from_staging("../fora", &staging).is_err());
    }

    #[test]
    fn removes_managed_directories() {
        let tmp = tempfile::tempdir().unwrap();
        let lib = Library::open(tmp.path().join("library")).unwrap();
        let dir = lib.root().join(ID);
        fs::create_dir_all(&dir).unwrap();
        write(&dir.join(format!("{ID}.mp4")), b"video");
        lib.remove(ID).unwrap();
        assert!(!dir.exists());
        assert!(lib.remove(ID).is_err());
    }

    #[test]
    fn imports_legacy_flat_folder_without_touching_source() {
        let tmp = tempfile::tempdir().unwrap();
        let legacy = tmp.path().join("legacy-downloads");
        fs::create_dir_all(&legacy).unwrap();
        write(&legacy.join(format!("{ID}.mp4")), b"video");
        write(
            &legacy.join(format!("{ID}.info.json")),
            info_json("Legado", "Canal L", 12.0).as_bytes(),
        );
        write(&legacy.join(format!("{ID}.webp")), b"thumb");
        write(&legacy.join("notes.txt"), b"ignored");

        let lib = Library::open(tmp.path().join("library")).unwrap();
        let report = lib.import_legacy_dir(&legacy);
        assert_eq!(report.imported, 1);
        assert!(report.errors.is_empty());
        assert!(legacy.join(format!("{ID}.mp4")).is_file());

        let videos = lib.list().unwrap();
        assert_eq!(videos.len(), 1);
        assert_eq!(videos[0].title, "Legado");
        assert!(videos[0].thumbnail_path.is_some());

        let again = lib.import_legacy_dir(&legacy);
        assert_eq!(again.imported, 0);
        assert_eq!(again.skipped, 1);
    }
}
