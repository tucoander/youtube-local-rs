//! Thin libmpv adapter. libmpv is loaded at runtime so the same binary can be
//! packaged with its own `libmpv` next to it on every desktop platform.
//!
//! Video frames are rendered through libmpv's software render API into an RGBA
//! texture owned by egui. This avoids needing an OpenGL context shared with mpv
//! (or a WebView with system codecs) and works on X11, Wayland, Windows and macOS.

use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureOptions};
use libloading::Library;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[repr(C)]
struct MpvHandle {
    _private: [u8; 0],
}
#[repr(C)]
struct MpvRenderContext {
    _private: [u8; 0],
}
#[repr(C)]
struct MpvRenderParam {
    type_: c_int,
    data: *mut c_void,
}

const MPV_FORMAT_FLAG: c_int = 3;
const MPV_FORMAT_DOUBLE: c_int = 5;
const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
const MPV_RENDER_PARAM_SW_SIZE: c_int = 17;
const MPV_RENDER_PARAM_SW_FORMAT: c_int = 18;
const MPV_RENDER_PARAM_SW_STRIDE: c_int = 19;
const MPV_RENDER_PARAM_SW_POINTER: c_int = 20;
const MPV_RENDER_UPDATE_FRAME: u64 = 1;
const RENDER_MAX_SIDE: f64 = 1280.0;

type CreateFn = unsafe extern "C" fn() -> *mut MpvHandle;
type InitializeFn = unsafe extern "C" fn(*mut MpvHandle) -> c_int;
type TerminateDestroyFn = unsafe extern "C" fn(*mut MpvHandle);
type SetOptionStringFn =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int;
type SetPropertyStringFn =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int;
type GetPropertyFn =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, c_int, *mut c_void) -> c_int;
type CommandFn = unsafe extern "C" fn(*mut MpvHandle, *const *const c_char) -> c_int;
type ErrorStringFn = unsafe extern "C" fn(c_int) -> *const c_char;
type RenderCreateFn =
    unsafe extern "C" fn(*mut *mut MpvRenderContext, *mut MpvHandle, *mut MpvRenderParam) -> c_int;
type RenderSetCallbackFn = unsafe extern "C" fn(
    *mut MpvRenderContext,
    Option<unsafe extern "C" fn(*mut c_void)>,
    *mut c_void,
);
type RenderUpdateFn = unsafe extern "C" fn(*mut MpvRenderContext) -> u64;
type RenderFn = unsafe extern "C" fn(*mut MpvRenderContext, *mut MpvRenderParam) -> c_int;
type RenderFreeFn = unsafe extern "C" fn(*mut MpvRenderContext);

struct MpvApi {
    _lib: Library,
    create: CreateFn,
    initialize: InitializeFn,
    terminate_destroy: TerminateDestroyFn,
    set_option_string: SetOptionStringFn,
    set_property_string: SetPropertyStringFn,
    get_property: GetPropertyFn,
    command: CommandFn,
    error_string: ErrorStringFn,
    render_create: RenderCreateFn,
    render_set_update_callback: RenderSetCallbackFn,
    render_update: RenderUpdateFn,
    render: RenderFn,
    render_free: RenderFreeFn,
}

fn load_symbol<T: Copy>(library: &Library, name: &[u8]) -> Result<T, String> {
    unsafe {
        library.get::<T>(name).map(|symbol| *symbol).map_err(|e| {
            format!(
                "símbolo {} ausente em libmpv: {e}",
                String::from_utf8_lossy(name)
            )
        })
    }
}

impl MpvApi {
    fn load(runtime: &crate::runtime::Runtime) -> Result<Self, String> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(path) = runtime.find_libmpv() {
            candidates.push(path);
        }
        if let Some(runtime_dir) = &runtime.runtime_dir {
            let name = if cfg!(target_os = "windows") {
                "mpv-2.dll"
            } else if cfg!(target_os = "macos") {
                "libmpv.2.dylib"
            } else {
                "libmpv.so.2"
            };
            candidates.push(runtime_dir.join("lib").join(name));
        }
        // Let the OS loader search its default paths as a development fallback.
        if cfg!(target_os = "windows") {
            candidates.push(PathBuf::from("mpv-2.dll"));
        } else if cfg!(target_os = "macos") {
            candidates.push(PathBuf::from("libmpv.2.dylib"));
            candidates.push(PathBuf::from("libmpv.dylib"));
        } else {
            candidates.push(PathBuf::from("libmpv.so.2"));
            candidates.push(PathBuf::from("libmpv.so"));
        }

