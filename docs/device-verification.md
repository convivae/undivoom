# MiniToo 基础能力实机验证

## 已确认的实验范围

用户确认先验证基础能力，再逐步扩展；由用户操作原 App，助手告知记录时机并分析通信。

顺序：查询状态 → 调节亮度 → 自定义静态图片 → 两帧动画。

目前仅被动记录原 App 的蓝牙相关日志，不主动发送命令，不安装客户端、不修改 App、不启用 HCI 日志。若日志缺少完整字节，另行确认采集方式。未知持久化命令、固件更新、恢复出厂及最大音量不在范围内。

## 当前记录会话

- 开始：手机时间 2026-12-09 20:29:49 +0800。
- 手机：OPPO Find X9，ADB 序列号已省略（完整值仅保存在本地 `artifacts/evidence/runtime/active-session.json`）。
- App：`com.divoom.Divoom`，进程 12680；进程退出或重启时必须重新核实记录器。
- 本地证据：`artifacts/evidence/runtime/20261209-202949/`。
- 蓝牙基线：MiniToo 的 BR/EDR ACL 已连接。
- 记录内容：限定 App 进程，限定 SPP、命令解析及显示编码日志标签。
- `events.jsonl` 保留每步操作的时间与确认；开始前的一条历史日志不用于归因。
- 该记录不是 HCI 抓包；原 App 若只记录发送长度，不能当作完整 TX 字节。

## 目录

