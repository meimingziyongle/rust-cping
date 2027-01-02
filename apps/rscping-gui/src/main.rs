#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! GUI 入口。窗口固定为 v4 主页设计尺寸，网格 22×12，无滚动区域。

pub(crate) mod app;
mod brand;
mod config;
mod device;
mod nic;
mod ops;
mod oui;
mod ping;
mod update;
mod util;

use eframe::egui;
use std::sync::OnceLock;

// ---------- 布局常量 ----------
const COLS: usize = 22;
const ROWS: usize = 12;
const HOSTS: usize = 256;
const CELL: f32 = 24.0;
const GAP: f32 = 2.0;
const WIN_W: f32 = 592.0;
const WIN_H: f32 = 398.0;

// ---------- 交互常量 ----------
const SPARK_CAP: usize = 96;
/// 扫描事件通道容量。一轮最多 254×2+1=509 条事件；
/// 通道填满时发送方等待，许可不释放以阻止新任务进入。
const EVENT_CAP: usize = 512;

static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

fn runtime() -> &'static tokio::runtime::Runtime {
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .build()
            .expect("tokio runtime")
    })
}

fn main() -> eframe::Result<()> {
    // 自更新后残留的 *.old 旧程序，在本次启动时顺手清理（失败忽略）。
    update::cleanup_leftovers();
    // 由自更新拉起的新进程会带上 --updated，启动后提示当前版本。
    let just_updated = std::env::args().any(|arg| arg == "--updated");

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([WIN_W, WIN_H])
            .with_min_inner_size([WIN_W, WIN_H])
            .with_icon(brand::icon()),
        renderer: eframe::Renderer::Glow,
        centered: true,
        // 关闭 swap 时的 vsync 等待：多开连续 Ping 窗口时每个窗口的交换都会各占一个刷新周期，
        // 互相排队会把帧率摊薄（3 个窗口就只剩 ~20fps）。改由后台唤醒线程按窗口分级控帧。
        glow_options: eframe::egui_glow::GlowConfiguration {
            vsync: false,
            ..Default::default()
        },
        ..Default::default()
    };
    eframe::run_native(
        "Rscping · C网群PING",
        options,
        Box::new(move |cc| {
            let mut app = app::App::new(cc);
            if just_updated {
                app.notify_updated();
            }
            Ok(Box::new(app))
        }),
    )
}
