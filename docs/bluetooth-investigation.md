# Divoom 蓝牙通信链路：第一阶段

## 结论与边界

本阶段使用当前 USB 连接手机提取实际安装的 APK，并结合被动读取的蓝牙状态和 App 日志分析。没有安装修改版 App、修改手机设置、启用抓包、主动发送硬件控制命令或升级固件。

**已确认：当前 MiniToo 的控制连接使用经典蓝牙 RFCOMM/SPP，不是 BLE/GATT；音箱连接另有 A2DP/HFP。**

**静态确认：命令封包、接收分发、图片文件开始请求、256 字节数据分片、按编号重传均已定位。静态图片存在 JPEG 封装路径，不必先完整复刻原生像素压缩器。**

尚未完成图片发送的端到端抓取、固件能力验证、全部动画编码及 macOS 端实机连接。不能把 APK 中支持的功能视作此硬件全部支持的功能。

### 实机更新：亮度实际走 JSON 命令

随后用户在原 App 调亮度，记录到 **`SPP_JSON（0x01）` 内的 `Channel/SetBrightness`**，亮度值依次为 47、10、46、36；四次均有 232 字节 SPP 写入事件。`writeWifiJson` 是方法日志名称，不代表这次用了 Wi-Fi。

因此下文 `0x31/0x32` 只说明 APK 中有这些命令，**不能作为当前 MiniToo 亮度界面的实际协议**。完整结论及边界见 [实机验证记录](device-verification.md)。用户已明确确认实体屏幕随之变亮、变暗，原 App 的可见效果验证通过。当前未观察到明确的亮度协议应答，蓝牙独立作用、联网及账户字段依赖仍待验证。

## 1. 目标身份

| 项目 | 记录 |
| --- | --- |
| 手机 | OPPO Find X9，ADB 序列号已省略（完整值仅保存在本地 `artifacts/evidence/runtime/active-session.json`） |
| 实际包名 | `com.divoom.Divoom` |
| App 版本 | 3.8.50，versionCode 650 |
| SDK | minSdk 24，targetSdk 36 |
| APK | `artifacts/apk/divoom-3.8.50-650.apk` |
| APK SHA-256 | 44037a264ff8d0b54bb9f691de003d218c6f379ee10a050884c3551b52ab2596 |
| 蓝牙设备名 | Divoom MiniToo-Audio |

用户最初提供的包名大小写与安装包不同；实际目标为 `com.divoom.Divoom` 。此前的旧手机（序列号已省略）已不在 ADB 列表中，未继续访问。

本地材料保存在 `artifacts/` ，已加入 gitignore。完整蓝牙 dumpsys 可能包含其他设备信息及配对相关数据，不应直接发布。APK 与反编译源码也不应作为自己的应用源码分发。

REA 包信息原始证据：
- ev_2ebfc52f13d601fa0a5184b15f4a1fca495d27ad4d0eb7c376adf855255411d1
- 摘要 ev_da05ace0d01054d7fdb38cf0705cecac2ce62e4337776befd3e81376bb9416ef

REA 统计 15,280 个类、5,372 个资源；本地 JADX 1.5.6 输出 15,180 个 Java 文件，报告 70 个反编译错误。类数量与源码文件数量不要求相等。反编译文本不是可直接编译的原始源码，存在混淆、合成成员及控制流恢复错误。

## 2. 实际传输方式

### 静态调用链

以下源码路径均相对于 `artifacts/decompiled/sources/com/divoom/Divoom/`（跨包路径另列） ：

~~~text
用户操作 / 显示内容模型
  → bluetooth/CmdManager.java：生成命令负载
  → bluetooth/u.java:c()：选择新旧封包方式
  → bluetooth/r.java：连接状态、发送队列、节流、接收线程
  → bluetooth/q.java：RFCOMM/SPP socket 的 InputStream/OutputStream
  → Android 蓝牙栈
  → MiniToo

MiniToo 返回字节
  → q.read()
  → r 的接收线程
  → u.b() 拆帧
  → u.h() 解读应答、事件及重传请求
  → 对应显示模型 / 状态事件
