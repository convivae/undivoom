# AGENTS.md — undivoom 开发指南

给在本仓库工作的 AI / 人类协作者的交接说明书。**先读完这一页再动手。**

## 1. 项目是什么

用户拥有一台 **Divoom MiniToo**（蓝牙名 `Divoom MiniToo-Audio-Conv`），它既是 **160×128** 像素屏又是蓝牙音箱。
官方 Android App（`com.divoom.Divoom`）是唯一可用的完整控制器。本项目通过**逆向 App 的蓝牙协议**，
最终要提供**轻量的 macOS 与 Android 原生客户端**，取代手机 App 的全部功能。

技术路线（已定，不要推翻）：

- **控制链路**：经典蓝牙 **RFCOMM / SPP**，channel 1，MTU 666。**不是 BLE。**
- **音频链路**：A2DP / HFP（设备当音箱）。
- **原生歌词**：靠 AVRCP Target 的 **Title 属性**，不是 SPP 文本命令（macOS 侧不可行，用 `0x8B` 画帧回退）。
- **最终形态**：无 IO 的 Rust core library（`crates/divoom-core`）+ 平台原生 UI。

## 2. 当前状态（接手速览）

- **协议测绘**：主体能力已在实机或 App 抓包中验证，包括显示链路（`0x8B` 160×128 Zstd）、
  相簿（`0x8F` JPEG）、自定义动画（`Channel/SetCustom` + `BD 30` + `0xBE`，可绕开云端）、
  温馨留言（`Voice/Upload` + `BD 29` + `0xBE` AAC）、炫音工厂（`0x6A`）、表盘与恢复、
  系统配置（`Sys/SetConf` 33 字段）、定时计划、闹钟、开关机计划、天气、工具类、物理按键（不走 SPP）。
  剩余多为声音类（按约定暂缓）与少量边缘功能。
- **Rust 协议核心（`crates/divoom-core`）**：无 IO、`#![forbid(unsafe_code)]`，有黄金帧、抓包回放、解析鲁棒性与 Python 逐字节差分测试，
  含 T3 有状态假设备 `MockDevice` 与纯 Rust 5×7 像素渲染器 `render.rs`。
- **macOS CLI 客户端（`crates/minitoo-cli`）**：`divoom-core` 的第一个真实消费端，复用 `scripts/bin/spp_bridge`，
  已实机验证 `smoke`、`monitor`（本机/无影/手机三页轮转 + 断线自动重连）、`mascot`（黑客绿 ASCII 猫捉老鼠动态桌宠）、
  `custom-animation`、`mute`、`restore-clock`。`games` 只确认了 ACK，未确认游戏画面。
