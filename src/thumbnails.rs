use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::Duration;

#[derive(Clone, Debug)]
pub enum ThumbSource {
    File(PathBuf),
    Url(String),
}

enum ThumbState {
    Loading,
    Ready(TextureHandle),
    Failed,
}

/// Loads and decodes thumbnails off the UI thread, caching egui textures by key.
pub struct ThumbnailStore {
    states: HashMap<String, ThumbState>,
    tx: Sender<(String, Result<ColorImage, String>)>,
    rx: Receiver<(String, Result<ColorImage, String>)>,
}

impl ThumbnailStore {
    pub fn new() -> Self {
        let (tx, rx) = channel();
        Self {
            states: HashMap::new(),
            tx,
            rx,
        }
    }

    pub fn ensure(&mut self, ctx: &egui::Context, key: &str, source: ThumbSource) {
        if self.states.contains_key(key) {
            return;
        }
        self.states.insert(key.to_string(), ThumbState::Loading);
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let key_owned = key.to_string();
        thread::spawn(move || {
            let result = load_thumbnail(&source);
            let _ = tx.send((key_owned, result));
            ctx.request_repaint();
        });
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((key, result)) = self.rx.try_recv() {
            match result {
                Ok(image) => {
                    let texture =
                        ctx.load_texture(format!("thumbnail-{key}"), image, TextureOptions::LINEAR);
                    self.states.insert(key, ThumbState::Ready(texture));
                }
                Err(_) => {
                    self.states.insert(key, ThumbState::Failed);
                }
            }
        }
    }

    pub fn texture(&self, key: &str) -> Option<TextureHandle> {
        match self.states.get(key) {
            Some(ThumbState::Ready(texture)) => Some(texture.clone()),
            _ => None,
        }
    }

    pub fn is_loading(&self, key: &str) -> bool {
        matches!(self.states.get(key), Some(ThumbState::Loading))
    }
}

fn load_thumbnail(source: &ThumbSource) -> Result<ColorImage, String> {
    let bytes = match source {
        ThumbSource::File(path) => {
            std::fs::read(path).map_err(|e| format!("falha ao ler miniatura: {e}"))?
        }
        ThumbSource::Url(url) => {
            let agent = ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(8))
                .timeout_read(Duration::from_secs(12))
                .build();
            let response = agent
                .get(url)
                .call()
                .map_err(|e| format!("falha ao buscar miniatura: {e}"))?;
            let mut bytes = Vec::new();
            response
                .into_reader()
                .take(8 * 1024 * 1024)
                .read_to_end(&mut bytes)
                .map_err(|e| format!("falha ao ler miniatura: {e}"))?;
            bytes
        }
    };
    let decoded = image::load_from_memory(&bytes)
        .map_err(|e| format!("miniatura inválida: {e}"))?
        .thumbnail(480, 270)
        .to_rgba8();
    let (w, h) = decoded.dimensions();
    let raw = decoded.into_raw();
    Ok(ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        &raw,
    ))
}

/// Paints a texture cropped to fill `rect` (CSS object-fit: cover) with rounded corners.
/// Returns false when there is no texture to draw yet.
pub fn paint_cover(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    texture: &TextureHandle,
    corner_radius: u8,
) -> bool {
    let tex_size = texture.size_vec2();
    if tex_size.x <= 0.0 || tex_size.y <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return false;
    }
    let target_ratio = rect.width() / rect.height();
    let source_ratio = tex_size.x / tex_size.y;
    let mut uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    if source_ratio > target_ratio {
        // Source is wider: crop left and right.
        let visible = target_ratio / source_ratio;
        let margin = (1.0 - visible) * 0.5;
        uv.min.x = margin;
        uv.max.x = 1.0 - margin;
    } else if source_ratio < target_ratio {
        // Source is taller: crop top and bottom.
        let visible = source_ratio / target_ratio;
        let margin = (1.0 - visible) * 0.5;
        uv.min.y = margin;
        uv.max.y = 1.0 - margin;
    }
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::centered_and_justified(
                egui::Direction::TopDown,
            )),
        |ui| {
            ui.add(
                egui::Image::new(egui::load::SizedTexture::new(texture.id(), rect.size()))
                    .uv(uv)
                    .fit_to_exact_size(rect.size())
                    .corner_radius(corner_radius),
            );
        },
    );
    true
}
