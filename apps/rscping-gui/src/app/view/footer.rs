//! 底部状态栏与延迟图例。

use super::super::{App, theme};
use super::{FOOTER_H, kv};
use crate::config::ProbeMode;
use eframe::egui;
use egui::{Align, Align2, Color32, FontId, Layout, Pos2, Rect, Sense, Stroke, Vec2};
use rscping_core::TierRules;

impl App {
    // ---------- 底部状态栏 ----------
    pub(in crate::app) fn draw_footer(&mut self, ui: &mut egui::Ui) {
        let rules = self.rules();
        let mode = self.mode;
        let width = ui.available_width();
        ui.allocate_ui_with_layout(
            Vec2::new(width, FOOTER_H),
            Layout::left_to_right(Align::Center),
            |ui| {
                let full = ui.max_rect();
                ui.painter().rect_filled(full, 0.0, theme::c_input());
                ui.painter().line_segment(
                    [full.left_top(), full.right_top()],
                    Stroke::new(1.0, theme::c_line()),
                );

                ui.add_space(10.0);
                let net = if self.prefix_valid {
                    format!("{}.0/24", self.base_string())
                } else {
                    "无效网段".to_string()
                };
                kv(ui, "网段", &net, theme::c_text());
                ui.add_space(10.0);
                kv(ui, "在线", &self.alive.to_string(), theme::c_text());
                ui.add_space(10.0);
                let dur = match (self.started_at, self.finished_at) {
                    (Some(s), Some(f)) => f.duration_since(s),
                    (Some(s), None) => s.elapsed(),
                    _ => std::time::Duration::ZERO,
                };
                kv(ui, "用时", &format!("{:.2}s", dur.as_secs_f64()), theme::c_text());

                if self.has_results() {
                    ui.add_space(8.0);
                    if ui
                        .add(egui::Button::new(egui::RichText::new("CSV").font(FontId::monospace(9.0))))
                        .on_hover_text("导出主页扫描结果 CSV")
                        .clicked()
                    {
                        let ctx = ui.ctx().clone();
                        self.export_home(&ctx, false);
                    }
                    ui.add_space(2.0);
                    if ui
                        .add(egui::Button::new(egui::RichText::new("JSON").font(FontId::monospace(9.0))))
                        .on_hover_text("导出主页扫描结果 JSON")
                        .clicked()
                    {
                        let ctx = ui.ctx().clone();
                        self.export_home(&ctx, true);
                    }
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(10.0);
                    // 固定图例宽度（取有线/无线两套规则文案的最大宽度），切换模式时图标不位移。
                    let wired_w = legend_widths(ui, self.thresholds.for_mode(ProbeMode::Wired));
                    let wifi_w = legend_widths(ui, self.thresholds.for_mode(ProbeMode::Wifi));
                    let max_w = [
                        wired_w[0].max(wifi_w[0]),
                        wired_w[1].max(wifi_w[1]),
                        wired_w[2].max(wifi_w[2]),
                        wired_w[3].max(wifi_w[3]),
                    ];
                    draw_legend(ui, rules, &max_w);
                    ui.add_space(10.0);
                    if theme::draw_mode_icon(ui, false, mode == ProbeMode::Wifi, "无线模式（WiFi）").clicked() {
                        self.toggle_mode(ProbeMode::Wifi);
                    }
                    ui.add_space(4.0);
                    if theme::draw_mode_icon(ui, true, mode == ProbeMode::Wired, "有线模式（RJ45）").clicked() {
                        self.toggle_mode(ProbeMode::Wired);
                    }
                });
            },
        );
    }
}

fn legend_labels(rules: TierRules) -> [String; 4] {
    [
        format!("<{}", rules.fast_max_ms()),
        format!("{}-{}", rules.fast_max_ms(), rules.medium_max_ms()),
        format!(">{}", rules.medium_max_ms()),
        "无响应".to_string(),
    ]
}

fn legend_widths(ui: &egui::Ui, rules: TierRules) -> [f32; 4] {
    let font = FontId::monospace(10.0);
    let labels = legend_labels(rules);
    let mut out = [0.0_f32; 4];
    for (i, t) in labels.iter().enumerate() {
        out[i] = ui
            .painter()
            .layout_no_wrap(t.clone(), font.clone(), Color32::WHITE)
            .size()
            .x;
    }
    out
}

fn draw_legend(ui: &mut egui::Ui, rules: TierRules, slot_widths: &[f32; 4]) {
    let p = theme::palette();
    let labels = legend_labels(rules);
    let swatches = [p[0], p[1], p[2], theme::c_legend_nore()];
    let font = FontId::monospace(10.0);
    let pad = 10.0;
    let sw = 9.0;
    let gap_in = 4.0;
    let gap = 9.0;
    let mut total = pad * 2.0 + sw + gap_in + slot_widths[0];
    for w in &slot_widths[1..] {
        total += gap + sw + gap_in + *w;
    }
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total, 22.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 11.0, theme::c_win());
    painter.rect_stroke(
        rect,
        11.0,
        Stroke::new(1.0, theme::c_line()),
        egui::StrokeKind::Inside,
    );
    let mut x = rect.min.x + pad;
    for (i, label) in labels.iter().enumerate() {
        let sw_rect = Rect::from_min_size(
            Pos2::new(x, rect.center().y - sw * 0.5),
            Vec2::splat(sw),
        );
        painter.rect_filled(sw_rect, 2.0, swatches[i]);
        painter.text(
            Pos2::new(x + sw + gap_in, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font.clone(),
            theme::c_text_soft2(),
        );
        x += sw + gap_in + slot_widths[i] + gap;
    }
}
