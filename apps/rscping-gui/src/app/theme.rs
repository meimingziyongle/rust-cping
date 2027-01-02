//! 配色、字体与自绘图标。
//! 支持日间白色 / 夜间深色两套色板，按 Windows 应用主题实时切换。

use super::{Highlight, Kind};
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

static DARK: AtomicBool = AtomicBool::new(false);
static FONTS_INSTALLED: AtomicBool = AtomicBool::new(false);

pub(crate) fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

pub(crate) fn set_dark(dark: bool) {
    DARK.store(dark, Ordering::Relaxed);
}

/// 日间 / 夜间成对色板：一处声明同时生成取色函数，按当前主题二选一。
macro_rules! palette {
    ($( $(#[$doc:meta])* $name:ident: $light:expr => $dark:expr; )*) => {
        $(
            $(#[$doc])*
            pub(crate) fn $name() -> Color32 {
                pick($light, $dark)
            }
        )*
    };
}

macro_rules! rgb {
    ($($v:expr),+) => {
        Color32::from_rgb($($v),+)
    };
}

palette! {
    c_win: rgb!(255, 255, 255) => rgb!(12, 18, 25);
    c_board: rgb!(246, 248, 251) => rgb!(8, 13, 19);
    c_line: rgb!(226, 232, 240) => rgb!(26, 37, 50);
    c_input: rgb!(243, 245, 249) => rgb!(10, 16, 23);
    c_input_hover: rgb!(233, 238, 245) => rgb!(15, 23, 33);
    c_widget_border: rgb!(203, 213, 225) => rgb!(30, 42, 57);
    c_widget_border_hover: rgb!(148, 163, 184) => rgb!(47, 66, 86);
    c_dialog: rgb!(255, 255, 255) => rgb!(13, 20, 28);
    c_menu_hover: rgb!(238, 243, 249) => rgb!(22, 32, 44);
    c_toast_bg: rgb!(31, 41, 55) => rgb!(22, 32, 44);
    c_toast_border: rgb!(51, 65, 85) => rgb!(38, 56, 74);
    c_toast_text: rgb!(248, 250, 252) => rgb!(201, 214, 227);
    c_text: rgb!(30, 41, 59) => rgb!(201, 214, 227);
    c_text_soft: rgb!(51, 65, 85) => rgb!(185, 198, 212);
    c_text_soft2: rgb!(71, 85, 105) => rgb!(159, 179, 200);
    c_dim: rgb!(100, 116, 139) => rgb!(93, 111, 130);
    c_dim2: rgb!(148, 163, 184) => rgb!(107, 124, 144);
    c_fast: rgb!(22, 163, 74) => rgb!(31, 214, 127);
    c_med: rgb!(245, 158, 11) => rgb!(242, 185, 59);
    c_slow: rgb!(124, 92, 240) => rgb!(138, 114, 240);
    c_fast_fg: rgb!(4, 39, 22) => rgb!(4, 23, 13);
    c_med_fg: rgb!(58, 36, 0) => rgb!(28, 20, 0);
    c_slow_fg: rgb!(22, 10, 64) => rgb!(11, 7, 32);
    c_nore: rgb!(229, 235, 242) => rgb!(27, 37, 49);
    c_nore_fg: rgb!(122, 136, 154) => rgb!(77, 93, 112);
    c_wire: rgb!(37, 99, 235) => rgb!(59, 130, 246);
    c_wire_on_bg: rgb!(232, 240, 254) => rgb!(14, 27, 44);
    c_wire_on_border: rgb!(147, 180, 245) => rgb!(38, 77, 134);
    c_primary_fg: rgb!(4, 31, 17) => rgb!(4, 23, 13);
    c_warn: rgb!(220, 38, 38) => rgb!(248, 113, 113);
    c_legend_nore: rgb!(148, 163, 184) => rgb!(74, 90, 108);
    c_active_fill: rgb!(220, 247, 232) => rgb!(18, 50, 34);
    c_local: rgb!(37, 99, 235) => rgb!(96, 165, 250);
    /// 服务标识外圈描边色（浅色白 / 深色浅蓝白），在彩色格子上都清晰。
    c_bubble: rgb!(255, 255, 255) => rgb!(226, 236, 250);
    /// 服务标识主色（青绿）：与蓝「本机 IP」角标区分开。
    c_service: rgb!(13, 148, 136) => rgb!(45, 212, 191);
    /// 连续 Ping 键帽风：键帽亮面 / 键帽暗面。
    c_key_hi: rgb!(248, 251, 250) => rgb!(40, 58, 82);
    c_key_lo: rgb!(226, 235, 231) => rgb!(24, 37, 57);
    /// 空闲格子 / 未激活键帽底色。
    c_idle_bg: rgb!(238, 242, 247) => rgb!(16, 25, 35);
    // ---------- 单元格底色（对齐 v4 预览的 data-kind） ----------
    c_dis_bg: rgb!(236, 241, 246) => rgb!(11, 17, 24);
    c_dis_fg: rgb!(176, 188, 203) => rgb!(36, 49, 65);
    c_dis_stripe_a: rgb!(234, 239, 245) => rgb!(11, 17, 24);
    c_dis_stripe_b: rgb!(246, 249, 252) => rgb!(14, 21, 29);
    c_dis_glow: rgb!(208, 218, 230) => rgb!(36, 49, 65);
    c_idle_fg: rgb!(124, 139, 160) => rgb!(58, 74, 92);
    c_idle_glow: rgb!(190, 202, 218) => rgb!(49, 65, 79);
    c_scan_a: rgb!(219, 234, 254) => rgb!(13, 39, 57);
    c_scan_b: rgb!(147, 197, 253) => rgb!(21, 72, 102);
    c_scan_fg: rgb!(29, 78, 216) => rgb!(156, 199, 232);
    c_scan_glow: rgb!(96, 165, 250) => rgb!(58, 144, 208);
    c_suspect_bg: rgb!(224, 100, 30) => rgb!(230, 100, 30);
    c_suspect_fg: rgb!(34, 14, 0) => rgb!(16, 8, 0);
}

fn pick(light: Color32, dark: Color32) -> Color32 {
    if is_dark() { dark } else { light }
}

/// 读取 Windows 应用主题：`AppsUseLightTheme == 0` 表示深色。
#[cfg(windows)]
pub(crate) fn system_prefers_dark() -> Option<bool> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let value: Vec<u16> = "AppsUseLightTheme"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut data: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut data as *mut u32).cast(),
            &mut size,
        )
    };
    (rc == 0).then_some(data == 0)
}

