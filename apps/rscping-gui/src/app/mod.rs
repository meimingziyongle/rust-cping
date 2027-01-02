//! 应用状态与主窗口调度。
//! 事件按轮次投递，过期轮次的事件由接收侧丢弃。

mod draw;
pub(crate) mod theme;

use crate::config::{self, ProbeMode, Thresholds};
use crate::device::{self, DeviceInfo};
use crate::nic::{self, NicInfo};
use crate::ping::{Activity, PingWindowManager};
use crate::update::{UpdateStatus, Updater};
use crate::{EVENT_CAP, HOSTS, runtime};
use eframe::egui;
use egui::Pos2;
use rscping_core::{ProbeBackend, ProbeOutcome, TargetSpec, Tier, TierRules};
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::Semaphore;
use tokio::sync::mpsc::{self, Receiver, error::TryRecvError};

const NOTICE_LIFE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Highlight {
    #[default]
    None,
    Online,
    Offline,
    Abnormal,
}

impl Highlight {
    pub(super) fn label(self) -> &'static str {
        match self {
            Highlight::None => "",
            Highlight::Online => "在线",
            Highlight::Offline => "离线",
            Highlight::Abnormal => "异常",
        }
    }
}

/// 单元格的视觉类别（对齐 v4 预览的 data-kind）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Dis,
    Idle,
    Scan,
    Fast,
    Medium,
    Slow,
    NoReply,
    Suspect,
}

