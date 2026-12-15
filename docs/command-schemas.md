# 各功能载荷结构（源码提取）

从 `@JSONField(name = "...")` 反编译提取，是 App 组装 JSON 时的**字段全集**。
用途：写客户端时不用再翻反编译代码。

状态标记：

- **设备** = 实测设备会处理
- **仅服务器** = 设备静默无应答，服务端逻辑
- **源码** = 只从源码确认，未实机

⚠️ 声音相关功能一律**未在实机触发**（用户要求避免设备发声）。它们的结构是源码结论。

---

## 1. 相册 / 相簿 `Photo/*`

### 相册配置 `Photo/SetAlbumConfig`（设备静默，仅服务器）

```text
ClockId, ParentClockId, ParentItemId, DisplayOrder, FillFrame, FrameBackground,
ReversePhotoOrder, ShowClock, ShowTitle, ShowWeather, SlideshowSpeed,
SlideshowTheme, SubSlideshowTheme, VideoAutoMute, VideoAutoPlay,
VideoPlayBack, VideoVolume
```

`Photo/GetAlbumConfig` 用 `ClockId, ParentClockId, ParentItemId` 查询。
`Photo/SetAlbumCover { ClockId, FileId, PhotoId }`。

**实测：这些 JSON 设备全部静默。** 相册的真实行为由 `0x8F` 显示文件头里的
`speed:u16BE`（毫秒）决定，不是这里的 `SlideshowSpeed`。

### 加照片 `Photo/AddToAlbum`

```text
ClockId, FileName, PhotoFlag, PhotoHeight, PhotoWidth, PhotoX, PhotoY,
PhotoIndex, PhotoTotalCnt, PhotoTitle, PreviewFileName, SendTime, TakingTime
```

### 相册时钟

`Photo/PlayAlbum { AlbumId }`、`Photo/ChangeScaling { FillFrame }`、
`Photo/DevicePhotoToAlbum`、`Photo/RemovePhotoFromAlbum`、`Photo/DeletePhoto`、
`Photo/DeleteAlbum`、`Photo/RenameAlbum`、`Photo/GetPhotoList`。

设备侧真正生效的是 `0x8F`（见 protocol-spec §3）。

---

## 1.1 自定义动画 `Channel/SetCustom`（设备）

```text
Command, ClockId, CustomId, CustomPageIndex, FileId, AuthorId, GalleryId,
DeviceId, DevicePassword, Language, LcdIndependence, LcdContext, PageIndex,
ParentClockId, ParentItemId, Token, UserId
```

实测 `ClockId=984` 对应「自定义动画1」。设备回 `BD 30 <FileId>` 后，App 下载
服务器文件、重新编码为 Zstd 显示文件，再用 `0xBE` 传回（见 protocol-spec §3.5）。

槽位尺寸由文件头决定，**不是固定 64×64**：App 的狐狸作品是 64×64（`rowCnt=4`/`colCnt=4`），
国旗作品是 16×16（`rowCnt=1`/`colCnt=1`）。
`FileId` 会被原样回显，所以自造一个 id 也能拿到 `BD 30`，随后直接发送自己的字节
（`device::set_custom_json`，CLI `minitoo custom-animation`）。

写完后必须再发下面这条，否则画面上只有占位图，不会轮播：

```text
Command, ClockId, CustomId, SingleGalleryTime, GalleryShowTimeFlag, SoundOnOff,
Language, LcdIndependence, LcdIndex, PageIndex, ParentClockId, ParentItemId,
DeviceId, DevicePassword, Token, UserId
```

`SingleGalleryTime` 是每个作品的停留秒数（App 可选 播放一次/3/5/10/15/30/60s），
`GalleryShowTimeFlag` 实测为 `0`。设备按此在槽内**多页作品**之间循环。

判据：`CustomId` 由服务器分配，但**设备不校验**（自造 `777001` 实测可播放）；
CLI 默认用 `FileId` 的哈希（`device::local_custom_id`），重复写入更新同一页。

---

## 2. 炫音工厂 `Mixer/*`（声音，源码）

| 命令 | 字段 |
| --- | --- |
| `Mixer/Start` | （无） |
| `Mixer/Stop` | （无） |
| `Mixer/Set` | `Mode, OnOff, ButtonSelect` |
| `Mixer/SetNew` | `Mode, MusicIndex` |

`Mode` = 音效模式编号，`MusicIndex` = 曲目索引，`ButtonSelect` = 面板按键选择。
设备端渲染律动画面（`0xB6 SPP_MODIFY_RHYTHM_ITEMS`、`0xB7 SPP_SET_RHYTHM_GIF` 是二进制侧）。

---

## 3. 助眠 / 白噪声

### 助眠 `AidSleep/*`（声音，源码）

| 命令 | 字段 |
| --- | --- |
| `AidSleep/Add` | `Type, SleepId, Name, FileId, AudioType, VideoType, Language` |
| `AidSleep/Delete` | `SleepId, Type` |
| `AidSleep/GetAllList` | `Type` |
| `AidSleep/GetMyList` | `Type` |
| `AidSleep/Play` | `SleepId, Type` |
| `AidSleep/Exit` | （无） |
| `AidSleep/Progress` | `Progress` |

### 睡眠场景 `Sleep/Get` / `Sleep/Set`（源码）

```text
Sleep/Set: Brightness, ChannelIndex, Color, Minute, Mode, Scene, ShowTime, Status, Volume
Sleep/Test: Brightness, Color, Scene, Volume
```

二进制对应 `0x40 SPP_SET_SLEEP_TIME`、`0x41 SPP_SET_SLEEP_SCENE`、`0x79 SPP_SET_SLEEP_CTRL_MODE`。

