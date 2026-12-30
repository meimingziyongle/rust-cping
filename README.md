# rscping

[![CI](https://github.com/https://github.com/meimingziyongle/rust-cping.git/actions/workflows/ci.yml/badge.svg)](https://github.com/https://github.com/meimingziyongle/rust-cping.git/actions/workflows/ci.yml)
[![Release](https://github.com/https://github.com/meimingziyongle/rust-cping.git/actions/workflows/release.yml/badge.svg)](https://github.com/https://github.com/meimingziyongle/rust-cping.git/actions/workflows/release.yml)

`rscping` 是一个面向 Windows 的 C 段群 Ping 工具，提供图形界面和命令行入口。

- GUI：22×12 网格展示 /24 网段，支持状态分档、模式切换、双击高亮、右键运维动作、连续 Ping 窗口。
- CLI：按指定网段执行并发扫描，输出每个 IP 的分档与 RTT，并打印汇总统计。
- 核心逻辑与平台后端分离：`rscping-core` 不依赖 Win32；`rscping-probe-win` 是唯一直接依赖 `winping-rs` 的 crate。

> 提交前把 `https://github.com/meimingziyongle/rust-cping.git` 替换为实际 GitHub 仓库路径，例如 `meimingziyongle/rscping`。可用 `git remote get-url origin` 查看。

## 项目结构

```text
.github/workflows           CI 与 Release workflow
apps/rscping-cli            命令行入口
apps/rscping-gui            eframe/egui 图形界面
crates/rscping-core         公开类型、目标解析、同步探测契约、分档规则
crates/rscping-probe-win    Windows ICMP 探测后端
```

## 构建要求

- Windows
- Rust 1.95 或更高版本
- 允许创建 ICMPv4 句柄的系统权限

构建：

```bash
cargo check --workspace
cargo build --release
```

测试：

```bash
cargo test -p rscping-core
```

CI 在 Windows runner 上执行：

```text
cargo check --workspace
cargo test -p rscping-core
cargo build --release --workspace
```

## 运行 GUI

```bash
cargo run -p rscping-gui
```

主页窗口固定为 592×398，网格 22×12，无页面滚动区域。右下角提供有线 / 无线模式图标与状态区间指示。

### 状态区间配置

GUI 启动时读取：

```text
%APPDATA%\rscping\thresholds.ini
```

格式：

```ini
wired.fast = 5
wired.medium = 20
wifi.fast = 20
wifi.medium = 60
```

约束：

```text
0 < fast < medium <= 3000
```

慢档自动为 `> medium`。缺文件、读取失败或解析失败时回退内置默认值，并在界面显示提示。运行中修改文件不热重载，需重启应用。

### 交互

- 双击在线 IP 格子：高亮在线 IP；再次双击关闭。
- 双击离线 IP 格子：高亮离线 IP；再次双击关闭。
- 双击 `0` 或 `255`：高亮异常 IP；再次双击关闭。
- 鼠标悬停在 IP 格子上：果冻放大与状态色星光粒子。
- 右键主机：复制 IP、复制 SSH / RDP / Telnet / `ping -t` 命令、打开 HTTP / HTTPS、打开连续 Ping 窗口。
- `i` 按钮：关于页面。

### 导出

主页底部状态栏提供 `CSV` / `JSON` 按钮，导出当前 1..=254 扫描结果到当前工作目录：

```text
rscping-scan.csv
rscping-scan.json
```

这两类文件由 `.gitignore` 排除，不进入版本库。

### 连续 Ping

连续 Ping 窗口尺寸为 720×480，四档间隔：

| 档位 | 间隔 | 超时 |
| --- | ---: | ---: |
| 急速 | 200ms | 180ms |
| 快 | 500ms | 300ms |
| 中 | 1000ms | 300ms |
| 慢 | 1500ms | 300ms |

超时取 `min(300, interval - 20)`。记录使用有界队列，日志显示最近 160 行，统计按当前有效窗口增量维护。CSV / JSON 导出写入当前工作目录。

`winping-rs` 的 `send4` 只返回 RTT，不提供 TTL；TTL 列显示 `—`。

## 运行 CLI

```bash
cargo run -p rscping-cli -- [prefix] [timeout_ms] [concurrency]
```

示例：

```bash
cargo run -p rscping-cli -- 192.168.0 300 64
```

参数约束：

```text
timeout_ms  : 100..=3000
concurrency : 1..=128
prefix      : 形如 192.168.0 的前三段
```

输出顺序按 IP 最后一段排序。汇总行包含 `alive`、`fast`、`medium`、`slow`、`noreply`、`errors` 与耗时。

## 发布

推送 `v*` 标签会触发 `.github/workflows/release.yml`，在 Windows runner 上构建 release 二进制，打包为：

```text
rscping-windows-x86_64.zip
```

并创建 GitHub Release。

示例：

```bash
git tag v0.1.0
git push origin v0.1.0
```

## 许可

本项目采用双许可：

- Apache License, Version 2.0
- MIT License

可按其中任意一种许可使用。