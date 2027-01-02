//! 局域网设备画像：NetBIOS 名称查询、反向 DNS、ARP 取 MAC、OUI 厂商识别。
//!
//! 所有查询都是尽力而为：无响应、被防火墙拦截或权限不足时返回空信息，不影响扫描本身。

use crate::oui;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::time::Duration;

/// 单台主机的设备画像。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DeviceInfo {
    /// 主机名（优先 NetBIOS 计算机名，其次反向 DNS）。
    pub name: Option<String>,
    /// 局域网内网卡 MAC。
    pub mac: Option<[u8; 6]>,
    /// 按 OUI 识别的厂商。
    pub vendor: Option<&'static str>,
}

impl DeviceInfo {
    pub(crate) fn is_empty(&self) -> bool {
        self.name.is_none() && self.mac.is_none() && self.vendor.is_none()
    }

    pub(crate) fn mac_text(&self) -> Option<String> {
        self.mac.as_ref().map(|m| {
            m.iter()
                .map(|b| format!("{b:02X}"))
                .collect::<Vec<_>>()
                .join(":")
        })
    }
}

/// 探测一台存活主机的设备画像。阻塞调用，应放在后台线程池执行。
pub(crate) fn probe(ip: Ipv4Addr, timeout: Duration) -> DeviceInfo {
    let mac = arp_mac(ip);
    let vendor = mac.as_ref().and_then(oui::lookup);
    let name = netbios_name(ip, timeout).or_else(|| reverse_dns(ip));
    DeviceInfo { name, mac, vendor }
}

// ---------- NetBIOS 节点状态查询（UDP 137） ----------

/// 构造 NBSTAT 查询包：通配名 `*` 的节点状态请求（50 字节）。
pub(crate) fn build_nbstat_query(txid: u16) -> [u8; 50] {
    let mut p = [0u8; 50];
    p[0..2].copy_from_slice(&txid.to_be_bytes());
    // flags = 0x0000（标准查询）；QDCOUNT = 1，其余计数为 0。
    p[5] = 0x01;
    // 编码后的名字：长度 32，首字节 0x20 + '*' 拆成两字节 "CK"，其余 15 字节以 0x00
    // 补齐再编码成 30 个 'A'（0x41）。
    p[12] = 0x20;
    p[13] = b'C';
    p[14] = b'K';
    for b in &mut p[15..45] {
        *b = b'A';
    }
    // p[45] = 0x00 根标签
    p[46..48].copy_from_slice(&0x0021u16.to_be_bytes()); // NBSTAT
    p[48..50].copy_from_slice(&0x0001u16.to_be_bytes()); // IN
    p
}

/// 跳过 DNS 报文里的域名（处理标签序列与 0xC0 指针）。
fn skip_name(buf: &[u8], mut off: usize) -> Option<usize> {
    loop {
        let b = *buf.get(off)?;
        if b == 0 {
            return Some(off + 1);
        }
        if b & 0xC0 == 0xC0 {
            return Some(off + 2);
        }
        off += 1 + b as usize;
        if off > buf.len() {
            return None;
        }
    }
}

/// 解析 NBSTAT 响应，返回主机的 NetBIOS 计算机名。
pub(crate) fn parse_nbstat_response(buf: &[u8]) -> Option<String> {
    if buf.len() < 12 {
        return None;
    }
    let flags = u16::from_be_bytes([buf[2], buf[3]]);
    // 必须是响应（QR=1）且无错误码。
    if flags & 0x8000 == 0 || flags & 0x000F != 0 {
        return None;
    }
    let questions = u16::from_be_bytes([buf[4], buf[5]]) as usize;
    let answers = u16::from_be_bytes([buf[6], buf[7]]) as usize;
    if answers == 0 {
        return None;
    }
    let mut off = 12usize;
    for _ in 0..questions {
        off = skip_name(buf, off)?;
        off = off.checked_add(4)?; // qtype + qclass
        if off > buf.len() {
            return None;
        }
    }
    for _ in 0..answers {
        off = skip_name(buf, off)?;
        if off + 10 > buf.len() {
            return None;
        }
        let rtype = u16::from_be_bytes([buf[off], buf[off + 1]]);
        let rdlen = u16::from_be_bytes([buf[off + 8], buf[off + 9]]) as usize;
        off += 10;
        if off + rdlen > buf.len() {
            return None;
        }
        if rtype == 0x0021
            && rdlen >= 1
            && let Some(name) = parse_nbstat_rdata(&buf[off..off + rdlen])
        {
            return Some(name);
        }
        off += rdlen;
    }
    None
}

