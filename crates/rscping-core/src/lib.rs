//! 核心探测逻辑与公开类型。
//! 保持零平台依赖、零 GUI 依赖；本 crate 不直接使用 FFI。

pub mod outcome;
pub mod probe;
pub mod targets;

pub use outcome::{ProbeOutcome, Tier, TierRules, TierRulesError};
pub use probe::ProbeBackend;
pub use targets::{Target, TargetParseError, TargetSpec};