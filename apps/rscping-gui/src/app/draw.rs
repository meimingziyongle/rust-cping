//! 界面绘制实现。

use super::theme;
use super::{App, Highlight, Spark};
use crate::config::ProbeMode;
use crate::{CELL, COLS, GAP, HOSTS, ROWS, SPARK_CAP, SPARK_LIFE};
use eframe::egui;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Vec2};
use rscping_core::TierRules;
use std::time::Instant;

/// 为一次悬停生成 8 个粒子，并限制粒子总量。
fn spawn_sparks(sparks: &mut Vec<Spark>, center: Pos2, color: Color32) {
    if sparks.len() + 8 > SPARK_CAP {
        return;
    }
    let now = Instant::now();
    for i in 0..8 {
        let angle = (i as f32 / 8.0) * std::f32::consts::TAU;
        let dist = 16.0 + (i as f32) * 2.0;
        sparks.push(Spark { born: now, angle, dist, color, center });
    }
}

impl App {
    // ---------- 顶部控制栏 ----------
    pub(super) fn draw_header(&mut self, ui: &mut egui::Ui) {
        let warn = self.config_warning.clone();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("rscping").strong().color(theme::C_TEXT));
            ui.label(egui::RichText::new("C网群PING").small().color(theme::C_DIM_TEXT));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("i").on_hover_text("关于 Rscping").clicked() {
                    self.show_about = true;
                }
                if ui
                    .add_enabled(self.scanning, egui::Button::new("停止"))
                    .clicked()
                {
                    self.stop_scan();
                }
                if ui
                    .add_enabled(!self.scanning, egui::Button::new("开始"))
                    .clicked()
                {
                    self.start_scan();
                }
                ui.add(
                    egui::DragValue::new(&mut self.concurrency)
                        .range(8..=128)
                        .speed(1),
                );
                ui.add(
                    egui::DragValue::new(&mut self.timeout_ms)
                        .range(100..=3000)
                        .speed(10),
                );
                let w = ui.available_width().min(96.0);
                if ui
                    .add(egui::TextEdit::singleline(&mut self.prefix).desired_width(w))
                    .changed()
                {
                    self.on_prefix_changed();
                }
                if !self.prefix_valid {
                    ui.colored_label(Color32::from_rgb(192, 57, 43), "!");
                }
                if let Some(w) = &warn {
                    ui.colored_label(Color32::from_rgb(248, 113, 113), w);
                }
            });
        });
    }

    // ---------- 格子 ----------
    pub(super) fn draw_cell(
        &mut self,
        ui: &mut egui::Ui,
        idx: usize,
        size: Vec2,
        hl: Highlight,
        rules: TierRules,
    ) {
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        if idx >= HOSTS {
            return;
        }
        let disabled = idx == 0 || idx == 255;
        let time = ui.input(|i| i.time);

        if response.double_clicked() {
            self.on_double_click(idx);
        }

        if disabled {
            response.on_hover_text("双击高亮异常IP");
            return;
        }

        let ip = format!("{}.{}", self.base_string(), idx);
        response.context_menu(|ui| {
            if ui.button("复制 IP").clicked() {
                ui.copy_text(ip.clone());
            }
            ui.separator();
            if ui.button("SSH (root)").clicked() {
                ui.copy_text(format!("ssh root@{ip}"));
            }
            if ui.button("远程桌面 (RDP)").clicked() {
                ui.copy_text(format!("mstsc /v:{ip}"));
            }
            if ui.button("Telnet").clicked() {
                ui.copy_text(format!("telnet {ip}"));
            }
            ui.separator();
            if ui.button("打开网页 (HTTP)").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(format!("http://{ip}")));
            }
            if ui.button("打开网页 (HTTPS)").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(format!("https://{ip}")));
            }
            ui.separator();
            if ui.button("连续 Ping (-t)").clicked() {
                self.open_ping(&ip);
            }
        });

        let group = self.group_of(idx);
        let (bg, fg) = theme::cell_colors(&self.cells[idx], group, hl, rules, time);
        let glow = theme::glow_of(&self.cells[idx], group, hl, rules);

        let hovered = response.hovered();
        let mut spawn = false;
        {
            let cell = &mut self.cells[idx];
            if hovered && !cell.was_hovered {
                cell.was_hovered = true;
                cell.scale.set_target(1.12);
                spawn = true;
            } else if !hovered && cell.was_hovered {
                cell.was_hovered = false;
                cell.scale.set_target(1.0);
            }
            if response.dragged() {
                let d = response.drag_delta();
                cell.dx += d.x;
                cell.dy += d.y;
                cell.dvx = d.x * 110.0;
                cell.dvy = d.y * 110.0;
                cell.dragging = true;
                cell.scale.set_target(1.12);
            } else if cell.dragging {
                cell.dragging = false;
                cell.scale.set_target(1.0);
            }
        }
        if spawn {
            spawn_sparks(&mut self.sparks, rect.center(), glow);
        }

        let cell = &self.cells[idx];
        let center = rect.center() + Vec2::new(cell.dx, cell.dy);
        let draw_rect = Rect::from_center_size(center, size * cell.scale.pos);

        let painter = ui.painter();
        painter.rect_filled(draw_rect, 5.0, bg);
        if hovered {
            painter.rect_stroke(draw_rect, 5.0, (1.0, glow), egui::StrokeKind::Outside);
        }
        let font_size = (size.x * 0.42).clamp(9.0, 11.0);
        painter.text(
            draw_rect.center(),
            Align2::CENTER_CENTER,
            idx.to_string(),
            FontId::monospace(font_size),
            fg,
        );
    }

    fn draw_sparks(&mut self, ui: &mut egui::Ui) {
        let now = Instant::now();
        self.sparks.retain(|s| now.duration_since(s.born) < SPARK_LIFE);
        let painter = ui.painter();
        for s in &self.sparks {
            let t = now.duration_since(s.born).as_secs_f32() / 0.7;
            let p = s.center + Vec2::new(s.angle.cos(), s.angle.sin()) * (s.dist * t);
            let r = (1.6 * (1.0 - t)).max(0.4);
            painter.circle_filled(p, r, s.color);
        }
    }

    pub(super) fn draw_matrix(&mut self, ui: &mut egui::Ui) {
        let by_w = (ui.available_width() - GAP * (COLS - 1) as f32) / COLS as f32;
        let by_h = (ui.available_height() - GAP * (ROWS - 1) as f32) / ROWS as f32;
        let w = by_w.min(by_h).floor().clamp(20.0, CELL);
        let size = Vec2::splat(w);
        let hl = self.hl;
        let rules = self.rules();

        ui.spacing_mut().item_spacing = Vec2::splat(GAP);
        for row in 0..ROWS {
            ui.horizontal(|ui| {
                for col in 0..COLS {
                    self.draw_cell(ui, row * COLS + col, size, hl, rules);
                }
            });
        }
        self.draw_sparks(ui);
    }

    // ---------- 底部状态栏 ----------
    pub(super) fn draw_footer(&mut self, ui: &mut egui::Ui) {
        let warn = self.config_warning.clone();
        let notice = self.status_notice.clone();
        let mode = self.mode;
        let hl = self.hl;
        let rules = self.rules();

        ui.horizontal(|ui| {
            ui.monospace(format!("网段 {}.0/24", self.base_string()));
            ui.separator();
            ui.monospace(format!("在线 {}", self.alive));
            ui.separator();
            let dur = match (self.started_at, self.finished_at) {
                (Some(s), Some(f)) => f.duration_since(s),
                (Some(s), None) => s.elapsed(),
                _ => std::time::Duration::ZERO,
            };
            if let Some(w) = &warn {
                ui.colored_label(Color32::from_rgb(248, 113, 113), w);
            } else {
                ui.monospace(format!("用时 {:.2}s", dur.as_secs_f64()));
            }
            if let Some(n) = &notice {
                ui.separator();
                ui.colored_label(Color32::from_rgb(159, 179, 200), n);
            }
            if hl != Highlight::None {
                ui.separator();
                ui.colored_label(Color32::from_rgb(31, 214, 127), hl.label());
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let p = theme::palette();
                let caps = [
                    (p[0], format!("<{}", rules.fast_max_ms())),
                    (p[1], format!("{}-{}", rules.fast_max_ms(), rules.medium_max_ms())),
                    (p[2], format!(">{}", rules.medium_max_ms())),
                    (Color32::from_rgb(74, 90, 108), "无响应".to_string()),
                ];
                for (c, label) in caps.iter().rev() {
                    ui.monospace(label);
                    let (r, _) = ui.allocate_exact_size(Vec2::new(9.0, 9.0), Sense::hover());
                    ui.painter().rect_filled(r, 2.0, *c);
                }

                let wired_on = mode == ProbeMode::Wired;
                let wifi_on = mode == ProbeMode::Wifi;
                if theme::draw_mode_icon(ui, false, wifi_on).clicked() {
                    self.mode = ProbeMode::Wifi;
                }
                if theme::draw_mode_icon(ui, true, wired_on).clicked() {
                    self.mode = ProbeMode::Wired;
                }
                if ui.button("JSON").clicked() {
                    self.export_scan_json();
                }
                if ui.button("CSV").clicked() {
                    self.export_scan_csv();
                }
            });
        });
    }
}