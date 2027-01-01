//! 配色、字体与自绘图标。
//! 支持日间白色 / 夜间深色两套色板，按 Windows 应用主题实时切换。

use super::{Highlight, Kind};
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

// ---------- 日间色板 ----------
const L_WIN: Color32 = Color32::from_rgb(255, 255, 255);
const L_BOARD: Color32 = Color32::from_rgb(246, 248, 251);
const L_LINE: Color32 = Color32::from_rgb(226, 232, 240);
const L_INPUT: Color32 = Color32::from_rgb(243, 245, 249);
const L_INPUT_HOVER: Color32 = Color32::from_rgb(233, 238, 245);
const L_WIDGET_BORDER: Color32 = Color32::from_rgb(203, 213, 225);
const L_WIDGET_BORDER_HOVER: Color32 = Color32::from_rgb(148, 163, 184);
const L_DIALOG: Color32 = Color32::from_rgb(255, 255, 255);
const L_MENU_HOVER: Color32 = Color32::from_rgb(238, 243, 249);
const L_TOAST_BG: Color32 = Color32::from_rgb(31, 41, 55);
const L_TOAST_BORDER: Color32 = Color32::from_rgb(51, 65, 85);
const L_TOAST_TEXT: Color32 = Color32::from_rgb(248, 250, 252);
const L_TEXT: Color32 = Color32::from_rgb(30, 41, 59);
const L_TEXT_SOFT: Color32 = Color32::from_rgb(51, 65, 85);
const L_TEXT_SOFT2: Color32 = Color32::from_rgb(71, 85, 105);
const L_DIM: Color32 = Color32::from_rgb(100, 116, 139);
const L_DIM2: Color32 = Color32::from_rgb(148, 163, 184);
const L_FAST: Color32 = Color32::from_rgb(22, 163, 74);
const L_MED: Color32 = Color32::from_rgb(245, 158, 11);
const L_SLOW: Color32 = Color32::from_rgb(124, 92, 240);
const L_NORE: Color32 = Color32::from_rgb(229, 235, 242);
const L_NORE_FG: Color32 = Color32::from_rgb(122, 136, 154);
const L_WIRE: Color32 = Color32::from_rgb(37, 99, 235);
const L_WIRE_ON_BG: Color32 = Color32::from_rgb(232, 240, 254);
const L_WIRE_ON_BORDER: Color32 = Color32::from_rgb(147, 180, 245);
const L_PRIMARY_FG: Color32 = Color32::from_rgb(4, 31, 17);
const L_WARN: Color32 = Color32::from_rgb(220, 38, 38);
const L_FAST_FG: Color32 = Color32::from_rgb(4, 39, 22);
const L_MED_FG: Color32 = Color32::from_rgb(58, 36, 0);
const L_SLOW_FG: Color32 = Color32::from_rgb(22, 10, 64);
const L_LEGEND_NORE: Color32 = Color32::from_rgb(148, 163, 184);
const L_ACTIVE_FILL: Color32 = Color32::from_rgb(220, 247, 232);
const L_LOCAL: Color32 = Color32::from_rgb(37, 99, 235);
// 连续 Ping 键帽风：底座 / 键帽亮面 / 键帽暗面（投影色在 getter 中内联，需运行时构造）
const L_KEY_BASE: Color32 = Color32::from_rgb(237, 242, 245);
const L_KEY_HI: Color32 = Color32::from_rgb(248, 251, 250);
const L_KEY_LO: Color32 = Color32::from_rgb(226, 235, 231);

