# undivoom

研究用户拥有的 Divoom 硬件通信，目标是提供简洁的 Android 与 macOS 控制工具。

- [蓝牙通信链路调查（第一阶段）](docs/bluetooth-investigation.md)
- [基础能力实机验证记录](docs/device-verification.md)
- [MiniToo 协议规范（静态拆解 + 实机对照）](docs/protocol-spec.md)
- [协议能力覆盖盘点与未实现功能优先级](docs/feature-coverage.md)
- [待办清单（逐项推进）](TODO.md)
- [领域术语](GLOSSARY.md)

当前已提取手机上的 `com.divoom.Divoom` 3.8.50，并确认 MiniToo 控制链路使用经典蓝牙 RFCOMM/SPP。尚未实现正式的控制客户端；`scripts/` 下为 macOS 独立协议测试工具（`spp_bridge.swift` + `minitoo.py`），已在实机上跑通亮度、亮息屏、128×128 静态图/动画、时间同步与表盘切换。

`artifacts/` 存放本地 APK、反编译源码和设备取证，已忽略，不应随项目发布。

- [docs/feature-map.md](docs/feature-map.md) — App 功能 → 协议总表（复刻用）
