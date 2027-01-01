//! 本机网卡枚举与当前网段探测。
//! 通过 GetAdaptersAddresses 获取已连接的 IPv4 网卡，并用 GetBestInterface 找出默认路由网卡。

use std::net::Ipv4Addr;

/// 一张已启用且拥有 IPv4 地址的网卡（/24 视角）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NicInfo {
    /// IP 的前三段，对应页面上的 x.x.x.0/24 网段。
    pub prefix: [u8; 3],
    pub name: String,
    pub if_index: u32,
    pub is_default: bool,
}

impl NicInfo {
    pub(crate) fn prefix_text(&self) -> String {
        format!("{}.{}.{}", self.prefix[0], self.prefix[1], self.prefix[2])
    }

    /// 下拉列表文案：`192.168.206.0/24 · 以太网`。
    pub(crate) fn label(&self) -> String {
        format!("{}.0/24 · {}", self.prefix_text(), self.name)
    }

    #[cfg(test)]
    pub(crate) fn addr_at(&self, tail: u8) -> Ipv4Addr {
        Ipv4Addr::new(self.prefix[0], self.prefix[1], self.prefix[2], tail)
    }
}

/// 枚举本机 IPv4 网卡；默认路由所在网卡排在最前。
pub(crate) fn enumerate() -> Vec<NicInfo> {
    imp::enumerate()
}

/// 枚举所有已启用非回环网卡上的本机 IPv4 地址，用于主页“本机 IP”特殊高亮。
pub(crate) fn local_ipv4s() -> Vec<Ipv4Addr> {
    imp::local_ipv4s()
}

#[cfg(windows)]
mod imp {
    use super::NicInfo;
    use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_INCLUDE_GATEWAYS, GetAdaptersAddresses, GetBestInterface, IF_TYPE_SOFTWARE_LOOPBACK,
        IF_TYPE_TUNNEL, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

