//! Windows ICMP 探测后端。

use rscping_core::{ProbeBackend, ProbeOutcome};
use std::net::Ipv4Addr;
use std::time::Duration;
use winping::{Buffer, Pinger};

/// 请求 TTL。winping-rs 公开 API 不提供响应 TTL。
pub const REQUEST_TTL: u8 = 64;

/// 基于 IcmpSendEcho 的同步探测后端。
pub struct WinPingBackend {
    pinger: Pinger,
}

impl WinPingBackend {
    pub fn new() -> Result<Self, std::io::Error> {
        let mut pinger = Pinger::new().map_err(|e| {
            std::io::Error::other(format!("IcmpCreateFile 失败：{e:?}"))
        })?;
        pinger.set_ttl(REQUEST_TTL);
        Ok(Self { pinger })
    }

    /// 返回当前请求 TTL，用于连续 Ping 的 TTL 列。
    pub fn request_ttl(&self) -> u8 {
        self.pinger.ttl()
    }
}

impl ProbeBackend for WinPingBackend {
    fn probe(&self, addr: Ipv4Addr, timeout: Duration) -> ProbeOutcome {
        let mut pinger = self.pinger.clone();
        let timeout_ms = timeout.as_millis().min(u32::MAX as u128) as u32;
        let timeout_ms = timeout_ms.max(1);
        pinger.set_timeout(timeout_ms);

        let mut buffer = Buffer::new();
        match pinger.send4(addr, &mut buffer) {
            Ok(ms) => ProbeOutcome::Alive {
                rtt: Duration::from_millis(ms as u64),
            },
            Err(err) => {
                let msg = err.to_string();
                if msg.contains("timed out")
                    || msg.contains("TimedOut")
                    || msg.contains("11010")
                {
                    ProbeOutcome::Timeout
                } else if msg.contains("unreachable") || msg.contains("11002") || msg.contains("11003") {
                    ProbeOutcome::Unreachable
                } else if msg.contains("denied") || msg.contains("permission") {
                    ProbeOutcome::PermissionDenied
                } else {
                    ProbeOutcome::Error(msg)
                }
            }
        }
    }
}
