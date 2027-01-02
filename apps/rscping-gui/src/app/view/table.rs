//! 表单视图：按行列出 256 个地址的状态、延迟、档位与设备名称。

use super::super::{App, Kind, theme};
use super::BOARD_H;
use crate::HOSTS;
use crate::util::truncate_chars;
use eframe::egui;
use egui::{Align, Align2, FontId, Layout, Pos2, Rect, Sense, Stroke, Vec2};
use rscping_core::ProbeOutcome;

/// 表单模式的一行数据。
struct TableRow {
    idx: usize,
    ip: String,
    status: &'static str,
    tier: &'static str,
    rtt_ms: Option<u128>,
    kind: Kind,
    local: bool,
    /// 设备列文本：主机名 / 厂商；无画像时为空。
    device: String,
}

impl App {
    // ---------- 表单模式 ----------
    pub(in crate::app) fn draw_table(&mut self, ui: &mut egui::Ui) {
        let width = ui.available_width();
        let (board, _) = ui.allocate_exact_size(Vec2::new(width, BOARD_H), Sense::hover());
        let painter = ui.painter_at(board);
        painter.rect_filled(board, 0.0, theme::c_board());
        let inner = Rect::from_min_max(
            Pos2::new(board.min.x + 10.0, board.min.y + 8.0),
            Pos2::new(board.max.x - 10.0, board.max.y - 8.0),
        );
        painter.rect_filled(inner, 8.0, theme::c_win());
        painter.rect_stroke(inner, 8.0, Stroke::new(1.0, theme::c_line()), egui::StrokeKind::Inside);

        let rules = self.rules();
        let base = self.base_string();
        let header_h = 24.0_f32;
        let head = Rect::from_min_size(inner.min, Vec2::new(inner.width(), header_h));
        painter.rect_filled(
            Rect::from_min_max(inner.min, Pos2::new(inner.max.x, head.max.y)),
            8.0,
            theme::c_input(),
        );
        for (dx, label) in [
            (14.0_f32, "序号"),
            (64.0, "IP 地址"),
            (206.0, "状态"),
            (286.0, "延迟"),
            (372.0, "档位"),
            (424.0, "设备"),
        ] {
            painter.text(
                Pos2::new(inner.min.x + dx, head.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(10.0),
                theme::c_dim(),
            );
        }
        painter.line_segment(
            [Pos2::new(inner.min.x, head.max.y), Pos2::new(inner.max.x, head.max.y)],
            Stroke::new(1.0, theme::c_line()),
        );

        let rows: Vec<TableRow> = (0..HOSTS)
            .map(|idx| {
                let ip = format!("{base}.{idx}");
                let kind = self.kind_of(idx, rules);
                let rtt_ms = match self.cells[idx].outcome.as_ref() {
                    Some(ProbeOutcome::Alive { rtt }) => Some(rtt.as_millis()),
                    _ => None,
                };
                let status = match kind {
                    Kind::Fast | Kind::Medium | Kind::Slow => "在线",
                    Kind::NoReply => "无响应",
                    Kind::Suspect => "异常",
                    Kind::Scan => "扫描中",
                    Kind::Idle => "待扫描",
                    Kind::Dis => "保留",
                };
                let tier = match kind {
                    Kind::Fast => "fast",
                    Kind::Medium => "medium",
                    Kind::Slow => "slow",
                    Kind::NoReply => "noreply",
                    Kind::Suspect => "suspect",
                    Kind::Scan => "scan",
                    Kind::Idle => "idle",
                    Kind::Dis => "disabled",
                };
                let local = self.is_local(idx);
                TableRow {
                    idx,
                    ip,
                    status,
                    tier,
                    rtt_ms,
                    kind,
                    local,
                    device: self.device_label(idx),
                }
            })
            .collect();

        let list_rect = Rect::from_min_max(Pos2::new(inner.min.x, head.max.y + 1.0), inner.max);
        let mut list_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(list_rect)
                .layout(Layout::top_down(Align::LEFT)),
        );
        list_ui.set_clip_rect(list_rect);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show_rows(&mut list_ui, 22.0, rows.len(), |ui, range| {
                for row in &rows[range] {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(list_rect.width(), 22.0), Sense::hover());
                    let p = ui.painter();
                    p.line_segment(
                        [Pos2::new(r.min.x, r.max.y - 0.5), Pos2::new(r.max.x, r.max.y - 0.5)],
                        Stroke::new(1.0, theme::c_line()),
                    );
                    let color = match row.kind {
                        Kind::Fast => theme::c_fast(),
                        Kind::Medium => theme::c_med(),
                        Kind::Slow => theme::c_slow(),
                        Kind::NoReply => theme::c_dim(),
                        Kind::Scan => theme::c_wire(),
                        _ => theme::c_dim2(),
                    };
                    let mono = FontId::monospace(11.0);
                    p.text(
                        Pos2::new(r.min.x + 14.0, r.center().y),
                        Align2::LEFT_CENTER,
                        format!("{:03}", row.idx),
                        mono.clone(),
                        theme::c_dim(),
                    );
                    let mut ip_x = r.min.x + 64.0;
                    if row.local {
                        p.circle_filled(Pos2::new(ip_x + 3.0, r.center().y), 2.2, theme::c_local());
                        ip_x += 10.0;
                    }
                    p.text(
                        Pos2::new(ip_x, r.center().y),
                        Align2::LEFT_CENTER,
                        &row.ip,
                        mono.clone(),
                        theme::c_text(),
                    );
                    p.text(
                        Pos2::new(r.min.x + 206.0, r.center().y),
                        Align2::LEFT_CENTER,
                        row.status,
                        FontId::proportional(11.0),
                        color,
                    );
                    let rtt = row
                        .rtt_ms
                        .map(|ms| format!("{} ms", ms))
                        .unwrap_or_else(|| "—".into());
                    p.text(
                        Pos2::new(r.min.x + 286.0, r.center().y),
                        Align2::LEFT_CENTER,
                        rtt,
                        mono.clone(),
                        color,
                    );
                    p.text(
                        Pos2::new(r.min.x + 372.0, r.center().y),
                        Align2::LEFT_CENTER,
                        row.tier,
                        mono,
                        theme::c_dim(),
                    );
                    // 设备列：主机名 / 厂商，过长截断。
                    if !row.device.is_empty() {
                        p.text(
                            Pos2::new(r.min.x + 424.0, r.center().y),
                            Align2::LEFT_CENTER,
                            truncate_chars(&row.device, 14),
                            FontId::proportional(10.5),
                            theme::c_text_soft(),
                        );
                    }
                }
            });
    }
}
