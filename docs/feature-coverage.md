# MiniToo 功能覆盖盘点

> 目的：列出设备协议里**还有哪些能力没做**，并给出优先级。
> 命令全集来自反编译源码；状态以**运行时证据**为准（`docs/device-verification.md`）。

## 命令全集规模

| 集合 | 数量 | 来源 |
| --- | --- | --- |
| 主命令 `SPPProc$CMD_TYPE` | 150 | `artifacts/decompiled/sources/com/divoom/Divoom/bluetooth/SppProc$CMD_TYPE.java` |
| 扩展子命令 `SPPProc$EXT_CMD_TYPE`（`0xBD`） | 39 | 同目录 `SppProc$EXT_CMD_TYPE.java` |
| 设备侧 JSON 命令（静态可映射） | 22 | `wifi` 请求类 + `HttpCommand` 常量 |
| 设备侧 JSON 命令（运行时观测） | 12 | App 日志 `writeWifiJson` / HCI 抓包 |
| 服务器侧 JSON 命令（不下发设备） | ~240 | `http/request/**` 非 `wifi` 包 |

## 状态标记

| 标记 | 含义 |
| --- | --- |
| ✅ | 已验证（协议 + 肉眼确认显示） |
| 🟢 | 已验证（仅协议/回读，无肉眼或无需肉眼） |
| 🟡 | 已实现但未验证 |
| ⛔ | 已知不支持 / 无应答 |
| 🔇 | 声音相关，按约定暂缓 |
| ⬜ | 未实现 |

## 已完成

| 能力 | 命令 | 状态 |
| --- | --- | --- |
| 帧编解码 / ACK 解析 | 新模式帧、`0x04` | 🟢 |
| 亮度 | `Channel/SetBrightness` | ✅ |
| 屏幕开关 / 查询 | `BD 2F 00/01/02` | ✅ |
| 时间同步 | `0x18` | 🟢 |
| 设备信息同步 | `BD 2B 00` | 🟢 |
| 存储状态 | `Device/GetStorageStatus` | 🟢 |
| 静态图像（128×128） | `0x8B` + `BD 31` | ✅ |
| 多帧动画 / 真实 GIF | `0x8B` | ✅ |
| `0x8B` 分片重传 | `04 8B 55 01 <idx:u16LE>` | 🟢 |
| 分片节流提示 | `BD 13` | 🟢 |
| 表盘切换 | `Channel/SetClockSelectId` + 表盘列表登记 | ✅ |
| 表盘内部 ID 读写 | `Channel/ResetClock`、`BD 2A` | 🟢 |
| 系统配置读写 | `Sys/SetConf` + `Sys/DevUpdateConf` 回读 | 🟢 |
| 频道配置 | `Channel/SetConfig` | 🟢 |
| 退出轮播 / 回到表盘 | `0x9F` + `Channel/SetClockSelectId` | ✅ |
| App 连接序列重放 | 36 帧 | ✅ |
| 音量查询 / 播放状态查询 | `BD 35`、`0x0B` | 🟢 |

## 已知不支持 / 无应答

| 能力 | 命令 | 证据 |
| --- | --- | --- |
| 屏幕旋转 | `BD 23` | 设置与查询均无应答，画面无变化（实验 13.1） |
| 屏幕镜像 | `BD 24` | 同上 |
| 相册列表 / 播放 | `Photo/GetAlbumList`、`Photo/PlayAlbum`、`Photo/GetAlbumConfig` | 无应答 |
| 图库时间读写 | `Channel/GetAlbumTime`、`Channel/SetCustomGalleryTime`、`Channel/SetSubscribeGalleryTime` | 无应答 |
| 连接标志 | `0xAF 01` | 不在 App 连接序列中；曾与意外黑屏相关，**禁用** |
| 设备→App GIF | `0x1E` | 无有用响应，**禁用** |

## 未实现：按功能域

### A. 高可见价值（建议优先）

