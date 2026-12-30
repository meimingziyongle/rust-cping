use anyhow::{Context, Result};
use futures::stream::{self, StreamExt};
use rscping_core::{ProbeBackend, ProbeOutcome, TargetSpec, Tier, TierRules};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let prefix = args.next().unwrap_or_else(|| "192.168.0".into());

    let timeout_ms: u64 = match args.next() {
        Some(s) => s.parse().with_context(|| format!("超时参数无效: {s}"))?,
        None => 300,
    };
    anyhow::ensure!(
        (100..=3000).contains(&timeout_ms),
        "超时需在 100..=3000，得到 {timeout_ms}"
    );

    let concurrency: usize = match args.next() {
        Some(s) => s.parse().with_context(|| format!("并发参数无效: {s}"))?,
        None => 64,
    };
    anyhow::ensure!(
        (1..=128).contains(&concurrency),
        "并发需在 1..=128，得到 {concurrency}"
    );

    let spec = TargetSpec::from_prefix(&prefix)
        .with_context(|| format!("解析网段失败: {prefix}"))?;
    let backend = Arc::new(
        rscping_probe_win::WinPingBackend::new()
            .context("初始化 winping 后端失败（检查 ICMP 权限）")?,
    );
    let timeout = Duration::from_millis(timeout_ms);
    let rules = TierRules::WIRED;

    let base = spec.base();
    let base_str = format!("{}.{}.{}", base[0], base[1], base[2]);

    let targets: Vec<_> = spec.targets().collect();
    let total = targets.len();
    println!("# scan {base_str}.1 ..= .254, timeout={timeout_ms}ms, concurrency={concurrency}");

    let started = Instant::now();

    // 限制在途探测数量。
    let mut results = stream::iter(targets)
        .map(|t| {
            let backend = Arc::clone(&backend);
            async move {
                let addr = t.addr;
                let outcome = tokio::task::spawn_blocking(move || backend.probe(addr, timeout))
                    .await
                    .unwrap_or_else(|e| ProbeOutcome::Error(format!("join: {e}")));
                (t, outcome)
            }
        })
        .buffer_unordered(concurrency)
        .collect::<Vec<_>>()
        .await;

    // 按 index 排序输出。
    results.sort_by_key(|(t, _)| t.index);

    let mut alive = 0usize;
    let mut fast = 0usize;
    let mut medium = 0usize;
    let mut slow = 0usize;
    let mut no_reply = 0usize;
    let mut errors = 0usize;

    for (t, outcome) in &results {
        let is_error = matches!(outcome, ProbeOutcome::Error(_));
        let tier = outcome.tier_with(&rules);

        let rtt_str = match outcome {
            ProbeOutcome::Alive { rtt } => format!("{}ms", rtt.as_millis()),
            ProbeOutcome::Timeout => "timeout".into(),
            ProbeOutcome::Unreachable => "unreachable".into(),
            ProbeOutcome::PermissionDenied => "perm-denied".into(),
            ProbeOutcome::Error(e) => format!("err:{e}"),
        };
        let tier_str = if is_error {
            "error"
        } else {
            match tier {
                Tier::Fast => "fast",
                Tier::Medium => "medium",
                Tier::Slow => "slow",
                Tier::NoReply => "noreply",
                Tier::Suspect => "suspect",
            }
        };
        println!("{}\t{}\t{}", t.addr, tier_str, rtt_str);

        if outcome.is_alive() {
            alive += 1;
        }

        if is_error {
            errors += 1;
            continue;
        }

        match tier {
            Tier::Fast => fast += 1,
            Tier::Medium => medium += 1,
            Tier::Slow => slow += 1,
            Tier::NoReply => no_reply += 1,
            Tier::Suspect => {}
        }
    }

    let elapsed = started.elapsed();
    println!(
        "# alive={alive} total={total} fast={fast} medium={medium} slow={slow} noreply={no_reply} errors={errors} elapsed={:.2}s",
        elapsed.as_secs_f64()
    );

    Ok(())
}