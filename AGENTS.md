# AGENTS.md — undivoom 开发指南

给在本仓库工作的 AI / 人类协作者的说明书。**先读完这一页再动手。**

## 1. 项目是什么

用户拥有一台 **Divoom MiniToo**（蓝牙名 `Divoom MiniToo-Audio-Conv`），它既是像素屏又是音箱。
官方 Android App（`com.divoom.Divoom`）是唯一可用的完整控制器。本项目通过**逆向 App 的蓝牙协议**，
最终要提供**轻量的 Android 与 macOS 原生客户端**，取代手机 App 的全部功能。

技术路线（已定，不要推翻）：

- **控制链路**：经典蓝牙 **RFCOMM / SPP**，channel 1，MTU 666。**不是 BLE。**
- **音频链路**：A2DP / HFP（设备当音箱）。
- **原生歌词**：靠 AVRCP 的 **Title 属性**，不是文本命令。
- **最终形态**：Rust core library（帧编解码 / 命令 / 分片 / 状态机）+ 原生 UI。

## 2. 当前状态（一句话）

协议覆盖已过半：显示链路、表盘、系统配置、定时计划、闹钟、开关机计划、天气、工具类
**都已跑在实机上或已逐行核对源码**。剩下的多是声音相关（按约定暂缓）和少量边缘功能。
**尚未开始写正式客户端**，`scripts/` 里是验证用的研究脚本。

进度和待办看 [TODO.md](TODO.md)，功能覆盖看 [docs/feature-map.md](docs/feature-map.md)。

## 3. 不可违反的硬约束

按重要性排序。违反前两条会直接伤到用户。

### 3.1 设备会真的出声，必须主动静音

MiniToo **自带喇叭，手机静音对它无效**。任何可能发声的操作前：

```bash
python3 scripts/minitoo.py mute     # 0x08 00 → 0x09 回读必须为 00
```

只有回读 `data=00` 才算静音（固件把音量量化到 0..15，发 50/100 都只到 `0x0F`）。
**主音量不是全部**——闹钟 `Volume`、白噪声 `Volume[8]`、番茄钟 `ListenVolume`
是各自独立的字段，必须单独写 0。

**记分板（`0x72 [1,…]`）和噪音检测（`0x72 [2,1]`）会让设备持续大声鸣叫**，
停下要给他们发 `0x72 [tool, 0]`。除非用户明确要求，不要碰这两个。

### 3.2 设备只接受一条连接

手机 App 和 Mac 不能同时连。切换时：

- 转 Mac 测试：`adb shell svc bluetooth disable`（或强杀 App），再连 SPP。
- 转手机：**`blueutil --power 0` 关掉 Mac 蓝牙**，再 `adb shell svc bluetooth enable`，
  然后在 App 里「添加设备」→ 点设备名。

⚠️ **`scripts/bin/bt_disconnect` 不够用**。macOS 把 MiniToo 当音频设备，断开会**立刻自动回连**，
表现为 `bt_disconnect` 反复打印 `was_connected=true`，而手机侧一直「连接失败」。
真正有效的是关掉 Mac 蓝牙：`brew install blueutil && blueutil --power 0`。
用 Mac 侧脚本时再 `blueutil --power 1`。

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

`artifacts/` 是 Git 忽略的本地目录，允许保存 APK、反编译源码、含 Token/UserId/DeviceId/DevicePassword 的抓包。
**凡是进入 git 跟踪文件的内容，必须脱敏**（`scripts/app_connect_seq.json` 就是脱敏样本）。
设备密码 `4869` 属敏感信息，不要写进 docs。

## 4. 环境事实

| 项 | 值 |
| --- | --- |
| 设备蓝牙名 / 地址 | `Divoom MiniToo-Audio-Conv` / `b1-21-81-3e-da-a2` |
| **面板分辨率** | **160×128**（`rowCnt=8`/`colCnt=10`；黑框是物理边框，不是屏幕） |
| RFCOMM | channel 1，MTU 666 |
| 原始手机（未 root） | OPPO Find X9 `3B15AG00WCY00000` |
| **可 root 测试机** | `ZYPZ261A01M65K00082`（PZ261A，Android 16 / SDK 36，`adb root` 可用） |
| App 包名 / 版本 | `com.divoom.Divoom` / 3.8.50 (650) |
| 反编译产物 | `artifacts/decompiled/sources/`（JADX 1.5.6 + REA，有 ~70 处错误，控制流可能畸形） |
| Mac 蓝牙开关 | `blueutil`（`brew install blueutil`），交接设备时必须用 |
| Maestro | `~/.maestro/bin/maestro`，MCP 已配置，Viewer `http://127.0.0.1:9999/` |
| Java for Maestro | `/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home` |

