//! 跨模块共用的小工具：时间与文本处理。不引入时间格式化依赖。

use std::time::{SystemTime, UNIX_EPOCH};

/// 当前 Unix 毫秒时间戳。
pub(crate) fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

/// 随机种子：取当前纳秒时间戳（调用方按需 `| 1`）。
pub(crate) fn seed_u64() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
}

/// 当前 UTC 日期，格式 `YYYY-MM-DD`。
pub(crate) fn utc_date() -> String {
    let days = (now_millis() / 1000).div_euclid(86_400) as i64;
    // Howard Hinnant 的 civil_from_days 算法：以 1970-01-01 为原点换算公历年月日。
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    if m <= 2 {
        y += 1;
    }
    format!("{y:04}-{m:02}-{d:02}")
}

/// 当前 UTC 时钟，格式 `HH:MM:SS.mmm`。
pub(crate) fn utc_clock_millis() -> String {
    let ms = now_millis() % (24 * 60 * 60 * 1000);
    let h = ms / 3_600_000;
    let m = (ms % 3_600_000) / 60_000;
    let s = (ms % 60_000) / 1000;
    let milli = ms % 1000;
    format!("{h:02}:{m:02}:{s:02}.{milli:03}")
}

/// 按字符数截断，超出时以省略号结尾。
pub(crate) fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_keeps_short_and_shortens_long_with_ellipsis() {
        assert_eq!(truncate_chars("abc", 3), "abc");
        assert_eq!(truncate_chars("abcdef", 4), "abc…");
        assert_eq!(truncate_chars("小米路由器", 3), "小米…");
    }

    #[test]
    fn utc_date_and_clock_have_fixed_shapes() {
        let d = utc_date();
        assert_eq!(d.len(), 10);
        assert_eq!(d.as_bytes()[4], b'-');
        assert_eq!(d.as_bytes()[7], b'-');
        let t = utc_clock_millis();
        assert_eq!(t.len(), 12);
        for (i, b) in t.bytes().enumerate() {
            let expect_sep = i == 2 || i == 5 || i == 8;
            assert_eq!(b == b':' || b == b'.', expect_sep, "unexpected byte at {i}");
        }
    }
}
