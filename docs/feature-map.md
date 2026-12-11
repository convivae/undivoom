# App 功能 → 协议总表（复刻用）

来源：Maestro 驱动 App UI + logcat（`writeWifiJson` 完整 JSON、`octopus.SppDecodeHolder` 设备回帧）
+ HCI 抓包 + 反编译源码。标注说明：

- **实测** = 本轮抓到真实帧或源码逐行核对过
- **仅网络** = App 只发 HTTP 到服务器，设备侧靠连接时的推送
- **未测** = 未触发或需要特殊条件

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

## 2. 更多 → 功能入口

| 入口 | 协议 | 状态 |
| --- | --- | --- |
| 像素涂鸦 | `BD 31` + `0x8B`（Zstandard 显示文件，128×128 RGB888） | ✅ 实测（已复刻） |
| AI 绘画 | 服务器生成，回传后同 `0x8B` | 仅网络 |
| 番茄时钟 | `Tomato/ListCount` + `Tomato/SendOneByOne` + `Tomato/Start` + `Tomato/FocusAction`/`FocusDone` | ✅ 实测（不可协议退出） |
| 相簿 | `Photo/Enter` + 图片上传 + `0x8F`/`0x8B` | 部分实测 |
| 歌词显示 | `Lyric/Enter`/`GetConfig`/`SetConfig`；文字走 AVRCP Title | ✅ 实测 |
| 早安唤醒 | `Alarm/Set`（JSON，`AlarmTime` = epoch 秒） | ✅ 实测 |
| 音乐 | 声音类，`0x08/0x09/0x0A/0x0B` + `BD 32/34/36` | 未测（静音约定） |
| 炫音工厂 | 服务器合成 + 声音类 | 仅网络 |
| 温馨留言 | `0x7E SPP_SET_DIVOOM_LEAVE_MSG_GIF`（同一 `p027c4.h` 编码器）+ `Voice/*` JSON | 入口实测，发送未测 |
| 白噪声 | `WhiteNoise/Get` + `WhiteNoise/Set{EndStatus,OnOff,Time,Volume[8]}` | ✅ 实测 |
| 定时开关 | `0x1F`（8 槽开关机计划） | ✅ 实测（字段全解） |
| 时间安排 | `TimePlan/ListCount` + `TimePlan/SendOneByOne`（`PlanItemStart/End` = **当天秒数**） | ✅ 实测触发 |
| 纪念日 | `Anniversary/*`（服务器）+ 表盘渲染 | 未测 |
| 趣味游戏 | `0x17 SPP_SEND_GAME_CTRL_INFO`、`0x21`、`0x34`、`BD 21` | 未测 |
| 像素填色 | `0x8B`（同像素涂鸦，带模板） | 未测 |
| 编辑 | 仅改「更多」页布局，本地偏好 | 无设备帧 |
| 秒表 | `0x72 [0, on]` | ✅ 实测 |
| 记分板 | `0x72 [1, on, red:u16LE, blue:u16LE]` | 源码 + 危险（大声鸣叫） |
| 噪音检测 | `0x72 [2, on]` | 源码 + 危险（大声鸣叫） |
| 倒计时 | `0x72 [3, on, minutes, seconds]` | ✅ 实测 |
| 智能提醒 | `Device/GetStorageStatus` 等 | 入口实测，逻辑未测 |
| 天气预报 | `0x5D SPP_SEND_NET_TEMP_INFO`（连接时推送，结构已解） | ✅ 实测 |
| 私密聊聊 | 服务器聊天 | 仅网络 |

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
3. `0x8B` 显示链路 —— 图片/动画/文字
4. `TimePlan/*`（当天秒数）—— 定时切换
5. `Alarm/Set`（epoch 秒）—— 闹钟
6. `0x1F` —— 开关机计划
7. `0x5D` —— 天气显示
8. `0x71/0x72` —— 秒表/倒计时/记分板/噪音
9. AVRCP 原生歌词 —— 需要手机侧配合