- **macOS 菜单栏 App（`apps/macos/`）**：SwiftUI `MenuBarExtra` 原生菜单栏控制器，无需完整 Xcode（Command Line Tools + SwiftPM 编译），`./apps/macos/build-app.sh` 产出内置 `minitoo` + `spp_bridge` 的独立 `Undivoom.app`，内置单连接状态机与退出自动恢复表盘。
- **接手入口**：先看 [TODO.md 的下一步](TODO.md#下一步)，从首个未完成项开始，用户另有指定时以用户为准。Android 原生客户端尚未开始。
- **实机基线**：实验 33 已由用户确认菜单栏 `984 ↔ 996` 双向切换。实验 34 只确认音频路由、最低档回读及恢复静音；用户未听清，律动未确认，已暂停。

进度和待办看 [TODO.md](TODO.md)，功能覆盖看 [docs/feature-map.md](docs/feature-map.md)，架构见 [docs/rust-core.md](docs/rust-core.md)。

## 3. 不可违反的硬约束

按重要性排序。违反前两条会直接打扰或伤到用户。

### 3.1 设备会真的出声，必须主动静音

MiniToo **自带喇叭，手机静音对它无效**。声音测试已暂停。实验 34 的最低档授权只适用于当次，不能据此重放、调高音量或更改系统默认输出。用户明确要求恢复测试后，仍须先执行：

```bash
./target/debug/minitoo mute         # 或 python3 scripts/minitoo.py mute
# 0x08 00 → 0x09 回读必须为 00
```

只有回读 `data=00` 才算静音（固件把音量量化到 0..15，发 50/100 都只到 `0x0F`）。
**主音量不是全部**——闹钟 `Volume`、白噪声 `Volume[8]`、番茄钟 `ListenVolume`
是各自独立的字段，必须单独写 0。

**记分板（`0x72 [1,…]`）和噪音检测（`0x72 [2,1]`）会让设备持续大声鸣叫**，
除非用户明确要求，不要启动。明确需要停工具时使用 `Tool::stop_frame` 的完整载荷（记分板 6 字节、倒计时 4 字节）。
`minitoo stop-tools` 查询 4 个已知槽并尝试停止运行项，不是全槽复位，也不保证退出工具画面。

### 3.2 设备只接受一条连接

手机 App 和 Mac 不能同时连。**不要在未告知用户的情况下静默切换设备归属。**
Mac 上先检查 `pgrep -x minitoo` 和 `pgrep -x spp_bridge`。若菜单栏正在跑监控或桌宠，先协调停止，等它恢复表盘并释放连接，再用脚本。切换时：

- 转 Mac 测试：`adb -s ZYPZ261A01M65K00082 shell svc bluetooth disable`（或强杀 App），再 `blueutil --power 1`。
- 转手机：**`blueutil --power 0` 关掉 Mac 蓝牙**，再开手机蓝牙并在 App 里重连。

⚠️ **`scripts/bin/bt_disconnect` 不够用**。macOS 把 MiniToo 当音频设备，断开会**立刻自动回连**，
表现为 `bt_disconnect` 反复打印 `was_connected=true`，而手机侧一直「连接失败」。
真正有效的是关掉 Mac 蓝牙：`brew install blueutil && blueutil --power 0`。

### 3.3 不要做破坏性/未知操作

| 禁止 | 原因 |
| --- | --- |
| `0x93/0x94/0x95/0x96` | 固件升级，变砖风险 |
| `BD 2C` / `Device/ResetAll` | 格式化 |
| `BD 25 00` | 清配置，语义未完全确认 |
| `0xAF 01` | `SET_CONNECTED_FLAG`，不在 App 连接序列中，曾与黑屏相关 |
| `0x1E` | 无有用响应 |
| `Tomato/Start` 想退出 | **协议无法退出**，必须按设备物理「返回」键 |

### 3.4 不修改 App、不改固件

只读逆向。不要 patch APK、不要刷机。

### 3.5 隐私

`artifacts/` 是 Git 忽略的本地目录，允许保存 APK、反编译源码、含 `Token` / `UserId` / `DeviceId` / `DevicePassword` 的抓包。
**凡是进入 git 跟踪文件的内容，必须脱敏**（`scripts/app_connect_seq.json` 就是脱敏样本）。
`DevicePassword` 等敏感值（仅保存在本地 `artifacts/` 中）严禁写进任何 docs 或代码。

## 4. 环境事实

| 项 | 值 |
| --- | --- |
| 设备蓝牙名 / 地址 | `Divoom MiniToo-Audio-Conv` / `b1-21-81-3e-da-a2` |
| **面板分辨率** | **160×128**（`rowCnt=8`/`colCnt=10`；黑框是物理边框，不是屏幕） |
| RFCOMM | channel 1，MTU 666 |
| **可 root 测试机（仅用 USB ADB）** | `ZYPZ261A01M65K00082`（PZ261A，Android 16 / SDK 36，`adb root` 可用；**禁止使用 WiFi adb**） |
| 测试机屏幕设置 | `stay_on_while_plugged_in = 7`（永久保持开启；长时间无人值守若仍锁屏，从最底部上滑解锁 `600,2660 → 600,900`） |
| App 包名 / 版本 / 入口 | `com.divoom.Divoom` / 3.8.50 (650) / `.view.activity.HomeActivity` |
| 反编译产物 | `artifacts/decompiled/sources/`（JADX 1.5.6 + REA，有 ~70 处错误，控制流可能畸形） |
| Mac 蓝牙开关 | `blueutil`（`brew install blueutil`），交接设备时必须用 |
| Rust 工具链 | `/opt/homebrew/opt/rustup/bin`（`cargo` / `rustc` / `clippy` / `rustfmt`） |
| Maestro | `~/.maestro/bin/maestro`，MCP 已配置，Viewer `http://127.0.0.1:9999/` |
| Java for Maestro | `/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home` |

## 5. 目录结构

```text
apps/
  macos/                    macOS 原生菜单栏 App（SwiftPM，无需完整 Xcode）
    Package.swift             SwiftUI MenuBarExtra 工程配置（macOS 13+）
    build-app.sh              一键打包自包含 dist/Undivoom.app（含 minitoo + spp_bridge）
    test-build.sh             仅用 Git 跟踪的源码验证干净打包、桥更新和移出仓库后的离线预览
    Sources/Undivoom/         UndivoomApp / DeviceController（单连接状态机）/ MenuBarView / BackendLocator / Models
crates/
  divoom-core/              无 IO 协议核心库（#![forbid(unsafe_code)]）
    src/
      frame.rs                帧编解码、流式 StreamParser、ACK
      command.rs              命令号、子命令号、forbidden 清单
      panel.rs                160×128 面板几何校验
      display.rs              0x8B / 0x8F / 0x8C / 0xBE 文件打包、分块与重传状态机
      render.rs               纯 Rust 5×7 ASCII 像素帧缓冲（Framebuffer::get/text/rect/bar）
      tools.rs                0x71/0x72 秒表/记分板/噪音/倒计时
      schedule.rs             TimePlan / Alarm / 0x1F 开关机计划
      config.rs               SysConf（33 字段整份覆盖）
      device.rs               音量、屏幕、表盘（KNOWN_CLOCK_IDS 含 984）、自定义动画、炫音/游戏、恢复
      transport.rs            Transport trait + MockTransport
      mock_device.rs          T3 有状态假设备 + MockFault 故障注入
      session.rs              同步会话层（请求/应答匹配、上传循环、时钟恢复）
    examples/emit_vectors.rs  Rust/Python 差分测试参考向量输出
    tests/                    capture_replay.rs（T2 抓包回放）、parser_robustness.rs（鲁棒性）
  minitoo-cli/              macOS CLI 客户端（divoom-core 第一个真实消费端）
    src/
      bridge.rs               BridgeTransport（包装 scripts/bin/spp_bridge）
      main.rs                 status / brightness / screen / clock / smoke / mute / volume / lyric-config / restore-clock / stop-tools /
                              mixer / games / custom-face / custom-animation / monitor /
                              mascot / mascot-preview / render-test / raw
      sampler.rs              macOS 本机指标采样（CPU / Activity Monitor 口径内存 / 网络 / IOKit 电池）
      remote.rs               云电脑（单次 SSH）与 Android 手机（USB ADB）采样
      monitor.rs              三页轮转监控（去重 + Zstd L3 + 断线指数退避重连 + 退出恢复表盘）
      mascot/                 ASCII 字符画猫捉老鼠动态桌宠（mod/sprites/cat/mouse，独立双控制器）
docs/                       结论性文档，随每个实验更新
  protocol-spec.md            协议规范（帧格式 + 每条命令的字节布局）
  device-verification.md      实验日志（按时间追加；表盘丢帧看实验 33，混音看实验 34）
  feature-map.md              App UI 功能 → 协议总表
  rust-core.md                Rust core 与 minitoo-cli 架构、设计决策与实机记录
  testing-strategy.md         四层测试策略；改了协议构造器必须跑差分测试
  json-command-inventory.md   498 条命令清单 + 设备侧白名单
  command-schemas.md          各功能载荷字段全集（写客户端时先查这里）
  feature-coverage.md         能力盘点与优先级
  bluetooth-investigation.md  第一阶段链路调查
scripts/                    研究工具（Python + Swift），不是最终产品
  minitoo.py                  Python 协议 CLI（连接、收发、显示、表盘、配置、静音）
  spp_bridge.swift            macOS RFCOMM 桥（自动编译到 scripts/bin/spp_bridge）
  send_photo.py               0x8F 相簿上传验证脚本
  listen_keys.py              监听实体按键是否发 SPP 帧（结论：0 帧）
  capture.py                  合并抓包：JSON + 设备回帧 + HCI
  feature_sweep.py / sweep_report.py  App 22 入口摸底与离线关联重建
  emit_vectors.py / diff_core.py      Rust core vs Python 逐字节差分校验
  logcat_capture.py / hci_capture.py / btsnoop_spp.py  抓包与解析工具
  lyric_show.py / lyric_native.py     画帧歌词 / AVRCP 静音播放列表歌词
  check_doc_anchors.py        校验文档内锚点链接（改标题后必跑）
artifacts/                  本地私有，已 gitignore
TODO.md                     逐项待办
GLOSSARY.md                 领域术语
```

## 6. 工作流

1. **一次只做一项**，做完再开下一项（见 [TODO.md](TODO.md)）。
2. 每项完成后**同步更新相关文档**：`docs/device-verification.md`（实验记录）、
   `docs/protocol-spec.md`（协议结论，如有新命令）、`docs/feature-map.md`（功能表）、`TODO.md`（勾选）。
3. 然后**立即 `git commit` + `git push`**。不要攒着。
4. 测试后**恢复设备**：`./target/debug/minitoo restore-clock`（或 `python3 scripts/minitoo.py restore-clock`）。
5. 抓包前先 `logcat -c`，抓完立刻 dump。
6. 改了文档标题就跑 `python3 scripts/check_doc_anchors.py`（锚点按 GitHub 规则生成，含中文与全角标点）。

### 6.1 运行时证据优先 + 成功分级（务必分开记录）

- **运行时 HCI / logcat / 实机证据高于静态反编译推断**；**无 ACK 不代表设备不支持**（如 `0x6A`、`TimePlan/*` 均无 ACK 但确实生效）。
- **App 发送 → 设备应答 → 协议完成 → 肉眼可见** 是四个层级，不能混为一谈。
  没有可编程的显示状态回读，**显示效果必须由用户肉眼确认**。「发出去了且有 ACK」不等于「屏幕上变了」。

### 6.2 不要因为「打开页面没抓包」就判死

大量功能页在打开时**不发任何帧**，协议在用户真正操作时才触发。
对于不确定的功能，直接用 Maestro 驱动真实 App 抓 HCI/logcat，不要靠裸发试探轻易下结论。

### 6.3 尊重用户的时间

不要让人长时间盯着设备。UI 操作后**只需等待 ~3 秒**即可采包；长演示用短延迟 + 自动计时结束并恢复表盘，最后一次性汇总需要人眼确认的点。

## 7. 抓包工具链

仅使用 USB 测试机。先在当前 shell 固定目标，以下所有 ADB 命令和脚本沿用该设置。按成本从低到高选择。

```bash
export ANDROID_SERIAL=ZYPZ261A01M65K00082
# 1) JSON 载荷（App→设备，含完整命令对象，自动脱敏）
python3 scripts/logcat_capture.py clear
# ... 操作 App ...
python3 scripts/logcat_capture.py dump --json

# 2) 设备→App 原始字节 + cmd_type（不需要 HCI）
#    logcat 里 octopus.SppDecodeHolder 会打印 read : xxxx - yyyy: <hex> 和 cmd_type
python3 scripts/logcat_capture.py dump --raw

# 3) 合并视图
python3 scripts/capture.py dump

# 4) 只有确切的 TX 二进制字节才需要 HCI
python3 scripts/hci_capture.py mark
# ... 操作 ...
python3 scripts/hci_capture.py dump
```

HCI 日志会周期性停止增长，修复：

```bash
adb shell svc bluetooth disable
adb shell setprop persist.bluetooth.btsnoopdefaultmode full
adb shell svc bluetooth enable
# 文件：/data/misc/bluetooth/logs/btsnoop_hci.log（AOSP）或 btsnooz_hci.log（Qualcomm）
```

**已知坑**：

1. **Maestro `launchApp` / `stopApp` 在本机必挂死（60 秒超时）**：启动 App 一律用
   `adb -s ZYPZ261A01M65K00082 shell am start -n com.divoom.Divoom/com.divoom.Divoom.view.activity.HomeActivity`，
   Maestro MCP 只用于页面点击/检查；若 Maestro 进程卡住，用 `pkill -9 -f maestro` 清理。
2. `dev.toplayer.app/.DevInstrumentation` 与 Maestro 自带的 `dev.mobile.maestro` 都会独占
   UiAutomation，**与 `uiautomator dump` 互斥**（后者被 `Killed` 但旧 `/sdcard/ui.xml` 留在原地，导致读到过期界面）。
   不要混用，直接用 Maestro MCP 或 ADB 坐标点击。
3. HCI 抓包默认关闭。要真正拿到 TX 字节：
   ```bash
   adb shell "settings put global bluetooth_btsnoop_default_mode full"
   adb shell "setprop persist.bluetooth.btsnoopdefaultmode full"
   adb shell "svc bluetooth disable"; sleep 3; adb shell "svc bluetooth enable"
   adb shell "dumpsys bluetooth_manager | grep sDefaultSnoopLogSettingAtEnable"  # 应为 full
   ```
   验证方式：`stat -c %s` 两次，文件应在增长。
4. **logcat 不等于全量**：`Blue.SPPService: writePixel <cmd> <len>` 只记录命令和长度，
   且**部分命令根本不打印**（例如炫音工厂的 `0x6A`）。二进制载荷与这类命令只有 HCI 有。
5. App 约每 20–40 秒**重发整套握手**（`Device/SetUTC`、`Tomato/*`、`TimePlan/*`、
   `Channel/DeviceGetMyClock`…），测「某操作发了什么」前必须先采周期基线，否则全是噪声。
6. App 被 `force-stop` 后重启会**恢复上次页面**，重启后的静置采样会把该页流量算进基线。
7. **只用 USB ADB（`ZYPZ261A01M65K00082`），不要用 WiFi adb**。若出现 `more than one device/emulator`，先 `adb disconnect`。

## 8. 协议速查

完整布局见 [docs/protocol-spec.md](docs/protocol-spec.md)。这里是高频项。

### 帧格式（new mode）

```text
01 | len:u16LE | cmd | payload | cksum:u16LE | 02
```

ACK：`0x04 | <cmd> | 0x55 | data…`。**注意 `TimePlan/*`、`0x6A` 等命令无 ACK 但依然生效。**

### 高频命令

| 命令 | 用途 | 要点 |
| --- | --- | --- |
| `0x08` / `0x09` | 设/读音量 | 量化到 0..15，`0x08 00` 才是真静音 |
| `0x18` | 时间同步 | — |
| `0x6A` | 混音画面（炫音工厂） | `[00,00,01]` 进入、`[00,00,00]` 退出，无 ACK；不是演奏或自动音乐可视化的证据 |
| `0x8B` | 显示文件（图片/动画） | Zstandard，**160×128** RGB888，`rowCnt=height/16=8`、`colCnt=width/16=10`；无逐块 ACK |
| `0x8F` | 相簿 JPEG 单图 | 前导帧 + `0x1F` 文件头（`speed:u16BE`）+ JPEG，上传即进相册轮播 |
| `0xA0` | 游戏列表进出 | `[01,01]` / `[00,00]`，回空 ACK，可见效果未确认；具体游戏走 `0x17`/`0x21` |
| `0xBE` + `BD 29`/`BD 30` | 通用服务器文件传输 | 温馨留言（`BD 29` → AAC）与自定义动画（`BD 30` → 任意尺寸 Zstd）共用，可绕开云端直接回传本地字节 |
| `0x5D` | 天气 | `[年:u16LE][月][日][时][分][N][N×2 字节][3 字节 0 填充]` |
| `0x1F` | 开关机计划 | `[01, slot, enable, mode, hour, minute, weekMask, 0,0,0]` |
| `0x71` / `0x72` | 工具查询/设置 | `0x72 [type, on, …]`；0=秒表 1=记分板 2=噪音 3=倒计时（**4 字节 `[3,on,分,秒]`**）；`0x71 [type]` 回读，倒计时 flag 极性与写入相反 |
| `0x9F` | 清显示恢复 | 配合 `Channel/SetClockSelectId` 用 |
| `Device/GetStorageStatus` & `Lyric/GetConfig` | 仅有的两条会应答的 JSON 查询 | 其余 `Get*` 静默，读回需走二进制 |
| `BD 2A` | 读表盘内部 ID | — |
| `BD 2B 00` | 设备信息同步 | 会触发设备推送 `DeviceGetMyClock` 等，App 必须逐条回答 |
| `BD 2F` | 屏幕开关 | `00/01/02` = off/on/query |
| `BD 31` | 进入显示模式 | 配合 `0x8B` |
| `BD 34/35` | 扩展设/读音量 | — |
| `Channel/SetClockSelectId` | 切表盘 | 需先登记表盘列表（`device::KNOWN_CLOCK_IDS`，15 个，含 `984` 在首位）；工具占屏时会被静默忽略 |
| `Channel/SetCustom` + `SetCustomGalleryTime` | 自定义动画（`ClockId=984`） | 作品列表轮播，尺寸由文件头 `rowCnt`/`colCnt` 决定；`CustomId` 无需云端分配（`device::local_custom_id`） |
| `Channel/SetBrightness` | 亮度 | 0..100 |
| `Sys/SetConf` | 系统配置 | **整份覆盖**，必须先读缓存再改一项 |
| `Sys/DevUpdateConf` | 配置回读 | 只回 10 个字段 |
| `TimePlan/*` | 定时切换 | `PlanItemStart/End` = **当天秒数 0..86400**（已取代 legacy `0x56`） |
| `Alarm/Set` | 闹钟 | `AlarmTime` = **epoch 秒** |
| `WhiteNoise/*` | 白噪声 | `{EndStatus, OnOff, Time, Volume[8]}` |
| `Tomato/*` | 番茄钟 | 进入后协议无法退出，必须按实体「返回」键 |
| 实体按键 | 设备本地行为 | 实测 SPP 上 **0 帧**（实验 27） |

### 最容易踩的五个坑

1. **`Sys/SetConf` 是整份覆盖**：漏写字段会被清零。永远 读缓存 → 改一项 → 整份写 → 回读 diff。
2. **`TimePlan` 用当天秒数，`Alarm` 用 epoch 秒**。两者混用会得到完全错误的时间。
3. **切表盘与停工具分开**：不要在 `clock`、监控恢复或桌宠退出时遍历 `0x71` / `0x72`，也不要重写亮度。看到 `01:00` 不能证明倒计时在运行。命令已排队但画面不变时，先查桥是否写完末帧（实验 33）。
4. **切换与写入不同**：`clock 984` 只选已有列表，`custom-animation` 会写入/更新作品。新作品轮播需要登记 `984`、设置 `Channel/SetCustomGalleryTime` 且没有工具占屏（实验 31）。
5. **同一段协议里字段语义不一致**：倒计时 `0x72` 的 byte2/byte3 是「分」和「秒」两个独立字节（不是 u16），而记分板是真 u16LE；倒计时回读的 flag 极性与写入的 `on` 相反（运行中回 `0`），秒表回读却是正极性（`1`=运行）。**每一处都单独实测，不要类比。**

## 9. 设备恢复配方

常规恢复先用第一条；若 Rust 与 Python 结果不同，对照实验 33。仅在必要时才重放连接序列。

```bash
./target/debug/minitoo restore-clock                     # 默认翻页表盘 996
python3 scripts/minitoo.py restore-clock --clock-id 996  # Python 对照
python3 scripts/minitoo.py restore-clock --full          # 兜底：重放 App 连接序列
```

`ClockList` 见 `device::KNOWN_CLOCK_IDS`（Rust，含自定义槽 `984` 在首位）和 `scripts/clock_list.json`。
`Session::recover_clock` 的常规顺序：`0x9F` → `BD 2B 00` → 一次 `Channel/DeviceGetMyClock` 列表 → `Channel/SetClockSelectId`。最后两条没有显示 ACK。

`BridgeTransport::send` 只把 TX 写入管道。`finish()` 必须让 Swift 按序完成 `writeSync`、处理 `QUIT`、正常退出（超时 2 秒才强杀）。立即 kill 会丢掉列表和选择帧；`queued` 不是发送完成。若仍不恢复，再按 §3.2 协调手机 App 接管。

## 10. 写代码的约定

- 正式协议代码只写在 `crates/divoom-core`，平台链路与展示逻辑写在 `crates/minitoo-cli`、`apps/macos/` 或后续 Android 客户端；`scripts/` 仅作研究与差分参考工具。
- 抓包/测试脚本与 CLI 展示模式必须**自动清理**（退出或 `Ctrl-C` 恢复表盘并释放连接）。
- 输出的十六进制帧要能直接对照协议文档；解析结果打印字段名而不是裸字节。
- 新增协议结论必须**同时**给出：源码位置（如 `CmdManager.t3`）与实测样本（hex）。

## 11. Rust core 与后续路线

### macOS 改动与验证

- 改菜单栏先看 [apps/macos/README.md](apps/macos/README.md)。`DeviceController.swift` 串行调度子进程；长驻模式用 `SIGINT` 收尾。快捷键固定 `996` / `984`，下拉框是独立选择。
- 仓库根目录直接运行 `./apps/macos/build-app.sh`，脚本自动生成或更新蓝牙桥。重新打包前先停长驻模式并退出旧 App。
- 改打包流程、桥编译或路径查找后跑 `./apps/macos/test-build.sh`（不连设备；新增源文件须先纳入 Git）。`selftest` 仅检验编解码，不是构建依赖。
- 验收使用 `apps/macos/dist/Undivoom.app/Contents/Resources/bin/minitoo`，不要只跑 `target/debug`。若涉及 UI，还要 `open apps/macos/dist/Undivoom.app` 从菜单栏实点；记录实测入口和用户观察。

### Rust core 的四条铁律

- **黄金测试**：凡有实测帧的，测试直接断言那串 hex；不要只测“能跑通”。
- **用类型防危险操作**：静音要回读校验、整份配置要输出全字段、破坏性命令不提供封装。
- **不要在 core 里做 IO**：JPEG 编码、蓝牙连接、音频播放都留给客户端。
- **改了协议构造器必须跑 `python3 scripts/diff_core.py`**：core 与已实机验证的 Python
  管线必须逐字节一致。差分测试曾抓出 `f32` 提升成 `f64` 导致线上发 `31.15999984741211` 而非 `31.16` 的 bug。

### 每次改完 Rust 代码必跑的完整检查

```bash
export PATH="/opt/homebrew/opt/rustup/bin:$PATH"
cargo test --workspace
cargo clippy --all-targets -- -D warnings
cargo doc --no-deps
python3 scripts/diff_core.py
```

前两项**零警告**是硬要求，差分必须 68/68 一致。

### 平台层（`crates/minitoo-cli`）

`crates/minitoo-cli` 是 core 的第一个真实消费端：用 `scripts/bin/spp_bridge` 实现 `Transport`，
同时提供实机硬件自检（`smoke`）、硬件监控（`monitor`）、ASCII 桌宠（`mascot`）、本地自定义动画（`custom-animation`）等能力。

```bash
./target/debug/minitoo smoke             # 需要 Mac 独占设备（blueutil --power 1，手机断开）
./target/debug/minitoo mute              # 静音并回读确认 00
./target/debug/minitoo monitor           # 三页硬件监控（带自动重连）
./target/debug/minitoo mascot 30         # 猫捉老鼠 ASCII 动态桌宠
./target/debug/minitoo custom-animation  # 本地写入自定义动画槽 984
```

**不要**在 `divoom-core` 里加蓝牙或平台代码——链路属于平台层，core 只认 `Transport`。
