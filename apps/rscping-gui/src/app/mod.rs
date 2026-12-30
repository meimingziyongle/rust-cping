mod draw;
mod theme;

use crate::config::{self, ProbeMode, Thresholds};
use crate::ping::{self, PingWindow};
use crate::{runtime, EVENT_CAP};
use eframe::egui;
use egui::Pos2;
use rscping_core::{ProbeBackend, ProbeOutcome, TargetSpec, Tier, TierRules};
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{self, error::TryRecvError, Receiver};
use tokio::sync::Semaphore;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Highlight {
    #[default]
    None,
    Online,
    Offline,
    Abnormal,
}

impl Highlight {
    fn label(self) -> &'static str {
        match self {
            Highlight::None => "",
            Highlight::Online => "高亮在线",
            Highlight::Offline => "高亮离线",
            Highlight::Abnormal => "高亮异常",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Disabled,
    Idle,
    Scanning,
    Done,
}

#[derive(Clone, Copy)]
struct Spring {
    pos: f32,
    vel: f32,
    target: f32,
}

impl Spring {
    fn new() -> Self {
        Self { pos: 1.0, vel: 0.0, target: 1.0 }
    }
    fn pop(&mut self, amount: f32) {
        self.pos = self.target + amount;
        self.vel = 0.0;
    }
    fn set_target(&mut self, t: f32) {
        self.target = t;
    }
    /// 弹簧积分：stiffness 300 / damping 10。
    fn step(&mut self, dt: f32) -> bool {
        if (self.pos - self.target).abs() < 0.001 && self.vel.abs() < 0.001 {
            self.pos = self.target;
            self.vel = 0.0;
            return false;
        }
        let force = (self.target - self.pos) * 300.0;
        let damp = self.vel * 10.0;
        self.vel += (force - damp) * dt;
        self.pos += self.vel * dt;
        true
    }
}

struct Cell {
    status: Status,
    outcome: Option<ProbeOutcome>,
    scale: Spring,
    dx: f32,
    dy: f32,
    dvx: f32,
    dvy: f32,
    dragging: bool,
    was_hovered: bool,
}

impl Cell {
    fn new(idx: u8) -> Self {
        let status = if idx == 0 || idx == 255 { Status::Disabled } else { Status::Idle };
        Self {
            status,
            outcome: None,
            scale: Spring::new(),
            dx: 0.0,
            dy: 0.0,
            dvx: 0.0,
            dvy: 0.0,
            dragging: false,
            was_hovered: false,
        }
    }
}

struct Spark {
    born: Instant,
    angle: f32,
    dist: f32,
    color: egui::Color32,
    center: Pos2,
}

enum ScanEvent {
    Started { index: u8 },
    Result { index: u8, outcome: ProbeOutcome },
    Finished,
}

struct ScanExportRow {
    ip: String,
    index: u8,
    state: &'static str,
    tier: &'static str,
    rtt_ms: Option<u128>,
    detail: String,
}

/// 应用状态。事件按轮次投递，过期轮次的事件由接收侧丢弃。
pub(crate) struct App {
    prefix: String,
    spec: TargetSpec,
    prefix_valid: bool,
    timeout_ms: u64,
    concurrency: u32,
    cells: Vec<Cell>,
    scanning: bool,
    stop_flag: Option<Arc<AtomicBool>>,
    /// 当前轮次；每条事件携带轮次，过期轮次的事件被丢弃。
    epoch: u64,
    rx: Option<Receiver<(u64, ScanEvent)>>,
    started_at: Option<Instant>,
    finished_at: Option<Instant>,
    alive: usize,
    backend: Arc<rscping_probe_win::WinPingBackend>,
    ping: Arc<Mutex<PingWindow>>,

    mode: ProbeMode,
    hl: Highlight,
    thresholds: Thresholds,
    config_warning: Option<String>,
    status_notice: Option<String>,
    show_about: bool,
    sparks: Vec<Spark>,
}

impl App {
    pub(crate) fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install_cn_font(&cc.egui_ctx);
        let prefix = "192.168.0".to_string();
        let spec = TargetSpec::from_prefix(&prefix).expect("default prefix");
        let backend = Arc::new(
            rscping_probe_win::WinPingBackend::new()
                .expect("winping 初始化失败（检查 ICMP 权限）"),
        );
        let (thresholds, config_warning) = config::load_thresholds();
        let cells = (0..=255u8).map(Cell::new).collect();
        let ping = Arc::new(Mutex::new(PingWindow::new(Arc::clone(&backend))));

