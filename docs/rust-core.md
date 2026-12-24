# Rust core（`crates/divoom-core`）

协议层的唯一实现。Android 和 macOS 客户端都只依赖它，不各自重写协议。

## 设计原则

**1. 不碰 IO。** core 不知道字节怎么到设备。它只定义 `Transport` trait：

```rust
pub trait Transport {
    fn send(&mut self, bytes: &[u8]) -> Result<()>;
    fn recv(&mut self, timeout: Duration) -> Result<Vec<u8>>;
    fn close(&mut self);
}
```

macOS 用 IOBluetooth RFCOMM、Android 用 `BluetoothSocket`、测试用 `MockTransport`。
分块边界无所谓——`StreamParser` 负责重组；但**顺序和可靠性必须保证**。

**2. 用类型编码已验证的事实。** 不是靠注释提醒，而是让错误用法编译不过或返回 `Err`：

| 危险 | API 层面的防护 |
| --- | --- |
| 设备自带喇叭，手机静音无效 | `Session::mute()` 写 0 **并回读校验**，没静音就返回 `false` |
| 记分板/噪音检测持续鸣叫 | `Tool::is_noisy()` 标记；`Session::stop_all_tools()` 停掉全部 8 个槽 |
| `Sys/SetConf` 整份覆盖 | `SysConf::to_json()` 永远输出全部 33 个字段，无法构造部分写入 |
| 破坏性命令 | 列在 `command::forbidden`，**不提供任何封装函数** |
| `TimePlan` 用当天秒数、`Alarm` 用 epoch 秒 | 两个独立类型，字段名分别是 `start`/`end` 和 `time` |

**3. 黄金测试锁住实测字节。** 凡是抓到过真实帧的地方，测试直接断言那串 hex：

```rust
// Captured: `python3 scripts/minitoo.py vol`
assert_eq!(encode(0x09, &[]), hex("010300090c0002"));
// Captured: power-on + Mon/Fri
assert_eq!(slot.to_frame().unwrap().payload, hex("01000101000022000000"));
```

天气最严格——90 字节抓包**解出来再编码回去必须逐字节相同**。

## 模块

| 模块 | 职责 | 关键类型 |
| --- | --- | --- |
| `frame` | 帧编解码、流式重同步、ACK | `Frame` `Ack` `StreamParser` |
| `command` | 命令号、子命令号、禁用清单 | `Command` `Ext` `ScreenState` |
| `panel` | 面板几何（160×128）与帧尺寸校验 | `Panel` |
| `display` | 显示文件（`0x8B`）、相簿（`0x8F`）、自定义表盘（`0x8C`）、通用服务器文件（`0xBE`）、分块与重传状态机 | `DisplayFile` `PhotoFile` `CustomFaceFile` `ServerFile` `ChunkSender` |
| `render` | 纯 Rust 5×7 ASCII 像素帧缓冲（无字体/图形库依赖） | `Framebuffer` `Color` |
| `tools` | 秒表/记分板/噪音/倒计时 | `Tool` `ToolState` `Countdown` |
| `schedule` | 定时计划、闹钟、开关机计划 | `TimePlanItem` `Alarm` `PowerSlot` `WeekMask` |
| `config` | 系统配置（整份覆盖） | `SysConf` |
| `device` | 音量、屏幕、表盘（`KNOWN_CLOCK_IDS` 含 `984`）、自定义动画、炫音/游戏、恢复、时间、天气 | `WallClock` `Weather` `RecoveryStep` `local_custom_id` |
| `transport` | 字节通道抽象 + 内存 mock | `Transport` `MockTransport` |
| `mock_device` | 有状态假设备、故障注入 | `MockDevice` `MockFault` |
| `session` | 一条连接：请求/响应匹配与高层操作 | `Session` `TransferReport` |

依赖只有 `serde` / `serde_json` / `thiserror` / `zstd`（`zstd` 可关）。

## 成功分四层，core 只能观测前三层

```
发送 → 设备应答 → 协议完成 → 肉眼可见
```

`Session` 能确认前三层。**屏幕是否真的变了，线上探测不到**，必须由人确认。
所以 `TransferReport` 只报告分块数、写入次数、重传请求、节奏——不给"显示成功"这种承诺。

## 测试中抓到的一个真实 bug

`wait_for` 原本在找到匹配帧时立即 `return`，把同一次读取里解析出的**其余帧全丢了**：

```rust
// 错：剩下的帧随 Vec 一起被 drop
for frame in self.parser.feed(&bytes) {
    if predicate(&frame) { return Ok(frame); }
    self.backlog.push(frame);
}
```

