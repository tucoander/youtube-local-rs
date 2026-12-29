//! Application shell: state, background job orchestration, header and modal
//! folder browser. Screen drawing lives in the `home`, `player_view` and
//! `browser` submodules.

mod browser;
mod home;
mod player_view;
mod theme;

use crate::config::{self, Config};
use crate::domain::{parse_video_id, SearchResult, Video};
use crate::downloader::{
    self, CancelToken, DownloadEvent, DownloadRequest, Progress, VideoQuality,
};
use crate::library::{ImportReport, Library};
use crate::player::Player;
use crate::runtime::Runtime;
use crate::search;
use crate::thumbnails::ThumbnailStore;
use browser::{FolderBrowser, FolderPurpose};
use eframe::egui::{
    self, Align, CursorIcon, FontId, Frame, Layout, Margin, RichText, Sense, Stroke, Ui,
};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};
use theme::ButtonKind;

/// Everything needed to start the app, resolved before opening a window so
/// startup failures can be reported on stderr.
pub struct AppEnv {
    pub root: PathBuf,
    pub config: Config,
    pub library: Library,
    pub runtime: Runtime,
    pub warning: Option<String>,
}

impl AppEnv {
    pub fn load(runtime: Runtime) -> Result<Self, String> {
        let root = config::data_root()?;
        let (config, warning) = match config::load_config(&root) {
            Ok(config) => (config, None),
            Err(err) => (Config::default(), Some(err)),
        };
        let library_dir = config::resolve_library_dir(&root, &config);
        let library = Library::open(library_dir)?;
        Ok(Self {
            root,
            config,
            library,
            runtime,
            warning,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum View {
    Home,
    Player,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NoticeKind {
    Ok,
    Info,
    Error,
}

#[derive(Clone, Debug)]
pub(super) struct Notice {
    pub kind: NoticeKind,
    pub text: String,
    pub expires: Instant,
}

#[derive(Clone, Debug)]
pub(super) enum SearchState {
    Idle,
    Loading { query: String },
    Results(Vec<SearchResult>),
    Error(String),
}

pub(super) struct ActiveDownload {
    pub id: String,
    pub title: String,
    pub progress: Progress,
    pub quality: VideoQuality,
    pub play_on_finish: bool,
    pub cancel: CancelToken,
}

pub struct App {
    pub(super) ctx: egui::Context,
    pub(super) root: PathBuf,
    pub(super) config: Config,
    pub(super) library: Library,
    pub(super) runtime: Runtime,

    pub(super) view: View,
    pub(super) search_query: String,
    pub(super) search_state: SearchState,
    pub(super) search_generation: u64,
    pub(super) focus_search: bool,
    search_tx: Sender<(u64, Result<Vec<SearchResult>, String>)>,
    search_rx: Receiver<(u64, Result<Vec<SearchResult>, String>)>,

    pub(super) library_videos: Vec<Video>,
    pub(super) library_error: Option<String>,
    pub(super) confirm_delete: Option<String>,

    pub(super) downloads: Vec<ActiveDownload>,
    download_tx: Sender<DownloadEvent>,
    download_rx: Receiver<DownloadEvent>,

    pub(super) player: Option<Player>,
    pub(super) playing_video: Option<Video>,
    pub(super) volume: f64,
    pub(super) muted: bool,
    pub(super) seek_preview: Option<(f64, f32)>,
    pub(super) fullscreen: bool,
    /// Opacidade (0..=1) dos controles sobrepostos em tela cheia.
    pub(super) controls_alpha: f32,
    /// Última interação (mouse/teclado) que reexibiu os controles.
    pub(super) controls_activity: Instant,

    pub(super) thumbs: ThumbnailStore,
    pub(super) notice: Option<Notice>,

    pub(super) folder_browser: Option<FolderBrowser>,
    pub(super) importing: bool,
    import_tx: Sender<ImportReport>,
    import_rx: Receiver<ImportReport>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, env: AppEnv) -> Self {
        theme::apply(&cc.egui_ctx);
        let (download_tx, download_rx) = mpsc::channel();
        let (search_tx, search_rx) = mpsc::channel();
        let (import_tx, import_rx) = mpsc::channel();
        let AppEnv {
            root,
            config,
            library,
            runtime,
            warning,
        } = env;
        let mut app = Self {
            ctx: cc.egui_ctx.clone(),
            root,
            config,
            library,
            runtime,
            view: View::Home,
            search_query: String::new(),
            search_state: SearchState::Idle,
            search_generation: 0,
            focus_search: false,
            search_tx,
            search_rx,
            library_videos: Vec::new(),
            library_error: None,
            confirm_delete: None,
            downloads: Vec::new(),
            download_tx,
            download_rx,
            player: None,
            playing_video: None,
            volume: 100.0,
            muted: false,
            seek_preview: None,
            fullscreen: false,
            controls_alpha: 1.0,
            controls_activity: Instant::now(),
            thumbs: ThumbnailStore::new(),
            notice: None,
            folder_browser: None,
            importing: false,
            import_tx,
            import_rx,
        };
        app.refresh_library();
        if let Some(warning) = warning {
            app.set_notice(NoticeKind::Error, warning);
        }
        app
    }

    pub(super) fn set_notice(&mut self, kind: NoticeKind, text: impl Into<String>) {
        let ttl = match kind {
            NoticeKind::Error => Duration::from_secs(14),
            _ => Duration::from_secs(7),
        };
        self.notice = Some(Notice {
            kind,
            text: text.into(),
            expires: Instant::now() + ttl,
        });
    }

    pub(super) fn refresh_library(&mut self) {
        match self.library.list() {
            Ok(videos) => {
                self.library_videos = videos;
                self.library_error = None;
            }
            Err(err) => {
                self.library_error = Some(err);
            }
        }
    }

    pub(super) fn library_video(&self, id: &str) -> Option<&Video> {
        self.library_videos.iter().find(|v| v.id == id)
    }

    pub(super) fn is_downloading(&self, id: &str) -> bool {
        self.downloads.iter().any(|d| d.id == id)
    }

    // ---------------------------------------------------------------------
    // Background events
    // ---------------------------------------------------------------------

    fn poll_events(&mut self) {
        while let Ok(event) = self.download_rx.try_recv() {
            self.handle_download_event(event);
        }
        while let Ok((generation, result)) = self.search_rx.try_recv() {
            if generation != self.search_generation {
                continue;
            }
            self.search_state = match result {
                Ok(items) => SearchState::Results(items),
                Err(err) => SearchState::Error(err),
            };
        }
        while let Ok(report) = self.import_rx.try_recv() {
            self.importing = false;
            self.refresh_library();
            let mut message = format!(
                "Importação concluída: {} vídeo(s) importado(s)",
                report.imported
            );
            if report.skipped > 0 {
                message.push_str(&format!(", {} já existente(s)/ignorado(s)", report.skipped));
            }
            if report.errors.is_empty() {
                self.set_notice(NoticeKind::Ok, format!("{message}."));
            } else {
                let first = report.errors.first().cloned().unwrap_or_default();
                self.set_notice(
                    NoticeKind::Error,
                    format!("{message}. {} erro(s): {first}", report.errors.len()),
                );
            }
        }
    }

    fn handle_download_event(&mut self, event: DownloadEvent) {
        match event {
            DownloadEvent::Progress { id, progress } => {
                if let Some(job) = self.downloads.iter_mut().find(|d| d.id == id) {
                    job.progress = progress;
                }
            }
            DownloadEvent::Finished { id } => {
                let job = self
                    .downloads
                    .iter()
                    .position(|d| d.id == id)
                    .map(|i| self.downloads.remove(i));
                self.refresh_library();
                if let Some(job) = job {
                    if let Some(video) = self.library_video(&id).cloned() {
                        self.set_notice(
                            NoticeKind::Ok,
                            format!("“{}” foi salvo na biblioteca.", video.title),
                        );
                        if job.play_on_finish {
                            self.open_player(video);
                        }
                    } else {
                        self.set_notice(
                            NoticeKind::Ok,
                            "Download concluído e salvo na biblioteca.",
                        );
                    }
                }
            }
            DownloadEvent::Failed { id, error } => {
                self.downloads.retain(|d| d.id != id);
                self.set_notice(NoticeKind::Error, error);
            }
            DownloadEvent::Cancelled { id } => {
                self.downloads.retain(|d| d.id != id);
                self.refresh_library();
                self.set_notice(NoticeKind::Info, "Download cancelado.");
            }
        }
    }

    // ---------------------------------------------------------------------
    // Actions
    // ---------------------------------------------------------------------

    pub(super) fn submit_query(&mut self, ctx: &egui::Context) {
        let query = self.search_query.trim().to_string();
        if query.is_empty() {
            self.set_notice(
                NoticeKind::Info,
                "Digite um termo para buscar ou cole um link do YouTube.",
            );
            return;
        }
        if let Some(id) = parse_video_id(&query) {
            self.start_download(id, query, String::new(), true);
            return;
        }
        if self.runtime.yt_dlp.is_none() {
            self.set_notice(
                NoticeKind::Error,
                "yt-dlp não encontrado. Reinstale o pacote ou defina YOUTUBE_LOCAL_YTDLP.",
            );
            return;
        }
        self.search_generation += 1;
        let generation = self.search_generation;
        self.search_state = SearchState::Loading {
            query: query.clone(),
        };
        let tx = self.search_tx.clone();
        let runtime = self.runtime.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = search::search_videos(&query, &runtime);
            let _ = tx.send((generation, result));
            ctx.request_repaint();
        });
    }

    pub(super) fn clear_search(&mut self) {
        self.search_generation += 1;
        self.search_state = SearchState::Idle;
    }

    pub(super) fn paste_url(&mut self) {
        let text = match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text()) {
            Ok(text) => text,
            Err(err) => {
                self.set_notice(
                    NoticeKind::Error,
                    format!("Não foi possível ler a área de transferência: {err}"),
                );
                return;
            }
        };
        let text = text.trim().to_string();
        if let Some(id) = parse_video_id(&text) {
            self.start_download(id, text, String::new(), true);
        } else if !text.is_empty() {
            self.search_query = text;
            self.set_notice(
                NoticeKind::Info,
                "O texto da área de transferência não é um link do YouTube; ele foi colado na busca.",
            );
        } else {
            self.set_notice(
                NoticeKind::Info,
                "A área de transferência está vazia ou não contém um link do YouTube.",
            );
        }
    }

    pub(super) fn start_download(
        &mut self,
        id: String,
        url: String,
        title: String,
        play_on_finish: bool,
    ) {
        if let Some(existing) = self.library_video(&id).cloned() {
            if play_on_finish {
                self.open_player(existing);
            } else {
                self.set_notice(NoticeKind::Info, "Este vídeo já está na sua biblioteca.");
            }
            return;
        }
        if self.is_downloading(&id) {
            self.set_notice(NoticeKind::Info, "Este vídeo já está sendo baixado.");
            return;
        }
        let missing = self.runtime.missing_download_tools();
        if !missing.is_empty() {
            self.set_notice(
                NoticeKind::Error,
                format!(
                    "Ferramentas ausentes para baixar: {}. Reinstale o pacote ou configure YOUTUBE_LOCAL_YTDLP / YOUTUBE_LOCAL_FFMPEG.",
                    missing.join(", ")
                ),
            );
            return;
        }
        let request = DownloadRequest {
            id: id.clone(),
            url,
            quality: self.config.video_quality,
        };
        let token = downloader::start_download(
            request,
            self.runtime.clone(),
            self.library.clone(),
            self.download_tx.clone(),
        );
        self.downloads.push(ActiveDownload {
            id,
            title: title.trim().to_string(),
            progress: Progress::default(),
            quality: self.config.video_quality,
            play_on_finish,
            cancel: token,
        });
        self.confirm_delete = None;
    }

    pub(super) fn cancel_download(&mut self, id: &str) {
        if let Some(job) = self.downloads.iter().find(|d| d.id == id) {
            job.cancel.cancel();
        }
    }

    /// Selects the default video quality and persists it in `config.json`.
    pub(super) fn set_video_quality(&mut self, quality: VideoQuality) {
        if self.config.video_quality == quality {
            return;
        }
        let mut new_config = self.config.clone();
        new_config.video_quality = quality;
        if let Err(err) = config::save_config(&self.root, &new_config) {
            self.set_notice(NoticeKind::Error, err);
            return;
        }
        self.config = new_config;
        self.set_notice(
            NoticeKind::Ok,
            format!(
                "Qualidade padrão dos próximos downloads: {}.",
                quality.label()
            ),
        );
    }

    pub(super) fn open_player(&mut self, video: Video) {
        if !video.media_path.is_file() {
            self.set_notice(
                NoticeKind::Error,
                format!(
                    "Arquivo do vídeo não encontrado: {}",
                    video.media_path.display()
                ),
            );
            return;
        }
        if self.player.is_none() {
            match Player::new(&self.runtime) {
                Ok(player) => self.player = Some(player),
                Err(err) => {
                    self.set_notice(NoticeKind::Error, err);
                    return;
                }
            }
        }
        self.confirm_delete = None;
        self.seek_preview = None;
        if let Some(player) = self.player.as_mut() {
            player.load_local(&video.media_path, self.volume, self.muted);
            if let Some(err) = player.take_error() {
                self.set_notice(NoticeKind::Error, err);
            }
        }
        self.playing_video = Some(video);
        self.view = View::Player;
    }

    pub(super) fn close_player(&mut self) {
        if self.fullscreen {
            self.set_fullscreen(false);
        }
        if let Some(player) = self.player.as_mut() {
            player.stop();
        }
        self.playing_video = None;
        self.seek_preview = None;
        self.view = View::Home;
    }

    /// Turns the window fullscreen on/off and keeps the layout flag in sync.
    pub(super) fn set_fullscreen(&mut self, on: bool) {
        self.fullscreen = on;
        self.controls_alpha = 1.0;
        self.controls_activity = Instant::now();
        self.ctx
            .send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
    }

    pub(super) fn delete_video(&mut self, id: &str) {
        if self
            .playing_video
            .as_ref()
            .map(|v| v.id == id)
            .unwrap_or(false)
        {
            self.close_player();
        } else if let Some(player) = self.player.as_mut() {
            // Be defensive: make sure a file from the library root is not held open
            // before deleting (Windows file locks).
            let matches_removed = self
                .library_videos
                .iter()
                .find(|v| v.id == id)
                .map(|v| player.current_path() == Some(v.media_path.as_path()))
                .unwrap_or(false);
            if matches_removed {
                player.stop();
            }
        }
        self.confirm_delete = None;
        match self.library.remove(id) {
            Ok(()) => {
                self.refresh_library();
                self.set_notice(NoticeKind::Ok, "Vídeo excluído da biblioteca.");
            }
            Err(err) => {
                self.refresh_library();
                self.set_notice(
                    NoticeKind::Error,
                    format!("Não foi possível excluir: {err}"),
                );
            }
        }
    }

    // ---------------------------------------------------------------------
    // Folder browser actions
    // ---------------------------------------------------------------------

    pub(super) fn open_folder_browser(&mut self, purpose: FolderPurpose) {
        let start = match purpose {
            FolderPurpose::ImportLegacy => self
                .root
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| self.root.clone()),
            FolderPurpose::LibraryDirectory => self.library.root().to_path_buf(),
        };
        self.folder_browser = Some(FolderBrowser::new(purpose, &start));
    }

