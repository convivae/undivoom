# 命令清单（反编译提取，供客户端实现参考）

来源：`com.divoom.Divoom.http.HttpCommand`。App 一共定义了 **498** 条命令字符串，
但**设备端只处理其中一个很小的子集**——其余是 App ↔ 官方服务器。

## 1. 关键认知：三条不同的链路

| 链路 | 谁处理 | 例子 |
| --- | --- | --- |
| App ↔ 服务器（HTTP） | 官方后端 | `Channel/GetClockList`、`Memorial/Get`、`Weather/SearchCity` |
| App → 设备（JSON over SPP） | 设备固件 | `Device/GetStorageStatus`、`Channel/SetBrightness` |
| App → 设备（二进制 over SPP） | 设备固件 | `0x8B` 显示、`0x71/0x72` 工具、`0x1F` 开关机 |

**大多数**发给设备的 JSON 来自 `HttpCommand.DeviceAndServerCmd`，但并非全部：
温馨留言的 `Voice/Upload` 是页面直接通过 SPP 发送的，不在这个白名单里。
即使如此，MiniToo 固件也只应答其中一小部分——见 §3。

## 2. 设备侧白名单（50 条，`scripts/device_json_cmds.json`）

```text
AidSleep/Exit            AidSleep/Play
Alarm/Listen             Alarm/ListenVolume
Channel/ExitNightPreview Channel/GetAmbientLight
Channel/GetEqPosition    Channel/GetOnOffScreen
Channel/GetRGBInfo       Channel/OnOffScreen
Channel/Set5LcdChannelType   Channel/Set5LcdWholeClockId
Channel/SetAmbientLight  Channel/SetBrightness
Channel/SetClockSelectId Channel/SetEqPosition
Channel/SetNightPreview  Channel/SetProduceTime
Channel/SetRGBInfo       Danmaku/RandomFace
Danmaku/SendText         Device/GetStorageStatus
Draw/ExitSync            Draw/SendByLcdIndex
Draw/SetInfo             Draw/SetSpeedMode
Google/EnterCalendar     Mixer/Set
Mixer/SetNew             Mixer/Start
Mixer/Stop               Outlook/EnterCalendar
Photo/DeletePhoto        Photo/DevicePhotoToAlbum
Photo/PlayAlbum          Photo/RemovePhotoFromAlbum
Photo/SetAlbumCover      Playlist/SendDevice
Tomato/Listen            Tomato/ListenVolume
Tomato/Start             Tools/GetNoiseStatus
Tools/GetScoreBoard      Tools/GetStopWatch
Tools/GetTimer           Tools/SetNoiseStatus
Tools/SetScoreBoard      Tools/SetStopWatch
Tools/SetTimer           Voice/SendText
```

## 3. MiniToo 实际应答的 JSON 命令（实测）

逐个探测 50 条白名单后，只有一条会回 JSON；后续实验又确认了第二条：

| 命令 | 应答 |
| --- | --- |
| `Device/GetStorageStatus` | `{"Command":"Device/GetStorageStatus","Full":0}` |
| `Lyric/GetConfig` | `{"Command":"Lyric/GetConfig","Background":N,"TextEffect":N}` |

白名单里其余 `Tools/Get*`、`Channel/GetOnOffScreen`、`Channel/GetAmbientLight`、
`Channel/GetRGBInfo` 等静默无应答，补 `DeviceId` 字段也一样。

白名单之外还有两条实际发送路径：温馨留言发送 `Voice/Upload`，设备回 `BD 29`
要求传文件，传输后回 `Voice/Marked`；自定义动画发送 `Channel/SetCustom`，设备回
`BD 30` 要求传 Zstd 文件（见 `protocol-spec.md` §3.5 / §3.7）。

**推论**：

- MiniToo 是「新式」固件，工具类状态走**二进制** `0x71`（已实测可用），
  JSON 的 `Tools/Get*` 只是给其它机型留的；
- 屏幕开关走 `BD 2F`（二进制），不是 `Channel/GetOnOffScreen`；
- 亮度设置走 `Channel/SetBrightness`（JSON，已实测），但没有对应的读回。

## 4. 复刻时该用哪条

| 需求 | 用这个 | 不要用 |
| --- | --- | --- |
| 读存储 | `Device/GetStorageStatus` | — |
| 设亮度 | `Channel/SetBrightness` | `0x74` |
| 切表盘 | `Channel/SetClockSelectId` | — |
| 屏幕开关 | `BD 2F 00/01/02` | `Channel/OnOffScreen` |
| 工具状态 | `0x71 [type]` | `Tools/Get*` |
| 工具设置 | `0x72 [type, on, …]` | `Tools/Set*` |
| 显示图片 | `0x8B`（128/160×128）或 `0x8F`（相簿） | — |
| 系统配置 | `Sys/SetConf` + `Sys/DevUpdateConf` | `Sys/GetConf` |
| 定时计划 | `TimePlan/*`（当天秒数） | `0x56` |
| 闹钟 | `Alarm/Set`（epoch 秒） | `0x42/0x43` |
| 开关机计划 | `0x1F` | `PowerOn/Set` |
| 白噪声 | `WhiteNoise/Get` / `Set` | — |
| 天气 | `0x5D` | `Weather/*` |
| 相簿播放 | `0x8F`（上传即进轮播）+ `Photo/PlayAlbum` | — |

## 5. 只在服务器侧、不要浪费时间探测的

`Channel/GetClockList`、`Channel/Store*`、`Cloud/*`、`Community/*`、`Forum/*`、
`Memorial/*`（除 `Del`）、`Playlist/Get*`、`Tag/*`、`User/*`、`Vision/Get*`、
`Discover/*`、`Mall/*`、`Lottery/*`、`Manager/*`、`Message*`。

这些命令设备固件不会理，探测它们只会得到静默。