impl Kind {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Kind::Dis => "dis",
            Kind::Idle => "idle",
            Kind::Scan => "scan",
            Kind::Fast => "fast",
            Kind::Medium => "medium",
            Kind::Slow => "slow",
            Kind::NoReply => "noreply",
            Kind::Suspect => "suspect",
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

/// 主页展示模式：表单（列表）或图形（22×12 网格）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ViewMode {
    Grid,
    Table,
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
    /// 是否仍在运动（目标与当前位置不一致，或仍有速度）。
    fn active(&self) -> bool {
        (self.pos - self.target).abs() >= 0.001 || self.vel.abs() >= 0.001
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

/// 服务标识出现时的弹入动画时长（毫秒）。
pub(super) const OPS_MARK_POP_MS: u64 = 220;

struct Cell {
    status: Status,
    outcome: Option<ProbeOutcome>,
    /// 探测到的可用运维功能位图（见 `ops::OPS`）；0 表示未探测到。
    ops: u8,
    /// 服务标识出现时间（弹入动画起点）。
    bubble_t0: Option<Instant>,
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
            ops: 0,
            bubble_t0: None,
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

pub(super) struct Spark {
    pub born: Instant,
    pub angle: f32,
    pub dist: f32,
    pub color: egui::Color32,
    pub center: Pos2,
    pub life_ms: f32,
}

enum ScanEvent {
    Started { index: u8 },
    Result { index: u8, outcome: ProbeOutcome },
    Finished,
}

/// 应用状态。
pub(crate) struct App {
    nics: Vec<NicInfo>,
    segs: [String; 3],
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
    ping: PingWindowManager,

    mode: ProbeMode,
    hl: Highlight,
    thresholds: Thresholds,
    show_about: bool,
    about_closing_enabled: bool,
    /// 更新状态（启动后后台检查一次；下载/替换均由用户在关于页手动触发）。
    updater: Arc<Updater>,
    /// 关于页顶部展示的应用图标纹理（来自 docs/brand）。
    logo_tex: egui::TextureHandle,
    avatar_tex: egui::TextureHandle,
    /// 「更新包已下载」时是否已经自动打开过关于页（避免用户点「稍后」后被反复弹开）。
    about_ready_auto_opened: bool,
    sparks: Vec<Spark>,
    notice: Option<(String, Instant)>,
    rng: u64,

    /// 主页展示模式。
    pub(super) view_mode: ViewMode,
    /// 本机所有 IPv4 地址，用于主页特殊高亮。
    pub(super) local_ips: Vec<Ipv4Addr>,
    /// IP 三段输入当前焦点与“已全选”标记（Windows 控制面板式交互）。
    pub(super) seg_focus: Option<usize>,
    pub(super) seg_select: bool,
    /// 本帧鼠标悬停的格子（用于统一的悬停描边层）。
    pub(super) hovered_cell: Option<usize>,
    /// 上次检查 Windows 主题的时间。
    theme_checked: Instant,
    /// 主页是否有动画/提示在跑：由主线程每帧写入，后台唤醒线程据此按 ~60fps 补帧。
    home_busy: Arc<AtomicBool>,
    /// 运维功能探测结果队列：`(轮次, 格号, 位图)`。
    detect_results: Arc<Mutex<Vec<(u64, u8, u8)>>>,
    /// 探测轮次标记：新扫描/重置时自增，过期探测结果作废。
    detect_epoch: Arc<AtomicU64>,
    /// 是否已完成过一轮群 Ping（完成后「探测」按钮才可用）。
    ops_ready: bool,
    /// 是否正在跑服务探测（按钮显示“探测中”并防重复点击）。
    ops_running: bool,

    // ---------- 设备画像 ----------
    /// 每格的设备画像（主机名、MAC、厂商），下标 = IP 末段。
    devices: Vec<DeviceInfo>,
    /// 设备画像结果队列：`(轮次, 格号, 画像)`；格号 255 为本轮结束标记。
    dev_results: Arc<Mutex<Vec<(u64, u8, DeviceInfo)>>>,
    /// 设备画像轮次标记：新扫描/重置时自增，过期结果作废。
    dev_epoch: Arc<AtomicU64>,
}

impl App {
    pub(crate) fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let app = Self::new_with_ctx(&cc.egui_ctx);
        // 每次启动只检查一次更新：后台线程静默执行，离线或失败都不打扰使用。
        app.updater.spawn_check();
        app
    }

    /// 自更新后由 `--updated` 拉起时提示当前版本（调用方：`main.rs`）。
    pub(crate) fn notify_updated(&mut self) {
        self.set_notice(format!("已更新到 v{}", env!("CARGO_PKG_VERSION")));
    }

    pub(crate) fn new_with_ctx(ctx: &egui::Context) -> Self {
        // 启动时读取 Windows 应用主题，之后按固定间隔检查是否切换。
        theme::set_dark(theme::system_prefers_dark().unwrap_or(false));
        theme::install_theme(ctx);
        let nics = nic::enumerate();
        let local_ips = nic::local_ipv4s();
        // 默认使用当前主要使用的网卡（默认路由所在网卡）；没有网卡时退回 192.168.0。
        let active = nic::primary(&nics);
        let segs = match active {
            Some(n) => {
                let p = n.prefix;
                [p[0].to_string(), p[1].to_string(), p[2].to_string()]
            }
            None => ["192".to_string(), "168".to_string(), "0".to_string()],
        };
        // 按当前主要使用的网卡自动选择测试模式：WLAN / Wi-Fi 等无线网卡默认无线模式，否则有线。
        let mode = match active {
            Some(n) if n.is_wireless => ProbeMode::Wifi,
            _ => ProbeMode::Wired,
        };
        let spec = TargetSpec::from_prefix(&segs.join(".")).expect("default prefix");
        let backend = Arc::new(
            rscping_probe_win::WinPingBackend::new()
                .expect("winping 初始化失败（检查 ICMP 权限）"),
        );
        let (thresholds, config_warning) = config::load_thresholds();
        let cells = (0..=255u8).map(Cell::new).collect();
        let ping = PingWindowManager::new(Arc::clone(&backend));
        // 后台唤醒线程：窗口失焦/被遮挡时仍按固定频率唤醒重绘，保证连续 Ping 界面持续刷新。
        let home_busy = Arc::new(AtomicBool::new(false));
        let detect_results: Arc<Mutex<Vec<(u64, u8, u8)>>> = Arc::new(Mutex::new(Vec::new()));
        let detect_epoch = Arc::new(AtomicU64::new(0));
        let dev_results: Arc<Mutex<Vec<(u64, u8, DeviceInfo)>>> = Arc::new(Mutex::new(Vec::new()));
        let dev_epoch = Arc::new(AtomicU64::new(0));
        {
            let active = ping.active_flag();
            let activities = ping.activity_list();
            let home_busy = Arc::clone(&home_busy);
            std::thread::spawn(move || {
                #[cfg(windows)]
                let mut sched = NudgeSched::default();
                // 无活动时仍保留主窗口 250ms 一帧的保活节拍：active 标记只能在主窗口
                // UI pass（manager.show）里刷新，若完全跳过，在子窗口里点「继续 Ping」
                // 后主窗口没有任何输入事件，active 永远无法恢复，界面就此冻结。
                let mut last_keepalive: u64 = 0;
                loop {
                    // Windows 上 sleep 走高精度定时器（实测 12ms 约 12.6ms），
                    // 而 park_timeout 会被 15.6ms 系统时钟量化，帧节奏会明显抖动。
                    std::thread::sleep(Duration::from_millis(4));
                    let busy_home = home_busy.load(Ordering::Relaxed);
                    let any_active = active.load(Ordering::Relaxed);
                    let now = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis() as u64;
                    if !any_active && !busy_home && now.saturating_sub(last_keepalive) < 250 {
                        continue;
                    }
                    last_keepalive = now;
                    // 分级控帧（类似 DLSS/FSR：算力留给正在看的前景窗口）：
                    //  · 前景连续 Ping 窗口：按压段 ~60fps，淡出段 ~40/20fps
                    //  · 其它可见连续 Ping 窗口：降一档（~40/20fps），肉眼仍连贯
                    //  · 被完全遮挡的窗口：停止动画重绘（数据仍在后台累积），每 500ms 保活一帧
                    //  · 主窗口：有动画（悬停弹簧、粒子、扫描、提示、服务标识弹入）时 ~60fps，
                    //    空闲时每 250ms 一帧维持子视口注册与 active 状态
                    #[cfg(windows)]
                    {
                        let list = activities
                            .lock()
                            .map(|v| v.clone())
                            .unwrap_or_default();
                        nudge_own_windows(now, &list, busy_home, &mut sched);
                    }
                    #[cfg(not(windows))]
                    let _ = (&activities, now, busy_home);
                }
            });
        }
        let notice = config_warning.map(|w| (w, Instant::now()));
        let updater = Arc::new(Updater::new(ctx));
        let (logo_w, logo_h, logo_px) = crate::brand::rgba();
        let logo_tex = ctx.load_texture(
            "rscping_logo",
            egui::ColorImage::from_rgba_unmultiplied(
                [*logo_w as usize, *logo_h as usize],
                logo_px,
            ),
            egui::TextureOptions::LINEAR,
        );
        let (av_w, av_h, av_px) = crate::brand::avatar_rgba();
        let avatar_tex = ctx.load_texture(
            "about_avatar",
            egui::ColorImage::from_rgba_unmultiplied([*av_w as usize, *av_h as usize], av_px),
            egui::TextureOptions::LINEAR,
        );
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64
            | 1;

        Self {
            nics,
            segs,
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
            mode,
            hl: Highlight::None,
            thresholds,
            show_about: false,
            about_closing_enabled: false,
            updater,
            logo_tex,
            avatar_tex,
            about_ready_auto_opened: false,
            sparks: Vec::new(),
            notice,
            rng: seed,
            view_mode: ViewMode::Grid,
            local_ips,
            seg_focus: None,
            seg_select: false,
            hovered_cell: None,
            theme_checked: Instant::now(),
            home_busy,
            detect_results,
            detect_epoch,
            ops_ready: false,
            ops_running: false,
            devices: vec![DeviceInfo::default(); HOSTS],
            dev_results,
            dev_epoch,
        }
    }

    /// 伪随机数（xorshift64*），仅用于粒子角度/距离的抖动，不用于安全用途。
    pub(super) fn next_rand(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        let v = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
        ((v >> 40) as f32) / ((1u32 << 24) as f32)
    }

    pub(crate) fn open_ping(&mut self, ip: &str) {
        let Ok(addr) = ip.parse::<Ipv4Addr>() else {
            return;
        };
        let rules = self.rules();
        self.ping.open(addr, rules);
        self.set_notice(format!("已复制命令：ping -t {ip}；已打开连续 Ping"));
    }

    pub(super) fn set_notice(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Instant::now()));
    }

