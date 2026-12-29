//! Home screen: active downloads, search results and the offline library.

use super::browser::FolderPurpose;
use super::theme::{self, ButtonKind};
use super::{App, SearchState};
use crate::domain::{canonical_url, format_duration, format_time_secs, SearchResult, Video};
use crate::downloader::{format_bytes, format_speed, Progress, VideoQuality};
use crate::thumbnails::{self, ThumbSource};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Layout,
    Margin, Rect, RichText, Sense, Stroke, Ui,
};
use std::time::Duration;

const GRID_GAP: f32 = 18.0;
const THUMB_CORNER: u8 = 12;

struct DownloadRow {
    id: String,
    title: String,
    progress: Progress,
    quality: VideoQuality,
}

fn card_columns(available_width: f32) -> (usize, f32) {
    let gap = GRID_GAP;
    let min_w = 236.0;
    let max_cols = 5usize;
    let cols = (((available_width + gap) / (min_w + gap)).floor() as usize).clamp(1, max_cols);
    let card_w = ((available_width - gap * (cols.saturating_sub(1)) as f32) / cols as f32)
        .floor()
        .max(170.0);
    (cols, card_w)
}

fn thumb_height(card_w: f32) -> f32 {
    (card_w * 9.0 / 16.0).round()
}

fn card_height(card_w: f32) -> f32 {
    thumb_height(card_w) + 115.0
}

fn title_chars_per_line(card_w: f32) -> usize {
    ((card_w - 2.0) / 7.5).floor().max(8.0) as usize
}

impl App {
    pub(super) fn draw_home(&mut self, ui: &mut Ui) {
        self.thumbs.poll(ui.ctx());

        let search_state = self.search_state.clone();
        let downloads: Vec<DownloadRow> = self
            .downloads
            .iter()
            .map(|d| DownloadRow {
                id: d.id.clone(),
                title: d.title.clone(),
                progress: d.progress.clone(),
                quality: d.quality,
            })
            .collect();
        let videos = self.library_videos.clone();
        let library_error = self.library_error.clone();
        let importing = self.importing;
        let library_root = self.library.root().display().to_string();
        let ctx = ui.ctx().clone();

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());

                if self.notice.is_some() {
                    self.draw_notice(ui);
                    ui.add_space(12.0);
                }

                if !downloads.is_empty() {
                    self.draw_downloads(ui, &downloads);
                    ui.add_space(20.0);
                }

                match &search_state {
                    SearchState::Idle => {}
                    SearchState::Loading { query } => {
                        self.draw_search_loading(ui, query);
                        ui.add_space(20.0);
                    }
                    SearchState::Error(error) => {
                        self.draw_search_error(ui, error);
                        ui.add_space(20.0);
                    }
                    SearchState::Results(items) => {
                        self.draw_search_results(ui, items);
                        ui.add_space(20.0);
                    }
                }

                self.draw_library_section(
                    ui,
                    &videos,
                    library_error.as_deref(),
                    importing,
                    &library_root,
                );

