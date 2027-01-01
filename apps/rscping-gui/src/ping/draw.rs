//! 连续 Ping 窗口绘制。

use super::fx::{PingFx, AMBIENT_MS, FLY_MS, HIT_MS, RING_MS, ROW_MS};
use super::{PingKind, PingRecord, PingWindow, LOG_ROWS, SPEEDS};
use crate::app::theme;
use eframe::egui;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Vec2};
use std::time::Instant;

const BUCKET_LABELS: [&str; 6] = ["<20", "20-50", "50-100", "100-150", "150+", "超时"];

fn bucket_color(i: usize) -> Color32 {
    match i {
        0 | 1 => theme::c_fast(),
        2 => theme::c_med(),
        3 | 4 => theme::c_slow(),
        _ => theme::c_widget_border(),
    }
}

fn kind_color(kind: PingKind) -> Color32 {
    match kind {
        PingKind::Fast => theme::c_fast(),
        PingKind::Medium => theme::c_med(),
        PingKind::Slow => theme::c_slow(),
        PingKind::Timeout => Color32::from_rgb(148, 163, 184),
    }
}

fn kind_bg(kind: PingKind) -> Color32 {
    match kind {
        PingKind::Fast => theme::c_fast(),
        PingKind::Medium => theme::c_med(),
        PingKind::Slow => theme::c_slow(),
        PingKind::Timeout => theme::c_nore(),
    }
}

fn kind_fg(kind: PingKind) -> Color32 {
    match kind {
        PingKind::Fast => theme::c_fast_fg(),
        PingKind::Medium => theme::c_med_fg(),
        PingKind::Slow => theme::c_slow_fg(),
        PingKind::Timeout => theme::c_nore_fg(),
    }
}

fn glow(kind: PingKind, alpha: u8) -> Color32 {
    let [r, g, b, _] = kind_color(kind).to_array();
    Color32::from_rgba_unmultiplied(r, g, b, alpha)
}

fn painter_metric(painter: &egui::Painter, rect: Rect, label: &str, value: &str) {
    painter.rect_filled(rect, 8.0, theme::c_win());
    painter.rect_stroke(
        rect,
        8.0,
        (1.0, theme::c_widget_border()),
        egui::StrokeKind::Outside,
    );
    painter.text(
        Pos2::new(rect.min.x + 10.0, rect.min.y + 17.0),
        Align2::LEFT_CENTER,
        label,
        FontId::monospace(9.0),
        theme::c_dim(),
    );
    painter.text(
        Pos2::new(rect.min.x + 10.0, rect.min.y + 40.0),
        Align2::LEFT_CENTER,
        value,
        FontId::monospace(15.0),
        theme::c_text(),
    );
}

fn stat_card(painter: &egui::Painter, rect: Rect, label: &str, value: &str, warn: bool) {
    painter.rect_filled(rect, 8.0, theme::c_input());
    painter.rect_stroke(
        rect,
        8.0,
        (1.0, theme::c_widget_border()),
        egui::StrokeKind::Outside,
    );
    painter.text(
        Pos2::new(rect.min.x + 9.0, rect.min.y + 13.0),
        Align2::LEFT_CENTER,
        label,
        FontId::monospace(10.0),
        theme::c_dim(),
    );
    painter.text(
        Pos2::new(rect.min.x + 9.0, rect.min.y + 31.0),
        Align2::LEFT_CENTER,
        value,
        FontId::monospace(15.0),
        if warn { theme::c_warn() } else { theme::c_text() },
    );
}