#[cfg(not(windows))]
pub(crate) fn system_prefers_dark() -> Option<bool> {
    None
}

pub(crate) fn c_key_shadow() -> Color32 {
    pick(
        Color32::from_rgba_unmultiplied(45, 65, 80, 56),
        Color32::from_rgba_unmultiplied(0, 0, 0, 140),
    )
}

pub(crate) fn c_row_flash() -> Color32 {
    if is_dark() {
        Color32::from_rgba_unmultiplied(120, 180, 255, 26)
    } else {
        Color32::from_rgba_unmultiplied(59, 130, 246, 22)
    }
}

/// 单元格的最终绘制样式（已叠加高亮态）。
#[derive(Debug, Clone, Copy)]
pub(super) struct CellStyle {
    pub bg: Color32,
    pub fg: Color32,
    /// 内描边（模拟 CSS box-shadow: inset 0 0 0 1px）。
    pub inset: Option<Color32>,
    /// 0 / 255 的斜纹双色。
    pub stripes: Option<(Color32, Color32)>,
    pub glow: Color32,
}

impl CellStyle {
    /// 无描边纯色格，`glow` 为悬停光晕色。
    fn plain(bg: Color32, fg: Color32, glow: Color32) -> Self {
        Self { bg, fg, inset: None, stripes: None, glow }
    }

    /// 底色同时作为光晕色（在线三档与异常格）。
    fn same_glow(bg: Color32, fg: Color32) -> Self {
        Self::plain(bg, fg, bg)
    }

    /// 带内描边的高亮格（异常 / 离线时使用），光晕沿用原样式的 `glow`。
    fn outlined(bg: Color32, fg: Color32, inset: Color32, glow: Color32) -> Self {
        Self { bg, fg, inset: Some(inset), stripes: None, glow }
    }
}

pub(super) fn palette() -> [Color32; 4] {
    [c_fast(), c_med(), c_slow(), c_legend_nore()]
}

/// 把颜色按比例混合到背景色，近似 CSS opacity。
fn blend_over(fg: Color32, bg: Color32, a: f32) -> Color32 {
    let f = fg.to_array();
    let b = bg.to_array();
    let m = |i: usize| (f[i] as f32 * a + b[i] as f32 * (1.0 - a)).round() as u8;
    Color32::from_rgb(m(0), m(1), m(2))
}

/// 按 t 在两个颜色之间线性插值（t=0 取 a，t=1 取 b）。
pub(super) fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let x = a.to_array();
    let y = b.to_array();
    let m = |i: usize| (x[i] as f32 + (y[i] as f32 - x[i] as f32) * t).round() as u8;
    Color32::from_rgb(m(0), m(1), m(2))
}

