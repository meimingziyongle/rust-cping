//! 连续 Ping 子视口管理。

use super::{Activity, PingWindow, PING_WIN_H, PING_WIN_W};
use eframe::egui;
use rscping_core::TierRules;
use rscping_probe_win::WinPingBackend;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// 各子窗口的活动时钟列表：`(窗口标题, 时钟)`，供后台线程按窗口控帧。
pub(crate) type ActivityList = Arc<Mutex<Vec<(String, Arc<Activity>)>>>;

struct ManagedWindow {
    id: egui::ViewportId,
    title: String,
    state: Arc<Mutex<PingWindow>>,
    /// 该窗口自己的动画活动时钟（各自按自己的探测节奏活跃）。
    activity: Arc<Activity>,
}

/// 从主页创建多个连续 Ping 子视口。
pub(crate) struct PingWindowManager {
    backend: Arc<WinPingBackend>,
    next_seed: u64,
    windows: Vec<ManagedWindow>,
    /// 是否有正在运行的连续 Ping；后台线程据此唤醒重绘。
    active: Arc<AtomicBool>,
    /// 各子窗口的动画活动时钟快照，供后台线程按窗口独立控帧。
    activities: ActivityList,
}

impl PingWindowManager {
    pub(crate) fn new(backend: Arc<WinPingBackend>) -> Self {
        Self {
            backend,
            next_seed: 0,
            windows: Vec::new(),
            active: Arc::new(AtomicBool::new(false)),
            activities: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub(crate) fn active_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.active)
    }

    pub(crate) fn activity_list(&self) -> ActivityList {
        Arc::clone(&self.activities)
    }

    pub(crate) fn open(&mut self, addr: Ipv4Addr, rules: TierRules) {
        let seed = self.next_seed;
        self.next_seed = self.next_seed.wrapping_add(1);
        let id = egui::ViewportId::from_hash_of(("rscping-ping", seed));
        let title = format!("Rscping · 连续 Ping {addr}");
        let backend = Arc::clone(&self.backend);
        // 每个窗口独立的动画活动时钟：多开时互不干扰彼此的帧率分级。
        let activity = Arc::new(Activity::new());
        // 共享状态：后台采集任务通过 Weak 回写探测结果，UI 只读取。
        let state = Arc::new_cyclic(|weak| {
            Mutex::new(PingWindow::new(
                Arc::clone(&backend),
                weak.clone(),
                Arc::clone(&activity),
            ))
        });
        {
            let mut p = state.lock().unwrap_or_else(|e| e.into_inner());
            p.open(addr, rules, Arc::clone(&self.backend));
        }
        self.windows.push(ManagedWindow { id, title, state, activity });
    }

    pub(crate) fn show(&mut self, ctx: &egui::Context) {
        self.windows.retain(|w| {
            let p = w.state.lock().unwrap_or_else(|e| e.into_inner());
            p.is_open()
        });

        let mut any_running = false;
        for w in &self.windows {
            let (running, open) = {
                let p = w.state.lock().unwrap_or_else(|e| e.into_inner());
                (p.is_running(), p.is_open())
            };
            if !open {
                continue;
            }
            if running {
                any_running = true;
            }

            let state = Arc::clone(&w.state);
            let title = w.title.clone();
            ctx.show_viewport_deferred(
                w.id,
                egui::ViewportBuilder::default()
                    .with_title(title)
                    .with_inner_size([PING_WIN_W, PING_WIN_H])
                    .with_min_inner_size([PING_WIN_W, PING_WIN_H])
                    .with_icon(crate::brand::icon()),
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

        self.active.store(any_running, Ordering::Relaxed);
        // 同步给后台线程的活动时钟列表（窗口关闭后自动移除）。
        if let Ok(mut list) = self.activities.lock() {
            list.clear();
            for w in &self.windows {
                list.push((w.title.clone(), Arc::clone(&w.activity)));
            }
        }
    }
}