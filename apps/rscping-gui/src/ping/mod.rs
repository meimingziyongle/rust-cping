//! 连续 Ping 窗口状态与后台探测调度。

mod draw;
mod fx;
mod manager;

pub(crate) use manager::PingWindowManager;

use crate::runtime;
use fx::PingFx;
use rscping_core::{ProbeBackend, ProbeOutcome, Tier, TierRules};
use std::collections::VecDeque;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;

/// 动画活动时钟：记录最近一次探测事件的时间，供后台重绘线程判断动画是否活跃。
#[derive(Debug, Default)]
pub(crate) struct Activity {
    last_ms: AtomicU64,
}

impl Activity {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// 记录一次探测事件（动画重新进入活跃期）。
    pub(crate) fn touch(&self) {
        self.last_ms.store(now_millis() as u64, Ordering::Relaxed);
    }

    pub(crate) fn last_ms(&self) -> u64 {
        self.last_ms.load(Ordering::Relaxed)
    }
}

const PING_WIN_W: f32 = 720.0;
const PING_WIN_H: f32 = 480.0;
const MAX_RECORDS: usize = 2000;
const LOG_ROWS: usize = 160;
const BUCKETS: usize = 6;

/// 四档探测间隔与显示名。
const SPEEDS: [(u64, &str); 4] = [
    (200, "急速 200ms"),
    (500, "快 500ms"),
    (1000, "中 1s"),
    (1500, "慢 1.5s"),
];