// ---------- 夜间色板（沿用原 v4 深色） ----------
const D_WIN: Color32 = Color32::from_rgb(12, 18, 25);
const D_BOARD: Color32 = Color32::from_rgb(8, 13, 19);
const D_LINE: Color32 = Color32::from_rgb(26, 37, 50);
const D_INPUT: Color32 = Color32::from_rgb(10, 16, 23);
const D_INPUT_HOVER: Color32 = Color32::from_rgb(15, 23, 33);
const D_WIDGET_BORDER: Color32 = Color32::from_rgb(30, 42, 57);
const D_WIDGET_BORDER_HOVER: Color32 = Color32::from_rgb(47, 66, 86);
const D_DIALOG: Color32 = Color32::from_rgb(13, 20, 28);
const D_MENU_HOVER: Color32 = Color32::from_rgb(22, 32, 44);
const D_TOAST_BG: Color32 = Color32::from_rgb(22, 32, 44);
const D_TOAST_BORDER: Color32 = Color32::from_rgb(38, 56, 74);
const D_TOAST_TEXT: Color32 = Color32::from_rgb(201, 214, 227);
const D_TEXT: Color32 = Color32::from_rgb(201, 214, 227);
const D_TEXT_SOFT: Color32 = Color32::from_rgb(185, 198, 212);
const D_TEXT_SOFT2: Color32 = Color32::from_rgb(159, 179, 200);
const D_DIM: Color32 = Color32::from_rgb(93, 111, 130);
const D_DIM2: Color32 = Color32::from_rgb(107, 124, 144);
const D_FAST: Color32 = Color32::from_rgb(31, 214, 127);
const D_MED: Color32 = Color32::from_rgb(242, 185, 59);
const D_SLOW: Color32 = Color32::from_rgb(138, 114, 240);
const D_NORE: Color32 = Color32::from_rgb(27, 37, 49);
const D_NORE_FG: Color32 = Color32::from_rgb(77, 93, 112);
const D_WIRE: Color32 = Color32::from_rgb(59, 130, 246);
const D_WIRE_ON_BG: Color32 = Color32::from_rgb(14, 27, 44);
const D_WIRE_ON_BORDER: Color32 = Color32::from_rgb(38, 77, 134);
const D_PRIMARY_FG: Color32 = Color32::from_rgb(4, 23, 13);
const D_WARN: Color32 = Color32::from_rgb(248, 113, 113);
const D_FAST_FG: Color32 = Color32::from_rgb(4, 23, 13);
const D_MED_FG: Color32 = Color32::from_rgb(28, 20, 0);
const D_SLOW_FG: Color32 = Color32::from_rgb(11, 7, 32);
const D_LEGEND_NORE: Color32 = Color32::from_rgb(74, 90, 108);
const D_ACTIVE_FILL: Color32 = Color32::from_rgb(18, 50, 34);
const D_LOCAL: Color32 = Color32::from_rgb(96, 165, 250);
const D_KEY_BASE: Color32 = Color32::from_rgb(29, 43, 66);
const D_KEY_HI: Color32 = Color32::from_rgb(40, 58, 82);
const D_KEY_LO: Color32 = Color32::from_rgb(24, 37, 57);

static DARK: AtomicBool = AtomicBool::new(false);
static FONTS_INSTALLED: AtomicBool = AtomicBool::new(false);

pub(crate) fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