    pub(super) fn apply_folder_choice(&mut self, purpose: FolderPurpose, path: PathBuf) {
        self.folder_browser = None;
        if !path.is_dir() {
            self.set_notice(
                NoticeKind::Error,
                format!("Pasta inválida: {}", path.display()),
            );
            return;
        }
        match purpose {
            FolderPurpose::ImportLegacy => {
                if self.importing {
                    self.set_notice(NoticeKind::Info, "Uma importação já está em andamento.");
                    return;
                }
                self.importing = true;
                let library = self.library.clone();
                let tx = self.import_tx.clone();
                let ctx = self.ctx.clone();
                let display = path.display().to_string();
                thread::spawn(move || {
                    let report = library.import_legacy_dir(&path);
                    let _ = tx.send(report);
                    ctx.request_repaint();
                });
                self.set_notice(NoticeKind::Info, format!("Importando vídeos de {display}…"));
            }
            FolderPurpose::LibraryDirectory => self.set_library_dir(path),
        }
    }

    fn set_library_dir(&mut self, path: PathBuf) {
        if !self.downloads.is_empty() || self.importing {
            self.set_notice(
                NoticeKind::Error,
                "Aguarde downloads e importações terminarem antes de trocar a pasta da biblioteca.",
            );
            return;
        }
        let default_dir = self.root.join("library");
        let is_default = path == default_dir
            || matches!((path.canonicalize(), default_dir.canonicalize()), (Ok(a), Ok(b)) if a == b);
        let config_value = if is_default {
            None
        } else {
            Some(path.display().to_string())
        };
        let mut new_config = self.config.clone();
        new_config.library_dir = config_value;
        let library = match Library::open(path.clone()) {
            Ok(library) => library,
            Err(err) => {
                self.set_notice(NoticeKind::Error, err);
                return;
            }
        };
        if let Err(err) = config::save_config(&self.root, &new_config) {
            self.set_notice(NoticeKind::Error, err);
            return;
        }
        self.config = new_config;
        self.library = library;
        self.confirm_delete = None;
        self.refresh_library();
        self.set_notice(
            NoticeKind::Ok,
            format!("Biblioteca agora em {}", path.display()),
        );
    }

