//! 连续 Ping 动效状态。

use super::PingKind;
use std::time::{Duration, Instant};

pub(super) const HIT_MS: u64 = 720;      // 键帽按压回弹全程
pub(super) const RING_MS: u64 = 900;     // 花瓣彩点飞散
pub(super) const AMBIENT_MS: u64 = 850;  // 柔光晕染退去
pub(super) const ROW_MS: u64 = 260;
pub(super) const FLY_MS: u64 = 520;
const FX_THROTTLE_MS: u64 = 90;
const MAX_FLIES: usize = 32;

#[derive(Debug, Clone, Copy)]
pub(super) struct TimeoutFly {
    pub(super) born: Instant,
    pub(super) seq: u64,
}

#[derive(Debug)]
pub(super) struct PingFx {
    pub(super) hit: Option<Instant>,
    pub(super) ring: Option<Instant>,
    pub(super) ambient: Option<Instant>,
    pub(super) row: Option<Instant>,
    pub(super) kind: PingKind,
    pub(super) flies: Vec<TimeoutFly>,
    pub(super) generation: u64,
    last_fx: Option<Instant>,
}

impl PingFx {
    pub(super) fn new() -> Self {
        Self {
            hit: None,
            ring: None,
            ambient: None,
            row: None,
            kind: PingKind::Timeout,
            flies: Vec::new(),
            generation: 0,
            last_fx: None,
        }
    }

    pub(super) fn on_result(&mut self, kind: PingKind, seq: u64, now: Instant) {
        self.kind = kind;
        self.row = Some(now);
        if kind == PingKind::Timeout {
            self.flies.push(TimeoutFly { born: now, seq });
            if self.flies.len() > MAX_FLIES {
                self.flies.remove(0);
            }
        }

        let throttle = Duration::from_millis(FX_THROTTLE_MS);
        let allow = self
            .last_fx
            .map(|last| now.duration_since(last) >= throttle)
            .unwrap_or(true);
        if allow {
            self.hit = Some(now);
            self.ring = Some(now);
            self.ambient = Some(now);
            self.last_fx = Some(now);
        }
    }

    pub(super) fn kill(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.hit = None;
        self.ring = None;
        self.ambient = None;
        self.row = None;
        self.flies.clear();
        self.last_fx = None;
    }

    pub(super) fn prune(&mut self, now: Instant) {
        let max_life = Duration::from_millis(AMBIENT_MS.max(FLY_MS).max(HIT_MS).max(RING_MS));
        self.flies
            .retain(|f| now.duration_since(f.born) < Duration::from_millis(FLY_MS));
        if self.hit.is_some_and(|t| now.duration_since(t) >= max_life) {
            self.hit = None;
        }
        if self.ring.is_some_and(|t| now.duration_since(t) >= max_life) {
            self.ring = None;
        }
        if self.ambient.is_some_and(|t| now.duration_since(t) >= max_life) {
            self.ambient = None;
        }
        if self.row.is_some_and(|t| now.duration_since(t) >= Duration::from_millis(ROW_MS)) {
            self.row = None;
        }
    }

    pub(super) fn t(at: Option<Instant>, now: Instant, ms: u64) -> Option<f32> {
        let at = at?;
        let t = now.duration_since(at).as_secs_f32() * 1000.0 / ms as f32;
        if (0.0..=1.0).contains(&t) {
            Some(t)
        } else {
            None
        }
    }
}

/// 按键曲线：`ms < 90` 线性压到底（0→1），随后弹性回弹（衰减余弦，可略小于 0 表示上弹）。
pub(super) fn press_curve(ms: f32) -> f32 {
    if ms < 90.0 {
        (ms.max(0.0) / 90.0).clamp(0.0, 1.0)
    } else {
        let s = (ms - 90.0) / 1000.0;
        (-s * 6.5).exp() * (s * std::f32::consts::TAU * 2.2).cos()
    }
}

/// 缓出三次：用于晕染范围与花瓣飞散距离。
pub(super) fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn press_curve_hits_full_then_settles() {
        assert_eq!(press_curve(0.0), 0.0);
        assert!((press_curve(90.0) - 1.0).abs() < 0.05, "应压到底");
        assert!(press_curve(150.0) < 1.0, "随后开始回弹");
        // 回弹过程中允许轻微上弹（小于 0），但不发散
        for ms in [120.0_f32, 200.0, 300.0, 450.0, 600.0, 720.0] {
            let p = press_curve(ms);
            assert!((-0.35..=1.0).contains(&p), "ms={ms} p={p}");
        }
        assert!(press_curve(720.0).abs() < 0.05, "全程结束时已基本静止");
    }
}