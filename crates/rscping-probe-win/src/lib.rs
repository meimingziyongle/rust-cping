#![cfg(windows)]

//! Windows ICMP 探测后端。
//! 平台特化依赖仅在本 crate 内使用；本 crate 自身不含 unsafe 代码。

use rscping_core::{ProbeBackend, ProbeOutcome};
use std::net::Ipv4Addr;
use std::time::Duration;
use thiserror::Error;
use winping::{Buffer, Pinger};

#[derive(Debug, Error)]
pub enum WinPingError {
    #[error("创建 ICMPv4 句柄失败（检查 ICMP 权限 / 系统策略）")]
    NoV4Handle,
}

/// 持有一个模板 `Pinger`。clone 共享底层 ICMP 句柄，而 ttl/df/timeout 按值复制，
/// 因此每次探测可独立配置，无需互斥或重建句柄。
pub struct WinPingBackend {
    pinger: Pinger,
}

impl WinPingBackend {
    pub fn new() -> Result<Self, WinPingError> {
        // new_v4 忽略 IPv6 句柄失败，仅要求 IPv4 可用。
        Ok(Self { pinger: Pinger::new_v4().ok_or(WinPingError::NoV4Handle)? })
    }
}

impl ProbeBackend for WinPingBackend {
    fn probe(&self, addr: Ipv4Addr, timeout: Duration) -> ProbeOutcome {
        // as_millis 返回 u128，set_timeout 接受 u32。
        let ms = u32::try_from(timeout.as_millis().min(30_000)).unwrap_or(30_000);
        let mut pinger = self.pinger.clone();
        pinger.set_timeout(ms);       // 超时由操作系统保证
        let mut buffer = Buffer::new(); // 每次发送使用独立的 Buffer

        match pinger.send4(addr, &mut buffer) {
            Ok(ms) => ProbeOutcome::Alive { rtt: Duration::from_millis(ms as u64) },
            Err(winping::Error::Timeout) => ProbeOutcome::Timeout,
            Err(e) => ProbeOutcome::Error(e.to_string()),
        }
    }
}