    fn wide_to_string(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        unsafe {
            while *p.add(len) != 0 {
                len += 1;
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
        }
    }

    /// 8.8.4.4 仅用于询问系统默认路由走哪张网卡，不发包。
    fn default_if_index() -> Option<u32> {
        let dest = u32::from_ne_bytes([8, 8, 4, 4]);
        let mut idx: u32 = 0;
        let rc = unsafe { GetBestInterface(dest, &mut idx) };
        (rc == NO_ERROR && idx != 0).then_some(idx)
    }

    pub(super) fn enumerate() -> Vec<NicInfo> {
        let mut size: u32 = 16 * 1024;
        let mut buf: Vec<u64> = vec![0u64; 16 * 1024 / 8];
        let mut raw: *mut IP_ADAPTER_ADDRESSES_LH = std::ptr::null_mut();
        for _ in 0..4 {
            let need = (size as usize).div_ceil(8);
            if buf.len() < need {
                buf.resize(need, 0);
            }
            buf.fill(0);
            let rc = unsafe {
                GetAdaptersAddresses(
                    AF_INET as u32,
                    GAA_FLAG_INCLUDE_GATEWAYS,
                    std::ptr::null(),
                    buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH,
                    &mut size,
                )
            };
            if rc == NO_ERROR {
                raw = buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH;
                break;
            }
            if rc != ERROR_BUFFER_OVERFLOW {
                return Vec::new();
            }
        }
        if raw.is_null() {
            return Vec::new();
        }

        let best = default_if_index();
        let mut out: Vec<NicInfo> = Vec::new();
        let mut cur = raw as *const IP_ADAPTER_ADDRESSES_LH;
        while !cur.is_null() {
            // SAFETY: cur 来自系统填好的缓冲区链表。
            let a = unsafe { &*cur };
            cur = a.Next;
            if a.OperStatus != IfOperStatusUp {
                continue;
            }
            if a.IfType == IF_TYPE_SOFTWARE_LOOPBACK || a.IfType == IF_TYPE_TUNNEL {
                continue;
            }

            let mut octets: Option<[u8; 4]> = None;
            let mut uni = a.FirstUnicastAddress;
            while !uni.is_null() {
                let u = unsafe { &*uni };
                uni = u.Next;
                let sa = u.Address.lpSockaddr;
                if sa.is_null() {
                    continue;
                }
                let sa = unsafe { &*(sa as *const SOCKADDR_IN) };
                if sa.sin_family != AF_INET {
                    continue;
                }
                // SAFETY: AF_INET 时 S_un_b 有效。
                let b = unsafe { sa.sin_addr.S_un.S_un_b };
                octets = Some([b.s_b1, b.s_b2, b.s_b3, b.s_b4]);
                break;
            }
            let Some(oct) = octets else { continue };
            let if_index = unsafe { a.Anonymous1.Anonymous.IfIndex };
            out.push(NicInfo {
                prefix: [oct[0], oct[1], oct[2]],
                name: wide_to_string(a.FriendlyName),
                if_index,
                is_default: best == Some(if_index),
            });
        }
        out.sort_by_key(|n| (!n.is_default, n.if_index));
        out
    }

    pub(super) fn local_ipv4s() -> Vec<std::net::Ipv4Addr> {
        let mut out = Vec::new();
        let mut size: u32 = 16 * 1024;
        let mut buf: Vec<u64> = vec![0u64; 16 * 1024 / 8];
        let mut raw: *mut IP_ADAPTER_ADDRESSES_LH = std::ptr::null_mut();
        for _ in 0..4 {
            let need = (size as usize).div_ceil(8);
            if buf.len() < need {
                buf.resize(need, 0);
            }
            buf.fill(0);
            let rc = unsafe {
                GetAdaptersAddresses(
                    AF_INET as u32,
                    0,
                    std::ptr::null(),
                    buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH,
                    &mut size,
                )
            };
            if rc == NO_ERROR {
                raw = buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH;
                break;
            }
            if rc != ERROR_BUFFER_OVERFLOW {
                return out;
            }
        }
        if raw.is_null() {
            return out;
        }
        let mut cur = raw as *const IP_ADAPTER_ADDRESSES_LH;
        while !cur.is_null() {
            // SAFETY: cur 来自系统填好的缓冲区链表。
            let a = unsafe { &*cur };
            cur = a.Next;
            if a.OperStatus != IfOperStatusUp {
                continue;
            }
            if a.IfType == IF_TYPE_SOFTWARE_LOOPBACK || a.IfType == IF_TYPE_TUNNEL {
                continue;
            }
            let mut uni = a.FirstUnicastAddress;
            while !uni.is_null() {
                let u = unsafe { &*uni };
                uni = u.Next;
                let sa = u.Address.lpSockaddr;
                if sa.is_null() {
                    continue;
                }
                let sa = unsafe { &*(sa as *const SOCKADDR_IN) };
                if sa.sin_family != AF_INET {
                    continue;
                }
                let b = unsafe { sa.sin_addr.S_un.S_un_b };
                out.push(std::net::Ipv4Addr::new(b.s_b1, b.s_b2, b.s_b3, b.s_b4));
            }
        }
        out
    }
}

#[cfg(not(windows))]
mod imp {
    pub(super) fn enumerate() -> Vec<super::NicInfo> {
        Vec::new()
    }

    pub(super) fn local_ipv4s() -> Vec<std::net::Ipv4Addr> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enumerate_returns_sane_entries() {
        for nic in enumerate() {
            assert!(!nic.name.is_empty(), "网卡名不应为空");
            assert!(nic.prefix != [0, 0, 0], "前缀不应全为 0");
            assert_eq!(nic.addr_at(1).octets()[0..3], nic.prefix);
        }
    }

    #[test]
    fn label_uses_slash24_name() {
        let nic = NicInfo {
            prefix: [192, 168, 206],
            name: "以太网".into(),
            if_index: 1,
            is_default: true,
        };
        assert_eq!(nic.label(), "192.168.206.0/24 · 以太网");
        assert_eq!(nic.prefix_text(), "192.168.206");
    }
}