pub(crate) fn set_dark(dark: bool) {
    DARK.store(dark, Ordering::Relaxed);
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

fn pick(light: Color32, dark: Color32) -> Color32 {
    if is_dark() { dark } else { light }
}

pub(crate) fn c_win() -> Color32 { pick(L_WIN, D_WIN) }
pub(crate) fn c_board() -> Color32 { pick(L_BOARD, D_BOARD) }
pub(crate) fn c_line() -> Color32 { pick(L_LINE, D_LINE) }
pub(crate) fn c_input() -> Color32 { pick(L_INPUT, D_INPUT) }
pub(crate) fn c_input_hover() -> Color32 { pick(L_INPUT_HOVER, D_INPUT_HOVER) }
pub(crate) fn c_widget_border() -> Color32 { pick(L_WIDGET_BORDER, D_WIDGET_BORDER) }
pub(crate) fn c_widget_border_hover() -> Color32 { pick(L_WIDGET_BORDER_HOVER, D_WIDGET_BORDER_HOVER) }
pub(crate) fn c_dialog() -> Color32 { pick(L_DIALOG, D_DIALOG) }
pub(crate) fn c_menu_hover() -> Color32 { pick(L_MENU_HOVER, D_MENU_HOVER) }
pub(crate) fn c_toast_bg() -> Color32 { pick(L_TOAST_BG, D_TOAST_BG) }
pub(crate) fn c_toast_border() -> Color32 { pick(L_TOAST_BORDER, D_TOAST_BORDER) }
pub(crate) fn c_toast_text() -> Color32 { pick(L_TOAST_TEXT, D_TOAST_TEXT) }
pub(crate) fn c_text() -> Color32 { pick(L_TEXT, D_TEXT) }
pub(crate) fn c_text_soft() -> Color32 { pick(L_TEXT_SOFT, D_TEXT_SOFT) }
pub(crate) fn c_text_soft2() -> Color32 { pick(L_TEXT_SOFT2, D_TEXT_SOFT2) }
pub(crate) fn c_dim() -> Color32 { pick(L_DIM, D_DIM) }
pub(crate) fn c_dim2() -> Color32 { pick(L_DIM2, D_DIM2) }
pub(crate) fn c_fast() -> Color32 { pick(L_FAST, D_FAST) }
pub(crate) fn c_med() -> Color32 { pick(L_MED, D_MED) }
pub(crate) fn c_slow() -> Color32 { pick(L_SLOW, D_SLOW) }
pub(crate) fn c_nore_fg() -> Color32 { pick(L_NORE_FG, D_NORE_FG) }
pub(crate) fn c_wire() -> Color32 { pick(L_WIRE, D_WIRE) }
pub(crate) fn c_wire_on_bg() -> Color32 { pick(L_WIRE_ON_BG, D_WIRE_ON_BG) }
pub(crate) fn c_wire_on_border() -> Color32 { pick(L_WIRE_ON_BORDER, D_WIRE_ON_BORDER) }
pub(crate) fn c_primary_fg() -> Color32 { pick(L_PRIMARY_FG, D_PRIMARY_FG) }
pub(crate) fn c_warn() -> Color32 { pick(L_WARN, D_WARN) }
pub(crate) fn c_legend_nore() -> Color32 { pick(L_LEGEND_NORE, D_LEGEND_NORE) }
pub(crate) fn c_active_fill() -> Color32 { pick(L_ACTIVE_FILL, D_ACTIVE_FILL) }
pub(crate) fn c_local() -> Color32 { pick(L_LOCAL, D_LOCAL) }
pub(crate) fn c_key_base() -> Color32 { pick(L_KEY_BASE, D_KEY_BASE) }
pub(crate) fn c_key_hi() -> Color32 { pick(L_KEY_HI, D_KEY_HI) }
pub(crate) fn c_key_lo() -> Color32 { pick(L_KEY_LO, D_KEY_LO) }
pub(crate) fn c_key_shadow() -> Color32 {
    pick(
        Color32::from_rgba_unmultiplied(45, 65, 80, 56),
        Color32::from_rgba_unmultiplied(0, 0, 0, 140),
    )
}
pub(crate) fn c_key_shadow2() -> Color32 {
    pick(
        Color32::from_rgba_unmultiplied(45, 65, 80, 41),
        Color32::from_rgba_unmultiplied(0, 0, 0, 115),
    )
}

pub(crate) fn c_idle_bg() -> Color32 { pick(Color32::from_rgb(238, 242, 247), Color32::from_rgb(16, 25, 35)) }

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
    lerp_color(a, b, t)
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let x = a.to_array();
    let y = b.to_array();
    let m = |i: usize| (x[i] as f32 + (y[i] as f32 - x[i] as f32) * t).round() as u8;
    Color32::from_rgb(m(0), m(1), m(2))
}

