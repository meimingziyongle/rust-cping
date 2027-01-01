# rscping

[![CI](https://github.com/meimingziyongle/rust-cping/actions/workflows/ci.yml/badge.svg)](https://github.com/meimingziyongle/rust-cping/actions/workflows/ci.yml)
[![Release](https://github.com/meimingziyongle/rust-cping/actions/workflows/release.yml/badge.svg)](https://github.com/meimingziyongle/rust-cping/actions/workflows/release.yml)

面向 Windows 的 C 段群 Ping 小工具：22×12 网格一次扫完整个 /24 网段，想盯着某台机器就开它的连续 Ping 窗口。

![主页群 Ping 扫描](docs/home-scan.gif)
![连续 Ping](docs/ping-anim.gif)

## 功能

- **主页群 Ping**：22×12 网格一键扫描 /24（254 个地址），按延迟分档着色（快 / 中 / 慢 / 无响应）；左上角可切到表单视图；双击格子在 在线 / 离线 / 异常 之间高亮。
- **服务探测**：首次群 Ping 扫完后，顶部「表单 / 图形」右侧的「探测」按钮由灰变亮；点一下对存活主机再跑一遍 SSH / RDP / Telnet / HTTP / HTTPS 探测，命中任一服务的格子右下角亮起一枚小青绿圆点（完全在格子内，出现时快速弹入一下），悬停提示与右键菜单里会列出具体可用服务。
- **连续 Ping 主视觉**：键帽中央显示每次的 ping 值（数字 + 小号 `ms`，超时显示「超时」），下方完整 IP 字号略大。
- **自动选择模式**：启动时按当前主要使用的网卡选好网段和测试模式——网卡名或描述带 WLAN / Wi-Fi / Wireless / 802.11 / 无线 字样的默认「无线模式」，否则「有线模式」；两种模式随时可手动切换。
- **右键菜单**：复制 IP、SSH / 远程桌面 / Telnet、打开网页、打开连续 Ping 窗口。悬停格子会显示 IP、延迟并放大，本机 IP 另有蓝色角标。
- **连续 Ping**：每台主机一个独立窗口，可多开。4 档间隔（200 / 500 / 1000 / 1500ms），实时动效、4 个计数器（已发 / 已收 / 超时 / 丢包率）、MIN / AVG / MAX / JITTER 与日志（含 TTL）；停止后的总览有延迟分布直方图、延迟走势图、抖动 / P50 / P95 / P99 / 成功率 / 最长连成。
- **导出**：主页导出 CSV / JSON 到 `下载` 目录并自动复制文件路径；连续 Ping 窗口导出到当前目录。
- **界面**：跟随 Windows 深浅色实时切换；分档阈值可在 `thresholds.ini` 自定义。

## 下载

到 [Releases](https://github.com/meimingziyongle/rust-cping/releases) 下载最新版：

| 文件 | 说明 |
| --- | --- |
| `rscping-gui.exe` | 图形界面，双击即用 |
| `rscping-cli.exe` | 命令行扫描 |
| `rscping-windows-x86_64.zip` | 两个程序 + README + LICENSE 的压缩包 |

## 命令行

```bash
rscping-cli.exe 192.168.0 300 64
```

依次为：网段前三段（必填）、超时毫秒（100–3000，默认 300）、并发数（1–128，默认 64）。

## 自定义分档阈值

可选配置 `%APPDATA%\rscping\thresholds.ini`，改后重启生效：

```ini
wired.fast = 5
wired.medium = 20
wifi.fast = 20
wifi.medium = 60
```

## 从源码构建

需要 Windows 与 Rust 1.95 以上：

```bash
cargo build --release --workspace
```

推送 `v*` 标签会触发 Release 工作流，自动构建并发布上面的三个文件。

## 许可

Apache-2.0 或 MIT，任选其一。
