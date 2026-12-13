# 测试策略

## 为什么不比「客户端 vs core」

按我们的架构，客户端**不自己编码帧**——它调用 core。两者字节必然相同，这个对比测不出任何东西。

真正需要比的是 **Rust core vs 已实机验证的 Python 管线**（`scripts/minitoo.py`）。Python 是硬件确认过的参考实现；core 是新写的。两者对同一操作必须产生**逐字节相同**的线上数据。

## 四层

| 层 | 做什么 | 成本 | 覆盖 |
| --- | --- | --- | --- |
| **T1 差分** | core 与 Python 对同一组操作生成字节，逐字节 diff | 离线，秒级 | 所有构造器 |
| **T2 抓包回放** | 真实设备流量做 fixture，core 必须能解析并还原 | 离线，秒级 | 真实数据形态 |
| **T3 假设备** | 模拟设备状态机（重传、逐块 ACK、主动推送） | 离线 | 会话逻辑 |
| **T4 实机冒烟** | 真实设备 + 人眼确认 | 在线 | 最终裁判 |

T1–T3 全自动，可以进 CI。**T4 无法自动化**——线上探测不到显示状态，只能由人确认。

## T1：差分测试（已实现）

```bash
python3 scripts/diff_core.py              # 62 个向量
python3 scripts/diff_core.py --verbose    # 打印每个向量
python3 scripts/diff_core.py --keep DIR   # 保留输入输出供排查
```

两侧：

- `crates/divoom-core/examples/emit_vectors.rs`（Rust）
- `scripts/emit_vectors.py`（Python，复用 `minitoo.py` 的构造器）

输入由 `diff_core.py` 生成并共享：`frame.rgb`（确定性像素）和 `photo.jpg`。
输出格式 `名字<TAB>hex|json<TAB>值`，两边排序后逐行比对。

**覆盖 62 个向量**：帧编码、时间同步、开关机计划（6 种抓包变体）、
工具（8 槽查询 + 8 槽停止 + 记分板 + 倒计时）、天气往返、屏幕/表盘/音量、
`0x8B` 显示文件（含 zstd 与全部分块）、`0x8F` 照片（含前导帧与全部分块）、
6 个 JSON 命令。

### T1 已经抓到的真实 bug

`SysConf` 的 `latitude`/`longitude` 原本是 `f32`。`serde_json::to_value()` 会把 `f32`
提升成 `f64`，于是线上发的是：

```
rust  : 31.15999984741211      ← 错
python: 31.16                  ← 对
```

单元测试测不出这个——黄金测试只校验「有人想到要断言的东西」。差分测试把它揪了出来。
已改用 `f64`（JSON 数字本来就是 double），并加了回归测试。

**教训**：只要有两个独立实现，就值得做差分；它能发现「两边都自洽但线上不同」的问题。

## T2：抓包回放（已实现）

`crates/divoom-core/tests/capture_replay.rs` 用 `scripts/app_connect_seq.json`
（36 帧真实 App 连接序列，HCI 抓取后脱敏）验证：

- 每帧编解码往返一致
- 36 帧拼成一条流后能完整解析
- **逐字节喂入**也能解析（RFCOMM 不保留我们的分帧）
- 帧数与命令分布符合抓包（10 个 `0xBD`、7 个 JSON）

### T2 发现的一个细节

抓包里有一帧用**小写 `command` 键**，且是响应形状（带 `returnCode`）：

```json
{"FileType":0,"Version":0,"command":"Device/GetFileVersion","returnCode":0,...}
```

只认 `Command` 的客户端会静默丢掉它。已加专门测试锁定。

### 素材缺口

`0x8F` 那次 79 帧抓包**只留了重组后的 JPEG**，原始帧没存。
以后抓包要直接存 fixture——原始帧比结论更有价值。

## 解析器健壮性（已实现）

`crates/divoom-core/tests/parser_robustness.rs`。`StreamParser` 处理不可信字节，
最容易在对抗输入下崩，所以单独测：

- 200 组随机字节**不 panic**，且产出的每帧都能独立解码
- 有效帧混在噪声里、且分片大小随机时，**不会凭空造帧**
- 截断的帧不会被提前吐出
- 假起始标记声明 65535 字节时，缓冲区**不会无限增长**
- `reset()` 能清掉卡住的候选
- 载荷里塞满 `0x01`/`0x02` 不会被误切

随机数用确定性 xorshift，失败可复现。

## T3：有状态假设备（已实现）

`crates/divoom-core/src/mock_device.rs` 提供 `MockDevice`，直接实现 `Transport`，
可以像真机一样传给 `Session`。它不是简单脚本回放，而是维护：

- 音量、屏幕开关、当前表盘、已注册表盘列表、歌词配置、存储状态
- `0x8B` 显示、`0x8C` 自定义表盘、`0xBE` 服务器文件的接收进度
- START ACK、索引跳变时的重传请求、重复块忽略、完成状态
- `BD 2B 00` 后主动推送 `Channel/DeviceGetMyClock`
- 静默 JSON 命令（切表盘、注册 ClockList）与有应答 JSON（存储、歌词配置）

可注入 `MockFault::{DropNextAck, RejectNextStart, DisconnectOnSend}`，
并可通过 `MockDeviceConfig::reply_latency` 设置应答延迟。

**硬件事实优先**：MiniToo 的 `0x8B` 实测只有 START ACK，数据块没有逐块 ACK；
因此 mock 也只在索引跳变时发 `04 8B 55 01 <missing:u16LE>`，没有伪造逐块 ACK。
`0xBD 0x13` 节奏提示属于其它固件路径，本 mock 不模拟。

覆盖的会话行为包括：静音回读、显示传输完成、缺失块重传、legacy 自定义表盘、
MiniToo 自定义动画（`Channel/SetCustom` → `BD 30` → `0xBE`）、服务器文件、
时钟恢复、丢 START ACK 超时、拒绝 START、链路断开。

## T4：实机冒烟（需要人）

只有这层能确认「屏幕真的变了」。原则：

- **短延迟（3–10 s）+ 长观察窗口**，不要让人盯着设备等
- 视觉检查点**聚合到最后**一次性确认
- 先 `minitoo.py mute`，工具类全部停掉，测完 `restore-clock`
- 手机 App 与 Mac 不能同时连接；交接用 `blueutil --power 0/1`

## 每次改动的检查清单

```bash
cargo test -p divoom-core                  # 141 个测试
cargo clippy -p divoom-core --all-targets  # 必须零警告
cargo doc -p divoom-core --no-deps         # 必须零警告
python3 scripts/diff_core.py               # 68 个向量必须全一致
python3 scripts/check_doc_anchors.py       # 文档锚点
```

改了协议构造器就要跑差分测试——这是唯一能发现「与已验证实现不一致」的手段。