/// NBSTAT 记录数据：1 字节名字数量 + 每条 18 字节（15 字节名 + 后缀 + 2 字节标志）。
fn parse_nbstat_rdata(rdata: &[u8]) -> Option<String> {
    let count = *rdata.first()? as usize;
    let mut fallback: Option<String> = None;
    for i in 0..count {
        let base = 1 + i * 18;
        let Some(entry) = rdata.get(base..base + 18) else {
            break;
        };
        let flags = u16::from_be_bytes([entry[16], entry[17]]);
        // 0x8000 为组名（如 WORKGROUP、__MSBROWSE__），跳过。
        if flags & 0x8000 != 0 {
            continue;
        }
        let suffix = entry[15];
        // 0x00 = 工作站服务，0x20 = 文件服务器服务。
        if suffix != 0x00 && suffix != 0x20 {
            continue;
        }
        let raw = &entry[..15];
        // 跳过浏览器主控名（首字节 0x01 0x02 的 __MSBROWSE__）。
        if raw[0] == 0x01 && raw[1] == 0x02 {
            continue;
        }
        let name = decode_netbios_name(raw);
        if name.is_empty() {
            continue;
        }
        if suffix == 0x00 {
            return Some(name);
        }
        if fallback.is_none() {
            fallback = Some(name);
        }
    }
    fallback
}

fn decode_netbios_name(raw: &[u8]) -> String {
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    let trimmed = &raw[..end];
    let end = trimmed
        .iter()
        .rposition(|&b| b != b' ')
        .map(|i| i + 1)
        .unwrap_or(0);
    ansi_to_string(&trimmed[..end])
}

#[cfg(windows)]
fn ansi_to_string(bytes: &[u8]) -> String {
    use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar};
    if bytes.is_empty() {
        return String::new();
    }
    // SAFETY: 传入有效切片指针与长度；先查询所需宽字符数，再写入本地缓冲区。
    unsafe {
        let need = MultiByteToWideChar(
            CP_ACP,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            std::ptr::null_mut(),
            0,
        );
        if need <= 0 {
            return String::from_utf8_lossy(bytes).into_owned();
        }
        let mut out = vec![0u16; need as usize];
        let n = MultiByteToWideChar(
            CP_ACP,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            out.as_mut_ptr(),
            need,
        );
        if n <= 0 {
            return String::from_utf8_lossy(bytes).into_owned();
        }
        out.truncate(n as usize);
        String::from_utf16_lossy(&out)
    }
}

#[cfg(not(windows))]
fn ansi_to_string(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// 向目标主机的 UDP 137 发送 NBSTAT 查询；超时或无响应返回 None。
fn netbios_name(ip: Ipv4Addr, timeout: Duration) -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.set_read_timeout(Some(timeout)).ok()?;
    sock.set_write_timeout(Some(timeout)).ok()?;
    let txid = (std::process::id() as u16).wrapping_mul(31).wrapping_add(0x5253);
    sock.send_to(&build_nbstat_query(txid), SocketAddr::from((ip, 137)))
        .ok()?;
    let mut buf = [0u8; 512];
    let (n, _) = sock.recv_from(&mut buf).ok()?;
    // 忽略事务号不匹配的迟到报文。
    if n < 12 || u16::from_be_bytes([buf[0], buf[1]]) != txid {
        return None;
    }
    parse_nbstat_response(&buf[..n])
}

// ---------- 反向 DNS ----------

#[cfg(windows)]
fn reverse_dns(ip: Ipv4Addr) -> Option<String> {
    use windows_sys::Win32::Networking::WinSock::{
        AF_INET, GetNameInfoW, NI_NAMEREQD, SOCKADDR, SOCKADDR_IN, WSADATA, WSAStartup,
    };
    // SAFETY: WSADATA 为零初始化输出结构；SOCKADDR_IN 各字段按 AF_INET 填写。
    unsafe {
        let mut data: WSADATA = std::mem::zeroed();
        if WSAStartup(0x0202, &mut data) != 0 {
            return None;
        }
        let mut sa: SOCKADDR_IN = std::mem::zeroed();
        sa.sin_family = AF_INET;
        sa.sin_port = 0;
        sa.sin_addr.S_un.S_addr = u32::from_ne_bytes(ip.octets());
        let mut host = [0u16; 256];
        let rc = GetNameInfoW(
            &sa as *const SOCKADDR_IN as *const SOCKADDR,
            std::mem::size_of::<SOCKADDR_IN>() as i32,
            host.as_mut_ptr(),
            host.len() as u32,
            std::ptr::null_mut(),
            0,
            NI_NAMEREQD as i32,
        );
        if rc != 0 {
            return None;
        }
        let n = host.iter().position(|&c| c == 0).unwrap_or(host.len());
        let s = String::from_utf16_lossy(&host[..n]);
        let s = s.trim().trim_end_matches('.').trim();
        if s.is_empty() {
            None
        } else {
            Some(s.to_string())
        }
    }
}

#[cfg(not(windows))]
fn reverse_dns(_ip: Ipv4Addr) -> Option<String> {
    None
}

// ---------- ARP 取 MAC ----------

