//! 连续 Ping 动效状态。

use super::PingKind;
use std::time::{Duration, Instant};

pub(super) const HIT_MS: u64 = 480;
pub(super) const RING_MS: u64 = 680;
pub(super) const AMBIENT_MS: u64 = 720;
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
        let max_life = Duration::from_millis(AMBIENT_MS.max(FLY_MS));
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

    pub(super) fn ease(t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        1.0 - (1.0 - t) * (1.0 - t)
    }
}