    pub(super) fn notice_text(&mut self) -> Option<String> {
        if self
            .notice
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() >= NOTICE_LIFE)
        {
            self.notice = None;
        }
        self.notice.as_ref().map(|(text, _)| text.clone())
    }

    pub(super) fn notice_active(&self) -> bool {
        self.notice
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() < NOTICE_LIFE)
    }

    pub(super) fn set_nic(&mut self, prefix: &str) {
        let parts: Vec<&str> = prefix.split('.').collect();
        if parts.len() != 3 {
            return;
        }
        for i in 0..3 {
            self.segs[i] = parts[i].to_string();
        }
        self.on_prefix_changed();
        self.set_notice(format!("已切换网卡网段：{prefix}.0/24"));
    }

    /// 三段前缀文本 → 前缀字符串；任一段为空或越界时返回 None。
    pub(super) fn segs_prefix(&self) -> Option<String> {
        let mut nums = [0u16; 3];
        for (i, s) in self.segs.iter().enumerate() {
            if s.is_empty() || s.len() > 3 || !s.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let Ok(n) = s.parse::<u16>() else {
                return None;
            };
            if n > 255 {
                return None;
            }
            nums[i] = n;
        }
        Some(format!("{}.{}.{}", nums[0], nums[1], nums[2]))
    }

    fn on_prefix_changed(&mut self) {
        for s in &mut self.segs {
            let digits: String = s.chars().filter(|c| c.is_ascii_digit()).take(3).collect();
            *s = digits;
        }
        self.refresh_spec();
    }

    /// 输入框失焦时整理：空 → 0，超过 255 → 255。
    pub(super) fn normalize_seg(&mut self, i: usize) {
        let n: u16 = self.segs[i].parse().unwrap_or(0).min(255);
        let normalized = n.to_string();
        if self.segs[i] != normalized {
            self.segs[i] = normalized;
        }
        self.refresh_spec();
    }

    fn refresh_spec(&mut self) {
        match self.segs_prefix() {
            Some(prefix) => match TargetSpec::from_prefix(&prefix) {
                Ok(spec) => {
                    let changed = spec.base() != self.spec.base();
                    self.spec = spec;
                    self.prefix_valid = true;
                    if changed {
                        self.reset_results();
                    }
                }
                Err(_) => self.prefix_valid = false,
            },
            None => self.prefix_valid = false,
        }
    }

    /// 网段变化时清空上一轮扫描结果，避免旧网段的颜色残留在新网段上。
    fn reset_results(&mut self) {
        if let Some(stop) = &self.stop_flag {
            stop.store(true, Ordering::Relaxed);
        }
        self.cancel_ops_detection();
        self.cancel_device_probe();
        self.ops_ready = false;
        self.ops_running = false;
        self.epoch = self.epoch.wrapping_add(1);
        self.rx = None;
        self.scanning = false;
        self.started_at = None;
        self.finished_at = None;
        self.alive = 0;
        self.sparks.clear();
        for cell in &mut self.cells {
            if cell.status != Status::Disabled {
                cell.status = Status::Idle;
            }
            cell.outcome = None;
            cell.ops = 0;
            cell.bubble_t0 = None;
            cell.scale = Spring::new();
            cell.dx = 0.0;
            cell.dy = 0.0;
            cell.dvx = 0.0;
            cell.dvy = 0.0;
            cell.dragging = false;
            cell.was_hovered = false;
        }
    }

    fn show_ping_viewport(&mut self, ctx: &egui::Context) {
        self.ping.show(ctx);
    }

    pub(super) fn rules(&self) -> TierRules {
        self.thresholds.for_mode(self.mode)
    }

    pub(super) fn base_string(&self) -> String {
        let b = self.spec.base();
        format!("{}.{}.{}", b[0], b[1], b[2])
    }

    pub(super) fn kind_of(&self, idx: usize, rules: TierRules) -> Kind {
        if idx == 0 || idx == 255 {
            return Kind::Dis;
        }
        let cell = &self.cells[idx];
        match cell.status {
            Status::Disabled => Kind::Dis,
            Status::Idle => Kind::Idle,
            Status::Scanning => Kind::Scan,
            Status::Done => match cell.outcome.as_ref().map(|o| o.tier_with(&rules)) {
                Some(Tier::Fast) => Kind::Fast,
                Some(Tier::Medium) => Kind::Medium,
                Some(Tier::Slow) => Kind::Slow,
                Some(Tier::NoReply) => Kind::NoReply,
                Some(Tier::Suspect) => Kind::Suspect,
                None => Kind::Idle,
            },
        }
    }

    /// 当前是否有可导出的扫描结果。
    pub(super) fn has_results(&self) -> bool {
        self.cells
            .iter()
            .enumerate()
            .any(|(i, c)| i != 0 && i != 255 && c.outcome.is_some())
    }

    // ---------- 主页导出 ----------
    fn export_path(&self, ext: &str) -> Option<PathBuf> {
        let dir = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .map(|p| p.join("Downloads"))
            .filter(|p| p.is_dir())
            .or_else(|| std::env::current_dir().ok())?;
        Some(dir.join(format!("rscping-{}-{}.{}", self.base_string(), now_millis(), ext)))
    }

    pub(crate) fn export_home(&mut self, ctx: &egui::Context, json: bool) {
        let rules = self.rules();
        let base = self.base_string();
        let mut csv = String::from("ip,status,tier,rtt_ms\n");
        let mut json_body = String::from("[\n");
        let mut rows = 0usize;

        for idx in 0..HOSTS {
            let ip = format!("{base}.{idx}");
            let kind = self.kind_of(idx, rules);
            let outcome = self.cells[idx].outcome.as_ref();
            let (status, rtt) = match outcome {
                Some(ProbeOutcome::Alive { rtt }) => ("alive", Some(rtt.as_millis() as u64)),
                Some(_) => ("timeout", None),
                None => match self.cells[idx].status {
                    Status::Disabled => ("disabled", None),
                    Status::Scanning => ("scanning", None),
                    _ => ("idle", None),
                },
            };
            let tier = kind.as_str();
            csv.push_str(&format!(
                "{ip},{status},{tier},{}\n",
                rtt.map(|v| v.to_string()).unwrap_or_default()
            ));
            json_body.push_str(&format!(
                "  {{\"ip\":\"{ip}\",\"status\":\"{status}\",\"tier\":\"{tier}\",\"rtt_ms\":{}}}{}\n",
                rtt.map(|v| v.to_string()).unwrap_or_else(|| "null".into()),
                if idx + 1 == HOSTS { "" } else { "," }
            ));
            if outcome.is_some() {
                rows += 1;
            }
        }
        json_body.push_str("]\n");

        let ext = if json { "json" } else { "csv" };
        let Some(path) = self.export_path(ext) else {
            self.set_notice(format!("导出 {} 失败：找不到可写目录", ext.to_uppercase()));
            return;
        };
        let content = if json { json_body } else { csv };
        let label = if json { "JSON" } else { "CSV" };
        match std::fs::write(&path, content) {
            Ok(()) => {
                let path_text = path.display().to_string();
                ctx.copy_text(path_text.clone());
                self.set_notice(format!(
                    "已导出 {label}（{rows} 条），路径已复制\n{path_text}"
                ));
            }
            Err(e) => self.set_notice(format!("导出 {label} 失败：{e}")),
        }
    }

    // ---------- 运维功能探测 ----------
    /// 作废进行中的探测（新一轮扫描或重置时调用）。
    fn cancel_ops_detection(&mut self) {
        self.detect_epoch.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut q) = self.detect_results.lock() {
            q.clear();
        }
    }

    /// 按钮触发：对整张表里存活的主机并发探测右键运维功能对应的端口，
    /// 任一功能可用即写入结果队列并唤醒界面，在格子右上角挂出小气泡。
    fn start_ops_detection(&mut self, ctx: &egui::Context) {
        if !self.ops_ready || self.ops_running {
            return;
        }
        // 重跑探测：先清掉上一轮的气泡与结果。
        for cell in &mut self.cells {
            cell.ops = 0;
            cell.bubble_t0 = None;
        }
        let base = self.base_string();
        let mut targets: Vec<(u8, Ipv4Addr)> = Vec::new();
        for idx in 1..255u8 {
            if matches!(
                self.cells[idx as usize].outcome,
                Some(ProbeOutcome::Alive { .. })
            ) && let Ok(addr) = format!("{base}.{idx}").parse::<Ipv4Addr>()
            {
                targets.push((idx, addr));
            }
        }
        if targets.is_empty() {
            self.set_notice("没有存活主机，无法探测服务".to_string());
            return;
        }
        let epoch = self.detect_epoch.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        self.ops_running = true;
        let results = Arc::clone(&self.detect_results);
        let cancel = Arc::clone(&self.detect_epoch);
        let ctx = ctx.clone();
        runtime().spawn(async move {
            let sem = Arc::new(Semaphore::new(96));
            let mut tasks = Vec::with_capacity(targets.len());
            for (idx, addr) in targets {
                let sem = Arc::clone(&sem);
                let results = Arc::clone(&results);
                let cancel = Arc::clone(&cancel);
                let ctx = ctx.clone();
                tasks.push(tokio::spawn(async move {
                    let Ok(_permit) = sem.acquire().await else {
                        return;
                    };
                    if cancel.load(Ordering::Relaxed) != epoch {
                        return;
                    }
                    let mask = tokio::task::spawn_blocking(move || {
                        crate::ops::probe_ops(addr, Duration::from_millis(250))
                    })
                    .await
                    .unwrap_or(0);
                    if mask != 0 && cancel.load(Ordering::Relaxed) == epoch {
                        if let Ok(mut q) = results.lock() {
                            q.push((epoch, idx, mask));
                        }
                        ctx.request_repaint();
                    }
                }));
            }
            for h in tasks {
                let _ = h.await;
            }
            // 结束标记（格号 255 保留，不可能是有效主机索引）。
            if cancel.load(Ordering::Relaxed) == epoch {
                if let Ok(mut q) = results.lock() {
                    q.push((epoch, u8::MAX, 0));
                }
                ctx.request_repaint();
            }
        });
    }

    // ---------- 设备画像 ----------
    /// 作废在途的设备画像探测并清空当前画像。
    fn cancel_device_probe(&mut self) {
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
        let base = self.base_string();
        let mut targets: Vec<(u8, Ipv4Addr)> = Vec::new();
        for idx in 1..255u8 {
            if matches!(
                self.cells[idx as usize].outcome,
                Some(ProbeOutcome::Alive { .. })
            ) && let Ok(addr) = format!("{base}.{idx}").parse::<Ipv4Addr>()
            {
                targets.push((idx, addr));
            }
        }
        if targets.is_empty() {
            return;
        }
        let epoch = self.dev_epoch.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        let results = Arc::clone(&self.dev_results);
        let cancel = Arc::clone(&self.dev_epoch);
        let ctx = ctx.clone();
        runtime().spawn(async move {
            let sem = Arc::new(Semaphore::new(24));
            let mut tasks = Vec::with_capacity(targets.len());
            for (idx, addr) in targets {
                let sem = Arc::clone(&sem);
                let results = Arc::clone(&results);
                let cancel = Arc::clone(&cancel);
                let ctx = ctx.clone();
                tasks.push(tokio::spawn(async move {
                    let Ok(_permit) = sem.acquire().await else {
                        return;
                    };
                    if cancel.load(Ordering::Relaxed) != epoch {
                        return;
                    }
                    let info = tokio::task::spawn_blocking(move || {
                        device::probe(addr, Duration::from_millis(250))
                    })
                    .await
                    .unwrap_or_default();
                    if cancel.load(Ordering::Relaxed) != epoch {
                        return;
                    }
                    if !info.is_empty() {
                        if let Ok(mut q) = results.lock() {
                            q.push((epoch, idx, info));
                        }
                        ctx.request_repaint();
                    }
                }));
            }
            for h in tasks {
                let _ = h.await;
            }
            if cancel.load(Ordering::Relaxed) == epoch {
                if let Ok(mut q) = results.lock() {
                    q.push((epoch, u8::MAX, DeviceInfo::default()));
                }
                ctx.request_repaint();
            }
        });
    }

    /// 悬停提示用的设备摘要行：主机名 / 厂商 / MAC，全空时返回空串。
    pub(super) fn device_summary(&self, idx: usize) -> String {
        let info = &self.devices[idx];
        let mut parts: Vec<String> = Vec::new();
        if let Some(name) = &info.name {
            parts.push(name.clone());
        }
        if let Some(vendor) = info.vendor {
            parts.push(vendor.to_string());
        }
        if let Some(mac) = info.mac_text() {
            parts.push(mac);
        }
        parts.join(" · ")
    }

    /// 表单视图「设备」列显示文本：主机名优先，其次厂商。
    pub(super) fn device_label(&self, idx: usize) -> String {
        let info = &self.devices[idx];
        if let Some(name) = &info.name {
            return name.clone();
        }
        info.vendor.unwrap_or("").to_string()
    }

    // ---------- 扫描 ----------
    fn start_scan(&mut self) {
        if self.scanning || !self.prefix_valid {
            return;
        }
        self.cancel_ops_detection();
        self.cancel_device_probe();
        self.ops_ready = false;
        self.ops_running = false;
        for cell in &mut self.cells {
            cell.ops = 0;
            cell.bubble_t0 = None;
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
        let msg = if self.hl == Highlight::None {
            "高亮已关闭".to_string()
        } else {
            format!("高亮{}IP · 再次双击关闭", self.hl.label())
        };
        self.set_notice(msg);
    }

    pub(super) fn toggle_mode(&mut self, mode: ProbeMode) {
        self.mode = mode;
        let rules = self.rules();
        let name = match mode {
            ProbeMode::Wired => "有线 RJ45",
            ProbeMode::Wifi => "无线 WiFi",
        };
        self.set_notice(format!("{name} · {}/{} ms", rules.fast_max_ms(), rules.medium_max_ms()));
    }

    pub(crate) fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();

        // 0. 轮询 Windows 应用主题（约每 600ms 一次），变化时实时切换并重绘。
        if self.theme_checked.elapsed() >= Duration::from_millis(600) {
            self.theme_checked = Instant::now();
            if let Some(dark) = theme::system_prefers_dark()
                && dark != theme::is_dark()
            {
                theme::set_dark(dark);
                theme::install_theme(&ctx);
                ctx.request_repaint();
            }
        }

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
                // 首次（或新的一轮）群 Ping 扫完：解锁「探测」按钮，同时开始设备画像。
                self.ops_ready = true;
                self.start_device_probe(&ctx);
            } else {
                self.rx = Some(rx);
            }
        }

        // 1.5 收取服务探测结果：发现新服务就更新位图并播放标识弹入。
        let got: Vec<(u64, u8, u8)> = match self.detect_results.lock() {
            Ok(mut q) => std::mem::take(&mut *q),
            Err(_) => Vec::new(),
        };
        if !got.is_empty() {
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

        // 1.6 收取设备画像结果（主机名 / MAC / 厂商），逐格写入。
        let got_dev: Vec<(u64, u8, DeviceInfo)> = match self.dev_results.lock() {
            Ok(mut q) => std::mem::take(&mut *q),
            Err(_) => Vec::new(),
        };
        if !got_dev.is_empty() {
            let cur = self.dev_epoch.load(Ordering::Relaxed);
            for (ep, idx, info) in got_dev {
                if ep != cur || idx == u8::MAX {
                    continue;
                }
                self.devices[idx as usize] = info;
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
                    cell.dvx += (-cell.dx * 340.0 - cell.dvx * 14.0) * dt;
                    cell.dx += cell.dvx * dt;
                    moving = true;
                }
                if cell.dy.abs() > 0.01 || cell.dvy.abs() > 0.01 {
                    cell.dvy += (-cell.dy * 340.0 - cell.dvy * 14.0) * dt;
                    cell.dy += cell.dvy * dt;
                    moving = true;
                }
            }
        }

        // 3. 布局：header 42 + board 326 + footer 28 = 396，不额外加段间距。
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        ui.painter().rect_filled(ui.max_rect(), 0.0, theme::c_win());
        self.hovered_cell = None;
        ui.vertical(|ui| {
            self.draw_header(ui);
            match self.view_mode {
                ViewMode::Grid => self.draw_matrix(ui),
                ViewMode::Table => self.draw_table(ui),
            }
            self.draw_footer(ui);
        });

        // 主页有动画/提示时只置忙碌标记，由后台唤醒线程按 ~60fps 补帧；
        // 不再用 egui 的即时重绘请求（关闭 vsync 后会把帧率推到几百 fps 造成悬停卡顿）。
        // 注意要在绘制之后判断：悬停触发的弹簧目标/粒子是在本帧绘制中才设置的。
        let appearing = self.cells.iter().any(|c| {
            c.ops != 0
                && c.bubble_t0.is_some_and(|t| {
                    Instant::now().duration_since(t) < Duration::from_millis(OPS_MARK_POP_MS)
                })
        });
        let mut busy = moving
            || self.scanning
            || self.ops_running
            || !self.sparks.is_empty()
            || self.notice_active()
            || appearing;
        if !busy {
            busy = self.cells.iter().any(|c| {
                c.scale.active()
                    || c.dx.abs() > 0.01
                    || c.dvx.abs() > 0.01
                    || c.dy.abs() > 0.01
                    || c.dvy.abs() > 0.01
            });
        }
        self.home_busy.store(busy, Ordering::Relaxed);

        // 4. 连续 Ping 子视口
        self.show_ping_viewport(&ctx);

        // 5. 关于页与 toast：更新包下载完成时自动打开关于页，提示用户替换程序包。
        let ready = matches!(self.updater.status(), UpdateStatus::Ready { .. });
        if !ready {
            self.about_ready_auto_opened = false;
        } else if !self.show_about && !self.about_ready_auto_opened {
            self.about_ready_auto_opened = true;
            self.show_about = true;
            self.about_closing_enabled = false;
        }
        self.draw_about(&ctx);
        self.draw_toast(&ctx);
    }
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