    pub(super) fn reset_library_dir(&mut self) {
        self.folder_browser = None;
        self.set_library_dir(self.root.join("library"));
    }

    // ---------------------------------------------------------------------
    // Shared chrome
    // ---------------------------------------------------------------------

    pub(super) fn draw_notice(&mut self, ui: &mut Ui) {
        let Some(notice) = self.notice.clone() else {
            return;
        };
        let (stripe, tag) = match notice.kind {
            NoticeKind::Ok => (theme::OK_GREEN, "OK"),
            NoticeKind::Info => (theme::INFO_BLUE, "INFO"),
            NoticeKind::Error => (theme::ERROR_RED, "ERRO"),
        };
        let mut dismissed = false;
        Frame::new()
            .fill(theme::SURFACE)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .corner_radius(10)
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tag).strong().size(11.5).color(stripe));
                    ui.add_space(2.0);
                    if theme::pill(ui, "Fechar", ButtonKind::Ghost).clicked() {
                        dismissed = true;
                    }
                });
                ui.add(
                    egui::Label::new(RichText::new(&notice.text).color(theme::TEXT).size(13.5))
                        .wrap(),
                );
            });
        if dismissed {
            self.notice = None;
        }
    }

    fn draw_header(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let bar_height = 42.0;
        ui.horizontal(|ui| {
            ui.set_height(bar_height);
            ui.spacing_mut().item_spacing.x = 10.0;

            // Brand; clicking it returns from the player to the library.
            let brand = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(34.0, 24.0), Sense::hover());
                    theme::paint_brand_mark(ui.painter(), rect.center(), 34.0);
                    ui.label(
                        RichText::new("YouTube Local")
                            .strong()
                            .size(19.0)
                            .color(theme::TEXT),
                    );
                })
                .response
                .interact(Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if brand.clicked() && self.view == View::Player {
                self.close_player();
            }

            let avail = ui.available_width();
            let right_space = 320.0;
            let search_w = (avail - right_space - 12.0).clamp(240.0, 660.0);
            let slack = (avail - right_space - search_w).max(0.0);
            let side = (slack * 0.5).min(140.0);
            ui.add_space(side);

            let mut submit = false;
            let mut focus = std::mem::take(&mut self.focus_search);
            ui.allocate_ui_with_layout(
                egui::vec2(search_w, bar_height),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let button_w = 84.0;
                    let field_w = (search_w - button_w - 8.0).max(100.0);
                    let query = &mut self.search_query;
                    let inner = egui::Frame::new()
                        .fill(theme::SURFACE_2)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                        .corner_radius(20)
                        .inner_margin(Margin::symmetric(14, 0))
                        .show(ui, |ui| {
                            ui.set_height(38.0);
                            let response = ui.add_sized(
                                [field_w - 30.0, 38.0],
                                egui::TextEdit::singleline(query)
                                    .hint_text(
                                        RichText::new("Buscar vídeos ou colar link do YouTube")
                                            .color(theme::TEXT_MUTED)
                                            .size(13.5),
                                    )
                                    .frame(false)
                                    .font(FontId::proportional(14.5))
                                    .text_color(theme::TEXT)
                                    .vertical_align(Align::Center),
                            );
                            if focus {
                                response.request_focus();
                                focus = false;
                            }
                            if response.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                            {
                                submit = true;
                            }
                        });
                    let _ = inner;
                    if theme::pill(ui, "Buscar", ButtonKind::Secondary).clicked() {
                        submit = true;
                    }
                },
            );
            if focus {
                self.focus_search = true;
            }
            if submit {
                self.submit_query(&ctx);
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut changed = None;
                egui::ComboBox::from_id_salt("quality-select")
                    .selected_text(
                        RichText::new(self.config.video_quality.label())
                            .color(theme::TEXT)
                            .size(13.5),
                    )
                    .width(120.0)
                    .show_ui(ui, |ui| {
                        for q in VideoQuality::ALL {
                            if ui
                                .selectable_label(q == self.config.video_quality, q.label())
                                .clicked()
                            {
                                changed = Some(q);
                            }
                        }
                    });
                ui.label(
                    RichText::new("Qualidade")
                        .size(12.5)
                        .color(theme::TEXT_MUTED),
                );
                if theme::pill(ui, "Colar URL", ButtonKind::Secondary).clicked() {
                    self.paste_url();
                }
                if let Some(q) = changed {
                    self.set_video_quality(q);
                }
            });
        });
    }

    pub(super) fn open_library_folder(&mut self) {
        let path = self.library.root().to_path_buf();
        let program = if cfg!(target_os = "windows") {
            "explorer"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        match std::process::Command::new(program).arg(&path).spawn() {
            Ok(_) => {}
            Err(err) => self.set_notice(
                NoticeKind::Error,
                format!("Não foi possível abrir a pasta: {err}"),
            ),
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_events();

        // Keep the layout in sync if the window manager changes fullscreen.
        if self.view == View::Player {
            if let Some(fullscreen) = ctx.input(|i| i.viewport().fullscreen) {
                if fullscreen != self.fullscreen {
                    self.fullscreen = fullscreen;
                    self.controls_alpha = 1.0;
                    self.controls_activity = Instant::now();
                }
            }
        }
        let fullscreen_player = self.view == View::Player && self.fullscreen;

        if let Some(notice) = &self.notice {
            if Instant::now() >= notice.expires {
                self.notice = None;
            }
        }

        if self.view == View::Home
            && !ctx.wants_keyboard_input()
            && ctx.input(|i| i.key_pressed(egui::Key::Slash))
        {
            self.focus_search = true;
        }

        if !fullscreen_player {
            egui::TopBottomPanel::top("topbar")
                .frame(
                    Frame::new()
                        .fill(theme::BG)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                        .inner_margin(Margin::symmetric(20, 12)),
                )
                .show(ctx, |ui| {
                    self.draw_header(ui);
                });
        }

        match self.view {
            View::Home => {
                egui::CentralPanel::default()
                    .frame(
                        Frame::new()
                            .fill(theme::BG)
                            .inner_margin(Margin::symmetric(24, 14)),
                    )
                    .show(ctx, |ui| {
                        self.draw_home(ui);
                    });
            }
            View::Player => {
                let frame = if fullscreen_player {
                    Frame::new()
                        .fill(egui::Color32::BLACK)
                        .inner_margin(Margin::symmetric(12, 8))
                } else {
                    Frame::new()
                        .fill(theme::BG)
                        .inner_margin(Margin::symmetric(20, 10))
                };
                egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
                    self.draw_player_screen(ui);
                });
            }
        }

        self.draw_folder_browser(ctx);

        if self.view == View::Player
            && self
                .player
                .as_ref()
                .map(|player| player.is_loaded())
                .unwrap_or(false)
        {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
        if let Some(notice) = &self.notice {
            let remaining = notice
                .expires
                .saturating_duration_since(Instant::now())
                .min(Duration::from_millis(500));
            ctx.request_repaint_after(remaining);
        }
        if self.importing
            || self
                .downloads
                .iter()
                .any(|d| d.progress.fraction().is_none())
        {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }
}