                if videos.is_empty()
                    && downloads.is_empty()
                    && matches!(search_state, SearchState::Idle)
                {
                    ui.add_space(8.0);
                    self.draw_empty_state(ui);
                }
                ui.add_space(16.0);
            });

        // Keep spinners and the indeterminate progress bar animated.
        if !self.downloads.is_empty() || matches!(self.search_state, SearchState::Loading { .. }) {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }

    // ---------------------------------------------------------------------
    // Downloads
    // ---------------------------------------------------------------------

    fn draw_downloads(&mut self, ui: &mut Ui, rows: &[DownloadRow]) {
        theme::heading(ui, "Baixando agora");
        ui.add_space(2.0);
        let time = ui.input(|i| i.time);
        for row in rows {
            let mut cancel = false;
            Frame::new()
                .fill(theme::SURFACE)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .corner_radius(12)
                .inner_margin(Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let fraction = row.progress.fraction();
                    let percent_text = fraction
                        .map(|f| format!("{:.0}%", f * 100.0))
                        .unwrap_or_else(|| "preparando…".to_string());

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            let title = if row.title.trim().is_empty() {
                                row.id.as_str()
                            } else {
                                row.title.as_str()
                            };
                            let max_chars =
                                ((ui.available_width() - 130.0) / 7.6).max(12.0) as usize;
                            ui.label(
                                RichText::new(theme::truncate_chars(title, max_chars))
                                    .strong()
                                    .size(14.5)
                                    .color(theme::TEXT),
                            );
                            let mut parts: Vec<String> = Vec::new();
                            parts.push(row.quality.label().to_string());
                            if let Some(speed) = row.progress.speed_bps.filter(|s| *s > 0.0) {
                                parts.push(format_speed(speed));
                            }
                            if let Some(eta) = row.progress.eta_secs {
                                parts.push(format!("restam {}", format_time_secs(eta as f64)));
                            }
                            match (row.progress.downloaded_bytes, row.progress.total_bytes) {
                                (Some(done), Some(total)) => parts.push(format!(
                                    "{} de {}",
                                    format_bytes(done),
                                    format_bytes(total)
                                )),
                                (Some(done), None) => parts.push(format_bytes(done)),
                                _ => {}
                            }
                            if parts.is_empty() {
                                parts.push("Obtendo informações do vídeo…".into());
                            }
                            ui.label(theme::muted(parts.join("  •  ")));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::pill(ui, "Cancelar", ButtonKind::Secondary).clicked() {
                                cancel = true;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let pct_w = 56.0;
                        let bar_w = (ui.available_width() - pct_w - 8.0).max(80.0);
                        let (rect, _) = ui.allocate_exact_size(vec2(bar_w, 8.0), Sense::hover());
                        theme::paint_progress(ui.painter(), rect, fraction, time);
                        ui.label(
                            RichText::new(percent_text)
                                .size(12.5)
                                .color(theme::TEXT_MUTED),
                        );
                    });
                });
            if cancel {
                self.cancel_download(&row.id);
            }
            ui.add_space(8.0);
        }
    }

    // ---------------------------------------------------------------------
    // Search
    // ---------------------------------------------------------------------

    fn draw_search_loading(&mut self, ui: &mut Ui, query: &str) {
        let time = ui.input(|i| i.time);
        Frame::new()
            .fill(theme::SURFACE)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .corner_radius(12)
            .inner_margin(Margin::symmetric(18, 18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                    theme::paint_spinner(ui.painter(), rect.center(), 10.0, time, theme::ACCENT);
                    ui.label(
                        RichText::new(format!("Buscando “{query}” no YouTube…"))
                            .size(14.5)
                            .color(theme::TEXT),
                    );
                });
            });
    }

    fn draw_search_error(&mut self, ui: &mut Ui, error: &str) {
        let mut retry = false;
        let mut dismiss = false;
        Frame::new()
            .fill(theme::SURFACE)
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x5a, 0x24, 0x24)))
            .corner_radius(12)
            .inner_margin(Margin::symmetric(18, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("Não foi possível concluir a busca")
                        .strong()
                        .size(15.0)
                        .color(theme::TEXT),
                );
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(RichText::new(error).color(theme::ERROR_RED).size(13.0))
                        .wrap(),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if theme::pill(ui, "Tentar novamente", ButtonKind::Secondary).clicked() {
                        retry = true;
                    }
                    if theme::pill(ui, "Fechar", ButtonKind::Ghost).clicked() {
                        dismiss = true;
                    }
                });
            });
        if retry {
            let ctx = ui.ctx().clone();
            self.submit_query(&ctx);
        } else if dismiss {
            self.clear_search();
        }
    }

    fn draw_search_results(&mut self, ui: &mut Ui, items: &[SearchResult]) {
        let mut clear = false;
        ui.horizontal(|ui| {
            theme::heading(ui, "Resultados da busca");
            ui.label(theme::muted(format!("{} vídeo(s)", items.len())));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::pill(ui, "Limpar busca", ButtonKind::Ghost).clicked() {
                    clear = true;
                }
            });
        });
        if clear {
            self.clear_search();
            return;
        }
        ui.add_space(4.0);

        let (cols, card_w) = card_columns(ui.available_width());
        for row in items.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GRID_GAP;
                for item in row {
                    self.search_card(ui, item, card_w);
                }
            });
            ui.add_space(GRID_GAP - 10.0);
        }
    }

    fn search_card(&mut self, ui: &mut Ui, item: &SearchResult, card_w: f32) {
        let card_h = card_height(card_w);
        let (card_rect, _) = ui.allocate_exact_size(vec2(card_w, card_h), Sense::hover());
        let painter = ui.painter_at(card_rect);
        let x0 = card_rect.left();
        let y0 = card_rect.top();
        let thumb_h = thumb_height(card_w);
        let thumb_rect = Rect::from_min_size(pos2(x0, y0), vec2(card_w, thumb_h));
        let time = ui.input(|i| i.time);

        let existing = self.library_video(&item.id).cloned();
        let downloading = self.is_downloading(&item.id);
        let in_library = existing.is_some();

        // Thumbnail (remote; cached by id).
        let key = format!("search-{}", item.id);
        self.thumbs
            .ensure(ui.ctx(), &key, ThumbSource::Url(item.thumbnail_url.clone()));
        self.thumbs.poll(ui.ctx());
        let texture = self.thumbs.texture(&key);
        let loading_thumb = self.thumbs.is_loading(&key);
        let mut has_texture = false;
        if let Some(texture) = &texture {
            has_texture = thumbnails::paint_cover(ui, thumb_rect, texture, THUMB_CORNER);
        }
        if !has_texture {
            painter.rect_filled(
                thumb_rect,
                CornerRadius::same(THUMB_CORNER),
                theme::SURFACE_2,
            );
            if loading_thumb {
                theme::paint_spinner(&painter, thumb_rect.center(), 16.0, time, theme::ACCENT);
            } else if !has_texture {
                painter.circle_filled(thumb_rect.center(), 22.0, Color32::from_black_alpha(110));
                theme::paint_play(
                    &painter,
                    thumb_rect.center() + vec2(2.0, 0.0),
                    18.0,
                    theme::TEXT_MUTED,
                );
            }
        }

        let thumb_id = ui.id().with(("search-thumb", item.id.as_str()));
        let sense = if downloading {
            Sense::hover()
        } else {
            Sense::click()
        };
        let thumb_resp = ui.interact(thumb_rect, thumb_id, sense);
        let thumb_resp = if downloading {
            thumb_resp
        } else {
            thumb_resp.on_hover_cursor(CursorIcon::PointingHand)
        };
        if thumb_resp.hovered() && !downloading {
            painter.rect_filled(
                thumb_rect,
                CornerRadius::same(THUMB_CORNER),
                Color32::from_black_alpha(55),
            );
            painter.circle_filled(thumb_rect.center(), 24.0, theme::ACCENT);
            theme::paint_play(
                &painter,
                thumb_rect.center() + vec2(2.0, 0.0),
                19.0,
                Color32::WHITE,
            );
        }
        if let Some(secs) = item.duration_secs {
            paint_duration_badge(&painter, thumb_rect, &format_duration(Some(secs)));
        }
        if in_library {
            paint_ribbon(&painter, thumb_rect, "Na biblioteca", theme::OK_GREEN);
        } else if downloading {
            paint_ribbon(&painter, thumb_rect, "Baixando…", theme::ACCENT);
        }

        // Title, channel and action.
        let title_y = thumb_rect.bottom() + 9.0;
        let max_chars = title_chars_per_line(card_w);
        let lines = theme::wrap_truncate(&theme::clean_text(&item.title), max_chars, 2);
        for (i, line) in lines.iter().enumerate() {
            painter.text(
                pos2(x0, title_y + i as f32 * 19.0),
                Align2::LEFT_TOP,
                line,
                FontId::proportional(14.5),
                theme::TEXT,
            );
        }
        let channel = if item.channel.trim().is_empty() {
            "YouTube".to_string()
        } else {
            theme::clean_text(&item.channel)
        };
        painter.text(
            pos2(x0, title_y + 40.0),
            Align2::LEFT_TOP,
            theme::truncate_chars(&channel, max_chars),
            FontId::proportional(12.5),
            theme::TEXT_MUTED,
        );
        let action_y = title_y + 63.0;
        let action_rect = Rect::from_min_size(pos2(x0, action_y), vec2(card_w, 36.0));
        let btn_id = ("search-action", item.id.clone());
        if downloading {
            let _ = theme::button_at(
                ui,
                action_rect,
                btn_id,
                "Baixando…",
                ButtonKind::Secondary,
                false,
            );
        } else if in_library {
            if theme::button_at(
                ui,
                action_rect,
                btn_id,
                "Assistir",
                ButtonKind::Accent,
                true,
            )
            .clicked()
            {
                if let Some(video) = existing.clone() {
                    self.open_player(video);
                }
            }
        } else if theme::button_at(ui, action_rect, btn_id, "Baixar", ButtonKind::Accent, true)
            .clicked()
        {
            self.start_download(
                item.id.clone(),
                canonical_url(&item.id),
                item.title.clone(),
                true,
            );
        }

        if thumb_resp.clicked() {
            if let Some(video) = existing {
                self.open_player(video);
            } else if !downloading {
                self.start_download(
                    item.id.clone(),
                    canonical_url(&item.id),
                    item.title.clone(),
                    true,
                );
            }
        }
    }

    // ---------------------------------------------------------------------
    // Library
    // ---------------------------------------------------------------------

    fn draw_library_section(
        &mut self,
        ui: &mut Ui,
        videos: &[Video],
        library_error: Option<&str>,
        importing: bool,
        library_root: &str,
    ) {
        let mut import = false;
        let mut choose_dir = false;
        let mut open_dir = false;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            theme::heading(ui, "Sua biblioteca");
            ui.label(theme::muted(format!("{} vídeo(s)", videos.len())));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if importing {
                    let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                    let time = ui.input(|i| i.time);
                    theme::paint_spinner(ui.painter(), rect.center(), 9.0, time, theme::ACCENT);
                    ui.label(theme::muted("Importando…"));
                } else {
                    if theme::pill(ui, "Abrir pasta", ButtonKind::Ghost).clicked() {
                        open_dir = true;
                    }
                    if theme::pill(ui, "Pasta da biblioteca…", ButtonKind::Secondary).clicked() {
                        choose_dir = true;
                    }
                    if theme::pill(ui, "Importar pasta legada", ButtonKind::Secondary).clicked() {
                        import = true;
                    }
                }
            });
        });
        ui.label(
            RichText::new(format!("Pasta: {library_root}"))
                .size(11.5)
                .color(theme::TEXT_MUTED),
        );
        ui.add_space(4.0);

        if open_dir {
            self.open_library_folder();
        }
        if choose_dir {
            self.open_folder_browser(FolderPurpose::LibraryDirectory);
        }
        if import {
            self.open_folder_browser(FolderPurpose::ImportLegacy);
        }

        if let Some(error) = library_error {
            Frame::new()
                .fill(theme::SURFACE)
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x5a, 0x24, 0x24)))
                .corner_radius(10)
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        egui::Label::new(RichText::new(error).color(theme::ERROR_RED).size(13.0))
                            .wrap(),
                    );
                });
            return;
        }

        if videos.is_empty() {
            return;
        }

        let (cols, card_w) = card_columns(ui.available_width());
        for row in videos.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GRID_GAP;
                for video in row {
                    self.library_card(ui, video, card_w);
                }
            });
            ui.add_space(GRID_GAP - 10.0);
        }
    }

    fn library_card(&mut self, ui: &mut Ui, video: &Video, card_w: f32) {
        let card_h = card_height(card_w);
        let (card_rect, _) = ui.allocate_exact_size(vec2(card_w, card_h), Sense::hover());
        let painter = ui.painter_at(card_rect);
        let x0 = card_rect.left();
        let y0 = card_rect.top();
        let thumb_h = thumb_height(card_w);
        let thumb_rect = Rect::from_min_size(pos2(x0, y0), vec2(card_w, thumb_h));

        // Local thumbnail when available; otherwise an offline placeholder.
        let key = format!("lib-{}-{}", video.id, video.modified);
        if let Some(path) = &video.thumbnail_path {
            self.thumbs
                .ensure(ui.ctx(), &key, ThumbSource::File(path.clone()));
            self.thumbs.poll(ui.ctx());
        }
        let texture = self.thumbs.texture(&key);
        let mut has_texture = false;
        if let Some(texture) = &texture {
            has_texture = thumbnails::paint_cover(ui, thumb_rect, texture, THUMB_CORNER);
        }
        if !has_texture {
            painter.rect_filled(
                thumb_rect,
                CornerRadius::same(THUMB_CORNER),
                theme::SURFACE_2,
            );
            // Subtle bottom gradient band so the placeholder feels like a video card.
            let band = Rect::from_min_max(
                pos2(
                    thumb_rect.left(),
                    thumb_rect.bottom() - thumb_rect.height() * 0.35,
                ),
                thumb_rect.max,
            );
            painter.rect_filled(
                band,
                CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: THUMB_CORNER,
                    se: THUMB_CORNER,
                },
                Color32::from_black_alpha(40),
            );
            painter.circle_filled(
                thumb_rect.center(),
                (thumb_h * 0.16).clamp(18.0, 26.0),
                theme::ACCENT,
            );
            theme::paint_play(
                &painter,
                thumb_rect.center() + vec2(2.0, 0.0),
                (thumb_h * 0.14).clamp(14.0, 20.0),
                Color32::WHITE,
            );
        }

        let thumb_id = ui.id().with(("lib-thumb", video.id.as_str()));
        let thumb_resp = ui
            .interact(thumb_rect, thumb_id, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if thumb_resp.hovered() {
            painter.rect_filled(
                thumb_rect,
                CornerRadius::same(THUMB_CORNER),
                Color32::from_black_alpha(60),
            );
            painter.circle_filled(thumb_rect.center(), 24.0, theme::ACCENT);
            theme::paint_play(
                &painter,
                thumb_rect.center() + vec2(2.0, 0.0),
                19.0,
                Color32::WHITE,
            );
        }
        if let Some(secs) = video.duration_secs {
            paint_duration_badge(&painter, thumb_rect, &format_time_secs(secs));
        }
        painter.text(
            thumb_rect.right_top() + vec2(-8.0, 8.0),
            Align2::RIGHT_TOP,
            "Offline",
            FontId::proportional(11.0),
            Color32::from_white_alpha(210),
        );

        // Text.
        let title_y = thumb_rect.bottom() + 9.0;
        let max_chars = title_chars_per_line(card_w);
        let title = if video.title.trim().is_empty() {
            video.id.clone()
        } else {
            theme::clean_text(&video.title)
        };
        let lines = theme::wrap_truncate(&title, max_chars, 2);
        for (i, line) in lines.iter().enumerate() {
            painter.text(
                pos2(x0, title_y + i as f32 * 19.0),
                Align2::LEFT_TOP,
                line,
                FontId::proportional(14.5),
                theme::TEXT,
            );
        }
        let channel = if video.channel.trim().is_empty() {
            "Canal desconhecido".to_string()
        } else {
            theme::clean_text(&video.channel)
        };
        painter.text(
            pos2(x0, title_y + 40.0),
            Align2::LEFT_TOP,
            theme::truncate_chars(&channel, max_chars),
            FontId::proportional(12.5),
            theme::TEXT_MUTED,
        );

        // Actions: Assistir / Excluir, with an inline confirmation step.
        let action_y = title_y + 63.0;
        let row = Rect::from_min_size(pos2(x0, action_y), vec2(card_w, 36.0));
        let confirming = self.confirm_delete.as_deref() == Some(video.id.as_str());
        let mut play = false;
        let mut ask_delete = false;
        let mut confirm_delete = false;
        let mut cancel_delete = false;
        if confirming {
            let w_each = ((card_w - 8.0) * 0.5).floor();
            let r1 = Rect::from_min_size(row.min, vec2(w_each, 36.0));
            let r2 = Rect::from_min_size(
                pos2(row.left() + w_each + 8.0, row.top()),
                vec2(card_w - w_each - 8.0, 36.0),
            );
            if theme::button_at(
                ui,
                r1,
                ("lib-del-yes", &video.id),
                "Excluir",
                ButtonKind::Danger,
                true,
            )
            .clicked()
            {
                confirm_delete = true;
            }
            if theme::button_at(
                ui,
                r2,
                ("lib-del-no", &video.id),
                "Cancelar",
                ButtonKind::Secondary,
                true,
            )
            .clicked()
            {
                cancel_delete = true;
            }
        } else {
            let w1 = ((card_w - 8.0) * 0.58).floor();
            let r1 = Rect::from_min_size(row.min, vec2(w1, 36.0));
            let r2 = Rect::from_min_size(
                pos2(row.left() + w1 + 8.0, row.top()),
                vec2(card_w - w1 - 8.0, 36.0),
            );
            if theme::button_at(
                ui,
                r1,
                ("lib-play", &video.id),
                "Assistir",
                ButtonKind::Accent,
                true,
            )
            .clicked()
            {
                play = true;
            }
            if theme::button_at(
                ui,
                r2,
                ("lib-del", &video.id),
                "Excluir",
                ButtonKind::Secondary,
                true,
            )
            .clicked()
            {
                ask_delete = true;
            }
        }

        if confirm_delete {
            self.delete_video(&video.id);
            return;
        }
        if cancel_delete {
            self.confirm_delete = None;
        }
        if ask_delete {
            self.confirm_delete = Some(video.id.clone());
        }
        if play || thumb_resp.clicked() {
            self.open_player(video.clone());
        }
    }

    // ---------------------------------------------------------------------
    // Empty state
    // ---------------------------------------------------------------------

    fn draw_empty_state(&mut self, ui: &mut Ui) {
        let mut import = false;
        let mut choose_dir = false;
        Frame::new()
            .fill(theme::SURFACE)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .corner_radius(16)
            .inner_margin(Margin::symmetric(28, 26))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(84.0, 60.0), Sense::hover());
                    theme::paint_brand_mark(ui.painter(), rect.center(), 84.0);
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Sua biblioteca está vazia")
                            .strong()
                            .size(18.0)
                            .color(theme::TEXT),
                    );
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Busque um vídeo acima ou cole um link do YouTube para baixar e assistir offline. \
                                 Você também pode importar os downloads feitos pelo app legado.",
                            )
                            .color(theme::TEXT_MUTED)
                            .size(13.5),
                        )
                        .wrap(),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if theme::pill(ui, "Importar pasta legada", ButtonKind::Accent).clicked() {
                            import = true;
                        }
                        if theme::pill(ui, "Escolher pasta da biblioteca", ButtonKind::Secondary).clicked() {
                            choose_dir = true;
                        }
                    });
                });
            });
        if import {
            self.open_folder_browser(FolderPurpose::ImportLegacy);
        }
        if choose_dir {
            self.open_folder_browser(FolderPurpose::LibraryDirectory);
        }
    }
}