~~~

关键定位：
- q.java:16：SPP UUID 00001101-0000-1000-8000-00805F9B34FB。
- q.java:83：createInsecureRfcommSocketToServiceRecord；connect() 成功后取输入输出流，最多尝试三次。
- r.java:310 附近：连接线程明确 new q()，取消扫描后连接。
- r.java:570–609：状态 0/1/2 分别对应未连接、连接中、已连接；成功后选择设备型号、启动接收线程、通知界面。
- r.java:106–180、435–450、499–530：命令与图片发送入口及节流。

**运行时佐证**：本次蓝牙快照出现 19:13:24 的 UUID 00001101 RFCOMM 已连接事件；同一 MiniToo 的 ACL 为 BR/EDR:Y、LE:N。App 进程还输出 SPPService 发送日志以及 SppDecodeHolder 十六进制应答。因此不只是由类名推测。

本地记录：artifacts/evidence/bluetooth-current.txt 与 app-bluetooth-logcat.txt。

### BLE 代码为何不能直接用作 MiniToo 结论

APK 中 bluetooth/e.java 确实实现 GATT：
- 匹配特征 UUID 49535343-1e4d-4bd9-ba61-23c647249616。
- 设置通知并写 CCCD 00002902-0000-1000-8000-00805f9b34fb。
- 每次写入最多 20 字节，等待写回调并有额外间隔。

它由另一套 bluetooth/f.java 流程调用，而不是 r 的 SPP 主连接线程。需要另行研究该流程对应的设备/配置用途，不能据此宣称 MiniToo 可通过 CoreBluetooth 控制。

### 音箱链路

bluetooth/a.java:159–193 使用 BluetoothA2dp 和 BluetoothHeadset，并尝试通过反射连接。运行时 MiniToo 在 A2DP 和 HEADSET 的连接列表中均出现。

因此要区分：
- 音量/播放状态等控制命令：可出现在 SPP 应用协议内。
- 实际音频流：系统音频蓝牙 profile 的职责；不应把音乐 PCM 塞进图片命令。

未抓取实际音频流，不声称已验证音频编码或播放效果。

## 3. 应用命令帧

新模式 u.k() 的格式：

~~~text
01 | length:u16LE | command:u8 | payload:N | checksum:u16LE | 02
~~~

- 整帧未转义大小为 N + 7。
- length = N + 3，即长度字段自身、命令和负载的大小；整帧大小 = length + 4。
- checksum = sum(length 两字节 + command + payload) mod 65536；不是 CRC。
- 起止字节为 0x01 / 0x02。

旧模式 u.l() 对中间区域做转义：01 → 03 04、02 → 03 05、03 → 03 06。不能一概给所有型号转义。

DeviceFunction.java:807 默认设 NewMode，833 仅在旧 Timebox 分支设 OldMode；MiniToo 分支使用 NewMode。这里的 NewMode/OldMode 是**应用帧规则**，不是 BLE 与经典蓝牙的区别。

REA 方法证据：ev_5ae7a472f27dab4d8fc75b0fa749e468cd94ad8081a80c40b5f92b435ca87bc0；本地 u.java:198、1099–1174。

### 被动日志中的真实应答

~~~text
01 07 00 04 BD 55 2F 01 4D 01 02
~~~

含义：command=04（SPP_COMMAND_CHECK），被应答命令 BD（扩展命令），状态 55，扩展数据 2F 01。该样本不是图片传输应答，不据此推断图片已发送成功。

离线验证：length=7、整帧大小=11，校验和 014D 与记录相同；检查记录在 artifacts/evidence/frame-check.txt。u.h() 对 55 按成功应答分发；BD 后的数据进入扩展命令解析。

### 已定位的常用命令编号

