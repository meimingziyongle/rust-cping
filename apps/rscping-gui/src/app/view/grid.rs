//! 图形视图：22×12 网格、悬停光晕、服务标识与粒子动效、圆角斜纹填充。

use super::super::{App, Highlight, Kind, OPS_MARK_POP_MS, Spark, theme};
use super::{BOARD_H, menu_item, spawn_external, tier_label};
use crate::{CELL, COLS, GAP, HOSTS, ROWS, SPARK_CAP};
use eframe::egui;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use rscping_core::{ProbeOutcome, Tier, TierRules};
use std::time::Instant;

/// 第 `slot` 格在网格里的矩形：按 22 列排布，格子边长 `CELL`、间距 `GAP`。
fn cell_rect(origin: Pos2, slot: usize) -> Rect {
    let row = slot / COLS;
    let col = slot % COLS;
    Rect::from_min_size(
        origin + Vec2::new(col as f32 * (CELL + GAP), row as f32 * (CELL + GAP)),
        Vec2::splat(CELL),
    )
}

impl App {
    // ---------- 网格 ----------
    pub(in crate::app) fn draw_matrix(&mut self, ui: &mut egui::Ui) {
        let width = ui.available_width();
        let (board, _) = ui.allocate_exact_size(Vec2::new(width, BOARD_H), Sense::hover());
        let painter = ui.painter_at(board);
        painter.rect_filled(board, 0.0, theme::c_board());
        // 顶部微光：用几层低透明度椭圆近似 radial-gradient（浅色浅蓝 / 深色青蓝）。
        let cx = board.center().x;
        let glow_rgb = if theme::is_dark() { (40, 90, 130) } else { (96, 165, 250) };
        for (w, h, a) in [(420.0_f32, 170.0_f32, 14u8), (300.0, 120.0, 10), (190.0, 80.0, 8)] {
            let r = Rect::from_center_size(
                Pos2::new(cx, board.min.y + 10.0 + h * 0.35),
                Vec2::new(w, h),
            );
            painter.rect_filled(
                r,
                h * 0.5,
                Color32::from_rgba_unmultiplied(glow_rgb.0, glow_rgb.1, glow_rgb.2, a),
            );
        }

        let origin = Pos2::new(board.min.x + 10.0, board.min.y + 10.0);
        let hl = self.hl;
        let rules = self.rules();
        for slot in 0..HOSTS.min(COLS * ROWS) {
            let rect = cell_rect(origin, slot);
            self.draw_cell(ui, slot, rect, hl, rules);
        }
        // 悬停高亮统一在全部格子绘制完后叠加，避免被相邻格子覆盖导致“显示 bug”。
        self.draw_hover_overlay(ui, board);
        self.draw_service_marks(ui, board, Instant::now());
        self.draw_sparks(ui, board);
    }

    /// 探测到可用服务的格子：右下角一枚小青绿圆点标识（完全在格子内，不压相邻格子）。
    /// 出现时快速弹入一下，之后保持静止；具体服务在悬停提示里列出。
    fn draw_service_marks(&self, ui: &egui::Ui, board: Rect, now: Instant) {
        let painter = ui.painter_at(board);
        let origin = Pos2::new(board.min.x + 10.0, board.min.y + 10.0);
        for (idx, cell) in self.cells.iter().enumerate().take(255).skip(1) {
            if cell.ops == 0 {
                continue;
            }
            let rect = cell_rect(origin, idx);
            let scale = match cell.bubble_t0 {
                Some(t0) => {
                    let t = (now.duration_since(t0).as_secs_f32() * 1000.0
                        / OPS_MARK_POP_MS as f32)
                        .clamp(0.0, 1.0);
                    if t >= 1.0 {
                        1.0
                    } else {
                        0.35 + 0.65 * (1.0 - (1.0 - t) * (1.0 - t))
                    }
                }
                None => 1.0,
            };
            // 圆点中心离格子右/下边各 5.4，半径 2.9：整体完全落在格子内，不碰相邻格子。
            let center = Pos2::new(rect.max.x - 5.4, rect.max.y - 5.4);
            painter.circle_filled(center, 2.9 * scale, theme::c_bubble());
            painter.circle_filled(center, 1.9 * scale, theme::c_service());
        }
    }

