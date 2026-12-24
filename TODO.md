# TODO — MiniToo 客户端与协议待办

> 开工前先读 [AGENTS.md](AGENTS.md)（硬约束、环境、抓包工具链、踩坑）。
> 盘点来源见 [docs/feature-coverage.md](docs/feature-coverage.md)。
> 逐项验证记录写入 [docs/device-verification.md](docs/device-verification.md)，协议结论写入 [docs/protocol-spec.md](docs/protocol-spec.md)。

## 下一步

建议顺序如下，从上到下一次做一项。下方 A–E 是协议研究记录和备选项，不是本轮执行队列。

### P0：干净环境打包

- [ ] 修复 `apps/macos/build-app.sh` 的桥编译步骤。目前缺少 `scripts/bin/spp_bridge` 时调用 `selftest`，
  但它在 `ensure_bridge()` 前返回；已有旧桥时又跳过编译。打包前调用 `scripts/minitoo.py` 的 `ensure_bridge()`，并检查产物可执行。同步修正 CLI 和 `BackendLocator.swift` 的缺桥提示，移除两份 README 和 AGENTS.md 中的手动编译步骤。
  **验收**：在独立的干净检出中，仅用 Command Line Tools + SwiftPM、Rust、Python 运行一次打包脚本；
  包内 `minitoo` 和 `spp_bridge` 都可执行。修改桥源码时间再打包会重编。移出仓库启动 App，能读取设备状态。

### P1：macOS 本地图片和 GIF

- [ ] **先做静态图**：在平台层解码 PNG/JPEG，等比缩放、黑边补齐为 160×128 RGB888。复用 `DisplayFile::build` 与 `Session::send_display`，走 `BD 31 + 0x8B` 临时显示，不改相簿和自定义槽。
  **验收**：横图、竖图各一张，预览与设备方向和比例一致；无效文件不发送，能回到 996。
- [ ] **再做 GIF**：处理帧时长、帧数和大小上限，超限给出提示。以 `scripts/minitoo.py send-anim` 为对照。
  **验收**：短 GIF 能正确循环，超限或损坏的输入不占用连接，原有 984 作品不变。
- [ ] **菜单栏接入**：文件选择与拖放共用预览、确认和错误提示。经 `DeviceController` 停止长驻任务并等待释放连接后再发。
  **验收**：从监控和桌宠分别切入，取消时不发包，发送后内容不被旧任务覆盖；用户确认显示效果及返回翻页时钟。

### P2：日常设置与 Android 起步

- [ ] **登录时启动**：默认关闭，用户可开关；重启后核实系统登录项状态，不自动抢占蓝牙连接。
- [ ] **系统配置**：先只读展示 `Sys/DevUpdateConf` 的 10 个字段。仅在具备可信的 33 字段完整缓存时开放单项编辑；
  从 24 小时制开始，写前展示差异，写后核对可回读项，缺字段或缓存不可信时禁止写入。
- [ ] **Android 最小客户端**：先用 USB 测试机验证已配对设备选择、蓝牙权限和 `BluetoothSocket` RFCOMM 连接，复用 Rust core。
  **验收**：读状态 → 静音回读 00 → 984/996 双向切换 → 断开并重连。AVRCP 歌词另排，不在首次连接测试中播放音频。

## 工作规则

