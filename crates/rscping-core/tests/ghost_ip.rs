//! 核心契约的集成测试。仅使用公开 API，不访问网络、不启动异步运行时。

use rscping_core::{ProbeBackend, ProbeOutcome, TargetSpec, Tier, TierRules};
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// 使用不可取消的 `std::thread::sleep` 模拟迟到回复。
struct LateReplyBackend {
    delay: Duration,
    rtt: Duration,
    calls: Arc<AtomicUsize>,
}

impl ProbeBackend for LateReplyBackend {
    fn probe(&self, _addr: Ipv4Addr, _timeout: Duration) -> ProbeOutcome {
        self.calls.fetch_add(1, Ordering::SeqCst);
        thread::sleep(self.delay);
        ProbeOutcome::Alive { rtt: self.rtt }
    }
}

/// 轮次过期结果的丢弃约定。core 不提供轮次类型，由调用侧管理。
fn accept(epoch: u64, current: u64, outcome: ProbeOutcome) -> Option<ProbeOutcome> {
    (epoch == current).then_some(outcome)
}

#[test]
fn no_network_or_broadcast_address() {
    let spec = TargetSpec::from_prefix("192.168.0").unwrap();
    let addrs: Vec<Ipv4Addr> = spec.targets().map(|t| t.addr).collect();

    assert_eq!(addrs.len(), 254, "只扫 .1 ..= .254");
    assert_eq!(spec.count(), addrs.len(), "count 与 targets 必须同源");
    assert!(!addrs.contains(&Ipv4Addr::new(192, 168, 0, 0)), "网络地址不发包");
    assert!(!addrs.contains(&Ipv4Addr::new(192, 168, 0, 255)), "广播地址不发包");
}

#[test]
fn tier_boundaries() {
    use ProbeOutcome::Alive;
    let r = TierRules::WIRED;
    assert_eq!(Alive { rtt: Duration::from_millis(4) }.tier_with(&r), Tier::Fast);
    assert_eq!(Alive { rtt: Duration::from_millis(5) }.tier_with(&r), Tier::Medium);
    assert_eq!(Alive { rtt: Duration::from_millis(20) }.tier_with(&r), Tier::Medium);
    assert_eq!(Alive { rtt: Duration::from_millis(21) }.tier_with(&r), Tier::Slow);
    assert_eq!(ProbeOutcome::Timeout.tier_with(&r), Tier::NoReply);
    assert_eq!(ProbeOutcome::Error("x".into()).tier_with(&r), Tier::NoReply);
}

#[test]
fn tier_rules_validate_and_apply() {
    assert!(TierRules::new(0, 20).is_err(), "快档上界不能为 0");
    assert!(TierRules::new(20, 20).is_err(), "两档上界不能相等");
    assert!(TierRules::new(5, 3001).is_err(), "中档上界超 3000");

    let wifi = TierRules::new(20, 60).unwrap();
    assert_eq!(wifi.fast_max_ms(), 20);
    assert_eq!(wifi.medium_max_ms(), 60);

    let rtt = |ms| ProbeOutcome::Alive { rtt: Duration::from_millis(ms) };
    assert_eq!(rtt(19).tier_with(&wifi), Tier::Fast);
    assert_eq!(rtt(20).tier_with(&wifi), Tier::Medium);
    assert_eq!(rtt(60).tier_with(&wifi), Tier::Medium);
    assert_eq!(rtt(61).tier_with(&wifi), Tier::Slow);
    assert_eq!(rtt(10).tier_with(&TierRules::WIRED), Tier::Medium);
}

#[test]
fn prefix_parsing() {
    assert!(TargetSpec::from_prefix("192.168.0").is_ok());
    assert!(TargetSpec::from_prefix("192.168.0.").is_ok());
    assert!(TargetSpec::from_prefix(" 10.0.0 ").is_ok());
    assert!(TargetSpec::from_prefix("192.168").is_err());
    assert!(TargetSpec::from_prefix("192.168.0.1").is_err());
    assert!(TargetSpec::from_prefix("999.0.0").is_err());
}

#[test]
fn stale_epoch_result_is_dropped() {
    let late = ProbeOutcome::Alive { rtt: Duration::from_millis(30) };
    assert!(accept(1, 2, late.clone()).is_none(), "旧 epoch 的迟到回复必须丢弃");
    assert_eq!(accept(2, 2, late.clone()), Some(late));
}

#[test]
fn blocking_backend_keeps_running_after_caller_gives_up() {
    let calls = Arc::new(AtomicUsize::new(0));
    let backend = Arc::new(LateReplyBackend {
        delay: Duration::from_millis(30),
        rtt: Duration::from_millis(30),
        calls: Arc::clone(&calls),
    });
    let b = Arc::clone(&backend);
    let handle = thread::spawn(move || {
        b.probe(Ipv4Addr::new(192, 168, 0, 1), Duration::from_millis(5))
    });

    // 调用侧不等待结果。
    thread::sleep(Duration::from_millis(5));
    assert_eq!(calls.load(Ordering::SeqCst), 1, "阻塞调用已开始，drop 句柄取消不了它");

    // 阻塞调用不可取消，其结果由调用侧按轮次作废。
    let outcome = handle.join().unwrap();
    assert!(outcome.is_alive(), "线程未被取消");
}