fn paint_duration_badge(painter: &egui::Painter, thumb_rect: Rect, text: &str) {
    let font = FontId::proportional(12.0);
    let galley = painter.layout_no_wrap(text.to_string(), font, Color32::WHITE);
    let size = galley.size() + vec2(12.0, 6.0);
    let max = thumb_rect.max - vec2(8.0, 8.0);
    let rect = Rect::from_min_max(max - size, max);
    painter.rect_filled(rect, CornerRadius::same(4), Color32::from_black_alpha(205));
    painter.galley(
        pos2(rect.left() + 6.0, rect.top() + 3.0),
        galley,
        Color32::WHITE,
    );
}

fn paint_ribbon(painter: &egui::Painter, thumb_rect: Rect, text: &str, color: Color32) {
    let font = FontId::proportional(11.5);
    let galley = painter.layout_no_wrap(text.to_string(), font, Color32::WHITE);
    let size = galley.size() + vec2(14.0, 6.0);
    let min = thumb_rect.min + vec2(8.0, 8.0);
    let rect = Rect::from_min_size(min, size);
    painter.rect_filled(rect, CornerRadius::same(6), color.gamma_multiply(0.92));
    painter.galley(
        pos2(rect.left() + 7.0, rect.top() + 3.0),
        galley,
        Color32::WHITE,
    );
}