        Self {
            prefix,
            spec,
            prefix_valid: true,
            timeout_ms: 300,
            concurrency: 64,
            cells,
            scanning: false,
            stop_flag: None,
            epoch: 0,
            rx: None,
            started_at: None,
            finished_at: None,
            alive: 0,
            backend,
            ping,
            mode: ProbeMode::Wired,
            hl: Highlight::None,
            thresholds,
            config_warning,
            status_notice: None,
            show_about: false,
            sparks: Vec::new(),
        }
    }

    fn lock_ping(&self) -> MutexGuard<'_, PingWindow> {
        self.ping.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn open_ping(&mut self, ip: &str) {
        let Ok(addr) = ip.parse::<Ipv4Addr>() else {
            return;
        };
        let rules = self.rules();
        let backend = Arc::clone(&self.backend);
        self.lock_ping().open(addr, rules, backend);
    }

    /// 生成当前主页扫描结果的导出行。
    fn scan_rows(&self) -> Vec<ScanExportRow> {
        let rules = self.rules();
        let base = self.base_string();

        (1u8..=254)
            .map(|idx| {
                let cell = &self.cells[idx as usize];
                let state = match cell.status {
                    Status::Disabled => "disabled",
                    Status::Idle => "idle",
                    Status::Scanning => "scanning",
                    Status::Done => "done",
                };

                let (tier, rtt_ms, detail) = match cell.outcome.as_ref() {
                    Some(ProbeOutcome::Alive { rtt }) => {
                        let tier = match cell.outcome.as_ref().unwrap().tier_with(&rules) {
                            Tier::Fast => "fast",
                            Tier::Medium => "medium",
                            Tier::Slow => "slow",
                            Tier::NoReply => "noreply",
                            Tier::Suspect => "suspect",
                        };
                        (tier, Some(rtt.as_millis()), "alive".to_string())
                    }
                    Some(ProbeOutcome::Timeout) => {
                        ("noreply", None, "timeout".to_string())
                    }
                    Some(ProbeOutcome::Unreachable) => {
                        ("noreply", None, "unreachable".to_string())
                    }
                    Some(ProbeOutcome::PermissionDenied) => {
                        ("noreply", None, "perm-denied".to_string())
                    }
                    Some(ProbeOutcome::Error(e)) => {
                        ("error", None, format!("err:{e}"))
                    }
                    None => ("pending", None, state.to_string()),
                };

                ScanExportRow {
                    ip: format!("{base}.{idx}"),
                    index: idx,
                    state,
                    tier,
                    rtt_ms,
                    detail,
                }
            })
            .collect()
    }

    /// 将主页扫描结果写入 CSV 文件。
    pub(super) fn export_scan_csv(&mut self) {
        let rows = self.scan_rows();
        let mut out = String::from("ip,index,state,tier,rtt_ms,detail\n");
        for r in &rows {
            let rtt = r.rtt_ms.map(|v| v.to_string()).unwrap_or_default();
            out.push_str(&format!(
                "{},{},{},{},{},{}\n",
                csv_escape(&r.ip),
                r.index,
                r.state,
                r.tier,
                rtt,
                csv_escape(&r.detail),
            ));
        }

        let path = "rscping-scan.csv";
        let text = match std::fs::write(path, out) {
            Ok(()) => format!("已导出 {path}"),
            Err(e) => format!("导出 CSV 失败：{e}"),
        };
        self.status_notice = Some(text);
    }

    /// 将主页扫描结果写入 JSON 文件。
    pub(super) fn export_scan_json(&mut self) {
        let rows = self.scan_rows();
        let mut out = String::from("[\n");
        let len = rows.len();
        for (i, r) in rows.iter().enumerate() {
            let rtt = r
                .rtt_ms
                .map(|v| v.to_string())
                .unwrap_or_else(|| "null".into());
            out.push_str(&format!(
                "  {{\"ip\":\"{}\",\"index\":{},\"state\":\"{}\",\"tier\":\"{}\",\"rtt_ms\":{},\"detail\":\"{}\"}}{}",
                json_escape(&r.ip),
                r.index,
                json_escape(r.state),
                json_escape(r.tier),
                rtt,
                json_escape(&r.detail),
                if i + 1 == len { "\n" } else { ",\n" },
            ));
        }
        out.push_str("]\n");

        let path = "rscping-scan.json";
        let text = match std::fs::write(path, out) {
            Ok(()) => format!("已导出 {path}"),
            Err(e) => format!("导出 JSON 失败：{e}"),
        };
        self.status_notice = Some(text);
    }

