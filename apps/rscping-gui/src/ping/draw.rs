//! 连续 Ping 窗口绘制。

use super::{PingKind, PingRecord, PingWindow, LOG_ROWS, PING_WIN_H, PING_WIN_W, SPEEDS};
use eframe::egui;
use egui::{Align2, Color32, FontId, Rect, Sense, Vec2};

const BUCKET_LABELS: [&str; 6] = ["<20", "20-50", "50-100", "100-150", "150+", "超时"];
const BUCKET_COLORS: [Color32; 6] = [
    Color32::from_rgb(31, 214, 127),
    Color32::from_rgb(31, 214, 127),
    Color32::from_rgb(242, 185, 59),
    Color32::from_rgb(138, 114, 240),
    Color32::from_rgb(138, 114, 240),
    Color32::from_rgb(49, 65, 79),
];

const C_FAST: Color32 = Color32::from_rgb(31, 214, 127);
const C_MED: Color32 = Color32::from_rgb(242, 185, 59);
const C_SLOW: Color32 = Color32::from_rgb(138, 114, 240);
const C_TIMEOUT: Color32 = Color32::from_rgb(27, 37, 49);
const C_TIMEOUT_FG: Color32 = Color32::from_rgb(107, 124, 144);

impl PingWindow {
    pub(crate) fn draw(&mut self, ui: &mut egui::Ui) {
        // 窗口尺寸由 ViewportBuilder 设置；此处保留常量引用以避免尺寸漂移。
        let _ = (PING_WIN_W, PING_WIN_H);

        ui.vertical(|ui| {
            self.draw_header(ui);
            ui.separator();

            if self.stopped {
                self.draw_overview(ui);
            } else {
                self.draw_live(ui);
            }
        });

        if self.running {
            ui.ctx().request_repaint();
        }
    }

    fn draw_header(&mut self, ui: &mut egui::Ui) {
        let ip = self.addr.to_string();
        let running = self.running;
        let stopped = self.stopped;
        let min = self.min_text();
        let avg = self.avg_text();
        let max = self.max_text();
        let loss = self.loss_text();
        let notice = self.notice.clone();

        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("连续 Ping").strong());
            ui.monospace(&ip);

