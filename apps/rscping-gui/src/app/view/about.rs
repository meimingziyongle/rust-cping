//! 关于窗口：品牌信息、配置入口与自动更新流程。

use super::super::{App, theme};
use super::{link_label, spawn_external};
use crate::update::{self, APP_VERSION, UpdateStatus};
use crate::util::utc_date;
use eframe::egui;
use egui::{Align, Align2, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, Sense, Stroke, Vec2};
use std::path::PathBuf;
use std::time::Duration;

impl App {
    // ---------- 关于窗口 ----------
    pub(in crate::app) fn draw_about(&mut self, ctx: &egui::Context) {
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
                            egui::RichText::new(format!("v{APP_VERSION} · Windows 群 Ping 工具"))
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
                            ("构建日期", utc_date()),
                            ("版本", APP_VERSION.to_string()),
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
                            egui::RichText::new(format!("已是最新版本（v{APP_VERSION}）"))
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

/// 「关于」入口与关于页 logo 上提示更新的红点颜色（与品牌色系协调的珊瑚红）。
pub(super) const UPDATE_DOT: Color32 = Color32::from_rgb(0xE8, 0x55, 0x4D);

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
