# undivoom

用简洁的 Android 与 macOS 客户端取代 Divoom 官方 App，控制一台 **Divoom MiniToo**（像素屏 + 音箱）。

本项目通过逆向官方 App（`com.divoom.Divoom` 3.8.50）的蓝牙协议来达成这个目标：
经典蓝牙 **RFCOMM/SPP** 控制屏幕，**A2DP/HFP** 出声，**AVRCP Title** 驱动原生歌词。

> 当前阶段：**协议研究**。`scripts/` 是验证协议用的研究工具，还不是成品客户端。

## 现在能做什么

| 能力 | 状态 |
| --- | --- |
| 亮度、开关屏、时间同步 | ✅ 实机验证 |
| 静态图 / 动画 / GIF 显示（128×128） | ✅ 实机验证 |
| 表盘切换与恢复 | ✅ 实机验证 |
| 系统配置读写（33 字段，含 24 小时制、语言、温度单位） | ✅ 实机验证 |
| 定时计划、闹钟、开关机计划、天气 | ✅ 实机验证 |
| 秒表 / 倒计时 / 记分板 / 噪音检测 | ✅ 协议已解（后两者会大声鸣叫） |
| 歌词：画帧方案 | ✅ 可在 Mac 上用 |
| 歌词：原生文字（AVRCP） | ✅ 已在手机上打通 |
| 白噪声、番茄钟、音乐 | ⚠️ 协议已解，按约定暂缓（避免打扰） |
| 相簿指定图（`0x8F`） | ⚠️ 未确认显示效果 |

完整清单见 [docs/feature-map.md](docs/feature-map.md)。

## 快速开始

前置：macOS、Python 3、Swift 工具链（`swiftc`）、设备已与 Mac 配对。
首次运行会自动编译 `scripts/bin/spp_bridge`（IOBluetooth RFCOMM 桥）。

```bash
# 1. 先确保设备安静（它有自己的喇叭，手机静音无效）
python3 scripts/minitoo.py mute

# 2. 冒烟测试
python3 scripts/minitoo.py ping

# 3. 调亮度
python3 scripts/minitoo.py brightness 60

# 4. 推一张图 / 一段动画
python3 scripts/minitoo.py send-image path/to/pic.png
python3 scripts/minitoo.py send-anim  path/to/clip.gif

# 5. 改系统配置（读缓存 → 改一项 → 整份写 → 回读 diff）
python3 scripts/minitoo.py sys-conf --set Time24Flag=1

# 6. 恢复成表盘
python3 scripts/minitoo.py restore-clock
```

歌词（不依赖手机的画帧方案）：

```bash
python3 scripts/lyric_show.py --lines "第一句|第二句|第三句"
python3 scripts/lyric_show.py --lrc song.lrc --speed 500
```

> ⚠️ **手机 App 和 Mac 不能同时连接设备**。转 Mac 前先关手机蓝牙
> （`adb shell svc bluetooth disable`），转回手机前先 `scripts/bin/bt_disconnect MiniToo`。

## 文档

| 文档 | 内容 |
| --- | --- |
| [AGENTS.md](AGENTS.md) | **协作者必读**：硬约束、环境、工作流、踩坑 |
| [docs/protocol-spec.md](docs/protocol-spec.md) | 协议规范：帧格式与每条命令的字节布局 |
| [docs/feature-map.md](docs/feature-map.md) | App UI 功能 → 协议总表 |
| [docs/json-command-inventory.md](docs/json-command-inventory.md) | 498 条命令清单 + 设备侧白名单 |
| [docs/command-schemas.md](docs/command-schemas.md) | 各功能载荷字段全集（源码提取） |
| [docs/rust-core.md](docs/rust-core.md) | Rust core 架构与设计决策 |
| [docs/testing-strategy.md](docs/testing-strategy.md) | 四层测试策略与差分测试 |
| [docs/device-verification.md](docs/device-verification.md) | 实验日志（按编号，含真实帧样本） |
| [docs/feature-coverage.md](docs/feature-coverage.md) | 能力盘点与优先级 |
| [docs/bluetooth-investigation.md](docs/bluetooth-investigation.md) | 第一阶段链路调查 |
| [TODO.md](TODO.md) | 逐项待办 |
| [GLOSSARY.md](GLOSSARY.md) | 领域术语 |

## 目录

```
docs/        结论性文档（随实验同步更新）
scripts/     研究工具：Python CLI + Swift 蓝牙桥
artifacts/   本地私有产物（APK、反编译、抓包），已 gitignore
```

## 安全边界

不做、也不要尝试：固件升级类命令（`0x93–0x96`）、格式化类（`BD 2C`）、
未确认的配置清除（`BD 25`）、`0xAF 01`。细节和理由见 [AGENTS.md](AGENTS.md#33-不要做破坏性未知操作)。

设备是**一台会出声的实体设备**：任何可能发声的操作前先 `python3 scripts/minitoo.py mute`。

## 路线

协议覆盖 → **Rust core（已起步：`crates/divoom-core`）** → Android 与 macOS 原生客户端。

core 已有 109 个测试、零 clippy 警告，与实机验证过的 Python 管线逐字节兼容。
架构见 [docs/rust-core.md](docs/rust-core.md)。
