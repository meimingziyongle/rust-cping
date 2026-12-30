//! 配色、字体与自绘图标。
//! 作为 app 子模块以访问其私有类型。

use super::{Cell, Highlight, Status};
use eframe::egui::{self, Color32, Pos2, Vec2};
use rscping_core::{Tier, TierRules};

/// 加载系统中文字体，避免默认字体缺少字形。
pub(super) fn install_cn_font(ctx: &egui::Context) {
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

// ---------- 配色 ----------
pub(super) fn palette() -> [Color32; 4] {
    [
        Color32::from_rgb(31, 214, 127),  // fast
        Color32::from_rgb(242, 185, 59),  // medium
        Color32::from_rgb(138, 114, 240), // slow
        Color32::from_rgb(27, 37, 49),   // no reply
    ]
}

pub(super) const C_IDLE: Color32 = Color32::from_rgb(16, 25, 35);
pub(super) const C_IDLE_FG: Color32 = Color32::from_rgb(58, 74, 92);
pub(super) const C_DIM: Color32 = Color32::from_rgb(12, 19, 27);
pub(super) const C_DIM_FG: Color32 = Color32::from_rgb(38, 50, 64);
pub(super) const C_ABNORMAL: Color32 = Color32::from_rgb(24, 34, 46);
pub(super) const C_ABNORMAL_FG: Color32 = Color32::from_rgb(133, 151, 170);
pub(super) const C_WIRE: Color32 = Color32::from_rgb(59, 130, 246);
pub(super) const C_TEXT: Color32 = Color32::from_rgb(201, 214, 227);
pub(super) const C_DIM_TEXT: Color32 = Color32::from_rgb(93, 111, 130);

/// 根据背景亮度选择前景文字颜色。
pub(super) fn text_on(bg: Color32) -> Color32 {
    let [r, g, b, _] = bg.to_array();
    let lum = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
    if lum > 150.0 {
        Color32::from_rgb(10, 18, 24)
    } else {
        Color32::from_rgb(240, 246, 251)
    }
}

/// 绘制 RJ45 / WiFi 模式图标。
/// 使用 Painter 绘制，不依赖外部图片资源；`StrokeKind::Outside` 使描边位于矩形外侧。
pub(super) fn draw_mode_icon(ui: &mut egui::Ui, wired: bool, on: bool) -> egui::Response {
    let size = Vec2::splat(22.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let painter = ui.painter();
    let col = if on { C_WIRE } else { C_DIM_TEXT };
    let border = if on { C_WIRE } else { Color32::from_rgb(30, 42, 57) };
    let c = rect.center();
    painter.rect_filled(rect, 4.0, Color32::from_rgb(10, 16, 23));
    painter.rect_stroke(rect, 4.0, (1.0, border), egui::StrokeKind::Outside);

    if wired {
        let w = 5.0;
        let top = c.y - 6.0;
        let bot = c.y + 6.0;
        for (a, b) in [
            (Pos2::new(c.x - w, top), Pos2::new(c.x + w, top)),
            (Pos2::new(c.x - w, top), Pos2::new(c.x - w, bot)),
            (Pos2::new(c.x + w, top), Pos2::new(c.x + w, bot)),
            (Pos2::new(c.x - w, bot), Pos2::new(c.x + w, bot)),
            (Pos2::new(c.x - 2.0, top), Pos2::new(c.x - 2.0, top + 3.0)),
            (Pos2::new(c.x + 2.0, top), Pos2::new(c.x + 2.0, top + 3.0)),
        ] {
            painter.line_segment([a, b], (1.0, col));
        }
    } else {
        painter.line_segment(
            [Pos2::new(c.x - 6.0, c.y - 2.0), Pos2::new(c.x + 6.0, c.y - 2.0)],
            (1.2, col),
        );
        painter.line_segment(
            [Pos2::new(c.x - 4.0, c.y + 1.0), Pos2::new(c.x + 4.0, c.y + 1.0)],
            (1.2, col),
        );
        painter.circle_filled(Pos2::new(c.x, c.y + 4.5), 1.2, col);
    }
    response
}

/// 返回悬停光环颜色，按当前分档规则计算。
pub(super) fn glow_of(
    cell: &Cell,
    group: Highlight,
    hl: Highlight,
    rules: TierRules,
) -> Color32 {
    let p = palette();
    if hl == Highlight::None || hl == Highlight::Online {
        return match cell.outcome.as_ref().map(|o| o.tier_with(&rules)) {
            Some(Tier::Fast) => p[0],
            Some(Tier::Medium) => p[1],
            Some(Tier::Slow) => p[2],
            _ => Color32::from_rgb(74, 90, 108),
        };
    }
    let _ = group;
    Color32::from_rgb(74, 90, 108)
}

/// 按状态、高亮模式与分档规则返回格子的背景色与文字色。
pub(super) fn cell_colors(
    cell: &Cell,
    group: Highlight,
    hl: Highlight,
    rules: TierRules,
    time: f64,
) -> (Color32, Color32) {
    let p = palette();
    let base = match cell.status {
        Status::Disabled => (Color32::from_gray(30), Color32::from_gray(70)),
        Status::Idle => (C_IDLE, C_IDLE_FG),
        Status::Scanning => {
            let b = 0.5 + 0.5 * (time * 5.0).sin() as f32;
            let v = (24.0 + b * 70.0) as u8;
            (Color32::from_rgb(v, v + 14, v + 31), Color32::from_rgb(160, 180, 200))
        }
        Status::Done => match cell.outcome.as_ref().map(|o| o.tier_with(&rules)) {
            Some(Tier::Fast) => (p[0], text_on(p[0])),
            Some(Tier::Medium) => (p[1], text_on(p[1])),
            Some(Tier::Slow) => (p[2], text_on(p[2])),
            Some(Tier::NoReply) => (p[3], text_on(p[3])),
            Some(Tier::Suspect) => (Color32::from_rgb(230, 100, 30), Color32::BLACK),
            None => (C_IDLE, Color32::from_gray(100)),
        },
    };

    match hl {
        Highlight::None => base,
        Highlight::Online => {
            if group == Highlight::Online { base } else { (C_DIM, C_DIM_FG) }
        }
        Highlight::Offline => {
            if group == Highlight::Offline {
                (Color32::from_rgb(34, 48, 62), Color32::from_rgb(159, 179, 200))
            } else {
                (C_DIM, C_DIM_FG)
            }
        }
        Highlight::Abnormal => {
            let (bg, fg) = match cell.status {
                Status::Disabled => (C_ABNORMAL, Color32::from_rgb(61, 75, 92)),
                _ => (C_ABNORMAL, C_ABNORMAL_FG),
            };
            match cell.outcome.as_ref().map(|o| o.tier_with(&rules)) {
                Some(Tier::Fast) => {
                    (Color32::from_rgb(18, 42, 32), Color32::from_rgb(78, 143, 111))
                }
                Some(Tier::Medium) => {
                    (Color32::from_rgb(74, 58, 22), Color32::from_rgb(242, 185, 59))
                }
                Some(Tier::Slow) => {
                    (Color32::from_rgb(51, 43, 85), Color32::from_rgb(168, 145, 245))
                }
                Some(Tier::NoReply) | None => {
                    if cell.status == Status::Done || cell.status == Status::Idle {
                        (Color32::from_rgb(34, 48, 62), Color32::from_rgb(159, 179, 200))
                    } else {
                        (bg, fg)
                    }
                }
                Some(Tier::Suspect) => (bg, fg),
            }
        }
    }
}