/// 探测超时随间隔联动，但保底 300ms、上限 600ms，降低高延迟链路被误判“超时”的概率。
fn timeout_for(interval_ms: u64) -> u64 {
    interval_ms.saturating_sub(20).clamp(300, 600)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PingKind {
    Fast,
    Medium,
    Slow,
    Timeout,
}

#[derive(Debug, Clone)]
struct PingRecord {
    seq: u64,
    stamp: String,
    kind: PingKind,
    rtt_ms: Option<u64>,
    ttl: Option<u8>,
    born: Instant,
}

struct PingEvent {
    seq: u64,
    stamp: String,
    outcome: ProbeOutcome,
    ttl: u8,
}

/// 连续 Ping 窗口状态。
pub(crate) struct PingWindow {
    open: bool,
    addr: Ipv4Addr,
    rules: TierRules,
    backend: Arc<rscping_probe_win::WinPingBackend>,

    speed_ms: u64,
    running: bool,
    stopped: bool,
    epoch: u64,
    cancel: Option<Arc<AtomicBool>>,
    /// 指向自身（管理器持有的共享状态）：后台采集任务据此直接写入探测结果，
    /// 不依赖 UI 帧/窗口是否被遮挡或最小化。
    shared: Weak<Mutex<PingWindow>>,
    /// 动画活动时钟：判断动画活跃期，并在命中时即时唤醒后台重绘线程。
    activity: Arc<Activity>,

    seq: u64,
    sent_total: u64,
    recv_total: u64,
    timeout_total: u64,

    records: VecDeque<PingRecord>,
    bucket_counts: [u64; BUCKETS],
    recv_window: u64,
    sum_window: u64,
    min_window: u64,
    max_window: u64,
    /// 上一个成功回包的 RTT，用于平滑抖动计算。
    last_rtt: Option<u64>,
    /// RFC3550 风格的平滑抖动（ms）。
    jitter_ms: f64,
    notice: Option<String>,
    fx: PingFx,
}

impl PingWindow {
    pub(crate) fn new(
        backend: Arc<rscping_probe_win::WinPingBackend>,
        shared: Weak<Mutex<PingWindow>>,
        activity: Arc<Activity>,
    ) -> Self {
        Self {
            open: false,
            addr: Ipv4Addr::new(192, 168, 0, 1),
            rules: TierRules::WIRED,
            backend,
            speed_ms: 1000,
            running: false,
            stopped: true,
            epoch: 0,
            cancel: None,
            shared,
            activity,
            seq: 0,
            sent_total: 0,
            recv_total: 0,
            timeout_total: 0,
            records: VecDeque::with_capacity(MAX_RECORDS),
            bucket_counts: [0; BUCKETS],
            recv_window: 0,
            sum_window: 0,
            min_window: u64::MAX,
            max_window: 0,
            last_rtt: None,
            jitter_ms: 0.0,
            notice: None,
            fx: PingFx::new(),
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn is_running(&self) -> bool {
        self.running
    }

    /// 打开或复用窗口。IP 变化时重置全部状态并启动新轮次。
    pub(crate) fn open(
        &mut self,
        addr: Ipv4Addr,
        rules: TierRules,
        backend: Arc<rscping_probe_win::WinPingBackend>,
    ) {
        self.addr = addr;
        self.rules = rules;
        self.backend = backend;
        self.open = true;
        self.reset();
    }

    /// 关闭视口时作废在途探测。
    pub(crate) fn close(&mut self) {
        self.cancel_run();
        self.epoch = self.epoch.wrapping_add(1);
        self.open = false;
        self.running = false;
        self.stopped = true;
        self.fx.kill();
    }

    pub(crate) fn set_speed(&mut self, ms: u64) {
        if !SPEEDS.iter().any(|(v, _)| *v == ms) {
            return;
        }
        self.speed_ms = ms;
        self.fx.kill();
        self.notice = Some(format!("间隔 {}ms · 超时 {}ms", ms, timeout_for(ms)));
        if self.running && !self.stopped {
            self.spawn_run();
        }
    }

    pub(crate) fn stop(&mut self) {
        self.cancel_run();
        self.epoch = self.epoch.wrapping_add(1);
        self.running = false;
        self.stopped = true;
        self.fx.kill();
    }

    pub(crate) fn resume(&mut self) {
        self.spawn_run();
    }

    pub(crate) fn reset(&mut self) {
        self.cancel_run();
        self.fx.kill();
        self.records.clear();
        self.bucket_counts = [0; BUCKETS];
        self.seq = 0;
        self.sent_total = 0;
        self.recv_total = 0;
        self.timeout_total = 0;
        self.recv_window = 0;
        self.sum_window = 0;
        self.min_window = u64::MAX;
        self.max_window = 0;
        self.last_rtt = None;
        self.jitter_ms = 0.0;
        self.notice = None;
        self.spawn_run();
    }

    /// 导出 CSV；成功时返回文件路径（调用方复制到剪贴板），失败时错误写入 notice。
    pub(crate) fn export_csv(&mut self) -> Option<String> {
        let mut out = String::from("seq,timestamp,status,rtt_ms,ttl\n");
        for r in &self.records {
            let status = if r.rtt_ms.is_some() { "alive" } else { "timeout" };
            let rtt = r.rtt_ms.map(|v| v.to_string()).unwrap_or_default();
            let ttl = r.ttl.map(|v| v.to_string()).unwrap_or_default();
            out.push_str(&format!("{},{},{},{},{}\n", r.seq, r.stamp, status, rtt, ttl));
        }
        let path = format!("rscping-{}-{}.csv", self.addr, now_millis());
        match std::fs::write(&path, out) {
            Ok(()) => {
                self.notice = Some(format!("已导出 {}（路径已复制）", path));
                Some(path)
            }
            Err(e) => {
                self.notice = Some(format!("导出 CSV 失败：{}", e));
                None
            }
        }
    }

    /// 导出 JSON；成功时返回文件路径（调用方复制到剪贴板），失败时错误写入 notice。
    pub(crate) fn export_json(&mut self) -> Option<String> {
        let mut out = String::from("[\n");
        let len = self.records.len();
        for (i, r) in self.records.iter().enumerate() {
            let status = if r.rtt_ms.is_some() { "alive" } else { "timeout" };
            let rtt = r.rtt_ms.map(|v| v.to_string()).unwrap_or_else(|| "null".into());
            let ttl = r.ttl.map(|v| v.to_string()).unwrap_or_else(|| "null".into());
            out.push_str(&format!(
                "  {{\"seq\":{},\"timestamp\":\"{}\",\"status\":\"{}\",\"rtt_ms\":{},\"ttl\":{}}}{}",
                r.seq,
                r.stamp,
                status,
                rtt,
                ttl,
                if i + 1 == len { "\n" } else { ",\n" },
            ));
        }
        out.push_str("]\n");
        let path = format!("rscping-{}-{}.json", self.addr, now_millis());
        match std::fs::write(&path, out) {
            Ok(()) => {
                self.notice = Some(format!("已导出 {}（路径已复制）", path));
                Some(path)
            }
            Err(e) => {
                self.notice = Some(format!("导出 JSON 失败：{}", e));
                None
            }
        }
    }

    pub(crate) fn min_text(&self) -> String {
        if self.recv_window == 0 {
            "—".into()
        } else {
            self.min_window.to_string()
        }
    }

    pub(crate) fn avg_text(&self) -> String {
        if self.recv_window == 0 {
            "—".into()
        } else {
            format!("{:.1}", self.sum_window as f64 / self.recv_window as f64)
        }
    }

    pub(crate) fn max_text(&self) -> String {
        if self.recv_window == 0 {
            "—".into()
        } else {
            self.max_window.to_string()
        }
    }

    pub(crate) fn jitter_text(&self) -> String {
        if self.recv_total < 2 {
            "—".into()
        } else {
            format!("{:.1}", self.jitter_ms)
        }
    }

    pub(crate) fn loss_text(&self) -> String {
        if self.sent_total == 0 {
            "0.0%".into()
        } else {
            let loss = self.sent_total.saturating_sub(self.recv_total) as f64
                / self.sent_total as f64
                * 100.0;
            format!("{:.1}%", loss)
        }
    }

    fn cancel_run(&mut self) {
        if let Some(c) = &self.cancel {
            c.store(true, Ordering::Relaxed);
        }
    }

    fn spawn_run(&mut self) {
        self.cancel_run();
        self.epoch = self.epoch.wrapping_add(1);
        let epoch = self.epoch;
        // 新一轮启动即进入「动画活跃期」，让后台线程以较高频率推进界面。
        self.activity.touch();

        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(Arc::clone(&cancel));
        // 无界通道：采集任务短暂等锁时，生产者也不会因背压阻塞，保证一直 ping。
        let (tx, mut rx) = mpsc::unbounded_channel::<(u64, PingEvent)>();

        // 后台采集任务：探测结果一到达就直接写入共享状态，不依赖 UI 帧。
        // 即使窗口被遮挡、最小化或整体在后台，统计与记录也持续推进。
        if let Some(shared) = self.shared.upgrade() {
            runtime().spawn(async move {
                while let Some((ep, ev)) = rx.recv().await {
                    let mut p = shared.lock().unwrap_or_else(|e| e.into_inner());
                    if p.epoch == ep {
                        p.apply_event(ev);
                    }
                }
            });
        }

        let backend = Arc::clone(&self.backend);
        let request_ttl = backend.request_ttl();
        let addr = self.addr;
        let interval_ms = self.speed_ms;
        let timeout_ms = timeout_for(interval_ms);
        let mut seq = self.seq.wrapping_add(1);

        self.running = true;
        self.stopped = false;

        runtime().spawn(async move {
            loop {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }

                let started = Instant::now();
                let b = Arc::clone(&backend);
                let outcome = tokio::task::spawn_blocking(move || {
                    b.probe(addr, Duration::from_millis(timeout_ms))
                })
                .await
                .unwrap_or_else(|e| ProbeOutcome::Error(format!("join: {e}")));

                let event = PingEvent {
                    seq,
                    stamp: now_stamp(),
                    outcome,
                    ttl: request_ttl,
                };
                if tx.send((epoch, event)).is_err() {
                    break;
                }
                seq = seq.wrapping_add(1);

                let elapsed = started.elapsed();
                let rest = Duration::from_millis(interval_ms).saturating_sub(elapsed);
                if !rest.is_zero() {
                    tokio::time::sleep(rest).await;
                }
            }
        });
    }

    fn apply_event(&mut self, ev: PingEvent) {
        let now = Instant::now();
        let kind = classify(&ev.outcome, &self.rules);
        let rtt_ms = match &ev.outcome {
            ProbeOutcome::Alive { rtt } => {
                Some(u64::try_from(rtt.as_millis()).unwrap_or(u64::MAX))
            }
            _ => None,
        };

        if let Some(ms) = rtt_ms {
            if let Some(prev) = self.last_rtt {
                let diff = (ms as f64 - prev as f64).abs();
                self.jitter_ms += (diff - self.jitter_ms) / 16.0;
            }
            self.last_rtt = Some(ms);
        } else {
            self.last_rtt = None;
        }

        let rec = PingRecord {
            seq: ev.seq,
            stamp: ev.stamp,
            kind,
            rtt_ms,
            ttl: Some(ev.ttl),
            born: now,
        };

        self.seq = ev.seq;
        self.sent_total = self.sent_total.wrapping_add(1);
        if rtt_ms.is_some() {
            self.recv_total = self.recv_total.wrapping_add(1);
        } else {
            self.timeout_total = self.timeout_total.wrapping_add(1);
        }

        if self.records.len() == MAX_RECORDS
            && let Some(old) = self.records.pop_front()
        {
            self.subtract_window(&old);
        }
        self.add_window(&rec);
        self.records.push_back(rec);
        self.fx.on_result(kind, ev.seq, now);
        self.activity.touch();
    }

    fn add_window(&mut self, rec: &PingRecord) {
        self.bucket_counts[bucket_index(rec.rtt_ms)] += 1;
        if let Some(ms) = rec.rtt_ms {
            self.recv_window += 1;
            self.sum_window += ms;
            self.min_window = self.min_window.min(ms);
            self.max_window = self.max_window.max(ms);
        }
    }

    fn subtract_window(&mut self, rec: &PingRecord) {
        let idx = bucket_index(rec.rtt_ms);
        self.bucket_counts[idx] = self.bucket_counts[idx].saturating_sub(1);

        if let Some(ms) = rec.rtt_ms {
            self.recv_window = self.recv_window.saturating_sub(1);
            self.sum_window = self.sum_window.saturating_sub(ms);
            if self.recv_window == 0 {
                self.min_window = u64::MAX;
                self.max_window = 0;
            } else if ms <= self.min_window || ms >= self.max_window {
                self.recompute_window();
            }
        }
    }

    fn recompute_window(&mut self) {
        self.bucket_counts = [0; BUCKETS];
        self.recv_window = 0;
        self.sum_window = 0;
        self.min_window = u64::MAX;
        self.max_window = 0;

        for rec in &self.records {
            self.bucket_counts[bucket_index(rec.rtt_ms)] += 1;
            if let Some(ms) = rec.rtt_ms {
                self.recv_window += 1;
                self.sum_window += ms;
                self.min_window = self.min_window.min(ms);
                self.max_window = self.max_window.max(ms);
            }
        }
    }
}

fn classify(outcome: &ProbeOutcome, rules: &TierRules) -> PingKind {
    match outcome.tier_with(rules) {
        Tier::Fast => PingKind::Fast,
        Tier::Medium => PingKind::Medium,
        Tier::Slow => PingKind::Slow,
        Tier::NoReply | Tier::Suspect => PingKind::Timeout,
    }
}

fn bucket_index(rtt_ms: Option<u64>) -> usize {
    match rtt_ms {
        None => 5,
        Some(v) if v < 20 => 0,
        Some(v) if v < 50 => 1,
        Some(v) if v < 100 => 2,
        Some(v) if v < 150 => 3,
        Some(_) => 4,
    }
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

/// UTC 时间戳，格式 HH:MM:SS.mmm。不引入时间格式化依赖。
fn now_stamp() -> String {
    let ms = now_millis() % (24 * 60 * 60 * 1000);
    let h = ms / 3_600_000;
    let m = (ms % 3_600_000) / 60_000;
    let s = (ms % 60_000) / 1000;
    let milli = ms % 1000;
    format!("{:02}:{:02}:{:02}.{:03}", h, m, s, milli)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 不触发任何 UI 帧/轮询的情况下，后台任务也应持续推进并写入共享状态。
    #[test]
    fn background_run_continues_without_ui_polling() {
        let backend = Arc::new(
            rscping_probe_win::WinPingBackend::new().expect("winping 初始化失败"),
        );
        let state = Arc::new_cyclic(|weak| {
            Mutex::new(PingWindow::new(
                Arc::clone(&backend),
                weak.clone(),
                Arc::new(Activity::new()),
            ))
        });
        {
            let mut w = state.lock().unwrap_or_else(|e| e.into_inner());
            w.open(Ipv4Addr::new(127, 0, 0, 1), TierRules::WIRED, backend);
        }
        // 期间完全不碰 UI，也不做任何「轮询」。
        std::thread::sleep(Duration::from_millis(1600));
        let mut w = state.lock().unwrap_or_else(|e| e.into_inner());
        assert!(w.sent_total >= 1, "后台采集任务应已写入至少一条记录");
        assert!(!w.stopped && w.is_running());
        w.close();
    }
}
