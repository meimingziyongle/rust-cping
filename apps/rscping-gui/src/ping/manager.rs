//! 连续 Ping 子视口管理。

use super::{PingWindow, PING_WIN_H, PING_WIN_W};
use eframe::egui;
use rscping_core::TierRules;
use rscping_probe_win::WinPingBackend;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

struct ManagedWindow {
    id: egui::ViewportId,
    title: String,
    state: Arc<Mutex<PingWindow>>,
}

/// 从主页创建多个连续 Ping 子视口。
pub(crate) struct PingWindowManager {
    backend: Arc<WinPingBackend>,
    next_seed: u64,
    windows: Vec<ManagedWindow>,
    /// 是否有正在运行的连续 Ping；后台线程据此唤醒重绘。
    active: Arc<AtomicBool>,
    /// 当前打开的连续 Ping 子视口 id，供后台线程定向唤醒。
    viewports: Arc<Mutex<Vec<egui::ViewportId>>>,
}

impl PingWindowManager {
    pub(crate) fn new(backend: Arc<WinPingBackend>) -> Self {
        Self {
            backend,
            next_seed: 0,
            windows: Vec::new(),
            active: Arc::new(AtomicBool::new(false)),
            viewports: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub(crate) fn active_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.active)
    }

    pub(crate) fn viewport_list(&self) -> Arc<Mutex<Vec<egui::ViewportId>>> {
        Arc::clone(&self.viewports)
    }

    pub(crate) fn open(&mut self, addr: Ipv4Addr, rules: TierRules) {
        let seed = self.next_seed;
        self.next_seed = self.next_seed.wrapping_add(1);
        let id = egui::ViewportId::from_hash_of(("rscping-ping", seed));
        let title = format!("Rscping · 连续 Ping {addr}");
        let backend = Arc::clone(&self.backend);
        // 共享状态：后台采集任务通过 Weak 回写探测结果，UI 只读取。
        let state = Arc::new_cyclic(|weak| {
            Mutex::new(PingWindow::new(Arc::clone(&backend), weak.clone()))
        });
        {
            let mut p = state.lock().unwrap_or_else(|e| e.into_inner());
            p.open(addr, rules, Arc::clone(&self.backend));
        }
        self.windows.push(ManagedWindow { id, title, state });
    }

    pub(crate) fn show(&mut self, ctx: &egui::Context) {
        self.windows.retain(|w| {
            let p = w.state.lock().unwrap_or_else(|e| e.into_inner());
            p.is_open()
        });

        let mut any_running = false;
        let mut ids = Vec::with_capacity(self.windows.len());
        for w in &self.windows {
            let (running, open) = {
                let p = w.state.lock().unwrap_or_else(|e| e.into_inner());
                (p.is_running(), p.is_open())
            };
            if !open {
                continue;
            }
            ids.push(w.id);
            if running {
                any_running = true;
                // 强制刷新非聚焦子视口，让日志与统计持续增长。
                ctx.request_repaint_of(w.id);
            }

            let state = Arc::clone(&w.state);
            let title = w.title.clone();
            ctx.show_viewport_deferred(
                w.id,
                egui::ViewportBuilder::default()
                    .with_title(title)
                    .with_inner_size([PING_WIN_W, PING_WIN_H])
                    .with_min_inner_size([PING_WIN_W, PING_WIN_H]),
                move |ui, _class| {
                    let mut p = state.lock().unwrap_or_else(|e| e.into_inner());
                    if ui.input(|i| i.viewport().close_requested()) {
                        p.close();
                        return;
                    }
                    p.draw(ui);
                },
            );
        }

        if let Ok(mut list) = self.viewports.lock() {
            *list = ids;
        }
        self.active.store(any_running, Ordering::Relaxed);
        if any_running {
            ctx.request_repaint();
        }
    }
}