`stop_all_tools` 连发 8 帧时因此超时。修法是先全部入队再查找：

```rust
loop {
    if let Some(i) = self.backlog.iter().position(&predicate) {
        return Ok(self.backlog.remove(i));
    }
    let bytes = self.transport.recv(deadline - now)?;
    self.backlog.extend(self.parser.feed(&bytes));  // 不丢帧
}
```

已加两个回归测试锁住。

## 跨语言互操作验证

Rust 的 Zstandard 压缩器与已实机验证的 Python 管线（`scripts/minitoo.py`）对比：

```
rust compressed:   774 bytes
python compressed: 774 bytes
identical to rust: True
```

参数必须一致，否则设备端解码器可能失败：

- `Frame_Content_Size` **必须**写入（流式编码器做不到，所以用一次性 `compress2`）
- 窗口上限 2^17（`--long=17`）
- 不写 checksum（`--no-check`）
- 等级 20

## macOS 传输实现与实机冒烟（`crates/minitoo-cli`）

core 不含 IO，平台链路在 `crates/minitoo-cli`：

| 文件 | 作用 |
| --- | --- |
| `src/bridge.rs` | `BridgeTransport`：把 `scripts/spp_bridge.swift` 的行式 stdio 包成 `Transport`（断线返回 `Error::Transport`） |
| `src/main.rs` | `minitoo` CLI：`smoke` / `mute` / `volume` / `lyric-config` / `restore-clock` / `stop-tools` / `mixer` / `games` / `custom-face` / `custom-animation` / `monitor` / `mascot` / `mascot-preview` / `render-test` / `raw` |
| `src/sampler.rs` | 本机采样：CPU 增量、Activity Monitor 口径内存、64 位网络计数、IOKit 电池功率 |
| `src/remote.rs` | 云电脑（一次 SSH）与安卓手机（USB ADB）采样 |
| `src/monitor.rs` | 三页轮转监控：渲染、去重推帧、动态页面集、指数退避断线重连 |
| `src/mascot/` | 黑客绿 ASCII 字符画猫捉老鼠动态桌宠（`mod.rs` / `sprites.rs` / `cat.rs` / `mouse.rs`，独立猫鼠双控制器） |

桥协议（已存在，不是新写的）：

```text
stdout: READY mtu=666 channel=1 name=... address=...
stdout: RX <hex>
stdout: CLOSED
stdin:  TX <hex>
```

`recv(timeout)` 由一条读取线程 + `mpsc::recv_timeout` 实现——`std::process::ChildStdout`
没有带超时的读，而 core 的会话循环需要「超时返回空」而不是阻塞。

**为什么复用 Swift 桥而不是重写 IOBluetooth**：`scripts/spp_bridge.swift` 是与实机对照过的路径，
再写一份 Rust 版等于让两套实现互相漂移。core 只负责协议，链路交给已验证的代码。

### 实机冒烟结果

```bash
cargo run -q -p minitoo-cli -- smoke
```

实测输出（2026-12-11，MiniToo，`b1-21-81-3e-da-a2`）：

```text
ready: mtu=666 channel=1 name="Divoom" address=b1-21-81-3e-da-a2
1. mute and verify            ok: 0x09 -> 00
2. read volume                ok: volume = 0
3. query screen state         ok: screen on
4. read tool state (0x71)     tool 0..7 全部解析（含 4..7 的 Unmapped）
5. read Lyric/GetConfig       ok: {"Background":20,"Command":"Lyric/GetConfig","TextEffect":0}
6. restore the clock face     sent: 0x9F + clock list + SetClockSelectId(996)
```

这一步同时证明了几件事：**帧编解码、ACK 匹配、字节命令、JSON 命令、回读校验、时钟恢复**
在真实链路上都能跑通，而不只是对着 `MockTransport`。

第 6 步的可见结果仍需人眼确认——core 端拿不到显示状态回读，这一层永远无法自动化。

## 硬件监控（`minitoo monitor`）

三页轮转：本机 / 影子云电脑 / 安卓手机，每页 8 秒，推送间隔 2 秒，表头只显示 `HH:MM`
（带秒会让「画面未变就跳过」失效）。远端每 5 秒刷新一次；离线数据源对应的页面从轮转里
移除，恢复后自动加回。渲染走 core 的纯 Rust 5×7 字体，编码留给 `ZstdCompressor`。

**连接由 monitor 自己持有**，因为断线后必须能重建会话：

