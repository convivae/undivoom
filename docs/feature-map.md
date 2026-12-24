# App 功能 → 协议总表（复刻用）

来源：Maestro 驱动 App UI + logcat（`writeWifiJson` 完整 JSON、`octopus.SppDecodeHolder` 设备回帧）
+ HCI 抓包 + 反编译源码。标注说明：

- **实测** = 本轮抓到真实帧或源码逐行核对过
- **仅网络** = App 只发 HTTP 到服务器，设备侧靠连接时的推送
- **未测** = 未触发或需要特殊条件

macOS 客户端的打包、离线验证与换设备步骤见 [macOS 构建指南](../apps/macos/README.md)。离线预览不代表面板显示已验证。

## 1. 设备设置（设备 → 设备设置）

打开页面**不发任何帧**；每项改动都会**整份重发** `Sys/SetConf`（33 字段，722 字节），
因此**必须先读缓存再改单字段**，否则未写字段会被清零。

| UI 项 | `Sys/SetConf` 字段 | 状态 |
| --- | --- | --- |
| 光亮度 | （走 `Channel/SetBrightness`） | 实测 |
| 锁屏 | `LockScreenTime`（秒，实测 600） | 实测 |
| 边框 | `ScreenProtection` | 源码映射 |
| 开机图案 | `StartupFileId` | 源码映射 |
| 默认表盘 | `StartUpClockId` / `StartUpClockOnOff`（走 `Channel/SetConfig`） | 实测 |
| 提示音 | `NotificationSound` | 实测字段 |
| 24 小时 | `Time24Flag` | 实测（改为 1 = 24h） |
| 设备语言 | `Language`（1 = 简体中文） | 实测 |
| 日期格式 | `DateFormat` | 实测字段 |
| 温度 | `TemperatureMode`（0 = °C，1 = °F） | 实测 |
| 蓝牙自动回连 | `BluetoothAutoConnect` | 实测 |
| 开关机音量记忆 | `OnOffVolume` | 实测字段 |
| 摇一摇 | `GyrateAngle`（该机不支持，`DevUpdateConf` 不回读） | 源码映射 |
| 自动投屏 | `HighLight` | 源码映射 |
| 自动关机 30Min/1H/3H/6H/12H/Never | `AutoPowerOff`（0 = Never） | 实测字段 |
| 清除内置存储数据 | `BD 2C` 类，**破坏性，未测** | — |

其它已知字段：`ColorTemp`、`DeviceAutoUpdate`、`DisableMic`、`Latitude`/`Longitude`、
`LcdImageArray`(5)、`LocationCityId`、`LocationMode`、`MirrorFlag`、`ShowGrid1632`、
`SoundEffectMode`、`TimeZoneMode`/`TimeZoneName`/`TimeZoneValue`、`WhiteBalanceR/G/B`、`Wind`。

## 1.1 表盘 → 我的表盘 → 自定义动画

macOS「翻页表盘」/「自定义动画」快捷键分别固定选 `996` / `984`，不受下拉框影响。实验 33：用户目视确认 App 内置 CLI 和菜单栏按钮均能在动画轮播与翻页时钟之间切换。

| UI 项 | 协议 | 状态 |
| --- | --- | --- |
| 自定义动画1（`ClockId=984`） | `Channel/SetCustom` → `BD 30 <FileId>` → `0xBE` Zstd 文件 → `Channel/SetCustomGalleryTime`；可跳过服务器自己发字节（尺寸自由，16×16 与 64×64 均已实测） | ✅ 实测：自造 `CustomId` 的作品与社区作品一起轮播 |
| 自定义动画2/3 | 同一路径，槽位待逐项确认 | 📦 |

legacy `0x8C/0x8D/0xB1` 在 MiniToo 上静默，但不代表自定义动画功能不存在。

## 2. 更多 / 设备功能 → 全部入口

状态含义：**✅ 实测**（发送 + 应答 + 画面/效果确认）· **📦 结构**（载荷字段已从源码提取，
未触发）· **🖥 仅服务器**（设备静默）· **❌ 设备不支持**