| 编号 | 主题 |
| --- | --- |
| [01](#实验-01打开亮度面板) | 打开亮度面板 |
| [02](#实验-02用户调整亮度) | 用户调整亮度 |
| [03](#实验-03一张静态图片) | 一张静态图片 |
| [03b](#实验-03b查看像素涂鸦入口) | 查看像素涂鸦入口 |
| [04](#实验-04两帧动画) | 两帧动画 |
| [05](#实验-05断网离线控制验证) | 断网离线控制验证 |
| [06](#实验-06macos-独立脚本实机验证) | macOS 独立脚本实机验证 |
| [07](#实验-07多分片图片投屏mac-独立) | 多分片图片投屏（Mac 独立） |
| [08](#实验-08时间同步mac-独立) | 时间同步（Mac 独立） |
| [09](#实验-09表盘切换与回到表盘mac-独立) | 表盘切换与“回到表盘”（Mac 独立） |
| [10](#实验-10绘图板预览态时钟命令排查与-channelresetclockmac-独立) | 绘图板预览态、时钟命令排查与 `Channel/ResetClock`（Mac 独立） |
| [11](#实验-11hci-抓包打通--app-连接序列逐字节还原root-手机) | HCI 抓包打通 + App 连接序列逐字节还原（root 手机） |
| [12](#实验-12三种显示状态与各自的恢复方式mac-独立) | 三种显示状态与各自的恢复方式（Mac 独立） |
| [13](#实验-13屏幕方向镜像-与-真实-gif-动画mac-独立) | 屏幕方向/镜像 与 真实 GIF 动画（Mac 独立） |
| [14](#实验-14系统配置写入-syssetconfmac-独立--可编程回读) | 系统配置写入 `Sys/SetConf`（Mac 独立 + 可编程回读） |
| [15](#实验-150x8b-重传路径主动故障注入mac-独立) | `0x8B` 重传路径（主动故障注入，Mac 独立） |
| [16](#实验-16歌词模式-lyricmac-独立--肉眼) | 歌词模式 `Lyric/*`（Mac 独立 + 肉眼） |
| [17](#实验-17文字通道排查mac-独立--肉眼) | 文字通道排查（Mac 独立 + 肉眼） |
| [18](#实验-18设备原生歌词通道--avrcp不是-spp) | 设备原生歌词通道 = AVRCP（不是 SPP） |
| [23.1](#实验-231hci-抓到-app-真实计划下发--时间字段是当天秒数) | HCI 抓到 App 真实计划下发 —— 时间字段是「当天秒数」 |
| [23.2](#实验-232修正后实机触发成功--b3-打通) | 修正后实机触发成功 —— B3 打通 ✅ |
| [24](#实验-24用-maestro-驱动-app--logcathci-双抓包批量测绘功能) | 用 Maestro 驱动 App + logcat/HCI 双抓包，批量测绘功能 |

编号有跳号（19–22 已合并/废弃），不影响引用。

## 实验 01：打开亮度面板

**状态：用户直接进行了亮度调整；本次未独立确认“只打开面板”的查询行为。**

操作：打开原 App 的屏幕亮度设置面板，但不调节亮度。用户完成后回复“已打开”，并提供面板显示的数值（如有）。

预期证据：若面板触发查询，可观察 `0x31` 的应答及亮度值；是否触发需以日志为准，不先假定。

通过标准：实际应答的长度与校验正确，返回值与 UI 一致。若未见查询，不视为协议失效，先核对 UI 行为与日志覆盖。

## 实验 02：用户调整亮度

**状态：原 App 实机验证通过——已记录设置请求及 SPP 写入事件，用户明确确认实体屏幕随之变亮、变暗。**

分析快照为当前会话日志前 19 行；硬件可见效果由用户确认。该结论不代表独立客户端、纯离线控制或亮度回读已验证。日志记录如下：

| 手机时间 | Brightness | JSON UTF-8 大小 | SPP 写入大小 |
| --- | --- | --- | --- |
| 20:39:39.450 | 47 | 225 字节 | 232 字节 |
| 20:39:40.357 | 10 | 225 字节 | 232 字节 |
| 20:39:41.234 | 46 | 225 字节 | 232 字节 |
| 20:39:43.405 | 36 | 225 字节 | 232 字节 |

### 对第一阶段推断的修正

这次实际操作不是 `0x32 + 亮度字节`，而是 **`0x01（SPP_JSON）+ UTF-8 JSON`**。`0x32` 是 APK 中存在的另一命令，不能视为本次 MiniToo 界面的实际路径。

日志中的业务命令为 `Channel/SetBrightness`。其业务字段包含 `Brightness`、`ClockId`、`Language`、`LcdIndependence`、`LcdIndex`、`PageIndex`、`ParentClockId`、`ParentItemId`；另外携带 `DeviceId`、`Token`、`UserId`。本次时钟及屏幕索引字段为 0，语言为 `zh-hans`，父项目标识为空。

完整字段、原始日志和按静态规则重建的帧保存于本地 `artifacts/evidence/runtime/20261209-202949/brightness-analysis-private.json`，用户明确允许本地保留。该目录已通过 `git check-ignore` 验证被忽略，尚无 artifacts 文件被 Git 跟踪。报告不复制实际账户标识或 Token。

### 调用链与离线核对

- `WifiChannelModel.java:2175–2191` 的 `o0(int)` 创建请求，并在 MiniToo 对应能力开关启用时直接调用 `r.u().D(request)`。
- `bluetooth/r.java:455–465` 将 JSON 编成 UTF-8，使用 `SPP_JSON` 封包，然后进入 SPP 写入路径。方法名 `writeWifiJson` 不意味着这次走 Wi-Fi。
- 按静态帧规则重建：225 字节 JSON + 7 字节外层 = 232 字节，与四次写入长度一致；这不是独立的 HCI/TX 字节抓取。
- `WifiChannelModel.o0()` 同时调用 `BaseParams.postRx()`，说明同一操作还有网络请求路径。是否必须联网、网络与蓝牙各自如何影响结果，仍需后续隔离实验；不能仅凭类名或方法调用认定云端必需。
- `Token`、`UserId` 等来自共用请求基类。当前只能证明原 App 发送了它们，不能证明硬件要求这些字段或可安全省略。

### 尚未闭合的证据

该快照唯一的 RX 应答为 `BD / 2F`，发生在调亮度之前，不能当作亮度设置应答。未观察到本次 `SPP_JSON` 的明确亮度协议应答，也没有独立回读亮度值。

用户随后明确确认“确实跟着变亮、变暗了”，已在本地事件日志记录。这足以将本步骤标记为原 App 的可见控制验证通过，但是否由蓝牙单独产生效果仍需网络隔离实验；不宣称自己的客户端已打通。下一步进入单帧静态图片取证。

## 补充：已观察到 JSON 状态查询往返

20:41:12.723，App 经 SPP 发送 `Device/GetStorageStatus`，写入长度 102 字节。20:41:12.776 的 RX 日志返回 62 字节帧：外层命令 `04`、被应答命令 `01`、状态 `55`，JSON 为：

```json
{"Command":"Device/GetStorageStatus","Full":0}
```

按实际 RX 字节验证：长度字段 `0x003A` 与整帧长度相符，校验和 `0x10B4` 正确。该应答说明 JSON/SPP 请求—应答链路在此次连接上工作，但它是存储状态，不是亮度回读或亮度设置确认。

本地证据：`artifacts/evidence/runtime/20261209-202949/storage-query-response.json`，原日志第 28–31 行。`Full` 的字段语义仍需结合调用方验证，不仅凭名字解释其全部含义。

## 实验 03：一张静态图片

**状态：JPEG 编码与 73 次 SPP 分片发送已观察到；指定图片显示未通过。用户报告硬件在切换多张图片。**

- 记录开始：手机时间 2026-12-09 20:44:36 +0800。
- 当前日志：`artifacts/evidence/runtime/20261209-202949/picture.log`。
- 仍限定原 App 进程；补充显示文件分片器及图片模型的日志标签。仅重启电脑上的记录器，没有改变手机/硬件设置。
- 操作：选择一张容易识别的静态图片，发送到 MiniToo 一次；不选动画、不连续重发。发送后由用户确认是否显示成功。
- 观察目标：实际走哪条图片编码/传输路径、文件总长、开始应答、分片数量、重传及最终显示。不能先假定一定使用第一阶段推导的 `0x8F` JPEG 路径。
- 原 App 未打印的 TX 内容不算已捕获；若缺少复刻所需的字节，另行确认下一种取证方式。

### 实际记录与校验

本地分析快照为 `picture.log` 前 194 行；完整解析保存到 `picture-analysis-private.json`，不随 Git 发布。

| 手机时间 | 观察 |
| --- | --- |
| 20:46:59 / 20:47:04 | JSON/SPP 请求 `Photo/Enter` |
| 20:47:24.262 | 日志 `encode128WithJPEG`，文件总长 18,497 字节 |
| 20:47:24.265 | App 记录 12 字节发送事件，与开始请求的静态大小吻合，实际 TX 字节未捕获 |
| 20:47:24.625 | RX `01 07 00 04 8F 55 00 01 F0 00 02`，长度及校验正确 |
| 20:47:24.628–20:47:25.029 | `Send 8f` 计数连续为 1–73 |
| 20:47:25.200 | 扩展命令 `BD/13` 返回配置值 5，不是图片保存/显示确认 |

按静态分片规则，`ceil(18497/256)=73`，最后一片内容应为 65 字节；73 是已观察到的发送计数，不是逐片抓取的 wire 编号或接收确认。文件发送节奏实际约 5.6ms/次，不能套用默认 40ms。

收到的 `8F` 成功应答数据为 `00 01`：接收分发代码以首字节 `00` 触发文件发送，第二字节语义未确定。此应答出现在分片发送前，不能当作全部文件接收完成。日志未记录 `8F` 重传请求；这不证明不存在丢包。

### 显示结果及当前未解问题

用户报告“已经导入，但屏幕切换很多图片，不是指定图片单独显示”，并推测进入相册轮播。应保留为用户观察，不把“已保存进相册”升格为已验证事实。

静态代码中存在相互独立的 `Photo/Enter`、`Photo/LocalAddToAlbum`、`Photo/PlayAlbum` 等命令，但当前 JSON/SPP 快照只看到 `Photo/Enter` 与存储查询。它不能排除未打印负载的二进制命令或未采集网络请求，因此不能据此判定缺少哪条指令。

`BluePixelPictureFragment.java:87–101、143–151` 在本地发送进度到 100% 时显示“完成”，并不等待新的硬件显示确认。`PhotoWifiSendModel.java:848–853` 另有以 `AlbumId` 选择相册播放的路径；这条路径是否适用于当前 MiniToo 仍未验证。

目前按以下候选继续取证，尚未确认根因：
1. 素材上传与播放选择分离；应进一步观察选择/播放动作及其命令。
2. 文件分片已发出，但接收完成或文件选择未闭合；需取得完成应答或素材列表证据。
3. 原有轮播/显示选择覆盖了新图片；需关联播放设置与硬件变化。

由于助手无法自动观察实体屏幕，没有能无人值守判定此显示现象的回归命令。本次通过“用户单次导入→观察硬件→反馈”和对应日志形成有限的人工反馈；离线检查只验证通信记录，不能代替显示结果断言。不宣称已定位或修复 App 缺陷。

### 相簿入口截图验证

用户打开相簿后授权截图。手机时间 20:53，截图 `album-open-screen.png` 显示标题“全部照片”、提示“传输相册图片到设备（不支持 Gif 动画）”和手机照片选择网格；这是**手机素材选择页**，不是已上传到设备的相册列表。截图保留在本地，不复制私人照片至报告。

打开时（20:52:47）记录两次 `Photo/Enter` 和一次存储查询。这些事实不足以确认图片被保存进设备相册，也没有看到当前页面提供单图播放/轮播管理入口。前述“可能需选择设备相册”仅为待检验候选，不能当作结论。

不在此页面重复上传。下一步改为查看首页的“像素涂鸦”入口，先不绘制或发送。其静态 `DesignSendModel.playToDevice → playByBlue → sendToOneDevice` 路径不同于图片导入：MiniToo 的能力分支可能选择 `0x8B` 新动画/素材协议，即使素材只有一帧。需用实测确认，不预先保证它会立即显示或持续显示。

## 实验 03b：查看像素涂鸦入口

**状态：原 App 初始画布和红色单帧笔画自动显示均验证通过；用户未按播放按钮，硬件也显示了红线。**

- 手机时间 20:54:37 开始 `drawing.log`，仍在当前会话本地目录。
- 补充真实日志标签 `DesignModel`（类名为 DesignSendModel），保留 SPP、编码器和应答日志。
- 用户操作：返回设备首页，打开“像素涂鸦”，停留，不画图、不发送。助手截图确认实际界面，再确定单帧测试步骤。
- 助手没有点击手机界面、修改硬件设置或删除已有素材；仅重启本地日志记录器。

### 进入编辑页的实际行为

截图 `drawing-open-screen.png` 显示 `128x`、动画帧 `1/1`、空白/黑色画布。原 App 在进入页后自动触发 `DesignModel: playToDevice`，不是助手点击了播放。

| 手机时间 | 观察 |
| --- | --- |
| 20:55:13.662 | `playToDevice` 与清理发送缓存 |
| 20:55:13.664–13.680 | Zstandard 编码，原始像素日志为 48k，显示文件总长 29 字节 |
| 20:55:13.680 | `0x8B` 开始请求，写入长度 12 字节 |
| 20:55:14.092 | RX `01 07 00 04 8B 55 00 01 EC 00 02`，长度和校验正确，触发素材发送 |
| 20:55:14.094 | 一次 `0x8B` 内容发送，写入长度 43 字节 |

按已知分片格式，29 字节内容 + 7 字节分片元数据 + 7 字节外层 = 43 字节，与日志吻合。完整 TX 内容尚未捕获；不能凭长度还原所有字段。该 ACK 是允许开始发送，不是最终显示确认。

本地证据：`drawing-open-analysis.json`。用户随后明确确认“硬件确实显示了这个页面”，支持进入编辑页后的初始画布显示产生了实际效果。此处指画布内容，不据此声称硬件显示了手机编辑器的完整 UI。

该结果区别于照片导入后的轮播现象：当前编辑路径能切换可见内容。但完整 TX 内容、纯离线运行和独立客户端尚未验证。

### 单帧红线：自动同步验证通过

用户按要求选择红色，画一条线，未按播放按钮；随后确认“画完了，硬件也显示了”。截图 `red-line-screen.png` 显示红线、动画帧 `1/1`。

对应 `drawing.log` 第 42–70 行：

| 手机时间 | 观察 |
| --- | --- |
| 20:57:52.864 | `DesignModel: playToDevice` |
| 20:57:52.865–52.891 | 约 48 KiB 像素输入经 Zstandard 编码，显示文件总长 67 字节 |
| 20:57:52.891 | `0x8B` 开始请求，写入 12 字节 |
| 20:57:52.959 | `01 07 00 04 8B 55 00 01 EC 00 02`，长度及校验正确，允许开始发送 |
| 20:57:52.962 | `0x8B` 数据写入 81 字节，与 67 字节内容 + 14 字节封包/元数据吻合 |

这一次实际更新走完整单帧重编码路径，而不是观察到逐点坐标命令。它证明原 App 可在绘画后自动显示单帧内容，不代表所有画笔动作或其他设备都采用相同路径。

日志还包含本地图层压缩记录，不能与实际传输的 67 字节显示文件混淆。完整 TX 内容及最终协议应答仍未抓到；可见效果由用户确认。当前 Zstandard 显示路径无需先复刻 `pixelEncodeBlueHigh` 的专有 native 回退算法，但像素布局和字段仍需要独立实现验证。

本地完整记录：`red-line-analysis-private.json`。

## 实验 04：两帧动画

**状态：用户实机点击播放后确认硬件“确实可以闪烁”（红线/空白两帧交替显示验证通过）。**

用户确认“已经新增”。手机时间 21:03，截图 `second-frame-screen.png` 显示动画帧 `2/2`，第一帧缩略图为红线，选中的第二帧为空白。因此无需继续绘画，现有内容已经能区分两个动画帧。

`drawing.log` 第 71–73 行记录 21:03:30 的本地图层 Zstandard 编码，压缩前约 96 KiB；该记录不等于设备显示文件或发送完成。

2026-12-10 用户反馈已点击播放按钮并确认硬件“确实可以闪烁”。由于前一晚的本地 `logcat` 记录进程（PID `72232`）已退出，本次播放点击的实时日志未被重新录制；但静态代码检查已确认播放按钮调用链路为 `DesignOnclick.H5() → S2(false).playToDevice() → DesignSendModel.playByBlue() → CmdManager.n()`，即发送全部帧（`validCnt = 2`）的 `0xBD 0x31` + `0x8B` Zstandard 显示文件。

## 实验 05：断网离线控制验证

**状态：用户实机断网测试通过——关闭网络后亮度调节与像素涂鸦播放均能生效。**

2026-12-10 用户反馈已关闭网络连接进行离线测试，确认亮度控制与涂鸦播放均可正常生效。结合前序 `Channel/SetBrightness`（`0x01 SPP_JSON`）与 `0x8B` 涂鸦链路，可以确认当前 MiniToo 的核心屏幕控制与显示发送不依赖云端服务。

## 实验 06：macOS 独立脚本实机验证

**状态：macOS `IOBluetooth` RFCOMM/SPP 已独立打通；静默状态查询、亮度、128×128 静态图（`0x8B`）及 2 帧闪烁动画（`anim-test`）均实机验证通过；息屏/亮屏切换正在加长间隔（4 秒）复测确认（按环境要求跳过发声测试）。**

- 端侧脚本：[spp_bridge.swift](../scripts/spp_bridge.swift) + [minitoo.py](../scripts/minitoo.py)。
- 已实测通过的独立调用：
  - `devices` / `ping`（`Device/GetStorageStatus`）→ 收到 `{"Command": "Device/GetStorageStatus", "Full": 0}`。
  - `0x31` 亮度查询、`0x09` 音量查询（返回 `8`）、`0x0B` 播放状态查询（返回 `0`）、`0xBD 0x2B 0x00` 设备同步（返回亮度、系统配置、时钟查询等 JSON）。
  - 极简 `Channel/SetBrightness` JSON（无 `Token`/`UserId`/`DeviceId`）：`30 → 15 → 35` 均经 `0x31` 读回与用户肉眼确认。
  - `draw-test --pattern cross`（`0xBD 0x31` + `0x8B` Zstd 66 字节）：用户确认清晰显示白框红十字图案。
  - `screen off / on / query`（`0xBD 0x2F 0x00/0x01/0x02`）：读回 `2f00` → `2f01`。
  - `anim-test --speed 300`（`0x8B` 2 帧 73 字节）：收到 `04 8B 55 00 01` 就绪与 `BD/13` 应答。

## 实验 07：多分片图片投屏（Mac 独立）

**状态：多分片传输、方向、颜色、ffmpeg 解码与等比留边均验证通过；重传路径未触发（未验证）。**

- 脚本新增：设备 pacing 提示采用、发送中/发送后重传请求处理、`draw-test --pattern orient|noise`、`send-image`（ffmpeg 解码，默等比缩放 + 黑边）、`send-anim`（多帧）。
- 实测（均为 macOS 独立脚本，未使用原 App）：

| 测试 | 显示文件 | 分片 | 设备重传请求 | 用户确认 |
| --- | --- | --- | --- | --- |
| `draw-test --pattern orient` | 65 字节 | 1 | 无 | 白色边框、左上红/右上绿/左下蓝/右下黄、中间黑 —— **方向与 RGB 顺序正确** |
| `draw-test --pattern noise` | 49,172 字节 | 193 | 无 | 用户未留意到该帧（**画面未确认**，仅协议层完成） |
| `send-image`（200×120 PNG，四角色块 + 噪点） | 25,842 字节 | 101 | 无 | 上下黑色留边、四角颜色正确、噪点质感 —— **多分片画面正确** |

- 设备在传输中返回 `BD 13` pacing 提示 `5 ms`，脚本已采用。
- **未验证**：设备从未发起重传（`04 8B 55 01 <index:u16LE>`），因此重传实现尚未实机验证。
- 本地日志：`artifacts/evidence/macos/`（已忽略，不入库）。

## 实验 08：时间同步（Mac 独立）

**状态：验证通过。**

- `time`（`0x18`，负载 `[year%100, year/100, month, day, hour, minute, second, weekday]`）：发送本机时间 `2026-12-10 13:15:34 CST`，设备应答 `04 18 55`。
- **与原 App 字节级对照**：手机 App 连接时也发 `0x18`，且完整字节被其日志打印：
  `01 0B 00 18 1A 14 0C 0A 0D 1E 27 04 BD 00 02` → 负载 `[26, 20, 12, 10, 13, 30, 39, 4]`，
  与 `scripts/minitoo.py: build_set_system_time_payload()` 的输出**完全一致**（含 `weekday = 4`）。
- App 另有一条 JSON 对时路径 `Device/SetUTC`（`Time` + `Utc`）；两者未做交叉验证。
- 设备没有可直接读回系统时间的命令（`SPP_SET_SYSTEM_TIME` 只有写），时间正确性未做读回验证。

## 实验 09：表盘切换与“回到表盘”（Mac 独立）

**状态：部分进展——`Channel/ResetClock` 已得到设备应答（见实验 10），但“回到表盘”的画面结果尚未闭合。**

| 尝试 | 结果 |
| --- | --- |
| `Channel/SetClockSelectId {ClockId:1}` | 设备主动推送 `04 BD 55 2A 01000000`（当前表盘 ID = `1`）；**画面未变**（仍为自定义图） |
| `Channel/SetClockSelectId` 用服务器真实 ID（`1084/1081/996/993/862`） | **设备无任何应答**，画面未变 |
| `Channel/DeviceGetMyClock {ClockList:[1,2,3]}` 或真实 ID 列表 | 设备无应答；**单独发真实 `ClockList` 不会让画面回到表盘** |
| `0x5A`（`SPP_DRAWING_PAD_EXIT`，原 App 离开涂鸦页时发送） | 无应答，画面未变 |
| `BD 2A`（查询当前表盘 ID） | 主动查询无应答；仅在 `SetClockSelectId` 后由设备推送 |
| 息屏 → 亮屏（`BD 2F 00` → `01`） | 读回 `2f00` → `2f01`，肉眼确认息屏/亮屏；**亮起后仍为自定义图** |
| `0xAF 01`（`SPP_SET_CONNECTED_FLAG`）+ `0x1E`（查询） | 无应答；**随后设备进入息屏状态**（需再发 `screen on` 恢复）。语义未确认，**不再使用** |

**手机原 App 的对照证据（被动日志，`artifacts/evidence/runtime/20261210-132940/app-full.log`）**

- App 连接时回复设备索要的表盘列表：
  `{"ClockList":[1084,1081,1085,1086,1082,992,862,866,900,995,1018,872,996,993],"Command":"Channel/DeviceGetMyClock"}`
  （名称来自服务器 `Channel/MyClockGetList`：`1084 Win00`、`1081 Win95`、`1085 蓝屏DOS`、`1086 Y2K界面`、`1082 互动表情`、`992 云图库`、`862 布谷鸟钟`、`866 时间（虚幻引擎）`、`900 瞌睡猫`、`995 童趣时分`、`1018 像素橙黄`、`872 蒙德里安艺术`、`996 翻页时钟`、`993 荧光绿`；服务器 `Sys/GetConf` 报告 `CurClockId = 996`）。
- App 连接时还发送了 `Device/SetUTC`、`Tomato/ListCount`、`Tomato/SendOneByOne`×2、`TimePlan/ListCount`、`Device/GetFileVersion`、`Device/GetStorageStatus`，以及十余条**仅记录长度**的二进制帧（7/8/9/13/15/16 字节）。
- App **没有**发送 `Channel/SetClockSelectId`、`0x8B`、`Draw/ExitSync` 或 `0x5A`；**设备在 App 连接后自行显示了表盘**。
- MiniToo 在原 App 首页**没有表盘入口**（`DiscoverModel` 的 `MiniTooDiscover` 列表：像素涂鸦、AI、番茄钟、相簿、歌词、闹钟、音乐、白噪音、定时开关、游戏、填色游戏等）。

**结论与后续**

- 触发“回到表盘”的命令在 App 连接流程的二进制帧中，仅凭长度无法还原；需蓝牙 HCI 抓包（或逐条排除法，但已有命令出现副作用，不推荐）。
- 可用表盘 ID 集合来自服务器，离线不可得；`SetClockSelectId` 对真实 ID 无应答，可能需要额外字段或设备内部列表已登记。
- 已知可靠的恢复手段：重新发送 `0x8B` 自定义图；息屏/亮屏不会丢失自定义图。

## 实验 10：绘图板预览态、时钟命令排查与 `Channel/ResetClock`（Mac 独立）

**会话：`artifacts/evidence/runtime/20261210-132940/`（14:00–14:40 区间）；手机 App 保持断开，仅用 Mac SPP。**

### 10.1 Mac 重放原 App 的 `0x8B` 空帧与纯红帧

- 空帧文件与原 App 逐字节一致：`2501006408080000001328b52ffd6000bf4d000008000100fc3f1d0801`（29 字节）；`BD 31` 预启动 → `0x8B` 开始帧 → 单分片，设备 ACK `status=0x55 data=0001`，未请求重传。
- 随后发送 31 字节纯红文件，同样单分片完成、节流 5 ms。
- **用户肉眼确认：屏幕中央出现红色方块，四周带白色角标/边框**——即图片确实被显示，但设备处于原 App 留下的“绘图板预览态”，固件会在画面外围叠加角标/边框。

### 10.2 在预览态下无效的候选命令（均为源码支持、非破坏性）

| 命令 | 设备应答 | 画面 |
| --- | --- | --- |
| `0x45 {00 00 00 00 00 00}`（`SPP_SET_BOX_MODE`，`LIGHT_MODE.CLOCK`） | 无 | 未变 |
| `0x05 {00}`（`SPP_CHANGE_MODE`，BT） | 无 | 未变 |
| `0x1A {}`（`SPP_STOP_SEND_GIF`） | 无 | 未变 |
| `BD 13 01`（GIF 类型） | `BD 55 13 01 05 00` | 未变 |
| `0x27 {02}`（App BR 密码） | `27 55 01 04 08 06 09` | 未变 |
| `0x6E {00}` / `0x6E {01}`（退出 LED 电影） | 无 | 未变 |
| `0x8F {02}`（停止发送图片） | 无 | 未变 |
| `0x3E {}`（重置 I 帧） | 无 | 未变 |
| `0x5A {}`（退出绘图板，**在预览态下重试**） | 无 | 未变 |
| `0x8A {00}` / `0x8A {01}`（电源频道查询/设置） | 无 | 未变 |
| JSON `Channel/GetClockInfo`、`Sys/GetConf`、`Channel/GetOnOffScreen` | 无 | 未变 |
| JSON `Draw/ExitSync {LcdArray:[0]}`、`Photo/Enter` | 无 | 未变 |
| `BD 2B 00`（设备信息同步，9 帧初始化推送） | 正常 | 未变 |

### 10.3 `Channel/ResetClock`：首个对真实表盘 ID 有应答的时钟命令

| 发送 | 设备推送 | 解析 |
| --- | --- | --- |
| `{"Command":"Channel/ResetClock","ClockId":996}`（带完整 base 字段） | `04 BD 55 2A E4 03 00 00` | 表盘 ID = 996 |
| `{"Command":"Channel/ResetClock","ClockId":0}` | `04 BD 55 2A 00 00 00 00` | 表盘 ID = 0 |
| `{"Command":"Channel/SetClockStyle","ClockId":996,"StyleId":0}` | `04 BD 55 2A 00 00 00 00` | **副作用：ID 被置 0** |
| `{"Command":"Channel/ResetClock","ClockId":996}`（**极简，无 Token/UserId/DeviceId**） | `04 BD 55 2A E4 03 00 00` | 996 —— 极简负载即可 |
| `{"Command":"Channel/ResetClock","ClockId":1084}`（极简） | `04 BD 55 2A 3C 04 00 00` | 1084 —— 任意真实 ID 均被接受 |
| `{"Command":"Channel/ResetClock","ClockId":996}`（极简，回收） | `04 BD 55 2A E4 03 00 00` | 996 |

**画面结果（用户观察）：从“静态红方块 + 白色角标”变为“图片不停切换”。** 是否已经回到某个表盘（例如 `996 翻页时钟`）还是落入相册/云图库轮播，**需一张屏幕照片确认**；设备当前表盘 ID 已恢复为 App 原本的 996。

**结论**

- 设备**确实接受并回执**时钟切换命令（`Channel/ResetClock` + `BD 2A` 推送）；之前 `Channel/SetClockSelectId` 对真实 ID 无应答，不代表设备不支持时钟切换。
- 设备当前已能由 Mac 独立修改表盘 ID 并拿到回执；剩下的问题是“显示层是否真的切到表盘”。
- `Channel/SetClockStyle` 会把表盘 ID 置 0，**不要在未回写 ID 的情况下使用**。

### 10.4 HCI 抓包路线在该机型上不可行（已穷尽）

- 已开启 `development_settings_enabled=1`、`bluetooth_btsnoop_enable=1`，并由用户在 UI 手动打开厂商 HCI 开关、重启蓝牙。
- 两次 `adb bugreport`（44 MB / 43 MB）均**不含** `btsnoop_hci.log` 或可用 `cached_hci` 负载；包内只有 16 字节的 `.cfa.curf` 占位文件。
- 厂商日志（`snoop/bluetooth_*.log`）只有 `snoop_logger` 元数据与 L2CAP/RFCOMM 建链信息，无长十六进制负载；且明确记录 `is_oplus_btsnoop_enabled = 0`。
- shell 无权限：`/data/misc/bluetooth/cached_hci/`、`/data/misc/bluetooth/logs/` 均 `Permission denied`；`setprop persist.vendor.bluetooth.btsnooprootpath` 失败（非 root）。
- 因此 **App→设备的二进制 TX 只能靠源码 + ACK/RX 指纹推断**，不再依赖 HCI。

> **后续更新（root 手机）**：换用一台已 root 的手机后，HCI 抓包已打通，App→设备的完整字节已抓到，详见实验 11。以下 10.4 的结论仅适用于那台 ColorOS 非 root 机型。

## 实验 11：HCI 抓包打通 + App 连接序列逐字节还原（root 手机）

**会话：`artifacts/evidence/runtime/20261210-132940/hci/`；机型 PZ261A（Android 16 / SDK 36，`adb root` 可用）。**

### 11.1 打通方式

- `adb root` → `settings put global bluetooth_btsnoop_enable 1` + `setprop persist.bluetooth.btsnoopdefaultmode full`，再 `svc bluetooth disable/enable`。
- 日志路径 `/data/misc/bluetooth/logs/btsnoop_hci.log`（开启 `full` 模式前文件名是 `btsnooz_hci.log`，且停止写入——**必须设 `persist.bluetooth.btsnoopdefaultmode`**）。
- 解析器：`scripts/btsnoop_spp.py`（新增 `--selftest`）。

### 11.2 解析器修的两个真实缺陷

1. **ACL 重组**按 `(direction, handle)` 而非 `(direction, cid)` 分片，并正确处理 PB 标志（`0b10` 首片带 L2CAP 头、`0b01` 续片）。
2. **RFCOMM credit 字节**：Android 栈的 UIH 帧在 P/F=1 时，credit 字节**不计入 length 字段**（例：`0b ff 13 | 03 | 010500bd2f02f30002 | 86`，length=9 指的是 MiniToo 帧本身）。早期实现直接剥掉 payload 首字节，导致后续帧全部失步。
3. **多通道隔离**：一个 `(direction, DLCI)` 一个字节流解析器。DLCI 8 是 **HFP AT 命令通道**（`AT+BRSF=671`、`+CIND:` …），不能与 DLCI 2（SPP）混流。

### 11.3 App 连接序列（逐字节，36 帧，顺序）

| 顺序 | 帧 | 说明 |
| --- | --- | --- |
| 1 | `BD 2F 02` | 屏幕状态查询 |
| 2 | `BD 2B 00` | 设备信息同步 |
| 3 | `0x01` JSON `Device/SetUTC` | 时间 |
| 4 | `BD 32 00` | `SPP_SECOND_SEND_DEVICE_EQUALIZER_CTRL (50)` |
| 5 | `BD 33 00` | `SPP_SECOND_SEND_DEVICE_LIGHT_EFFECT_CTRL (51)` |
| 6 | `BD 26 01` | ext 38 |
| 7 | `BD 27` | ext 39 查询（应答 `27 01`） |
| 8 | `BD 25 00` | ext 37 |
| 9 | `BD 13` | ext 19 查询（应答 `13 01 05 00`） |
| 10 | `BD 18` | ext 24（应答 `18 01`） |
| 11 | `0x15 {}` | SD 卡状态（应答 `00`） |
| 12 | `0x13 {}` | 能量控制（应答 `00`） |
| 13 | `0x18 {1a140c0a0f122304}` | 系统时间 |
| 14 | `0xB0 {}` | 应答 `01 57` |
| 15 | `0x01` JSON `TimePlan/ListCount` | |
| 16 | `0x1F {00}` | 应答 74 字节全 0 |
| 17 | `0x01` JSON `Device/GetFileVersion` | |
| 18 | `0x42 {}` | |
| 19 | `0x01` JSON `Channel/DeviceGetMyClock`（真实 `ClockList`） | |
| 20 | `0xA2 {}` | 应答 `0a0100000032ff550032` |
| 21 | `0x01` JSON `Tomato/ListCount` | |
| 22 | `0x57 {00}` | |
| 23–24 | `0x01` JSON `Tomato/SendOneByOne` ×2，中间夹 `0x20 {ff}` | |
| 25 | `0x46 {}` | |
| 26 | `0x26 {ff}` | |
| 27 | `0x27 {02}` | App BR 密码（应答 `01 04 08 06 09`） |
| 28 | `0x5F {08 02}` | |
| 29 | `0x5D {ea07 0c0a 0e00 2808 …}` | 长配置块 |
| 30 | `BD 2F 02` | 再次查询屏幕状态 |
| 31 | `0x97 {00}` | |
| 32 | `0x36 {}` | 应答 `e33b0500` |
| 33 | `0x37 {00}` | 应答 `01e33b0500` |
| 34 | `0x37 {01 01 d83b0500}` | |
| 35 | `0x9B {01 4e6f62 02 1d844500}` | |
| （后续） | `0x9F {}` → `BD 31` → `0x8B` 开始帧 + 19 个分片 | 图片传输（单独复现） |

**Mac 逐字节重放结果**：重放上述 36 帧（不含 `0x8B` 图片传输），设备返回 22 帧，应答内容与 App 会话一致（包括 `Channel/SetBrightness {Brightness:54}`、`Sys/DevUpdateConf`、`Channel/DeviceGetMyClock` 索要列表等）。

### 11.4 App 的 `0x8B` 文件头实测（编辑器之外的路径）

`DesignModel.playToDevice`（云相册预览）发出的文件头为：

```text
25 | 3a | 00 64 | 04 | 04 | 00 00 12 47 | 28 b5 2f fd ...
```

即 `validCnt=0x3a`、`speed=100`、`rowCnt=4`、`colCnt=4`、`zstdLen=0x1247=4679`（总长 4689 = 10 + 4679），Zstandard magic 正常。

**注意**：像素涂鸦编辑器路径用的是 `rowCnt=8, colCnt=8`（128×128 / 16×16 分块），与我们的 `build_0x8b_display_file()` 一致；`4/4` 属于另一条内容路径。

### 11.5 `0xAF 01` 再次被排除

App 连接日志里有 `regionId 86 flag 87`，但**从未出现 `setConnectedFlag`**（`PostRegionId` 未返回 0），且本次 HCI 抓包的 36 帧连接序列中**没有 `0xAF`**，确认它不是连接命令。

## 实验 12：三种显示状态与各自的恢复方式（Mac 独立）

**会话：`artifacts/evidence/runtime/20261210-132940/`（16:00–16:40）；手机蓝牙关闭，仅 Mac SPP。**

### 12.1 状态盘点

| 状态 | 现象 | 进入方式 | 恢复方式 |
| --- | --- | --- | --- |
| 表盘 | 正常时钟 | `Channel/SetClockSelectId {ClockId:<真实ID>}` | — |
| 图库 / 无信号 | 静态“电视机无信号”占位图 | `Channel/SetConfig` 带 `GalleryShowTimeFlag:1`（配 `GalleryTime`、`SingleGalleyTime`） | **`Channel/SetClockSelectId {ClockId:<真实ID>}`**（996 / 1084 / 993 均肉眼确认） |
| 图片轮播（相册） | 多张图片不停切换、无时间 | 原 App 相册/云相册播放 | 重放 App 的 36 帧连接序列（`minitoo.py restore-clock`，实测有效） |

### 12.2 关键结论

- **`Channel/SetClockSelectId` 是切显示的命令**；`Channel/ResetClock` 只改内部 ID（设备回执 `04 BD 55 2A <id>`）**不切显示**——两者是不同语义，之前的“`SetClockSelectId` 不可用”结论是错的（当时设备未登记表盘列表，对真实 ID 无应答）。
- **`SetClockSelectId` 的前置条件**：设备必须先知道表盘列表。设备在 `BD 2B 00` 同步时会推送 `Channel/DeviceGetMyClock {StartNum:1,EndNum:100}`，需要回复 `{"Command":"Channel/DeviceGetMyClock","ClockList":[...]}`。`minitoo.py clock-show <id>` 已封装“同步 → 回复列表 → 选表盘”。
- **单帧扫描（36 帧逐条单发）全部无效**：从“图库/无信号”态出发，没有任意单帧能回到表盘。
- **完整 36 帧重放对“图库/无信号”态无效**，但对“图片轮播”态有效——两种状态需要不同恢复路径。
- **`Channel/SetConfig` 的 `GalleryShowTimeFlag:-1`（App 取值）单独发不会回表盘**。
- **没有可编程的显示状态探针**：18 个探针（`BD 2F`、`BD 13`、`BD 18`、`BD 27`、`0xA2` 场景、`0x13`、`0x15`、`0xB0`、`0x1F`、`0x31`、`0x0B`、`0x36`、`0x37`、`0x42`、`0x46`、`0x57`、`0x97`）在“表盘态”与“图库/无信号态”下应答完全一致，显示状态只能靠肉眼确认。

### 12.3 复现脚本（均由用户执行并肉眼观察）

- `scripts/scan_single_frames.py`：逐帧单发扫描（可 `--only`、`--settle`、`--wait`、`--no-restore`）。
- `scripts/scan_clock_restore.py`：候选命令扫描（6 条）。
- `scripts/confirm_clock_restore.py`：确认扫描（`SetClockSelectId` ×3 + `ResetClock` 对照）。

### 12.4 最小恢复配方（相册轮播态）

**`0x9F`（`SPP_HOT_PAUSE_FILE_SEND`）+ `Channel/SetClockSelectId {ClockId:<真实ID>}`** —— 实测立即把设备从“图片轮播”切回表盘（`scripts/scan_cycling_combos.py` TEST 01，肉眼确认）。

- 单独发 `Channel/SetClockSelectId` 对轮播态**无效**（已实测）。
- 单独发 `0x9F` 也**无效**（`scripts/verify_minimal_recipe.py --test pause` 实测）——**两步缺一不可**。
- 图库 / 无信号态只需 `Channel/SetClockSelectId`（无需 `0x9F`）。
- 兜底：重放 App 的 36 帧连接序列（`minitoo.py restore-clock --full`），对轮播态有效、对图库/无信号态无效。

封装命令：

```bash
python3 scripts/minitoo.py restore-clock                 # 最小配方：0x9F → 同步 → 回复表盘列表 → SetClockSelectId 996
python3 scripts/minitoo.py restore-clock --clock-id 1084 # 换成 Win00
python3 scripts/minitoo.py restore-clock --no-pause      # 图库/无信号态（跳过 0x9F）
python3 scripts/minitoo.py restore-clock --full          # 36 帧连接序列兜底
python3 scripts/minitoo.py clock-show 996                # 只切表盘（不先发 0x9F）
```

### 12.5 最小配方逐步验证（用户执行 + 肉眼观察）

`scripts/verify_minimal_recipe.py`（会先强杀 App 并关闭手机蓝牙，再只发测试命令）：

| 轮次 | 命令 | 结果 |
| --- | --- | --- |
| 1 | `--test select`（仅 `Channel/SetClockSelectId {ClockId:996}`） | **无效**，仍为图片轮播 |
| 2 | `--test pause`（仅 `0x9F`） | **无效**，仍为图片轮播 |
| 3 | `--test combo`（`0x9F` + `Channel/SetClockSelectId {ClockId:996}`） | **生效**，立即回到翻页时钟 |

**结论：从相册轮播态回到表盘，最小配方 = `0x9F` + `Channel/SetClockSelectId`，两步缺一不可。**

## 实验 13：屏幕方向/镜像 与 真实 GIF 动画（Mac 独立）

**会话：`artifacts/evidence/runtime/20261210-132940/next-batch.log`；脚本 `scripts/scan_next_batch.py`。**

### 13.1 屏幕方向 / 镜像：不支持

| 命令 | 设备应答 | 画面 |
| --- | --- | --- |
| `BD 23 FF` / `BD 24 FF`（查询） | 无应答 | — |
| `BD 23 01` / `02` / `03` / `00` | 无应答 | **始终是翻页时钟，无任何旋转** |
| `BD 24 01` / `00` | 无应答 | **无任何镜像** |

**结论：MiniToo 不响应 `SPP_SECOND_SET_SCREEN_DIR_CFG (35)` / `SPP_SECOND_SET_SCREEN_MIRROR_CFG (36)`，方向与镜像在本机型上不可用**（与 `Sys/DevUpdateConf` 推送里始终缺少 `GyrateAngle` / `MirrorFlag` 一致）。

### 13.2 真实 GIF 动画：实机验证通过

- 输入：`artifacts/test-media/test.gif`（ffmpeg `testsrc2`，160×120，10 fps，1 s）。
- 解码：10 帧 × 49152 字节（128×128 RGB888），`--speed auto` 探测到 100 ms/帧。
- 显示文件：63365 字节，头部 `25 0a 0064 08 08 0000f77b`（`validCnt=10`、`speed=100`、`rowCnt=8`、`colCnt=8`、`zstdLen=63355`）。
- 传输：`BD 31` 预启动 → `0x8B` 开始帧 → **248 个分片**，设备节流提示 5 ms，**无重传请求**。
- **肉眼确认：动画正常播放**（先出现漏斗状画面，随后是彩色动效画面）。

**结论：`send-anim` 的本地 GIF/视频 → 多帧 `0x8B` 链路实机验证通过。**

## 实验 14：系统配置写入 `Sys/SetConf`（Mac 独立 + 可编程回读）

**会话：`artifacts/evidence/runtime/20261210-132940/sys-config.log`；脚本 `scripts/test_sys_config.py`、`minitoo.py sys-conf`。**

### 14.1 回读通道

`BD 2B 00` 同步后设备推送 `Sys/DevUpdateConf`，可回读 10 个字段：
`Time24Flag`、`TemperatureMode`、`DateFormat`、`NotificationSound`、`OnOffVolume`、`BluetoothAutoConnect`、`AutoPowerOff`、`LTime`（= `LockScreenTime`）、`SProt`（= `ScreenProtection`）、`Language`。
MiniToo **不推送** `GyrateAngle` / `MirrorFlag`（与实验 13 的“方向/镜像不支持”一致）。

### 14.2 写入语义：**整份覆盖，缺省字段写 0**

| 测试 | 发送 | 结果 |
| --- | --- | --- |
| A | 完整已知配置（10 字段）+ `TemperatureMode=1` | 只有 `TemperatureMode` 0→1，**无连带变化** |
| B | 单字段 `{"Command":"Sys/SetConf","TemperatureMode":0}` | **其余字段全部被清零**：`Time24Flag` 1→0、`OnOffVolume` 1→0、`BluetoothAutoConnect` 1→0、`LTime` 600→0、`Language` 1→0 |
| 还原 | 完整已知配置 | 10 个可回读字段与基线完全一致 |

**结论：`Sys/SetConf` 是 FULL REPLACE —— 任何未携带的字段都会被写成 0。**
安全写法：**先 `BD 2B 00` 读回 + 用完整配置缓存做基线，merge 后整份写入，再回读 diff**。

### 14.3 副作用与修复

- 回读只能看到 10 个字段；`SoundEffectMode`、`WhiteBalanceR/G/B`、`ShowGrid1632`、`TimeZoneName/Value`、`DeviceAutoUpdate`、`Longitude/Latitude`、`LcdImageArray`、`StartupFileId`、`DisableMic` 等**不可回读字段在测试 B 中也被清零**。
- 修复：从 App 日志里的服务器 `Sys/GetConf` 结果取出 36 字段完整配置（去掉 `CurClockId` / `TimeZoneInfo` / `StartUpClockId` / `StartUpClockOnOff` 这类属于 `Channel/SetConfig` 的字段），整份写回设备（32 字段），随后回读 10 项与基线一致。
- 完整配置缓存已固化为 `scripts/device_sys_conf.json`（无凭据）。

### 14.4 封装命令

```bash
python3 scripts/minitoo.py sys-conf                                   # 读回 + 打印完整配置缓存
python3 scripts/minitoo.py sys-conf --set TemperatureMode=1           # 读回 → merge → 整份写入 → 回读 diff → 更新缓存
python3 scripts/minitoo.py sys-conf --set Time24Flag=0 --set Language=1
python3 scripts/minitoo.py sys-conf --no-write --set SoundEffectMode=1  # 只看将要写什么
```

## 实验 15：`0x8B` 重传路径（主动故障注入，Mac 独立）

**会话：`artifacts/evidence/runtime/20261210-132940/retransmit-test.log`；脚本 `scripts/test_0x8b_retransmit.py`。**

此前重传路径从未被设备触发。脚本用 49172 字节不可压缩噪声帧（193 个分片）主动注入故障：

| 故障 | 设备行为 | 写入数 |
| --- | --- | --- |
| 跳过 chunk 50 | **请求重传 chunk 50**（`data[0]=0x01` + u16LE index），补发后完成 | 193 |
| 篡改 chunk 50 数据（全 0） | **不请求重传** —— 设备不校验分片内容 | 193 |
| chunk 50 延后到最后发送 | **请求重传 chunk 50 两次** | 194 |
| 0 ms 无节流突发发送 | **不请求重传** —— 设备可承受 | 193 |

**结论：**
- **重传路径实机验证通过**：设备按**分片序号连续性**检测丢片/乱序，请求帧为 `04 8B 55 01 <index:u16LE>`。
- 设备**不校验分片数据内容**（篡改后无重传请求，推测在 zstd 解码阶段静默失败）。
- 设备**不需要**客户端节流（0 ms 突发也未触发重传）；`BD 13` 的 5 ms 只是建议值。
- 客户端实现：收到重传请求后把该 index **插到队首**立即补发（比追加到队尾少一次重复请求）。

## 实验 16：歌词模式 `Lyric/*`（Mac 独立 + 肉眼）

**会话：`artifacts/evidence/runtime/20261210-132940/lyric-test.log`；脚本 `scripts/test_lyric.py`。**

### 16.1 协议侧

| 命令 | 结果 |
| --- | --- |
| `Lyric/GetConfig` | **设备应答**：`{"Command":"Lyric/GetConfig","Background":0,"TextEffect":0}` |
| `Lyric/Enter` | 无 JSON 应答，但**画面进入歌词模式** |
| `Lyric/SetConfig {Background, TextEffect}` | 无 JSON 应答，**画面背景变化** |

字段只有两个：`Background`（int）、`TextEffect`（int）。App 侧 `LyricBackgroundAdapter` 有约 21 个背景贴图（`lyric_background_1..21`）。

### 16.2 肉眼结果

| 步骤 | 结果 |
| --- | --- |
| `Lyric/Enter` | 进入歌词模式（显示歌词背景） |
| `Background` = 0 / 1 / 2 / 3 / 15 | **背景均变化**，都是歌词背景 |
| `Background` = 20 | **变成图片轮播**（相册/图片循环播放） |
| `TextEffect` = 0 / 1 / 2 | **无可见变化**——屏幕上根本没有歌词文字 |
| 收尾 | 正常回到翻页时钟 996 |

### 16.3 结论

- **歌词背景切换可用**：`Lyric/Enter` + `Lyric/SetConfig{Background}` 实机验证通过（含肉眼）。
- **`TextEffect` 无法验证**：App 的歌词 Fragment 不发送任何歌词文本；文本来源不在 `Lyric/*` 通道内，推测来自设备端正在播放的音乐（SD 卡 / 蓝牙音频），属于声音相关范畴，按约定暂缓。
- **新发现——`Background=20` 会把设备切到图片轮播态**：这是目前**唯一已知的、可由脚本确定性地进入“图片轮播”态**的方法（此前只能靠 App 手动触发）。可用于复现轮播态、验证 `0x9F` + `SetClockSelectId` 恢复配方。
- 待办：扫描 `Background` 全取值区间，绘制“歌词背景 / 图片轮播”映射表。

## 实验 17：文字通道排查（Mac 独立 + 肉眼）

**会话：`artifacts/evidence/runtime/20261210-132940/text-channels.log`；脚本 `scripts/test_text_channels.py`。**

### 17.1 背景：歌词文字不在 App 侧

全 APK 搜索**没有任何歌词文本解析或推送**（无 `.lrc`、无歌词行解析、无 `Lyric/Send*`）。
`Lyric/*` 只有 `Background` + `TextEffect` 两个字段；App 的歌词页只是「背景 + 文字效果」设置页。
→ **设备歌词模式的文字来源在设备端自身**（音乐播放时解析），不播放音乐就没有文字。

### 17.2 弹幕 / 语音文字通道：MiniToo 不渲染

| 命令 | 字段 | 肉眼结果 |
| --- | --- | --- |
| `Danmaku/SendBlueText` | `Text`、`TextColor` | **无任何文字**（表盘不变） |
| `Danmaku/SetBlueConfig` | `Background`、`Color`、`Speed`、`TextSize` | 无可见变化 |
| `Danmaku/SendFace` | `Index` | 无可见变化 |
| `Voice/SendText` | `Text`、`TextColor`、`Speed`、`Background`、`NickName` | 无可见变化 |
| `Danmaku/GetBlueConfig` / `Danmaku/GetConfig` | — | **设备无应答**（无回读） |

只有 `Lyric/Enter` 会切到歌词背景（与实验 16 一致），其余全部无效果。

### 17.3 LED 文字子系统（`0x86` / `0x87`）：同样不渲染

源码 `CmdManager` 里另有一套文字渲染命令，尚未验证：

| 命令 | payload | 含义 |
| --- | --- | --- |
| `0x86 SPP_SEND_LED_WORD_CMD` | `[1, 字符数, UTF-16LE 字节]` | 发送文字（`B1(String)`） |
| `0x86` | `[0, value]` | 文字模式（`C1(int)`） |
| `0x87 SPP_LIEGHT_PHONE_GIF32_WORD_ATTR` | `[2, effect]` | 文字效果 |
| `0x87` | `[3, a, b, c, d]` | 文字边框 |
| `0x87` | `[4, size]` | 文字字号 |
| `0x87` | `[5, r, g, b]` | 文字颜色 |

脚本：`scripts/test_led_word.py`（编码已核对：`HELLO` → `01 05 4800 4500 4c00 4c00 4f00`；`歌词` → `01 02 4c6b cd8b`）。

**实测结果（肉眼）：`0x86` 文字、`0x87` 字号/颜色/效果、`0x86 [0,1]` 模式、`Led/SetText` 全部无任何文字**；
只有 `Lyric/Enter` 会切到歌词背景。→ **MiniToo 不支持任何文字通道**（这些命令面向 32/64 点阵机型）。

### 17.5 结论与替代方案

**MiniToo 上显示文字的唯一可行路径 = 把文字渲染成 128×128 帧，走已验证的 `0x8B` 动画通道。**
已实现：

- `scripts/text_render.swift` → `scripts/bin/text_render`：CoreGraphics + CoreText 文字渲染（无第三方依赖；
  AppKit 版本在 CLI 下会卡住等 window server，故改用 CoreText）。支持自动换行、水平/垂直居中、
  字号/前景色/背景色/字体。**方向已自检**：`T` 宽横在顶、`L` 竖笔在左 → 未上下翻转、未左右镜像。
- `scripts/lyric_show.py`：把文本行或 `.lrc` 文件渲染成帧并按时间轴重复，生成 `0x8B` 显示文件下发。

```bash
python3 scripts/lyric_show.py --lines "第一句歌词|第二句歌词|Hello World"
python3 scripts/lyric_show.py --lrc song.lrc --speed 500
python3 scripts/lyric_show.py --lines "HELLO" --size 28 --color FF0000 --no-restore
python3 scripts/lyric_show.py --lines "测试" --dry-run   # 只渲染不下发
```

离线自检：`--lines` 3 行 → 6 帧 / 500 ms / 2921 字节，头部 `25 06 01f4 08 08`；
`--lrc` 3 行（0 / 2.5 / 5.0 s）→ 16 帧 / 500 ms / 3328 字节，头部 `25 10 01f4 08 08`。

**实机结果（肉眼确认）：三句歌词依次显示，中文正常（无乱码/方块），文字居中、未超出屏幕，结束后正常回到表盘。**
→ **文字显示能力已打通**（渲染帧 + `0x8B`）。

> 注意：这是「把文字画成像素」的实现，**不是设备原生的歌词渲染**。设备原生歌词模式的文字来源仍在排查（实验 18）。

### 17.4 设备音乐源现状

| 探测 | 结果 |
| --- | --- |
| `0x15 SPP_SEND_SD_TF_STATUS` | ACK `04 15 55 00 74` |
| `0x07 SPP_GET_SD_MUSIC_LIST` | 设备立即回 `0x14 SPP_SEND_SD_LIST_OVER`（**空列表**） |
| `0x7D SPP_GET_SD_MUSIC_LIST_TOTAL_NUM` | 无应答 |
| `0xB4 SPP_GET_SD_MUSIC_INFO` | ACK，数据 `00 00 00 00 00 00 00 08 00` |

→ **设备没有可用的本地音乐**，设备端歌词解析需要先有音乐源（SD 卡或 A2DP 推流）。

## 实验 18：设备原生歌词通道 = AVRCP（不是 SPP）

**会话：`artifacts/evidence/runtime/20261210-132940/hci/lyric-qq.log`、`lyric-qq2.log`；解析 `scripts/btsnoop_spp.py`。**

### 18.1 现象

- 设备处于歌词模式（`Lyric/Enter`）并播放音乐时：
  - **酷我音乐**：屏幕只显示歌名（“罗刹海市”），无歌词。
  - **QQ 音乐**：屏幕正常滚动显示歌词（“海阔天空”）。
- SPP（RFCOMM）通道在播放期间**只有标准命令**（连接序列 + `Lyric/*`），**没有任何歌词文本**。

### 18.2 歌词走 L2CAP / AVRCP

SDP 响应显示设备广播：`0x1101` SPP、`0x110B` Audio Sink、`0x110D` AVDTP、`0x110E` AVRCP、
`0x110C` AVRCP Target、`0x110F` AVRCP Controller、`0x111E` HFP。

歌词流量在 **L2CAP 通道 cid 214（手机→设备）/ cid 69（设备→手机）**，不在 RFCOMM 上。
**设备是 AVRCP Controller（主动请求方），手机是 Target（应答方）。**

帧结构（逐字节实测）：

```
外层 4 字节:  [TL|PT] 11 0e <type>          # TL|PT: 请求 PT=0、应答 PT=2；type 观测值 00/01/03/0c/0f
内层 AVRCP:   48 00 00 19 58                # subunit=Panel(0x48), opcode=VENDOR_DEPENDENT(0x00), company=0x001958 (Bluetooth SIG)
             <PDU ID:1> <保留:1> <参数长度:2 BE> <参数>
```

- 设备请求：PDU `0x31`，参数 = 属性 ID 列表（观测到 `0x00000001`、`0x00000002`、`0x00000008`）。
- 手机应答：PDU `0x20`（GetElementAttributes），参数 = `<属性个数:1>` + 若干条目，
  每条 = `<属性 ID:4 BE> <字符集:2 BE> <长度:2 BE> <值>`，字符集 `0x006A` = UTF-8。

### 18.3 关键发现：歌词行藏在 Title 属性里

实测应答（每行歌词一个独立应答包）：

| 属性 ID | 含义 | 实测值 |
| --- | --- | --- |
| 1 | Title | **当前歌词行**：`雾里分不清影踪` / `天空海阔你与我` / `寒夜里看雪飘过` … |
| 2 | Artist | 真实歌名+歌手：`海阔天空-BEYOND` |
| 3 | Album | `乐与怒` |
| 4 / 5 | Track / TotalTracks | `9` / `36` |
| 6 | Genre | `Unavailable` |
| 7 | PlayingTime | `324825`（毫秒） |

**结论：手机音乐 App 把「当前歌词行」塞进 AVRCP 的 Title 属性，把真实歌名塞进 Artist 属性，设备据此显示歌词。**
酷我音乐只提供真实歌名（Title = 歌名），所以设备只显示歌名；QQ 音乐提供逐行歌词，所以显示歌词。
**Divoom App 完全不参与歌词传输**（与实验 17.1「APK 内无任何歌词解析」一致）。

### 18.4 意义与后续

- 设备原生歌词渲染 = **AVRCP Target 侧应答**（属性 1 = 歌词行）。
- 我们当前的实现是「渲染成 128×128 帧 + `0x8B`」，功能上等价但不经过设备原生歌词渲染。
- 若要实现原生歌词，需要在 Mac 侧作为 **AVRCP Target** 接入（打开 L2CAP PSM 0x0017，响应设备的属性请求），
  按上表结构回填属性 1/2 即可。待办见 `TODO.md` A1。

### 18.5 Mac 侧原生歌词注入尝试（未成功）

工具：`scripts/avrcp_target.swift` → `scripts/bin/avrcp_target`（IOBluetooth L2CAP 桥，
支持 `--psm` 监听入站 / `--connect` 主动打开；`scripts/test_avrcp.py` 驱动）。

| 尝试 | 结果 |
| --- | --- |
| 监听入站 L2CAP PSM `0x0017`（设备作 Controller 主动连） | 设备在歌词模式下 **25 秒内未发起 AVRCP 连接** |
| Mac 主动打开 L2CAP PSM `0x0017`（先建立 SPP 再开） | `openL2CAPChannelSync` 失败，`IOReturn=0xE00002BC`（通用错误） |
| 对照：主动打开 PSM `0x1001` / `0x0003` | **同样** `0xE00002BC` → 失败与 PSM 无关，是该 API 在此场景下不可用 |

**结论：**
- macOS 的 IOBluetooth 允许**注册**入站 L2CAP（`LISTENING psm=0x17` 成功），但设备只在**有 A2DP 音频会话**时才主动建立 AVRCP 链路
  （抓包中 AVRCP 与 A2DP 同时存在）；纯 SPP + 歌词模式下设备不会连过来。
- Mac 主动打开 L2CAP 在本场景一律失败（含已知可用的 RFCOMM PSM `0x0003`），暂未找到原因。
- 因此**设备原生歌词注入在 Mac 侧不可行**；`scripts/lyric_show.py`（渲染帧 + `0x8B`）仍是不依赖手机的回退方案。

### 18.6 原生歌词注入（✅ 成功，手机侧）

**思路**：设备从 AVRCP 的 **Title 属性**取「当前歌词行」（18.3）。那么**伪造音频文件的 Title 标签**就能直接驱动设备原生歌词渲染，
全程不需要 Divoom App 参与歌词传输。

**做法**

1. 生成**数字静音** m4a（不出声），标签即歌词：

   ```bash
   ffmpeg -f lavfi -i anullsrc=r=44100:cl=stereo -t 12 \
     -metadata title="测试歌词第1行" -metadata artist="测试歌名-BEYOND" -c:a aac line1.m4a
   ```

2. `adb push` 到手机 `/sdcard/Music/lyric-test/`；MediaStore 自动索引
   （实测 `content://media/external/audio/media` 中 `_id=124/125/126`，`title`/`artist` 均正确）
3. **设备同一时间只接受一路连接**：先 `scripts/bin/bt_disconnect MiniToo` 让 Mac 断开，
   再由手机连接（实测由 Divoom App 拉起，A2DP `STATE_CONNECTED`）
4. 手机用 **QQ 音乐**播放该文件

**结果（用户肉眼确认）**

- 设备**显示文字**，切换到下一个文件时**文字随之变化**
- 与 18.3 的属性映射一致：Title = 歌词行，Artist = 歌名

**结论**

- 设备原生歌词渲染**可被任意文本驱动**：每行歌词只需几十字节的 AVRCP 属性，
  远小于 `0x8B` 画整帧（单帧 Zstd 约 1.6 KB～数十 KB）
- 歌词**模式**仍由 `Lyric/Enter` / App 打开；歌词**文本**完全由 AVRCP 元数据决定

**限制**

- **必须用手机**（AVRCP Target）。macOS 不作为 AVRCP Target 应答该设备：
  Mac 侧用 Music.app 播放伪造文件、以及 Mac 版 QQ 音乐放歌，设备都**只有背景、没有文字**
- 依赖音乐 App 读取并上报文件标签（QQ 音乐实测可用）
- Mac 与手机需交接连接（`scripts/bin/bt_disconnect`）

### 18.7 原生歌词播放器（✅ 顺序播放列表验证通过）

`scripts/lyric_native.py`：把歌词时间轴转成「**每行一个静音文件，文件时长 = 该行显示时长**」的播放列表，
利用“切歌即换行”避开“无法脚本化切歌”的限制（实测 QQ 音乐播放中会忽略新的 `VIEW` intent）。

流程：

1. 生成：`ffmpeg -f lavfi -i anullsrc -t <行时长> -metadata title=<歌词行> -metadata artist=<歌名> -c:a aac NNN.m4a`
2. 推送：`adb push` 到 `/sdcard/Music/lyric-run/`，并逐个调 MediaProvider `scan_file` 索引（`_data` 实际为 `/storage/emulated/0/...`）
3. 播放：手机 QQ 音乐按**文件名顺序**播放整个文件夹

用法：

```bash
python3 scripts/lyric_native.py --lrc song.lrc --song "海阔天空" --artist BEYOND
python3 scripts/lyric_native.py --lines "第一句|第二句|第三句" --interval 3
```

**结果（用户肉眼确认）**：手机本地 7 首歌顺序播放，**歌词正常显示**（含本脚本生成的 4 行测试歌词）。

**结论**：原生歌词方案已闭环——一条命令即可让设备用**自己的歌词引擎**显示任意歌词，
无需 `0x8B` 画帧，也不依赖 Divoom App。

**注意事项**

- 播放顺序依赖播放器排序：MediaStore 的 `_id` 顺序与文件名**不一致**（实测 `004` 的 id 最小），需按名称排序
- 换行时机 = 切歌时机；切歌空档未精确测量
- 设备需处于歌词模式（`Lyric/Enter` / App）；**Mac 侧不可用**（macOS 不作 AVRCP Target）
- 不依赖手机的回退仍是 `scripts/lyric_show.py`（渲染帧 + `0x8B`）

### 19. A2 灯光 / 氛围灯扫描（❌ 全部无应答、无可见变化）

脚本：`scripts/scan_lighting.py --take-over`（11 步，全部有 App 源码依据；字段名取自
`WifiChannelSetAmbientLightRequest` / `WifiChannelSetRGBInfoRequest` / `SysSetLightFrontRequest` / `SysSetLightBackRequest`，
`0x45` 模式值取自 `SppProc$LIGHT_MODE`）。

| # | 命令 | 负载 | 设备应答 | 肉眼 |
| --- | --- | --- | --- | --- |
| 1 | `Channel/SetAmbientLight` | `Brightness:100`, `Color:#FF0000`, `ColorCycle:0`, `EqOnOff:0`, `SelectEffect:0` | 无 | 无变化 |
| 2 | `Channel/SetRGBInfo` | `OnOff:1`, `Brightness:100`, `Color:#00FF00`, `ColorCycle:0`, `KeyOnOff:0`, `SelectLightIndex:0` | 无 | 无变化 |
| 3 | `Sys/SetLightFront` | `Brightness:100` | 无 | 无变化 |
| 4 | `Sys/SetLightBack` | `Brightness:100` | 无 | 无变化 |
| 5 | `0x24 SPP_SYSTEM_TRY_COLOR` | `[255,0,0]` | 无 | 无变化 |
| 6 | `0x24 SPP_SYSTEM_TRY_COLOR` | `[0,0,255]` | 无 | 无变化 |
| 7 | `0x45 SPP_SET_BOX_MODE` | `COLOR_LIGHT(2)` + `[255,0,0,100,0]` | 无 | 无变化 |
| 8 | `0x45` | `SPECIAL_LIGHT(3)` + `[0]` | 无 | 无变化 |
| 9 | `0x45` | `TEMPRETURE(1)` + 5×0 | 无 | 无变化 |
| 10 | `0x45` | `SOUND_LIGHT(4)` + 5×0 | 无 | 无变化 |
| 11 | `0x45` | `MUSIC(6)` + 5×0 | 无 | 无变化 |

**结论**

- MiniToo **没有氛围灯 / 灯光硬件**：写入与回读（`Channel/GetAmbientLight`、`Channel/GetRGBInfo`、`0x46`）全部无应答，
  与 `Sys/DevUpdateConf` 不含任何灯光字段一致。
- `0x45 SPP_SET_BOX_MODE` 的五个灯光模式在 MiniToo 上均无效（只有 `CLOCK(0)` 语义与现有恢复配方重合）。
- `0x44 SPP_SET_BOX_COLOR` / `0x49 SPP_SET_MUL_BOX_COLOR` 需要 PixelBean 编码且属于灯光矩阵类设备，未测。
- `Sys/SetLightColor` 在 App 中只有命令常量、**无请求类**（实际未使用）；`Sys/SetLogo` 是开机画面/音乐（`StartupFileId`/`StartupMusicId`），不属于灯光，未测。
- 扫描结束后 `restore-clock` 成功把设备从**歌词背景页**拉回**翻页时钟**（顺带再次验证恢复配方）。

### 20. A3 文字 / 滚动字幕扫描（❌ 无直接文字通道；`Sys/SetPixelStyle` 有可见效果）

脚本：`scripts/scan_text.py --take-over`（10 步）。**全部 10 步无任何协议应答**（日志 `text-scan.log`）。

| # | 命令 | 肉眼 |
| --- | --- | --- |
| 1 | `Sys/GetPixelStyleList` | 无变化 |
| 2 | `Channel/GetOnOff` | 无变化 |
| 3 | `Channel/GetNightView` | 无变化 |
| 4 | `Sys/SetPixelStyle {StyleId:1, StylePixelImageId:""}` | **短暂显示设备已保存的图片，随后立即退回翻页时钟** |
| 5 | `Sys/SetPixelStyle {StyleId:2, StylePixelImageId:""}` | 同上 |
| 6 | `Sys/SetText {StartupText:"测试文字"}` | 无变化 |
| 7 | `Sys/SetTextDirection {TextDirection:1}` | 无变化 |
| 8–10 | `0x35 SPP_SCROLL [0, mode, speed_lo, speed_hi]`（mode 1/0/2） | 无变化 |

**结论**

- MiniToo 仍**没有任何可直接下发文字的通道**（与实验 17.2 / 17.3 一致）。文字只有两条路：
  渲染成帧走 `0x8B`（`scripts/lyric_show.py`），或走 AVRCP 原生歌词（实验 18.6 / 18.7）。
- `Sys/SetPixelStyle`（属 `HttpCommand.ServerAndBlueCommand`，**设备绑定**，App 在用）**有可见效果**：
  设备短暂显示其已保存的样式图片后恢复。传空 `StylePixelImageId` 无法指定图片；
  样式列表在服务器侧（`Sys/GetPixelStyleList` 非设备绑定），设备不回读，故无法枚举可用图片 id。
- `Channel/GetOnOff` / `Channel/GetNightView` 无应答 → **仍无可编程的显示状态回读**（与实验 18 之前的结论一致）。
- `0x35` 的另一条路径（携带 PixelBean 像素内容）需要 `p027c4/h.java` 编码器，未测。

### 21. 只读探针（❌ 全部无应答）

脚本：`scripts/probe_readonly.py`（13 步，全部为 `get*` 类命令）：

`0x8E`（index 0 / 1）、`BD 15`（用户自定义时间）、`BD 28`（解码文件信息）、`BD 29`（普通文件信息）、
`BD 2D`（字体信息）、`BD 30`（ZSTD 解码文件信息）、`BD 37` / `BD 38`（EZIP）、`BD 3A`（JPEG 像素文件信息）、
`0x97 [0]`（文件版本）、`0x9B`（App 原样负载的热文件列表）、`Device/GetFileVersion` → **全部无应答**。

**结论**

- A4 的只读回读路径（用户自定义信息、文件 / 字体 / 解码文件信息）**不可用**；
  设备只在 `BD 2B 00` 同步时主动推送数据（实验 12）。
- 因此 A4 的写入侧（`0x8C` / `0x8D` / `BD 11/12/14/16/17` / `0xB1`）**没有回读可校验**，格式未知，暂缓。

### 22. B2 番茄钟（✅ 功能打通；⚠️ 进入后无法用协议退出）

脚本：`scripts/test_tomato.py --take-over`（两轮）、`scripts/tomato_exit.py`（20 种退出尝试）。

**读取侧**

- 同步（`BD 2B 00`）时设备主动推送 `Tomato/GetList {FinishFlag:0}` —— 设备向客户端**索要**番茄钟列表。
- `Tomato/GetFocusList {TomatoId:0}` 无应答。

**写入侧（字段取自 App 请求类与实际抓到的连接序列）**

- `Tomato/ListCount {ListCount:N}` + N × `Tomato/SendOneByOne`
  （`TomatoId` / `TomatoName` / `WorkTime` / `ShortRestTime` / `LongRestTime` / `TimeCyclerType` /
  `SoundOnOff` / `SoundVolume` / `ImageFileId` / `FinishFlag` …）—— 无 ACK。
- **`Tomato/Start {TomatoId}`（`TomatoModel.p(int)`）是进入番茄钟的开关**：设备推送 `04 BD 55 2A 02000000`
  （内部表盘 ID = **2**）并进入番茄钟界面。**只写列表不 `Start`，屏幕毫无变化**（第一轮实测）。
- `Tomato/FocusAction {TomatoId, StartTime, EndTime, FocusTime}` → **开始倒计时**
  （实测 1 分钟 = 我们写的 `WorkTime:1`，证明列表写入确实生效）。
- `Tomato/FocusDone {TomatoId, StartTime}` → 退出倒计时，回到番茄钟主页（显示恢复后第一条的 `25:00` + 「开始」）。

**⚠️ 已知限制：进入番茄钟后无法用协议退回表盘**

`Tomato/Start` 把设备切到内置表盘 ID 2，此后以下 **20 种尝试全部无效**（均无 `BD 2A` 推送）：

| 类别 | 尝试 |
| --- | --- |
| 番茄钟域 | `Tomato/Delete`、`Tomato/FocusDone`、`Tomato/Start {TomatoId:0}`（仍推回 ID 2）、`Tomato/Listen {StartFlag:0}`、`Tomato/DevUpdate`、`Tomato/ListCount {ListCount:0}` |
| 表盘切换 | `Channel/ResetClock` + `SetClockSelectId`、`0x9F` + 同步 + `SetClockSelectId`、完整 36 帧 App 序列 |
| 模式 / 退出类二进制 | `0x45 CLOCK`、`0x5A`、`0x1A`、`0x6E`、`0x3E`、`0x05 [0]`、`0x8F [02]`、`Draw/ExitSync` |
| 已验证的状态切换路径 | `Lyric` 图片轮播态 + `0x9F` + 选表盘；`0x8B` 推帧（传输成功、设备 ACK 正常）+ `0x9F` + 选表盘 |

| 实体按键 | **设备「返回」键** | ✅ **有效**（用户实测：按一下即回到翻页时钟） |

→ **协议层面无解，但设备实体「返回」键可以退出**；断电重启是最后手段。
自研客户端必须把 `Tomato/Start` 视为「协议不可逆」操作，并在 UI 上提示「按设备返回键退出」。

**数据安全**：测试条目 `TomatoId 999001` 已删除；App 原始 2 条番茄钟已通过 `scripts/app_connect_seq.json` 重放恢复
（主页显示 `25:00` 即第一条 `read`）。

### 23. B3 定时计划（⚠️ JSON 路径只产生预览、不触发；蓝牙路径是 `0x56`）

脚本：`scripts/test_timeplan.py --take-over`（第一轮）。

**读取侧**

- 同步时设备主动推送 `TimePlan/GetPlan`（与 `Tomato/GetList` 一样，是设备**索要**数据）。
- `0x57 SPP_GET_TIME_MANAGE_CTRL [0]`（App 连接时发送）→ 无应答。

**JSON 路径（`TimePlan/ListCount` + `TimePlan/SendOneByOne`）**

- 无任何协议 ACK。
- **但写入计划项时，设备短暂显示了一段「保存的动画」然后回到翻页时钟**（与实验 20 的 `Sys/SetPixelStyle` 行为一致）；
  清理（`TimePlan/Close` + `ListCount 0`）时同样出现一次。
- **触发时刻（写入后 2 分钟）屏幕无变化**，也没有 `BD 2A` 表盘 ID 推送 → JSON 计划**不会按时触发**。

**原因分析（源码）**

- JSON `TimePlan/*` 由 `WifiPlannerModel` 使用（**WiFi 设备路径**）；只有 `TimePlanClose` / `TimePlanDel` 属 `ServerAndBlueCommand`。
- **蓝牙设备的计划走二进制 `0x56 SPP_SET_TIME_MANAGE_INFO`**：`BluePlannerModel.setTimeManageInfo()` → `CmdManager.O2(Q2.p, PixelBean)`，
  头部语义完全明确：

  | 字节 | 含义 |
  | --- | --- |
  | 0 | 计划项总数 |
  | 1 | 当前项序号 |
  | 2 / 3 | 开始 时 / 分 |
  | 4 / 5 | 结束 时 / 分 |
  | 6 | `0`（常量） |
  | 7 | 声音标志（bool） |
  | 8 | 播放模式 |
  | 9 | 周期掩码（`hex2To10`：7 天 → 8 位字符串转十进制） |
  | 10+ | 像素数据 |

- 新模式（非 `OldMode`）下像素数据由 **`p027c4.h` 编码器**生成（`l(header)` + `o(true)` + `s(像素模型)` + `g(pixelBean)` + `d(bytes, cmd)` 分帧）；
  旧模式走 native `NDKMain.n()`（`picDecodeEleven`，在 `libtimebox.so` 内）。
- **同一编码器**也被 `0x8C` / `0x8D`（自定义表盘）、`0xB1`（用户 GIF）、`0x51`（闹钟 GIF）等复用 —— 逆向它是「一次投入、多项解锁」。

**结论**：B3 的**触发**必须实现 `p027c4.h` 编码器后走 `0x56`；JSON 路径只会被设备当作「预览」显示一次。

**数据安全**：测试计划已 `TimePlan/Close` + `ListCount 0` 清理，设备回到 App 的「无计划」状态并恢复表盘 996。

## 实验 23.1：HCI 抓到 App 真实计划下发 —— 时间字段是「当天秒数」

**状态：根因已确定（HCI 证据），B3 的 JSON 路径其实是正确路径。**

### 抓包手段（新增能力）

之前的实验只能靠「静态推断 + 手工发帧」，本轮补齐两条实测通道：

1. **Maestro MCP 驱动手机 UI**（`scripts/` 之外，经 pi 的 MCP、`maestro mcp`）：
   可以读取无障碍元素树（`inspect_screen`）、按坐标/文字点击、输入文本、截图。
   关键前提——**设备上不能有别的 instrumentation 占着 UiAutomation**：
   本轮被 `dev.toplayer.app/.DevInstrumentation` 占用，导致 Maestro driver 与
   历史 `uiautomator dump` 一律失败（`UiAutomationService ... already registered!` / exit 137）。
   `kill` 掉该进程后 Maestro 立即正常。
2. **HCI 抓包窗口**（`scripts/hci_capture.py mark|dump`）：
   以 btsnoop 记录序号为标记，只解码「标记之后」的帧，避免把连接握手和无关流量混进来。
   抓包文件：`/data/misc/bluetooth/logs/btsnoop_hci.log`（`persist.bluetooth.btsnoopdefaultmode`
   在该 ROM 上重启 BT 后会被重置为 `disabled`，但标准日志文件仍在写，可正常使用）。

### 证据：App 连接时下发的计划

App 连接 MiniToo 时，设备推送 `TimePlan/GetPlan`，App 回以（已脱敏）：

```json
{"Command":"TimePlan/ListCount","ListCount":7,"PlanID":3297600,"TimePlanUpdateTime":1796970113}
{"Command":"TimePlan/SendOneByOne","ListId":0,"PlanItemClockId":0,"PlanItemType":1,
 "PlanItemStart":32400,"PlanItemEnd":34200,
 "PlanItemCycle":[{"Week":1},{"Week":1},{"Week":1},{"Week":1},{"Week":1},{"Week":1},{"Week":1}],
 "PlanItemFileId":"group1/...","PlanItemVoiceStatus":0}
… ListId 1..6 …
```

| 观测 | 值 | 含义 |
| --- | --- | --- |
| `PlanItemStart` / `PlanItemEnd` | `32400` / `34200` | **当天秒数** 09:00 / 09:30（不是 epoch 秒） |
| 其它项 | `52200`=14:30、`59400`=16:30、`86340`=23:59 | 全部落在 `0..86400` |
| `PlanItemClockId` | `0` | 表盘选择为 0 |
| `PlanItemType` | `1` | **图片**计划（不是表盘） |
| `PlanItemFileId` | `group1/M00/...` | 云端图片路径，设备按 fileId 取图 |
| `PlanItemCycle` | 7×`{"Week":0/1}` | 逐日重复开关 |

### 结论

- **实验 23 的「JSON 路径是 WiFi-only」判断是错误的**。App 连接蓝牙 MiniToo 时用的正是
  JSON `TimePlan/*`，不是 `0x56`。`0x56` 是旧版/另一分支的路径。
- **实验 23 触发失败的真正原因是时间字段语义**：我们发了 epoch 秒（约 17.9 亿），
  远超 `0..86400` 的有效区间，设备自然不会在预期时刻触发。
- 写入计划时那一次「保存的动画」预览，与时间字段无关，属写入副作用。
- `scripts/test_timeplan.py` 已改为发送**当天秒数**。

### 仍未闭合

- 尚未用**修正后的当天秒数**做一次实机触发（需要 App 与 Mac 交替占用 SPP）。
- `0x56` 的编码器（`p027c4.h`）已实现（`scripts/plan_0x56.py`），但仍未观察到任何可见效果；
  在 JSON 路径确认后，`0x56` 降级为「备选/旧路径」。

## 实验 23.2：修正后实机触发成功 —— B3 打通 ✅

**状态：用户肉眼确认通过。**

### 操作

```bash
# 手机蓝牙关闭，Mac 独占 SPP
python3 scripts/test_timeplan.py --delay 30 --window 600 --plan-clock-id 1084
```

写入的计划（关键差异：时间字段用**当天秒数**）：

```json
{"Command":"TimePlan/ListCount","ListCount":1,"PlanID":1,"TimePlanUpdateTime":<epoch>}
{"Command":"TimePlan/SendOneByOne","ListId":0,"PlanItemClockId":1084,"PlanItemType":0,
 "PlanItemStart":53106,"PlanItemEnd":53706,
 "PlanItemCycle":[{"Week":1}×7],"PlanItemFileId":"","PlanItemVoiceStatus":0}
```

`53106` = 14:45:06 的当天秒数（`14*3600 + 45*60 + 6`）。

### 结果

| 层次 | 结果 |
| --- | --- |
| App/客户端发送 | ✅ 帧发出 |
| 设备协议应答 | ❌ 无 ACK（`ListCount` / `SendOneByOne` / `Close` 均无应答，与实验 23 一致） |
| 协议完成 | ✅ 无需 ACK |
| **肉眼可见** | ✅ **设备显示另一页面并持续较长时间，随后回到翻页时钟**（时间到点触发，清理步骤恢复 996） |

### 结论

- **B3 定时计划在蓝牙 MiniToo 上可用**，路径是 JSON `TimePlan/*`。
- 必要条件：`PlanItemStart` / `PlanItemEnd` 必须是 **0..86400 的当天秒数**。
- `PlanItemType`：`0` = 表盘（用 `PlanItemClockId`），`1` = 图片（用 `PlanItemFileId`），`6` = 弹窗。
- `PlanItemCycle` 是 7 个 `{"Week":bool}`，与二进制 `0x56` 的周期掩码 `hex2To10` 同源。
- 无 ACK 不代表失败；必须依赖肉眼确认。
- `0x57 SPP_GET_TIME_MANAGE_CTRL` 全程无应答，不是必需的开启步骤。

## 实验 24：用 Maestro 驱动 App + logcat/HCI 双抓包，批量测绘功能

**状态：工具链建立完成；已测绘 3 个功能族（`0x1F` 定时开关、`Alarm/Set` 闹钟、`WhiteNoise/*` 白噪声）。**

### 新增取证手段

| 手段 | 能拿到什么 | 工具 |
| --- | --- | --- |
| Maestro MCP | 无障碍元素树（文字/bounds/可点击）、坐标点击、输入、截图 | `maestro mcp`（pi MCP） |
| logcat `Blue.SPPService: writeWifiJson` | App 下发的**完整 JSON 载荷** | `scripts/logcat_capture.py` / `scripts/capture.py` |
| logcat `octopus.SppDecodeHolder` | 设备回帧的**原始字节** + `cmd_type` | 同上 |
| HCI snoop | 双向精确字节（二进制命令必需） | `scripts/capture.py` |

**权限/环境踩坑（重要，复现用）**

- Maestro 与 `uiautomator dump` 都依赖 UiAutomation，**同一时刻只能有一个持有者**。
  本轮被 `dev.toplayer.app/.DevInstrumentation` 占用，症状是
  `UiAutomationService ... already registered!` 和 `uiautomator dump` exit 137。
  `kill` 掉该进程后一切正常。
- HCI 日志有**两个**文件名：AOSP 的 `btsnoop_hci.log` 与高通/该 ROM 的 `btsnooz_hci.log`。
  只认一个会读到旧文件而误判「无流量」（本轮踩过）。
- `persist.bluetooth.btsnoopdefaultmode` 在 BT 重启后会被重置为 `disabled`，
  但只要**在 enable 之前**写 `full`，`btsnoop_hci.log` 就会重新出现并持续增长。
- `Sys/SetConf` 的完整 33 字段（App 实际下发，722 字节）已取得，
  含此前缓存缺失的 `ColorTemp`、`DeviceAutoUpdate`、`DisableMic`、`GyrateAngle`、`HighLight`、
  `Latitude`/`Longitude`、`LcdImageArray`(5 元素)、`ShowGrid1632`、`StartupFileId`、
  `TimeZoneMode`/`TimeZoneName`/`TimeZoneValue`、`MirrorFlag`、`Wind`。

### 24.1 定时开关 = `0x1F`（**开关机计划**，非作息计划）

App 路径：设备 → 更多 → 定时开关（8 个槽位，每槽 时间 + 开机/关机 + 重复星期 + 开关）。

- 读：`0x1F [00]`
- 写：`0x1F [01, slot, enable, mode, hour, minute, weekMask, 0, 0, 0]`（10 字节）

实测样本（每次只改一个变量，逐步确定字段）：

| 操作 | payload |
| --- | --- |
| 槽0 使能（默认 00:00 关机） | `01 00 01 00 00 00 00 00 00 00` |
| 槽0 禁用 | `01 00 00 00 00 00 00 00 00 00` |
| 槽1 使能 | `01 01 01 00 00 00 00 00 00 00` |
| 槽2 使能 | `01 02 01 00 00 00 00 00 00 00` |
| 槽0 模式改「开机」+ 周一/周五 | `01 00 01 01 00 00 22 00 00 00` |
| 再把小时滑到 02 | `01 00 01 01 02 00 22 00 00 00` |

字段结论：

| 字节 | 含义 |
| --- | --- |
| 0 | `0x01` = 写（`0x00` = 读） |
| 1 | 槽位索引 `0..7` |
| 2 | 使能 `1`/`0` |
| 3 | 模式 `1` = 开机，`0` = 关机 |
| 4 | 时 |
| 5 | 分 |
| 6 | 星期掩码，与 `hex2To10` 同序：周日→bit6、周一→bit5、周二→bit4、周三→bit3、周四→bit2、周五→bit1、周六→bit0（实测「周一+周五」= `0x22`） |
| 7–9 | 保留 `0` |

### 24.2 闹钟 = `Alarm/Set`（JSON）

App 路径：设备 → 更多 → 早安唤醒（3 个闹钟，默认 08:00）。

开关只改 `EnableFlag`，整条记录全量重发：

```json
{"Command":"Alarm/Set","AlarmId":4067382,"AlarmName":"Time","AlarmTime":1797033600,
 "Color":"/38A","EarlyFlag":1,"EnableFlag":1,
 "ImageFileId":"group1/M00/13/EC/eEwpPWMYQb2EU4MSAAAAAE2J-fk6187259",
 "LcdImageArray":["","","","",""],"MusicInfo":"","RecordFileId":"",
 "RepeatArray":[0,0,0,0,0,0,0],"SoundFm":87.5,"SoundSystem":8,"SoundType":0,
 "UpdateTime":1709714106,"Volume":50}
```

- `AlarmTime` 是 **epoch 秒**（与 `TimePlan` 的「当天秒数」不同，注意区分）。
- `RepeatArray` 是 7 个 0/1，顺序与「早安唤醒」页的 周一..周日 一致。
- 关闭闹钟 = 同一条 `Alarm/Set`，仅 `EnableFlag: 0`。
- 打开页面时 App **不发任何帧**；读写都靠服务器 + 这条 JSON。

### 24.3 白噪声 = `WhiteNoise/*`（JSON）

App 路径：设备 → 更多 → 白噪声。打开即下发：

```json
{"Command":"WhiteNoise/Get"}
{"Command":"WhiteNoise/Set","EndStatus":0,"OnOff":0,"Time":15,"Volume":[0,30,0,0,0,0,0,0]}
```

- `Volume` 是 8 个声道的音量数组。
- 打开页面就把 `OnOff` 置 0（停止），属于 App 的安全默认。

### 24.4 工具类（秒表/记分板/噪音检测/倒计时）= `0x71` / `0x72`（二进制）

源码 `ToolModel` → `CmdManager`：

| 方法 | 线路载荷 | 实测 |
| --- | --- | --- |
| `Z0(i)` | `0x71 [tool]`（`SPP_GET_TOOL_INFO`，查询） | — |
| `t3(v)` | `0x72 [0, v]` 秒表，`v`=1 开始 / 0 停止 | ✅ `0x72 0001`、`0x72 0000` |
| `u3(on,red,blue)` | `0x72 [1, on, red:u16LE, blue:u16LE]` **记分板** | — |
| `v3(v)` | `0x72 [2, v]` **噪音检测** | — |
| `s3(on,min,sec)` | `0x72 [3, on, minutes, seconds]` **倒计时** | ✅ `0x72 03010100` = 1 分 0 秒 |

设备统一回 `0x72` ACK，`status=0x55`，`data[0]` = 工具类型（0/1/2/3）。
另实测：对 `tool` 0..7 逐个发 `0x72 [tool, 0]`，**8 个类型全部回 `0x55`**，
说明设备端 8 个工具槽都合法，只有 0..3 有 App 入口。

⚠️ **安全提示**：记分板与噪音检测会让设备**持续大声鸣叫**。实测触发后需要
`0x72 [tool, 0]` 才能停下；后续测试务必先静音或避开。

### 24.5 设备静音（安全前置，必须每次先做）

MiniToo **自带喇叭**，手机静音/媒体静音对它无效。实测确认：

- `0x08 [value]`（`SPP_SET_VOL`）设置音量。固件把值量化到 `0..15`：
  发 `15`、`50`、`100` 回读都是 `0x0F`。
- `0x09 [0x0C]`（`SPP_GET_VOL`）回读，`data[0]` 为当前档位。
- 只有发 `0x08 00` 时回读才是 `00` —— **这才是真正的静音**。

命令：`python3 scripts/minitoo.py mute`（内部：`0x08 00` → `0x09` 回读 → 打印
`MUTED (0x09 -> 0x00)` 或告警）。

⚠️ **主音量不等于全部静音**。以下功能各自带独立音量字段，会绕过主音量：

| 功能 | 独立音量字段 |
| --- | --- |
| 闹钟 | `Alarm/Set` 的 `Volume`（实测 App 写 50）、`SoundType`、`SoundSystem` |
| 白噪声 | `WhiteNoise/Set` 的 `Volume[8]` |
| 番茄钟 | `Tomato/*` 的 `ListenVolume` |
| 记分板 / 噪音检测 | 无独立字段，但会让设备**持续鸣叫**，需 `0x72 [tool,0]` 停止 |

因此测试任何发声功能前必须：① `minitoo.py mute`；② 把该功能自己的音量字段写 0；
③ 能不发就不发。实测教训：触发记分板/噪音检测后设备大声鸣叫，必须逐个工具发停止命令才安静。

### 24.6 `0x71` 工具状态回读（源码 + 实测，Mac 独立）

前一轮只解出写侧 `0x72`，读侧 `0x71` 一直缺。补上后客户端才能显示工具状态而不用靠猜。

脚本：`scripts/probe_tool_info.py`（自动先 `0x08 00` 静音并回读校验）。

**应答格式：首字节回显 type，其后是该工具状态。**

| type | 工具 | 应答 | 实测样本 |
| --- | --- | --- | --- |
| 0 | 秒表 | `[0, running]` | 停止 `00 00`；运行 `00 01` |
| 1 | 记分板 | `[1, on, red:u16LE, blue:u16LE]` | `01 00 07 00 fa 00` = 关，红 7、蓝 250 |
| 2 | 噪音检测 | `[2, on]` | `02 00` |
| 3 | 倒计时 | `[3, flag, minutes, seconds]` | `03 00 01 1b` = 运行中，剩 1 分 27 秒 |
| 4–7 | 未映射 | `[type]` | `04`…`07` |

逐个验证（每步都是单变量变化）：

| 操作 | 回读 | 判定 |
| --- | --- | --- |
| 秒表停 → 启 → 停 | `0000` → `0001` → `0000` | ✅ 标志位正确 |
| 倒计时设 1 分 30 秒 | `03 00 01 1e` | ✅ byte2=分，byte3=秒 |
| 等 2 秒 | `03 00 01 1b` | ✅ 只剩 27 秒（1:30−3s） |
| 改设 45 秒 | `03 00 00 2d` | ✅ `0x2d`=45 |
| 停止 | `03 01 00 2c` | ✅ 冻结在剩余 44 秒 |
| 记分板设红 7 蓝 250 | `01 00 07 00 fa 00` | ✅ u16LE 回显 |

**结论修正**：倒计时**不是** u16 时长。源码 `s3(boolean on, int i9, int i10)`
把 `i9`/`i10` 分别写进 byte2/byte3，即**分**和**秒**。之前记的 `dur:u16LE` 是错的
（早先 `0x72 03 01 01 00` 被误读成 1 秒，实际是 1 分 0 秒 = 60 秒）。

**另外两点**：

- 倒计时的 `flag` 与写入的 `on` **极性相反**：运行中回 `0`，停止回 `1`。秒表则是 `1`=运行。同名字段两种极性，容易写错。
- 秒表**不报已用时间**，客户端要显示计时只能自己记住开始时刻并本地累加。

### 24.7 `0x8F` 相簿链路打通（实验 C1 关闭）

用 HCI 抓 App 的完整相簿发送（`scripts/hci_capture.py`），逐字节比对后重写实现。

**四层验证**：

| 层 | 结果 |
| --- | --- |
| App 发送 | 79 帧（1 前导 + 78 块），索引 0–77 连续 |
| 设备应答 | 前导 `8F 55 00 01`；每块 `8F 55 01 <index> 00` |
| 协议完成 | 重组 19729 字节 = 声明长度；内容为 `1f 01 07d0 08 0a 00004d07` + 真实 JPEG |
| **画面可见** | ✅ 用户确认：设备进入**相册轮播**状态并持续切换 |

**关键结论**：

1. 载荷是 **JPEG**，不是 WebP（`BluePhotoModel` 的 WebP 分支是另一条链路）。
2. 必须有 **5 字节前导帧** + **10 字节显示文件头**（格式码 `0x1F`、速度、`rowCnt/colCnt`、数据长度）。
3. **MiniToo 面板是 160×128**：`rowCnt/colCnt = 面板/16`，即 `8/10`。实测 JPEG 用 `sips` 确认 160×128。
4. `0x8F` 上传后设备**自动进入相册轮播**，不需要额外的切换命令。

早期「ACK 正常但画面不变」的原因就是缺前导帧和文件头。

恢复：`restore-clock`（`0x9F` + `SetClockSelectId`）实测可退出轮播。

---

## 实验 25：「更多」页全量摸底（22 个功能入口）

### 目的

实验 24 是「按功能逐条验证」，本次反过来：**以 App 的 UI 为唯一权威清单**，把「更多」页里
MiniToo 能看到的每一项都打开一遍，看有没有被漏掉的功能或命令。

### 方法

1. 从 `HomeBeanType` 枚举拿到 App 支持的 34 种功能类型，再以运行时 UI 为准，确认 MiniToo 实际暴露 22 项。
2. 开 HCI：`setprop persist.bluetooth.btsnoopdefaultmode full` + `settings put global bluetooth_btsnoop_default_mode full`，重启蓝牙后 `sDefaultSnoopLogSettingAtEnable = full`，btsnoop 恢复增长。
3. Maestro 驱动 + 坐标点击逐项打开；同时后台 `adb logcat -v time` 全量落盘。
4. **离线重建**：`scripts/sweep_report.py` 用 logcat 的 `FragmentUtils: addFragment X` 作为页面锚点，
   把 HCI 帧和 SPP 写日志按时间窗口归到具体功能上。

### 为什么必须离线重建

坐标点击并不可靠：本次就出现「点『温馨留言』实际进了 `WifiVoiceFragment`」「点『智能提醒』没命中任何元素」。
用 `FragmentUtils` 关联后，每一项到底打开了哪个页面是**确定的**，不再依赖我的点击是否命中。

另外踩到两个坑：

- **`uiautomator dump` 与 Maestro 互斥**：Maestro 的 `dev.mobile.maestro` 持有 UiAutomation，
  `uiautomator dump` 会被 `Killed`，而**旧文件仍留在 `/sdcard/ui.xml`**，导致读到的全是过期界面。
  本次一开始就是被这个骗了——以为点击无效，其实页面早换了。
- **App 重启会恢复上次页面**：`am force-stop` 后重启落在上一个 Fragment 上，
  所以「重启 → 静置采样」会把该页面自己的流量算进周期基线。

### 结果：新增 2 条命令

| 命令 | 负载 | 时机 | 应答 |
| --- | --- | --- | --- |
| `0x6A` | `[00,00,01]` / `[00,00,00]` | 进入 / 离开「炫音工厂」（`MixerMainFragment`） | **无** |
| `0xA0` | `[01,01]` / `[00,00]` | 进入 / 离开「趣味游戏」列表（`GameHorizontalMainFragment`） | `04 A0 55`（空 data） |

`0x6A` 是本次最隐蔽的一条：**它不打印 `writePixel` 日志**（对比 `0x8B`、`0xBD` 都会打印），
只看 logcat 完全抓不到，只有 HCI 有。

### 结果：确认「打开页面不发帧」是常态

22 项里只有 5 项在打开时发了独有命令（相簿 `Photo/Enter`、歌词 `Lyric/Enter`+`GetConfig`、
白噪声 `WhiteNoise/Get`+`Set`、炫音工厂 `0x6A`、趣味游戏 `0xA0`）。
其余（私密聊聊、时间安排、纪念日、温馨留言、早安唤醒、音乐、定时开关、秒表、倒计时、天气预报、
像素填色、AI绘画、番茄时钟）**打开即静默**，协议在用户真正操作时才触发。

### 结果：`Lyric/SetConfig` 可写且能立即回读

```text
APP→DEV {"Command":"Lyric/SetConfig","Background":2,"TextEffect":0}
DEV→APP {"Command":"Lyric/GetConfig","Background":2,"TextEffect":0}
```

`TextEffect` 实测映射：`混合=0`、`向上飞出=2`、`无效果=5`。
这意味着歌词背景/文字效果可以由自研客户端控制，且**写入是否有生效有回读可判**，
不必像纯显示命令那样只能靠人眼。

### 结论

- App 的完整功能面就是这 22 项，**没有遗漏的入口**。
- 真正漏掉的是**命令**而非功能：`0x6A`、`0xA0` 之前完全不在文档里。
- 摸底的可复用方法沉淀为 `scripts/feature_sweep.py` + `scripts/sweep_report.py`，结论见
  [protocol-spec.md §10](protocol-spec.md#10-app-页面级流量特征hci-实测实验-23)。
- **教训**：只要 App 会周期性重发握手，任何「点一下看发了什么」的实验都必须先测周期基线，
  否则会把握手噪声误判成功能流量。

## 实验 26：`0x6A` 炫音工厂显示开关 —— 独立发包 + 人眼确认 ✅

实验 25 只证明「App 打开炫音工厂时会发 `0x6A [00,00,01]`」，没证明这条命令**本身**能让设备换画面。
这次用自研客户端单独发包，把因果关系切干净。

### 步骤

设备已切到 Mac（`blueutil --power 1`，手机蓝牙关闭），先用 `python3 scripts/minitoo.py mute`
确认 `0x09 -> 00`。然后：

```bash
cargo run -q -p minitoo-cli -- raw 6a 000001     # 只发这一条，保持不动
# …人眼观察…
cargo run -q -p minitoo-cli -- raw 6a 000000     # 只发这一条，不做任何恢复动作
```

两次都是 `-> 0106006a000001710002` / `-> 0106006a000000700002`，`<- (no acknowledgement)`。

### 结果

| 步骤 | 面板 |
| --- | --- |
| 发 `0x6A [00,00,01]` | 翻页时钟 → **中间一个黑色方块 + 周围背景** |
| 发 `0x6A [00,00,00]`，**不发 `0x9F`、不选表盘、不碰工具槽** | 自行回到翻页时钟 |

第二步是关键设计：如果退出时同时发了 `restore-clock`，就无法区分是 `0x6A` 还是恢复流程起的作用。
**只发一条、只观察一条**，因果才成立。

### 顺带确认的事

- **`Mixer/*` 是死代码**：HCI 里进入炫音工厂只有 `0x6A` 一条命令，
  `Mixer/Start`、`Mixer/Stop`、`Mixer/Set`、`Mixer/SetNew` 一次都没出现。
- **`0x6A` 无声，但不代表别的显示命令无声**：静音回读宁可重复做。

## 实验 26.1：4 槽工具全部停止，恢复流程才有效

冒烟测试结束时设备停在**倒计时页面**，`restore-clock`（`0x9F` + 登记表盘 + `SetClockSelectId(996)`）
跑完仍不退出。补做一步就解决了：

```text
0x72 [0,0] … 0x72 [7,0]        # 8 个槽全发停止，ACK 各自回显自己的 type
→ 全部 ok=true data=[00]…[07]
随后 0x9F + SetClockSelectId(996)
→ 面板回到翻页时钟（人眼确认）
```

`0x71 [03]` 回读为 `[03, 01, 01, 00]`：type=3、flag=1（停止）、分=1、秒=0。
也就是说**倒计时已经停了，但它的显示态仍在占屏**——「工具停止」和「退出工具画面」不是同一件事。
出问题时按顺序做：**先停工具槽，再走表盘恢复**，不要只做后者。

（同理：番茄钟仍然只能靠设备物理返回键退出，见 §3.3。）


## 实验 27：Maestro 实际录音，解开温馨留言完整链路

此前只读源码时把温馨留言归到 `0x7E`，且认为「打开页面不发帧」等于没有设备协议。
这次通过 Maestro 进入 `WifiVoiceFragment`，长按录制 3 秒并松开发送，同时抓 logcat + HCI。

### 观察到的时序

1. 页面打开：只有 `Device/GetStorageStatus` 与服务器 `Voice/GetPixel`，没有蓝牙留言命令。
2. 松开发音：App 先调服务器 `Voice/Upload`，随后通过 SPP 发 `Voice/Upload` JSON。
3. 设备回 `BD 29 <AttachmentId>`（`SPP_SECOND_GET_NORMAL_FILE_INFO`）。
4. App 按 id 从服务器下载文件，再用 `0xBE` 传给设备。
5. 传输完成，设备回 `Voice/Marked` JSON。

### `0xBE` 实测格式

```text
START: 00 fileLength:u32LE idLength:u8 AttachmentId
DATA:  01 fileLength:u32LE chunkIndex:u16LE chunk[<=256]
ACK:   04 BE 55 00 01
```

录音文件回读为 AAC-LC / 44.1kHz / 单声道，14,864 字节，59 块（index 0..58）。
没有 END 帧。源码 `bluetooth/g.java:i()` 与 `u.java:334` 对该命令的描述和实测一致。

### 纠正的结论

- **`0x7E`/`0x7F` 不是 MiniToo 温馨留言的实际路径**，只是 legacy GIF 接口。
- 「打开页面不发帧」依然成立，但**真正操作时才出现协议**，不能据此判死。
- `0xBE` 是通用文件传输命令，不只为语音；像素文件也复用（`g.java:j()`）。

证据保存在 `artifacts/evidence/voice/`（Git 忽略，含用户录音，禁止提交）。

## 实验 28：Maestro 添加社区像素作品，解开 MiniToo 自定义动画真实路径

之前对 `0x8C/0x8D/0xB1` 的 raw START 探针全部静默，因此文档写成「MiniToo 不支持自定义槽」。
这个结论**过宽**：它只能说明 legacy 命令没有应答，不能说明 App 的自定义动画功能不存在。

### 操作

1. Maestro 进入「表盘 → 我的表盘 → 自定义动画1」。
2. 点击列表下方的 `+`，选择「像素社区」里的 *Bunny with scarf*。
3. 返回编辑页，点右上角保存。
4. 同步抓 logcat 与 HCI。

### 实际链路

保存时 App 先发：

```json
{
  "Command": "Channel/SetCustom",
  "ClockId": 984,
  "CustomId": "<server-assigned>",
  "CustomPageIndex": 0,
  "FileId": "<server-file-id>",
  "AuthorId": 0,
  "GalleryId": 0
}
```

随后设备回 `BD 30 <fileIdLen:u8> <FileId>`。App 从服务器下载该像素文件，
用 `p027c4.h` 重新编码成 Zstd 显示文件，再通过 `0xBE` 传回：

```text
START: 00 9e020000 33 <51-byte FileId>
DATA:  01 9e020000 <index:u16LE> <chunk>
ACK:   04 be 55 00 01
```

文件总长 670 字节，3 块；头部 `25 04 02 24 04 04 00000294` 与 `0x8B` 显示文件格式一致。
传输后设备回 `BD 13 01 05 00`（类型/节奏提示）。

### 结论修正

- MiniToo **支持自定义动画**，只是不使用 legacy `0x8C`。
- 真实路径是 `Channel/SetCustom` → `BD 30` → 服务器下载/重新编码 → `0xBE`。
- 自定义动画1对应 `ClockId=984`；本次保存时已经选中该槽，因此没有额外的
  `Channel/SetClockSelectId`。
- 仅打开编辑页或选择内置示例不会触发文件传输；添加社区作品并保存才触发。

证据：`artifacts/evidence/custom-face/`（Git 忽略，含 Token/DevicePassword 等敏感字段）。

## 实验 29：监控断线自动重连实机验证

目标：确认 `minitoo monitor` 在 SPP 链路被切断后能自己恢复，而不是干净退出。

### 步骤

1. `adb shell svc bluetooth disable` 让出设备，`blueutil --power 1` 让 Mac 持连接。
2. 启动 `./target/debug/minitoo monitor`，确认三页轮转推帧正常。
3. `blueutil --power 0` 切断蓝牙，停留 8～70 秒不等，再 `blueutil --power 1`。
4. 观察日志，最后 `Ctrl-C` 退出并复查音量。

### 结果

```text
send failed: transport error: write to bridge failed: Broken pipe (os error 32); reconnecting
connect failed: timed out waiting for bridge READY (6s); retrying in 2s
connect failed: timed out waiting for bridge READY (6s); retrying in 4s
connect failed: timed out waiting for bridge READY (6s); retrying in 8s
connected: Divoom (b1-21-81-3e-da-a2)
resyncing: stopping tools and restoring the clock face
reconnected (1 total); resuming monitor
...
monitor stopped: 21 pushed, 9 skipped (unchanged), 1 reconnects
```

- 退避确实按 2 → 4 → 8 秒递增。
- 蓝牙恢复后约 **13 秒**内重新开始推帧（期间完成停工具 + 恢复表盘）。
- 断线期间按 `Ctrl-C`，**6.2 秒**内退出，不尝试恢复（无链路可恢复）。
- 退出后 `minitoo volume` 回读仍为 `0 / 15 (silent)`：监控全程没有改动音量。

### 过程中发现并修掉的两个问题

1. **旧二进制误判**：第一次测试的日志仍是 `... ; stopping`，说明 `target/debug/minitoo`
   没跟着 `cargo test`/`clippy` 重建。教训：实机验证前先 `cargo build`。
2. **重连首轮超时太长**：`connect_with_retry` 最初用「退避值是否等于初始值」判断是不是首次连接，
   导致**重连的第一轮**也吃 20 秒 `READY` 预算，Ctrl-C 要等 10 秒才退出。
   改为显式传入首轮预算：启动 20 秒，重连 6 秒。

## 实验 30：不依赖 Divoom 云，往自定义动画槽写自己的动画

实验 28 证明设备只是把 `FileId` 原样回显。这带来一个推论：**客户端不需要真的去
Divoom 服务器下载那个文件**，只要回传自己构造的字节即可。本次验证这个推论。

### 抓包给出的尺寸事实

App 传回的 670 字节文件头是 `25 04 0224 04 04 00000294`：

| 字段 | 值 | 含义 |
| --- | --- | --- |
| format | `25` | Zstandard 显示文件 |
| frames | `04` | 4 帧 |
| speed | `0224` | 548 ms |
| rowCnt / colCnt | `04` / `04` | **64×64** |
| zstdLen | `294` | 660 字节 |

解压后 49,152 字节 = 4 × 64 × 64 × 3，确认自定义动画槽是 **64×64**，不是面板的 160×128。

### 独立写入

```bash
./target/debug/minitoo custom-animation
```

流程：`Channel/SetCustom {ClockId:984, FileId:"minitoo-local-animation"}`
→ 设备回 `BD 30`（回显同一个 id）→ 直接发我们生成的 586 字节 64×64 四帧动画
（绿色方块对角线移动 + `LOCAL n/4` 文字）→ 选表盘 984。

实际输出：

```text
built 64x64 animation: 4 frames, 586 bytes
-> Channel/SetCustom ClockId=984 FileId=minitoo-local-animation
device asked for "minitoo-local-animation"; sending our own bytes instead of downloading
sent: 3 chunks, 3 writes, 0 retransmits
selecting clock 984...
```

### 分层结论

- **App 发送** ✅ 我们的客户端发了 `Channel/SetCustom`
- **设备应答** ✅ `BD 30` 回显 id，`0xBE` START ACK 正常
- **协议完成** ✅ 3 块无重传，随后 `Channel/SetClockSelectId` 发出
- **肉眼可见** ⏳ 待用户确认

注意：这次覆盖了槽位 1 里原来那张社区作品（*Bunny with scarf*），需要时可在 App 里重新添加。

## 实验 31：自定义动画为什么「写了不显示」—— 三个前置条件

实验 30 的字节发送完全成功（3 块、0 重传），但面板仍是「绿色消息图标 + 三个白点闪烁」，
连用 App 自己加的作品保存后也没变化。本节把根因逐个排除。

### 排查过程

1. **重放 App 亲手抓到的字节**（670 字节 bunny 文件 + 原 `FileId`）→ 画面仍不变。
   排除「我们的编码有问题」。
2. **重放 App 亲手抓到的 `CustomId`**（`DIVOOM_CUSTOM_ID=15609852`，抓包里服务器分配的
   真值）→ 仍不变。排除「`CustomId` 必须服务器分配」。
3. **点了右上角 ✓**：`logcat` 显示点击后 **0 条 SPP 写入**。✓ 只关页面，不触发设备操作。
   App 的设备交互全部发生在「添加作品」与「改显示时长」两处。
4. **点「单个作品显示时长」改成 5s** → 抓到 `Channel/SetCustomGalleryTime` +
   重发 `Channel/SetClockSelectId`。这是之前完全没发过的命令。
5. 把 `984` 从 App 抓到的 `Channel/DeviceGetMyClock` 回答里补进我们的
   `KNOWN_CLOCK_IDS`（App 送的列表是 `[984,1084,1081,…]`，自定义槽在首位），
   我们的 `clock_list.json` 是加自定义槽之前的旧版本，**根本没有 984**。
6. 仍然不变 → 发现设备其实停在**倒计时工具**页面：`0x71 03` 回读
   `[03, 01, 01, 00]` = 1 分 00 秒。工具占屏时 `SetClockSelectId` 被静默忽略。
   发 `0x72 03000000` 停倒计时（4 字节，`0x72 [type,0]` 两字节不够），
   再发 `Channel/SetBrightness`，画面立刻回到翻页时钟。
7. 在正常时钟上重跑完整序列 → **面板开始轮播**。

### 完整可用序列（实测）

```rust
// 1) 设备必须知道 984
session.recover_clock(984, true, &device::KNOWN_CLOCK_IDS, timeout)?; // 内部含 BD 2B 00 + 列表
// 2) 注册作品页并让设备索取文件
let req = device::set_custom_json(984, custom_id, file_id, 0);
let asked = session.request_zstd_file(&req, timeout)?;   // BD 30 <FileId>
// 3) 回传自己的字节
session.send_server_file(&ServerFile::new(bytes, asked), timeout)?;
// 4) 打开轮播（缺这一步只有一个占位图）
session.send_json(&device::set_custom_gallery_time_json(984, custom_id, 5, 0))?;
// 5) 选中该表盘
session.send_json(&device::select_clock_json(984))?;
```

`minitoo custom-animation` 已经按这个顺序执行。

### 实测结果（肉眼确认）

| 写入内容 | 面板表现 |
| --- | --- |
| App 的国旗（344 字节，6 帧 16×16，速度 100） | 轮播里出现国旗动画 |
| App 的狗作品（先前存在槽里） | 与国旗交替出现 |
| 我们生成的四色 64×64 四帧动画（自造 `CustomId=777001`） | 第三个作品，同样参与轮播 |
| 同一 `FileId` 再写一次（`CustomId` 走 `local_custom_id` 哈希） | 更新原页，不新增第四页 |

结论：

- **自定义动画槽是作品列表**，多次 `SetCustom` 累积成多页，按 `SingleGalleryTime` 轮播。
- **尺寸不是固定的 64×64**：App 的国旗作品是 16×16（`rowCnt=1`/`colCnt=1`）。设备按文件头
  的 `rowCnt`/`colCnt` 解码，客户端可以自由选尺寸。
- **`CustomId` 不需要服务器分配**，设备不校验；`FileId` 只需能原样回显。
- **不再需要倒计时/工具停摆**也能正常轮播，但工具运行时会挡住表盘切换。

注意：这次覆盖/新增了槽位里的作品，需要恢复原样时在 App 里重新添加即可。

## 实验 32：纯 Rust ASCII 字符画桌宠动画（猫捉老鼠）实机验证

基于纯 Rust 5×7 像素字体渲染器（`divoom_core::render::Framebuffer`，新增 `get(x, y)`）
与 `0x8B` Zstandard 160×128 RGB888 多帧显示链路，在 `crates/minitoo-cli/src/mascot/`
实现全屏黑客绿 ASCII 字符画猫捉老鼠动态桌宠（`minitoo mascot [secs]` / `minitoo mascot-preview`）。

### 设计与实现要点

- **双独立控制器架构**：`MouseController`（`mascot/mouse.rs`）与 `CatController`（`mascot/cat.rs`）
  互不接触对方内部状态，每帧通过 `World` 仅交换只读观测（`CatObservation` / `MouseSighting`）。
- **视觉与 ASCII 渲染约束（实测踩坑结论）**：
  - 5×7 字体里的 `#` 会渲染成井号网格噪点，轮廓全部用线框字符（`/` `\` `|` `(` `)` `_` `,` `~`）绘制，
    水平步进 `CELL_W = 6`（5px 字形 + 1px 间距）；含反斜杠的字符画必须用 Rust raw string（`r"..."`）。
  - 侧面奔跑角色不能画正脸：猫与老鼠均采用**纯侧面轮廓**（单眼、不对称双耳、朝右口鼻），
    朝左时通过 `mirror_ascii` 自动镜像翻转 `/ \ ( ) < > [ ] { } \``；猫腿用双线粗短腿 + 圆爪（8 帧奔跑循环）。
  - 配色采用克制的暗绿色调（背景黑 + 低亮度代码雨与地面格点），避免高饱和荧光绿刺眼。
- **行为节奏（多轮实机目视调优）**：
  - **老鼠**（高速 `6.8–9.0 px/帧`）：全图随机采样目标并跨上下/左右半区乱窜，遇猫身体时优先走上下空走廊绕过以防重叠；
    仅在被真正逼入墙角（或长时间屏内奔跑后小概率）直接**穿墙离屏**，藏身数帧后按 30/30/20/20 权重从四边避猫钻回。
  - **猫**（慢速 `2.6 px/帧`、高惯性 `0.15`，严格限制在屏内）：老鼠出现或钻回后先进入随机 **8–20 帧 `Oblivious`**（浑然不觉）阶段，
    再依次演出 `Huh`（背对冒 `?`，6–9 帧）→ `Turn`（慢转身，4–6 帧）→ `Spot`（冒 `!` 惊吓小跳，5–7 帧）→ `Chase`（朴素提前量预判追逐，贴近前靠矩形包围盒刹车防重叠）。
- **流式推送**：每批 48 帧（100–130 ms/帧，依系统负载与时段切换 `Focus`/`Chill`/`Sleep`/`Night`），
  单批 Zstd L3 压缩约 `44–54 KB`（`175–213` 分片），远低于 307 KB 设备预算；退出或 `Ctrl-C` 自动 `restore-clock`。

### 实机验证记录

```bash
./target/debug/minitoo mascot 40
```

连续推送 8 批 × 48 帧（`110 ms/帧`，`44,689–50,090` 字节 / `175–196` 分片），全程 0 重传、无音频输出，
结束后自动恢复翻页表盘 `996`。

### 分层结论

- **App 发送** ✅ `minitoo-cli` 连续发出多批 48 帧 `0x8B` Zstd 动画
- **设备应答** ✅ `0x8B` START ACK 正常，0 重传
- **协议完成** ✅ 8 批全部完成，退出后 `restore-clock` 恢复表盘 `996`
- **肉眼可见** ✅ 用户肉眼确认实机动画效果通过（侧面造型、慢半拍反应、全图乱窜与防重叠均符合预期）

## 实验 33：macOS 切表盘时蓝牙桥被提前终止

用户反馈：两个按钮都曾闪过多个画面后停在倒计时，移除工具查询后又变成原画面不变。
Python 执行 `restore-clock --clock-id 996` 后又测试了炫音工厂开关，用户确认最终是翻页表盘。
没有中间观察点，不能断言是哪一步退出了工具页，也不能据此证明重写亮度有效。

对照方法：临时在 `scripts/spp_bridge.swift` 的 `writeData` 每次 `writeSync` 成功后记一行，
用 `DIVOOM_BRIDGE` 指向该桥，运行 App 包内的 `minitoo clock 984`。

- 旧版连续两次都打印了“restore sent”，但成功写入记录只到 `010500bd2b00ed0002`。
  `BridgeTransport::close` 在写入管道的 `QUIT` 后立刻 kill，队列里的表盘列表和选择帧来不及写完。
- 仅改退出逻辑：像 Python `SPPClient.close` 一样等桥进程退出（上限 2 秒），列表和选择帧均写完；
  同时发现 `Session::recover_clock` 回复列表两次，改为只由登记步骤发送一次。
- 最终包实测四次写入：`0103009fa20002` → `010500bd2b00ed0002` → 一份 15 项列表 →
  `013700017b22436c6f636b4964223a3938342c22436f6d6d616e64223a224368616e6e656c2f536574436c6f636b53656c6563744964227da61102`。
  切表盘不查工具、不改亮度。慢桥回归测试与列表计数测试均先失败再通过。
- **验证边界**：设备同步时请求了列表；最后两条 JSON 无显示 ACK。`writeSync` 成功不等于画面切换，
  本轮通过命令行调用新版 App 内置 `minitoo`，未直接点击菜单栏按钮。
- **肉眼可见** ✅ 用户确认 `clock 984` 后多幅动态作品轮播；随后使用包内原版 `spp_bridge`
  执行 `clock 996`，用户确认动画已切回翻页时钟。
- **菜单栏复测** ✅ 用户随后直接点击「自定义动画」和「翻页表盘」，确认双向切换均正常。

## 实验 34：炫音工厂的显示开关与最低档短音对照

用户报告菜单栏「炫音工厂」无明显效果，允许最低音量测试。手机端 `MixerMainFragment`
包含钢琴、鼓等演奏页和录制入口。进入/退出走 `MixDeviceCmd.g/h → CmdManager.L2`，
播放则另有 `MixSoundModel` 的 AudioTrack / MediaPlayer。Mac 原按钮只发进入，不含演奏逻辑。

- 暂停桌宠，先静音并核对 `0x09 → 00`。先退出再进入混音画面，Swift 桥记录到
  `0106006a000000700002` / `0106006a000001710002` 成功写入，无设备显示 ACK。
- 保持静音 3 秒；用户授权下发 `01040008010d0002`，回读 `01` 后仅向 MiniToo 蓝牙输出播放
  392 / 493.88 / 587.33 Hz 三个短音（峰值 4%，每音 0.42 秒），不更改 Mac 默认输出。
  播放后回读仍为 `01`。随后静音，回读 `00`，退出混音，再确认静音并发送恢复表盘 996。
- 音频输出路径与音量回读已确认。用户反馈最低档未听清，不能判定设备无声或画面是否随音变化。按用户要求暂缓，不提高音量或补测。实验 26 只证实进出画面。
- macOS 改称「混音画面」，控制器参数测试通过：连点两次依次调用 `mixer on → mixer off → clock 996`；
  从混音画面切换预设 984 先调用 `mixer off`。按钮本身不播放测试音，不调整音量。

## 实验 35：macOS 干净检出打包与仓库外运行

- 从远端克隆后复现：旧脚本缺桥时执行 `selftest`，既不会创建桥，又因沿用 128×128 断言而失败。自测现检查 160×128 单帧头 `25 01 00 64 08 0a`；打包改用不连接蓝牙的 `build-bridge`。
- 仅复制 Git 跟踪的文件到带空格的临时目录，用 Command Line Tools、Rust 和系统 Python 3.9 打包成功。更新 Swift 源码后重编；另测移除执行权限后重建、无变化时复用。
- 移出仓库后启动了 App，包内 CLI 离线导出 48 帧桌宠预览，包内桥能列出已配对设备。`status` 使用包内桥，RFCOMM 打开超时；用户确认 MiniToo 已关机，停止实机测试。**仅验证打包和独立运行，没有新的设备回读结论。**

