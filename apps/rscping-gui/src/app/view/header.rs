//! 顶部控制栏：视图切换、探测 / 开始 / 停止、并发 / 超时、三段 IP 输入与网卡选择。

use super::super::{App, ViewMode, theme};
use super::HEADER_H;
use super::about::UPDATE_DOT;
use eframe::egui;
use egui::{Align, Align2, FontId, Layout, Pos2, Rect, Sense, Stroke, Vec2};

/// 带文字标签的小号整数输入框（并发 / 超时）。
fn drag_field<T: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut T,
    range: std::ops::RangeInclusive<T>,
    speed: f64,
    tip: &str,
) {
    ui.allocate_ui_with_layout(
        Vec2::new(52.0, 22.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.label(
                egui::RichText::new(label)
                    .font(FontId::proportional(9.0))
                    .color(theme::c_dim()),
            );
            ui.add_sized(
                [30.0, 20.0],
                egui::DragValue::new(value).range(range).speed(speed),
            )
            .on_hover_text(tip);
        },
    );
}

impl App {
    // ---------- 顶部控制栏 ----------
    pub(in crate::app) fn draw_header(&mut self, ui: &mut egui::Ui) {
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
                    drag_field(ui, "并发", &mut self.concurrency, 8..=128, 1.0, "并发");
                    ui.add_space(4.0);

                    // 超时
                    drag_field(
                        ui,
                        "超时",
                        &mut self.timeout_ms,
                        100..=3000,
                        10.0,
                        "探测超时 ms（非状态区间）",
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

    pub(in crate::app) fn draw_ip_input(&mut self, ui: &mut egui::Ui) {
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
}