| 入口 | 协议 | 状态 |
| --- | --- | --- |
| 像素涂鸦 | `BD 31` + `0x8B` Zstandard 160×128 RGB888 | ✅ |
| AI 绘画 | 服务器生成 → 同 `0x8B` | 🖥 |
| 番茄时钟 | `Tomato/Start` + `FocusAction`/`FocusDone` | ✅（协议无法退出） |
| 相簿 | `0x8F`：前导帧 + JPEG + 10 字节文件头 | ✅（上传即进轮播） |
| 歌词显示 | `Lyric/Enter`/`GetConfig`/`SetConfig`；文字走 AVRCP Title | ✅ |
| 早安唤醒 | `Alarm/Set`（`AlarmTime` = epoch 秒） | ✅ |
| 音乐 | `0x08/09/0A/0B`、`BD 32/34/36` | 📦 |
| 炫音工厂 | Mac「混音画面」仅发 `0x6A [00,00,01]` / `[00,00,00]`（无应答），不包含 Android 端的乐器、混音与录制 | ✅ 画面开关；实验 34 未确认听感或音乐律动，暂缓 |
| 温馨留言 | `Voice/Upload` JSON → `BD 29 <id>` → `0xBE` AAC 文件传输 → `Voice/Marked` | ✅（App 实抓，未独立重放） |
| 白噪声 | `WhiteNoise/Get` / `Set{EndStatus,OnOff,Time,Volume[8]}` | ✅ |
| 定时开关 | `0x1F` 8 槽 | ✅ |
| 时间安排 | `TimePlan/*`（`PlanItemStart/End` = 当天秒数） | ✅ |
| 纪念日 | `Memorial/Set` / `Del`（11 字段） | 📦 |
| 趣味游戏 | **列表进出：`0xA0 [01,01]` / `[00,00]`**（回 `04 A0 55`）；进入具体游戏 `0x17 [gameId]` / 抬键 `0x21 [gameId]`，ID 1–16 | 📦（`0xA0` 可见效果未确认） |
| 像素填色 | `0x8B`（带模板） | ✅（同像素涂鸦链路） |
| 编辑 | 仅改「更多」页布局，无设备帧 | 🖥 |
| 秒表 | `0x72 [0, on]`；回读 `0x71 [0]` → `[0, running]` | ✅ |
| 记分板 | `0x72 [1, on, red:u16LE, blue:u16LE]`；回读 6 字节 | ✅（会持续鸣叫） |
| 噪音检测 | `0x72 [2, on]`；回读 `[2, on]` | ✅（会持续鸣叫） |
| 倒计时 | `0x72 [3, on, 分, 秒]`；回读 `[3, flag, 分, 秒]` | ✅ |
| 智能提醒 | `Vision/*`（设备侧仅 Remove / SetDisplayTime / SetOneDuration） | 📦 |
| 天气预报 | `0x5D`（连接时推送） | ✅ |
| 私密聊聊 | 服务器聊天 | 🖥 |
| 助眠 | `AidSleep/*` + `Sleep/Set` | 📦 |
| LED 文字 | `Led/*` | ❌ 不渲染 |

### 通用结论

- **MiniToo 固件实测只有两条 JSON 查询会应答**：`Device/GetStorageStatus`
  （→ `{"Full":0}`）和 `Lyric/GetConfig`（→ `{"Background":N,"TextEffect":N}`）。
  其余 `Get*`（含 `Channel/GetOnOffScreen`、`Tools/Get*`、`Photo/GetAlbumList`）全部静默，
  读回要走二进制（`BD 2F`、`0x71`、`Sys/DevUpdateConf`）。
- **页面打开时通常不发帧**：22 个入口里只有 5 个在打开时发了独有命令，
  其余要等用户真正操作。详见 [protocol-spec.md §10](protocol-spec.md#10-app-页面级流量特征hci-实测实验-23)。
- App 约每 20–40 秒**重发整套握手**，测「某操作发了什么」时必须先扣掉这个周期基线。
- 相册的轮播间隔由 `0x8F` 文件头 `speed:u16BE` 控制；`Photo/SetAlbumConfig` 的
  `SlideshowSpeed` 设备不理。
- 面板 **160×128**，`rowCnt/colCnt = 像素/16`（8/10）。黑框是物理边框。

## 3. 连接时设备主动索要 / App 主动下发

设备在 `BD 2B 00` 后推送，App 逐条回答（完整 JSON 均已抓到）：

| 顺序 | 内容 |
| --- | --- |
| 1 | `Sys/DevUpdateConf`（10 个可读字段） |
| 2 | `Tomato/GetList {FinishFlag:0}` → App 回 `Tomato/ListCount` + N×`SendOneByOne` |
| 3 | `Channel/DeviceGetMyClock {StartNum,EndNum}` → App 回 `Channel/DeviceGetMyClock {ClockList}` |
| 4 | `TimePlan/GetPlan` → App 回 `TimePlan/ListCount` + N×`SendOneByOne` |
| 5 | `Device/GetFileVersion {FileType:1}` |
| 6 | `0x5D` 天气（`N2(NetTemp)`） |
| 7 | `0x5F`、`0x13`、`0x18` 时间、`0xB0`、`0x1F`、`0x42`、`0xA2`、`0x57`、`0x20`、`0x46`、`0x26`、`0x27`、`0x97`、`0x36`、`0x37`、`0x9B` 等 |

## 4. 复刻优先级建议

1. `Sys/SetConf` 全量读写（读缓存 → 改一项 → 整份写）——设置页全覆盖
2. `Channel/SetClockSelectId` + `0x9F` 恢复配方 —— 显示态控制
3. `0x8B` 显示链路 —— 图片/动画/文字（已基于此实现实机验证的硬件监控 `minitoo monitor` 与 ASCII 猫捉老鼠桌宠 `minitoo mascot`，见 [device-verification.md §实验 32](device-verification.md#实验-32纯-rust-ascii-字符画桌宠动画猫捉老鼠实机验证)）
4. `TimePlan/*`（当天秒数）—— 定时切换
5. `Alarm/Set`（epoch 秒）—— 闹钟
6. `0x1F` —— 开关机计划
7. `0x5D` —— 天气显示
8. `0x71/0x72` —— 秒表/倒计时/记分板/噪音
9. AVRCP 原生歌词 —— 需要手机侧配合
