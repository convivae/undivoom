# Undivoom macOS 菜单栏 App

基于 SwiftUI `MenuBarExtra` 的轻量 macOS 菜单栏控制器，复用本仓库的 Rust 协议核心
（`crates/divoom-core` + `crates/minitoo-cli`）与 RFCOMM 桥（`scripts/bin/spp_bridge`），
无需完整 Xcode。构建时使用 Command Line Tools、Rust 和 Python 3；成品 App 内置两个后端程序。

## 功能

- **单连接托管**：严格串行化所有 RFCOMM/SPP 操作，切换模式或执行单次控制前自动向长驻进程发送 `SIGINT` 恢复表盘并释放连接。
- **模式一键切换**：翻页表盘（支持切换 996 / 984 / 1084 / 993）、硬件监控（三端轮转 + 自动重连）、ASCII 猫捉老鼠桌宠（连续运行）、自定义动画（984）、混音画面（`0x6A`）。
- **混音画面**：只切换 MiniToo 上的「炫音工厂」配套画面，不播放音乐，也不提供手机端的乐器键盘。再次点击退出并返回翻页表盘。
- **屏幕与安全控制**：状态回读（音量 / 亮度 / 屏幕开关）、亮度滑块（0–100%）、亮屏/息屏、一键硬静音（`0x08 00` + `0x09` 回读校验）、查询 4 个已知工具并尝试停止运行项、强制恢复表盘、本地写入自定义动画槽。
- **优雅退出**：退出 App 时自动停止长驻模式并把设备恢复到默认表盘。

## 构建与运行

### 打包为可独立运行的 `.app`（推荐）

准备 macOS 13+、Swift 5.10+、Rust stable 和 Python 3.9+。未安装 Command Line Tools 时先运行 `xcode-select --install`，等待系统安装完成；Rust 可按 [rustup](https://rustup.rs/) 指引安装。重开终端后检查：

```bash
swift --version
cargo --version
python3 --version
```

在仓库根目录运行以下命令。构建不连接设备，首次下载依赖需要网络。无需单独安装 `zstd`、`ffmpeg` 或 `blueutil`。

```bash
./apps/macos/build-app.sh
open apps/macos/dist/Undivoom.app
```

打包后的 `Undivoom.app` 已内置 `minitoo` 与 `spp_bridge`（位于 `Contents/Resources/bin/`），
可直接拖进 `/Applications` 使用，且设置 `LSUIElement = true`（仅驻留菜单栏，不占 Dock）。

每次打包都会检查蓝牙桥。桥缺失、不可执行或 `scripts/spp_bridge.swift` 更新时自动编译，其他情况下复用。若成品提示缺桥，请重新打包并复制整个 App。这里验证的是本机架构构建，不是通用架构或已公证的发行包。

### 换一台 MiniToo

先在 macOS 系统设置配对并允许蓝牙访问，确保没有其他客户端占用连接。退出已运行的 Undivoom，然后在仓库根目录使用自己的设备地址启动：

```bash
BIN=apps/macos/dist/Undivoom.app/Contents/Resources/bin
"$BIN/spp_bridge" --list  # 查看配对设备，找 MiniToo 的 address
export DIVOOM_ADDRESS='替换为你的蓝牙地址'
"$BIN/minitoo" status     # 只读：应输出 STATUS_JSON
./apps/macos/dist/Undivoom.app/Contents/MacOS/Undivoom
```

这里直接运行主程序来继承当前终端的环境变量；从 Finder 启动不会自动继承这些设置。若配对列表可读但 `status` 超时，请检查设备电源、距离、蓝牙权限和其他客户端占用情况。

### 回归测试（不需要设备）

运行 `./apps/macos/test-build.sh`。它在带空格的临时目录中只复制 Git 跟踪的文件，验证首次打包、桥源码更新时间变化后重编、包内文件和移出源码目录后的桌宠离线预览。不会改动当前工作目录的打包产物。

### 开发态直接运行

```bash
python3 scripts/minitoo.py build-bridge  # 仅开发模式需要手动准备桥
cargo build -p minitoo-cli
(cd apps/macos && swift run)
```

### 环境变量覆盖（可选）

- `DIVOOM_ADDRESS`：目标设备蓝牙地址或名称（默认 `b1-21-81-3e-da-a2`）
- `MINITOO_BIN`：显式指定 `minitoo` 二进制路径
- `DIVOOM_BRIDGE`：显式指定 `spp_bridge` 二进制路径