/// 给本进程所有可见顶层窗口直接补发一条 WM_PAINT。
///
/// Windows 不会给被其它窗口遮挡（即「靠后」）的窗口派发系统 WM_PAINT，
/// egui 的 request_repaint 在这种状态下也可能不再产生新帧，连续 Ping 的
/// 界面就会停住不动。这里直接投递 WM_PAINT，让窗口照常走
/// RedrawRequested → 完整 UI pass 的路径，后台也能持续刷新。
/// 多窗口重绘调度状态（仅后台唤醒线程访问）。
#[cfg(windows)]
#[derive(Default)]
struct NudgeSched {
    /// 本进程顶层窗口缓存：`(hwnd, 连续 Ping 窗口的标题；主窗口为 None)` 与刷新时间。
    wins: Vec<(isize, Option<String>)>,
    wins_at: u64,
    /// 每个窗口上次重绘/补发的时间戳。
    last: Vec<(isize, u64)>,
    /// 每个窗口露出的采样点数缓存 `(hwnd, 露出点数, 采样时间)`：每 100ms 重新采样一次。
    vis: Vec<(isize, u32, u64)>,
}

#[cfg(windows)]
impl NudgeSched {
    fn last_of(&self, h: isize) -> u64 {
        self.last.iter().find(|(k, _)| *k == h).map(|(_, t)| *t).unwrap_or(0)
    }