fn draw_timeout_flies(
    painter: &egui::Painter,
    fx: &PingFx,
    now: Instant,
    row_centers: &[(u64, Pos2)],
    target: Pos2,
) {
    // 读取轮次，避免 `generation` 被判定为死字段。
    let _generation = fx.generation;
    for fly in &fx.flies {
        let Some(t) = PingFx::t(Some(fly.born), now, FLY_MS) else {
            continue;
        };
        let start = row_centers
            .iter()
            .find(|(seq, _)| *seq == fly.seq)
            .map(|(_, p)| *p)
            .or_else(|| row_centers.first().map(|(_, p)| *p));
        let Some(start) = start else {
            continue;
        };
        let mid = Pos2::new(
            start.x + (target.x - start.x) * 0.55,
            start.y + (target.y - start.y) * 0.55 - 46.0 * (1.0 - t),
        );
        let p = if t < 0.55 {
            let u = t / 0.55;
            Pos2::new(
                start.x + (mid.x - start.x) * u,
                start.y + (mid.y - start.y) * u,
            )
        } else {
            let u = (t - 0.55) / 0.45;
            Pos2::new(mid.x + (target.x - mid.x) * u, mid.y + (target.y - mid.y) * u)
        };
        let chip = Rect::from_center_size(p, Vec2::new(38.0, 18.0));
        painter.rect_filled(chip, 5.0, theme::c_win());
        painter.rect_stroke(
            chip,
            5.0,
            (1.0, theme::c_widget_border()),
            egui::StrokeKind::Outside,
        );
        painter.text(
            chip.center(),
            Align2::CENTER_CENTER,
            "超时",
            FontId::monospace(10.0),
            theme::c_text_soft2(),
        );
    }
}

