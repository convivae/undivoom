# Undivoom macOS 菜单栏 App

基于 SwiftUI `MenuBarExtra` 的轻量 macOS 菜单栏控制器，复用本仓库的 Rust 协议核心
（`crates/divoom-core` + `crates/minitoo-cli`）与 RFCOMM 桥（`scripts/bin/spp_bridge`），
无需完整 Xcode（仅需 macOS Command Line Tools + Rust 工具链即可编译打包）。

## 功能

- **单连接托管**：严格串行化所有 RFCOMM/SPP 操作，切换模式或执行单次控制前自动向长驻进程发送 `SIGINT` 恢复表盘并释放连接。
- **模式一键切换**：翻页表盘（支持切换 996 / 984 / 1084 / 993）、硬件监控（三端轮转 + 自动重连）、ASCII 猫捉老鼠桌宠（连续运行）、自定义动画（984）、混音画面（`0x6A`）。
- **混音画面**：只切换 MiniToo 上的「炫音工厂」配套画面，不播放音乐，也不提供手机端的乐器键盘。再次点击退出并返回翻页表盘。
- **屏幕与安全控制**：状态回读（音量 / 亮度 / 屏幕开关）、亮度滑块（0–100%）、亮屏/息屏、一键硬静音（`0x08 00` + `0x09` 回读校验）、查询 4 个已知工具并尝试停止运行项、强制恢复表盘、本地写入自定义动画槽。
- **优雅退出**：退出 App 时自动停止长驻模式并把设备恢复到默认表盘。

## 构建与运行

### 打包为可独立运行的 `.app`（推荐）

在仓库根目录先生成或更新蓝牙桥（无需连接设备），再打包：

```bash
python3 -c 'from scripts.minitoo import ensure_bridge; print(ensure_bridge())'
chmod +x apps/macos/build-app.sh
./apps/macos/build-app.sh
open apps/macos/dist/Undivoom.app
```

打包后的 `Undivoom.app` 已内置 `minitoo` 与 `spp_bridge`（位于 `Contents/Resources/bin/`），
可直接拖进 `/Applications` 使用，且设置 `LSUIElement = true`（仅驻留菜单栏，不占 Dock）。

### 开发态直接运行

```bash
cargo build -p minitoo-cli
(cd apps/macos && swift run)
```

### 环境变量覆盖（可选）

- `DIVOOM_ADDRESS`：目标设备蓝牙地址或名称（默认 `b1-21-81-3e-da-a2`）
- `MINITOO_BIN`：显式指定 `minitoo` 二进制路径
- `DIVOOM_BRIDGE`：显式指定 `spp_bridge` 二进制路径
