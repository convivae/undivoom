# Divoom MiniToo 协议规范（静态拆解 + 实机对照）

本文档基于 `com.divoom.Divoom`（3.8.50 / 650）反编译源码与 `Divoom MiniToo-Audio` 实机日志整理，严格区分**已实机验证**与**仅静态定位、待独立发包验证**的内容。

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
| u8   | u8 (帧数)   | u16BE(ms)| u8 (8) | u8 (8) | u32BE      | N bytes   | u32BE + UTF-8 (可选)|
+------+------------+----------+--------+--------+------------+-----------+--------------------+
```

   - **头部 6 字节**：
     - `magic = 0x25`（十进制 `37`）；注意若走 native 回退 `pixelEncodeBlueHigh`（见下方容量限制），此处会改为 `0x22`（`34`）。
     - `validCnt`：有效帧数（`1..255`，两帧动画为 `2`）。
     - `speed`：帧间隔毫秒数，**大端 u16**（`PixelBean.getSpeed()` 最小兜底 `100` ms，UI 调速范围 `50..1000` ms）。
     - `rowCnt = 8`、`colCnt = 8`（128 = `8 * 16`）。
   - **原始像素输入格式**（`PixelDataView.O()` + `c4/b.k()` + `DesignGallery.S2()`）：
     - 每帧固定 `128 * 128 * 3 = 49,152` 字节（48 KiB）。
     - 像素排列为**平面行优先 RGB888**（`[R, G, B, R, G, B, ...]`，从上到下、从左到右，无 16×16 分块重排）。
     - 多帧直接首尾拼接为 `validCnt * 49,152` 字节。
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

---

## 3. `0x8F` 本地照片导入链路（已观察发送，播放选择未闭合）

- **前置/编码**（`CmdManager.a0()` → `T3/c.m(pixelBean, 0)`，`T3/c.java:665-728`）：

```text
1F | frameCount:u8 | frameDelay:u16BE | rowCnt:u8 (8) | colCnt:u8 (8)
   | jpegLen:u32BE | jpegBytes ...
   [| textLen:u32BE | textBytes]
```

- **传输**（`0x8F` `SPP_LOCAL_PICTURE = 143`）：与 `0x8B` 相同，先发 `00 | totalLen:u32LE`，收到 `04 8F 55 00 ...` 后发送 `01 | totalLen:u32LE | chunkIndex:u16LE | chunkBytes(<=256)`。
- **当前限制**：原 App 导入照片后硬件处于多图轮播状态，未能单独定格显示目标图片；在自研控制端优先使用 **`0x8B` Zstandard 路径**实现“发图即显示”。

---

## 4. 设备控制命令清单

### 4.1 `0x01 (SPP_JSON)` 通道（已实机验证部分指令）

负载为 UTF-8 JSON 字符串（无结束符），封装在 `0x01` 新模式帧中（`bluetooth/r.java:452-462`）。Mac 独立脚本实测确认：**无需携带 `Token`、`UserId`、`DeviceId` 等账户/冗余字段即可生效**。

| 命令 (`Command`) | 关键字段 | 状态 | 说明 |
| --- | --- | --- | --- |
| `Channel/SetBrightness` | `Brightness` (`int`) | **Mac 独立脚本实机验证通过** | 极简 `{"Command":"Channel/SetBrightness","Brightness":15}` 即可改硬件亮度，再用 `0x31` 读回确认由 30 → 15 → 35；屏幕明暗变化由用户确认 |
| `Device/GetStorageStatus` | 无必需业务字段 | **Mac 独立脚本实机验证通过** | 极简 `{"Command":"Device/GetStorageStatus"}` 返回 `04 01 55` + `{"Command":"Device/GetStorageStatus","Full":0}` |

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
