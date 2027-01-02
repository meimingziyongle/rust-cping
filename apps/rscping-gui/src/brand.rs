//! 品牌图标：主窗口、连续 Ping 子窗口与关于页共用同一枚应用图标。

use eframe::egui;
use std::sync::{Arc, OnceLock};

const ICON_PNG: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/brand/app-icon/rscping-256.png"
));

const AVATAR_PNG: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/brand/about-avatar-fade.png"
));

/// 解码 PNG 并缓存为 `(宽, 高, RGBA 像素)`；`what` 仅用于解码失败时的提示。
fn decode(
    cell: &'static OnceLock<(u32, u32, Vec<u8>)>,
    png: &[u8],
    what: &str,
) -> &'static (u32, u32, Vec<u8>) {
    cell.get_or_init(|| {
        let img = image::load_from_memory(png)
            .unwrap_or_else(|_| panic!("{what} PNG 解码失败"))
            .into_rgba8();
        let (width, height) = img.dimensions();
        (width, height, img.into_raw())
    })
}

/// 解码关于页装饰头像（已预烘焙圆形裁切 + 右浓左淡渐隐 + 整体浓度）。
pub(crate) fn avatar_rgba() -> &'static (u32, u32, Vec<u8>) {
    static IMAGE: OnceLock<(u32, u32, Vec<u8>)> = OnceLock::new();
    decode(&IMAGE, AVATAR_PNG, "关于页头像")
}

/// 解码 docs/brand 中的 256×256 图标。
pub(crate) fn rgba() -> &'static (u32, u32, Vec<u8>) {
    static IMAGE: OnceLock<(u32, u32, Vec<u8>)> = OnceLock::new();
    decode(&IMAGE, ICON_PNG, "应用图标")
}

/// 供 `ViewportBuilder::with_icon` 使用的窗口图标（缓存，多窗口共用）。
pub(crate) fn icon() -> Arc<egui::IconData> {
    static ICON: OnceLock<Arc<egui::IconData>> = OnceLock::new();
    ICON.get_or_init(|| {
        let (width, height, pixels) = rgba();
        Arc::new(egui::IconData {
            rgba: pixels.clone(),
            width: *width,
            height: *height,
        })
    })
    .clone()
}