fn base_style(kind: Kind, time: f64) -> CellStyle {
    match kind {
        Kind::Dis => CellStyle {
            bg: c_dis_bg(),
            fg: c_dis_fg(),
            inset: None,
            stripes: Some((c_dis_stripe_a(), c_dis_stripe_b())),
            glow: c_dis_glow(),
        },
        Kind::Idle => CellStyle::plain(c_idle_bg(), c_idle_fg(), c_idle_glow()),
        Kind::Scan => {
            let wave = 0.5 + 0.5 * (time * std::f64::consts::TAU / 0.85).sin() as f32;
            CellStyle {
                bg: blend(c_scan_a(), c_scan_b(), wave),
                fg: c_scan_fg(),
                inset: None,
                stripes: None,
                glow: c_scan_glow(),
            }
        }
        Kind::Fast => CellStyle::same_glow(c_fast(), c_fast_fg()),
        Kind::Medium => CellStyle::same_glow(c_med(), c_med_fg()),
        Kind::Slow => CellStyle::same_glow(c_slow(), c_slow_fg()),
        Kind::NoReply => CellStyle::plain(c_nore(), c_nore_fg(), c_legend_nore()),
        Kind::Suspect => CellStyle::same_glow(c_suspect_bg(), c_suspect_fg()),
    }
}

fn dim_style(glow: Color32) -> CellStyle {
    let board = c_board();
    let (bg, fg) = if is_dark() {
        (Color32::from_rgb(12, 19, 27), Color32::from_rgb(38, 50, 64))
    } else {
        (Color32::from_rgb(241, 244, 249), Color32::from_rgb(186, 197, 212))
    };
    CellStyle {
        bg: blend_over(bg, board, 0.55),
        fg: blend_over(fg, board, 0.55),
        inset: None,
        stripes: None,
        glow,
    }
}

/// 无响应格在高亮（离线 / 异常）态下的描边样式。
fn nore_outlined(glow: Color32) -> CellStyle {
    CellStyle::outlined(
        pick(rgb!(205, 216, 230), rgb!(34, 48, 62)),
        pick(rgb!(51, 65, 85), rgb!(159, 179, 200)),
        pick(rgb!(148, 163, 184), rgb!(59, 77, 96)),
        glow,
    )
}

/// 按高亮状态（对齐预览的 data-hl 规则）计算最终样式。
pub(super) fn cell_style(kind: Kind, hl: Highlight, time: f64) -> CellStyle {
    let base = base_style(kind, time);
    match hl {
        Highlight::None => base,
        Highlight::Online => match kind {
            Kind::Fast | Kind::Medium | Kind::Slow => base,
            _ => dim_style(base.glow),
        },
        Highlight::Offline => match kind {
            Kind::NoReply => nore_outlined(base.glow),
            _ => dim_style(base.glow),
        },
        Highlight::Abnormal => {
            let glow = base.glow;
            match kind {
                Kind::Dis => CellStyle {
                    bg: pick(rgb!(227, 234, 243), rgb!(20, 29, 39)),
                    fg: pick(rgb!(148, 163, 184), rgb!(61, 75, 92)),
                    inset: Some(pick(rgb!(190, 202, 218), rgb!(43, 58, 76))),
                    stripes: Some((
                        pick(rgb!(223, 231, 241), rgb!(20, 29, 39)),
                        pick(rgb!(234, 240, 247), rgb!(24, 34, 46)),
                    )),
                    glow,
                },
                Kind::Fast => CellStyle::outlined(
                    pick(rgb!(215, 243, 228), rgb!(18, 42, 32)),
                    pick(rgb!(22, 101, 52), rgb!(78, 143, 111)),
                    pick(rgb!(134, 209, 172), rgb!(36, 82, 60)),
                    glow,
                ),
                Kind::Medium => CellStyle::outlined(
                    pick(rgb!(253, 240, 207), rgb!(74, 58, 22)),
                    pick(rgb!(161, 98, 7), c_med()),
                    pick(rgb!(232, 194, 104), rgb!(107, 84, 36)),
                    glow,
                ),
                Kind::Slow => CellStyle::outlined(
                    pick(rgb!(230, 221, 255), rgb!(51, 43, 85)),
                    pick(rgb!(91, 63, 212), rgb!(168, 145, 245)),
                    pick(rgb!(185, 166, 245), rgb!(81, 68, 133)),
                    glow,
                ),
                Kind::NoReply => nore_outlined(glow),
                Kind::Idle | Kind::Scan | Kind::Suspect => CellStyle::outlined(
                    pick(rgb!(232, 237, 244), rgb!(24, 34, 46)),
                    pick(rgb!(100, 116, 139), rgb!(133, 151, 170)),
                    pick(rgb!(197, 208, 221), rgb!(43, 58, 76)),
                    glow,
                ),
            }
        }
    }
}