fn base_style_light(kind: Kind, time: f64) -> CellStyle {
    match kind {
        Kind::Dis => CellStyle {
            bg: Color32::from_rgb(236, 241, 246),
            fg: Color32::from_rgb(176, 188, 203),
            inset: None,
            stripes: Some((Color32::from_rgb(234, 239, 245), Color32::from_rgb(246, 249, 252))),
            glow: Color32::from_rgb(208, 218, 230),
        },
        Kind::Idle => CellStyle {
            bg: Color32::from_rgb(238, 242, 247),
            fg: Color32::from_rgb(124, 139, 160),
            inset: None,
            stripes: None,
            glow: Color32::from_rgb(190, 202, 218),
        },
        Kind::Scan => {
            let wave = 0.5 + 0.5 * (time * std::f64::consts::TAU / 0.85).sin() as f32;
            CellStyle {
                bg: lerp_color(
                    Color32::from_rgb(219, 234, 254),
                    Color32::from_rgb(147, 197, 253),
                    wave,
                ),
                fg: Color32::from_rgb(29, 78, 216),
                inset: None,
                stripes: None,
                glow: Color32::from_rgb(96, 165, 250),
            }
        }
        Kind::Fast => CellStyle {
            bg: L_FAST,
            fg: L_FAST_FG,
            inset: None,
            stripes: None,
            glow: L_FAST,
        },
        Kind::Medium => CellStyle {
            bg: L_MED,
            fg: L_MED_FG,
            inset: None,
            stripes: None,
            glow: L_MED,
        },
        Kind::Slow => CellStyle {
            bg: L_SLOW,
            fg: L_SLOW_FG,
            inset: None,
            stripes: None,
            glow: L_SLOW,
        },
        Kind::NoReply => CellStyle {
            bg: L_NORE,
            fg: L_NORE_FG,
            inset: None,
            stripes: None,
            glow: Color32::from_rgb(148, 163, 184),
        },
        Kind::Suspect => CellStyle {
            bg: Color32::from_rgb(224, 100, 30),
            fg: Color32::from_rgb(34, 14, 0),
            inset: None,
            stripes: None,
            glow: Color32::from_rgb(224, 100, 30),
        },
    }
}

fn base_style_dark(kind: Kind, time: f64) -> CellStyle {
    match kind {
        Kind::Dis => CellStyle {
            bg: Color32::from_rgb(11, 17, 24),
            fg: Color32::from_rgb(36, 49, 65),
            inset: None,
            stripes: Some((Color32::from_rgb(11, 17, 24), Color32::from_rgb(14, 21, 29))),
            glow: Color32::from_rgb(36, 49, 65),
        },
        Kind::Idle => CellStyle {
            bg: Color32::from_rgb(16, 25, 35),
            fg: Color32::from_rgb(58, 74, 92),
            inset: None,
            stripes: None,
            glow: Color32::from_rgb(49, 65, 79),
        },
        Kind::Scan => {
            let wave = 0.5 + 0.5 * (time * std::f64::consts::TAU / 0.85).sin() as f32;
            CellStyle {
                bg: lerp_color(
                    Color32::from_rgb(13, 39, 57),
                    Color32::from_rgb(21, 72, 102),
                    wave,
                ),
                fg: Color32::from_rgb(156, 199, 232),
                inset: None,
                stripes: None,
                glow: Color32::from_rgb(58, 144, 208),
            }
        }
        Kind::Fast => CellStyle {
            bg: D_FAST,
            fg: D_FAST_FG,
            inset: None,
            stripes: None,
            glow: D_FAST,
        },
        Kind::Medium => CellStyle {
            bg: D_MED,
            fg: D_MED_FG,
            inset: None,
            stripes: None,
            glow: D_MED,
        },
        Kind::Slow => CellStyle {
            bg: D_SLOW,
            fg: D_SLOW_FG,
            inset: None,
            stripes: None,
            glow: D_SLOW,
        },
        Kind::NoReply => CellStyle {
            bg: D_NORE,
            fg: D_NORE_FG,
            inset: None,
            stripes: None,
            glow: Color32::from_rgb(74, 90, 108),
        },
        Kind::Suspect => CellStyle {
            bg: Color32::from_rgb(230, 100, 30),
            fg: Color32::from_rgb(16, 8, 0),
            inset: None,
            stripes: None,
            glow: Color32::from_rgb(230, 100, 30),
        },
    }
}

fn dim_style(glow: Color32) -> CellStyle {
    if is_dark() {
        CellStyle {
            bg: blend_over(Color32::from_rgb(12, 19, 27), D_BOARD, 0.55),
            fg: blend_over(Color32::from_rgb(38, 50, 64), D_BOARD, 0.55),
            inset: None,
            stripes: None,
            glow,
        }
    } else {
        CellStyle {
            bg: blend_over(Color32::from_rgb(241, 244, 249), L_BOARD, 0.55),
            fg: blend_over(Color32::from_rgb(186, 197, 212), L_BOARD, 0.55),
            inset: None,
            stripes: None,
            glow,
        }
    }
}