        let mut library = None;
        let mut last_error = String::new();
        for candidate in candidates {
            match unsafe { Library::new(&candidate) } {
                Ok(lib) => {
                    library = Some(lib);
                    break;
                }
                Err(err) => last_error = format!("{}: {err}", candidate.display()),
            }
        }
        let library = library.ok_or_else(|| {
            format!("libmpv não encontrada ({last_error}). Reinstale o pacote ou defina YOUTUBE_LOCAL_LIBMPV.")
        })?;

        Ok(Self {
            create: load_symbol(&library, b"mpv_create\0")?,
            initialize: load_symbol(&library, b"mpv_initialize\0")?,
            terminate_destroy: load_symbol(&library, b"mpv_terminate_destroy\0")?,
            set_option_string: load_symbol(&library, b"mpv_set_option_string\0")?,
            set_property_string: load_symbol(&library, b"mpv_set_property_string\0")?,
            get_property: load_symbol(&library, b"mpv_get_property\0")?,
            command: load_symbol(&library, b"mpv_command\0")?,
            error_string: load_symbol(&library, b"mpv_error_string\0")?,
            render_create: load_symbol(&library, b"mpv_render_context_create\0")?,
            render_set_update_callback: load_symbol(
                &library,
                b"mpv_render_context_set_update_callback\0",
            )?,
            render_update: load_symbol(&library, b"mpv_render_context_update\0")?,
            render: load_symbol(&library, b"mpv_render_context_render\0")?,
            render_free: load_symbol(&library, b"mpv_render_context_free\0")?,
            _lib: library,
        })
    }

    fn error_text(&self, code: c_int) -> String {
        if code >= 0 {
            return String::new();
        }
        unsafe {
            let ptr = (self.error_string)(code);
            if ptr.is_null() {
                format!("erro libmpv {code}")
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        }
    }
}

unsafe extern "C" fn frame_available_callback(data: *mut c_void) {
    if !data.is_null() {
        let pending = &*(data as *const AtomicBool);
        pending.store(true, Ordering::Release);
    }
}

pub struct Player {
    api: MpvApi,
    mpv: *mut MpvHandle,
    render_ctx: *mut MpvRenderContext,
    pending: Arc<AtomicBool>,
    current: Option<PathBuf>,
    buffer: Vec<u32>,
    pixels: Vec<Color32>,
    texture: Option<TextureHandle>,
    size: [usize; 2],
    force_render: bool,
    error: Option<String>,
}

impl Player {
    pub fn new(runtime: &crate::runtime::Runtime) -> Result<Self, String> {
        let api = MpvApi::load(runtime)?;
        unsafe {
            let mpv = (api.create)();
            if mpv.is_null() {
                return Err("não foi possível criar a instância do libmpv".into());
            }

            let options = [
                ("vo", "libmpv"),
                ("hwdec", "no"),
                ("idle", "yes"),
                ("keep-open", "yes"),
                ("terminal", "no"),
                ("config", "no"),
                ("load-scripts", "no"),
                ("osc", "no"),
                ("osd-level", "0"),
                ("input-default-bindings", "no"),
                ("input-vo-keyboard", "no"),
                ("autocreate-playlist", "no"),
                ("video-timing-offset", "0"),
                ("volume", "100"),
                ("ytdl", "no"),
                ("audio-client-name", "YouTube Local"),
            ];
            for (key, value) in options {
                let key_c = CString::new(key).unwrap();
                let value_c = CString::new(value).unwrap();
                let code = (api.set_option_string)(mpv, key_c.as_ptr(), value_c.as_ptr());
                if code < 0 && key == "vo" {
                    let message = api.error_text(code);
                    (api.terminate_destroy)(mpv);
                    return Err(format!("libmpv recusou a opção {key}={value}: {message}"));
                }
            }

            let code = (api.initialize)(mpv);
            if code < 0 {
                let message = api.error_text(code);
                (api.terminate_destroy)(mpv);
                return Err(format!("falha ao inicializar o libmpv: {message}"));
            }

            let mut render_ctx: *mut MpvRenderContext = ptr::null_mut();
            let mut params = [
                MpvRenderParam {
                    type_: MPV_RENDER_PARAM_API_TYPE,
                    data: b"sw\0".as_ptr() as *mut c_void,
                },
                MpvRenderParam {
                    type_: 0,
                    data: ptr::null_mut(),
                },
            ];
            let code = (api.render_create)(&mut render_ctx, mpv, params.as_mut_ptr());
            if code < 0 || render_ctx.is_null() {
                let message = api.error_text(code);
                (api.terminate_destroy)(mpv);
                return Err(format!(
                    "libmpv não suporta o renderizador de software: {message}"
                ));
            }

            let pending = Arc::new(AtomicBool::new(false));
            (api.render_set_update_callback)(
                render_ctx,
                Some(frame_available_callback),
                Arc::as_ptr(&pending) as *mut c_void,
            );

            Ok(Self {
                api,
                mpv,
                render_ctx,
                pending,
                current: None,
                buffer: Vec::new(),
                pixels: Vec::new(),
                texture: None,
                size: [0, 0],
                force_render: false,
                error: None,
            })
        }
    }

