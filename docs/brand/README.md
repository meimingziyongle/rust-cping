# rscping 品牌标志

## 概念：「两格点亮」/ Two lights in the field

标志不是画出来的，而是从产品主页的真实画面里"删"出来的——22×12 的群 Ping 网格，删掉格数、编号、工具栏、图例，只留下四个空间关系：**等节距节奏、少数被点亮、右下角服务圆点、大面积安静**。

| 关键词 | 空间事实（主页截图） | 几何决策 |
|--------|----------------------|----------|
| 一屏尽览 | 22×12 等大圆角方格场，正交等节距（格 41px / 缝 6px） | 3 列 × 2 行等节距格位点阵（节距 31.2） |
| 点亮 | 88% 格子静默；亮格常成对相邻（顶行 3-4-5 三连） | 左上两格：满尺寸 22、圆角 5.72 的圆角方块，主色绿 `#16A34A` |
| 探测 | 命中服务的亮格右下角内侧嵌一粒小圆点 | 第二格右下角内侧嵌琥珀圆点 r=3.41（`#F59E0B`），完全在格内 |
| 留白 | 格间十字通道 + 大面积安静 | 下一行三枚 61%（13.42）的墨蓝静默块 `#1B2531`；右上角一格留空；整体留白 ≈ 66% |

- **图元**：5 × `rect` + 1 × `circle` = 6（上限 6），源代码见 [`mark.json`](mark.json)
- **单色**：`--check-mono` PASS（1 个色调，层级靠 2.7× 面积差）；16px 可辨
- **占位**：80% W × 49% H（0–100 画布）；安全区 X = 6.82
- **色彩纪律**：1 主色 `#16A34A` + 1 深结构色 `#1B2531` + 1 点缀色 `#F59E0B`，均采样自产品截图；紫色（慢档）只留在界面，不进标志

## 文件

| 文件 | 说明 |
|------|------|
| [`rscping-editorial.png`](rscping-editorial.png) | 1024×1536 编辑作品：产品截图 + 象牙面板 `#F3F0E8` + 母题 + 衬线标题 *rscping / Two lights in the field* |
| [`spec.html`](spec.html) | 一页式品牌规范（浏览器打开）：三版标志、安全区、色值、指标、禁用项 |
| [`spec.md`](spec.md) | 文字版规范：HEX / RGB / CMYK / HSL / 对比度 / 安全区 / 最小尺寸 / 禁用项 |
| [`mark.svg`](mark.svg) | 全彩主标志（浅底用） |
| [`mark-mono.svg`](mark-mono.svg) · [`mark-reverse.svg`](mark-reverse.svg) | 单色版（烫印 / 雕刻）与反白版（深底） |
| [`safe-zone.svg`](safe-zone.svg) | 安全区图（净空 = 6.82 单位） |
| [`scale-test.png`](scale-test.png) | 16 / 24 / 32 / 48 / 64 px 单色可读性测试 |
| [`application-preview.png`](application-preview.png) | 六场景应用板（浅底 / 深底 / favicon / 名片 / 烫印 / 大尺寸） |
| [`app-icon-preview.png`](app-icon-preview.png) | 程序图标预览板：深 / 浅任务栏尺寸阶梯、结构拆解、32 / 16px 像素检查 |
| [`app-icon/rscping.ico`](app-icon/rscping.ico) | Windows 程序图标（16 / 24 / 32 / 48 / 64 / 128 / 256 七档） |
| [`app-icon/rscping-*.png`](app-icon/) | 各尺寸透明 PNG（16–256） |
| [`lockup-light.png`](lockup-light.png) · [`lockup-dark.png`](lockup-dark.png) | 横式组合（裸标志 + `rscping` 字标，透明底） |

## 色彩规范

| 角色 | HEX | RGB | 用途 |
|------|-----|-----|------|
| Primary 主色 | `#16A34A` | 22, 163, 74 | 点亮格（满尺寸圆角方块） |
| Structural 深结构色 | `#1B2531` | 27, 37, 49 | 静默格、单色版、字标、规范页骨架 |
| Accent 点缀色 | `#F59E0B` | 245, 158, 11 | 服务探测命中圆点（面积 ≤ 8%），可删 |
| Panel 象牙底 | `#F3F0E8` | 243, 240, 232 | 编辑作品抽象面板 |
| App 图标深色表面 | 底 `#1B2531` · 亮格 `#1FD67F` · 静默格 `#55697F` · 圆点 `#F59E0B` | — | 深色界面的程序图标专用（亮绿与静默灰取自深色主题截图） |

## 使用边界

- 净空：四周 ≥ 6.82 单位（最小图元宽度）；最小使用尺寸 16px（推荐 ≥ 24px）。
- 不重上色、不变形、不加渐变 / 阴影 / 描边；不在杂乱背景上直接放彩色版（用反白版或加纯色底）。
- 程序图标固定用深色圆角方形底（`#1B2531`，圆角 22.5%），不把彩色主标志直接放在白底上当图标。
- 组合字标：标志在左、`rscping` 小写无衬线半粗体在右，间距 40px（@340 高）。

## 仓库接入

- **EXE 图标**：`apps/rscping-gui/build.rs` 与 `apps/rscping-cli/build.rs` 用 `winresource` 把 `docs/brand/app-icon/rscping.ico` 写进两个 EXE，同时写入 `ProductName` / `FileDescription` / `LegalCopyright`。
- **窗口图标**：`apps/rscping-gui/src/brand.rs` 启动时解码 `docs/brand/app-icon/rscping-256.png`，主窗口与连续 Ping 子窗口（`ping/manager.rs`）的 `ViewportBuilder::with_icon` 共用同一枚 `Arc<IconData>`。
- **README**：顶部按 `prefers-color-scheme` 切换 `lockup-light.png` / `lockup-dark.png`。
- **更新图标**：替换 `docs/brand/app-icon/` 下的同名文件后重新 `cargo build` 即可生效；若要改母题，编辑 `mark.json` 后用 `mark-to-spec` 的 `mark_spec.py` 重新生成 SVG / PNG，并同步重建 `app-icon/`。
