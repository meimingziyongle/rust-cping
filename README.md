# rscping

[![CI](https://github.com/meimingziyongle/rust-cping/actions/workflows/ci.yml/badge.svg)](https://github.com/meimingziyongle/rust-cping/actions/workflows/ci.yml)
[![Release](https://github.com/meimingziyongle/rust-cping/actions/workflows/release.yml/badge.svg)](https://github.com/meimingziyongle/rust-cping/actions/workflows/release.yml)

`rscping` 是一个面向 Windows 的 C 段群 Ping 工具，提供图形界面和命令行入口。

- GUI：22×12 网格展示 /24 网段，支持状态分档、有线/无线模式切换、表单/图形双视图、双击高亮、右键运维动作、连续 Ping 窗口；界面配色跟随 Windows 深浅色设置实时切换。
- CLI：按指定网段执行并发扫描，输出每个 IP 的分档与 RTT，并打印汇总统计。
- 核心逻辑与平台后端分离：`rscping-core` 不依赖 Win32；`rscping-probe-win` 是唯一直接依赖 `winping-rs` 的 crate。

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

测试与检查：

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

CI 在 Windows runner 上执行：

```text
cargo check --workspace
cargo test --workspace
cargo build --release --workspace
```

## 运行 GUI

```bash
cargo run -p rscping-gui
```

主页窗口固定为 592×398，网格 22×12，无页面滚动区域。右下角提供有线 / 无线模式图标与状态区间指示。

左上角提供「表单 / 图形」切换：图形模式为 22×12 网格，表单模式为可滚动表格（序号 / IP 地址 / 状态 / 延迟 / 档位），与扫描结果实时同步。IP 前缀采用三段式输入，仅接受数字，满 3 位自动跳段，支持 `.`、回车、Tab、退格回退、左右/上下方向键调整；切换前缀会清空上一次扫描结果。本机 IPv4 会以蓝色描边加右上圆点标出，悬停提示追加「本机 IP」。

配色启动时读取注册表 `AppsUseLightTheme`，运行中每 600ms 轮询，Windows 切换深浅色后界面实时跟随，无需重启。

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
- 鼠标悬停在 IP 格子上：统一叠加的高亮描边、果冻放大与状态色星光粒子；悬停文本包含 IP 与 Ping 信息，本机 IP 另附说明。
- 右键主机：复制 IP、启动 SSH / 远程桌面 (RDP) / Telnet（同时复制对应命令）、打开 HTTP / HTTPS、打开连续 Ping (-t) 窗口；菜单项带自绘悬停高亮。
- `i` 按钮：关于页面。作者名可点击打开 GitHub 仓库，配置路径可点击在资源管理器中定位 `thresholds.ini`（文件不存在时打开所在目录）。

### 导出

主页 footer 提供 `CSV` / `JSON` 按钮，导出主页扫描结果；优先写入 `%USERPROFILE%\Downloads`（目录不存在时回退到当前工作目录），文件名为 `rscping-<前缀>-<时间戳>.csv|json`。导出成功后自动把文件完整路径复制到剪贴板，并以两行居中提示展示（提示不自动换行）。

连续 Ping 总览提供 `导出 CSV` / `导出 JSON` 按钮，导出当前连续 Ping 记录到当前工作目录，CSV / JSON 均包含 `seq`、`timestamp`、`status`、`rtt_ms`、`ttl` 字段。CLI 直接输出扫描文本与汇总统计。

`rscping-*.csv` / `rscping-*.json` 由 `.gitignore` 排除，不进入版本库。

### 连续 Ping

连续 Ping 窗口尺寸为 720×480，四档间隔：

| 档位 | 间隔 | 超时 |
| --- | ---: | ---: |
| 急速 | 200ms | 300ms |
| 快 | 500ms | 480ms |
| 中 | 1000ms | 600ms |
| 慢 | 1500ms | 600ms |

超时取 `(interval - 20).clamp(300, 600)`，调宽下限以减少高延迟链路的误判超时。记录使用有界队列（最多 2000 条），日志显示最近 160 行，统计按当前有效窗口增量维护。TTL 列与 CSV / JSON 导出中的 `ttl` 字段取自探测请求的 TTL（`rscping-probe-win` 默认 64）。

实时视图常显 4 个计数器（已发 / 已收 / 超时 / 丢包率）与 MIN / AVG / MAX / JITTER 统计。停止后的总览提供延迟分布直方图与延迟走势图（均为悬停交互，显示高亮柱、参考线、序号与延迟），图表下方给出 6 项专业指标：抖动 Jitter、P50、P95、P99、成功率、最长连成；无回包时显示 `—`。

后台唤醒线程每 80ms 唤醒主页与所有连续 Ping 子视口重绘，切换窗口、失焦或多开时探测不会暂停。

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

推送 `v*` 标签会触发 `.github/workflows/release.yml`，在 Windows runner 上构建 release 二进制，并创建 GitHub Release，附带以下产物：

```text
rscping-gui.exe                 图形界面（可直接下载运行）
rscping-cli.exe                 命令行扫描工具（可直接下载运行）
rscping-windows-x86_64.zip      两个程序 + README.md + LICENSE 的完整压缩包
```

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