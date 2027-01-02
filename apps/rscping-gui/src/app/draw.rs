//! 主页绘制实现（对齐 rscping-v4.html 的 592×398 布局）。

use super::{App, Highlight, Kind, OPS_MARK_POP_MS, Spark, ViewMode, theme};
use crate::config::ProbeMode;
use crate::{CELL, COLS, GAP, HOSTS, ROWS, SPARK_CAP};
use eframe::egui;
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, Sense, Stroke, Vec2,
};
use rscping_core::{ProbeOutcome, Tier, TierRules};
use crate::update::{self, UpdateStatus};
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// 头部、网格区、底栏的高度：42 + 326 + 28 = 396，窗口 398。
const HEADER_H: f32 = 42.0;
const BOARD_H: f32 = 326.0;
const FOOTER_H: f32 = 28.0;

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

fn tier_label(tier: Tier) -> &'static str {
    match tier {
        Tier::Fast => "fast",
        Tier::Medium => "medium",
        Tier::Slow => "slow",
        Tier::NoReply => "noreply",
        Tier::Suspect => "suspect",
    }
}

/// 按字符数截断，超出时以省略号结尾。
fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn build_date() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let days = secs.div_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    if m <= 2 {
        y += 1;
    }
    format!("{:04}-{:02}-{:02}", y, m, d)
}

