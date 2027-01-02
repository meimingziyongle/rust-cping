<a id="rscping"></a>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/brand/lockup-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/brand/lockup-light.png">
    <img src="docs/brand/lockup-light.png" alt="rscping" width="460">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/meimingziyongle/rust-cping/actions/workflows/ci.yml"><img src="https://github.com/meimingziyongle/rust-cping/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/meimingziyongle/rust-cping/actions/workflows/release.yml"><img src="https://github.com/meimingziyongle/rust-cping/actions/workflows/release.yml/badge.svg" alt="Release"></a>
</p>

**简体中文** | [English](#english)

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
- **检查更新**：启动时后台静默检查一次 GitHub 最新版本；有更新时「关于」按钮亮小红点，打开关于页可查看更新说明、手动下载并校验 SHA-256，随后一键替换并重启。离线不影响任何功能。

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

## 性能与资源占用

- **群 Ping**：默认并发 64、单次超时 300 ms，扫完整个 /24（254 个地址）一般 1–3 秒；局域网 24 台在线实测约 2 秒。并发与超时可在顶部随时调整。服务探测与设备识别只在群 Ping 结束后对存活主机执行，各自限制并发并采用 250 ms 超时。
- **连续 Ping**：每个窗口按 200 / 500 / 1000 / 1500 ms 间隔独立探测；只重绘可见且活动的窗口，被遮挡的窗口降低刷新频率，静止后停止重绘。实测空闲时 CPU 约 1% 单核以内，单个连续 Ping 窗口约 3%–4% 单核。
- **后台**：除启动时一次 GitHub 更新检查外，没有后台轮询或常驻网络请求；界面无动画时不刷新。

## 从源码构建

需要 Windows 与 Rust 1.95 以上：

```bash
cargo build --release --workspace
```

## 品牌

标志、应用图标与使用规范见 [`docs/brand`](docs/brand/README.md) · [编辑作品](docs/brand/rscping-editorial.png) · [品牌规范页](docs/brand/spec.html) · [`rscping.ico`](docs/brand/app-icon/rscping.ico)。

## 许可

Apache-2.0 或 MIT，任选其一。

---

## English

[简体中文](#rscping) | **English**

A subnet ping toolkit for Windows: a 22×12 grid sweeps an entire /24 in one click, and any host can be opened in its own continuous Ping window.

![Home subnet scan](docs/home-scan.gif)
![Continuous Ping](docs/ping-anim.gif)

## Features

- **Subnet Ping on the home screen**: one click scans all 254 addresses of a /24 on a 22×12 grid and tints each cell by latency tier (Fast / Medium / Slow / No response). Switch to the table view from the top-left corner, and double-click a cell to highlight it as Online / Offline / Abnormal.
- **Service probing**: once the first subnet scan finishes, the Probe button to the right of the Grid / Table toggle turns from grey to active. Click it to make a second pass over live hosts for SSH, RDP, Telnet, HTTP and HTTPS; any host with a match gets a small teal dot in the bottom-right corner of its cell (fully inside the cell, with a quick pop-in), and the detected services are listed in the hover tooltip and the context menu.
- **Continuous Ping hero**: the keycap shows each ping value in the middle (number plus a small `ms`, or “Timeout” on no reply), with the full IP below in a slightly larger font.
- **Automatic mode selection**: on startup the subnet and test mode are picked from the primary network adapter — adapters whose name or description contains WLAN / Wi-Fi / Wireless / 802.11 / 无线 default to Wireless mode, everything else to Wired mode. You can switch manually at any time.
- **Context menu**: copy the IP, open SSH / Remote Desktop / Telnet, open the web page, or start continuous Ping. Hovering a cell shows its IP and latency and enlarges the cell; the local machine gets a blue corner badge.
- **Continuous Ping**: one independent window per host, and as many as you like. Four intervals (200 / 500 / 1000 / 1500 ms), live animation, four counters (sent / received / timeout / loss rate), MIN / AVG / MAX / JITTER and a log with TTL. After stopping, the summary shows a latency histogram, a latency trend chart, jitter, P50 / P95 / P99, success rate and longest streak.
- **Export**: export CSV / JSON from the home screen to the `Downloads` folder (the file path is copied automatically), or from each Continuous Ping window to the current directory.
- **Interface**: follows the Windows light / dark theme in real time; latency tier thresholds are configurable in `thresholds.ini`.
- **Update check**: one silent check against GitHub Releases on startup; when a newer version exists the About button shows a red dot. Open About to read the release notes, download manually (verified by SHA-256), then replace and restart in one click. Everything still works offline.

## Download

Get the latest version from [Releases](https://github.com/meimingziyongle/rust-cping/releases):

| File | Description |
| --- | --- |
| `rscping-gui.exe` | GUI app, just double-click |
| `rscping-cli.exe` | Command-line scanner |
| `rscping-windows-x86_64.zip` | Both programs + README + LICENSE in one archive |

## Command line

```bash
rscping-cli.exe 192.168.0 300 64
```

Arguments in order: first three octets of the subnet (required), timeout in milliseconds (100–3000, default 300), concurrency (1–128, default 64).

## Custom latency thresholds

Optional config at `%APPDATA%\rscping\thresholds.ini`; restart the app to apply:

```ini
wired.fast = 5
wired.medium = 20
wifi.fast = 20
wifi.medium = 60
```

## Performance and resource use

- **Subnet Ping**: defaults to 64 concurrent probes with a 300 ms timeout; a full /24 (254 addresses) usually finishes in 1–3 seconds (about 2 seconds measured on a LAN with 24 live hosts). Concurrency and timeout can be adjusted in the top bar at any time. Service probing and device identification run only on live hosts after the scan finishes, each with its own concurrency limit and a 250 ms timeout.
- **Continuous Ping**: each window probes independently at 200 / 500 / 1000 / 1500 ms. Only visible, active windows are repainted; obscured windows repaint less often and stop once idle. Measured at under about 1% of one core when idle, and 3%–4% of one core with a single Continuous Ping window.
- **Background**: apart from one GitHub update check at startup, there is no background polling or persistent network traffic; the interface does not repaint when nothing is animating.

## Building from source

Requires Windows and Rust 1.95 or newer:

```bash
cargo build --release --workspace
```

## Brand

Logo, app icon and usage guidelines live in [`docs/brand`](docs/brand/README.md) · [editorial artwork](docs/brand/rscping-editorial.png) · [brand spec sheet](docs/brand/spec.html) · [`rscping.ico`](docs/brand/app-icon/rscping.ico).

## License

Apache-2.0 or MIT, at your option.