| 功能域 | 候选命令 | 备注 |
| --- | --- | --- |
| **歌词显示** | `Lyric/Enter`、`Lyric/GetConfig`、`Lyric/SetConfig` | ✅ **已验证**：背景切换可见；`GetConfig` 可回读；`Background=20` 切到图片轮播。歌词**文本**走 **AVRCP Title 属性**（非 SPP）；**已实机验证可注入**：伪造音频文件标签 + 手机 QQ 音乐播放，设备显示文字且随文件切换变化。Mac 侧不可行（macOS 不作 AVRCP Target）。**播放器已实现**：`scripts/lyric_native.py --lrc song.lrc` 生成「每行一个静音文件」的播放列表，手机 QQ 音乐顺序播放即显示原生歌词（实验 18.7 已肉眼确认）；回退方案 `scripts/lyric_show.py`（渲染帧 + `0x8B`） |
| **灯光 / 氛围灯** | `Sys/SetLightFront`、`Sys/SetLightBack`、`Sys/SetLightColor`、`Sys/SetLogo`、`Channel/SetAmbientLight`、`Channel/GetAmbientLight`、`Channel/SetRGBInfo`、`Channel/GetRGBInfo`、`0x44`、`0x45`、`0x46`、`0x49`、`0x24` | ❌ **设备不支持**（实验 19）：写入与回读全部无应答、11 步肉眼均无变化；MiniToo 无氛围灯硬件 |
| **文字 / 滚动字幕** | `Sys/SetText`、`Sys/SetTextDirection`、`Sys/SetPixelStyle`、`Sys/GetPixelStyleList`、`0x35 SPP_SCROLL`、`0x86`、`0x87`、`Danmaku/*`、`Voice/SendText`、`Led/SetText` | ❌ **无直接文字通道**（实验 17.2/17.3 + 20）：全部无应答；仅 `Sys/SetPixelStyle` 有可见效果（短暂显示设备已保存的样式图片后恢复，无法指定图片）。文字需渲染成帧走 `0x8B` 或走 AVRCP 原生歌词 |
| **自定义表盘 / 用户自定义** | `0x8C`、`0x8D`、`0x8E`、`BD 11/12/14/15/16/17`、`0xB1 SPP_SET_USER_GIF` | ⏸ **只读路径关闭**（实验 21）：`0x8E`、`BD 15`、`BD 28/29/2D/30/37/38/3A`、`0x97`、`0x9B`、`Device/GetFileVersion` 全部无应答；写入侧格式未知且无回读可校验，暂缓 |

### B. 实用功能
| **番茄钟** | `Tomato/ListCount`、`Tomato/SendOneByOne`、`Tomato/Start`、`Tomato/FocusAction`、`Tomato/FocusDone`、`Tomato/GetList`、`Tomato/GetFocusList` | ✅ **已打通**（实验 22）：列表写入 + `Tomato/Start` 进入番茄钟（表盘 ID 2）+ 倒计时可控；⚠️ **进入后无法用协议退出**（20 种尝试均失败），需按设备实体「返回」键 |
| **定时计划** | `TimePlan/ListCount`、`TimePlan/SendOneByOne`、`TimePlan/GetPlan`、`TimePlan/Set`、`TimePlan/Close`、`TimePlan/Del`、`0x56 SPP_SET_TIME_MANAGE_INFO`、`0x57 SPP_GET_TIME_MANAGE_CTRL` | ⚠️ **部分**（实验 23）：设备主动索要计划；JSON 写入会**预览**一段保存的动画但**不按时触发**；蓝牙正确路径是 `0x56`（头部语义已明确），需先逆向 `p027c4/h.java` 像素编码器 |

