//! 状态区间配置读取。
//! 从用户数据目录的 thresholds.ini 解析两组 `TierRules`。

use rscping_core::TierRules;
use std::path::PathBuf;

/// 探测模式，决定使用哪组分档规则。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ProbeMode {
    #[default]
    Wired,
    Wifi,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Thresholds {
    wired: TierRules,
    wifi: TierRules,
}

impl Thresholds {
    const DEFAULT: Self = Self {
        wired: TierRules::WIRED,
        wifi: TierRules::WIFI,
    };

    pub(crate) fn for_mode(&self, m: ProbeMode) -> TierRules {
        match m {
            ProbeMode::Wired => self.wired,
            ProbeMode::Wifi => self.wifi,
        }
    }
}

// 使用 var_os 以兼容非 UTF-8 路径。
fn config_path() -> Option<PathBuf> {
    let root = std::env::var_os("APPDATA")?;
    let mut p = PathBuf::from(root);
    p.push("rscping");
    p.push("thresholds.ini");
    Some(p)
}

/// 启动时读取一次配置，不做热重载。
/// 返回解析结果与需要在界面显示的警告文本。
pub(crate) fn load_thresholds() -> (Thresholds, Option<String>) {
    let Some(p) = config_path() else {
        return (Thresholds::DEFAULT, Some("未找到 %APPDATA%，使用默认区间".into()));
    };
    let text = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return (Thresholds::DEFAULT, None);
        }
        Err(e) => return (Thresholds::DEFAULT, Some(format!("配置读取失败({e})，已用默认"))),
    };

    let mut wf = TierRules::WIRED.fast_max_ms();
    let mut wm = TierRules::WIRED.medium_max_ms();
    let mut ff = TierRules::WIFI.fast_max_ms();
    let mut fm = TierRules::WIFI.medium_max_ms();

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let key = k.trim();
        let value = v.trim();

        match key {
            "wired.fast" | "wired.medium" | "wifi.fast" | "wifi.medium" => {
                let Ok(n) = value.parse::<u64>() else {
                    return (
                        Thresholds::DEFAULT,
                        Some(format!("配置无效：{} 不是数字，已用默认", key)),
                    );
                };
                match key {
                    "wired.fast" => wf = n,
                    "wired.medium" => wm = n,
                    "wifi.fast" => ff = n,
                    "wifi.medium" => fm = n,
                    _ => unreachable!(),
                }
            }
            "mode" => {
                // 探测模式由界面图标控制，配置文件中的 mode 键仅作兼容忽略。
            }
            _ => {
                // 忽略未知键，兼容旧配置。
            }
        }
    }

    match (TierRules::new(wf, wm), TierRules::new(ff, fm)) {
        (Ok(wired), Ok(wifi)) => (Thresholds { wired, wifi }, None),
        _ => (
            Thresholds::DEFAULT,
            Some("配置区间无效（需 0 < fast < medium <= 3000），已用默认".into()),
        ),
    }
}