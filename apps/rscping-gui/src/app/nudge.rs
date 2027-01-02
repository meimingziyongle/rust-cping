//! 后台唤醒线程与按窗口分级重绘调度。
//!
//! 关闭 vsync 后不再依赖窗口交换来驱动帧：这里由后台线程按「前景 / 背景可见 / 被遮挡」
//! 三档控制各窗口的失效节奏，空闲时只保留 250ms 保活节拍。

use crate::ping::PingWindowManager;
use crate::util::now_millis;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// 启动后台唤醒线程（进程生命周期内常驻）。
pub(super) fn spawn_keepalive(ping: &PingWindowManager, home_busy: Arc<AtomicBool>) {
    let active = ping.active_flag();
    let activities = ping.activity_list();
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
            let now = now_millis() as u64;
            if !any_active && !busy_home && now.saturating_sub(last_keepalive) < 250 {
                continue;
            }
            last_keepalive = now;
            #[cfg(windows)]
            {
                let list = activities.lock().map(|v| v.clone()).unwrap_or_default();
                nudge_own_windows(now, &list, busy_home, &mut sched);
            }
            #[cfg(not(windows))]
            let _ = (&activities, now, busy_home);
        }
    });
}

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

/// 给本进程所有可见顶层窗口直接补发一条 WM_PAINT。
///
/// Windows 不会给被其它窗口遮挡（即「靠后」）的窗口派发系统 WM_PAINT，
/// egui 的 request_repaint 在这种状态下也可能不再产生新帧，连续 Ping 的
/// 界面就会停住不动。这里直接投递 WM_PAINT，让窗口照常走
/// RedrawRequested → 完整 UI pass 的路径，后台也能持续刷新。
///
/// 按「前景 / 背景可见 / 被遮挡」三档控制每个窗口的失效节奏，并用各窗口
/// 自己的探测活动时钟判断动画阶段：只给正在看的窗口满帧率，其余窗口降档，
/// 观感几乎无差别但重绘量大幅下降。
#[cfg(windows)]
fn nudge_own_windows(
    now_ms: u64,
    activities: &[(String, Arc<crate::ping::Activity>)],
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
