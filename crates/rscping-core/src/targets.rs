use std::net::Ipv4Addr;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TargetParseError {
    #[error("需要形如 192.168.0 的前三段")]
    BadFormat,
    #[error("八位组越界或非数字")]
    BadOctet,
}

/// 一个 /24 网段的扫描规格，只存前三段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetSpec {
    base: [u8; 3],
}

/// 单个探测目标。`index` 与 IP 最后一段一致，取值 1..=254。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub addr: Ipv4Addr,
    pub index: u8,
}

impl TargetSpec {
    /// 解析网段前缀，允许首尾空白与末尾点号。
    pub fn from_prefix(prefix: &str) -> Result<Self, TargetParseError> {
        let trimmed = prefix.trim().trim_end_matches('.');
        let parts: Vec<&str> = trimmed.split('.').collect();
        if parts.len() != 3 {
            return Err(TargetParseError::BadFormat);
        }
        let mut base = [0u8; 3];
        for (i, p) in parts.iter().enumerate() {
            base[i] = p.parse().map_err(|_| TargetParseError::BadOctet)?;
        }
        Ok(Self { base })
    }

    pub fn base(&self) -> [u8; 3] {
        self.base
    }

    /// 生成 .1..=.254 的目标；.0 为网络地址、.255 为广播地址，均不探测。
    /// 返回的迭代器不借用 `self`。
    pub fn targets(&self) -> impl Iterator<Item = Target> {
        let [a, b, c] = self.base;
        (1u8..=254).map(move |i| Target {
            addr: Ipv4Addr::new(a, b, c, i),
            index: i,
        })
    }

    pub fn count(&self) -> usize {
        254
    }
}