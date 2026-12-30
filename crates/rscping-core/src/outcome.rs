use std::time::Duration;
use thiserror::Error;

/// 单次探测结果。超时与迟到回复不计入 `Alive`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeOutcome {
    Alive { rtt: Duration },
    Timeout,
    Unreachable,
    PermissionDenied,
    Error(String),
}

/// 结果分档。`Suspect` 预留给后续的 ARP 校验。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Fast,
    Medium,
    Slow,
    NoReply,
    Suspect,
}

/// RTT 分档边界，单位为毫秒。
/// 构造函数保证 `0 < fast_max_ms < medium_max_ms <= 3000`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TierRules {
    fast_max_ms: u64,
    medium_max_ms: u64,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TierRulesError {
    #[error("区间需满足 0 < fast < medium <= 3000")]
    Invalid,
}

impl TierRules {
    /// 有线网络默认区间：快 < 5ms，中 5–20ms，慢 > 20ms。
    pub const WIRED: Self = Self { fast_max_ms: 5, medium_max_ms: 20 };
    /// 无线网络默认区间：快 < 20ms，中 20–60ms，慢 > 60ms。
    pub const WIFI: Self = Self { fast_max_ms: 20, medium_max_ms: 60 };

    pub fn new(fast: u64, medium: u64) -> Result<Self, TierRulesError> {
        if fast == 0 || fast >= medium || medium > 3000 {
            return Err(TierRulesError::Invalid);
        }
        Ok(Self { fast_max_ms: fast, medium_max_ms: medium })
    }

    pub fn fast_max_ms(&self) -> u64 {
        self.fast_max_ms
    }
    pub fn medium_max_ms(&self) -> u64 {
        self.medium_max_ms
    }
}

impl ProbeOutcome {
    /// 按指定规则分档。`Error` 与其它非 `Alive` 变体归入 `NoReply`。
    pub fn tier_with(&self, rules: &TierRules) -> Tier {
        match self {
            ProbeOutcome::Alive { rtt } => {
                let ms = rtt.as_millis();
                if ms < rules.fast_max_ms as u128 {
                    Tier::Fast
                } else if ms <= rules.medium_max_ms as u128 {
                    Tier::Medium
                } else {
                    Tier::Slow
                }
            }
            ProbeOutcome::Timeout
            | ProbeOutcome::Unreachable
            | ProbeOutcome::PermissionDenied
            | ProbeOutcome::Error(_) => Tier::NoReply,
        }
    }

    pub fn is_alive(&self) -> bool {
        matches!(self, ProbeOutcome::Alive { .. })
    }
}