### 白噪声 `WhiteNoise/*`（设备）

```json
{"Command":"WhiteNoise/Get"}
{"Command":"WhiteNoise/Set","EndStatus":0,"OnOff":0,"Time":15,
 "Volume":[0,30,0,0,0,0,0,0]}
```

`EndStatus`：0 = 结束后待机，1 = 结束后关机。`Time` 分钟。`Volume` 8 声道。

---

## 4. 闹钟 `Alarm/*`

已有 `Alarm/Set` 全字段样例（见 protocol-spec §7）。

### 试听 `Alarm/Listen`（声音，源码）

```text
Alarm/Listen       { SoundType, StartFlag, Volume }
Alarm/ListenVolume { Volume }
```

`SoundType` 与 `Alarm/Set` 的 `SoundType` 同值域；`StartFlag` 1 = 播放 / 0 = 停止。

⚠️ `Alarm/Listen` 会让设备**立刻出声**，测试前必须 `minitoo.py mute`。

---

## 5. 番茄钟 `Tomato/*`

已实测：`Tomato/Start { TomatoId }` 进入画面，`FocusAction`/`FocusDone` 控制倒计时，
`Tomato/ListCount` + `SendOneByOne` 下发列表。**协议无法退出番茄画面，需按设备物理返回键。**

### `Tomato/Set` 全字段（源码）

```text
TomatoId, TomatoName, TomatoExplain, TargetDate, EstimateTime, FinishFlag,
WorkTime, ShortRestTime, LongRestTime, TimeCyclerType, ImageFileId,
SoundOnOff, SoundSystem, SoundType, SoundVoiceFileId, SoundVolume
```

### 焦点操作（源码）

```text
Tomato/FocusAction { TomatoId, StartTime, EndTime, FocusTime }
Tomato/FocusDone   { TomatoId, StartTime }
Tomato/Listen      { SoundType, StartFlag, Volume }
Tomato/ListenVolume{ Volume }
Tomato/EditFocus   （编辑单个专注段）
Tomato/DeleteFocus
Tomato/Delete      { TomatoId }
```

---

## 6. 游戏 `Game/*` + 二进制

| 命令 | 字段 |
| --- | --- |
| `Game/Enter` | `GameId` |
| `Game/Play` | （游戏内状态上报） |
| `Game/Exit` | （无） |

二进制侧：

```text
0x17 [gameId]   进入游戏（SPP_SEND_GAME_CTRL_INFO）
0x21 [gameId]   按键抬起（SPP_SEND_GAME_CTRL_KEY_UP_INFO）
0x34 [...], BD 21   沙画 / 触摸
```

游戏 ID 1–16（`icon_game_g_1..16`），画面完全由**设备端渲染**，手机只负责
`0x17`/`0x21` 和服务器记分。`GameModel` 走服务器记录成绩。

---

## 7. 智能提醒 `Vision/*`

| 命令 | 字段 |
| --- | --- |
| `Vision/Add` | `VisionId, VideoFileId, ImageSmallFileId` |
| `Vision/Remove` | `VisionId` |
| `Vision/SetCover` | `ClockId, CoverFileId` |
| `Vision/SetOneDuration` | `OneDuration` |
| `Vision/SetDisplayTime` / `GetDisplayTime` | 显示时段 |

设备侧白名单里只有 `Vision/Remove`、`Vision/SetDisplayTime`、`Vision/SetOneDuration`，
但实测设备静默——实际操作应走表盘渲染。

---

## 8. 纪念日 `Memorial/*`

```text
Memorial/Set   { MemorialId, MemorialName, MemorialDay, MemorialTime,
                 MemorialMoon, ImageFileId, LcdImageArray, RecordFileId }
Memorial/Del   { MemorialId }
Memorial/Get, Memorial/ListCount, Memorial/SendOneByOne
```

`MemorialDay` / `MemorialTime` 是纪念日日期与时间；`MemorialMoon` 为农历标记。
设备侧白名单只有 `Memorial/Del`，其余为服务器 + 表盘渲染。

---

## 9. 关机与延时关机

| 命令 | 字段 | 状态 |
| --- | --- | --- |
| `Device/SetDelayPowerOff` | `DelayPowerOff` | 源码 |
| `Device/GetDelayPowerOff` | （无） | 实测静默 |
| `Sys/SetAPO { AutoPowerOff }` | 0 = 永不 | 已被 `Sys/SetConf` 覆盖 |
| `0xAB/0xAC` | 二进制版 | 未测 |

日常关机计划用 `0x1F`（8 槽，已实测全字段）。

---

## 10. LED 文字 `Led/*`（MiniToo 不渲染）

```text
Led/SendData      { LedData }
Led/SetText       { Text, TextSpeed }
Led/SetTextSpeed  { speed }
```

实验 17.3 已实测：MiniToo **不渲染**这条文字通道。
文字只能用 `0x8B` 画帧或 AVRCP 标题。

---

## 11. 定时开关 / 定时计划

| 路线 | 命令 | 状态 |
| --- | --- | --- |
| 开关机计划 | `0x1F` | ✅ 实测全字段 |
| 开关机计划（JSON） | `PowerOn/Set`、`PowerOn/GetList` | 实测静默 |
| 定时切换 | `TimePlan/Set`、`SendOneByOne`、`ListCount`、`Close`、`Del`、`Change` | ✅ 实测触发 |
| 定时切换（JSON 请求体） | `IsEnable, PlanID, PlanItem, PlanName` | 源码 |

**`PlanItemStart`/`PlanItemEnd` 是当天秒数，不是 epoch 秒。**
