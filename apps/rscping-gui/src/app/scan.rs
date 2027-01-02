//! 群 Ping 扫描、运维服务探测与设备画像：后台任务调度与结果收取。
//!
//! 三类任务都按「轮次（epoch）+ 结果队列」工作：新扫描或重置时轮次自增，
//! 过期轮次的在途结果在写回前被丢弃。

use super::{App, ScanEvent, Status};
use crate::device::{self, DeviceInfo};
use crate::runtime;
use crate::EVENT_CAP;
use eframe::egui;
use rscping_core::{ProbeBackend, ProbeOutcome};
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use tokio::sync::mpsc::{self, error::TryRecvError};

/// 单台主机的服务探测 / 设备画像超时（毫秒）。
const PROBE_TIMEOUT_MS: u64 = 250;
/// 服务探测并发上限。
const OPS_CONCURRENCY: usize = 96;
/// 设备画像并发上限。
const DEVICE_CONCURRENCY: usize = 24;

impl App {
    /// 当前在线主机列表：`(格号, IP)`，供服务探测与设备画像复用。
    fn alive_targets(&self) -> Vec<(u8, Ipv4Addr)> {
        let [a, b, c] = self.spec.base();
        (1..255u8)
            .filter(|&idx| {
                matches!(
                    self.cells[idx as usize].outcome.as_ref(),
                    Some(ProbeOutcome::Alive { .. })
                )
            })
            .map(|idx| (idx, Ipv4Addr::new(a, b, c, idx)))
            .collect()
    }

    // ---------- 群 Ping 扫描 ----------
    pub(super) fn start_scan(&mut self) {
        if self.scanning || !self.prefix_valid {
            return;
        }
        self.cancel_ops_detection();
        self.cancel_device_probe();
        self.ops_ready = false;
        self.ops_running = false;
        for cell in &mut self.cells {
            cell.reset();
        }
        self.sparks.clear();
        self.alive = 0;
        self.started_at = Some(Instant::now());
        self.finished_at = None;
        self.scanning = true;

        // 新轮次使在途结果失效。
        self.epoch = self.epoch.wrapping_add(1);
        let epoch = self.epoch;

        let stop = Arc::new(AtomicBool::new(false));
        self.stop_flag = Some(Arc::clone(&stop));
        let (tx, rx) = mpsc::channel::<(u64, ScanEvent)>(EVENT_CAP);
        self.rx = Some(rx);

        let backend = Arc::clone(&self.backend);
        let timeout = Duration::from_millis(self.timeout_ms);
        let concurrency = self.concurrency as usize;
        let targets: Vec<_> = self.spec.targets().collect();

        runtime().spawn(async move {
            let sem = Arc::new(Semaphore::new(concurrency));
            let mut handles = Vec::with_capacity(targets.len());

            for target in targets {
                let sem = Arc::clone(&sem);
                let backend = Arc::clone(&backend);
                let tx = tx.clone();
                let stop = Arc::clone(&stop);
                let handle = tokio::spawn(async move {
                    let _permit = match sem.acquire().await {
                        Ok(p) => p,
                        Err(_) => return,
                    };
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    // 通道满时发送方等待，同时许可不释放以阻止新任务。
                    if tx
                        .send((epoch, ScanEvent::Started { index: target.index }))
                        .await
                        .is_err()
                    {
                        return;
                    }
                    let addr = target.addr;
                    let outcome =
                        tokio::task::spawn_blocking(move || backend.probe(addr, timeout))
                            .await
                            .unwrap_or_else(|e| ProbeOutcome::Error(format!("join: {e}")));
                    let _ = tx
                        .send((epoch, ScanEvent::Result { index: target.index, outcome }))
                        .await;
                });
                handles.push(handle);
            }

            for h in handles {
                let _ = h.await;
            }
            let _ = tx.send((epoch, ScanEvent::Finished)).await;
        });
    }

    pub(super) fn stop_scan(&mut self) {
        if let Some(stop) = &self.stop_flag {
            stop.store(true, Ordering::Relaxed);
        }
        // 使在途结果失效。
        self.epoch = self.epoch.wrapping_add(1);
        self.scanning = false;
        self.finished_at = Some(Instant::now());
        for cell in &mut self.cells {
            if cell.status == Status::Scanning {
                cell.status = Status::Idle;
            }
        }
        self.rx = None;
    }