    fn touch(&mut self, h: isize, now: u64) {
        match self.last.iter_mut().find(|(k, _)| *k == h) {
            Some(slot) => slot.1 = now,
            None => self.last.push((h, now)),
        }
    }
}

/// 按窗口分级补发重绘。
///
/// 关闭 swap 的 vsync 等待后，多开窗口不再互相抢占刷新周期；这里按「前景 / 背景可见 / 被遮挡」
/// 三档控制每个窗口的失效节奏，并用各窗口自己的探测活动时钟判断动画阶段：
/// 只给正在看的窗口满帧率，其余窗口降档，观感几乎无差别但重绘量大幅下降。
#[cfg(windows)]
fn nudge_own_windows(
    now_ms: u64,
    activities: &[(String, Arc<Activity>)],
    home_busy: bool,
    sched: &mut NudgeSched,
) {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT, TRUE};
    use windows_sys::Win32::Graphics::Gdi::{RDW_INVALIDATE, RedrawWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
        IsIconic, IsWindowVisible, PostMessageW, WM_PAINT, WindowFromPoint,
    };

    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> i32 {
        let list = unsafe { &mut *(lparam as *mut Vec<(isize, Option<String>)>) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid != std::process::id() {
            return TRUE;
        }
        let mut buf = [0u16; 64];
        let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        let n = n.clamp(0, buf.len() as i32) as usize;
        let title = String::from_utf16_lossy(&buf[..n]);
        let entry = if title.contains("连续 Ping") { Some(title) } else { None };
        list.push((hwnd as isize, entry));
        TRUE
    }

    /// 窗口矩形内网格式采样 + 四边内缩 16px 的边缘点，统计有多少点还露在外面
    /// （`WindowFromPoint` 命中自己）。叠在后面的窗口哪怕只露出一条窄边也能识别为「部分可见」。
    unsafe fn visible_points(hwnd: HWND, rect: &RECT) -> u32 {
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        let mut xs: Vec<i32> = Vec::with_capacity(9);
        xs.push(rect.left + 16);
        for i in 1..8 {
            xs.push(rect.left + w * i / 8);
        }
        xs.push(rect.right - 16);
        let mut ys: Vec<i32> = Vec::with_capacity(7);
        ys.push(rect.top + 16);
        for j in 1..6 {
            ys.push(rect.top + h * j / 6);
        }
        ys.push(rect.bottom - 16);
        let mut hit = 0;
        for &y in &ys {
            for &x in &xs {
                if unsafe { WindowFromPoint(POINT { x, y }) } == hwnd {
                    hit += 1;
                }
            }
        }
        hit
    }

    if now_ms.saturating_sub(sched.wins_at) >= 500 || sched.wins.is_empty() {
        let mut list: Vec<(isize, Option<String>)> = Vec::new();
        unsafe {
            EnumWindows(Some(collect), &mut list as *mut Vec<(isize, Option<String>)> as LPARAM);
        }
        sched.wins = list;
        sched.wins_at = now_ms;
    }

    let fg = unsafe { GetForegroundWindow() };
    // 决策：(hwnd, 是否可见标脏, 是否被遮挡补发)
    let mut decisions: Vec<(isize, bool, bool)> = Vec::new();

    for wi in 0..sched.wins.len() {
        let (h, ref ping_title) = sched.wins[wi];
        let hwnd = h as HWND;
        if unsafe { IsWindowVisible(hwnd) } != TRUE || unsafe { IsIconic(hwnd) } != 0 {
            sched.touch(h, now_ms);
            continue;
        }
        let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if unsafe { GetWindowRect(hwnd, &mut rc) } == 0 {
            continue;
        }
        // 可见性采样结果缓存 100ms：避免每个 4ms 帧都对每个窗口做一遍 WindowFromPoint。
        let vis = match sched.vis.iter().find(|(k, _, _)| *k == h) {
            Some(&(_, v, at)) if now_ms.saturating_sub(at) < 100 => v,
            _ => {
                let v = unsafe { visible_points(hwnd, &rc) };
                match sched.vis.iter_mut().find(|(k, _, _)| *k == h) {
                    Some(slot) => {
                        slot.1 = v;
                        slot.2 = now_ms;
                    }
                    None => sched.vis.push((h, v, now_ms)),
                }
                v
            }
        };
        let elapsed = now_ms.saturating_sub(sched.last_of(h));

        let Some(title) = ping_title else {
            // 主窗口：有动画时 ~60fps（16ms 一帧），空闲时 ≥250ms 一帧保活。
            let interval = if home_busy { 16 } else { 250 };
            if elapsed >= interval {
                if vis == 0 {
                    decisions.push((h, false, true));
                } else {
                    decisions.push((h, true, false));
                }
            }
            continue;
        };

        // 连续 Ping 子窗口：用该窗口自己的活动时钟判断动画阶段。
        let Some(act) = activities.iter().find(|(t, _)| t == title).map(|(_, a)| a) else {
            continue;
        };
        let idle = now_ms.saturating_sub(act.last_ms());
        if idle >= 900 {
            // 动画结束：不再主动重绘子窗口。
            continue;
        }
        if vis == 0 {
            // 完全被遮挡：停止动画（数据由后台采集线程照常累积），每 500ms 补一帧保活。
            if elapsed >= 500 {
                decisions.push((h, false, true));
            }
            continue;
        }
        // 分级帧间隔：前景满帧率，其余可见窗口降一档；动效曲线本身不变，只是采样点少一半。
        let foreground = hwnd == fg;
        let interval = match (foreground, idle) {
            (true, 0..300) => 12,   // 按压 + 晕染前段 ≈ 60fps
            (true, 300..450) => 25, // 回弹收尾 ≈ 40fps
            (true, _) => 50,        // 余晕淡出 ≈ 20fps
            (false, 0..300) => 25,  // 背景可见：按压段 ≈ 40fps
            (false, _) => 50,       // 背景可见：淡出 ≈ 20fps
        };
        if elapsed >= interval {
            decisions.push((h, true, false));
        }
    }

    for (h, visible_now, occluded) in decisions {
        let hwnd = h as HWND;
        sched.touch(h, now_ms);
        if occluded {
            unsafe { PostMessageW(hwnd, WM_PAINT, 0, 0) };
        } else if visible_now {
            unsafe { RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), RDW_INVALIDATE) };
        }
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    /// 无头跑一帧：验证根布局高度不溢出 592×398 且三段区域完整排下。
    #[test]
    fn root_layout_fits_design_size() {
        let ctx = egui::Context::default();
        let mut app = App::new_with_ctx(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(crate::WIN_W, crate::WIN_H),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input.clone(), |ui| app.show(ui));
        let bounds = out
            .shapes
            .iter()
            .fold(egui::Rect::NOTHING, |acc, s| acc.union(s.shape.visual_bounding_rect()));
        out.textures_delta.clear();
        assert!(bounds.max.y <= crate::WIN_H + 1.5, "内容超出底边: {:?}", bounds);
        assert!(bounds.max.x <= crate::WIN_W + 1.5, "内容超出右边: {:?}", bounds);
        // 再跑一帧，确保稳定（含提示/动画路径）
        let mut out = ctx.run_ui(input, |ui| app.show(ui));
        out.textures_delta.clear();
    }

    #[test]
    fn table_layout_fits_design_size() {
        let ctx = egui::Context::default();
        let mut app = App::new_with_ctx(&ctx);
        app.view_mode = ViewMode::Table;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(crate::WIN_W, crate::WIN_H),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.show(ui));
        let bounds = out
            .shapes
            .iter()
            .fold(egui::Rect::NOTHING, |acc, s| acc.union(s.shape.visual_bounding_rect()));
        out.textures_delta.clear();
        assert!(bounds.max.y <= crate::WIN_H + 1.5, "表单模式超出底边: {:?}", bounds);
        assert!(bounds.max.x <= crate::WIN_W + 1.5, "表单模式超出右边: {:?}", bounds);
    }

    #[test]
    fn grid_slots_cover_all_hosts_without_leading_gap() {
        const { assert!(crate::COLS * crate::ROWS >= HOSTS) };
        // 0 号格子占第 0 个槽位（不再留 4 格空位）
        assert_eq!(HOSTS, 256);
    }
}