fn spawn_external(label: &str, program: &str, args: &[String]) -> Result<(), String> {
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

fn open_github() -> Result<(), String> {
    spawn_external(
        "GitHub",
        "https://github.com/meimingziyongle/rust-cping",
        &[],
    )
}

/// 打开配置目录：文件存在时在资源管理器中选中文件，否则打开目录。
fn reveal_config() -> Result<(), String> {
    let base = std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .ok_or_else(|| "未找到 APPDATA".to_string())?;
    let dir = base.join("rscping");
    let file = dir.join("thresholds.ini");
    if file.exists() {
        let mut cmd = std::process::Command::new("explorer");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.raw_arg(format!("/select,\"{}\"", file.display()));
        }
        #[cfg(not(windows))]
        {
            cmd.arg(&dir);
        }
        cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
    } else {
        let target = if dir.is_dir() { dir } else { base };
        std::process::Command::new("explorer")
            .arg(target)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

fn link_label(ui: &mut egui::Ui, text: &str, font: FontId) -> egui::Response {
    let resp = ui.add(
        egui::Label::new(
            egui::RichText::new(text)
                .font(font)
                .color(theme::c_wire())
                .underline(),
        )
        .sense(Sense::click()),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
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

impl App {
    // ---------- 顶部控制栏 ----------
    pub(super) fn draw_header(&mut self, ui: &mut egui::Ui) {
        let width = ui.available_width();
        ui.allocate_ui_with_layout(
            Vec2::new(width, HEADER_H),
            Layout::left_to_right(Align::Center),
            |ui| {
                let full = ui.max_rect();
                ui.painter().rect_filled(full, 0.0, theme::c_win());
                ui.painter().line_segment(
                    [full.left_bottom(), full.right_bottom()],
                    Stroke::new(1.0, theme::c_line()),
                );

                ui.add_space(10.0);
                for (mode, label) in [(ViewMode::Table, "表单"), (ViewMode::Grid, "图形")] {
                    let active = self.view_mode == mode;
                    let fill = if active { theme::c_fast() } else { theme::c_input() };
                    let fg = if active { theme::c_primary_fg() } else { theme::c_dim() };
                    let btn = ui.add_sized(
                        [40.0, 22.0],
                        egui::Button::new(
                            egui::RichText::new(label)
                                .font(FontId::proportional(10.0))
                                .strong()
                                .color(fg),
                        )
                        .fill(fill),
                    );
                    if btn.clicked() {
                        self.view_mode = mode;
                    }
                    ui.add_space(4.0);
                }

                // 服务探测按钮：位于 表单 / 图形 双模式右侧，首次群 Ping 扫完前灰掉不可用。
                let can_probe = self.ops_ready && !self.ops_running;
                let probing = self.ops_running;
                let (probe_fill, probe_fg) = if can_probe {
                    (theme::c_input(), theme::c_text())
                } else if probing {
                    (theme::c_input(), theme::c_local())
                } else {
                    (
                        theme::blend(theme::c_input(), theme::c_win(), 0.55),
                        theme::blend(theme::c_dim(), theme::c_win(), 0.6),
                    )
                };
                let probe_label = if probing { "探测中" } else { "探测" };
                let probe = ui.add_sized(
                    [46.0, 22.0],
                    egui::Button::new(
                        egui::RichText::new(probe_label)
                            .font(FontId::proportional(10.0))
                            .strong()
                            .color(probe_fg),
                    )
                    .fill(probe_fill),
                );
                let probe = probe.on_hover_text(if probing {
                    "正在对存活主机探测服务…"
                } else if self.ops_ready {
                    "对存活主机探测 SSH / RDP / Telnet / HTTP / HTTPS"
                } else {
                    "先完成一次群 Ping，再探测各主机的可用服务"
                });
                if probe.clicked() && can_probe {
                    self.start_ops_detection(ui.ctx());
                }
                ui.add_space(4.0);

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(10.0);

                    // 关于按钮（有待处理更新时右上角亮小红点）
                    let has_update = self.updater.status().pending();
                    let i_btn = ui.add_sized(
                        [22.0, 22.0],
                        egui::Button::new(
                            egui::RichText::new("i").strong().color(theme::c_dim()),
                        )
                        .fill(theme::c_win()),
                    );
                    let i_rect = i_btn.rect;
                    let tip = if has_update {
                        "关于 Rscping · 有可用更新"
                    } else {
                        "关于 Rscping"
                    };
                    if i_btn.on_hover_text(tip).clicked() {
                        self.show_about = true;
                        self.about_closing_enabled = false;
                    }
                    if has_update {
                        let c = i_rect.right_top() + Vec2::new(-3.2, 3.2);
                        ui.painter().circle_filled(c, 3.6, theme::c_win());
                        ui.painter().circle_filled(c, 2.5, UPDATE_DOT);
                    }
                    ui.add_space(6.0);

                    // 停止
                    let stop_fill = if self.scanning {
                        theme::c_input()
                    } else {
                        theme::blend(theme::c_input(), theme::c_win(), 0.55)
                    };
                    let stop_fg = if self.scanning {
                        theme::c_text()
                    } else {
                        theme::blend(theme::c_dim(), theme::c_win(), 0.7)
                    };
                    let stop = ui.add_enabled(
                        self.scanning,
                        egui::Button::new(egui::RichText::new("停止").color(stop_fg)).fill(stop_fill),
                    );
                    if stop.clicked() {
                        self.stop_scan();
                    }
                    ui.add_space(4.0);

                    // 开始
                    let start_fill = if self.scanning {
                        theme::blend(theme::c_fast(), theme::c_win(), 0.35)
                    } else {
                        theme::c_fast()
                    };
                    let start_fg = if self.scanning {
                        theme::blend(theme::c_primary_fg(), theme::c_win(), 0.35)
                    } else {
                        theme::c_primary_fg()
                    };
                    let start = ui.add_enabled(
                        !self.scanning,
                        egui::Button::new(
                            egui::RichText::new("开始").strong().color(start_fg),
                        )
                        .fill(start_fill),
                    );
                    if start.on_hover_text("扫描当前 /24 网段").clicked() {
                        self.start_scan();
                    }
                    ui.add_space(6.0);

                    // 并发（带文字标签，与 IP 输入框区分）
                    ui.allocate_ui_with_layout(
                        Vec2::new(52.0, 22.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        ui.label(
                            egui::RichText::new("并发")
                                .font(FontId::proportional(9.0))
                                .color(theme::c_dim()),
                        );
                        let conc = ui
                            .add_sized(
                                [30.0, 20.0],
                                egui::DragValue::new(&mut self.concurrency)
                                    .range(8..=128)
                                    .speed(1),
                            )
                            .on_hover_text("并发");
                        let _ = conc;
                    },
                    );
                    ui.add_space(4.0);

                    // 超时
                    ui.allocate_ui_with_layout(
                        Vec2::new(52.0, 22.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        ui.label(
                            egui::RichText::new("超时")
                                .font(FontId::proportional(9.0))
                                .color(theme::c_dim()),
                        );
                        let timeout = ui
                            .add_sized(
                                [30.0, 20.0],
                                egui::DragValue::new(&mut self.timeout_ms)
                                    .range(100..=3000)
                                    .speed(10),
                            )
                            .on_hover_text("探测超时 ms（非状态区间）");
                        let _ = timeout;
                    },
                    );
                    ui.add_space(6.0);

                    // 三段 IP 输入（Windows 控制面板式交互）：每段都是与「超时 / 并发」同款的独立小框，
                    // 总宽 = 22*3 + 4*2 = 74。
                    self.draw_ip_input(ui);
                    ui.add_space(6.0);

                    // 网卡设备选择（芯片 logo 居中，点击展开下拉列表）
                    let nics = self.nics.to_vec();
                    let nic_resp = egui::ComboBox::from_id_salt("nic_selector")
                        .width(38.0)
                        .height(260.0)
                        .selected_text("")
                        .icon(|_, _, _, _| {})
                        .show_ui(ui, |ui| {
                            ui.set_min_width(190.0);
                            ui.label(
                                egui::RichText::new("本机网卡 / 更多")
                                    .small()
                                    .color(theme::c_dim()),
                            );
                            ui.separator();
                            if nics.is_empty() {
                                ui.label(
                                    egui::RichText::new("未发现可用 IPv4 网卡")
                                        .small()
                                        .color(theme::c_dim()),
                                );
                            }
                            for nic in &nics {
                                let label = if nic.is_default {
                                    format!("{}（当前）", nic.label())
                                } else {
                                    nic.label()
                                };
                                if ui.button(label).clicked() {
                                    self.set_nic(&nic.prefix_text());
                                    ui.close();
                                }
                            }
                        })
                        .response;
                    theme::draw_nic_icon(
                        ui,
                        nic_resp.rect,
                        ui.visuals().widgets.inactive.fg_stroke.color,
                    );
                    nic_resp.on_hover_text("本机网卡 / 更多");
                });
            },
        );
    }

    // ---------- IP 三段输入（Windows 控制面板交互） ----------
    fn seg_push(&mut self, fi: usize, ch: char) {
        if self.seg_select {
            self.segs[fi].clear();
            self.seg_select = false;
        }
        if self.segs[fi].len() >= 3 {
            return;
        }
        self.segs[fi].push(ch);
        self.on_prefix_changed();
        if self.segs[fi].len() == 3 {
            self.normalize_seg(fi);
            if fi < 2 {
                self.seg_focus = Some(fi + 1);
                self.seg_select = true;
            }
        }
    }

    fn seg_commit_jump(&mut self, fi: usize) {
        self.normalize_seg(fi);
        if fi < 2 {
            self.seg_focus = Some(fi + 1);
            self.seg_select = true;
        } else {
            self.seg_focus = None;
            self.seg_select = false;
        }
    }

    fn seg_backspace(&mut self, fi: usize) {
        if self.seg_select {
            self.seg_select = false;
            if !self.segs[fi].is_empty() {
                self.segs[fi].clear();
                self.on_prefix_changed();
            }
        } else if self.segs[fi].pop().is_some() {
            self.on_prefix_changed();
        } else if fi > 0 {
            self.seg_focus = Some(fi - 1);
            self.seg_select = true;
        }
    }

    fn seg_move(&mut self, fi: usize, dir: i32) {
        self.normalize_seg(fi);
        let next = if dir < 0 { fi.saturating_sub(1) } else { (fi + 1).min(2) };
        self.seg_focus = Some(next);
        self.seg_select = true;
    }

    fn seg_step(&mut self, fi: usize, delta: i32) {
        self.seg_select = false;
        let cur: i32 = self.segs[fi].parse().unwrap_or(0);
        let n = (cur + delta).clamp(0, 255);
        self.segs[fi] = n.to_string();
        self.on_prefix_changed();
    }

    pub(super) fn draw_ip_input(&mut self, ui: &mut egui::Ui) {
        let seg_w = 24.0_f32;
        let gap = 4.0_f32;
        let h = 20.0_f32;
        let total = seg_w * 3.0 + gap * 2.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(total, h), Sense::hover());
        let seg_rect = |i: usize| {
            Rect::from_min_size(
                Pos2::new(rect.min.x + i as f32 * (seg_w + gap), rect.min.y),
                Vec2::new(seg_w, h),
            )
        };

        let pointer = ui.input(|i| i.pointer.interact_pos());
        let clicked = if ui.input(|i| i.pointer.primary_clicked()) { pointer } else { None };
        let mut hit: Option<usize> = None;
        if let Some(p) = clicked {
            for i in 0..3 {
                if seg_rect(i).contains(p) {
                    hit = Some(i);
                }
            }
        }
        if let Some(i) = hit {
            self.seg_focus = Some(i);
            self.seg_select = true;
        } else if clicked.is_some()
            && let Some(f) = self.seg_focus.take()
        {
            self.normalize_seg(f);
            self.seg_select = false;
        }

        if let Some(fi) = self.seg_focus {
            let events = ui.input(|i| i.events.clone());
            let mut blur = false;
            for ev in events {
                match ev {
                    egui::Event::Text(text) => {
                        for ch in text.chars() {
                            if ch.is_ascii_digit() {
                                self.seg_push(fi, ch);
                            } else if ch == '.' || ch == '。' {
                                self.seg_commit_jump(fi);
                            }
                        }
                    }
                    egui::Event::Key { key, pressed: true, .. } => match key {
                        egui::Key::Backspace => self.seg_backspace(fi),
                        egui::Key::Delete => self.seg_select = false,
                        egui::Key::Enter | egui::Key::Tab => {
                            self.seg_commit_jump(fi);
                            if fi == 2 {
                                blur = true;
                            }
                        }
                        egui::Key::ArrowLeft => self.seg_move(fi, -1),
                        egui::Key::ArrowRight => self.seg_move(fi, 1),
                        egui::Key::ArrowUp => self.seg_step(fi, 1),
                        egui::Key::ArrowDown => self.seg_step(fi, -1),
                        egui::Key::Escape => blur = true,
                        _ => {}
                    },
                    _ => {}
                }
            }
            if blur {
                if let Some(f) = self.seg_focus.take() {
                    self.normalize_seg(f);
                }
                self.seg_select = false;
            }
        }

        let painter = ui.painter();
        for i in 0..3 {
            let r = seg_rect(i);
            let focused = self.seg_focus == Some(i);
            // 与「超时 / 并发」数值框同款的小圆角框：浅灰蓝填充 + 1px 描边，聚焦时描边变蓝。
            painter.rect_filled(r, 4.0, theme::c_input());
            painter.rect_stroke(
                r,
                4.0,
                Stroke::new(
                    1.0,
                    if focused {
                        theme::c_wire()
                    } else {
                        theme::c_widget_border()
                    },
                ),
                egui::StrokeKind::Inside,
            );
            let text = self.segs[i].clone();
            let font = FontId::monospace(11.0);
            let galley = painter.layout_no_wrap(text.clone(), font.clone(), theme::c_text());
            let gsize = galley.size();
            let tx = r.center().x - gsize.x * 0.5;
            let ty = r.center().y - gsize.y * 0.5;
            if focused && self.seg_select && !text.is_empty() {
                painter.rect_filled(
                    Rect::from_min_size(
                        Pos2::new(tx - 1.0, r.min.y + 2.0),
                        Vec2::new(gsize.x + 2.0, r.height() - 4.0),
                    ),
                    2.0,
                    theme::c_wire_on_bg(),
                );
            }
            painter.galley(Pos2::new(tx, ty), galley, theme::c_text());
            if focused && !self.seg_select {
                let caret_x = tx + painter.layout_no_wrap(text, font, theme::c_text()).size().x + 1.0;
                painter.line_segment(
                    [
                        Pos2::new(caret_x, r.min.y + 3.0),
                        Pos2::new(caret_x, r.max.y - 3.0),
                    ],
                    Stroke::new(1.0, theme::c_wire()),
                );
            }
            if i < 2 {
                painter.text(
                    Pos2::new(r.max.x + gap * 0.5, r.center().y),
                    Align2::CENTER_CENTER,
                    ".",
                    FontId::monospace(11.0),
                    theme::c_dim(),
                );
            }
        }
    }

    // ---------- 网格 ----------
    pub(super) fn draw_matrix(&mut self, ui: &mut egui::Ui) {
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
        for slot in 0..(COLS * ROWS) {
            if slot >= HOSTS {
                break;
            }
            let row = slot / COLS;
            let col = slot % COLS;
            let rect = Rect::from_min_size(
                origin
                    + Vec2::new(
                        col as f32 * (CELL + GAP),
                        row as f32 * (CELL + GAP),
                    ),
                Vec2::splat(CELL),
            );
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
            let col = idx % COLS;
            let row = idx / COLS;
            let rect = Rect::from_min_size(
                origin + Vec2::new(col as f32 * (CELL + GAP), row as f32 * (CELL + GAP)),
                Vec2::splat(CELL),
            );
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
        let row = idx / COLS;
        let col = idx % COLS;
        let rect = Rect::from_min_size(
            origin
                + Vec2::new(
                    col as f32 * (CELL + GAP),
                    row as f32 * (CELL + GAP),
                ),
            Vec2::splat(CELL),
        );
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
        let is_local = ip
            .parse::<Ipv4Addr>()
            .map(|a| self.local_ips.contains(&a))
            .unwrap_or(false);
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
            Some((bg, stripe)) => {
                fill_striped_rounded(painter, draw, 2.5, bg, stripe);
                if let Some(inset) = style.inset {
                    painter.rect_stroke(
                        draw.shrink(0.5),
                        2.0,
                        Stroke::new(1.0, inset),
                        egui::StrokeKind::Inside,
                    );
                }
                if kind == Kind::Dis && hovered {
                    painter.rect_stroke(
                        draw.shrink(0.5),
                        2.0,
                        Stroke::new(1.0, theme::c_widget_border_hover()),
                        egui::StrokeKind::Inside,
                    );
                }
            }
            None => {
                painter.rect_filled(draw, 2.5, style.bg);
                if let Some(inset) = style.inset {
                    painter.rect_stroke(
                        draw.shrink(0.5),
                        2.0,
                        Stroke::new(1.0, inset),
                        egui::StrokeKind::Inside,
                    );
                }
            }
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

    // ---------- 表单模式 ----------
    pub(super) fn draw_table(&mut self, ui: &mut egui::Ui) {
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
                let local = ip
                    .parse::<Ipv4Addr>()
                    .map(|a| self.local_ips.contains(&a))
                    .unwrap_or(false);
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

    // ---------- 底部状态栏 ----------
    pub(super) fn draw_footer(&mut self, ui: &mut egui::Ui) {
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

    // ---------- 关于窗口 ----------
    pub(super) fn draw_about(&mut self, ctx: &egui::Context) {
        if !self.show_about {
            self.about_closing_enabled = false;
            return;
        }

        let can_close = self.about_closing_enabled;
        self.about_closing_enabled = true;
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));

        // 更新状态在窗口绘制前取快照；按钮点击先记录为动作，窗口关闭后再执行。
        let status = self.updater.status();
        let pending = status.pending();
        let now = ctx.input(|i| i.time) as f32;
        // 有更新时关于页 logo 上的红点做呼吸闪烁（幅度 0.45~1.0）。
        let pulse = 0.55 + 0.45 * (now * 3.6).sin();
        let logo = self.logo_tex.clone();
        let mut action: Option<AboutAction> = None;

        let frame = egui::Frame::new()
            .fill(theme::c_dialog())
            .stroke(Stroke::new(1.0, theme::c_line()))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(20, 11))
            .shadow(egui::epaint::Shadow {
                offset: [0, 12],
                blur: 32,
                spread: 0,
                color: Color32::from_black_alpha(48),
            });

        let window = egui::Window::new("关于 Rscping")
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(400.0);

                // 背景装饰：作者 GitHub 头像贴卡片右缘（圆心略出右缘），超出窗口的
                // 部分随窗口裁切；贴图已烘焙圆形裁切与右浓左淡渐隐，垫在文字底层。
                let avatar = self.avatar_tex.clone();
                let inner = ui.max_rect();
                let clip = inner.expand2(egui::vec2(20.0, 11.0));
                let av_rect = egui::Rect::from_min_size(
                    Pos2::new(clip.right() - 120.0, clip.top() + 5.0),
                    Vec2::splat(256.0),
                );
                ui.painter().with_clip_rect(clip).image(
                    avatar.id(),
                    av_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );

                // 顶部：应用 logo + 名称 + 版本；有更新时 logo 右下角红点闪烁。
                ui.horizontal(|ui| {
                    let size = 48.0;
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
                    ui.painter().image(
                        logo.id(),
                        rect,
                        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    if pending {
                        let c = rect.right_bottom() - Vec2::new(1.0, 1.0);
                        ui.painter().circle_filled(c, 8.0, theme::c_dialog());
                        ui.painter()
                            .circle_filled(c, 5.4, UPDATE_DOT.gamma_multiply(pulse));
                    }
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.add_space(3.0);
                        ui.label(
                            egui::RichText::new("rscping")
                                .font(FontId::proportional(18.0))
                                .strong()
                                .color(theme::c_text()),
                        );
                        ui.add_space(1.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "v{} · Windows 群 Ping 工具",
                                env!("CARGO_PKG_VERSION")
                            ))
                            .font(FontId::proportional(11.0))
                            .color(theme::c_dim()),
                        );
                        ui.add_space(1.0);
                        ui.label(
                            egui::RichText::new("一屏看清整段局域网")
                                .font(FontId::proportional(11.0))
                                .color(theme::c_dim2()),
                        );
                    });
                });
                ui.add_space(8.0);
                egui::Grid::new("about_grid")
                    .num_columns(2)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        let small = FontId::proportional(12.0);
                        let mono = FontId::monospace(11.0);
                        let rows: [(&str, String); 6] = [
                            ("作者", "meimingziyongle + deepseek".into()),
                            ("灵感来源", "CPing 0.9（唐开春，2004）".into()),
                            ("技术栈", "Rust · egui · winping-rs · tokio".into()),
                            ("构建日期", build_date()),
                            ("版本", env!("CARGO_PKG_VERSION").to_string()),
                            ("配置", "%APPDATA%\\rscping\\thresholds.ini".into()),
                        ];
                        for (k, v) in rows {
                            ui.add_sized(
                                [78.0, 17.0],
                                egui::Label::new(
                                    egui::RichText::new(k).font(small.clone()).color(theme::c_dim()),
                                ),
                            );
                            match k {
                                "作者" => {
                                    if link_label(ui, &v, mono.clone()).clicked() {
                                        let _ = open_github();
                                    }
                                }
                                "配置" => {
                                    if link_label(ui, &v, mono.clone()).clicked() {
                                        let _ = reveal_config();
                                    }
                                }
                                // 版本号可点击：手动触发一次更新检查。
                                "版本" => {
                                    if link_label(ui, &v, mono.clone())
                                        .on_hover_text("点击立即检测更新")
                                        .clicked()
                                    {
                                        action = Some(AboutAction::CheckUpdate);
                                    }
                                }
                                _ => {
                                    ui.add(egui::Label::new(
                                        egui::RichText::new(v)
                                            .font(mono.clone())
                                            .color(theme::c_text_soft()),
                                    ));
                                }
                            }
                            ui.end_row();
                        }
                    });

                ui.add_space(6.0);
                about_separator(ui);
                ui.add_space(6.0);
                // 更新区域：启动时检查一次；仅在用户点击后才下载，下载完成后提示替换。
                match &status {
                    UpdateStatus::Checking => {
                        ui.label(
                            egui::RichText::new("正在检查更新…")
                                .font(FontId::proportional(11.0))
                                .color(theme::c_dim()),
                        );
                    }
                    UpdateStatus::UpToDate => {
                        ui.label(
                            egui::RichText::new(format!(
                                "已是最新版本（v{}）",
                                env!("CARGO_PKG_VERSION")
                            ))
                            .font(FontId::proportional(11.0))
                            .color(theme::c_dim()),
                        );
                    }
                    UpdateStatus::Unavailable => {
                        ui.label(
                            egui::RichText::new("未获取到更新信息 · 离线不影响使用")
                                .font(FontId::proportional(11.0))
                                .color(theme::c_dim2()),
                        );
                    }
                    UpdateStatus::Available(info) => {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("发现新版本 v{}", info.version))
                                    .font(FontId::proportional(13.0))
                                    .strong()
                                    .color(theme::c_fast()),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let mb = info.size as f64 / (1024.0 * 1024.0);
                                ui.label(
                                    egui::RichText::new(format!("{mb:.1} MB"))
                                        .font(FontId::monospace(10.5))
                                        .color(theme::c_dim2()),
                                );
                            });
                        });
                        if !info.notes.is_empty() {
                            ui.add_space(3.0);
                            // 发行说明可能很长：限定高度可滚动，保证关于窗口不超出 592×398 主窗口。
                            egui::ScrollArea::vertical()
                                .id_salt("about_release_notes")
                                .max_height(46.0)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&info.notes)
                                                .font(FontId::proportional(10.5))
                                                .color(theme::c_text_soft()),
                                        )
                                        .wrap_mode(egui::TextWrapMode::Wrap),
                                    );
                                });
                        }
                        ui.add_space(7.0);
                        ui.horizontal(|ui| {
                            if about_button(ui, "立即更新", true) {
                                action = Some(AboutAction::Download);
                            }
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new("下载完成后提示替换并重启")
                                    .font(FontId::proportional(10.5))
                                    .color(theme::c_dim2()),
                            );
                        });
                    }
                    UpdateStatus::Downloading { info, downloaded } => {
                        let total = info.size.max(1) as f64;
                        let frac = (*downloaded as f64 / total).clamp(0.0, 1.0) as f32;
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("正在下载 v{}…", info.version))
                                    .font(FontId::proportional(11.5))
                                    .color(theme::c_text()),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    egui::RichText::new(format!("{:.0}%", frac * 100.0))
                                        .font(FontId::monospace(10.5))
                                        .color(theme::c_dim()),
                                );
                            });
                        });
                        ui.add_space(6.0);
                        about_progress(ui, frac);
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "{:.1} / {:.1} MB · 下载完成后校验 SHA-256",
                                *downloaded as f64 / (1024.0 * 1024.0),
                                total / (1024.0 * 1024.0)
                            ))
                            .font(FontId::proportional(10.5))
                            .color(theme::c_dim2()),
                        );
                    }
                    UpdateStatus::Ready { info, file } => {
                        ui.label(
                            egui::RichText::new(format!("更新包已下载完成：v{}", info.version))
                                .font(FontId::proportional(12.5))
                                .strong()
                                .color(theme::c_fast()),
                        );
                        ui.add_space(3.0);
                        ui.label(
                            egui::RichText::new("是否立即替换当前程序包并重启？")
                                .font(FontId::proportional(11.5))
                                .color(theme::c_text()),
                        );
                        ui.add_space(3.0);
                        ui.label(
                            egui::RichText::new("替换会关闭当前程序，重启后新版本生效。")
                                .font(FontId::proportional(10.5))
                                .color(theme::c_dim2()),
                        );
                        ui.add_space(9.0);
                        ui.horizontal(|ui| {
                            if about_button(ui, "替换并重启", true) {
                                action = Some(AboutAction::Apply(file.clone()));
                            }
                            ui.add_space(6.0);
                            if about_button(ui, "稍后", false) {
                                action = Some(AboutAction::CloseAbout);
                            }
                        });
                    }
                    UpdateStatus::Failed { info, message } => {
                        ui.label(
                            egui::RichText::new(format!("v{} 更新失败", info.version))
                                .font(FontId::proportional(11.5))
                                .strong()
                                .color(theme::c_warn()),
                        );
                        ui.add_space(3.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(message.as_str())
                                    .font(FontId::proportional(11.0))
                                    .color(theme::c_text_soft()),
                            )
                            .wrap_mode(egui::TextWrapMode::Wrap),
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if about_button(ui, "重试下载", false) {
                                action = Some(AboutAction::Download);
                            }
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new("可稍后重试，不影响离线使用")
                                    .font(FontId::proportional(10.5))
                                    .color(theme::c_dim2()),
                            );
                        });
                    }
                }
            });

        let about_rect = window.map(|w| w.response.rect);
        let outside = ctx.input(|i| {
            if !i.pointer.primary_clicked() {
                return false;
            }
            let Some(pos) = i.pointer.interact_pos() else {
                return false;
            };
            about_rect.is_some_and(|r| !r.contains(pos))
        });

        // 无关闭按钮、无提示语：点击窗口外任意位置或按 Esc 即自动关闭。
        if esc || (can_close && outside) {
            self.show_about = false;
            self.about_closing_enabled = false;
            self.set_notice("已关闭关于窗口");
        }

        match action {
            Some(AboutAction::Download) => self.updater.start_download(),
            Some(AboutAction::CheckUpdate) => self.updater.spawn_check(),
            Some(AboutAction::Apply(file)) => match update::apply_and_restart(&file) {
                Ok(()) => std::process::exit(0),
                Err(e) => self.set_notice(format!("替换失败：{e}")),
            },
            Some(AboutAction::CloseAbout) => {
                self.show_about = false;
                self.about_closing_enabled = false;
                self.set_notice("更新包已下载，可稍后在「关于」里替换");
            }
            None => {}
        }

        // 关于页打开且存在更新时，为红点呼吸动画持续补帧（页面关闭即停止，不占空闲帧）。
        if pending {
            ctx.request_repaint_after(Duration::from_millis(40));
        }
    }

    // ---------- Toast ----------
    pub(super) fn draw_toast(&mut self, ctx: &egui::Context) {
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
fn menu_item(ui: &mut egui::Ui, label: &str) -> egui::Response {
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

/// 「关于」入口与关于页 logo 上提示更新的红点颜色（与品牌色系协调的珊瑚红）。
const UPDATE_DOT: Color32 = Color32::from_rgb(0xE8, 0x55, 0x4D);

/// 关于页里点击后需要执行的更新动作。
enum AboutAction {
    Download,
    Apply(PathBuf),
    CloseAbout,
    CheckUpdate,
}

/// 关于页按钮：主按钮用品牌绿底，次按钮用输入框底色。
fn about_button(ui: &mut egui::Ui, label: &str, primary: bool) -> bool {
    let (fill, fg) = if primary {
        (theme::c_fast(), theme::c_primary_fg())
    } else {
        (theme::c_input(), theme::c_text())
    };
    ui.add(
        egui::Button::new(
            egui::RichText::new(label)
                .font(FontId::proportional(12.0))
                .strong()
                .color(fg),
        )
        .fill(fill)
        .min_size(Vec2::new(0.0, 22.0)),
    )
    .clicked()
}

/// 关于页分隔线。
fn about_separator(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::c_line());
}

/// 下载进度条（细条，品牌绿填充）。
fn about_progress(ui: &mut egui::Ui, frac: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
    ui.painter().rect_filled(rect, 3.0, theme::c_input());
    if frac > 0.0 {
        let filled = Rect::from_min_size(
            rect.min,
            Vec2::new((rect.width() * frac).max(6.0), rect.height()),
        );
        ui.painter().rect_filled(filled, 3.0, theme::c_fast());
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