#[cfg(windows)]
fn arp_mac(ip: Ipv4Addr) -> Option<[u8; 6]> {
    use windows_sys::Win32::NetworkManagement::IpHelper::SendARP;
    let dest = u32::from_ne_bytes(ip.octets());
    let mut mac = [0u8; 6];
    let mut len = mac.len() as u32;
    // SAFETY: 输出缓冲区长度由 len 给出（6 字节），SendARP 只会写入不超过该长度的数据。
    let rc = unsafe {
        SendARP(
            dest,
            0,
            mac.as_mut_ptr() as *mut core::ffi::c_void,
            &mut len,
        )
    };
    if rc == 0 && len >= 6 && mac != [0u8; 6] {
        Some(mac)
    } else {
        None
    }
}

#[cfg(not(windows))]
fn arp_mac(_ip: Ipv4Addr) -> Option<[u8; 6]> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nbstat_query_is_well_formed() {
        let q = build_nbstat_query(0x1234);
        assert_eq!(&q[0..2], &[0x12, 0x34]);
        assert_eq!(&q[2..6], &[0, 0, 0, 1]);
        assert_eq!(q[12], 0x20);
        assert_eq!(&q[13..15], b"CK");
        assert!(q[15..45].iter().all(|&b| b == b'A'));
        assert_eq!(&q[46..50], &[0x00, 0x21, 0x00, 0x01]);
    }

    fn nbstat_reply(name: &[u8], suffix: u8, group: bool) -> Vec<u8> {
        // 头 + 回显问题 + 一条 NBSTAT 记录（1 个名字）。
        let mut v = vec![
            0x12, 0x34, 0x84, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00,
        ];
        // 问题：C00C 指针 + 类型/类
        v.extend_from_slice(&[0xC0, 0x0C, 0x00, 0x21, 0x00, 0x01]);
        // 答案：指针 0xC00C，类型 NBSTAT，类 IN，TTL 4 字节，RDLENGTH = 1 + 18
        v.extend_from_slice(&[0xC0, 0x0C, 0x00, 0x21, 0x00, 0x01, 0, 0, 0, 0, 0, 19]);
        v.push(1);
        let mut nm = [b' '; 15];
        nm[..name.len()].copy_from_slice(name);
        v.extend_from_slice(&nm);
        v.push(suffix);
        let flags: u16 = if group { 0x8000 } else { 0x0000 };
        v.extend_from_slice(&flags.to_be_bytes());
        v
    }

    #[test]
    fn parses_workstation_name() {
        let reply = nbstat_reply(b"OFFICE-PC", 0x00, false);
        assert_eq!(parse_nbstat_response(&reply).as_deref(), Some("OFFICE-PC"));
    }

    #[test]
    fn skips_group_names_and_prefers_workstation_suffix() {
        // 构造名字列表：组名 WORKGROUP(0x00, group) + 工作站 MY-LAPTOP(0x00) + 文件服务 MY-LAPTOP(0x20)。
        let mut v = vec![
            0x12, 0x34, 0x84, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00,
        ];
        v.extend_from_slice(&[0xC0, 0x0C, 0x00, 0x21, 0x00, 0x01]);
        let rdlen = 1 + 18 * 3;
        v.extend_from_slice(&[0xC0, 0x0C, 0x00, 0x21, 0x00, 0x01, 0, 0, 0, 0]);
        v.extend_from_slice(&(rdlen as u16).to_be_bytes());
        v.push(3);
        let push = |v: &mut Vec<u8>, name: &[u8], suffix: u8, flags: u16| {
            let mut nm = [b' '; 15];
            nm[..name.len()].copy_from_slice(name);
            v.extend_from_slice(&nm);
            v.push(suffix);
            v.extend_from_slice(&flags.to_be_bytes());
        };
        push(&mut v, b"WORKGROUP", 0x00, 0x8000);
        push(&mut v, b"MY-LAPTOP", 0x00, 0x0000);
        push(&mut v, b"MY-LAPTOP", 0x20, 0x0000);
        assert_eq!(parse_nbstat_response(&v).as_deref(), Some("MY-LAPTOP"));
    }

    #[test]
    fn rejects_error_or_non_response_packets() {
        let mut reply = nbstat_reply(b"PC", 0x00, false);
        reply[3] = 0x03; // RCODE = 3 (NXDOMAIN)
        assert_eq!(parse_nbstat_response(&reply), None);
        let mut query = nbstat_reply(b"PC", 0x00, false);
        query[2] = 0x01; // QR = 0（查询报文而非响应）
        assert_eq!(parse_nbstat_response(&query), None);
        assert_eq!(parse_nbstat_response(&[]), None);
    }

    #[test]
    fn mac_text_is_colon_separated_hex() {
        let info = DeviceInfo {
            mac: Some([0x64, 0x09, 0x80, 0xAB, 0xCD, 0xEF]),
            ..Default::default()
        };
        assert_eq!(info.mac_text().as_deref(), Some("64:09:80:AB:CD:EF"));
    }
}