/// 安装字体与全局视觉样式（日间 / 夜间由当前 DARK 状态决定）。
pub(super) fn install_theme(ctx: &egui::Context) {
    if !FONTS_INSTALLED.swap(true, Ordering::Relaxed) {
        install_cn_font(ctx);
    }

    let dark = is_dark();
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.override_text_color = Some(c_text());
    visuals.panel_fill = c_win();
    visuals.window_fill = c_dialog();
    visuals.extreme_bg_color = if dark { c_board() } else { c_win() };
    visuals.faint_bg_color = c_line();
    visuals.code_bg_color = c_input();
    visuals.hyperlink_color = c_wire();
    visuals.warn_fg_color = c_med();
    visuals.error_fg_color = c_warn();
    visuals.window_stroke = Stroke::new(1.0, c_widget_border());
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(8);

    let radius = CornerRadius::same(5);
    let text_stroke = Stroke::new(1.0, c_text());
    let states = [
        (&mut visuals.widgets.noninteractive, c_win(), c_board(), c_line()),
        (
            &mut visuals.widgets.inactive,
            if dark { c_input() } else { c_win() },
            c_input(),
            c_widget_border(),
        ),
        (&mut visuals.widgets.hovered, c_input_hover(), c_input_hover(), c_widget_border_hover()),
        (&mut visuals.widgets.active, c_input_hover(), c_input_hover(), c_widget_border_hover()),
        (&mut visuals.widgets.open, c_menu_hover(), c_menu_hover(), c_widget_border_hover()),
    ];
    for (w, bg, weak, stroke) in states {
        w.bg_fill = bg;
        w.weak_bg_fill = weak;
        w.bg_stroke = Stroke::new(1.0, stroke);
        w.fg_stroke = text_stroke;
        w.corner_radius = radius;
    }

    visuals.selection.bg_fill = pick(
        Color32::from_rgba_unmultiplied(22, 163, 74, 40),
        Color32::from_rgba_unmultiplied(31, 214, 127, 36),
    );
    visuals.selection.stroke = Stroke::new(1.0, c_fast());

    let proportional = egui::FontFamily::Proportional;
    let text_styles: BTreeMap<egui::TextStyle, egui::FontId> = [
        (egui::TextStyle::Heading, egui::FontId::new(15.0, proportional.clone())),
        (egui::TextStyle::Body, egui::FontId::new(13.0, proportional.clone())),
        (egui::TextStyle::Button, egui::FontId::new(10.0, proportional.clone())),
        (egui::TextStyle::Small, egui::FontId::new(10.0, proportional)),
        (egui::TextStyle::Monospace, egui::FontId::new(10.0, egui::FontFamily::Monospace)),
    ]
    .into();

    let mut style = egui::Style {
        visuals,
        text_styles,
        ..Default::default()
    };
    style.spacing.item_spacing = Vec2::new(4.0, 2.0);
    style.spacing.button_padding = Vec2::new(6.0, 3.0);
    style.spacing.interact_size = Vec2::new(22.0, 22.0);
    style.spacing.combo_width = 30.0;
    style.spacing.window_margin = egui::Margin::symmetric(12, 10);
    style.spacing.menu_margin = egui::Margin::same(4);

    let style = Arc::new(style);
    ctx.set_style_of(egui::Theme::Light, Arc::clone(&style));
    ctx.set_style_of(egui::Theme::Dark, style);
}

fn install_cn_font(ctx: &egui::Context) {
    let candidates = [
        "C:\\Windows\\Fonts\\msyh.ttc",
        "C:\\Windows\\Fonts\\simhei.ttf",
        "C:\\Windows\\Fonts\\simsun.ttc",
    ];
    let mut fonts = egui::FontDefinitions::default();
    for path in candidates {
        let Ok(bytes) = std::fs::read(path) else { continue };
        let data = egui::FontData::from_owned(bytes);
        fonts.font_data.insert("cn".to_owned(), data.into());
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push("cn".to_owned());
        }
        ctx.set_fonts(fonts);
        return;
    }
}

pub(super) fn mode_color(on: bool) -> Color32 {
    if on { c_wire() } else { c_dim2() }
}

pub(super) fn mode_bg(on: bool) -> Color32 {
    if on { c_wire_on_bg() } else { c_input() }
}

pub(super) fn mode_border(on: bool) -> Color32 {
    if on { c_wire_on_border() } else { c_widget_border() }
}