| 事件 | 行为 |
| --- | --- |
| 启动 | 最多等 20 秒拿到 RFCOMM `READY`，然后停掉 8 个工具槽 |
| 推帧失败 | 关闭会话，`last_sent` 清空（重连后必须重推第一帧） |
| 重连 | 2s→4s→8s→…→30s 退避，每次尝试最多等 6 秒 `READY` |
| 重连成功 | 先 resync：停工具 + `0x9F` + 选回表盘；失败就继续重连 |
| Ctrl-C | 退避睡眠以 100ms 为粒度检查停止标志，最多被一次 `READY` 等待挡住 |
| 正常退出 | 停工具 + 恢复表盘，打印推帧数/跳过数/重连次数 |

`BridgeTransport::recv` 在读线程结束时返回 `Error::Transport`，而不是继续返回空数据——
否则断线会退化成一个又一个超时，永远发现不了链路已经没了。
`connect_with_ready_timeout` 让重连用 6 秒预算：20 秒的等待发生在 `IOBluetooth` 内部，
期间看不到停止标志，会让恢复和 Ctrl-C 都显得卡住。

**监控不修改用户音量**，只停工具。设备自带喇叭，但监控本身不出声。

### 实机断线验证（2026-12-14）

强制关闭 Mac 蓝牙 8 秒再打开：

```text
send failed: transport error: write to bridge failed: Broken pipe (os error 32); reconnecting
connect failed: timed out waiting for bridge READY (6s); retrying in 2s
connect failed: timed out waiting for bridge READY (6s); retrying in 4s
connected: Divoom (b1-21-81-3e-da-a2)
resyncing: stopping tools and restoring the clock face
reconnected (1 total); resuming monitor
```

退避递增确认到位（2s → 4s → 8s），蓝牙恢复后约 13 秒内回到推帧状态，
Ctrl-C 退出仍恢复表盘并打印 `1 reconnects`，事后 `0x09` 回读音量仍是 `00`。

## ASCII 字符画动态桌宠（`minitoo mascot`）

基于 `divoom_core::render::Framebuffer`（5×7 字体）与 `0x8B` 多帧显示链路渲染的全屏猫捉老鼠动态桌宠
（见 [device-verification.md §实验 32](device-verification.md#实验-32纯-rust-ascii-字符画桌宠动画猫捉老鼠实机验证)）：

- **双独立控制器**：`MouseController` 与 `CatController` 互不修改对方状态，每帧通过 `World` 交换只读观测；
- **视觉规范**：纯侧面轮廓（水平镜像自动翻转 `/ \ ( ) < > [ ] { } \``）、双线粗短腿 + 圆爪、
  禁用 `#` 避免井号网格噪点、`CELL_W = 6`、克制暗绿配色；
- **流式推帧**：每批 48 帧（100–130 ms/帧，Zstd L3 约 44–54 KB），退出或 `Ctrl-C` 自动恢复表盘 `996`。
  支持 `minitoo mascot-preview` 离线导出 BMP 帧审图。

## 命令

```bash
cargo test --workspace                      # 129 core 单元 + 13 集成 + 4 文档 + 10 CLI 单元
cargo clippy --all-targets -- -D warnings   # 零警告
cargo doc --no-deps                         # 零警告
python3 scripts/diff_core.py                # Rust vs Python 68/68 逐字节一致
cargo run -p divoom-core --example interop  # 导出压缩结果供 Python 对比
```

## 尚未实现

| 项 | 原因 |
| --- | --- |
| `Transport` 的原生蓝牙实现 | 平台相关，属于 macOS/Android 客户端 crate（当前 CLI 复用 `spp_bridge`） |
| JPEG 编码 | core 收已编码的字节，编码留给客户端 |
| 歌词（AVRCP） | 依赖平台媒体会话，不在 SPP 协议内 |
| 声音类命令封装 | 按约定暂缓；`Alarm`/`WhiteNoise` 已有类型但不要在实机触发 |

（注：MiniToo 的自定义动画已通过 `Channel/SetCustom` + `BD 30` + `0xBE` `ServerFile` 完整实现并实机验证；`CustomFaceFile`（`0x8C`）保留给 legacy 机型。）

## 加新命令的流程

1. 在 `docs/protocol-spec.md` 找到或补上字节布局，**必须附实测样本或源码位置**
2. 在对应模块加类型 + 构造函数，范围校验用 `Error::out_of_range`
3. 写黄金测试：能抓到真实帧就断言那串 hex
4. `cargo test && cargo clippy && cargo doc` 全绿
5. 更新本文档的模块表