    pub fn load_local(&mut self, path: &Path, volume: f64, muted: bool) {
        self.current = Some(path.to_path_buf());
        self.error = None;
        self.force_render = true;
        let Some(path_str) = path.to_str() else {
            self.error = Some("o caminho do vídeo não é UTF-8 válido".into());
            return;
        };
        if let Err(err) = self.command(&["loadfile", path_str, "replace"]) {
            self.error = Some(format!("falha ao abrir o vídeo: {err}"));
            return;
        }
        let _ = self.set_property("pause", "no");
        self.set_volume(volume);
        self.set_muted(muted);
    }

    /// Stops playback and releases the media file (important before deleting on Windows).
    pub fn stop(&mut self) {
        let _ = self.command(&["stop"]);
        self.current = None;
        self.force_render = false;
    }

    pub fn current_path(&self) -> Option<&Path> {
        self.current.as_deref()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }

    fn command(&mut self, args: &[&str]) -> Result<(), String> {
        let cstrings: Vec<CString> = args
            .iter()
            .map(|arg| {
                CString::new(*arg).map_err(|_| "argumento inválido para o player".to_string())
            })
            .collect::<Result<_, _>>()?;
        let mut pointers: Vec<*const c_char> = cstrings.iter().map(|s| s.as_ptr()).collect();
        pointers.push(ptr::null());
        let code = unsafe { (self.api.command)(self.mpv, pointers.as_ptr()) };
        if code < 0 {
            Err(self.api.error_text(code))
        } else {
            Ok(())
        }
    }

    fn set_property(&mut self, name: &str, value: &str) -> Result<(), String> {
        let name_c = CString::new(name).map_err(|_| "propriedade inválida".to_string())?;
        let value_c = CString::new(value).map_err(|_| "valor inválido".to_string())?;
        let code =
            unsafe { (self.api.set_property_string)(self.mpv, name_c.as_ptr(), value_c.as_ptr()) };
        if code < 0 {
            Err(self.api.error_text(code))
        } else {
            Ok(())
        }
    }

    fn get_f64(&self, name: &str) -> Option<f64> {
        let name_c = CString::new(name).ok()?;
        let mut value: f64 = 0.0;
        let code = unsafe {
            (self.api.get_property)(
                self.mpv,
                name_c.as_ptr(),
                MPV_FORMAT_DOUBLE,
                &mut value as *mut f64 as *mut c_void,
            )
        };
        (code >= 0).then_some(value)
    }

    fn get_flag(&self, name: &str) -> bool {
        let Ok(name_c) = CString::new(name) else {
            return false;
        };
        let mut value: c_int = 0;
        let code = unsafe {
            (self.api.get_property)(
                self.mpv,
                name_c.as_ptr(),
                MPV_FORMAT_FLAG,
                &mut value as *mut c_int as *mut c_void,
            )
        };
        code >= 0 && value != 0
    }

    pub fn is_loaded(&self) -> bool {
        self.current.is_some()
    }

    pub fn paused(&self) -> bool {
        self.get_flag("pause")
    }

    pub fn eof_reached(&self) -> bool {
        self.get_flag("eof-reached")
    }

    pub fn time_pos(&self) -> f64 {
        self.get_f64("time-pos").unwrap_or(0.0).max(0.0)
    }

    pub fn duration(&self) -> f64 {
        self.get_f64("duration").unwrap_or(0.0).max(0.0)
    }

    pub fn video_size(&self) -> (i64, i64) {
        let w = self.get_f64("dwidth").unwrap_or(0.0).round() as i64;
        let h = self.get_f64("dheight").unwrap_or(0.0).round() as i64;
        if w > 0 && h > 0 {
            (w, h)
        } else {
            (0, 0)
        }
    }

    pub fn aspect_ratio(&self) -> f32 {
        let (w, h) = self.video_size();
        if w > 0 && h > 0 {
            (w as f32 / h as f32).clamp(0.2, 5.0)
        } else {
            16.0 / 9.0
        }
    }

    pub fn set_paused(&mut self, paused: bool) {
        let _ = self.set_property("pause", if paused { "yes" } else { "no" });
    }

    pub fn toggle_play(&mut self) {
        if !self.is_loaded() {
            return;
        }
        if self.eof_reached() {
            self.replay();
            return;
        }
        let paused = self.paused();
        self.set_paused(!paused);
    }

    pub fn replay(&mut self) {
        if !self.is_loaded() {
            return;
        }
        let _ = self.command(&["seek", "0", "absolute+exact"]);
        self.set_paused(false);
    }

