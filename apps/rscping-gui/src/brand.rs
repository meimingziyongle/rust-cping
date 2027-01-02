//! 品牌图标：主窗口、连续 Ping 子窗口与关于页共用同一枚应用图标。

use eframe::egui;
use std::sync::{Arc, OnceLock};

const ICON_PNG: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/brand/app-icon/rscping-256.png"
));

/// 解码 docs/brand 中的 256×256 图标：`(宽, 高, RGBA 像素)`。
pub(crate) fn rgba() -> &'static (u32, u32, Vec<u8>) {
    static IMAGE: OnceLock<(u32, u32, Vec<u8>)> = OnceLock::new();
    IMAGE.get_or_init(|| {
        let img = image::load_from_memory(ICON_PNG)
            .expect("应用图标 PNG 解码失败")
            .into_rgba8();
        let (width, height) = img.dimensions();
        (width, height, img.into_raw())
    })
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
