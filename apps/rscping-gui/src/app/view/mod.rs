//! 主页界面绘制：顶部控制栏、网格、表单、底栏、关于页与 toast。

mod about;
mod footer;
mod grid;
mod header;
mod table;

use super::{App, theme};
use eframe::egui;
use egui::{Align2, Color32, CornerRadius, FontId, Margin, Pos2, Sense, Stroke, Vec2};
use rscping_core::Tier;

/// 头部、网格区、底栏的高度：42 + 326 + 28 = 396，窗口 398。
const HEADER_H: f32 = 42.0;
const BOARD_H: f32 = 326.0;
const FOOTER_H: f32 = 28.0;

pub(super) fn tier_label(tier: Tier) -> &'static str {
    match tier {
        Tier::Fast => "fast",
        Tier::Medium => "medium",
        Tier::Slow => "slow",
        Tier::NoReply => "noreply",
        Tier::Suspect => "suspect",
    }
}

/// 通过系统命令解释器拉起外部程序或链接。
pub(super) fn spawn_external(label: &str, program: &str, args: &[String]) -> Result<(), String> {
    std::process::Command::new("cmd")
        .arg("/C")
        .arg("start")
        .arg("")
        .arg(program)
        .args(args)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("{}: {}", label, e))
}

impl App {
    // ---------- Toast ----------
    pub(in crate::app) fn draw_toast(&mut self, ctx: &egui::Context) {
        let Some(text) = self.notice_text() else {
            return;
        };
        let lines = toast_lines(&text);
        egui::Area::new(egui::Id::unique("rscping_toast"))
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -22.0))
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(theme::c_toast_bg())
                    .stroke(Stroke::new(1.0, theme::c_toast_border()))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(14, 8))
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            for (i, line) in lines.iter().enumerate() {
                                if i > 0 {
                                    ui.add_space(2.0);
                                }
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(line)
                                            .font(FontId::monospace(12.0))
                                            .color(theme::c_toast_text()),
                                    )
                                    .wrap_mode(egui::TextWrapMode::Extend),
                                );
                            }
                        });
                    });
            });
    }
}

/// 右键菜单项：整行可点，自绘 hover 高亮背景。
pub(super) fn menu_item(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect.shrink2(Vec2::new(2.0, 1.0)), 4.0, theme::c_menu_hover());
    }
    ui.painter().text(
        Pos2::new(rect.min.x + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.0),
        theme::c_text(),
    );
    response
}

/// 提示文本：不自动换行；过长时按 `\n` 或 `；` 拆成两段居中展示。
fn toast_lines(text: &str) -> Vec<String> {
    if text.contains('\n') {
        return text
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
    }
    if text.chars().count() > 42
        && let Some(idx) = text.find('；')
    {
        let (a, b) = text.split_at(idx);
        let rest = b.trim_start_matches('；').trim();
        if !a.trim().is_empty() && !rest.is_empty() {
            return vec![a.trim().to_string(), rest.to_string()];
        }
    }
    vec![text.to_string()]
}

fn link_label(ui: &mut egui::Ui, text: &str, font: FontId) -> egui::Response {
    ui.add(
        egui::Label::new(
            egui::RichText::new(text)
                .font(font)
                .color(theme::c_wire())
                .underline(),
        )
        .sense(Sense::click()),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn kv(ui: &mut egui::Ui, key: &str, value: &str, value_color: Color32) {
    ui.label(
        egui::RichText::new(key)
            .font(FontId::monospace(10.0))
            .color(theme::c_dim()),
    );
    ui.add_space(3.0);
    ui.label(
        egui::RichText::new(value)
            .font(FontId::monospace(10.0))
            .strong()
            .color(value_color),
    );
}
