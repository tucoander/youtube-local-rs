//! Full-window player screen: video canvas rendered by libmpv plus custom
//! transport controls (play/pause, seek bar, volume, shortcuts).

use super::theme::{self, ButtonKind, CircleIcon};
use super::App;
use crate::domain::format_time_secs;
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Rect,
    RichText, Sense, Ui,
};
use std::time::{Duration, Instant};

/// Em tela cheia os controles somem após este tempo sem interação.
const CONTROLS_IDLE: f32 = 3.0;
/// Duração do fade in ao mover o mouse ou pressionar uma tecla.
const CONTROLS_FADE_IN: f32 = 1.0;
/// Duração do fade out após o período de inatividade.
const CONTROLS_FADE_OUT: f32 = 0.4;

impl App {
    pub(super) fn draw_player_screen(&mut self, ui: &mut Ui) {
        let Some(video) = self.playing_video.clone() else {
            self.close_player();
            return;
        };
        if self.player.is_none() {
            self.close_player();
            return;
        }
        let ctx = ui.ctx().clone();

        // Any pointer movement / mouse press / key press is activity: it refreshes
        // the fullscreen controls. Checked before shortcuts consume the events.
        let now = Instant::now();
        let active = ctx.input(|i| {
            i.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::PointerMoved(_)
                        | egui::Event::PointerButton { pressed: true, .. }
                        | egui::Event::Key { pressed: true, .. }
                )
            })
        });
        if active {
            self.controls_activity = now;
        }

        // Keyboard shortcuts (consumed so focused widgets do not see them twice).
        let space = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space));
        let left = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft));
        let right = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight));
        let mute_key = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::M));
        let fullscreen_key = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F));
        let escape = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));

        if escape {
            if self.fullscreen {
                self.set_fullscreen(false);
            } else {
                self.close_player();
            }
            return;
        }
        self.handle_player_keys(space, left, right, mute_key);

        if let Some(player) = self.player.as_mut() {
            player.render_if_needed(&ctx);
        }

        // Snapshot player state so drawing can freely mutate `self` afterwards.
        let (paused, eof, duration, position, aspect, texture, error) = {
            let player = match self.player.as_ref() {
                Some(player) => player,
                None => {
                    self.close_player();
                    return;
                }
            };
            (
                player.paused(),
                player.eof_reached(),
                player.duration(),
                player.time_pos(),
                player.aspect_ratio(),
                player.texture().cloned(),
                player.error().map(str::to_string),
            )
        };

        let fullscreen = self.fullscreen;
        // Fullscreen controls fade out after 3s idle and fade in over 1s on
        // mouse movement or any key press. Outside fullscreen they stay fixed.
        if fullscreen {
            let idle = now.duration_since(self.controls_activity).as_secs_f32();
            let dt = ctx.input(|i| i.stable_dt).clamp(0.0, 0.1);
            let target = if idle < CONTROLS_IDLE { 1.0 } else { 0.0 };
            if target > self.controls_alpha {
                self.controls_alpha = (self.controls_alpha + dt / CONTROLS_FADE_IN).min(1.0);
            } else if target < self.controls_alpha {
                self.controls_alpha = (self.controls_alpha - dt / CONTROLS_FADE_OUT).max(0.0);
            }
            if self.controls_alpha > 0.0 && self.controls_alpha < 1.0 {
                ctx.request_repaint();
            } else if self.controls_alpha >= 1.0 {
                let remaining = CONTROLS_IDLE - idle;
                if remaining > 0.0 {
                    ctx.request_repaint_after(Duration::from_secs_f32(remaining));
                }
            }
        } else {
            self.controls_alpha = 1.0;
        }
        let controls_alpha = self.controls_alpha;
        let mut back = false;
        let mut toggle_play = false;
        let mut replay = false;
        let mut toggle_mute = false;
        let mut toggle_fullscreen = fullscreen_key;
        let mut seek_apply: Option<f64> = None;
        let mut volume_changed = false;

        let total_w = ui.available_width();
        let total_h = ui.available_height();
        let panel_rect = ui.available_rect_before_wrap();
        let top_h = if fullscreen { 0.0 } else { 46.0 };
        let canvas_h = if fullscreen {
            // The video fills the window and the controls are overlaid on it.
            total_h
        } else {
            (total_h - top_h - 104.0 - 12.0).max(140.0)
        };

        // -----------------------------------------------------------------
        // Top bar: back button + title/channel (hidden in fullscreen)
        // -----------------------------------------------------------------
        if !fullscreen {
            ui.allocate_ui_with_layout(
                vec2(total_w, top_h),
                Layout::left_to_right(Align::Center),
                |ui| {
                    if theme::pill(ui, "Voltar", ButtonKind::Secondary).clicked() {
                        back = true;
                    }
                    ui.add_space(4.0);
                    let title = if video.title.trim().is_empty() {
                        video.id.clone()
                    } else {
                        theme::clean_text(&video.title)
                    };
                    let avail = ui.available_width();
                    let max_chars = ((avail - 160.0) / 8.4).clamp(18.0, 200.0) as usize;
                    ui.label(
                        RichText::new(theme::truncate_chars(&title, max_chars))
                            .strong()
                            .size(16.0)
                            .color(theme::TEXT),
                    );
                    let mut meta = Vec::new();
                    if !video.channel.trim().is_empty() {
                        meta.push(theme::clean_text(&video.channel));
                    }
                    if let Some(secs) = video.duration_secs {
                        meta.push(format_time_secs(secs));
                    }
                    if !meta.is_empty() {
                        ui.label(theme::muted(format!("• {}", meta.join(" • "))));
                    }
                },
            );
            ui.add_space(4.0);
        }

        // -----------------------------------------------------------------
        // Video canvas
        // -----------------------------------------------------------------
        let (canvas_rect, _) = ui.allocate_exact_size(vec2(total_w, canvas_h), Sense::hover());
        let painter = ui.painter_at(canvas_rect);
        let aspect = if aspect.is_finite() && aspect > 0.0 {
            aspect
        } else {
            16.0 / 9.0
        };
        let mut video_w = canvas_rect.width();
        let mut video_h = video_w / aspect;
        if video_h > canvas_rect.height() {
            video_h = canvas_rect.height();
            video_w = video_h * aspect;
        }
        let video_rect = Rect::from_center_size(canvas_rect.center(), vec2(video_w, video_h));
        let corners: u8 = if fullscreen { 0 } else { 10 };
        painter.rect_filled(video_rect, CornerRadius::same(corners), Color32::BLACK);

        let canvas_resp = ui
            .interact(video_rect, ui.id().with("video-canvas"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if canvas_resp.clicked() {
            toggle_play = true;
        }

        match &texture {
            Some(texture) => {
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                painter.image(texture.id(), video_rect, uv, Color32::WHITE);
            }
            None => {
                if let Some(err) = &error {
                    painter.text(
                        video_rect.center() - vec2(0.0, 12.0),
                        Align2::CENTER_CENTER,
                        "Não foi possível reproduzir o vídeo",
                        FontId::proportional(16.0),
                        theme::ERROR_RED,
                    );
                    painter.text(
                        video_rect.center() + vec2(0.0, 14.0),
                        Align2::CENTER_CENTER,
                        theme::truncate_chars(err, 90),
                        FontId::proportional(12.5),
                        theme::TEXT_MUTED,
                    );
                } else {
                    let time = ui.input(|i| i.time);
                    theme::paint_spinner(
                        &painter,
                        video_rect.center() - vec2(0.0, 10.0),
                        18.0,
                        time,
                        theme::ACCENT,
                    );
                    painter.text(
                        video_rect.center() + vec2(0.0, 24.0),
                        Align2::CENTER_CENTER,
                        "Carregando vídeo…",
                        FontId::proportional(13.5),
                        theme::TEXT_MUTED,
                    );
                    ctx.request_repaint_after(std::time::Duration::from_millis(60));
                }
            }
        }

        if eof {
            let overlay = Rect::from_min_max(video_rect.min, video_rect.max);
            painter.rect_filled(
                overlay,
                CornerRadius::same(corners),
                Color32::from_black_alpha(150),
            );
            let size = 72.0;
            let btn_rect =
                Rect::from_center_size(video_rect.center() + vec2(0.0, -10.0), vec2(size, size));
            if theme::circle_icon_button(
                ui,
                btn_rect,
                "replay-overlay",
                CircleIcon::Replay,
                theme::ACCENT,
                theme::ACCENT_HOVER,
            )
            .clicked()
            {
                replay = true;
            }
            painter.text(
                video_rect.center() + vec2(0.0, 48.0),
                Align2::CENTER_CENTER,
                "Fim do vídeo. Clique para assistir novamente.",
                FontId::proportional(13.0),
                theme::TEXT,
            );
        }

        // -----------------------------------------------------------------
        // Controls: seek bar + transport row. In fullscreen they are drawn as
        // a fading overlay on top of the video; otherwise below the canvas.
        // -----------------------------------------------------------------
        let mut draw_controls = |ui: &mut Ui| {
            ui.horizontal(|ui| {
                let label_w = 56.0;
                let preview_time = self.seek_preview.map(|(secs, _)| secs);
                let shown_time = preview_time.unwrap_or(position);
                ui.allocate_ui_with_layout(
                    vec2(label_w, 22.0),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        ui.label(
                            RichText::new(format_time_secs(shown_time))
                                .font(FontId::monospace(12.5))
                                .color(theme::TEXT),
                        );
                    },
                );
                let bar_w = (ui.available_width() - label_w - 12.0).max(80.0);
                let (bar_rect, resp) =
                    ui.allocate_exact_size(vec2(bar_w, 22.0), Sense::click_and_drag());
                let base_fraction = if duration > 0.0 {
                    (position / duration).clamp(0.0, 1.0) as f32
                } else {
                    0.0
                };
                let mut fraction = self.seek_preview.map(|(_, f)| f).unwrap_or(base_fraction);
                if let Some(pos) = resp.interact_pointer_pos() {
                    if resp.is_pointer_button_down_on() || resp.dragged() || resp.clicked() {
                        let f = ((pos.x - bar_rect.left()) / bar_rect.width()).clamp(0.0, 1.0);
                        self.seek_preview = Some((duration * f as f64, f));
                        fraction = f;
                    }
                }
                let hovered = resp.hovered() || resp.dragged();
                let track_h = if hovered { 6.0 } else { 4.0 };
                let track =
                    Rect::from_center_size(bar_rect.center(), vec2(bar_rect.width(), track_h));
                let p = ui.painter();
                p.rect_filled(track, CornerRadius::same(3), theme::SURFACE_3);
                if resp.hovered() {
                    if let Some(pos) = resp.hover_pos() {
                        let f = ((pos.x - bar_rect.left()) / bar_rect.width()).clamp(0.0, 1.0);
                        let ghost =
                            Rect::from_min_size(track.min, vec2(track.width() * f, track.height()));
                        p.rect_filled(ghost, CornerRadius::same(3), Color32::from_white_alpha(70));
                    }
                }
                if duration > 0.0 || self.seek_preview.is_some() {
                    let fill = Rect::from_min_size(
                        track.min,
                        vec2(track.width() * fraction, track.height()),
                    );
                    p.rect_filled(fill, CornerRadius::same(3), theme::ACCENT);
                    let knob_x = track.left() + track.width() * fraction;
                    let knob_r = if hovered { 7.0 } else { 5.0 };
                    p.circle_filled(pos2(knob_x, track.center().y), knob_r, theme::ACCENT);
                }
                let released = resp.drag_stopped() || resp.clicked();
                if released {
                    if let Some((target, _)) = self.seek_preview.take() {
                        seek_apply = Some(target);
                    }
                } else if self.seek_preview.is_some() && !resp.is_pointer_button_down_on() {
                    // Pointer released outside the bar.
                    if let Some((target, _)) = self.seek_preview.take() {
                        seek_apply = Some(target);
                    }
                }
                ui.label(
                    RichText::new(format_time_secs(duration))
                        .font(FontId::monospace(12.5))
                        .color(theme::TEXT_MUTED),
                );
            });

            ui.add_space(2.0);

            // -----------------------------------------------------------------
            // Controls: play/pause, mute, volume, shortcuts hint
            // -----------------------------------------------------------------
            ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let icon = if eof {
                CircleIcon::Replay
            } else if paused {
                CircleIcon::Play
            } else {
                CircleIcon::Pause
            };
            let (play_rect, _) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::hover());
            if theme::circle_icon_button(
                ui,
                play_rect,
                "play-toggle",
                icon,
                theme::ACCENT,
                theme::ACCENT_HOVER,
            )
            .clicked()
            {
                if eof {
                    replay = true;
                } else {
                    toggle_play = true;
                }
            }

            // Mute button (painted custom).
            let (mute_rect, _) = ui.allocate_exact_size(vec2(38.0, 38.0), Sense::hover());
            let mute_resp = ui
                .interact(mute_rect, ui.id().with("mute-toggle"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            {
                let p = ui.painter();
                if mute_resp.hovered() || mute_resp.is_pointer_button_down_on() {
                    p.rect_filled(mute_rect, CornerRadius::same(19), theme::SURFACE_2);
                }
                let color = if self.muted {
                    theme::TEXT_MUTED
                } else {
                    theme::TEXT
                };
                theme::paint_speaker(
                    p,
                    mute_rect.center() + vec2(-2.0, 0.0),
                    20.0,
                    color,
                    self.muted,
                );
            }
            if mute_resp.clicked() {
                toggle_mute = true;
            }

            ui.scope(|ui| {
                ui.spacing_mut().slider_width = 112.0;
                let resp = ui.add(
                    egui::Slider::new(&mut self.volume, 0.0..=100.0)
                        .show_value(false)
                        .trailing_fill(true),
                );
                if resp.changed() {
                    volume_changed = true;
                }
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let fs_label = if fullscreen {
                    "Sair da tela cheia"
                } else {
                    "Tela cheia"
                };
                if theme::pill(ui, fs_label, ButtonKind::Secondary).clicked() {
                    toggle_fullscreen = true;
                }
                ui.add_space(4.0);
                let hint = if fullscreen {
                    "Espaço: pausar/retomar  •  Setas: +/- 5s  •  M: mudo  •  Esc: sair da tela cheia"
                } else {
                    "Espaço: pausar/retomar  •  Setas: +/- 5s  •  M: mudo  •  F: tela cheia  •  Esc: voltar"
                };
                let hint_chars = ((ui.available_width() - 8.0) / 6.4).floor().max(0.0) as usize;
                if hint_chars >= hint.chars().count() {
                    ui.label(theme::muted(hint));
                } else if hint_chars >= 12 {
                    ui.label(theme::muted("Espaço: pausar"));
                }
            });
        });
        };

        if fullscreen {
            if controls_alpha > 0.0 {
                let bar_rect = Rect::from_min_max(
                    pos2(panel_rect.left(), panel_rect.bottom() - 92.0),
                    pos2(panel_rect.right(), panel_rect.bottom()),
                );
                // Fundo translúcido que acompanha o fade dos controles.
                ui.painter().rect_filled(
                    bar_rect,
                    0,
                    Color32::from_black_alpha((150.0 * controls_alpha).round() as u8),
                );
                // Cliques na barra (mesmo em áreas vazias) não chegam ao canvas.
                ui.interact(
                    bar_rect,
                    ui.id().with("fullscreen-controls-overlay"),
                    Sense::click(),
                );
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(bar_rect.shrink2(vec2(12.0, 10.0)))
                        .layout(Layout::top_down(Align::LEFT)),
                    |ui| {
                        ui.set_opacity(controls_alpha);
                        draw_controls(ui);
                    },
                );
            }
        } else {
            ui.add_space(8.0);
            draw_controls(ui);
        }

        // -----------------------------------------------------------------
        // Apply deferred actions
        // -----------------------------------------------------------------
        if back {
            self.close_player();
            return;
        }
        if toggle_fullscreen {
            self.set_fullscreen(!fullscreen);
        }
        if toggle_mute {
            self.muted = !self.muted;
            let muted = self.muted;
            if let Some(player) = self.player.as_mut() {
                player.set_muted(muted);
            }
        }
        if volume_changed {
            let volume = self.volume;
            if let Some(player) = self.player.as_mut() {
                player.set_volume(volume);
            }
        }
        if replay {
            if let Some(player) = self.player.as_mut() {
                player.replay();
            }
        } else if toggle_play {
            if let Some(player) = self.player.as_mut() {
                player.toggle_play();
            }
        }
        if let Some(target) = seek_apply {
            if let Some(player) = self.player.as_mut() {
                player.seek_absolute(target);
            }
        }
    }

    /// Applies player keyboard shortcuts immediately.
    fn handle_player_keys(&mut self, space: bool, left: bool, right: bool, mute_key: bool) {
        if mute_key {
            self.muted = !self.muted;
            let muted = self.muted;
            if let Some(player) = self.player.as_mut() {
                player.set_muted(muted);
            }
        }
        if left || right {
            let delta = if left { -5.0 } else { 5.0 };
            if let Some(player) = self.player.as_mut() {
                player.seek_relative(delta);
            }
        }
        if space {
            if let Some(player) = self.player.as_mut() {
                if player.eof_reached() {
                    player.replay();
                } else {
                    player.toggle_play();
                }
            }
        }
    }
}