| 功能域 | 候选命令 | 备注 |
| --- | --- | --- |
| 闹钟 | `Alarm/Get`、`Alarm/Set`、`Alarm/ListCount`、`Alarm/DevUpdate`、`0x42 SPP_GET_ALARM_TIME_SCENE`、`0x43 SPP_SET_ALARM_TIME_SCENE`、`0x51 SPP_SET_ALARM_TIME_GIF` | `0x42` 已探测无差异 |
| 番茄钟 | `Tomato/GetList`、`Tomato/Set`、`Tomato/Start`、`Tomato/ListCount`、`Tomato/SendOneByOne` | 设备已在推送 `Tomato/GetList` |
| 定时计划 | `TimePlan/GetPlan`、`TimePlan/GetList`、`TimePlan/Set`、`TimePlan/ListCount`、`0x56 SPP_SET_TIME_MANAGE_INFO`、`0x57 SPP_GET_TIME_MANAGE_CTRL` | 设备已在推送 `TimePlan/GetPlan` |
| 睡眠 / 护眼 | `0x40 SPP_SET_SLEEP_TIME`、`0x41 SPP_SET_SLEEP_SCENE`、`0x79 SPP_SET_SLEEP_CTRL_MODE`、`0xAD/0xAE`、`0x22 SPP_EYE_GUARD_INFO`、`Sleep/Get`、`Sleep/Set` | |
| 自动关机 | `0xAB SPP_SET_AUTO_POWER_OFF`、`0xAC SPP_GET_AUTO_POWER_OFF`、`Sys/SetAPO`、`Device/SetDelayPowerOff`、`Device/GetDelayPowerOff` | 也可用 `Sys/SetConf` 的 `AutoPowerOff` |
| 设备名称 / 亮度（系统级） | `0x75 SPP_SET_DEVICE_NAME`、`0x74 SPP_SET_SYSTEM_BRIGHT`、`Device/SetName` | 亮度已有 JSON 路径 |
| 通知 | `0x50 SPP_SET_ANDROID_ANCS`、`0x3C SPP_SET_ANCS_NOTICE_PIC`、`0x84 SPP_RESET_NOTIFICATIONS`、`BD 27` | |
| 工具 / 温度 / 天气 | `0x59 SPP_GET_DEVICE_TEMP_INFO`、`0x5D/0x5E/0x5F/0x73`、`0x71 SPP_GET_TOOL_INFO`、`0x72 SPP_SET_TOOL_INFO`、`Weather/SendCurrent`、`Weather/Send5Days` | `0x5D`/`0x5F` 出现在 App 连接序列 |
| 留言 / 涂鸦 | `0x7E SPP_SET_DIVOOM_LEAVE_MSG_GIF`、`0x7F SPP_DEL_LEAVE_MSG_GIF` | |
| 场景 / 律动 | `0xA2 SPP_GET_SCENE`、`0xA3/0xA4`、`0xB6 SPP_MODIFY_RHYTHM_ITEMS`、`0xB7 SPP_SET_RHYTHM_GIF` | `0xA2` 已探测无差异 |
| 绘图板（设备端交互） | `0x58 SPP_DRAWING_PAD_CTRL`、`0x5A SPP_DRAWING_PAD_EXIT`、`0x5B SPP_DRAWING_ENCODE_PIC`、`0x5C SPP_DRAWING_ENCODE_PLAY`、`0x6B/0x6C/0x6D/0x6E/0x6F`、`0x3A/0x3B` | `0x5A` 曾测试对回表盘无效 |
| 游戏 / 互动 | `0x17 SPP_SEND_GAME_CTRL_INFO`、`0x21`、`0x34 SPP_SAND_PAINT_CTRL`、`BD 21 SPP_SECOND_TOUCH` | |
| 字体 / 文件信息 | `0x7C SPP_LED_UPDATE_FONT_INFO`、`BD 2D SPP_SECOND_GET_FONT_INFO`、`BD 28/29/30/37/38/3A`（各类解码文件信息） | `BD 3A` 可能是 `0x8F` JPEG 路径的关键 |
| 多设备 / 外设 | `0x77 SPP_SET_MUL_DEVICE_CTRL`、`0x89 SPP_SET_PERIPHERALS_DEVICE_CTRL` | |

### C. 未解决的老问题

| 项 | 状态 |
| --- | --- |
| `0x8F` 照片/相册指定图片显示 | 🟡 传输完成（18,497 字节 JPEG、73 次发送、起始 ACK 正常），但**未观察到画面替换** |
| `0x8B` 之外的其他显示文件格式 | ⬜ `BD 28/29/30/37/38/3A` 提示设备支持多种解码文件类型 |

### D. 声音相关（按约定暂缓）

`0x07/0x08/0x09/0x0A/0x11/0x12/0x47/0x7D/0xB4/0xB8/0xB9`、`BD 32/34/36`、`0x60–0x70`（FM）、`0x1C`、`0x20`、`0xA1–0xA9`、`0xBB`、`BD 1D/1E/20`、`Sys/SetNotifySound`。
如必须测试，使用最小音量。

### E. 危险 / 不做

| 项 | 原因 |
| --- | --- |
| `0x93/0x94/0x95/0x96` 固件升级 | 变砖风险 |
| `BD 2C SPP_SECOND_DEVICE_FORMAT_FLAG` | 格式化 |
| `BD 25 SPP_SECOND_CLEAR_SYS_CFG` | 清配置（App 连接序列里有，但语义不清） |
| `Device/ResetAll`、`Device/DeleteResetAll` | 恢复出厂 |

## 建议的下一步顺序

1. **歌词**（`Lyric/*`）——设备侧确有实现，App 在用，可能直接可用。
2. **灯光 / 文字**——高可见价值，且有 `Sys/SetConf` 式的可回读路径可交叉验证。
3. **闹钟 / 番茄钟 / 定时计划**——设备已在主动推送列表，读取侧几乎零成本。
4. **`0x8F` 照片路径**——先查 `BD 3A SPP_SECOND_GET_JPEG_PIXEL_FILE_INFO` 与 `BD 30`（ZSTD 解码文件信息），可能只是文件头格式不对。
5. **自定义表盘**（`0x8C` 系列）——与已掌握的 `0x8B` 组合，可扩展成完整表盘编辑器。
6. 之后再考虑 **Rust core** 抽取（协议层已足够稳定：帧、ACK、`0x8B` 分片/重传、JSON 命令、表盘/配置、时钟恢复配方）。