    fn draw_hover_overlay(&self, ui: &egui::Ui, board: Rect) {
        let Some(idx) = self.hovered_cell else {
            return;
        };
        if idx == 0 || idx == 255 {
            return;
        }
        let origin = Pos2::new(board.min.x + 10.0, board.min.y + 10.0);
        let rect = cell_rect(origin, idx);
        let cell = &self.cells[idx];
        let center = rect.center() + Vec2::new(cell.dx, cell.dy);
        let draw = Rect::from_center_size(center, rect.size() * cell.scale.pos);
        let rules = self.rules();
        let style = theme::cell_style(self.kind_of(idx, rules), self.hl, ui.input(|i| i.time));
        let [r, g, b, _] = style.glow.to_array();
        let painter = ui.painter_at(board);
        for (expand, alpha, w) in [
            (1.0_f32, 80u8, 1.2_f32),
            (3.0, 36, 2.0),
            (6.0, 16, 2.6),
        ] {
            painter.rect_stroke(
                draw.expand(expand),
                2.5 + expand * 0.4,
                Stroke::new(w, Color32::from_rgba_unmultiplied(r, g, b, alpha)),
                egui::StrokeKind::Outside,
            );
        }
        painter.rect_stroke(
            draw,
            2.5,
            Stroke::new(1.6, style.glow),
            egui::StrokeKind::Outside,
        );
    }