## 5. 目录结构

```
docs/            # 结论性文档，随每个实验更新
  protocol-spec.md      协议规范（帧格式 + 每条命令的字节布局）
  device-verification.md 实验日志（实验 N.M 编号，按时间追加）
  feature-map.md        App UI 功能 → 协议 总表
  json-command-inventory.md 命令清单 + 设备侧白名单（别浪费时间探测服务器命令）
  command-schemas.md    各功能载荷字段全集（写客户端时先查这里）
  testing-strategy.md  四层测试策略；改了协议构造器必须跑差分测试
  feature-coverage.md   能力盘点与优先级
  bluetooth-investigation.md 第一阶段链路调查
scripts/         # 研究工具（Python + Swift），不是最终产品
  minitoo.py           主 CLI：连接、帧收发、显示、表盘、配置、静音
  spp_bridge.swift     macOS RFCOMM 桥（minitoo.py 自动编译到 scripts/bin/）
  capture.py           合并抓包：JSON + 设备回帧 + HCI
  feature_sweep.py     驱动 App 逐页打开并采样 HCI（UI 摸底盘）
  sweep_report.py      离线关联 logcat + HCI + FragmentUtils，重建每页流量
  emit_vectors.py      Rust/Python 差分测试的 Python 参考侧
  diff_core.py         core 与 Python 管线逐字节 diff
  logcat_capture.py    解析 writeWifiJson / octopus.SppDecodeHolder
  hci_capture.py       按 btsnoop 记录号截取 HCI 窗口
  lyric_show.py        画帧方案显示歌词（无手机回退）
  lyric_native.py      生成伪造 title 的音频播放列表（AVRCP 原生歌词）
  plan_0x56.py         0x56 定时计划二进制编码器（legacy 路线）
  test_timeplan.py     JSON TimePlan 测试
  probe_tool_info.py   0x71 工具状态回读探测（自动静音）
  check_doc_anchors.py 校验文档内锚点链接（改标题后跑一下）
artifacts/       # 本地私有，已 gitignore
TODO.md          # 逐项待办
GLOSSARY.md      # 领域术语
```

## 6. 工作流

1. **一次只做一项**，做完再开下一项（见 TODO.md）。
2. 每项完成后**同步更新四处**：`docs/device-verification.md`（实验记录）、
   `docs/protocol-spec.md`（协议结论）、`docs/feature-map.md`（功能表）、`TODO.md`（勾选）。
3. 然后**立即 `git commit` + `git push`**。不要攒着。
4. 测试后**恢复设备**：`python3 scripts/minitoo.py restore-clock`。
5. 抓包前先 `logcat -c`，抓完立刻 dump。
6. 改了文档标题就跑 `python3 scripts/check_doc_anchors.py`（锚点按 GitHub 规则生成，含中文与全角标点）。

### 6.1 成功分级（务必分开记录）

**App 发送 → 设备应答 → 协议完成 → 肉眼可见** 是四个层级，不能混为一谈。
没有可编程的显示状态回读，**显示效果必须由用户肉眼确认**。
「发出去了且有 ACK」不等于「屏幕上变了」。

### 6.2 不要因为「打开页面没抓包」就判死

大量功能页在打开时**不发任何帧**，协议在用户真正操作时才触发。
用 Maestro 一层层点进去，权限弹窗自己点掉。

### 6.3 尊重用户的时间

不要让人盯着设备看 100 秒。用**短延迟（3–10 s）+ 长观察窗口**，
脚本自己计时并回复，最后一次性汇总需要人眼确认的点。

## 7. 抓包工具链

按「成本从低到高」选择，能用低成本的就不用高的。

