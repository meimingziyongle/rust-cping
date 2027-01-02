//! 品牌图标：主窗口与连续 Ping 子窗口共用同一枚应用图标。

use eframe::egui;
use std::sync::{Arc, OnceLock};

const ICON_PNG: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/brand/app-icon/rscping-256.png"
));

/// 解码 docs/brand 中的 256×256 图标并缓存，供 `ViewportBuilder::with_icon` 使用。
pub(crate) fn icon() -> Arc<egui::IconData> {
    static ICON: OnceLock<Arc<egui::IconData>> = OnceLock::new();
    ICON.get_or_init(|| {
        let img = image::load_from_memory(ICON_PNG)
            .expect("应用图标 PNG 解码失败")
            .into_rgba8();
        let (width, height) = img.dimensions();
        Arc::new(egui::IconData {
            rgba: img.into_raw(),
            width,
            height,
        })
    })
    .clone()
}