    fn draw_cell(
        &mut self,
        ui: &mut egui::Ui,
        idx: usize,
        rect: Rect,
        hl: Highlight,
        rules: TierRules,
    ) {
        let response = ui.interact(rect, ui.scope_id().with(("cell", idx)), Sense::click_and_drag());
        let disabled = idx == 0 || idx == 255;

        if response.double_clicked() {
            self.on_double_click(idx);
        }

        if disabled {
            let response = response.on_hover_text("双击高亮异常IP");
            let hovered = response.hovered();
            self.paint_cell(ui, idx, rect, hl, rules, hovered, false);
            return;
        }

        let ip = format!("{}.{}", self.base_string(), idx);
        let kind = self.kind_of(idx, rules);
        let is_local = self.is_local(idx);
        let mut hover = match self.cells[idx].outcome.as_ref() {
            Some(ProbeOutcome::Alive { rtt }) => {
                let tier = self.cells[idx]
                    .outcome
                    .as_ref()
                    .map(|o| o.tier_with(&rules))
                    .unwrap_or(Tier::NoReply);
                format!("{} · {} ms · {}", ip, rtt.as_millis(), tier_label(tier))
            }
            _ => format!("{} · 无响应", ip),
        };
        if is_local {
            hover.push_str(" · 本机 IP");
        }
        let ops_text = crate::ops::mask_label(self.cells[idx].ops);
        if !ops_text.is_empty() {
            hover.push_str(&format!(" · 可用服务：{ops_text}"));
        }
        // 第二行：设备画像（主机名 / 厂商 / MAC）。
        let device = self.device_summary(idx);
        if !device.is_empty() {
            hover.push('\n');
            hover.push_str(&device);
        }
        let response = response.on_hover_text(hover);

        // 右键菜单
        response.context_menu(|ui| {
            ui.style_mut().visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            ui.style_mut().visuals.widgets.inactive.bg_stroke = Stroke::NONE;
            ui.style_mut().visuals.widgets.hovered.weak_bg_fill = theme::c_menu_hover();
            ui.style_mut().spacing.button_padding = Vec2::new(8.0, 5.0);
            ui.set_min_width(190.0);
            ui.set_max_width(190.0);

            let mut detail = match self.cells[idx].outcome.as_ref() {
                Some(o) if o.is_alive() => {
                    let rtt = match o {
                        ProbeOutcome::Alive { rtt } => rtt.as_millis(),
                        _ => 0,
                    };
                    format!(" · {} ms · {}", rtt, tier_label(o.tier_with(&rules)))
                }
                _ => " · 无响应".to_string(),
            };
            let menu_ops = crate::ops::mask_label(self.cells[idx].ops);
            if !menu_ops.is_empty() {
                detail.push_str(&format!(" · 服务：{menu_ops}"));
            }
            ui.label(
                egui::RichText::new(format!("{}{}", ip, detail))
                    .font(FontId::monospace(11.0))
                    .color(theme::c_text()),
            );
            ui.separator();

            if menu_item(ui, "复制 IP").clicked() {
                ui.ctx().copy_text(ip.clone());
                self.set_notice(format!("已复制 {}", ip));
                ui.close();
            }
            ui.separator();
            if menu_item(ui, "SSH (root)").clicked() {
                let cmd = format!("ssh root@{}", ip);
                ui.ctx().copy_text(cmd.clone());
                let args = vec![format!("root@{}", ip)];
                self.set_notice(match spawn_external("SSH", "ssh", &args) {
                    Ok(()) => format!("已启动 SSH，已复制命令：{cmd}"),
                    Err(e) => format!("启动 SSH 失败：{e}"),
                });
                ui.close();
            }
            if menu_item(ui, "远程桌面 (RDP)").clicked() {
                let cmd = format!("mstsc /v:{}", ip);
                ui.ctx().copy_text(cmd.clone());
                let args = vec![format!("/v:{}", ip)];
                self.set_notice(match spawn_external("RDP", "mstsc", &args) {
                    Ok(()) => format!("已启动远程桌面，已复制命令：{cmd}"),
                    Err(e) => format!("启动 RDP 失败：{e}"),
                });
                ui.close();
            }
            if menu_item(ui, "Telnet").clicked() {
                let cmd = format!("telnet {}", ip);
                ui.ctx().copy_text(cmd.clone());
                let args = vec![ip.clone()];
                self.set_notice(match spawn_external("Telnet", "telnet", &args) {
                    Ok(()) => format!("已启动 Telnet，已复制命令：{cmd}"),
                    Err(e) => format!("启动 Telnet 失败：{e}"),
                });
                ui.close();
            }
            ui.separator();
            if menu_item(ui, "打开网页 (HTTP)").clicked() {
                let url = format!("http://{}", ip);
                self.set_notice(match spawn_external("浏览器", &url, &[]) {
                    Ok(()) => format!("已打开 {}", url),
                    Err(e) => format!("打开 HTTP 失败：{e}"),
                });
                ui.close();
            }
            if menu_item(ui, "打开网页 (HTTPS)").clicked() {
                let url = format!("https://{}", ip);
                self.set_notice(match spawn_external("浏览器", &url, &[]) {
                    Ok(()) => format!("已打开 {}", url),
                    Err(e) => format!("打开 HTTPS 失败：{e}"),
                });
                ui.close();
            }
            ui.separator();
            if menu_item(ui, "连续 Ping (-t)").clicked() {
                ui.ctx().copy_text(format!("ping -t {}", ip));
                self.open_ping(&ip);
                ui.close();
            }
        });

        let hovered = response.hovered();
        if hovered {
            self.hovered_cell = Some(idx);
        }
        let mut enter_hover = false;
        {
            let cell = &mut self.cells[idx];
            if hovered && !cell.was_hovered {
                cell.was_hovered = true;
                cell.scale.set_target(1.12);
                enter_hover = true;
            } else if !hovered && cell.was_hovered && !cell.dragging {
                cell.was_hovered = false;
                cell.scale.set_target(1.0);
            }
            if response.dragged() {
                let d = response.drag_delta();
                let dt = ui.input(|i| i.stable_dt).max(0.008);
                cell.dx += d.x;
                cell.dy += d.y;
                cell.dvx = (d.x / dt).clamp(-1200.0, 1200.0);
                cell.dvy = (d.y / dt).clamp(-1200.0, 1200.0);
                cell.dragging = true;
                cell.scale.set_target(1.08);
            } else if cell.dragging {
                cell.dragging = false;
                cell.scale.set_target(if hovered { 1.12 } else { 1.0 });
            }
        }
        if enter_hover {
            let color = theme::cell_style(kind, hl, ui.input(|i| i.time)).glow;
            self.spawn_sparks(rect.center(), color);
        }

        self.paint_cell(ui, idx, rect, hl, rules, hovered, is_local);
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_cell(
        &mut self,
        ui: &egui::Ui,
        idx: usize,
        rect: Rect,
        hl: Highlight,
        rules: TierRules,
        hovered: bool,
        is_local: bool,
    ) {
        let time = ui.input(|i| i.time);
        let kind = self.kind_of(idx, rules);
        let style = theme::cell_style(kind, hl, time);
        let cell = &self.cells[idx];
        let center = rect.center() + Vec2::new(cell.dx, cell.dy);
        let scale = cell.scale.pos;
        let draw = Rect::from_center_size(center, rect.size() * scale);
        let painter = ui.painter();

        match style.stripes {
            Some((bg, stripe)) => fill_striped_rounded(painter, draw, 2.5, bg, stripe),
            None => {
                painter.rect_filled(draw, 2.5, style.bg);
            }
        }
        if let Some(inset) = style.inset {
            painter.rect_stroke(
                draw.shrink(0.5),
                2.0,
                Stroke::new(1.0, inset),
                egui::StrokeKind::Inside,
            );
        }
        if style.stripes.is_some() && kind == Kind::Dis && hovered {
            painter.rect_stroke(
                draw.shrink(0.5),
                2.0,
                Stroke::new(1.0, theme::c_widget_border_hover()),
                egui::StrokeKind::Inside,
            );
        }

        painter.text(
            draw.center(),
            Align2::CENTER_CENTER,
            idx.to_string(),
            FontId::monospace(10.0),
            style.fg,
        );

        // 本机 IP 特殊高亮：无字符，仅描边 + 右上角小圆点；悬停提示中附加“本机 IP”。
        if is_local && kind != Kind::Dis {
            painter.rect_stroke(
                draw.shrink(0.9),
                1.8,
                Stroke::new(1.8, theme::c_local()),
                egui::StrokeKind::Inside,
            );
            painter.circle_filled(
                Pos2::new(draw.max.x - 4.6, draw.min.y + 4.6),
                2.0,
                theme::c_local(),
            );
        }
    }

    fn spawn_sparks(&mut self, center: Pos2, color: Color32) {
        if self.sparks.len() + 8 > SPARK_CAP {
            return;
        }
        let now = Instant::now();
        let mut items = Vec::with_capacity(8);
        for i in 0..8 {
            let angle = (i as f32 / 8.0) * std::f32::consts::TAU + self.next_rand() * 0.4;
            let dist = 16.0 + self.next_rand() * 16.0;
            let life_ms = 520.0 + self.next_rand() * 220.0;
            items.push(Spark {
                born: now,
                angle,
                dist,
                color,
                center,
                life_ms,
            });
        }
        self.sparks.extend(items);
    }

    fn draw_sparks(&mut self, ui: &egui::Ui, clip: Rect) {
        let now = Instant::now();
        self.sparks
            .retain(|s| now.duration_since(s.born).as_secs_f32() * 1000.0 < s.life_ms);
        let painter = ui.painter_at(clip);
        for s in &self.sparks {
            let elapsed_ms = now.duration_since(s.born).as_secs_f32() * 1000.0;
            let t = (elapsed_ms / s.life_ms).clamp(0.0, 1.0);
            let e = 1.0 - (1.0 - t).powi(3);
            let p = s.center + Vec2::new(s.angle.cos(), s.angle.sin()) * (s.dist * e);
            let [r, g, b, _] = s.color.to_array();
            let alpha = ((1.0 - t) * 235.0) as u8;
            let radius = (1.5 * (1.0 - 0.8 * t)).max(0.3);
            painter.circle_filled(p, radius, Color32::from_rgba_unmultiplied(r, g, b, alpha));
        }
    }
}

// ---------- 圆角斜纹填充（仅 0 / 255 使用） ----------

/// 以顺时针顺序返回圆角矩形边界点。
fn rounded_rect_points(rect: Rect, radius: f32) -> Vec<Pos2> {
    let r = radius
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5)
        .max(0.0);
    let centers = [
        (Pos2::new(rect.max.x - r, rect.min.y + r), -90.0_f32, 0.0_f32),
        (Pos2::new(rect.max.x - r, rect.max.y - r), 0.0, 90.0),
        (Pos2::new(rect.min.x + r, rect.max.y - r), 90.0, 180.0),
        (Pos2::new(rect.min.x + r, rect.min.y + r), 180.0, 270.0),
    ];
    let mut pts = Vec::with_capacity(20);
    for (c, a0, a1) in centers {
        for s in 0..=4 {
            let a = (a0 + (a1 - a0) * s as f32 / 4.0).to_radians();
            pts.push(c + Vec2::new(a.cos(), a.sin()) * r);
        }
    }
    pts
}