| 命令 | 编号 | 证据范围 |
| --- | --- | --- |
| 设置 / 查询音量 | 08 / 09 | 枚举及 CmdManager；支持范围未测 |
| 设置 / 查询播放状态 | 0A / 0B | 枚举；具体状态取值待补 |
| 查询 / 设置屏幕亮度（另一命令路径） | 31 / 32 | CmdManager.j0 / E0；本次 MiniToo 界面实际使用 JSON，范围待测 |
| 设置 / 查询显示模式 | 45 / 46 | CmdManager.C / B |
| 新动画传输 | 8B | CmdManager.n，带握手和重传 |
| 本地图片传输 | 8F | CmdManager.a0，带握手和重传 |
| 扩展命令 | BD | 多种二级控制入口 |

例如查询音量的新模式帧由静态规则计算为 01 03 00 09 0C 00 02。本阶段**没有发送**此帧。

## 4. MiniToo 显示文件链路

### 型号选择

DeviceFunction.java:1344 通过名称前缀 Divoom MiniToo 选择 MiniToo（型号值 41）；902–956 的分支选择 DevicePixel128、BlueHighPixelArch、NewAniSendMode2020，并声明音乐、SD、麦克风、闹钟能力。

这说明 App 为它选择 128×128 级显示编码；物理分辨率及固件版本仍应实机核实，不能混用 16×16 的 Ditoo 编码。

### 静态图片路径：标准 JPEG 已有入口

~~~text
BluePixelPictureModel.h(PixelBean)
  → CmdManager.a0(PixelBean)
    → T3.c.m(PixelBean, 0)：JPEG 显示文件封装
    → c4.h：切成最多 256 字节数据块
    → 8F 开始请求
MiniToo 返回允许发送的应答
  → u.h()
  → BluePixelPictureModel.i()
  → r.J() 发送文件分片
MiniToo 请求某个分片重传
  → BluePixelPictureModel.g(index)
  → r.H() 重发对应缓存帧
~~~

CmdManager.a0 的 REA 证据：ev_496103211920ec768ccc61b9afe31a4b284acf4318d3628470f195a9dece9370。

JPEG 内容封装，T3/c.java:665–723：

~~~text
1F | frameCount:u8 | frameDelay:u16BE | rowsIn16PixelUnits:u8 | columnsIn16PixelUnits:u8
   | jpegLength:u32BE | jpegBytes
   | ... 其他帧 ...
   [| textLength:u32BE | textBytes]  // 仅存在非空文本时附加
~~~

注意：外部命令帧及文件传输元数据采用小端，但这个 JPEG 内容封装采用大端。128×128 内容在这里是 rows=8、columns=8。JPEG 由 Android Bitmap.compress 生成；本次路径以质量 100 起步，未设体积上限。

该格式来自静态调用链；后续实测确实走 JPEG 文件路径，18,497 字节并有 73 次发送。用户报告仍在多图轮播，指定图片显示未验证通过；完整 TX 内容、多帧与可选文本边界也需要实际样本。

### 8F 文件传输元数据

开始请求负载：

~~~text
00 | displayFileLength:u32LE
~~~

数据分片负载：

~~~text
01 | displayFileLength:u32LE | chunkIndex:u16LE | chunkBytes:最多256
~~~

依据 CmdManager.a0 和 p027c4/h.java:174–205：总长 4 字节、分片编号 2 字节，编号从 0 开始。这些负载还要包在第 3 节命令帧里；不要把 JPEG 原文件直接写入 socket。

u.java:299–333：8F 的成功应答数据 0 触发发送；1 携带 u16LE 分片编号，触发重传。代码还有其他设备的完成通知分支，MiniToo 是否要求最终完成确认尚待抓取。

### 动画路径与原生库

CmdManager.n / DesignSendModel 存在 8B 新动画路径，同样先发送 00 + 文件总长，再按请求发送或重传。编码器 c4.h → T3.c.f() 会尝试 Zstandard，必要时调用 NDKMain.pixelEncodeBlueHigh；另有 GIF/JPEG 路径。**不能把这些路径当作互换的固件保证。**

NDKMain 的像素、动画和部分音频编码位于 libtimebox.so。本次仅提取 arm64 库，未进行 native 反编译：
- artifacts/native/libtimebox.so
- SHA-256 a78c65db4f7dbbf616e10aec7c59305a628c53715717a985e3edabed65d4aef4

## 5. 发送节奏及接收注意事项

