//! In-app folder picker (no GTK/portal dependency) used to import legacy
//! downloads and to choose the library folder.

use super::theme::{self, ButtonKind};
use super::App;
use eframe::egui::{
    self, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Label, Layout, Margin,
    RichText, ScrollArea, Stroke, Ui,
};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FolderPurpose {
    ImportLegacy,
    LibraryDirectory,
}

pub(crate) struct FolderBrowser {
    pub purpose: FolderPurpose,
    pub current: PathBuf,
    pub input: String,
    pub entries: Vec<PathBuf>,
    pub error: Option<String>,
}

enum BrowserAction {
    Cancel,
    ResetDefault,
    Choose(PathBuf),
}

impl FolderBrowser {
    pub fn new(purpose: FolderPurpose, start: &Path) -> Self {
        let start = if start.is_dir() {
            start.to_path_buf()
        } else {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_dir())
                .unwrap_or_else(|| PathBuf::from("."))
        };
        let mut browser = Self {
            purpose,
            current: start.clone(),
            input: String::new(),
            entries: Vec::new(),
            error: None,
        };
        browser.navigate(start);
        browser
    }

    pub fn navigate(&mut self, dir: PathBuf) {
        let dir = if dir.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            dir
        };
        match std::fs::read_dir(&dir) {
            Ok(read) => {
                let mut entries: Vec<PathBuf> = read
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| path.is_dir() && !is_hidden(path))
                    .collect();
                entries.sort_by_key(|path| {
                    path.file_name()
                        .map(|name| name.to_string_lossy().to_lowercase())
                        .unwrap_or_default()
                });
                self.current = dir;
                self.input = self.current.display().to_string();
                self.entries = entries;
                self.error = None;
            }
            Err(err) => {
                self.error = Some(format!("Não foi possível abrir {}: {err}", dir.display()));
            }
        }
    }

    pub fn parent(&mut self) {
        if let Some(parent) = self.current.parent() {
            self.navigate(parent.to_path_buf());
        }
    }
}

fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(|name| name.starts_with('.'))
        .unwrap_or(false)
}

impl App {
    pub(super) fn draw_folder_browser(&mut self, ctx: &egui::Context) {
        let Some(browser) = self.folder_browser.as_mut() else {
            return;
        };
        let has_custom = self.config.library_dir.is_some();
        let purpose = browser.purpose;
        let title = match purpose {
            FolderPurpose::ImportLegacy => "Importar pasta legada",
            FolderPurpose::LibraryDirectory => "Pasta da biblioteca",
        };
        let mut open = true;
        let mut action: Option<BrowserAction> = None;
        let mut nav_to: Option<PathBuf> = None;
        let mut enter_dir: Option<PathBuf> = None;

        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(640.0)
            .show(ctx, |ui| {
                ui.set_width(620.0);
                let description = match purpose {
                    FolderPurpose::ImportLegacy => {
                        "Selecione a pasta plana com os arquivos <id>.mp4 e <id>.info.json baixados pelo app legado. Os arquivos originais não serão alterados: eles são copiados para a biblioteca."
                    }
                    FolderPurpose::LibraryDirectory => {
                        "Escolha onde os vídeos ficam guardados. Os vídeos atuais não são movidos; a galeria e os próximos downloads passam a usar a pasta escolhida."
                    }
                };
                ui.add(Label::new(theme::muted(description)).wrap());
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    if theme::pill(ui, "Pasta acima", ButtonKind::Secondary).clicked() {
                        browser.parent();
                    }
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut browser.input)
                            .desired_width(f32::INFINITY)
                            .font(FontId::proportional(13.5))
                            .text_color(theme::TEXT),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        nav_to = Some(PathBuf::from(browser.input.trim()));
                    }
                });
                ui.add_space(4.0);
                ui.label(theme::muted(format!(
                    "{} subpasta(s) — clique em uma pasta para entrar",
                    browser.entries.len()
                )));
                Frame::new()
                    .fill(theme::BG)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(8)
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ScrollArea::vertical()
                            .max_height(240.0)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                if browser.entries.is_empty() {
                                    ui.label(theme::muted("Nenhuma subpasta aqui."));
                                }
                                for entry in &browser.entries {
                                    if folder_row(ui, entry) {
                                        enter_dir = Some(entry.clone());
                                    }
                                }
                            });
                    });
                if let Some(err) = &browser.error {
                    ui.add_space(2.0);
                    ui.add(
                        Label::new(RichText::new(err).color(theme::ERROR_RED).size(12.5))
                            .wrap(),
                    );
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if purpose == FolderPurpose::LibraryDirectory && has_custom {
                        if theme::pill(ui, "Usar pasta padrão", ButtonKind::Ghost).clicked() {
                            action = Some(BrowserAction::ResetDefault);
                        }
                    }
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::pill(ui, "Selecionar esta pasta", ButtonKind::Accent).clicked() {
                            action = Some(BrowserAction::Choose(browser.current.clone()));
                        }
                        if theme::pill(ui, "Cancelar", ButtonKind::Secondary).clicked() {
                            action = Some(BrowserAction::Cancel);
                        }
                    });
                });
            });

        if !open && action.is_none() {
            action = Some(BrowserAction::Cancel);
        }
        if let Some(dir) = nav_to.or(enter_dir) {
            if let Some(browser) = self.folder_browser.as_mut() {
                browser.navigate(dir);
            }
        }
        if let Some(action) = action {
            match action {
                BrowserAction::Cancel => self.folder_browser = None,
                BrowserAction::ResetDefault => self.reset_library_dir(),
                BrowserAction::Choose(path) => self.apply_folder_choice(purpose, path),
            }
        }
    }
}

fn folder_row(ui: &mut Ui, entry: &Path) -> bool {
    let name = entry
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), 28.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, CornerRadius::same(6), theme::SURFACE_2);
    }
    painter.text(
        egui::pos2(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        name.clone(),
        FontId::proportional(13.5),
        if resp.hovered() {
            Color32::WHITE
        } else {
            theme::TEXT
        },
    );
    resp.clicked()
}
