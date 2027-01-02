//! 应用状态与主窗口调度。
//! 事件按轮次投递，过期轮次的事件由接收侧丢弃。
//!
//! 模块划分：
//! - `scan`：群 Ping 扫描、服务探测、设备画像的后台调度与结果收取
//! - `export`：主页结果导出（CSV / JSON）
//! - `nudge`：后台唤醒线程与多窗口分级重绘
//! - `view` / `theme`：界面绘制与配色

mod view;
mod export;
mod nudge;
mod scan;
pub(crate) mod theme;

use crate::config::{self, ProbeMode, Thresholds};
use crate::device::DeviceInfo;
use crate::nic::{self, NicInfo};
use crate::ping::PingWindowManager;
use crate::update::{UpdateStatus, Updater};
use crate::util::seed_u64;
use crate::HOSTS;
use eframe::egui;
use egui::Pos2;
use rscping_core::{ProbeOutcome, TargetSpec, Tier, TierRules};
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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
    fn new(status: Status) -> Self {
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

    /// 清空本轮扫描与交互状态；0 / 255 保持禁用态。
    fn reset(&mut self) {
        let status = if self.status == Status::Disabled {
            Status::Disabled
        } else {
            Status::Idle
        };
        *self = Self::new(status);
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
    rx: Option<tokio::sync::mpsc::Receiver<(u64, ScanEvent)>>,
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
        let cells = (0..=255u8)
            .map(|idx| Cell::new(if idx == 0 || idx == 255 { Status::Disabled } else { Status::Idle }))
            .collect();
        let ping = PingWindowManager::new(Arc::clone(&backend));
        // 后台唤醒线程：窗口失焦/被遮挡时仍按分级节奏唤醒重绘，保证连续 Ping 界面持续刷新。
        let home_busy = Arc::new(AtomicBool::new(false));
        nudge::spawn_keepalive(&ping, Arc::clone(&home_busy));
        let notice = config_warning.map(|w| (w, Instant::now()));
        let updater = Arc::new(Updater::new(ctx));
        let logo_tex = load_brand_texture(ctx, "rscping_logo", crate::brand::rgba());
        let avatar_tex = load_brand_texture(ctx, "about_avatar", crate::brand::avatar_rgba());
        let seed = seed_u64() | 1;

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
            detect_results: Arc::new(Mutex::new(Vec::new())),
            detect_epoch: Arc::new(AtomicU64::new(0)),
            ops_ready: false,
            ops_running: false,
            devices: vec![DeviceInfo::default(); HOSTS],
            dev_results: Arc::new(Mutex::new(Vec::new())),
            dev_epoch: Arc::new(AtomicU64::new(0)),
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
            cell.reset();
        }
    }

    pub(super) fn rules(&self) -> TierRules {
        self.thresholds.for_mode(self.mode)
    }

    pub(super) fn base_string(&self) -> String {
        let b = self.spec.base();
        format!("{}.{}.{}", b[0], b[1], b[2])
    }

    /// 下标对应的主机地址是否为本机网卡地址。
    pub(super) fn is_local(&self, idx: usize) -> bool {
        let b = self.spec.base();
        self.local_ips
            .contains(&Ipv4Addr::new(b[0], b[1], b[2], idx as u8))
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

    /// 轮询 Windows 应用主题（约每 600ms 一次），变化时实时切换并重绘。
    fn sync_theme(&mut self, ctx: &egui::Context) {
        if self.theme_checked.elapsed() < Duration::from_millis(600) {
            return;
        }
        self.theme_checked = Instant::now();
        if let Some(dark) = theme::system_prefers_dark()
            && dark != theme::is_dark()
        {
            theme::set_dark(dark);
            theme::install_theme(ctx);
            ctx.request_repaint();
        }
    }

    /// 步进弹入弹簧与拖拽回弹，返回本帧是否仍有位移动画。
    fn step_animations(&mut self, dt: f32) -> bool {
        let mut moving = false;
        for cell in &mut self.cells {
            if cell.scale.step(dt) {
                moving = true;
            }
            if cell.dragging {
                continue;
            }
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
        moving
    }

    /// 汇总本帧是否有动画/提示在跑，供后台唤醒线程按 ~60fps 补帧。
    /// 在绘制之后调用：悬停触发的弹簧目标/粒子是在本帧绘制中才设置的。
    fn update_busy(&mut self, moving: bool) {
        let appearing = self.cells.iter().any(|c| {
            c.ops != 0
                && c.bubble_t0.is_some_and(|t| {
                    Instant::now().duration_since(t) < Duration::from_millis(OPS_MARK_POP_MS)
                })
        });
        let busy = moving
            || self.scanning
            || self.ops_running
            || !self.sparks.is_empty()
            || self.notice_active()
            || appearing
            || self.cells.iter().any(|c| {
                c.scale.active()
                    || c.dx.abs() > 0.01
                    || c.dvx.abs() > 0.01
                    || c.dy.abs() > 0.01
                    || c.dvy.abs() > 0.01
            });
        self.home_busy.store(busy, Ordering::Relaxed);
    }

    /// 更新包下载完成时自动打开关于页，提示用户替换程序包。
    fn sync_about(&mut self) {
        let ready = matches!(self.updater.status(), UpdateStatus::Ready { .. });
        if !ready {
            self.about_ready_auto_opened = false;
        } else if !self.show_about && !self.about_ready_auto_opened {
            self.about_ready_auto_opened = true;
            self.show_about = true;
            self.about_closing_enabled = false;
        }
    }

    pub(crate) fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();

        // 0. 主题同步
        self.sync_theme(&ctx);
        // 1. 收取扫描 / 服务探测 / 设备画像结果
        self.pump_scan(&ctx);
        self.pump_ops();
        self.pump_devices();
        // 2. 步进弹簧 + 拖拽回弹
        let dt = ctx.input(|i| i.stable_dt).min(0.033);
        let moving = self.step_animations(dt);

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
        self.update_busy(moving);

        // 4. 连续 Ping 子视口
        self.ping.show(&ctx);

        // 5. 关于页与 toast
        self.sync_about();
        self.draw_about(&ctx);
        self.draw_toast(&ctx);
    }
}

/// 把品牌 PNG 像素上传为 egui 纹理。
fn load_brand_texture(
    ctx: &egui::Context,
    name: &str,
    image: &(u32, u32, Vec<u8>),
) -> egui::TextureHandle {
    let (w, h, px) = image;
    ctx.load_texture(
        name,
        egui::ColorImage::from_rgba_unmultiplied([*w as usize, *h as usize], px),
        egui::TextureOptions::LINEAR,
    )
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    fn run_frame(app: &mut App, ctx: &egui::Context) -> egui::Rect {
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
        bounds
    }

    /// 无头跑一帧：验证根布局高度不溢出 592×398 且三段区域完整排下。
    #[test]
    fn root_layout_fits_design_size() {
        let ctx = egui::Context::default();
        let mut app = App::new_with_ctx(&ctx);
        let bounds = run_frame(&mut app, &ctx);
        assert!(bounds.max.y <= crate::WIN_H + 1.5, "内容超出底边: {:?}", bounds);
        assert!(bounds.max.x <= crate::WIN_W + 1.5, "内容超出右边: {:?}", bounds);
        // 再跑一帧，确保稳定（含提示/动画路径）
        run_frame(&mut app, &ctx);
    }

    #[test]
    fn table_layout_fits_design_size() {
        let ctx = egui::Context::default();
        let mut app = App::new_with_ctx(&ctx);
        app.view_mode = ViewMode::Table;
        let bounds = run_frame(&mut app, &ctx);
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
