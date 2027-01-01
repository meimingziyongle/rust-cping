//! 右键运维功能的可用性探测：群 Ping 完成后，对存活主机做一次 TCP 端口探测。

use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

/// 右键菜单里的运维功能 → 探测端口与显示名（位图为 `1 << i`）。
pub(crate) const OPS: [(u16, &str); 5] = [
    (22, "SSH"),
    (3389, "RDP"),
    (23, "Telnet"),
    (80, "HTTP"),
    (443, "HTTPS"),
];

/// 逐端口探测一台主机，返回可用功能位图（0 表示都没探测到）。
pub(crate) fn probe_ops(addr: Ipv4Addr, timeout: Duration) -> u8 {
    let mut mask = 0u8;
    for (i, &(port, _)) in OPS.iter().enumerate() {
        let target = SocketAddr::from((addr, port));
        if TcpStream::connect_timeout(&target, timeout).is_ok() {
            mask |= 1u8 << i;
        }
    }
    mask
}

/// 位图 → "SSH / HTTP" 文案；没有任何功能可用时返回空串。
pub(crate) fn mask_label(mask: u8) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for (i, &(_, name)) in OPS.iter().enumerate() {
        if mask & (1u8 << i) != 0 {
            parts.push(name);
        }
    }
    parts.join(" / ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_label_lists_detected_ops_in_order() {
        assert_eq!(mask_label(0), "");
        assert_eq!(mask_label(0b00001), "SSH");
        assert_eq!(mask_label(0b01001), "SSH / HTTP");
        assert_eq!(mask_label(0b11111), "SSH / RDP / Telnet / HTTP / HTTPS");
    }
}
