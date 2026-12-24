# Divoom MiniToo 协议规范（静态拆解 + 实机对照）

本文档基于 `com.divoom.Divoom`（3.8.50 / 650）反编译源码与 `Divoom MiniToo-Audio` 实机日志整理，严格区分**已实机验证**与**仅静态定位、待独立发包验证**的内容。

---

## 目录

| 节 | 内容 | 链路 |
| --- | --- | --- |
| [1](#1-传输链路与通用帧格式已实机验证) | 传输链路与通用帧格式 | — |
| [2](#2-0x8b-自定义静态图与动画显示链路) | `0x8B` 自定义静态图与动画显示 | 二进制 |
| [3](#3-0x8f-本地照片导入spp_local_picturehci-逐字节实测) | `0x8F` 本地照片导入 | 二进制 |
| [4](#4-设备控制命令清单) | 设备控制命令清单 | 混合 |
| [4.1](#41-0x01-spp_json-通道已实机验证部分指令) | `0x01` JSON 通道 | JSON |
| [4.2](#42-原生二进制控制命令) | 原生二进制控制命令 | 二进制 |
| [4.3](#43-设备主动推送的-jsonbd-0x2b-同步触发) | 设备主动推送的 JSON | JSON |
| [4.4](#44-原生歌词文本通道avrcp-元数据实验-18--186) | 原生歌词文本通道（AVRCP） | AVRCP |
| [5](#5-定时开关-0x1fspp_set_power_on_off实测) | 定时开关 `0x1F` | 二进制 |
| [6](#6-工具类-0x71--0x72spp_get_tool_info--spp_set_tool_info源码实测) | 工具类 `0x71`/`0x72` | 二进制 |
| [7](#7-闹钟-alarmjson实测) | 闹钟 `Alarm/*` | JSON |
| [8](#8-白噪声-whitenoisejson实测) | 白噪声 `WhiteNoise/*` | JSON |
| [9](#9-天气-0x5dspp_send_net_temp_info源码实测) | 天气 `0x5D` | 二进制 |
| [10](#10-app-页面级流量特征hci-实测实验-23) | App 页面级流量特征 | 混合 |

**最容易踩的坑**：`Sys/SetConf` 整份覆盖 · `TimePlan` 用当天秒数而 `Alarm` 用 epoch 秒 · `0x57` 极性 `0`=使能 · 倒计时的分/秒是两字节而非 u16、回读 flag 极性还与写入相反。

---

## 1. 传输链路与通用帧格式（已实机验证）

- **控制链路**：经典蓝牙 RFCOMM/SPP，UUID `00001101-0000-1000-8000-00805F9B34FB`（见 `bluetooth/q.java:16, 83`）。
- **音频链路**：系统经典蓝牙 A2DP / HFP（见 `bluetooth/a.java:159-193`），与 SPP 控制通道并行，独立处理。
- **应用帧格式（`NewMode`，`bluetooth/u.java:1099-1120` `u.k()`）**：

```text
+------+------------+---------+------------+-------------+------+
| 0x01 | length:u16 | cmd:u8  | payload:N  | checksum:u16| 0x02 |
+------+------------+---------+------------+-------------+------+
         LE                     N bytes      LE
```

- `length = N + 3`（覆盖 `length` 自身 2 字节 + `cmd` 1 字节 + `payload` N 字节）；整帧总长 `= N + 7 = length + 4`。
- `checksum = sum(frame[1 .. frame_len - 4]) & 0xFFFF`（字节无符号累加 mod 65536，非 CRC）。
- MiniToo 走 `NewMode`，**不做** `0x03` 字节转义。
- **接收拆帧注意**：RFCOMM 是字节流，自研端必须使用缓冲区按 `0x01` + `length` + `0x02` + `checksum` 拆帧，处理半帧与粘连帧。
- **通用应答帧（`cmd = 0x04` `SPP_COMMAND_CHECK`）**：

```text
01 | length:u16LE | 04 | acked_cmd:u8 | status:u8 | data... | checksum:u16LE | 02
```

其中 `status = 0x55` 表示成功/就绪。

---

## 2. `0x8B` 自定义静态图与动画显示链路

MiniToo 像素涂鸦（单帧与多帧）均走此链路，发送后硬件**自动切换并显示/播放**（已通过原 App 单帧画布、红线、两帧闪烁实机验证；完整 TX 字节待自研客户端发包复核）。

### 2.1 发送序列

调用链：`DesignSendModel.playByBlue` → `CmdManager.A3()` → `CmdManager.n(pixelBean)`（`DesignSendModel.java:218-245, 937-943`；`CmdManager.java:224-227, 1515-1539`）。

1. **前置准备命令（`CmdManager.A3()`）**
   - `cmd = 0xBD`（`SPP_DIVOOM_EXTERN_CMD`），`payload = [0x31]`（`SPP_SECOND_APP_SEND_GIF_START = 49`）。
   - 整帧长度 `1 + 7 = 8` 字节（与日志 `writePixel bd 8` 吻合）。
2. **显示文件编码（`T3/c.java:375-466` `encodeForBlueZSTDDivoomJPeg`）**
   - 对于 MiniToo（`DevicePixel128`，`f17195I = false`，`f17193H = true`，`f14661l = 307200`，`f14662m = 17`）：

```text
+------+------------+----------+--------+--------+------------+-----------+--------------------+
| 0x25 | validCnt   | speed    | rowCnt | colCnt | zstdLen    | zstdBytes | [textLen | text]   |
| u8   | u8 (帧数)   | u16BE(ms)| u8 (8) | u8 (10)| u32BE      | N bytes   | u32BE + UTF-8 (可选)|
+------+------------+----------+--------+--------+------------+-----------+--------------------+
```

   - **头部 6 字节**：
     - `magic = 0x25`（十进制 `37`）；注意若走 native 回退 `pixelEncodeBlueHigh`（见下方容量限制），此处会改为 `0x22`（`34`）。
     - `validCnt`：有效帧数（`1..255`，两帧动画为 `2`）。
     - `speed`：帧间隔毫秒数，**大端 u16**（`PixelBean.getSpeed()` 最小兜底 `100` ms，UI 调速范围 `50..1000` ms）。
     - MiniToo 全屏 `rowCnt = 8`、`colCnt = 10`。单帧 100 ms 的自测头为 `25 01 00 64 08 0a`；早期 128×128 样本为 `08 08`，不是全屏尺寸。
   - **原始像素输入格式**（`PixelDataView.O()` + `c4/b.k()` + `DesignGallery.S2()`）：
     - 全屏每帧 `160 * 128 * 3 = 61,440` 字节（60 KiB）。
     - 像素排列为**平面行优先 RGB888**（`[R, G, B, R, G, B, ...]`，从上到下、从左到右，无 16×16 分块重排）。
     - 多帧直接首尾拼接为 `validCnt * width * height * 3` 字节。
     - 原 App 在压缩前调用过 `p027c4.a.y(..., 255)`（`NDKMain.colorQuantityV1` 将颜色数降至 255 以内，以提高 Zstd 压缩率并兼容回退编码）。
   - **Zstandard 压缩参数**（`J3/AbstractC0520h.java:192-208`）：
     - 标准 RFC 8878 Zstandard 帧，不是私有魔改格式。
     - 原 App 参数：`level = 20`、`contentSize = true`（写入 `Frame_Content_Size`，且默认无校验和）、`longDistanceMatching = DISABLE`、**`windowLog = 17`（最大窗口 128 KiB）**。
     - 用命令行 `zstd -20 --ultra --long=17 --no-check` 对 49,152 字节全零输入文件压缩，恰好得到 19 字节（+ 10 字节头 = **29 字节**），与 `drawing.log` 中空画布 `tol_len 29` 完全一致（若用 stdin 管道压缩会缺少 `Frame_Content_Size` 导致仅 28 字节）。
     - 自研编码务必保留 `Frame_Content_Size` 且保持 `windowLog <= 17`（压缩结果 `<= 307,200` 字节 / 300 KiB），避免硬件端解码失败或内存不足；若超过 300 KiB，原 App 会回退到 `libtimebox.so` 的 `pixelEncodeBlueHigh`（`magic = 0x22`）。
   - **文本后缀**：仅当 `textString` 非空时追加 `textLen:u32BE + textBytes`；无文本时不写这 4 字节（例如空画布日志：`6 + 4 + 19 = 29` 字节）。

3. **`0x8B` 开始请求与分片传输（`CmdManager.java:1521-1538`、`p027c4/h.java:171-205`）**
   - **开始请求**：`cmd = 0x8B`（`SPP_APP_NEW_GIF_CMD2020 = 139`），MiniToo 分支（`f17234f0 = false`）负载为：
     `00 | totalLen:u32LE`（5 字节，整帧 `5 + 7 = 12` 字节，与日志 `writePixel 8b 12` 吻合）。
   - **等待硬件就绪应答**：实机捕获为 `01 07 00 04 8B 55 00 01 EC 00 02`（`status = 0x55`，`data[0] = 0x00` 触发发送；若收到 `data[0] = 0x01`，其后紧跟 `chunkIndex:u16LE` 触发单片重传）。
   - **分片发送**：按每片最多 **256 字节**切分显示文件，每片帧负载为：
     `01 | totalLen:u32LE | chunkIndex:u16LE | chunkBytes (<=256)`
     - `chunkIndex` 从 `0` 开始递增；如 29 字节空画布整帧为 `1 + 4 + 2 + 29 + 7 = 43` 字节（与 `writePixel 8b 43` 吻合）。
   - **发送节流**：日志在每次接收确认后常见 `BD/13` 返回值 `5`（原 App `DeviceFunction.f17178U0` 默认 `40ms`，实测图片路径约 `5.6ms`）。
     - `BD 0x13`（`SPP_SECOND_SET_GIF_TYPE`）应答负载为 `13 | 01 | interval:u16LE`；`u.java:879-884` 读取该值并调用 `NewAniSendMode2020.setMode(..., interval)`，**仅当 `interval < 40` 时**覆盖默认节流（`DeviceFunction.java:1978-1982`）。自研客户端应同样采用设备建议值（Mac 实测设备返回 `5`）。
     - **重传语义（源码确认）**：`u.java:284-296` 对 `0x8B` 应答：`data[0] == 0x00` → 立即发送全部分片；`data[0] == 0x01` → 以 `data[1:3]` 的 **u16LE 分片序号**重传对应分片（`DesignSendModel.resendBlueData(index)` 从分片缓存重发）。
     - **Mac 独立实测**：193 分片（49,172 字节噪声图）与 101 分片（25,842 字节本地图片）均一次发完，**设备未发起任何重传请求**；重传路径至今未被触发，属未验证项。

---

## 3. `0x8F` 本地照片导入（`SPP_LOCAL_PICTURE`，HCI 逐字节实测）

App 的「相簿」用它把一张 JPEG 送进设备的相册并轮播。

### 3.1 传输层

```text
前导帧  0x8F [00] [fileLen:u32LE]
数据块  0x8F [01] [fileLen:u32LE] [index:u16LE] [≤256 字节]
```

设备 ACK：前导帧回 `8F 55 00 01`，每块回 `8F 55 01 <index> 00`（逐块确认）。

**实测**（App 一次完整相簿发送）：

| 项 | 值 |
| --- | --- |
| 帧总数 | 79 = 1 前导帧 + 78 数据块 |
| `fileLen` | 19729 |
| 索引 | 0..77，连续无缺口 |
| 重组结果 | 19729 字节，与声明长度一致 |
| 块大小 | 256 |

### 3.2 文件内容（显示文件 + JPEG）

```text
[0]     0x1F   格式码（JPEG 静态图）
[1]     0x01   帧数
[2:4]   速度   u16BE 毫秒，相册轮播间隔（App 用 2000）
[4]     rowCnt 128/16 = 8
[5]     colCnt 160/16 = 10
[6:10]  数据长度 u32BE
[10:]   JPEG 字节
```

实测样本头：`1f 01 07d0 08 0a 00004d07` → 格式 0x1F、1 帧、2000ms、行 8、列 10、数据 19719 字节，
随后是 `ffd8ffe0 0010 4a464946`（JPEG SOI + JFIF）。

### 3.3 面板尺寸是 160×128（已在实机确认）

`rowCnt`/`colCnt` 就是「面板像素 ÷ 16」：**8 = 128/16，10 = 160/16**。
实测 JPEG 为 **160×128**，与 App 相簿页提示「转换为设备支持的 160*128」一致。

**实机确认**：发满屏纯白（160×128 无边框）后，白色一直铺到黑边框为止，四周无黑边——
说明 160×128 就是面板的完整分辨率，外面那圈黑色是**物理边框，不是屏幕**。

⚠️ 此前我们一直按 128×128 发送 `0x8B`（`rowCnt=colCnt=8`），
画面能用但**横向少了 32 像素**（左右各 16 像素被黑边占据）。
现在 `0x8B`/`0x8F` 统一走 160×128。

### 3.4 早期失败的原因

之前按「JPEG + 直接分块」发送，ACK 正常但画面不变，因为缺少：

1. 5 字节前导帧；
2. 10 字节显示文件头（格式码 `0x1F`、速度、`rowCnt/colCnt`、数据长度）。

两条都补上后结构才与 App 完全一致。

脚本：`scripts/send_photo.py`。

### 3.5 自定义动画：`Channel/SetCustom` → `BD 30` → `0xBE`

**MiniToo 支持自定义动画。** 之前「不支持」的结论只对 legacy `0x8C/0x8D/0xB1`
命令成立，不能推广到整个功能。Maestro 在「表盘 → 我的表盘 → 自定义动画1」
添加社区像素作品并保存后，抓到完整链路：

```text
APP→DEV  JSON Channel/SetCustom {
          Command, ClockId:984, CustomId, CustomPageIndex:0,
          FileId, AuthorId:0, GalleryId:0, DeviceId, DevicePassword,
          Language, LcdIndependence:0, LcdContext:0, PageIndex:0,
          ParentClockId:0, ParentItemId:"", Token, UserId
        }
DEV→APP  ACK BD 55 30 <fileIdLen:u8> <FileId>
APP→DEV  0xBE START 00 fileLength:u32LE fileIdLen:u8 FileId
APP→DEV  0xBE DATA  01 fileLength:u32LE chunkIndex:u16LE chunk[<=256] × N
DEV→APP  ACK BE 55 00 01
DEV→APP  ACK BD 55 13 01 05 00   (pacing/type hint)
```

- `BD 30` 是 `SPP_SECOND_GET_ZSTD_DECODE_FILE_INFO`：设备把 `FileId` 发给 App，
  App 从服务器下载像素文件，使用 `p027c4.h` 重新编码成显示文件，再通过 `0xBE` 回传。
- 回传字节与 `0x8B` 的 Zstandard 显示文件同构：
  `25 | frameCount | speed:u16BE | rows | cols | zstdLen:u32BE | zstd`。
  本次抓到 670 字节、3 块。
- **槽位是 64×64，不是 160×128**。抓到的文件头为 `25 04 0224 04 04 00000294`：
  4 帧、548 ms、`rowCnt=4`、`colCnt=4`；解压后 49,152 字节 = 4 × 64 × 64 × 3。
  用 `Panel::new(64,64)` 构造即可（见 `device::CUSTOM_ANIMATION_PANEL`）。
- 设备只是把 `FileId` **原样回显**在 `BD 30` 里，不会去校验它是否存在于服务器。
  所以客户端可以发一个自造的 `FileId`，再回传**自己的**字节，完全绕开 Divoom 云。
- 自定义动画1对应 `ClockId=984`。

**要让画面真的动起来，还差三件事**（实验 31 逐条实测）：

1. **`984` 必须先进设备的表盘列表。** 设备连上后会推
   `Channel/DeviceGetMyClock {StartNum:1,EndNum:100}`，App 回
   `{"ClockList":[984,1084,1081,…]}` —— 自定义槽在**第一位**。
   列表里没有 `984` 时，`Channel/SetClockSelectId{ClockId:984}` 被静默忽略，
   画面停在上一个表盘，看起来像「写了但没生效」。
2. **必须先发 `Channel/SetCustomGalleryTime`。** 只发 `SetCustom` + `0xBE`
   不会让槽位轮播，画面停在占位图（绿色气泡 + 三个闪烁白点）。
   App 在「单个作品显示时长」被改动时发这条：

   ```text
   APP→DEV  JSON Channel/SetCustomGalleryTime {
             Command, ClockId:984, CustomId:0, SingleGalleryTime:5,
             GalleryShowTimeFlag:0, SoundOnOff:0, Language, LcdIndependence:0,
             LcdIndex:0, PageIndex:0, ParentClockId:0, ParentItemId:"",
             DeviceId, DevicePassword, Token, UserId
           }
   ```

   随后设备按 `SingleGalleryTime` 秒轮播槽内**全部**作品。
3. **工具占着屏幕时选表盘无效。** 倒计时/秒表等工具运行中，
   `Channel/SetClockSelectId` 会被忽略且无任何提示；先 `0x72 [type,0,…]` 停掉，
   或发一条 `Channel/SetBrightness` 把显示拉回时钟。

- `CustomId` 由 Divoom 服务器分配，但**设备不校验它**：实测自造的
  `CustomId=777001` 同样创建了可播放的作品页。`FileId` 也由服务器分配，但设备只是原样
  回显，所以自造 id 即可。因此客户端可以用「`FileId` 的稳定哈希」当 `CustomId`
  （`device::local_custom_id`），重复写入同一页而不是每次新增。
- 槽位内是**作品列表**，不是单张：实测设备在「社区狗作品 / 社区国旗 / 我们生成的四色动画」
  之间循环，说明多次 `SetCustom` 会累积成多页。

#### legacy `0x8C` 路径（不是 MiniToo App 的做法）

源码中另有自定义槽格式：

```text
0x8C START: 00 totalBlobLength:u32LE slot:u8
0x8C DATA:  01 totalBlobLength:u32LE chunkIndex:u16LE chunk[<=256]
0x8C END:   02
```

MiniToo 对 `0x8C/0x8D/0xB1` 的 START 静默，但**不能据此说 MiniToo 不支持自定义动画**。
Rust core 保留 `CustomFaceFile` 作为 legacy 实现；MiniToo 应使用
`Session::request_zstd_file` + `Session::send_server_file`。

### 3.6 显示开关 0x6A 和 0xA0

这是两条**切换显示模式**的命令，不是工具，也不走 JSON。

| 命令 | 进入 | 退出 | 应答 | 实测帧（含校验） |
| --- | --- | --- | --- | --- |
| `0x6A` 炫音工厂 | `[00,00,01]` | `[00,00,00]` | **无** | `0106006a000001710002` / `0106006a000000700002` |
| `0xA0` 趣味游戏列表 | `[01,01]` | `[00,00]` | `04 A0 55`（空 data） | `010500a00101a70002` / `010500a00000a50002` |

**`0x6A` 的语义已经用独立发包坐实**，不再只是「App 发了这条命令」：

1. 我们的客户端发 `0x6A [00,00,01]` 并**保持**，面板从翻页时钟变成**中间一个黑色方块 + 周围背景**；
2. 只发 `0x6A [00,00,00]`，**不做任何其他恢复动作**，面板自己回到翻页时钟。

第 2 步是关键：它排除了「其实是 `0x9F` + 选表盘把它修好的」这种解释。

**`0xA0` 只到「协议完成」这一层**：设备回空 ACK，但我们发包后没有拿到人眼确认的可见变化。
列表态可能只是 App 内部的 UI 状态，设备侧未必有对应画面。

#### 顺带排掉的死代码

`Mixer/Start`、`Mixer/Stop`、`Mixer/Set`、`Mixer/SetNew` 在反编译源码里存在，
但 HCI 显示**进入炫音工厂时 App 只发了 `0x6A`**，一条 `Mixer/*` 都没有。
源码 `MixDeviceCmd.g/h` 将 `Mixer/Start` / `Mixer/Stop` 分给 Wi-Fi 路径，蓝牙路径调用 `CmdManager.L2(0,0,true/false)`。`MixerMainFragment.standardLoad/onDestroy` 对应进入/退出，手机端另有 `MixSoundModel` / `MixNewSoundModel` 播放音频。仅切换画面不会启动这些演奏逻辑。实验 34 只确认最低档回读和音频路由，未确认听感与自动律动，后续声音测试暂缓。

#### 抓包注意事项

`0x6A` **不走 `writePixel` 日志**（对比 `0x8B` 等会打印 `writePixel <cmd> <len>`），
所以只看 logcat 会完全漏掉这条命令——它最早就是从 HCI 里捞出来的。

### 3.7 温馨留言：JSON 通知 + `BD 29` 拉取 + `0xBE` 传音频

之前把温馨留言记成 `0x7E`，这是**错的**。用 Maestro 实际录音并发送后，
MiniToo 的完整链路是：

```text
APP→DEV  JSON Voice/Upload {AttachmentId, Command, DeviceId, DevicePassword,
                            Length:0, RecordTime, Token, UserId}
DEV→APP  ACK BD 55 29 <idLen:u8> <AttachmentId>
APP→DEV  0xBE START  00 fileLength:u32LE idLen:u8 AttachmentId
APP→DEV  0xBE DATA   01 fileLength:u32LE chunkIndex:u16LE chunk[<=256] × N
DEV→APP  ACK BE 55 00 01
DEV→APP  JSON Voice/Marked {AttachmentId, Command}
```

关键点：

- `BD 29` 是 `SPP_SECOND_GET_NORMAL_FILE_INFO`：设备把服务器文件 id 发给 App，
  App **从服务器下载该文件**，再通过 `0xBE` 回传。不是设备自己去服务器拉取。
- `0xBE` 是通用文件传输命令 `SPP_SECOND_SEND_SERVER_FILE_INFO`，语音只是其一种载荷；
  像素文件也复用同一命令（`bluetooth/g.java:i()`）。
- 本次录音传输的是 **AAC-LC、44.1kHz、单声道**，14,864 字节、59 块。
- `0xBE` **没有 END 帧**；START ACK 为 `04 BE 55 00 01`，
  `04 BE 55 01 <index:u16LE>` 要求重传。
- `Voice/Marked` 是设备发回的 JSON，表示设备已处理这条留言。
- `0x7E`/`0x7F` 是 legacy 留言 GIF 路径，MiniToo 的 App 实际没有走。

证据：`artifacts/evidence/voice/`（本地私有，含录音，不入 Git）。

## 4. 设备控制命令清单

### 4.1 `0x01 (SPP_JSON)` 通道（已实机验证部分指令）

负载为 UTF-8 JSON 字符串（无结束符），封装在 `0x01` 新模式帧中（`bluetooth/r.java:452-462`）。Mac 独立脚本实测确认：**无需携带 `Token`、`UserId`、`DeviceId` 等账户/冗余字段即可生效**。

**macOS 发送注意（实验 33）**：`Channel/SetClockSelectId` 没有显示 ACK。写入 `spp_bridge` 的 stdin 只是排队，不能立即强杀子进程。`QUIT` 排在最后一帧之后，须等桥完成 `writeSync` 并退出；即使写入成功也不能代替肉眼确认。实验 33 中用户已确认 `984` 显示多幅动画轮播，随后 `996` 恢复翻页时钟，菜单栏双向切换复测同样通过。

| 命令 (`Command`) | 关键字段 | 状态 | 说明 |
| --- | --- | --- | --- |
| `Channel/SetBrightness` | `Brightness` (`int`) | **Mac 独立脚本实机验证通过** | 极简 `{"Command":"Channel/SetBrightness","Brightness":15}` 即可改硬件亮度，再用 `0x31` 读回确认由 30 → 15 → 35；屏幕明暗变化由用户确认 |
| `Device/GetStorageStatus` | 无必需业务字段 | **Mac 独立脚本实机验证通过** | 极简 `{"Command":"Device/GetStorageStatus"}` 返回 `04 01 55` + `{"Command":"Device/GetStorageStatus","Full":0}` |
| `Channel/SetClockSelectId` | `ClockId` (`int`) | **Mac 独立脚本实机验证通过（含肉眼）** | **这是把显示切回表盘的命令。** 极简 `{"Command":"Channel/SetClockSelectId","ClockId":996}` 后设备显示翻页时钟；`1084`（Win00）、`993`（荧光绿）同样生效。**前置条件**：设备需先知道表盘列表（回复设备在 `BD 2B` 同步时推送的 `Channel/DeviceGetMyClock {StartNum,EndNum}`）；列表未登记时对真实 ID 无应答。**从相册轮播态恢复需 `0x9F`（`SPP_HOT_PAUSE_FILE_SEND`）+ `SetClockSelectId` 两步**：单独发 `SetClockSelectId` 无效，单独发 `0x9F` 也无效（均已实测）。脚本入口：`minitoo.py restore-clock`（`0x9F` → 同步 → 回复列表 → 选表盘） |
| `Channel/DeviceGetMyClock` | `ClockList` (`int[]`) | 已发送，设备无应答 | 设备在 `BD 0x2B` 同步时主动推送 `{"Command":"Channel/DeviceGetMyClock","StartNum":1,"EndNum":100}` 索要列表（`MyClockModel.E()`）；脚本回 `ClockList:[1,2,3]` 后未收到应答 |
| `Channel/ResetClock` | `ClockId` (`int`) | **Mac 独立脚本验证（仅协议层）** | 极简 `{"Command":"Channel/ResetClock","ClockId":996}` 即得到设备推送 `04 BD 55 2A E4 03 00 00`（= 996）；`1084` 同样被接受（`3C 04 00 00`）。**但它只改内部 ID，不切换显示**（对照组实测：发完后屏幕仍是上一个表盘）。不需要 `Token`/`UserId`/`DeviceId`/`DevicePassword`。脚本入口：`minitoo.py clock-reset <id>` |
| `Channel/SetClockStyle` | `ClockId`, `StyleId` (`int`) | 已发送，**副作用：把设备表盘 ID 置 0** | 发送 `{ClockId:996,StyleId:0}` 后设备推送 `04 BD 55 2A 00000000`；需随后用 `Channel/SetClockSelectId` 恢复显示 |
| `Lyric/Enter` / `Lyric/GetConfig` / `Lyric/SetConfig` | `SetConfig`: `Background`(int), `TextEffect`(int) | **Mac 独立脚本实机验证通过（含肉眼）** | `GetConfig` 有 JSON 应答（回读 `Background`/`TextEffect`）；`Enter` + `SetConfig{Background}` 可见背景切换；**`Background=20` 会切到图片轮播态**（唯一已知的脚本化进入轮播态的方法）；`TextEffect` 在无歌词文本时无可见效果（文本来源不在 `Lyric/*` 通道） |
| `Sys/SetConf` | `Time24Flag`, `TemperatureMode`, `DateFormat`, `OnOffVolume`, `LockScreenTime`, `ScreenProtection`, `Language`, `SoundEffectMode`, `WhiteBalanceR/G/B`, `TimeZoneName/Value`, … | **Mac 独立脚本实机验证通过（写入 + 回读）** | **整份覆盖语义：未携带的字段一律被写成 0**（单字段写入实测把 `Time24Flag`/`OnOffVolume`/`BluetoothAutoConnect`/`LockScreenTime`/`Language` 全部清零）。回读：发 `BD 2B 00` 后设备推送 `Sys/DevUpdateConf`（10 个字段；`LTime`=`LockScreenTime`、`SProt`=`ScreenProtection`）。安全写法：读回 → 与完整配置缓存 merge → 整份写入 → 回读 diff。脚本：`minitoo.py sys-conf --set FIELD=VALUE`（缓存 `scripts/device_sys_conf.json`） |
| `Channel/SetConfig` | `ClockId`, `GalleryShowTimeFlag`, `GalleryTime`, `SingleGalleyTime`, … | **Mac 独立脚本验证（会改变显示模式）** | `GalleryShowTimeFlag:1`（配 `GalleryTime`/`SingleGalleyTime`）会把设备推进**图库显示模式**；图库为空时显示“无信号”占位图。`GalleryShowTimeFlag:-1`（App 的取值）**单独发并不会让设备回表盘**。完整字段见 `WifiChannelSetConfigRequest` |
| `Draw/ExitSync` / `Photo/Enter` / `Channel/GetClockInfo` / `Sys/GetConf` / `Channel/GetOnOffScreen` | — | 已发送，设备无应答 | 均属于 `DeviceAndServerCmd`/`ServerAndBlueCommand`（`BaseParams.java:131-133` 会把同一 JSON 同时发给设备），但在 MiniToo 上未观察到任何应答或画面变化 |

### 4.2 原生二进制控制命令

以下来自 `SppProc$CMD_TYPE`、`SppProc$EXT_CMD_TYPE` 与 `CmdManager.java`，按当前 MiniToo 实机结果标注：

| 功能 | Cmd (`hex`) | Payload | 状态 | 实测 / 源码说明 |
| --- | --- | --- | --- | --- |
| 查询屏幕亮度 | `0x31` | 空 | **Mac 实机验证通过** | `SPP_LIGHT_CURRENT_LEVEL`；返回 `04 31 55 <brightness:u8>`（实测 `0x1e=30` → `0x0f=15` → `0x23=35`） |
| 查询音量 | `0x09` | 空 | **Mac 实机验证通过** | `SPP_GET_VOL`；返回 `04 09 55 <vol:u8>`（实测返回 `0x08`）；`0xBD 0x35` 在 MiniToo 上无应答 |
| 查询播放状态 | `0x0B` | 空 | **Mac 实机验证通过** | `SPP_GET_PLAY_STATUS`；返回 `04 0B 55 <state:u8>`（实测返回 `0x00`） |
| 亮屏 / 息屏 / 查询 | `0xBD` | `[0x2F, state]` | **Mac 实机验证通过** | `SPP_SECOND_OPEN_SCREEN_CTRL (47)`：`0`=息屏、`1`=亮屏、`2`=查询；查询返回 `04 BD 55 2F <0\|1>` |
| 同步设备信息 | `0xBD` | `[0x2B, 0x00]` | **Mac 实机验证通过** | `SPP_SECOND_GET_DEVICE_INFO (43)`；返回 `BD 2B` 帧并推送 `Channel/SetBrightness`、`Sys/DevUpdateConf`、`Channel/DeviceGetMyClock` 等初始化 JSON |
| 设置音量 | `0x08` | `[vol]` | 待验证（音箱静默限制） | `SPP_SET_VOL`（`CmdManager.java:1092`） |
| 设置播放状态 / 切歌 | `0x0A` / `0xBD` | `[0\|1]` / `[0x36]` | 待验证（音箱静默限制） | `SPP_SET_PLAY_STATUS` / `SPP_SECOND_APP_SET_MUSIC_PLAY_PAUSE` |
| 灯光调节（另一路径） | `0x32` | `bytes` | 待验证 | `SPP_LIGHT_ADJUST_LEVEL`（MiniToo 原 App 走 JSON `Channel/SetBrightness`） |
| 系统亮度 | `0x74` | `[bright]` | 待验证 | `SPP_SET_SYSTEM_BRIGHT (116)` |
| 切换工作模式 | `0x05` | `[workMode]` | 待验证 | `SPP_CHANGE_MODE`（`0=BT, 1=FM, 2=LineIn, 3=SD, 7=UAC`） |
| 设置/查询盒子模式 | `0x45` / `0x46` | `[lightMode, ...]` / 空 | `0x46` 无应答 | 实测 MiniToo 对 `0x46` 无返回 |
| 同步系统时间 | `0x18` | `[year%100, year/100, month, day, hour, minute, second, weekday]` | **Mac 实机验证通过** | `SPP_SET_SYSTEM_TIME`（`CmdManager.X0()`）；`weekday` 为 `Calendar.DAY_OF_WEEK - 1`（周日 = 0）；实测应答 `04 18 55`（无负载）。设备也可通过 `BD 0x2E`（`SPP_GET_SYSTEM_TIME`）主动索要时间（`u.java:987-990`） |
| 查询当前表盘 ID | `0xBD` | `[0x2A]` | 主动查询无应答；**切换表盘后设备主动推送** | `SPP_SECOND_GET_CLOCK_ID_INFO (42)`；推送帧 `04 BD 55 2A <clockId:u32LE>`（`g.java:723-727`） |
| 屏幕方向 设置 / 查询 | `0xBD` | `[0x23, dir]` / `[0x23, 0xFF]` | **实机验证：不支持** | `SPP_SECOND_SET_SCREEN_DIR_CFG (35)`；`CmdManager.a3(dir)` / `l0()`；取值 `0..3` 对应 App 四个选项（`LightSettingsFragment.H2()`），角度语义未验证 |
| 屏幕镜像 设置 / 查询 | `0xBD` | `[0x24, 0\|1]` / `[0x24, 0xFF]` | **实机验证：不支持** | `SPP_SECOND_SET_SCREEN_MIRROR_CFG (36)`；`CmdManager.b3(byte)` / `m0()` |
| 退出涂鸦 / 自定义显示 | `0x5A` | 空 | 已发送（含“绘图板预览态”重试），无应答、画面未变 | `SPP_DRAWING_PAD_EXIT (90)`；原 App 离开像素涂鸦页时发送（`DesignSendModel.setDrawingPadExit()` → `CmdManager.j2()`） |
| 停止发送 GIF | `0x1A` | 空 | 已发送，无应答、画面未变 | `SPP_STOP_SEND_GIF (26)` |
| 退出 LED 电影 | `0x6E` | `[0]` / `[1]` | 已发送，无应答、画面未变 | `SPP_DRAWING_CTRL_MOVIE_PLAY (110)`；`u.java:590-593` 在收到该命令时记录“退出LED电影”，`CmdManager.g1(boolean)` 为发送侧 |
| 停止发送图片 | `0x8F` | `[0x02]` | 已发送，无应答、画面未变 | 原 App `CmdManager.D3()`（“stopSendPicture”）发的就是 `0x8F [02]` |
| 暂停文件发送 | `0x9F` | 空 | **Mac 实机验证通过（含肉眼）** | `SPP_HOT_PAUSE_FILE_SEND (159)`；**与 `Channel/SetClockSelectId` 组合可把设备从相册轮播态拉回表盘**；单发 `0x9F` 或单发 `SetClockSelectId` 均无效 |
| 重置 I 帧 | `0x3E` | 空 | 已发送，无应答、画面未变 | `SPP_MOVE_RESET_IFRAME (62)` |
| 盒子模式切到时钟 | `0x45` | `[0,0,0,0,0,0]` | 已发送，无应答、画面未变 | `SPP_SET_BOX_MODE (69)`；`SppProc$LIGHT_MODE.CLOCK = 0`，`CmdManager.t2(CLOCK)` 即该负载 |
| 切换工作模式（BT） | `0x05` | `[0]` | 已发送，无应答、画面未变 | `SPP_CHANGE_MODE (5)`，`0=BT` |
| 设置 GIF 类型 | `0xBD` | `[0x13, 0x01]` | 已发送，设备返回 `BD 55 13 01 05 00`（节流 5 ms），画面未变 | `SPP_SECOND_SET_GIF_TYPE (19)`；原 App 连接时发送（`CmdManager.V()`） |
| 设置 App BR 密码 | `0x27` | `[0x02]` | 已发送，设备返回 `27 55 01 04 08 06 09`，画面未变 | `SPP_SET_APP_BR_PASSWORD (39)`；原 App 连接末尾发送（`DeviceInfoModel.a()`） |
| 查询电源频道 | `0x8A` | `[0]` / `[1]` | 已发送，无应答（无状态探针） | `SPP_SET_POWER_CHANNEL (138)`；`CmdManager.g0()`（`{0}`）与 `CmdManager.W2(int)`（`{1,channel}`） |
| 设置 / 查询连接标志 | `0xAF` / `0x1E` | `[0\|1]` / 空 | **无应答；`0xAF 01` 后设备进入息屏** | `SPP_SET_CONNECTED_FLAG (175)` / `SPP_GET_CONNECTED_FLAG (30)`；原 App 连接成功后发 `0xAF 01`（`u.java:64-70`）。副作用未确认，**暂不使用** |
| 息屏 / 亮屏（补记） | `0xBD` | `[0x2F, 0\|1]` | **Mac 实机验证通过（含肉眼）** | 读回 `2f00` → `2f01`；亮起后仍显示自定义图 |
| 炫音工厂 进入 / 退出 | `0x6A` | `[0x00, 0x00, on]` | **独立发包 + 人眼确认；无应答** | 见 [§3.6](#36-显示开关-0x6a-和-0xa0) |
| 趣味游戏 列表进入 / 退出 | `0xA0` | `[0x01, 0x01]` / `[0x00, 0x00]` | **设备应答 `04 A0 55`（空 data）；可见效果未确认** | 见 [§3.6](#36-显示开关-0x6a-和-0xa0) |

### 4.3 设备主动推送的 JSON（`BD 0x2B` 同步触发）

发送 `0xBD [0x2B, 0x00]` 后，设备先回 `04 BD 55 2B <u32LE> <u32LE> <type:u8> <subType:u8>`（`g.v()` 解析），随后推送：

| 推送 `Command` | 关键字段 | 说明 |
| --- | --- | --- |
| `Channel/SetBrightness` | `Brightness` | 当前亮度（实测 `35`） |
| `Sys/DevUpdateConf` | `Time24Flag`, `TemperatureMode`, `DateFormat`, `NotificationSound`, `OnOffVolume`, `BluetoothAutoConnect`, `AutoPowerOff`, `LTime`, `SProt`, `Language` | 设备系统配置（实测 `1,0,0,0,1,1,0,600,0,1`）；**MiniToo 未推送 `GyrateAngle` / `MirrorFlag`** |
| `Channel/DeviceGetMyClock` | `StartNum`, `EndNum` | 设备索要表盘列表 |
| `Tomato/GetList` | `FinishFlag` | 番茄钟列表请求 |
| `TimePlan/GetPlan` | 无 | 日程计划请求 |
| `Device/GetFileVersion` | `FileType` | 文件/固件版本请求 |

`Sys/GetConf` 在原 App 中是**服务器**接口（`SysConfigModel.f()` 用设备推送的 `Sys/DevUpdateConf` 覆盖服务器返回的同名字段），自研客户端应直接读取设备推送的 `Sys/DevUpdateConf`。

另观察到周期性 `04 F7 55 4E 6F 62 02 1E 84 45 00` 帧（`ack_cmd = 0xF7`，负载含 ASCII `Nob`）；语义未分析，暂不处理。

### 4.4 原生歌词文本通道（AVRCP 元数据，实验 18 / 18.6）

歌词**文本不经过 SPP**，也不经过 Divoom App：设备是 **AVRCP Controller**，音频源（手机）是 **AVRCP Target**，
设备用 `GetElementAttributes`（PDU `0x31`）向音频源索要元数据，音频源用 PDU `0x20` 应答。

| 属性 ID | 含义 | 设备用途 |
| --- | --- | --- |
| 1 | Title | **当前歌词行**（设备把它当歌词显示） |
| 2 | Artist | 真实歌名 + 歌手 |
| 3 | Album | 专辑 |
| 4 / 5 | Track / TotalTracks | 曲目序号 |
| 6 | Genre | 流派 |
| 7 | PlayingTime | 播放位置（毫秒） |

**驱动方式（已实机验证）**：把歌词行写进音频文件的 `title` 标签、歌名写进 `artist` 标签，
用手机音乐 App（QQ 音乐）播放该文件，设备即显示该歌词行；切换文件则文字随之变化。

**约束**：
- 需存在 **A2DP 音频会话**，设备才会建立 AVRCP 链路
- **macOS 不作为 AVRCP Target 应答该设备**（Music.app / Mac 版 QQ 音乐均无文字），原生注入只能在手机侧完成
- 设备同一时间只接受一路蓝牙连接（Mac 与手机需交接，`scripts/bin/bt_disconnect`）
- 不依赖手机的回退：`scripts/lyric_show.py`（渲染 160×128 帧 + `0x8B`）

---

## 5. 定时开关 `0x1F`（`SPP_SET_POWER_ON_OFF`，实测）

8 个「开关机计划」槽位。App 路径：设备 → 更多 → 定时开关。

```text
读：0x1F [00]
写：0x1F [01, slot, enable, mode, hour, minute, weekMask, 0, 0, 0]
```

| 字节 | 含义 | 实测依据 |
| --- | --- | --- |
| 0 | `01` 写 / `00` 读 | 读写样本 |
| 1 | 槽位 `0..7` | 槽0/1/2 样本 |
| 2 | 使能 `1`/`0` | 使能/禁用样本 |
| 3 | `1` 开机 / `0` 关机 | 「开机」样本 |
| 4 | 时 | 滚轮改到 02 → `02` |
| 5 | 分 | — |
| 6 | 星期掩码（同 `hex2To10`：周日→bit6 … 周六→bit0） | 「周一+周五」→ `0x22` |
| 7–9 | 保留 `0` | — |

## 6. 工具类 `0x71` / `0x72`（`SPP_GET_TOOL_INFO` / `SPP_SET_TOOL_INFO`，源码+实测）

源码：`ToolModel` → `CmdManager.Z0`(读) / `t3` `u3` `v3` `s3`(写)。
设备回 `0x71`/`0x72` ACK，`status=0x55`。

### 6.1 写 `0x72`

| type | 工具 | 载荷 | 源码 |
| --- | --- | --- | --- |
| 0 | 秒表 | `0x72 [0, on]` | `t3` |
| 1 | 记分板 | `0x72 [1, on, red:u16LE, blue:u16LE]` | `u3` |
| 2 | 噪音检测 | `0x72 [2, on]` | `v3` |
| 3 | 倒计时 | `0x72 [3, on, minutes, seconds]` | `s3` |

ACK 的 `data[0]` = 被写的 type。

**倒计时不是 u16 时长**——`s3(boolean on, int i9, int i10)` 把 `i9`/`i10`
分别写进 byte2/byte3，即**分**和**秒**两个独立字段。

### 6.2 读 `0x71 [type]`

应答 `data` 为该工具的当前状态，**首字节回显 type**：

| type | 应答格式 | 实测样本 |
| --- | --- | --- |
| 0 秒表 | `[0, running]` | 停止 `00 00`；运行 `00 01` |
| 1 记分板 | `[1, on, red:u16LE, blue:u16LE]` | `01 00 0700 fa00` = 关，红 7 蓝 250 |
| 2 噪音检测 | `[2, on]` | `02 00` |
| 3 倒计时 | `[3, flag, minutes, seconds]` | 运行 `03 00 011b` = 1 分 27 秒 |
| 4–7 | `[type]`（无状态） | `04`…`07` |

**倒计时的 `flag` 与写入的 `on` 相反**：运行中回 `0`，停止/暂停回 `1`。
停止后 `minutes`/`seconds` 冻结在剩余值。

**秒表不报已用时间**，只有运行/停止标志——客户端要做计时显示只能自己记开始时刻。

⚠️ 记分板（type 1）与噪音检测（type 2）置 `on=1` 会让设备**持续大声鸣叫**，
必须 `0x72 [type, 0]` 才停。测试前先 `minitoo.py mute`。

## 7. 闹钟 `Alarm/*`（JSON，实测）

```json
{"Command":"Alarm/Set","AlarmId":<int>,"AlarmName":"Time","AlarmTime":<epoch秒>,
 "Color":"/38A","EarlyFlag":1,"EnableFlag":1,"ImageFileId":"group1/...",
 "LcdImageArray":["","","","",""],"MusicInfo":"","RecordFileId":"",
 "RepeatArray":[0,0,0,0,0,0,0],"SoundFm":87.5,"SoundSystem":8,"SoundType":0,
 "UpdateTime":<epoch秒>,"Volume":50}
```

- `AlarmTime` 是 **epoch 秒**（对比 `TimePlan` 用「当天秒数」）。
- 开关只改 `EnableFlag`，整条记录全量重发。

## 8. 白噪声 `WhiteNoise/*`（JSON，实测）

```json
{"Command":"WhiteNoise/Get"}
{"Command":"WhiteNoise/Set","EndStatus":0,"OnOff":0,"Time":15,
 "Volume":[0,30,0,0,0,0,0,0]}
```

`Volume` = 8 个声道音量。App 打开页面即下发 `OnOff:0`（停止）。

## 9. 天气 `0x5D`（`SPP_SEND_NET_TEMP_INFO`，源码+实测）

源码 `CmdManager.N2(NetTemp)`：

```text
[0..1] 年 u16LE
[2]    月
[3]    日
[4]    时
[5]    分
[6]    条目数 N
[7..]  N*2 字节，逐条为 (值A, 值B) —— 温度档 + 天气图标码
[尾]   3 字节 0 填充
```

尾部 3 字节是 `new byte[num.length + 10]` 只写到 `7 + num.length` 的副作用，**不是数据**。

实测（App 连接时下发）：

```text
ea07 0c 0b 0e 00 28 | 09 04 0a 0d 0a 0d 0a 0d 09 0d ... 06 00 00 00
年=2026 月=12 日=11 时=14 分=0 N=40(0x28) ...
```

总长 90 = 7 + 80 + 3，与 `N=40` 完全吻合。

---

## 10. App 页面级流量特征（HCI 实测，实验 23）

用 Maestro 驱动 App 逐个打开功能页、同时抓 HCI，可以回答「某个功能到底发了什么」。
**只发 ACK 不等于做了事，只抓 logcat 也不等于抓全了**——结论如下。

### 10.1 App 会周期性重发整套握手（关键干扰项）

App 在**没有任何用户操作**的情况下，约每 20–40 秒重发一次初始化序列：

```text
Device/SetUTC → Tomato/ListCount → Tomato/SendOneByOne ×2 → Channel/DeviceGetMyClock
→ TimePlan/ListCount → TimePlan/SendOneByOne ×N → 0x5D 天气 → 0x5F → 0xBD 2F02 → …
```

**测量任何「某个操作触发了什么」时，必须先把这组命令排除**，否则会误判。
`scripts/sweep_report.py` 用「静置 50 秒采样到的命令集合」作为周期基线来做这件事。

另：重发时 `TimePlan/SendOneByOne` 会把设备上的 7 条日程计划**每条都重发一遍**，
所以「计划没有 ACK 但依然生效」是常态。

### 10.2 各页面进入时实际发送的命令

| 页面 | Fragment | 进入时发送 | 应答 |
| --- | --- | --- | --- |
| 相簿 | `ImageGridFragment` | `Photo/Enter`、`Device/GetStorageStatus` | 仅 `GetStorageStatus` 回 `{"Full":0}` |
| 歌词显示 | `LyricMainFragment` | `Lyric/Enter`、`Lyric/GetConfig` | **`GetConfig` 回 `{"Background":N,"TextEffect":N}`** |
| 白噪声 | `WhiteNoiseMainFragment` | `WhiteNoise/Get`、`WhiteNoise/Set{OnOff:0,...}` | 无 |
| 炫音工厂 | `MixerMainFragment` | `0x6A [00,00,01]`（离开时 `[00,00,00]`） | 无 |
| 趣味游戏 | `GameHorizontalMainFragment` | `0xA0 [01,01]`（离开时 `[00,00]`） | `04 A0 55` |
| 像素涂鸦 | `DesignFragment` | `0xBD`×N、`0x8B`×N | 走 `0x8B` 分块应答 |
| 私密聊聊 | `ChatEnterFragment` | **无独有命令** | — |
| 时间安排 | `WIfiPlannerMainFragment` | **无独有命令**（`TimePlan/*` 属周期握手） | — |
| 纪念日 | `WifiMemorialFragment` | **无独有命令** | — |
| 温馨留言 | `WifiVoiceFragment` | `Voice/Upload` → `BD 29` → `0xBE` → `Voice/Marked` | 见 §3.7 |
| 番茄时钟 | `TomatoMainFragment` | 无独有命令（列表在周期握手内） | — |
| 早安唤醒 / 音乐 / 定时开关 / 秒表 / 倒计时 / 天气预报 / 像素填色 / AI绘画 | 各自 Fragment | **无独有命令** | — |

**「打开页面没帧」是常态，不是不支持**（与 AGENTS.md §6.2 一致）。
这些页面的协议在用户**真正操作**时才触发，摸底必须点进去操作，不能只看首屏。

### 10.3 每个页面打开后都会发 `0xBD 2F02`

`SPP_SECOND_OPEN_SCREEN_CTRL (47)` 的**查询**分支。App 在切页后刷新一次屏幕开关状态，
回读 `04 BD 55 2F <0|1>`。自研客户端切页后也可照做，用来确认设备没被熄屏。

### 10.4 歌词外观可完整读写（补充 4.1 的 `Lyric/*` 行）

实测确认 App 与设备的交互是「写后立刻读回」：

```text
APP→DEV {"Command":"Lyric/Enter"}
APP→DEV {"Command":"Lyric/GetConfig"}
DEV→APP {"Command":"Lyric/GetConfig","Background":20,"TextEffect":0}

APP→DEV {"Command":"Lyric/SetConfig","Background":2,"TextEffect":0}
DEV→APP {"Command":"Lyric/GetConfig","Background":2,"TextEffect":0}   ← 回读即新值
```

`TextEffect` 实测取值（App 选项 → 值）：`混合=0`、`向上飞出=2`、`无效果=5`。
`Background` 取 `1..21`（`17..21` 是超宽屏机型专属资源，见 `LyricMainFragment.z2()`），
`Background=20` 会把设备推进图片轮播态。

**注意**：`Lyric/SetConfig` 的应答就是一条 `Lyric/GetConfig`，所以「写入是否生效」可以直接用回读判定，
不需要人眼确认——这在显示类命令里很少见。

### 10.5 摸底工具

| 脚本 | 作用 |
| --- | --- |
| `scripts/feature_sweep.py` | 驱动 App 逐页打开并采样 HCI，产出每页报告 |
| `scripts/sweep_report.py` | **离线**关联 logcat（SPP 写日志）与 HCI（完整字节）+ `FragmentUtils` 页面切换，重建每页流量 |

`feature_sweep.py` 的坐标点击会因页面栈漂移而点错，**结果必须用 `sweep_report.py` 的
`FragmentUtils` 关联来核对**——本次就是靠它发现「点 温馨留言 实际进了 `WifiVoiceFragment`」这类偏差。

报告里的 `(HCI)` 后缀表示「这条命令在 logcat 里没有记录，只有 HCI 有」。
`0x6A` 就是这样被发现的：

```bash
python3 scripts/sweep_report.py \
    --logcat artifacts/sweep/logcat-*.log.gz \
    --hci artifacts/sweep/hci-*.log.gz
# 炫音工厂  MixerMainFragment  0x6a(HCI)
# 趣味游戏  GameHorizontalMainFragment  0xa0×16(HCI)
```

归档的 `.gz` 证据可以直接喂进去（工具内部透明解压），所以这条结论可离线复现，不需要再动设备。