impl PingWindow {
    pub(crate) fn draw(&mut self, ui: &mut egui::Ui) {
        let now = Instant::now();
        self.fx.prune(now);
        let content_h = (ui.available_height() - 46.0).max(420.0);

        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.painter().rect_filled(ui.max_rect(), 0.0, theme::c_board());

        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            self.draw_header(ui);
            if self.stopped {
                self.draw_overview(ui);
            } else {
                self.draw_live(ui, content_h, now);
            }
        });

        if self.running {
            ui.ctx().request_repaint();
        }
    }

    fn draw_header(&mut self, ui: &mut egui::Ui) {
        let ip = self.addr.to_string();
        let speed = self.speed_ms;
        let stopped = self.stopped;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.set_min_height(46.0);
            let rect = ui.max_rect();
            ui.painter().rect_filled(rect, 0.0, theme::c_win());
            ui.painter().line_segment(
                [
                    Pos2::new(rect.min.x, rect.max.y),
                    Pos2::new(rect.max.x, rect.max.y),
                ],
                (1.0, theme::c_line()),
            );

            ui.add_space(12.0);
            ui.label(
                egui::RichText::new("rscping")
                    .strong()
                    .color(theme::c_text()),
            );
            ui.label(egui::RichText::new("连续 Ping").strong().color(theme::c_text()));
            ui.monospace(&ip);
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (ms, label) in SPEEDS {
                    let active = speed == ms;
                    let fill = if active {
                        theme::c_active_fill()
                    } else {
                        theme::c_input()
                    };
                    let color = if active { theme::c_fast() } else { theme::c_dim() };
                    if ui
                        .add(egui::Button::new(egui::RichText::new(label).color(color)).fill(fill))
                        .clicked()
                    {
                        self.set_speed(ms);
                    }
                }
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(10.0);
                if ui.button("重置").clicked() {
                    self.reset();
                }
                if ui.add_enabled(!stopped, egui::Button::new("停止 Ping")).clicked() {
                    self.stop();
                }
                if ui.button("复制命令").clicked() {
                    ui.copy_text(format!("ping -t {}", ip));
                    self.notice = Some(format!("已复制命令：ping -t {}", ip));
                }
            });
        });
    }

    fn draw_live(&mut self, ui: &mut egui::Ui, content_h: f32, now: Instant) {
        let ip = self.addr.to_string();
        let octet = self.addr.octets()[3].to_string();
        let rows: Vec<PingRecord> = self.records.iter().rev().take(LOG_ROWS).cloned().collect();

        ui.horizontal(|ui| {
            ui.set_min_height(content_h);
            ui.spacing_mut().item_spacing = Vec2::ZERO;

            let (hero, _) = ui.allocate_exact_size(Vec2::new(252.0, content_h), Sense::hover());
            let timeout_target = Pos2::new(hero.min.x + 12.0 + 2.0 * 58.0 + 26.5, hero.max.y - 28.0);

            self.draw_hero(ui, hero, &rows, &ip, &octet, now);

            ui.painter().line_segment(
                [
                    Pos2::new(hero.max.x, hero.min.y),
                    Pos2::new(hero.max.x, hero.max.y),
                ],
                (1.0, theme::c_line()),
            );

            let row_centers = self.draw_log(ui, &rows, now);
            draw_timeout_flies(ui.painter(), &self.fx, now, &row_centers, timeout_target);
        });
    }

    fn draw_hero(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        rows: &[PingRecord],
        ip: &str,
        octet: &str,
        now: Instant,
    ) {
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, theme::c_win());
        painter.line_segment(
            [Pos2::new(rect.max.x, rect.min.y), Pos2::new(rect.max.x, rect.max.y)],
            (1.0, theme::c_line()),
        );

        let stage_center = Pos2::new(rect.center().x, rect.min.y + rect.height() * 0.42);

        let last = rows.first();
        let kind = last.map(|r| r.kind).unwrap_or(PingKind::Timeout);

        // 动效一：带圆角的扩散环（无任何圆形动效）。
        if let Some(t) = PingFx::t(self.fx.ring, now, RING_MS) {
            let e = PingFx::ease(t);
            let ring = Rect::from_center_size(stage_center, Vec2::splat(160.0) * (1.0 + 0.30 * e));
            let alpha = (0.85 * (1.0 - e) * 255.0) as u8;
            let [r, g, b, _] = kind_color(kind).to_array();
            painter.rect_stroke(
                ring,
                24.0,
                (2.0, Color32::from_rgba_unmultiplied(r, g, b, alpha)),
                egui::StrokeKind::Outside,
            );
        }

        // 动效二：圆角填充 + 轻微发光（呼吸由圆角底块承担）。
        let scale = if let Some(t) = PingFx::t(self.fx.hit, now, HIT_MS) {
            1.0 + 0.065 * ((t * std::f32::consts::PI).sin())
        } else {
            1.0
        };
        if let Some(t) = PingFx::t(self.fx.ambient, now, AMBIENT_MS) {
            let e = PingFx::ease(t);
            let alpha = (0.35 * (1.0 - e) * 255.0) as u8;
            let halo = Rect::from_center_size(
                stage_center,
                Vec2::splat(178.0 * scale * (0.90 + 0.16 * e)),
            );
            painter.rect_filled(halo, 30.0, glow(kind, alpha));
        }

        let big = Rect::from_center_size(stage_center, Vec2::splat(160.0) * scale);
        let bg = if last.is_some() { kind_bg(kind) } else { theme::c_idle_bg() };
        let fg = if last.is_some() { kind_fg(kind) } else { theme::c_dim() };

        if last.is_some() && kind != PingKind::Timeout {
            painter.rect_filled(
                Rect::from_center_size(stage_center, Vec2::splat(178.0) * scale),
                28.0,
                glow(kind, 34),
            );
        }
        painter.rect_filled(big, 22.0, bg);
        painter.text(
            Pos2::new(stage_center.x, stage_center.y - 8.0),
            Align2::CENTER_CENTER,
            octet,
            FontId::monospace(64.0),
            fg,
        );
        let [fr, fgc, fb, _] = fg.to_array();
        painter.text(
            Pos2::new(stage_center.x, stage_center.y + 48.0),
            Align2::CENTER_CENTER,
            ip,
            FontId::monospace(10.0),
            Color32::from_rgba_unmultiplied(fr, fgc, fb, 175),
        );

        let stats_y = stage_center.y + 122.0;
        let stats = [
            ("MIN", self.min_text()),
            ("AVG", self.avg_text()),
            ("MAX", self.max_text()),
            ("JITTER", self.jitter_text()),
        ];
        let start_x = stage_center.x - 84.0;
        for (i, (label, value)) in stats.iter().enumerate() {
            let x = start_x + i as f32 * 56.0;
            let color = theme::c_text();
            painter.text(
                Pos2::new(x, stats_y),
                Align2::CENTER_CENTER,
                value,
                FontId::monospace(13.0),
                color,
            );
            painter.text(
                Pos2::new(x, stats_y + 14.0),
                Align2::CENTER_CENTER,
                *label,
                FontId::monospace(9.0),
                theme::c_dim(),
            );
        }

        // 底部常显 4 个计数器：已发 / 已收 / 超时 / 丢包率。
        let counters = [
            ("已发", self.sent_total.to_string(), theme::c_text()),
            ("已收", self.recv_total.to_string(), theme::c_text()),
            (
                "超时",
                self.timeout_total.to_string(),
                if self.timeout_total > 0 { theme::c_warn() } else { theme::c_text() },
            ),
            (
                "丢包率",
                self.loss_text(),
                if self.sent_total > 0 && self.recv_total < self.sent_total {
                    theme::c_warn()
                } else {
                    theme::c_text()
                },
            ),
        ];
        let cw = 53.0_f32;
        let cgap = 5.0_f32;
        let ch = 36.0_f32;
        let cy = rect.max.y - ch - 10.0;
        for (i, (label, value, color)) in counters.iter().enumerate() {
            let chip = Rect::from_min_size(
                Pos2::new(rect.min.x + 12.0 + i as f32 * (cw + cgap), cy),
                Vec2::new(cw, ch),
            );
            painter.rect_filled(chip, 6.0, theme::c_input());
            painter.rect_stroke(
                chip,
                6.0,
                (1.0, theme::c_widget_border()),
                egui::StrokeKind::Outside,
            );
            painter.text(
                Pos2::new(chip.center().x, chip.min.y + 10.0),
                Align2::CENTER_CENTER,
                *label,
                FontId::monospace(8.0),
                theme::c_dim(),
            );
            painter.text(
                Pos2::new(chip.center().x, chip.min.y + 25.0),
                Align2::CENTER_CENTER,
                value,
                FontId::monospace(12.0),
                *color,
            );
        }
    }

    fn draw_log(&self, ui: &mut egui::Ui, rows: &[PingRecord], now: Instant) -> Vec<(u64, Pos2)> {
        let mut row_centers = Vec::new();
        ui.vertical(|ui| {
            let width = ui.available_width();
            let (head, _) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(head, 0.0, theme::c_win());
            painter.line_segment(
                [Pos2::new(head.min.x, head.max.y), Pos2::new(head.max.x, head.max.y)],
                (1.0, theme::c_line()),
            );

            let x = head.min.x + 14.0;
            let ttl_x = head.max.x - 14.0 - 64.0;
            for (dx, label, align) in [
                (0.0_f32, "序号", Align2::LEFT_CENTER),
                (50.0, "时间", Align2::LEFT_CENTER),
                (168.0, "延迟 / 状态", Align2::LEFT_CENTER),
            ] {
                painter.text(
                    Pos2::new(x + dx, head.center().y),
                    align,
                    label,
                    FontId::monospace(10.0),
                    theme::c_dim(),
                );
            }
            painter.text(
                Pos2::new(ttl_x + 64.0, head.center().y),
                Align2::RIGHT_CENTER,
                "TTL",
                FontId::monospace(10.0),
                theme::c_dim(),
            );

            egui::ScrollArea::vertical().show(ui, |ui| {
                let width = ui.available_width();
                for r in rows {
                    let (row, _) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::hover());
                    let p = ui.painter();
                    if PingFx::t(Some(r.born), now, ROW_MS).is_some() {
                        p.rect_filled(row, 0.0, theme::c_row_flash());
                    }
                    p.rect_filled(
                        Rect::from_min_size(row.min, Vec2::new(2.0, row.height())),
                        0.0,
                        kind_color(r.kind),
                    );

                    let x = row.min.x + 14.0;
                    let ttl_x = row.max.x - 14.0 - 64.0;
                    let text_color = match r.kind {
                        PingKind::Timeout => theme::c_nore_fg(),
                        _ => kind_color(r.kind),
                    };
                    let rtt = match r.rtt_ms {
                        Some(ms) => format!("{} ms", ms),
                        None => "超时".into(),
                    };
                    let ttl = r.ttl.map(|v| format!("TTL={}", v)).unwrap_or_else(|| "—".into());

                    p.text(
                        Pos2::new(x, row.center().y),
                        Align2::LEFT_CENTER,
                        format!("#{:03}", r.seq),
                        FontId::monospace(12.0),
                        theme::c_dim(),
                    );
                    p.text(
                        Pos2::new(x + 50.0, row.center().y),
                        Align2::LEFT_CENTER,
                        &r.stamp,
                        FontId::monospace(11.0),
                        theme::c_text_soft2(),
                    );
                    p.text(
                        Pos2::new(x + 168.0, row.center().y),
                        Align2::LEFT_CENTER,
                        rtt,
                        FontId::monospace(12.0),
                        text_color,
                    );
                    p.text(
                        Pos2::new(ttl_x + 64.0, row.center().y),
                        Align2::RIGHT_CENTER,
                        ttl,
                        FontId::monospace(10.0),
                        theme::c_dim(),
                    );
                    row_centers.push((r.seq, Pos2::new(x + 168.0, row.center().y)));
                }
            });
        });
        row_centers
    }

    fn pro_metrics(&self) -> [(&'static str, String); 6] {
        let mut rtts: Vec<u64> = self.records.iter().filter_map(|r| r.rtt_ms).collect();
        rtts.sort_unstable();
        let pct = |p: f64| -> String {
            if rtts.is_empty() {
                return "—".into();
            }
            let idx = (((rtts.len() - 1) as f64) * p).round() as usize;
            format!("{} ms", rtts[idx.min(rtts.len() - 1)])
        };
        let mut last: Option<u64> = None;
        let mut sum: u64 = 0;
        let mut n: u64 = 0;
        for r in &self.records {
            if let Some(ms) = r.rtt_ms {
                if let Some(prev) = last {
                    sum += ms.abs_diff(prev);
                    n += 1;
                }
                last = Some(ms);
            } else {
                last = None;
            }
        }
        let jitter = if n == 0 {
            "—".into()
        } else {
            format!("{:.1} ms", sum as f64 / n as f64)
        };
        let rate = if self.sent_total == 0 {
            "—".into()
        } else {
            format!(
                "{:.1}%",
                self.recv_total as f64 / self.sent_total as f64 * 100.0
            )
        };
        let mut best = 0u64;
        let mut cur = 0u64;
        for r in &self.records {
            if r.rtt_ms.is_some() {
                cur += 1;
                best = best.max(cur);
            } else {
                cur = 0;
            }
        }
        [
            ("抖动 Jitter", jitter),
            ("P50", pct(0.50)),
            ("P95", pct(0.95)),
            ("P99", pct(0.99)),
            ("成功率", rate),
            ("最长连成", format!("{} 次", best)),
        ]
    }

    fn draw_overview(&mut self, ui: &mut egui::Ui) {
        let ip = self.addr.to_string();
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
        let seq_end = self.records.back().map(|r| r.seq).unwrap_or(0);
        let seq_start = seq_end.saturating_sub(points.len().saturating_sub(1) as u64);

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add_space(12.0);
            ui.label(egui::RichText::new("总览").strong().color(theme::c_text()));
            ui.monospace(&ip);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(12.0);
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

        ui.add_space(8.0);
        let full_w = ui.available_width();
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.spacing_mut().item_spacing.x = 7.0;
            let card_w = (full_w - 24.0 - 6.0 * 7.0) / 7.0;
            let loss_warn = loss != "0.0%";
            let cards = [
                ("发送", sent.to_string(), false),
                ("成功", recv.to_string(), false),
                ("超时", timeout.to_string(), false),
                ("丢包率", loss, loss_warn),
                ("最小 (ms)", min, false),
                ("平均 (ms)", avg, false),
                ("最大 (ms)", max, false),
            ];
            for (label, value, warn) in cards {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(card_w, 44.0), Sense::hover());
                stat_card(ui.painter(), rect, label, &value, warn);
            }
        });

        ui.add_space(12.0);
        let chart_w = (full_w - 24.0 - 12.0) / 2.0;
        let pointer = ui.input(|i| i.pointer.hover_pos());
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            let (hist_rect, hist_resp) =
                ui.allocate_exact_size(Vec2::new(chart_w, 210.0), Sense::hover());
            let hist_hover = hist_resp.hovered().then_some(pointer).flatten();
            self.draw_hist_card(ui.painter(), hist_rect, counts, hist_hover);

            ui.add_space(12.0);

            let (spark_rect, spark_resp) =
                ui.allocate_exact_size(Vec2::new(chart_w, 210.0), Sense::hover());
            let spark_hover = spark_resp.hovered().then_some(pointer).flatten();
            self.draw_spark_card(ui.painter(), spark_rect, &points, seq_start, seq_end, spark_hover);
        });

        // 图表下方：Ping 专业指标（抖动 / P50 / P95 / P99 / 成功率 / 最长连成）
        ui.add_space(12.0);
        let metrics = self.pro_metrics();
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.spacing_mut().item_spacing.x = 7.0;
            let mw = (full_w - 24.0 - 5.0 * 7.0) / 6.0;
            for (label, value) in metrics {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(mw, 58.0), Sense::hover());
                painter_metric(ui.painter(), rect, label, &value);
            }
        });

        if let Some(n) = &self.notice {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                ui.colored_label(theme::c_text_soft2(), n);
            });
        }
    }

    fn draw_hist_card(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        counts: [u64; 6],
        hover: Option<Pos2>,
    ) {
        painter.rect_filled(rect, 8.0, theme::c_win());
        painter.rect_stroke(
            rect,
            8.0,
            (1.0, theme::c_widget_border()),
            egui::StrokeKind::Outside,
        );
        painter.text(
            Pos2::new(rect.min.x + 12.0, rect.min.y + 16.0),
            Align2::LEFT_CENTER,
            "延迟分布 · 次数",
            FontId::monospace(11.0),
            theme::c_dim(),
        );
        let max_count = counts.iter().copied().max().unwrap_or(1).max(1) as f32;
        let chart_top = rect.min.y + 40.0;
        let chart_h = (rect.height() - 76.0).max(60.0);
        let gap = 8.0;
        let bar_w = (rect.width() - 24.0 - gap * 5.0) / 6.0;
        let hover_idx = hover.and_then(|p| {
            if p.x >= rect.min.x + 12.0
                && p.x <= rect.max.x - 12.0
                && p.y >= chart_top - 4.0
                && p.y <= chart_top + chart_h + 20.0
            {
                Some((((p.x - rect.min.x - 12.0) / (bar_w + gap)) as usize).min(5))
            } else {
                None
            }
        });
        if let Some(i) = hover_idx {
            let tag = if i == 5 {
                format!("超时 · {} 次", counts[i])
            } else {
                format!("{} ms · {} 次", BUCKET_LABELS[i], counts[i])
            };
            painter.text(
                Pos2::new(rect.max.x - 12.0, rect.min.y + 16.0),
                Align2::RIGHT_CENTER,
                tag,
                FontId::monospace(10.0),
                theme::c_text(),
            );
        }
        for (i, count) in counts.iter().enumerate() {
            let x = rect.min.x + 12.0 + i as f32 * (bar_w + gap);
            let h = (*count as f32 / max_count) * chart_h;
            let bar = Rect::from_min_size(
                Pos2::new(x, chart_top + chart_h - h.max(2.0)),
                Vec2::new(bar_w, h.max(2.0)),
            );
            if hover_idx == Some(i) {
                painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(x - 2.0, chart_top),
                        Pos2::new(x + bar_w + 2.0, chart_top + chart_h),
                    ),
                    4.0,
                    theme::c_input(),
                );
            }
            painter.rect_filled(bar, 3.0, bucket_color(i));
            if hover_idx == Some(i) {
                painter.rect_stroke(
                    bar.expand(1.0),
                    3.0,
                    (1.2, theme::c_text_soft2()),
                    egui::StrokeKind::Outside,
                );
            }
            painter.text(
                Pos2::new(x + bar_w / 2.0, chart_top + chart_h + 14.0),
                Align2::CENTER_CENTER,
                BUCKET_LABELS[i],
                FontId::monospace(10.0),
                theme::c_dim(),
            );
            painter.text(
                Pos2::new(x + bar_w / 2.0, chart_top + chart_h - h.max(2.0) - 8.0),
                Align2::CENTER_CENTER,
                count.to_string(),
                FontId::monospace(10.0),
                theme::c_text(),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_spark_card(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        points: &[Option<u64>],
        seq_start: u64,
        seq_end: u64,
        hover: Option<Pos2>,
    ) {
        painter.rect_filled(rect, 8.0, theme::c_win());
        painter.rect_stroke(
            rect,
            8.0,
            (1.0, theme::c_widget_border()),
            egui::StrokeKind::Outside,
        );
        painter.text(
            Pos2::new(rect.min.x + 12.0, rect.min.y + 16.0),
            Align2::LEFT_CENTER,
            "延迟走势 · RTT / ms",
            FontId::monospace(11.0),
            theme::c_dim(),
        );

        let axis_left = 40.0;
        let axis_bottom = 22.0;
        let axis_right = 10.0;
        let axis_top = 36.0;
        let chart = Rect::from_min_max(
            Pos2::new(rect.min.x + axis_left, rect.min.y + axis_top),
            Pos2::new(rect.max.x - axis_right, rect.max.y - axis_bottom),
        );

        painter.line_segment(
            [chart.left_bottom(), chart.right_bottom()],
            (1.0, theme::c_line()),
        );
        painter.line_segment([chart.left_top(), chart.left_bottom()], (1.0, theme::c_line()));
        painter.text(
            Pos2::new(chart.center().x, rect.max.y - 8.0),
            Align2::CENTER_CENTER,
            "序号 / 次",
            FontId::monospace(9.0),
            theme::c_dim(),
        );
        painter.text(
            Pos2::new(rect.min.x + 8.0, rect.min.y + 30.0),
            Align2::LEFT_CENTER,
            "RTT / ms",
            FontId::monospace(9.0),
            theme::c_dim(),
        );
        painter.text(
            Pos2::new(chart.min.x, rect.max.y - 8.0),
            Align2::LEFT_CENTER,
            seq_start.to_string(),
            FontId::monospace(9.0),
            theme::c_dim(),
        );
        painter.text(
            Pos2::new(chart.max.x, rect.max.y - 8.0),
            Align2::RIGHT_CENTER,
            seq_end.to_string(),
            FontId::monospace(9.0),
            theme::c_dim(),
        );

        let Some(min) = points.iter().flatten().copied().min() else {
            return;
        };
        let mut max = points.iter().flatten().copied().max().unwrap_or(min);
        if min == max {
            max = min + 1;
        }
        let avg = self
            .sum_window
            .checked_div(self.recv_window)
            .map_or(min, |v| v.clamp(min, max));

        let mut last_tick: Option<u64> = None;
        for (value, label_y) in [
            (min, chart.max.y),
            (avg, chart.center().y),
            (max, chart.min.y),
        ] {
            if last_tick == Some(value) {
                continue;
            }
            last_tick = Some(value);
            painter.line_segment(
                [Pos2::new(chart.min.x, label_y), Pos2::new(chart.min.x + 4.0, label_y)],
                (1.0, theme::c_line()),
            );
            painter.text(
                Pos2::new(chart.min.x - 6.0, label_y),
                Align2::RIGHT_CENTER,
                value.to_string(),
                FontId::monospace(9.0),
                theme::c_dim(),
            );
        }

        let n = points.len();
        if n == 0 {
            return;
        }

        let mut prev: Option<Pos2> = None;
        for (i, p) in points.iter().enumerate() {
            let x = if n > 1 {
                chart.min.x + (i as f32 / (n - 1) as f32) * chart.width()
            } else {
                chart.center().x
            };
            let Some(ms) = p else {
                prev = None;
                painter.circle_filled(Pos2::new(x, chart.max.y - 7.0), 2.2, theme::c_nore_fg());
                continue;
            };
            let y = chart.min.y + (1.0 - (*ms - min) as f32 / (max - min) as f32) * chart.height();
            let pos = Pos2::new(x, y);
            if let Some(p0) = prev {
                painter.line_segment([p0, pos], (1.6, theme::c_fast()));
            }
            prev = Some(pos);
        }

        // Hover：显示纵向参考线并高亮最近点，右上角显示该点序号与延迟。
        if let Some(hp) = hover
            && chart.contains(hp)
        {
            let idx = if n > 1 {
                (((hp.x - chart.min.x) / chart.width()) * (n - 1) as f32).round() as usize
            } else {
                0
            };
            let idx = idx.min(n - 1);
            let x = if n > 1 {
                chart.min.x + (idx as f32 / (n - 1) as f32) * chart.width()
            } else {
                chart.center().x
            };
            painter.line_segment(
                [Pos2::new(x, chart.min.y), Pos2::new(x, chart.max.y)],
                (1.0, theme::c_dim2()),
            );
            let (tag, py) = match points[idx] {
                Some(ms) => {
                    let y = chart.min.y
                        + (1.0 - (ms - min) as f32 / (max - min) as f32) * chart.height();
                    painter.circle_filled(Pos2::new(x, y), 4.6, theme::c_win());
                    painter.circle_filled(Pos2::new(x, y), 3.2, theme::c_fast());
                    (format!("#{:03} · {}ms", seq_start + idx as u64, ms), y)
                }
                None => {
                    painter.circle_filled(
                        Pos2::new(x, chart.max.y - 7.0),
                        3.2,
                        theme::c_nore_fg(),
                    );
                    (format!("#{:03} · 超时", seq_start + idx as u64), chart.max.y - 7.0)
                }
            };
            let _ = py;
            painter.text(
                Pos2::new(rect.max.x - 12.0, rect.min.y + 16.0),
                Align2::RIGHT_CENTER,
                tag,
                FontId::monospace(10.0),
                theme::c_text(),
            );
        }
    }
}