/// 按高亮状态（对齐预览的 data-hl 规则）计算最终样式。
pub(super) fn cell_style(kind: Kind, hl: Highlight, time: f64) -> CellStyle {
    let base = if is_dark() {
        base_style_dark(kind, time)
    } else {
        base_style_light(kind, time)
    };
    match hl {
        Highlight::None => base,
        Highlight::Online => match kind {
            Kind::Fast | Kind::Medium | Kind::Slow => base,
            _ => dim_style(base.glow),
        },
        Highlight::Offline => match kind {
            Kind::NoReply => {
                if is_dark() {
                    CellStyle {
                        bg: Color32::from_rgb(34, 48, 62),
                        fg: Color32::from_rgb(159, 179, 200),
                        inset: Some(Color32::from_rgb(59, 77, 96)),
                        stripes: None,
                        glow: base.glow,
                    }
                } else {
                    CellStyle {
                        bg: Color32::from_rgb(205, 216, 230),
                        fg: Color32::from_rgb(51, 65, 85),
                        inset: Some(Color32::from_rgb(148, 163, 184)),
                        stripes: None,
                        glow: base.glow,
                    }
                }
            }
            _ => dim_style(base.glow),
        },
        Highlight::Abnormal => {
            if is_dark() {
                match kind {
                    Kind::Dis => CellStyle {
                        bg: Color32::from_rgb(20, 29, 39),
                        fg: Color32::from_rgb(61, 75, 92),
                        inset: Some(Color32::from_rgb(43, 58, 76)),
                        stripes: Some((
                            Color32::from_rgb(20, 29, 39),
                            Color32::from_rgb(24, 34, 46),
                        )),
                        glow: base.glow,
                    },
                    Kind::Fast => CellStyle {
                        bg: Color32::from_rgb(18, 42, 32),
                        fg: Color32::from_rgb(78, 143, 111),
                        inset: Some(Color32::from_rgb(36, 82, 60)),
                        stripes: None,
                        glow: base.glow,
                    },
                    Kind::Medium => CellStyle {
                        bg: Color32::from_rgb(74, 58, 22),
                        fg: D_MED,
                        inset: Some(Color32::from_rgb(107, 84, 36)),
                        stripes: None,
                        glow: base.glow,
                    },
                    Kind::Slow => CellStyle {
                        bg: Color32::from_rgb(51, 43, 85),
                        fg: Color32::from_rgb(168, 145, 245),
                        inset: Some(Color32::from_rgb(81, 68, 133)),
                        stripes: None,
                        glow: base.glow,
                    },
                    Kind::NoReply => CellStyle {
                        bg: Color32::from_rgb(34, 48, 62),
                        fg: Color32::from_rgb(159, 179, 200),
                        inset: Some(Color32::from_rgb(59, 77, 96)),
                        stripes: None,
                        glow: base.glow,
                    },
                    Kind::Idle | Kind::Scan | Kind::Suspect => CellStyle {
                        bg: Color32::from_rgb(24, 34, 46),
                        fg: Color32::from_rgb(133, 151, 170),
                        inset: Some(Color32::from_rgb(43, 58, 76)),
                        stripes: None,
                        glow: base.glow,
                    },
                }
            } else {
                match kind {
                    Kind::Dis => CellStyle {
                        bg: Color32::from_rgb(227, 234, 243),
                        fg: Color32::from_rgb(148, 163, 184),
                        inset: Some(Color32::from_rgb(190, 202, 218)),
                        stripes: Some((
                            Color32::from_rgb(223, 231, 241),
                            Color32::from_rgb(234, 240, 247),
                        )),
                        glow: base.glow,
                    },
                    Kind::Fast => CellStyle {
                        bg: Color32::from_rgb(215, 243, 228),
                        fg: Color32::from_rgb(22, 101, 52),
                        inset: Some(Color32::from_rgb(134, 209, 172)),
                        stripes: None,
                        glow: base.glow,
                    },
                    Kind::Medium => CellStyle {
                        bg: Color32::from_rgb(253, 240, 207),
                        fg: Color32::from_rgb(161, 98, 7),
                        inset: Some(Color32::from_rgb(232, 194, 104)),
                        stripes: None,
                        glow: base.glow,
                    },
                    Kind::Slow => CellStyle {
                        bg: Color32::from_rgb(230, 221, 255),
                        fg: Color32::from_rgb(91, 63, 212),
                        inset: Some(Color32::from_rgb(185, 166, 245)),
                        stripes: None,
                        glow: base.glow,
                    },
                    Kind::NoReply => CellStyle {
                        bg: Color32::from_rgb(205, 216, 230),
                        fg: Color32::from_rgb(51, 65, 85),
                        inset: Some(Color32::from_rgb(148, 163, 184)),
                        stripes: None,
                        glow: base.glow,
                    },
                    Kind::Idle | Kind::Scan | Kind::Suspect => CellStyle {
                        bg: Color32::from_rgb(232, 237, 244),
                        fg: Color32::from_rgb(100, 116, 139),
                        inset: Some(Color32::from_rgb(197, 208, 221)),
                        stripes: None,
                        glow: base.glow,
                    },
                }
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

    visuals.widgets.noninteractive.bg_fill = c_win();
    visuals.widgets.noninteractive.weak_bg_fill = c_board();
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, c_line());
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, c_text());
    visuals.widgets.noninteractive.corner_radius = radius;

    visuals.widgets.inactive.bg_fill = if dark { c_input() } else { c_win() };
    visuals.widgets.inactive.weak_bg_fill = c_input();
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, c_widget_border());
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, c_text());
    visuals.widgets.inactive.corner_radius = radius;

    visuals.widgets.hovered.bg_fill = c_input_hover();
    visuals.widgets.hovered.weak_bg_fill = c_input_hover();
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, c_widget_border_hover());
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, c_text());
    visuals.widgets.hovered.corner_radius = radius;

    visuals.widgets.active.bg_fill = c_input_hover();
    visuals.widgets.active.weak_bg_fill = c_input_hover();
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, c_widget_border_hover());
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, c_text());
    visuals.widgets.active.corner_radius = radius;

    visuals.widgets.open.bg_fill = c_menu_hover();
    visuals.widgets.open.weak_bg_fill = c_menu_hover();
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, c_widget_border_hover());
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, c_text());
    visuals.widgets.open.corner_radius = radius;

    visuals.selection.bg_fill = if dark {
        Color32::from_rgba_unmultiplied(31, 214, 127, 36)
    } else {
        Color32::from_rgba_unmultiplied(22, 163, 74, 40)
    };
    visuals.selection.stroke = Stroke::new(1.0, c_fast());

    let text_styles: BTreeMap<egui::TextStyle, egui::FontId> = [
        (egui::TextStyle::Heading, egui::FontId::new(15.0, egui::FontFamily::Proportional)),
        (egui::TextStyle::Body, egui::FontId::new(13.0, egui::FontFamily::Proportional)),
        (egui::TextStyle::Button, egui::FontId::new(10.0, egui::FontFamily::Proportional)),
        (egui::TextStyle::Small, egui::FontId::new(10.0, egui::FontFamily::Proportional)),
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
    let candidates: [(&str, u32); 3] = [
        ("C:\\Windows\\Fonts\\msyh.ttc", 0),
        ("C:\\Windows\\Fonts\\simhei.ttf", 0),
        ("C:\\Windows\\Fonts\\simsun.ttc", 0),
    ];
    let mut fonts = egui::FontDefinitions::default();
    let mut loaded = false;
    for (path, index) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut data = egui::FontData::from_owned(bytes);
            data.index = index;
            fonts.font_data.insert("cn".to_owned(), data.into());
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .push("cn".to_owned());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push("cn".to_owned());
            loaded = true;
            break;
        }
    }
    if loaded {
        ctx.set_fonts(fonts);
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