    fn show_ping_viewport(&mut self, ctx: &egui::Context) {
        let ping = Arc::clone(&self.ping);
        let (open, running) = {
            let p = self.lock_ping();
            (p.is_open(), p.is_running())
        };
        if !open {
            return;
        }
        if running {
            ctx.request_repaint();
        }

        ctx.show_viewport_deferred(
            ping::viewport_id(),
            egui::ViewportBuilder::default()
                .with_title("Rscping · 连续 Ping")
                .with_inner_size([720.0, 480.0])
                .with_min_inner_size([720.0, 480.0]),
            move |ui, _class| {
                let mut p = ping.lock().unwrap_or_else(|e| e.into_inner());
                if ui.input(|i| i.viewport().close_requested()) {
                    p.close();
                    return;
                }
                p.poll_events();
                p.draw(ui);
            },
        );
    }

    fn rules(&self) -> TierRules {
        self.thresholds.for_mode(self.mode)
    }

    fn base_string(&self) -> String {
        let b = self.spec.base();
        format!("{}.{}.{}", b[0], b[1], b[2])
    }

    fn on_prefix_changed(&mut self) {
        match TargetSpec::from_prefix(&self.prefix) {
            Ok(spec) => {
                self.spec = spec;
                self.prefix_valid = true;
            }
            Err(_) => self.prefix_valid = false,
        }
    }

    // ---------- 扫描 ----------
    fn start_scan(&mut self) {
        if self.scanning || !self.prefix_valid {
            return;
        }
        for cell in &mut self.cells {
            if cell.status == Status::Disabled {
                continue;
            }
            cell.status = Status::Idle;
            cell.outcome = None;
            cell.scale = Spring::new();
            cell.dx = 0.0;
            cell.dy = 0.0;
            cell.dvx = 0.0;
            cell.dvy = 0.0;
            cell.dragging = false;
            cell.was_hovered = false;
        }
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

    fn stop_scan(&mut self) {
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

    // ---------- 高亮状态 ----------
    fn group_of(&self, idx: usize) -> Highlight {
        if idx == 0 || idx == 255 {
            return Highlight::Abnormal;
        }
        match self.cells[idx].outcome.as_ref() {
            Some(o) if o.is_alive() => Highlight::Online,
            _ => Highlight::Offline,
        }
    }

    fn on_double_click(&mut self, idx: usize) {
        for cell in &mut self.cells {
            if cell.dragging {
                cell.dragging = false;
            }
        }
        let want = self.group_of(idx);
        self.hl = if self.hl == want { Highlight::None } else { want };
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // 1. 收取事件；丢弃过期轮次。
        if let Some(mut rx) = self.rx.take() {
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
            } else {
                self.rx = Some(rx);
            }
        }

        // 2. 步进弹簧 + 拖拽回弹
        let dt = ctx.input(|i| i.stable_dt).min(0.033);
        let mut moving = false;
        for cell in &mut self.cells {
            if cell.scale.step(dt) {
                moving = true;
            }
            if !cell.dragging {
                if cell.dx.abs() > 0.01 || cell.dvx.abs() > 0.01 {
                    cell.dvx += (-cell.dx * 320.0 - cell.dvx * 12.0) * dt;
                    cell.dx += cell.dvx * dt;
                    moving = true;
                }
                if cell.dy.abs() > 0.01 || cell.dvy.abs() > 0.01 {
                    cell.dvy += (-cell.dy * 320.0 - cell.dvy * 12.0) * dt;
                    cell.dy += cell.dvy * dt;
                    moving = true;
                }
            }
        }

        // 仅在存在动画时请求重绘。
        if moving || self.scanning || !self.sparks.is_empty() {
            ctx.request_repaint();
        }

        // 3. 布局
        ui.vertical(|ui| {
            self.draw_header(ui);
            self.draw_matrix(ui);
            self.draw_footer(ui);
        });

        // 4. 连续 Ping 视口
        self.show_ping_viewport(&ctx);

        // 5. 关于页
        if self.show_about {
            let path = "%APPDATA%\\rscping\\thresholds.ini".to_string();
            egui::Window::new("关于 Rscping")
                .collapsible(false)
                .show(&ctx, |ui| {
                    ui.label("Rscping · C网群PING");
                    ui.label("作者：meimingziyongle + deepseek");
                    ui.label("灵感来源：CPing 0.9（唐开春，2004）");
                    ui.label("技术栈：Rust · egui · winping-rs · tokio");
                    ui.separator();
                    ui.label(format!("状态区间配置：{path}"));
                    ui.label("修改后重启生效；运行中改文件不热重载。");
                    if ui.button("关闭").clicked() {
                        self.show_about = false;
                    }
                });
        }
    }
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c <= '\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            _ => out.push(c),
        }
    }
    out
}