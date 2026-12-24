# undivoom

用轻量的 macOS 与 Android 原生客户端取代 Divoom 官方 App，控制一台 **Divoom MiniToo**（160×128 像素屏 + 音箱）。

本项目通过逆向官方 Android App（`com.divoom.Divoom` 3.8.50）的蓝牙协议实现完全本地化控制：
- **控制链路**：经典蓝牙 **RFCOMM / SPP**（channel 1，MTU 666），**不是 BLE**。
- **音频链路**：A2DP / HFP（设备作为蓝牙音箱）。
- **原生歌词**：AVRCP Target 的 **Title 属性**（非 SPP 文本命令）。
- **核心架构**：无 IO 的 Rust 协议库 [`crates/divoom-core`](crates/divoom-core) + 平台客户端（首个消费端为 [`crates/minitoo-cli`](crates/minitoo-cli)）。

> **当前可用：** [macOS 菜单栏 App](apps/macos/README.md)、Rust CLI 和协议核心。用户已在 MiniToo 上确认菜单栏能在翻页时钟与自定义动画间双向切换。Android 原生客户端尚未开始。
>
> [下一步与验收标准](TODO.md#下一步) · [开发交接](AGENTS.md) · [实机记录](docs/device-verification.md)

## 现在能做什么

下表覆盖菜单栏、CLI 和研究脚本，不代表所有能力都已接入菜单栏。

| 能力 | 状态 | 说明 |
| --- | --- | --- |
| 亮度、开关屏、时间同步、静音回读 | ✅ 实机验证 | `Channel/SetBrightness`、`BD 2F`、`0x18`、`0x08/0x09` |
| 静态图 / 多帧动画 / GIF 显示（**160×128**） | ✅ 实机验证 | `BD 31` + `0x8B` Zstandard RGB888（`rowCnt=8`/`colCnt=10`） |
| 硬件状态监控（本机 / 云电脑 / 手机） | ✅ 实机验证 | `minitoo monitor`：三页轮转、帧去重、断线自动重连 |
| ASCII 字符画动态桌宠（猫捉老鼠） | ✅ 实机验证 | `minitoo mascot`：纯 Rust 5×7 渲染、独立猫鼠双控制器 |
| 自定义动画（绕开 Divoom 云） | ✅ 实机验证 | `minitoo custom-animation`：`ClockId=984`、`Channel/SetCustom` + `BD 30` + `0xBE` |
| 相簿指定图（`0x8F`） | ✅ 实机验证 | 前导帧 + `0x1F` 文件头 + JPEG，上传即进相册轮播 |
| 表盘切换与恢复 | ✅ 实机验证 | `0x9F` + 表盘列表登记 + `Channel/SetClockSelectId`（默认 `996`） |
| 系统配置读写（33 字段） | ✅ 实机验证 | `Sys/SetConf`（整份覆盖）+ `Sys/DevUpdateConf`（回读 10 字段） |
| 定时计划、闹钟、开关机计划、天气 | ✅ 实机验证 | `TimePlan/*`、`Alarm/Set`、`0x1F` 8 槽、`0x5D` |
| 秒表 / 倒计时 / 记分板 / 噪音检测 | ✅ 实机验证 | `0x71`/`0x72`（⚠️ 记分板与噪音检测会持续大声鸣叫） |
| 混音画面（官方「炫音工厂」） | 仅显示开关 | `0x6A` 进出画面；不播放音乐，未确认能随音乐律动，声音测试已暂停 |
| 温馨留言 | 官方 App 实抓 | `Voice/Upload` → `BD 29` → `0xBE` AAC，未独立重放 |
| 歌词：画帧方案（Mac 可用） | ✅ 实机验证 | `scripts/lyric_show.py`（CoreText 渲染 → `0x8B`） |
| 歌词：原生文字（Android AVRCP） | ✅ 实机验证 | `scripts/lyric_native.py`（伪造静音音频 `title` + 手机音乐 App） |
| 白噪声、番茄钟、音乐 | ⚠️ 按约定暂缓 | 协议已解；番茄钟进入后无法用协议退出，需按实体「返回」键 |

完整协议对照见 [docs/feature-map.md](docs/feature-map.md)，实验记录见 [docs/device-verification.md](docs/device-verification.md)。

## 快速开始（macOS）

### 前置依赖

- **构建**：macOS 13+，安装 Command Line Tools（Swift 5.10+、SwiftPM、Git）、Rust stable（Cargo）和 Python 3.9+。无需完整 Xcode、预编译蓝牙桥或连接设备。首次构建需下载 Cargo 依赖。详见 [macOS 构建指南](apps/macos/README.md)。
- **连接实机**：先在系统设置中配对 MiniToo。项目默认连接开发机的设备；换设备请设置 `DIVOOM_ADDRESS`，见构建指南。
- **可选工具**：切换蓝牙归属用 `blueutil`；Python 自测与差分需 `zstd`，图片/GIF 脚本还需 `ffmpeg`。这些命令行工具不是打包依赖。

### 0. macOS 菜单栏 App（[`apps/macos/`](apps/macos/README.md)）

```bash
git clone https://github.com/convivae/undivoom.git
cd undivoom
./apps/macos/build-app.sh
open apps/macos/dist/Undivoom.app
```

首次打包会自动编译蓝牙桥；桥源码更新后重新运行同一脚本即可。可将整个 App 拖入 `/Applications`，不要只复制主程序。
打包生成的 `Undivoom.app` 已内置 `minitoo` 与 `spp_bridge`（`LSUIElement = true`，仅驻留菜单栏），
可切换表盘、硬件监控、猫鼠桌宠、自定义动画与混音画面，并控制亮度、屏幕和静音。

- **先试切换**：点击「自定义动画」播放槽位 `984` 的已有作品，再点「翻页表盘」返回 `996`。这两个快捷键不受下拉框影响，也不会写入新作品。
- **切到命令行前**：先停止菜单栏里的监控或桌宠，等它恢复表盘、释放连接。命令行和菜单栏不能同时占用 MiniToo。

### 1. Rust CLI（推荐入口：`crates/minitoo-cli`）

```bash
# 编译与全量验证（不需连硬件）
cargo test --workspace
cargo clippy --all-targets -- -D warnings
cargo doc --no-deps
python3 scripts/diff_core.py          # Rust core vs Python 管线 68 组逐字节差分

# 只开发 CLI、不打包 App 时：生成实机所需的桥（不连接设备）
python3 scripts/minitoo.py build-bridge
cargo build -p minitoo-cli

# 查看设备状态（音量、亮度、屏幕），不进入工具页面
./target/debug/minitoo status

# 连实机做可能发声的测试前：先确认静音（手机静音无效）
./target/debug/minitoo mute

# 硬件全链路冒烟（静音回读 / 音量 / 屏幕 / 8 工具槽 / 歌词配置 / 恢复表盘）
./target/debug/minitoo smoke

# 硬件监控（本机 / 远端云电脑 / 手机三页轮转，支持断线自动重连，Ctrl-C 恢复表盘）
./target/debug/minitoo monitor

# ASCII 字符画猫捉老鼠动态桌宠（默认 16 秒；forever 持续播放，Ctrl-C 恢复表盘）
./target/debug/minitoo mascot 60
./target/debug/minitoo mascot-preview   # 离线导出 BMP 到 /tmp/mascot

# 只切换已有内容，不写入作品
./target/debug/minitoo clock 984
./target/debug/minitoo clock 996

# 可选：写入/更新槽 984 内的测试作品（会改变作品列表，不经过 Divoom 云）
# ./target/debug/minitoo custom-animation

# 切回默认翻页表盘（996）
./target/debug/minitoo restore-clock
```

完整子命令清单运行 `./target/debug/minitoo --help` 查看。

### 2. Python 研究脚本（`scripts/`）

```bash
python3 scripts/minitoo.py mute
python3 scripts/minitoo.py brightness 60
python3 scripts/minitoo.py send-image path/to/pic.png
python3 scripts/minitoo.py send-anim  path/to/clip.gif
python3 scripts/minitoo.py sys-conf  # 仅读取；写入会整份覆盖
python3 scripts/minitoo.py restore-clock

# 画帧歌词（不依赖手机）
python3 scripts/lyric_show.py --lines "第一句|第二句|第三句"
python3 scripts/lyric_show.py --lrc song.lrc --speed 500
```

> ⚠️ **设备只接受一条蓝牙连接**（手机 App 和 Mac 不能同时连）：
> - **切到 Mac**：手机端关蓝牙（仅 USB：`adb -s <USB序列号> shell svc bluetooth disable`，替换占位符后执行）+ `blueutil --power 1`。
> - **切回手机**：**必须 `blueutil --power 0` 关闭 Mac 蓝牙**（仅断开音频连接会被 macOS 立刻自动回连），再开手机蓝牙并从 App 连接。

## 目录结构

```text
apps/
  macos/                macOS 原生菜单栏 App（SwiftUI MenuBarExtra + build-app.sh 打包 Undivoom.app）
crates/
  divoom-core/          无 IO 的 Rust 协议核心库（#![forbid(unsafe_code)]）
  minitoo-cli/          macOS CLI 客户端（复用 scripts/bin/spp_bridge、监控、桌宠）
docs/                   结论性文档（随每次实机实验同步更新）
scripts/                Python 协议验证 / 抓包工具 + Swift RFCOMM 桥
artifacts/              本地私有产物（APK、反编译源码、原始抓包），已 gitignore
AGENTS.md               协作者 / AI 交接手册（硬约束、环境、抓包、工作流）
TODO.md                 逐项能力待办与进度
GLOSSARY.md             领域术语
```

## 文档导航

| 文档 | 内容 |
| --- | --- |
| [AGENTS.md](AGENTS.md) | **新协作者必读**：硬约束、环境、工作流、抓包工具链、常见踩坑 |
| [docs/rust-core.md](docs/rust-core.md) | Rust core 与 `minitoo-cli` 架构、设计决策与实机冒烟记录 |
| [docs/protocol-spec.md](docs/protocol-spec.md) | 协议规范：帧格式与每条命令的字节布局 |
| [docs/feature-map.md](docs/feature-map.md) | App UI 功能 → 协议总表 |
| [docs/device-verification.md](docs/device-verification.md) | 实验日志（含表盘丢帧排查、混音画面与音量测试边界） |
| [docs/testing-strategy.md](docs/testing-strategy.md) | 四层测试策略（单元 / 差分 / 抓包回放 / 有状态假设备 / 实机） |
| [docs/command-schemas.md](docs/command-schemas.md) | 各功能 JSON 载荷字段全集（源码提取） |
| [docs/json-command-inventory.md](docs/json-command-inventory.md) | 498 条 JSON 命令清单 + 设备侧白名单 |
| [docs/feature-coverage.md](docs/feature-coverage.md) | 能力盘点与优先级 |
| [docs/bluetooth-investigation.md](docs/bluetooth-investigation.md) | 第一阶段蓝牙链路调查 |
| [TODO.md](TODO.md) | 逐项待办 |
| [GLOSSARY.md](GLOSSARY.md) | 领域术语 |

## 安全边界

- **禁止执行的破坏性/高危命令**：固件升级（`0x93–0x96`）、格式化（`BD 2C` / `Device/ResetAll`）、清配置（`BD 25`）、`0xAF 01`。详见 [AGENTS.md §3.3](AGENTS.md#33-不要做破坏性未知操作)。
- **静音优先**：设备自带扬声器，任何可能发声的操作前必须先静音并回读 `0x09 -> 00`。
- **隐私脱敏**：`artifacts/` 不会入库；所有提交到 git 的抓包与文档必须脱敏（不含 `Token` / `UserId` / `DeviceId` / `DevicePassword`）。

## 路线

1. **macOS 日常使用**：先做本地图片和 GIF 的预览、发送与返回表盘，再做登录时启动和安全的系统配置编辑。
2. **Android 原生客户端**：先用 `BluetoothSocket` 接入 Rust core，验证读状态、静音和切表盘，再接入 AVRCP 歌词。

详细顺序与验收标准见 [TODO.md](TODO.md#下一步)。混音、音乐律动和其他声音测试暂缓。