1. **一次只做一项**，做完再开下一项。
2. 每项完成后：更新 `docs/device-verification.md`（实验记录）+ `docs/protocol-spec.md`（协议结论）+ 本文件勾选，然后 **立即 `git commit` + `git push`**。
3. 实机测试前：按 [AGENTS.md §3.2](AGENTS.md#32-设备只接受一条连接) 确认归属并释放旧连接，不假设脚本会自动交接设备。
4. 测试后：设备回到表盘态（`python3 scripts/minitoo.py restore-clock`）。
5. 成功分级：**App 发送 → 设备应答 → 协议完成 → 肉眼可见**，四层分开记录，不混为一谈。
6. 硬件可见结果必须由用户肉眼确认；没有可编程的显示模式回读。
7. 功能→协议对照见 [docs/feature-map.md](docs/feature-map.md)，新结论同步进去。
8. 不要让人盯设备超过 ~10 秒：短延迟 + 长窗口，脚本自己计时。

## 禁止 / 暂缓

| 项 | 原因 |
| --- | --- |
| `0xAF 01`（`SPP_SET_CONNECTED_FLAG`） | 不在 App 连接序列中，曾与意外黑屏相关 |
| `0x1E`（`SPP_DEVICE_TO_APP_GIF`） | 无有用响应 |
| `0x93/0x94/0x95/0x96` 固件升级 | 变砖风险 |
| `BD 2C` 格式化、`BD 25` 清配置、`Device/ResetAll` | 破坏性 / 语义不清 |
| 全部声音相关功能 | 用户约定暂缓。设备自带喇叭，**手机静音无效**：必须先 `python3 scripts/minitoo.py mute`（`0x08 00` + `0x09` 回读为 `00`），并把闹钟/白噪声/番茄钟各自的音量字段写 0 |

## 已完成基线（勿重复验证）

- [x] 帧编解码 / ACK 解析 / RFCOMM 分片重组
- [x] 亮度 `Channel/SetBrightness`
- [x] 屏幕开关与查询 `BD 2F 00/01/02`
- [x] 时间同步 `0x18`
- [x] 设备信息同步 `BD 2B 00`、存储状态 `Device/GetStorageStatus`
- [x] 静态图像 **160×128**（`0x8B` + `BD 31`），方向与通道顺序已确认
- [x] 多帧动画 + 真实 GIF/视频输入（`0x8B`）
- [x] `0x8B` 分片重传（故障注入验证）+ 节流提示 `BD 13`
- [x] 表盘切换 `Channel/SetClockSelectId`（需先登记表盘列表）
- [x] 表盘内部 ID 读写 `Channel/ResetClock` / `BD 2A`
- [x] 系统配置 `Sys/SetConf`（**整份覆盖语义**）+ `Sys/DevUpdateConf` 回读
- [x] 工具类 `0x71`/`0x72`（秒表 / 记分板 / 噪音检测 / 倒计时）读回与写入
- [x] 定时开关 `0x1F` 8 槽、`TimePlan/*`、`Alarm/Set`、`WhiteNoise/*`
- [x] 天气 `0x5D`、相簿 `0x8F`（JPEG + 前导帧 + 文件头）
- [x] 歌词外观 `Lyric/GetConfig` / `SetConfig`（写后可回读）
- [x] **「更多」页全量摸底**：22 个入口逐个打开，确认无遗漏功能（实验 25）
- [x] `0x6A` 炫音工厂进出、`0xA0` 趣味游戏列表进出
- [x] **Rust core 实机冒烟**：`crates/minitoo-cli` 用真实 RFCOMM 驱动 `divoom-core`
      （静音回读 / 音量 / 屏幕 / 8 个工具槽 / `Lyric/GetConfig` / 恢复表盘，2026-12-11 通过）
- [x] 频道配置 `Channel/SetConfig`
- [x] 三种显示态的恢复配方（轮播：`0x9F` + `SetClockSelectId`；无信号：仅 `SetClockSelectId`；兜底：36 帧重放）
- [x] App 连接序列 36 帧还原与重放（已脱敏）

---

## A. 高可见价值

### A1 歌词显示 `Lyric/*` — ✅ 已完成（实验 16 + 17 + 18，原生注入已打通）

> 歌词**文本**通道已确定：AVRCP Target 的 **Title 属性**（实验 18）。
> **原生注入已实机验证**（实验 18.6）：伪造音频文件的 `title` 标签 → 手机 QQ 音乐播放 → 设备显示文字，且随文件切换变化。
> Mac 侧不可行（macOS 不作为 AVRCP Target 应答该设备）；`scripts/lyric_show.py` 画帧方案作为不依赖手机的回退。
- [x] 提取 App 真实下发的载荷（`Lyric/Enter` → `Lyric/GetConfig` → 多次 `Lyric/SetConfig`）
- [x] `Lyric/GetConfig` 回读成功（`Background` / `TextEffect`）
- [x] `Lyric/Enter` + `Lyric/SetConfig{Background}` 背景切换**肉眼确认**
- [x] 发现 `Background=20` → **图片轮播态**（唯一已知的脚本化进入轮播态方法）
- [x] 排查文字通道：`Danmaku/SendBlueText`、`Danmaku/SetBlueConfig`、`Danmaku/SendFace`、`Voice/SendText` **均不渲染**（实验 17.2）
- [x] 确认 App 侧无任何歌词文本解析/推送 → 歌词文字来自设备端音乐
- [x] 确认设备无本地音乐源（`0x07` 返回空列表）
- [x] **监控断线自动重连（实机验证，实验 29）**：SPP 桥断线返回 `Transport` 错误；
      monitor 以 2s→30s 退避重连，每次尝试 6 秒预算，重连后停工具+恢复表盘再续推；
      蓝牙恢复约 13 秒内回到推帧，Ctrl-C 仍能恢复表盘，音量全程未被修改
- [x] LED 文字子系统 `0x86`/`0x87`、`Led/SetText` **同样不渲染**（实验 17.3）
- [x] **替代方案已实现**：文字渲染成 128×128 帧 → `0x8B` 播放
  - `scripts/text_render.swift`（CoreText 渲染器，方向/居中/换行已自检）
  - `scripts/lyric_show.py`（支持 `--lines` / `--lrc`，按时间轴重复帧）
- [x] **实机验证通过**：三句歌词依次显示、中文正常、居中不溢出（`scripts/lyric_show.py`）
- [x] **已定位原生歌词通道（实验 18）**：歌词走 **AVRCP**（L2CAP，非 SPP），
      手机音乐 App 把「当前歌词行」放进 **Title 属性**、真实歌名放进 Artist 属性；设备是 Controller，手机是 Target。
      酷我只给歌名、QQ 音乐给逐行歌词 —— 与用户实测一致。Divoom App 不参与。
- [x] 写了 Mac 侧 L2CAP/AVRCP 桥（`scripts/avrcp_target.swift` + `scripts/test_avrcp.py`）
- [x] **Mac 侧原生注入判定不可行**（实验 18.5）：
      - 设备只在有 **A2DP 音频会话**时才主动建立 AVRCP 链路；纯 SPP + 歌词模式下 25 秒内不连
      - Mac 主动 `openL2CAPChannelSync` 一律失败（`0xE00002BC`，含已知可用的 PSM `0x0003`，与 PSM 无关）
      - 把 Mac 音频输出切到设备后，用 Music.app 播放伪造文件、以及 Mac 版 QQ 音乐放歌，设备**只有背景、没有文字**
        → macOS 不作为 AVRCP Target 应答该设备（工具：`scripts/set_audio_output.swift`、`scripts/test_lyric_native.py`）
- [x] **原生歌词注入成功（手机侧，实验 18.6，用户肉眼确认）**：
      伪造数字静音 m4a 的 `title`/`artist` 标签 → `adb push` → 手机 QQ 音乐播放 → 设备**显示文字且随文件切换变化**
      - 交接工具：`scripts/bt_disconnect.swift`（设备同一时间只接受一路连接）
- [x] **原生歌词播放器（实验 18.7，用户肉眼确认）**：按 `.lrc` 时间轴生成「每行一个静音文件、文件时长=行时长」的播放列表
      （`scripts/lyric_native.py --lrc song.lrc`），手机 QQ 音乐顺序播放 → **设备原生歌词正常显示**
      - 避开限制：QQ 音乐播放中忽略新的 `VIEW` intent（无法脚本化切歌），改用“切歌即换行”
      - 注意：MediaStore `_id` 顺序与文件名不一致，需按名称排序播放
- [ ] 扫描 `Background` 全取值区间，绘制“歌词背景 / 图片轮播”映射表
- 暂缓：真实音乐播放（A2DP 推流）验证设备端歌词解析，遵循 D 节。
- 脚本：`scripts/test_lyric.py`、`scripts/test_text_channels.py`、`scripts/test_led_word.py`

### A2 灯光 / 氛围灯 — ❌ 设备不支持（实验 19）
- [x] `Channel/GetAmbientLight`、`Channel/GetRGBInfo` 回读 → **无应答**
- [x] `Channel/SetAmbientLight`、`Channel/SetRGBInfo` 写入 + 肉眼 → **无应答、无变化**
- [x] `Sys/SetLightFront` / `Sys/SetLightBack`（`Brightness:100`）→ **无应答、无变化**
- [x] `0x24 SPP_SYSTEM_TRY_COLOR`（红/蓝）、`0x45 SPP_SET_BOX_MODE`（COLOR_LIGHT / SPECIAL_LIGHT / TEMPRETURE / SOUND_LIGHT / MUSIC）→ **全部无应答、无变化**
- [x] `0x46 SPP_GET_BOX_MODE` 复核 → 无应答
- 未测：`0x44` / `0x49`（需 PixelBean 编码，属灯光矩阵类设备）；`Sys/SetLightColor`（App 内只有常量、无请求类）；`Sys/SetLogo`（开机画面/音乐，非灯光）
- 验证方式：肉眼（`scripts/scan_lighting.py --take-over`，11 步）
- 结论：MiniToo **无氛围灯硬件**，A2 关闭；扫描末尾 `restore-clock` 成功从歌词背景页恢复到翻页时钟

### A3 文字 / 滚动字幕 — ❌ 无直接文字通道（实验 17.2/17.3 + 20）
- [x] `Sys/GetPixelStyleList` 回读 → 无应答
- [x] `Sys/SetText {StartupText}`、`Sys/SetTextDirection {TextDirection}` → 无应答、无变化（App 内为死代码，非设备绑定）
- [x] **`Sys/SetPixelStyle {StyleId, StylePixelImageId}` → 有可见效果**：设备短暂显示已保存的样式图片后恢复；
      传空 `StylePixelImageId` 无法指定图片，样式列表在服务器侧、设备不回读
- [x] `0x35 SPP_SCROLL [0, mode, speed_lo, speed_hi]`（仅参数）→ 无应答、无变化
- [x] `0x86` / `0x87` LED 文字、`Danmaku/*`、`Voice/SendText`、`Led/SetText` → 均不渲染（实验 17.2/17.3）
- [x] `Channel/GetOnOff`、`Channel/GetNightView` 回读 → 无应答（**仍无显示状态回读**）
- 未测：`0x35` 携带 PixelBean 像素内容的路径（需 `p027c4/h.java` 编码器）
- 验证方式：肉眼（`scripts/scan_text.py --take-over`，10 步）
- 结论：文字只能渲染成帧走 `0x8B`（`scripts/lyric_show.py`）或走 AVRCP 原生歌词（实验 18.6/18.7）；A3 关闭

### A4 自定义表盘 / 用户自定义 — ✅ App 路径已解开（实验 28）
- [x] MiniToo **支持自定义动画**：`Channel/SetCustom` → `BD 30 <FileId>` → 下载/重新编码 → `0xBE`
- [x] 自定义动画1 = `ClockId 984`；本次传输 670 字节 Zstd 显示文件、3 块
- [x] core 已实现 `Session::request_zstd_file` + `Session::send_server_file`，mock 覆盖完整流程
- [x] 独立写入已实现（`minitoo custom-animation`）：自造 `FileId` → `BD 30` 回显 →
      直接发自己的 Zstd 动画，绕开 Divoom 云；**画面已肉眼确认**（实验 31）
- [x] 槽位是**作品列表**：多次 `SetCustom` 累积成多页，按 `SingleGalleryTime` 轮播
      （实测「狗 / 国旗 / 我们生成的四色动画」三页循环）
- [x] 三个前置条件已定位（实验 31）：`984` 必须进 `DeviceGetMyClock` 的 ClockList、
      必须发 `Channel/SetCustomGalleryTime`、工具（倒计时）占屏时选表盘会被忽略
- [x] `CustomId` 无需服务器分配（设备不校验；自造 `777001` 实测可播放），
      默认用 `FileId` 哈希（`device::local_custom_id`）以便重复写入更新同一页
- [x] 槽位尺寸不是固定 64×64：App 的国旗作品是 16×16（`rowCnt=1`/`colCnt=1`）
- [ ] 自定义动画2/3 的 ClockId 逐项确认
- [x] legacy `0x8C/0x8D/0xB1` START 在 MiniToo 静默；`CustomFaceFile` 保留给其它机型，
      **不再据此判断 MiniToo 不支持自定义动画**
- [x] `0x6A` 独立发包坐实：`[00,00,01]` 换到炫音工厂画面、`[00,00,00]` 自行回到时钟
      （第三个字节是开关，不是模式号；无应答，只能靠人眼）
- [ ] `0xA0 [01,01]` 两个字节各自含义未知（推测为「游戏模式 + 进入」）；
      设备回空 ACK，但发包后没观察到可见画面，可能只是 App 侧列表态
- [ ] `BD 11/12/14/16/17`（按键图、按键功能、用户自定义时间、索引）
- 验证方式：协议 + 肉眼；显示效果仍需用户确认

---

## B. 实用功能

### B1 闹钟
- [ ] `Alarm/ListCount`、`Alarm/Get` 回读（设备静默，疑为服务器侧）
- [ ] `Alarm/Set` / `Alarm/Change` / `Alarm/Del` 写入 + 回读
- [ ] 二进制：`0x42 SPP_GET_ALARM_TIME_SCENE`、`0x43 SPP_SET_ALARM_TIME_SCENE`、`0x51 SPP_SET_ALARM_TIME_GIF`
- 备注：`0x42` 已探测无差异，需重新确认

### B2 番茄钟 — ✅ 功能打通（实验 22）；⚠️ 进入后无法用协议退出
- [x] `Tomato/GetList`：同步时设备**主动推送** `{FinishFlag:0}` 索要列表
- [x] `Tomato/ListCount {ListCount}` + `Tomato/SendOneByOne` 写入列表（无 ACK，但生效）
- [x] **`Tomato/Start {TomatoId}` = 进入番茄钟的开关**（设备推 `BD 2A` = 表盘 ID 2）；只写列表屏幕无变化
- [x] `Tomato/FocusAction` → 开始倒计时（实测按我们写的 `WorkTime` 生效）；`Tomato/FocusDone` → 回番茄钟主页
- [x] `Tomato/GetFocusList` 回读 → 无应答
- [x] `Tomato/Set`（16 字段）/ `EditFocus` / `DeleteFocus` / `ListenVolume` — 结构已提取，见 docs/command-schemas.md
- ⚠️ **进入番茄钟后 20 种协议退出尝试全部失败**（含已验证的轮播态/`0x8B` 路径）；**实体「返回」键可退出**（用户实测），断电重启为最后手段
- 脚本：`scripts/test_tomato.py`、`scripts/tomato_exit.py`

### B3 定时计划 — ✅ 实机触发成功（实验 23 + 23.1 + 23.2）
- [x] `TimePlan/GetPlan`：同步时设备**主动推送**（索要计划）
- [x] `TimePlan/ListCount` + `TimePlan/SendOneByOne` 写入（无 ACK，但生效）
- [x] **HCI 抓到 App 真实下发**（实验 23.1）：App 对蓝牙 MiniToo 用的就是 JSON `TimePlan/*`，**不是** `0x56`
- [x] **触发成功**（实验 23.2，用户肉眼确认）：`PlanItemStart/End` 必须是 **0..86400 的当天秒数**
      （之前发 epoch 秒 → 永不触发，这是此前全部失败的根因）
- [x] `PlanItemType`：`0`=表盘（`PlanItemClockId`）、`1`=图片（`PlanItemFileId`）、`6`=弹窗
- [x] `PlanItemCycle` = 7 个 `{"Week":bool}`，与 `0x56` 的周期掩码 `hex2To10` 同源
- [x] `0x57 SPP_GET_TIME_MANAGE_CTRL` 全程无应答，不是必需的开启步骤
- [x] 备选路径 `0x56 SPP_SET_TIME_MANAGE_INFO` 编码器已实现（`scripts/plan_0x56.py`），但未观察到效果 → 降级为旧/备选
- 脚本：`scripts/test_timeplan.py`、`scripts/plan_0x56.py`

### B4 睡眠 / 护眼
- [ ] `Sleep/Get`、`Sleep/Set`
- [ ] `0x40 SPP_SET_SLEEP_TIME`、`0x41 SPP_SET_SLEEP_SCENE`、`0x79 SPP_SET_SLEEP_CTRL_MODE`、`0xAD/0xAE`、`0x22 SPP_EYE_GUARD_INFO`

### B5 自动关机 / 延时关机
- [ ] `0xAC SPP_GET_AUTO_POWER_OFF` 回读
- [ ] `0xAB SPP_SET_AUTO_POWER_OFF`、`Device/GetDelayPowerOff`、`Device/SetDelayPowerOff`、`Sys/SetAPO`
- 备注：也可走已验证的 `Sys/SetConf` `AutoPowerOff`

### B6 设备名称 / 系统亮度
- [ ] `Device/SetName`、`0x75 SPP_SET_DEVICE_NAME`
- [ ] `0x74 SPP_SET_SYSTEM_BRIGHT`（与 `Channel/SetBrightness` 的关系待确认）

### B7 通知（ANCS）
- [ ] `0x50 SPP_SET_ANDROID_ANCS`、`0x3C SPP_SET_ANCS_NOTICE_PIC`、`0x84 SPP_RESET_NOTIFICATIONS`、`BD 27`

### B8 工具 / 温度 / 天气
- [x] `0x5D` 天气写入、`0x71 SPP_GET_TOOL_INFO`、`0x72 SPP_SET_TOOL_INFO`（见已完成基线）
- [ ] `0x59 SPP_GET_DEVICE_TEMP_INFO`、`0x5E/0x5F/0x73`
- [ ] `Weather/SendCurrent`、`Weather/Send5Days`、`Weather/SearchCity`

### B9 留言 / 涂鸦
- [x] 温馨留言：Maestro 实抓完整链路（`Voice/Upload` → `BD 29` → `0xBE` AAC → `Voice/Marked`）；
      `0x7E`/`0x7F` 是 legacy，MiniToo App 不走。core 已实现 `ServerFile`，未独立重放录音

### B10 场景 / 律动
- [ ] `0xA2 SPP_GET_SCENE`（已探测无差异，需重新确认）、`0xA3/0xA4`
- [ ] `0xB6 SPP_MODIFY_RHYTHM_ITEMS`、`0xB7 SPP_SET_RHYTHM_GIF`

### B11 绘图板（设备端交互）
- [ ] `0x58 SPP_DRAWING_PAD_CTRL`、`0x5A SPP_DRAWING_PAD_EXIT`
- [ ] `0x5B SPP_DRAWING_ENCODE_PIC`、`0x5C SPP_DRAWING_ENCODE_PLAY`
- [ ] `0x6B/0x6C/0x6D/0x6E/0x6F`、`0x3A/0x3B`
- 备注：`0x5A` 曾测试对回表盘无效

### B12 游戏 / 互动
- [x] `0x17 [gameId]` 进入、`0x21 [gameId]` 按键抬起（ID 1–16，设备端渲染）
- [ ] `0x34 SPP_SAND_PAINT_CTRL`、`BD 21 SPP_SECOND_TOUCH`

### B13 字体 / 文件信息
- [ ] `BD 2D SPP_SECOND_GET_FONT_INFO`、`0x7C SPP_LED_UPDATE_FONT_INFO`
- [ ] `BD 28/29/30/37/38/3A`（各类解码文件信息）

### B14 多设备 / 外设
- [ ] `0x77 SPP_SET_MUL_DEVICE_CTRL`、`0x89 SPP_SET_PERIPHERALS_DEVICE_CTRL`

---

## C. 未解决的老问题

### C1 `0x8F` 照片 / 相册指定图片显示 — ✅ 已完成（实验 24.7）

> HCI 逐字节实测：前导帧 `00+len:u32LE`、块 `01+len:u32LE+index:u16LE+256B`，
> 内容为 `1f 01 <speed:u16BE> 08 0a <len:u32BE>` + JPEG。用户确认设备进入相册轮播。
> **修正：面板是 160×128，不是 128×128。** 脚本 `scripts/send_photo.py`。

- [x] 前导帧 + 分块格式
- [x] 显示文件头（格式码 `0x1F`、速度、`rowCnt/colCnt`、数据长度）
- [x] 实机验证画面（进入相册轮播）
- [ ] 相册内多张图与轮播顺序（`groups`/`groupIndex` 多组场景）

### C2 其他显示文件格式
- [ ] 依据 `BD 28/29/30/37/38/3A` 判断设备支持哪些解码文件类型

---

## D. 声音相关（暂缓）

> 用户已明确暂停。实验 34 在 `1/15` 播放短音，用户未听清，未确认面板是否随音变化。不要主动补测、提高音量或把 `0x6A` 当作音乐律动。只有用户重新明确要求后再按 AGENTS.md §3.1 操作。

- [ ] 音乐播放控制：`0x07/0x08/0x09/0x0A/0x11/0x12/0x47/0x7D/0xB4/0xB8/0xB9`、`BD 32/34/36`
- [ ] FM 收音机：`0x60/0x61/0x63/0x64/0x67/0x68/0x69/0x70`
- [ ] 语音 / 麦克风：`0x1C`、`0x20`、`0xA1–0xA9`、`0xBB`、`BD 1D/1E/20`
- [ ] 提示音：`Sys/SetNotifySound`

---

## E. 危险 / 不做

> 仅记录，默认永不执行。

- [ ] `0x93/0x94/0x95/0x96` 固件升级（变砖风险）
- [ ] `BD 2C SPP_SECOND_DEVICE_FORMAT_FLAG`（格式化）
- [ ] `BD 25 SPP_SECOND_CLEAR_SYS_CFG`（清配置，语义不清）
- [ ] `Device/ResetAll`、`Device/DeleteResetAll`（恢复出厂）

---

## 收尾项

- [x] **Rust core**：帧编解码、ACK、显示/照片/服务器文件分片与重传、JSON 命令、
      表盘/配置、时钟恢复、纯 Rust 渲染器；实机冒烟 + 黄金测试 + Python 差分全部通过
- [x] **T3 有状态假设备**：`MockDevice` 支持 START ACK、索引跳变重传、设备主动推请求、
      延迟/丢 ACK/拒绝 START/断线注入
- [x] **纯 Rust ASCII 桌宠动画（实验 32）**：`minitoo mascot` 基于 `0x8B` + 5×7 像素字体实现
      独立猫/鼠双控制器全屏追逐动画（侧面造型、慢半拍 `? → 转身 → !` 反应、全图乱窜、绝路穿墙、防重叠），
      单测与实机目视确认通过
- [x] 监控自动重连实机验证（实验 29）：主动切断/恢复蓝牙，确认 2s→4s→8s 退避重连、恢复时钟、约 13 秒内续推且音量不变
- [x] **macOS 菜单栏 App MVP（`apps/macos/`）**：SwiftUI `MenuBarExtra` + 单连接托管状态机 + `./apps/macos/build-app.sh`
      自包含打包 `Undivoom.app`（内置 `minitoo` + `spp_bridge`）；支持状态回读（`status`）、模式切换、亮度/亮息屏、硬静音、停工具与优雅退出恢复表盘
- [x] macOS 表盘切换：等待蓝牙桥写完末帧再退出，去掉工具探测与重复表盘列表（实验 33）
- [x] 新版 App 内置 CLI 实机目视确认：`984` 动画轮播 → `996` 翻页时钟（实验 33）
- [x] 直接点击新版菜单栏「自定义动画」和「翻页表盘」复测双向切换（用户确认）
- [x] 「混音画面」明确仅切显示，再点退出回翻页时钟；实验 34 已验证最低档音量与恢复静音
- 混音听感与律动验证移入 D 节暂缓；客户端开发顺序见[下一步](#下一步)。