    pub fn seek_absolute(&mut self, seconds: f64) {
        if !self.is_loaded() {
            return;
        }
        let duration = self.duration();
        let target = if duration > 0.0 {
            seconds.clamp(0.0, (duration - 0.05).max(0.0))
        } else {
            seconds.max(0.0)
        };
        let _ = self.command(&["seek", &format!("{target:.3}"), "absolute+exact"]);
    }

    pub fn seek_relative(&mut self, delta: f64) {
        if !self.is_loaded() {
            return;
        }
        let target = self.time_pos() + delta;
        self.seek_absolute(target);
    }

    pub fn set_volume(&mut self, volume: f64) {
        let value = volume.clamp(0.0, 100.0);
        let _ = self.set_property("volume", &format!("{value:.2}"));
    }

    pub fn set_muted(&mut self, muted: bool) {
        let _ = self.set_property("mute", if muted { "yes" } else { "no" });
    }

    /// Renders a new video frame into the egui texture when mpv signals one.
    pub fn render_if_needed(&mut self, ctx: &egui::Context) {
        if self.current.is_none() || self.render_ctx.is_null() {
            return;
        }
        let callback_pending = self.pending.swap(false, Ordering::AcqRel);
        let flags = unsafe { (self.api.render_update)(self.render_ctx) };
        let frame_flag = flags & MPV_RENDER_UPDATE_FRAME != 0;
        if !(callback_pending || frame_flag || self.force_render) {
            return;
        }

        let (src_w, src_h) = self.video_size();
        if src_w <= 0 || src_h <= 0 {
            // Metadata is not ready yet; poll again on the next repaint.
            self.force_render = true;
            return;
        }
        let scale = (RENDER_MAX_SIDE / src_w as f64)
            .min(RENDER_MAX_SIDE / src_h as f64)
            .min(1.0);
        let target_w = ((src_w as f64 * scale).round() as usize).clamp(2, 4096);
        let target_h = ((src_h as f64 * scale).round() as usize).clamp(2, 4096);
        let pixel_count = target_w * target_h;

        if self.size != [target_w, target_h] {
            self.buffer.resize(pixel_count, 0);
            self.size = [target_w, target_h];
        }

        let mut size: [c_int; 2] = [target_w as c_int, target_h as c_int];
        let format = b"rgb0\0";
        let mut stride: usize = target_w * 4;
        let mut params = [
            MpvRenderParam {
                type_: MPV_RENDER_PARAM_SW_SIZE,
                data: size.as_mut_ptr() as *mut c_void,
            },
            MpvRenderParam {
                type_: MPV_RENDER_PARAM_SW_FORMAT,
                data: format.as_ptr() as *mut c_void,
            },
            MpvRenderParam {
                type_: MPV_RENDER_PARAM_SW_STRIDE,
                data: &mut stride as *mut usize as *mut c_void,
            },
            MpvRenderParam {
                type_: MPV_RENDER_PARAM_SW_POINTER,
                data: self.buffer.as_mut_ptr() as *mut c_void,
            },
            MpvRenderParam {
                type_: 0,
                data: ptr::null_mut(),
            },
        ];
        let code = unsafe { (self.api.render)(self.render_ctx, params.as_mut_ptr()) };
        if code < 0 {
            self.error = Some(format!(
                "falha ao renderizar o vídeo: {}",
                self.api.error_text(code)
            ));
            return;
        }
        self.force_render = false;

        self.pixels.clear();
        self.pixels.reserve(pixel_count);
        for pixel in &self.buffer[..pixel_count] {
            let [r, g, b, _] = pixel.to_ne_bytes();
            self.pixels.push(Color32::from_rgb(r, g, b));
        }
        let image = ColorImage {
            size: [target_w, target_h],
            pixels: self.pixels.clone(),
        };
        let options = TextureOptions::LINEAR;
        match &mut self.texture {
            Some(texture) => texture.set(image, options),
            None => {
                self.texture = Some(ctx.load_texture("youtube-local-video", image, options));
            }
        }
    }

    pub fn texture(&self) -> Option<&TextureHandle> {
        self.texture.as_ref()
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        unsafe {
            if !self.render_ctx.is_null() {
                (self.api.render_set_update_callback)(self.render_ctx, None, ptr::null_mut());
                (self.api.render_free)(self.render_ctx);
                self.render_ctx = ptr::null_mut();
            }
            if !self.mpv.is_null() {
                (self.api.terminate_destroy)(self.mpv);
                self.mpv = ptr::null_mut();
            }
        }
        // Keep the Arc alive until mpv can no longer invoke the callback.
        let _ = &self.pending;
    }
}