    fn apply_started(&mut self, index: u8) {
        let cell = &mut self.cells[index as usize];
        cell.status = Status::Scanning;
        cell.scale.pop(-0.14);
    }

    fn apply_result(&mut self, index: u8, outcome: ProbeOutcome) {
        let cell = &mut self.cells[index as usize];
        let now_alive = outcome.is_alive();
        cell.outcome = Some(outcome);
        cell.status = Status::Done;
        if now_alive {
            cell.scale.pop(0.32);
            self.alive += 1;
        } else {
            cell.scale.pop(0.10);
        }
    }

    /// 收取扫描事件；本轮结束时解锁「探测」按钮并启动设备画像。
    pub(super) fn pump_scan(&mut self, ctx: &egui::Context) {
        let Some(mut rx) = self.rx.take() else {
            return;
        };
        let current = self.epoch;
        let mut events = Vec::new();
        let mut disconnected = false;
        loop {
            match rx.try_recv() {
                Ok((ep, ev)) => {
                    if ep == current {
                        events.push(ev);
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        let mut finished = disconnected;
        for ev in events {
            match ev {
                ScanEvent::Started { index } => self.apply_started(index),
                ScanEvent::Result { index, outcome } => self.apply_result(index, outcome),
                ScanEvent::Finished => finished = true,
            }
        }
        if finished {
            self.scanning = false;
            self.finished_at = Some(Instant::now());
            // 首次（或新的一轮）群 Ping 扫完：解锁「探测」按钮，同时开始设备画像。
            self.ops_ready = true;
            self.start_device_probe(ctx);
        } else {
            self.rx = Some(rx);
        }
    }

    // ---------- 运维功能探测 ----------
    /// 作废进行中的探测（新一轮扫描或重置时调用）。
    pub(super) fn cancel_ops_detection(&mut self) {
        self.detect_epoch.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut q) = self.detect_results.lock() {
            q.clear();
        }
    }

    /// 按钮触发：对整张表里存活的主机并发探测右键运维功能对应的端口，
    /// 任一功能可用即写入结果队列并唤醒界面，在格子右上角挂出小气泡。
    pub(super) fn start_ops_detection(&mut self, ctx: &egui::Context) {
        if !self.ops_ready || self.ops_running {
            return;
        }
        // 重跑探测：先清掉上一轮的气泡与结果。
        for cell in &mut self.cells {
            cell.ops = 0;
            cell.bubble_t0 = None;
        }
        let targets = self.alive_targets();
        if targets.is_empty() {
            self.set_notice("没有存活主机，无法探测服务".to_string());
            return;
        }
        let epoch = self.detect_epoch.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        self.ops_running = true;
        let batch = Batch {
            epoch,
            results: Arc::clone(&self.detect_results),
            cancel: Arc::clone(&self.detect_epoch),
        };
        spawn_batch(
            ctx,
            targets,
            OPS_CONCURRENCY,
            batch,
            |addr| crate::ops::probe_ops(addr, Duration::from_millis(PROBE_TIMEOUT_MS)),
            |mask: &u8| *mask != 0,
        );
    }

    /// 收取服务探测结果：发现新服务就更新位图并播放标识弹入。
    pub(super) fn pump_ops(&mut self) {
        let got: Vec<(u64, u8, u8)> = match self.detect_results.lock() {
            Ok(mut q) => std::mem::take(&mut *q),
            Err(_) => Vec::new(),
        };
        if got.is_empty() {
            return;
        }
        let cur = self.detect_epoch.load(Ordering::Relaxed);
        let now = Instant::now();
        for (ep, idx, mask) in got {
            if ep != cur {
                continue;
            }
            if idx == u8::MAX {
                // 本轮探测全部结束。
                self.ops_running = false;
                continue;
            }
            let cell = &mut self.cells[idx as usize];
            let fresh = mask & !cell.ops;
            if fresh != 0 {
                cell.ops |= mask;
                cell.bubble_t0 = Some(now);
            }
        }
    }

    // ---------- 设备画像 ----------
    /// 作废在途的设备画像探测并清空当前画像。
    pub(super) fn cancel_device_probe(&mut self) {
        self.dev_epoch.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut q) = self.dev_results.lock() {
            q.clear();
        }
        for d in &mut self.devices {
            *d = DeviceInfo::default();
        }
    }

    /// 扫描自然结束后：对在线主机并发反查主机名 / MAC / 厂商并写入画像。
    fn start_device_probe(&mut self, ctx: &egui::Context) {
        self.cancel_device_probe();
        let targets = self.alive_targets();
        if targets.is_empty() {
            return;
        }
        let epoch = self.dev_epoch.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        let batch = Batch {
            epoch,
            results: Arc::clone(&self.dev_results),
            cancel: Arc::clone(&self.dev_epoch),
        };
        spawn_batch(
            ctx,
            targets,
            DEVICE_CONCURRENCY,
            batch,
            |addr| device::probe(addr, Duration::from_millis(PROBE_TIMEOUT_MS)),
            |info: &DeviceInfo| !info.is_empty(),
        );
    }

    /// 收取设备画像结果（主机名 / MAC / 厂商），逐格写入。
    pub(super) fn pump_devices(&mut self) {
        let got: Vec<(u64, u8, DeviceInfo)> = match self.dev_results.lock() {
            Ok(mut q) => std::mem::take(&mut *q),
            Err(_) => Vec::new(),
        };
        if got.is_empty() {
            return;
        }
        let cur = self.dev_epoch.load(Ordering::Relaxed);
        for (ep, idx, info) in got {
            if ep != cur || idx == u8::MAX {
                continue;
            }
            self.devices[idx as usize] = info;
        }
    }
}

/// 一轮探测的共享状态：轮次号、结果队列与取消标志。
struct Batch<T> {
    epoch: u64,
    results: Arc<Mutex<Vec<(u64, u8, T)>>>,
    cancel: Arc<AtomicU64>,
}

/// 并发执行一批主机探测：逐台调用阻塞探测函数，命中结果写入共享队列并唤醒界面；
/// 全部任务结束后追加 `u8::MAX` 结束标记。轮次过期后不再写回。
fn spawn_batch<T, P, K>(
    ctx: &egui::Context,
    targets: Vec<(u8, Ipv4Addr)>,
    concurrency: usize,
    batch: Batch<T>,
    probe: P,
    keep: K,
) where
    T: Default + Send + 'static,
    P: Fn(Ipv4Addr) -> T + Send + Sync + 'static,
    K: Fn(&T) -> bool + Send + Sync + 'static,
{
    let Batch { epoch, results, cancel } = batch;
    let probe = Arc::new(probe);
    let keep = Arc::new(keep);
    let ctx = ctx.clone();
    runtime().spawn(async move {
        let sem = Arc::new(Semaphore::new(concurrency));
        let mut tasks = Vec::with_capacity(targets.len());
        for (idx, addr) in targets {
            let sem = Arc::clone(&sem);
            let results = Arc::clone(&results);
            let cancel = Arc::clone(&cancel);
            let ctx = ctx.clone();
            let probe = Arc::clone(&probe);
            let keep = Arc::clone(&keep);
            tasks.push(tokio::spawn(async move {
                let Ok(_permit) = sem.acquire().await else {
                    return;
                };
                if cancel.load(Ordering::Relaxed) != epoch {
                    return;
                }
                let out = tokio::task::spawn_blocking(move || probe(addr))
                    .await
                    .unwrap_or_default();
                if cancel.load(Ordering::Relaxed) != epoch || !keep(&out) {
                    return;
                }
                if let Ok(mut q) = results.lock() {
                    q.push((epoch, idx, out));
                }
                ctx.request_repaint();
            }));
        }
        for h in tasks {
            let _ = h.await;
        }
        // 结束标记（格号 255 保留，不可能是有效主机索引）。
        if cancel.load(Ordering::Relaxed) == epoch {
            if let Ok(mut q) = results.lock() {
                q.push((epoch, u8::MAX, T::default()));
            }
            ctx.request_repaint();
        }
    });
}
