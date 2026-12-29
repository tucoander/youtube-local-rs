use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Locations of the bundled helper programs. Everything is optional at discovery time;
/// download failures are reported with actionable messages by the UI.
#[derive(Clone, Debug, Default)]
pub struct Runtime {
    pub runtime_dir: Option<PathBuf>,
    pub bin_dir: Option<PathBuf>,
    pub yt_dlp: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
    pub deno: Option<PathBuf>,
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
}

fn tool_file_name(name: &str) -> String {
    if cfg!(target_os = "windows") {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

fn executable_file(path: &Path) -> Option<PathBuf> {
    path.is_file().then(|| path.to_path_buf())
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let file = tool_file_name(name);
    std::env::split_paths(&path)
        .map(|dir| dir.join(&file))
        .find_map(|candidate| executable_file(&candidate))
}

fn env_tool(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .and_then(|p| executable_file(&p))
}

fn libmpv_file_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "mpv-2.dll"
    } else if cfg!(target_os = "macos") {
        "libmpv.2.dylib"
    } else {
        "libmpv.so.2"
    }
}

fn runtime_dir_candidates() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(custom) = std::env::var_os("YOUTUBE_LOCAL_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(custom));
    }
    if let Some(exe) = exe_dir() {
        // Linux/Windows package layout: executable next to `runtime/`.
        dirs.push(exe.join("runtime"));
        // Another common layout: usr/bin/youtube-local + usr/lib/youtube-local/runtime.
        dirs.push(exe.join("../lib/youtube-local/runtime"));
        // macOS .app bundle: Contents/MacOS/youtube-local + Contents/Resources/runtime.
        dirs.push(exe.join("../Resources/runtime"));
    }
    dirs
}

impl Runtime {
    pub fn discover() -> Self {
        let runtime_dir = runtime_dir_candidates()
            .into_iter()
            .find(|dir| dir.is_dir());
        let bin_dir = runtime_dir.as_ref().and_then(|dir| {
            let bin = dir.join("bin");
            bin.is_dir().then_some(bin)
        });

        let locate = |env: &str, name: &str| {
            env_tool(env)
                .or_else(|| {
                    bin_dir
                        .as_ref()
                        .and_then(|dir| executable_file(&dir.join(tool_file_name(name))))
                })
                .or_else(|| find_in_path(name))
        };

        Self {
            yt_dlp: locate("YOUTUBE_LOCAL_YTDLP", "yt-dlp"),
            ffmpeg: locate("YOUTUBE_LOCAL_FFMPEG", "ffmpeg"),
            deno: locate("YOUTUBE_LOCAL_DENO", "deno"),
            bin_dir,
            runtime_dir,
        }
    }

    /// PATH for helper processes, with the bundled bin directory first.
    pub fn child_path_env(&self) -> Option<OsString> {
        let mut paths: Vec<PathBuf> = Vec::new();
        if let Some(bin) = &self.bin_dir {
            paths.push(bin.clone());
        }
        for tool in [&self.ffmpeg, &self.deno].into_iter().flatten() {
            if let Some(parent) = tool.parent() {
                if !paths.iter().any(|p| p == parent) {
                    paths.push(parent.to_path_buf());
                }
            }
        }
        if let Some(old) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&old));
        }
        (self.bin_dir.is_some())
            .then(|| std::env::join_paths(paths).unwrap_or_else(|_| OsString::new()))
    }

    /// Finds the dynamic libmpv to load. `None` lets the platform loader search
    /// its default locations.
    pub fn find_libmpv(&self) -> Option<PathBuf> {
        if let Some(custom) = env_tool("YOUTUBE_LOCAL_LIBMPV") {
            return Some(custom);
        }
        let name = libmpv_file_name();
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Some(exe) = exe_dir() {
            dirs.push(exe.join("lib"));
            dirs.push(exe.join("../lib"));
        }
        if let Some(runtime) = &self.runtime_dir {
            dirs.push(runtime.join("lib"));
            dirs.push(runtime.join("bin"));
            dirs.push(runtime.to_path_buf());
        }
        dirs.into_iter()
            .map(|dir| dir.join(name))
            .find_map(|candidate| executable_file(&candidate))
    }

    pub fn missing_download_tools(&self) -> Vec<&'static str> {
        let mut missing = Vec::new();
        if self.yt_dlp.is_none() {
            missing.push("yt-dlp");
        }
        if self.ffmpeg.is_none() {
            missing.push("ffmpeg");
        }
        missing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_tools_are_reported() {
        let runtime = Runtime::default();
        assert_eq!(runtime.missing_download_tools(), vec!["yt-dlp", "ffmpeg"]);
    }
}