            for (ms, label) in SPEEDS {
                if ui.selectable_value(&mut self.speed_ms, ms, label).clicked() {
                    self.set_speed(ms);
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("重置").clicked() {
                    self.reset();
                }
                if ui.add_enabled(!stopped, egui::Button::new("停止 Ping")).clicked() {
                    self.stop();
                }
                if ui.button("复制命令").clicked() {
                    ui.copy_text(format!("ping -t {ip}"));
                }
            });
        });

        ui.horizontal(|ui| {
            ui.monospace(format!("min {}", min));
            ui.separator();
            ui.monospace(format!("avg {}", avg));
            ui.separator();
            ui.monospace(format!("max {}", max));
            ui.separator();
            ui.monospace(format!("loss {}", loss));
            ui.separator();
            ui.monospace(if running { "运行中" } else { "已停止" });
            if let Some(n) = &notice {
                ui.separator();
                ui.colored_label(Color32::from_rgb(159, 179, 200), n);
            }
        });
    }

    fn draw_live(&mut self, ui: &mut egui::Ui) {
        let ip = self.addr.to_string();
        let last = self.addr.octets()[3].to_string();
        let kind = self
            .records
            .back()
            .map(|r| r.kind)
            .unwrap_or(PingKind::Timeout);
        let min = self.min_text();
        let avg = self.avg_text();
        let max = self.max_text();
        let loss = self.loss_text();
        let rows: Vec<PingRecord> = self.records.iter().rev().take(LOG_ROWS).cloned().collect();

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(160.0), Sense::hover());
                let (bg, fg) = colors_for(kind);
                let painter = ui.painter();
                painter.rect_filled(rect, 22.0, bg);
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    last,
                    FontId::monospace(64.0),
                    fg,
                );
                ui.monospace(&ip);

                ui.horizontal(|ui| {
                    ui.monospace(format!("min {}", min));
                    ui.monospace(format!("avg {}", avg));
                });
                ui.horizontal(|ui| {
                    ui.monospace(format!("max {}", max));
                    ui.monospace(format!("loss {}", loss));
                });
                ui.monospace(format!("超时 {}", self.timeout_total));
                ui.label("TTL 列显示 —：后端不提供 TTL");
            });

            ui.separator();

            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.monospace("序号");
                    ui.monospace("时间");
                    ui.monospace("延迟 / 状态");
                    ui.monospace("TTL");
                });
                ui.separator();

                egui::ScrollArea::vertical().show(ui, |ui| {
                    for r in rows {
                        let text = match r.rtt_ms {
                            Some(ms) => format!("{} ms", ms),
                            None => "超时".into(),
                        };
                        let ttl = r.ttl.map(|v| format!("TTL={}", v)).unwrap_or_else(|| "—".into());
                        let color = color_for(r.kind);
                        ui.horizontal(|ui| {
                            ui.monospace(format!("#{:03}", r.seq));
                            ui.monospace(r.stamp);
                            ui.colored_label(color, text);
                            ui.monospace(ttl);
                        });
                    }
                });
            });
        });
    }

    fn draw_overview(&mut self, ui: &mut egui::Ui) {
        let sent = self.sent_total;
        let recv = self.recv_total;
        let timeout = self.timeout_total;
        let loss = self.loss_text();
        let min = self.min_text();
        let avg = self.avg_text();
        let max = self.max_text();
        let counts = self.bucket_counts;
        let points: Vec<Option<u64>> = self
            .records
            .iter()
            .rev()
            .take(100)
            .rev()
            .map(|r| r.rtt_ms)
            .collect();

        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("总览").strong());
            ui.monospace(self.addr.to_string());

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("重置").clicked() {
                    self.reset();
                }
                if ui.button("继续 Ping").clicked() {
                    self.resume();
                }
                if ui.button("导出 JSON").clicked() {
                    self.export_json();
                }
                if ui.button("导出 CSV").clicked() {
                    self.export_csv();
                }
            });
        });

        ui.horizontal(|ui| {
            ui.monospace(format!("发送 {}", sent));
            ui.separator();
            ui.monospace(format!("成功 {}", recv));
            ui.separator();
            ui.monospace(format!("超时 {}", timeout));
            ui.separator();
            ui.monospace(format!("丢包率 {}", loss));
            ui.separator();
            ui.monospace(format!("最小 {}", min));
            ui.separator();
            ui.monospace(format!("平均 {}", avg));
            ui.separator();
            ui.monospace(format!("最大 {}", max));
        });

        ui.label("TTL 列显示 —：后端不提供 TTL");
        ui.separator();

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label("延迟分布");
                let max_count = counts.iter().copied().max().unwrap_or(1).max(1) as f32;
                for (i, count) in counts.iter().enumerate() {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(180.0, 18.0), Sense::hover());
                    let w = (*count as f32 / max_count) * rect.width();
                    let bar = Rect::from_min_size(
                        rect.min,
                        Vec2::new(w.max(2.0), rect.height()),
                    );
                    ui.painter().rect_filled(bar, 3.0, BUCKET_COLORS[i]);
                    ui.monospace(format!("{} {}", BUCKET_LABELS[i], count));
                }
            });

            ui.separator();

            ui.vertical(|ui| {
                ui.label("延迟走势（最近 100 次）");
                let (rect, _) = ui.allocate_exact_size(Vec2::new(420.0, 112.0), Sense::hover());
                draw_spark(ui.painter(), rect, &points);
            });
        });

        if let Some(n) = &self.notice {
            ui.separator();
            ui.colored_label(Color32::from_rgb(159, 179, 200), n);
        }
    }
}

fn draw_spark(painter: &egui::Painter, rect: Rect, points: &[Option<u64>]) {
    let Some(min) = points.iter().flatten().copied().min() else {
        return;
    };
    let mut max = points.iter().flatten().copied().max().unwrap_or(min);
    if min == max {
        max = min + 1;
    }
    let n = points.len();
    if n == 0 {
        return;
    }

    let mut prev: Option<egui::Pos2> = None;
    for (i, p) in points.iter().enumerate() {
        let x = if n > 1 {
            rect.min.x + (i as f32 / (n - 1) as f32) * rect.width()
        } else {
            rect.center().x
        };
        let Some(ms) = p else {
            prev = None;
            painter.circle_filled(
                egui::Pos2::new(x, rect.max.y - 4.0),
                2.0,
                Color32::from_rgb(107, 124, 144),
            );
            continue;
        };
        let y = rect.min.y + (1.0 - (*ms - min) as f32 / (max - min) as f32) * rect.height();
        let pos = egui::Pos2::new(x, y);
        if let Some(p0) = prev {
            painter.line_segment([p0, pos], (1.5, C_FAST));
        }
        prev = Some(pos);
    }
}

fn color_for(kind: PingKind) -> Color32 {
    match kind {
        PingKind::Fast => C_FAST,
        PingKind::Medium => C_MED,
        PingKind::Slow => C_SLOW,
        PingKind::Timeout => C_TIMEOUT_FG,
    }
}

fn colors_for(kind: PingKind) -> (Color32, Color32) {
    match kind {
        PingKind::Fast => (C_FAST, Color32::from_rgb(4, 23, 13)),
        PingKind::Medium => (C_MED, Color32::from_rgb(28, 20, 0)),
        PingKind::Slow => (C_SLOW, Color32::from_rgb(11, 7, 32)),
        PingKind::Timeout => (C_TIMEOUT, C_TIMEOUT_FG),
    }
}