```bash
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

1. `dev.toplayer.app/.DevInstrumentation` 与 Maestro 自带的 `dev.mobile.maestro` 都会独占
   UiAutomation。**两者与 `uiautomator dump` 互斥**：Maestro 在跑时 `uiautomator dump` 会直接
   被 `Killed`，而**旧的 `/sdcard/ui.xml` 仍然留在原地**——脚本读到的会是过期界面，非常容易误判
   「点击无效」。修法：`adb shell 'kill <pid>; am force-stop dev.toplayer.app'`，
   或者干脆只用 Maestro 的 `inspect_screen` 而不要混用。
2. HCI 抓包默认关闭。要真正拿到 TX 字节：
   ```bash
   adb shell "settings put global bluetooth_btsnoop_default_mode full"
   adb shell "setprop persist.bluetooth.btsnoopdefaultmode full"
   adb shell "svc bluetooth disable"; sleep 3; adb shell "svc bluetooth enable"
   adb shell "dumpsys bluetooth_manager | grep sDefaultSnoopLogSettingAtEnable"  # 应为 full
   ```
   验证方式：`stat -c %s` 两次，文件应在增长。
3. **logcat 不等于全量**：`Blue.SPPService: writePixel <cmd> <len>` 只记录命令和长度，
   且**部分命令根本不打印**（例如炫音工厂的 `0x6A`）。二进制载荷与这类命令只有 HCI 有。
4. App 约每 20–40 秒**重发整套握手**（`Device/SetUTC`、`Tomato/*`、`TimePlan/*`、
   `Channel/DeviceGetMyClock`…），测「某操作发了什么」前必须先采周期基线，否则全是噪声。
5. App 被 `force-stop` 后重启会**恢复上次页面**，重启后的静置采样会把该页流量算进基线。
6. **同一台手机可能同时挂 USB 与 WiFi adb**（`ZYPZ...` 和 `10.x.x.x:5555`），
   这时所有不带 `-s` 的 `adb` 调用都会报 `more than one device/emulator`。
   先 `adb disconnect <ip>:5555`，或 `export ANDROID_SERIAL=ZYPZ261A01M65K00082`。

## 8. 协议速查

完整布局见 [docs/protocol-spec.md](docs/protocol-spec.md)。这里是高频项。

### 帧格式（new mode）

```text
01 | len:u16LE | cmd | payload | cksum:u16LE | 02
```

ACK：`0x04 | <cmd> | 0x55 | data…`。**注意 `TimePlan/*` 系列无 ACK 但依然生效。**

### 高频命令

| 命令 | 用途 | 要点 |
| --- | --- | --- |
| `0x08` / `0x09` | 设/读音量 | 量化到 0..15，`0x08 00` 才是真静音 |
| `0x18` | 时间同步 | — |
| `0x8B` | 显示文件（图片/动画） | Zstandard，**160×128** RGB888，`rowCnt=height/16=8`、`colCnt=width/16=10` |
| `0x8F` | JPEG 单图 | 未确认显示效果 |
| `0x5D` | 天气 | `[年:u16LE][月][日][时][分][N][N×2 字节][3 字节 0 填充]` |
| `0x1F` | 开关机计划 | `[01, slot, enable, mode, hour, minute, weekMask, 0,0,0]` |
| `0x71` / `0x72` | 工具查询/设置 | `0x72 [type, on, …]`；0=秒表 1=记分板 2=噪音 3=倒计时（**分+秒两个字节**）；`0x71 [type]` 回读，倒计时的 flag 极性与写入相反 |
| `0x9F` | 清显示恢复 | 配合 `Channel/SetClockSelectId` 用 |
| `Device/GetStorageStatus` | 唯一实测会应答的 JSON 查询 | 其余 `Get*` 静默 |
| `0x56` | 定时计划（legacy） | 已被 JSON `TimePlan/*` 取代 |
| `BD 2A` | 读表盘内部 ID | — |
| `BD 2B 00` | 设备信息同步 | 会触发设备推送 `DeviceGetMyClock` 等，App 必须逐条回答 |
| `BD 2F` | 屏幕开关 | `00/01/02` = off/on/query |
| `BD 31` | 进入显示模式 | 配合 `0x8B` |
| `BD 34/35` | 扩展设/读音量 | — |
| `Channel/SetClockSelectId` | 切表盘 | 需先登记表盘列表（`scripts/clock_list.json`） |
| `Channel/SetBrightness` | 亮度 | 0..100 |
| `Sys/SetConf` | 系统配置 | **整份覆盖**，必须先读缓存再改一项 |
| `Sys/DevUpdateConf` | 配置回读 | 只回 10 个字段 |
| `TimePlan/*` | 定时切换 | `PlanItemStart/End` = **当天秒数 0..86400** |
| `Alarm/Set` | 闹钟 | `AlarmTime` = **epoch 秒** |
| `WhiteNoise/*` | 白噪声 | `{EndStatus, OnOff, Time, Volume[8]}` |
| `Tomato/*` | 番茄钟 | 进入后协议无法退出 |

### 最容易踩的四个坑

1. **`Sys/SetConf` 是整份覆盖**：漏写字段会被清零。永远 读缓存 → 改一项 → 整份写 → 回读 diff。
2. **`TimePlan` 用当天秒数，`Alarm` 用 epoch 秒**。两者混用会得到完全错误的时间。
3. **`0x57` 极性**：`0` = 使能，`1` = 禁用。写计划时根本不需要它。
4. **同一段协议里字段语义不一致**：倒计时 `0x72` 的 byte2/byte3 是「分」和「秒」两个独立字节
   （不是 u16），而记分板是真 u16LE；倒计时回读的 flag 极性与写入的 `on` 相反
   （运行中回 `0`），秒表回读却是有极性（`1`=运行）。**每一处都单独实测，不要类比。**

## 9. 设备恢复配方

设备跑到奇怪状态（图片轮播、无信号、白屏）时，按成本从低到高：

```bash
python3 scripts/minitoo.py restore-clock                    # 最省：0x9F + SetClockSelectId
python3 scripts/minitoo.py restore-clock --full             # 重放 App 连接序列
python3 scripts/minitoo.py restore-clock --clock-id 996     # 指定表盘
```

`ClockList` 在 `scripts/clock_list.json`。设备里必须有表盘列表，否则 `SetClockSelectId` 无效——
必要时先 `BD 2B 00` 让设备推送 `Device/GetMyClock`，再回答列表。

**兜底**：让用户打开手机 App 连一次，App 会自己修好一切。

## 10. 写代码的约定

- 脚本是**研究工具**，优先「能验证一个假设」而不是优雅。真正产品代码将来在 Rust core 里。
- 抓包/测试脚本必须**自动清理**（断开连接、恢复表盘、静音），不能留下奇怪状态。
- 输出的十六进制帧要能直接对照协议文档；解析结果打印字段名而不是裸字节。
- 长等待用「短延迟 + 长窗口 + 自己计时回报」，不要阻塞用户。
- 新增协议结论必须**同时**给出：源码位置（如 `CmdManager.t3`）与实测样本（hex）。

## 11. 后续路线

1. 补齐剩余功能测绘（声音类按需，先静音）。
2. **Rust core（进行中）**：`crates/divoom-core`。不碰 IO，只定义 `Transport` trait；
   平台蓝牙实现属于客户端 crate。改动它之后必须
   `cargo test && cargo clippy --all-targets && cargo doc --no-deps` 全绿。
   架构与设计决策见 [docs/rust-core.md](docs/rust-core.md)。
3. Android 客户端（SPP + 原生 UI）。
4. macOS 客户端（IOBluetooth RFCOMM + SwiftUI）。
5. 需要 AVRCP 的歌词功能在 Android 侧做；macOS 侧用画帧回退方案。

### Rust core 的四条铁律

- **黄金测试**：凡有实测帧的，测试直接断言那串 hex；不要只测"能跑通"。
- **用类型防危险操作**：静音要回读校验、整份配置要输出全字段、破坏性命令不提供封装。
- **不要在 core 里做 IO**：JPEG 编码、蓝牙连接都留给客户端。
- **改了协议构造器必须跑 `python3 scripts/diff_core.py`**：core 与已实机验证的 Python
  管线必须逐字节一致。差分测试已经抓到过 `f32` 提升成 `f64` 导致线上发
  `31.15999984741211` 而非 `31.16` 的 bug——单元测试测不出这类问题。

  完整检查：`cargo test && cargo clippy --all-targets && cargo doc --no-deps`
  （前两项零警告是硬要求）+ `python3 scripts/diff_core.py`。

### 平台层

`crates/minitoo-cli` 是 core 的第一个真实消费者：用 `scripts/bin/spp_bridge` 实现 `Transport`，
提供 `minitoo smoke` 硬件自检（静音回读 / 音量 / 屏幕 / 8 个工具槽 / `Lyric/GetConfig` / 恢复表盘）。

```bash
cargo run -p minitoo-cli -- smoke      # 需要 Mac 独占设备（blueutil --power 1，手机断开）
cargo run -p minitoo-cli -- mute
```

**不要**在 `divoom-core` 里加蓝牙代码——链路属于平台层，core 只认 `Transport`。
