//! OUI 厂商识别：MAC 前三字节 → 常见厂商名。
//!
//! 前缀表来自 IEEE 公开的 MA-L 登记数据（见 `oui_data.rs`）。随机化 / 本地管理地址
//! （第一字节 bit 1 置位）的 OUI 没有厂商含义，直接返回 None。

mod data;

/// 按 MAC 查厂商显示名。
pub(crate) fn lookup(mac: &[u8; 6]) -> Option<&'static str> {
    if mac[0] & 0x02 != 0 {
        return None;
    }
    let key = (u32::from(mac[0]) << 16) | (u32::from(mac[1]) << 8) | u32::from(mac[2]);
    data::OUI
        .binary_search_by_key(&key, |&(prefix, _)| prefix)
        .ok()
        .and_then(|i| data::VENDORS.get(data::OUI[i].1 as usize).copied())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_sorted_and_indices_valid() {
        for pair in data::OUI.windows(2) {
            assert!(pair[0].0 < pair[1].0, "OUI 表必须严格升序");
        }
        for &(_, idx) in data::OUI {
            assert!((idx as usize) < data::VENDORS.len());
        }
    }

    #[test]
    fn resolves_known_vendors() {
        // 00:0C:29 / 00:50:56 = VMware，08:00:27 = VirtualBox，B8:27:EB = 树莓派。
        assert_eq!(lookup(&[0x00, 0x0C, 0x29, 0x01, 0x02, 0x03]), Some("VMware"));
        assert_eq!(lookup(&[0x00, 0x50, 0x56, 0xAA, 0xBB, 0xCC]), Some("VMware"));
        assert_eq!(lookup(&[0x08, 0x00, 0x27, 0x00, 0x00, 0x01]), Some("VirtualBox"));
        assert_eq!(lookup(&[0xB8, 0x27, 0xEB, 0x11, 0x22, 0x33]), Some("树莓派"));
    }

    #[test]
    fn ignores_locally_administered_and_unknown() {
        // 第一字节 bit 1 置位为本地管理地址（手机随机 MAC），不应识别为厂商。
        assert_eq!(lookup(&[0x02, 0x00, 0x00, 0x11, 0x22, 0x33]), None);
        assert_eq!(lookup(&[0x00, 0x0C, 0x29, 0x11, 0x22, 0x33]) , Some("VMware"));
        // 未收录前缀返回 None。
        assert_eq!(lookup(&[0xFC, 0xFF, 0xFF, 0x11, 0x22, 0x33]), None);
    }
}