fn cross(a: Vec2, b: Vec2) -> f32 {
    a.x * b.y - a.y * b.x
}

/// Sutherland–Hodgman：把凸多边形 subject 裁剪到凸多边形 clip 内。
fn clip_polygon(subject: &[Pos2], clip: &[Pos2]) -> Vec<Pos2> {
    let mut area = 0.0_f32;
    for i in 0..clip.len() {
        let a = clip[i];
        let b = clip[(i + 1) % clip.len()];
        area += a.x * b.y - b.x * a.y;
    }
    let sign = if area >= 0.0 { 1.0 } else { -1.0 };
    let mut out: Vec<Pos2> = subject.to_vec();
    for i in 0..clip.len() {
        if out.is_empty() {
            break;
        }
        let a = clip[i];
        let b = clip[(i + 1) % clip.len()];
        let edge = Vec2::new(b.x - a.x, b.y - a.y);
        let inside = |p: Pos2| sign * cross(edge, Vec2::new(p.x - a.x, p.y - a.y)) >= -1e-4;
        let input = std::mem::take(&mut out);
        for j in 0..input.len() {
            let cur = input[j];
            let prev = input[(j + input.len() - 1) % input.len()];
            let cur_in = inside(cur);
            let prev_in = inside(prev);
            if cur_in != prev_in {
                let dir = Vec2::new(cur.x - prev.x, cur.y - prev.y);
                let denom = cross(dir, edge);
                if denom.abs() > 1e-6 {
                    let t = cross(Vec2::new(a.x - prev.x, a.y - prev.y), edge) / denom;
                    out.push(prev + dir * t.clamp(0.0, 1.0));
                }
            }
            if cur_in {
                out.push(cur);
            }
        }
    }
    out
}

