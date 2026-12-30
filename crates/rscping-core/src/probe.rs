use crate::outcome::ProbeOutcome;
use std::net::Ipv4Addr;
use std::time::Duration;

/// ICMP 探测后端契约。
///
/// 实现为同步阻塞调用，须在 `timeout` 约束内返回，并把超时交由操作系统处理。
/// 调用方负责将调用放到阻塞线程池、限制在途并发数，并按轮次丢弃过期结果。
/// 所有失败通过 `ProbeOutcome` 表达，不返回 `Result`。
pub trait ProbeBackend: Send + Sync + 'static {
    fn probe(&self, addr: Ipv4Addr, timeout: Duration) -> ProbeOutcome;
}