- 普通命令队列在写入后等待约 40ms。
- 图片发送使用 DeviceFunction.f17178U0，默认 40ms，但允许调整。
- 256 字节是此图片路径的**内容分片大小**，不是 BLE MTU 或 RFCOMM MTU。
- 后续 MiniToo 实测 73 次图片发送间隔约 5.6ms；返回的 `BD/13` 配置值为 5。默认 40ms 不代表所有会话都采用 40ms。
- JSON 路径的 2048 字节切块是另一条发送路径，不应用于替代图片协议。
- Socket 是字节流：未来接收实现必须处理半帧、粘连帧及连接关闭，不能假定 read() 一次对应一帧。
- 原 App 的 u.b() 对小于 5 字节的输入直接返回，没看到完整跨 read 缓冲机制；u.h() 的该处也没看到校验和验证。重建实现不应照抄这些弱点。
- 有些 Java 控制流恢复明显异常，例如 BluePixelPictureModel.i() 中提前 return 的位置；握手状态机细节要用 smali/方法级反编译或实际样本复核。

### 单帧绘画的实际显示路径

后续原 App 实测像素涂鸦：进入编辑页自动发送 29 字节 Zstandard 显示文件；绘制红线后自动发送 67 字节文件，均通过 `0x8B` 开始请求与一片数据发送。用户确认初始画布和红线都出现在硬件上，无需手动点击播放。

红线数据写入大小为 81 字节，与已知分片和外层格式吻合。这是当前 MiniToo 自定义单帧显示的有效调查入口；不要把它与照片导入 `0x8F` 混为一谈。尚未独立复刻，完整 TX 数据、两帧播放及断网条件仍未验证。

## 6. Android / macOS 的含义（尚非技术选型决议）

- Android：已有明确 RFCOMM/SPP API 路径，复刻控制通道有直接依据。
- macOS：CoreBluetooth 提供 BLE/GATT，不能因为名称含 Bluetooth 就用于此 SPP 连接。需验证目标系统可用的经典蓝牙 RFCOMM 接口（如 IOBluetooth）及权限/发布限制。
- 跨端可复用的候选部分是应用命令与显示文件格式；传输适配和系统音频播放需要分别处理。
- 当前证据不足以决定框架、语言或分发方式；不先创建跨平台工程。

## 7. 下一轮取证与完成标准

| 问题 | 当前状态 | 下一证据 |
| --- | --- | --- |
| 当前连接是 SPP 还是 BLE？ | 已答：SPP，有静态与运行时佐证 | 后续每次按实际设备复核 |
| 命令帧、长度、校验、转义？ | 静态已答，真实应答吻合 | 抓取更多收发样本 |
| MiniToo 静态图片传输？ | 已观察 JPEG 18,497 字节、8F 开始应答及 73 次发送；用户报告仍轮播，指定图片显示未通过 | 核对接收完成、素材保存与播放选择 |
| 动画压缩算法及可用格式？ | Zstandard 单帧路径已观察：初始文件 29 字节、红线文件 67 字节，用户确认自动显示；多帧未测、native 回退未拆 | 两帧动画样本、完整 TX 内容；必要时 focused native 反编译 |
| 启动时的完整查询/初始化序列？ | 未答 | 从连接前开始保留 App/HCI 日志 |
| 手机控制是否可完全离线？ | 未答：亮度同时存在 JSON/SPP 与网络请求路径 | 已缓存素材情况下断网测试；需用户同意 |
| macOS 独立控制？ | 未答 | 在实际 macOS 上验证 RFCOMM 支持及连接占用 |
| 实际音频播放效果？ | 未答 | 单独系统音频播放测试 |

建议下一轮先保持手机与硬件连接，由用户在原 App 中依次调亮度、切显示模式、发送一张纯色图片和一个两帧动画。先用限定 App 进程的日志；若缺失完整 TX 字节，再经用户同意开启蓝牙 HCI snoop。抓取内容只保留目标设备通信，避免发布完整手机日志。

涉及写入或改变连接的步骤应先确认；不测试固件更新、恢复出厂、未知持久化命令或最大音量。