/// 圆角矩形内填充 45° 斜纹，条纹被严格裁剪在圆角轮廓内，不会溢出到相邻格子。
fn fill_striped_rounded(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    bg: Color32,
    stripe: Color32,
) {
    painter.rect_filled(rect, radius, bg);
    let clip = rounded_rect_points(rect, radius);
    let step = 8.5_f32;
    let band = 3.8_f32;
    let h = rect.height();
    let mut k = rect.min.x - h - band;
    while k < rect.max.x + band {
        let a = Pos2::new(k + h, rect.min.y - 1.0);
        let b = Pos2::new(k, rect.max.y + 1.0);
        let dir = (b - a).normalized();
        let n = Vec2::new(-dir.y, dir.x) * (band * 0.5);
        let quad = [a + n, b + n, b - n, a - n];
        let clipped = clip_polygon(&quad, &clip);
        if clipped.len() >= 3 {
            painter.add(egui::Shape::convex_polygon(clipped, stripe, Stroke::NONE));
        }
        k += step;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn striped_clip_stays_inside_rounded_rect() {
        let rect = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::splat(24.0));
        let clip = rounded_rect_points(rect, 2.5);
        assert!(clip.len() >= 16);
        let quad = [
            Pos2::new(-5.0, -5.0),
            Pos2::new(50.0, -5.0),
            Pos2::new(50.0, 50.0),
            Pos2::new(-5.0, 50.0),
        ];
        let out = clip_polygon(&quad, &clip);
        assert!(out.len() >= 3);
        for p in out {
            assert!(p.x >= rect.min.x - 0.02 && p.x <= rect.max.x + 0.02, "x 越界: {p:?}");
            assert!(p.y >= rect.min.y - 0.02 && p.y <= rect.max.y + 0.02, "y 越界: {p:?}");
        }
    }
}