fn arc(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    start_deg: f32,
    end_deg: f32,
    color: Color32,
    width: f32,
) {
    let steps = 16;
    let mut prev: Option<Pos2> = None;
    for i in 0..=steps {
        let a = (start_deg + (end_deg - start_deg) * i as f32 / steps as f32).to_radians();
        let p = center + Vec2::new(radius * a.cos(), radius * a.sin());
        if let Some(prev) = prev {
            painter.line_segment([prev, p], Stroke::new(width, color));
        }
        prev = Some(p);
    }
}

/// 有线 / 无线模式图标：22×22 按钮，圆角风格。
pub(super) fn draw_mode_icon(ui: &mut egui::Ui, wired: bool, on: bool, tip: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::click());
    let response = response.on_hover_text(tip);
    let painter = ui.painter();
    let col = mode_color(on);
    let hovered = response.hovered();

    painter.rect_filled(rect, 6.0, mode_bg(on));
    painter.rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0, if hovered { c_widget_border_hover() } else { mode_border(on) }),
        egui::StrokeKind::Outside,
    );

    let c = rect.center();
    if wired {
        let body = Rect::from_center_size(c + Vec2::new(0.0, 1.0), Vec2::new(11.0, 9.0));
        painter.rect_filled(body, 2.5, Color32::TRANSPARENT);
        painter.rect_stroke(body, 2.5, Stroke::new(1.2, col), egui::StrokeKind::Inside);
        let tip = Rect::from_center_size(Pos2::new(c.x, body.min.y - 1.2), Vec2::new(6.0, 4.2));
        painter.rect_filled(tip, 1.2, mode_bg(on));
        painter.rect_stroke(tip, 1.2, Stroke::new(1.2, col), egui::StrokeKind::Inside);
        for dx in [-1.6_f32, 0.0, 1.6] {
            painter.line_segment(
                [Pos2::new(c.x + dx, body.min.y + 2.4), Pos2::new(c.x + dx, body.min.y + 5.0)],
                Stroke::new(1.0, col),
            );
        }
        painter.line_segment(
            [Pos2::new(c.x, body.max.y + 0.6), Pos2::new(c.x, body.max.y + 3.0)],
            Stroke::new(1.2, col),
        );
    } else {
        let origin = Pos2::new(c.x, c.y + 4.2);
        painter.circle_filled(origin, 1.5, col);
        arc(painter, origin, 4.2, -135.0, -45.0, col, 1.3);
        arc(painter, origin, 7.2, -135.0, -45.0, col, 1.3);
    }
    response
}

/// 顶栏网卡选择器图标：网卡芯片 + 左侧引脚 + LED + 下拉箭头。
/// 整组图形在 `rect`（网卡按钮）内水平居中，由调用方在按钮绘制完成后叠加。
pub(super) fn draw_nic_icon(ui: &egui::Ui, rect: Rect, col: Color32) {
    let painter = ui.painter();
    // 芯片（含左引脚 2、上引脚 1.8）整体在按钮内居中：芯片中心补偿 (+1.0, +0.9)。
    let chip = Rect::from_center_size(
        rect.center() + Vec2::new(1.0, 0.9),
        Vec2::new(10.0, 8.0),
    );

    painter.rect_filled(chip, 1.8, c_win());
    painter.rect_stroke(chip, 1.8, Stroke::new(1.0, col), egui::StrokeKind::Outside);
    for dy in [-2.0_f32, 0.0, 2.0] {
        painter.line_segment(
            [
                Pos2::new(chip.min.x - 2.0, chip.center().y + dy),
                Pos2::new(chip.min.x, chip.center().y + dy),
            ],
            Stroke::new(1.0, col),
        );
    }
    for dx in [-2.2_f32, 2.2] {
        painter.line_segment(
            [
                Pos2::new(chip.center().x + dx, chip.min.y - 1.8),
                Pos2::new(chip.center().x + dx, chip.min.y),
            ],
            Stroke::new(1.0, col),
        );
    }
    painter.circle_filled(Pos2::new(chip.max.x - 2.2, chip.center().y), 1.0, c_fast());

    // 下拉箭头：缩小后放在按钮右下角，避免与芯片挤在一起。
    let ax = rect.max.x - 5.5;
    let ay = rect.max.y - 5.0;
    painter.line_segment(
        [Pos2::new(ax - 2.0, ay), Pos2::new(ax, ay + 1.8)],
        Stroke::new(1.0, col),
    );
    painter.line_segment(
        [Pos2::new(ax + 2.0, ay), Pos2::new(ax, ay + 1.8)],
        Stroke::new(1.0, col),
    );
}
