import AppKit
import SwiftUI

struct MenuBarView: View {
    @ObservedObject var controller: DeviceController

    private let columns = [
        GridItem(.flexible(), spacing: 8),
        GridItem(.flexible(), spacing: 8),
    ]

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            headerSection

            if let error = controller.backendError {
                backendErrorBanner(error)
            }

            Divider()
            modeSection
            Divider()
            panelControlSection
            Divider()
            quickActionsSection

            if controller.showLogs {
                Divider()
                logSection
            }

            Divider()
            footerSection
        }
        .padding(14)
        .frame(width: 336)
    }

    // MARK: - Header

    private var headerSection: some View {
        HStack(alignment: .center, spacing: 10) {
            Circle()
                .fill(statusColor)
                .frame(width: 9, height: 9)

            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text("Divoom MiniToo")
                        .font(.headline)
                    if controller.isBusy {
                        ProgressView()
                            .controlSize(.small)
                    }
                }
                Text(controller.phase.label)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }

            Spacer()

            Button {
                controller.refreshStatus()
            } label: {
                Image(systemName: "arrow.clockwise")
            }
            .buttonStyle(.borderless)
            .help("从设备读取音量、亮度与屏幕开关状态")
            .disabled(controller.isBusy || controller.backendError != nil)
        }
    }

    private var statusColor: Color {
        switch controller.phase {
        case .running: return .green
        case .connecting, .reconnecting: return .orange
        case .error: return .red
        case .idle: return .secondary
        }
    }

    private func backendErrorBanner(_ message: String) -> some View {
        HStack(alignment: .top, spacing: 8) {
            Image(systemName: "exclamationmark.triangle.fill")
                .foregroundStyle(.orange)
            VStack(alignment: .leading, spacing: 4) {
                Text(message)
                    .font(.caption)
                Button("重新检测") {
                    controller.reloadBackendPaths()
                }
                .controlSize(.small)
            }
        }
        .padding(8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.orange.opacity(0.12), in: RoundedRectangle(cornerRadius: 8))
    }

    // MARK: - Modes

    private var modeSection: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("显示模式")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
                Spacer()
                if !controller.liveDetail.isEmpty {
                    Text(controller.liveDetail)
                        .font(.caption2.monospaced())
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }
            }

            LazyVGrid(columns: columns, spacing: 8) {
                ForEach(DisplayMode.allCases) { mode in
                    modeButton(mode)
                }
            }

            HStack(spacing: 8) {
                Text("表盘")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                Picker("", selection: $controller.selectedClockId) {
                    ForEach(ClockPreset.presets) { preset in
                        Text(preset.name).tag(preset.id)
                    }
                }
                .labelsHidden()
                .pickerStyle(.menu)
                .controlSize(.small)

                Button("切换") {
                    controller.selectClockPreset(controller.selectedClockId)
                }
                .controlSize(.small)
                .disabled(controller.isBusy || controller.backendError != nil)
            }
        }
    }

    private func modeButton(_ mode: DisplayMode) -> some View {
        let isActive: Bool = {
            if case .running(let running) = controller.phase {
                return running == mode
            }
            return controller.activeMode == mode && !mode.isLongRunning
        }()

        let subtitle = isActive && mode == .mixer ? "点按回表盘" : mode.subtitle
        return Button {
            controller.selectMode(mode)
        } label: {
            HStack(spacing: 8) {
                Image(systemName: mode.symbolName)
                    .font(.system(size: 14, weight: .semibold))
                    .frame(width: 20)
                VStack(alignment: .leading, spacing: 1) {
                    Text(mode.title)
                        .font(.system(size: 12, weight: .medium))
                    Text(mode.isLongRunning && isActive ? "点击停止" : subtitle)
                        .font(.system(size: 10))
                        .foregroundStyle(isActive ? Color.primary.opacity(0.8) : Color.secondary)
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: 8)
                    .fill(isActive ? Color.accentColor.opacity(0.22) : Color.primary.opacity(0.05))
            )
            .overlay(
                RoundedRectangle(cornerRadius: 8)
                    .stroke(isActive ? Color.accentColor : Color.clear, lineWidth: 1)
            )
        }
        .buttonStyle(.plain)
        .help(mode == .mixer ? "仅切换设备上的炫音工厂画面，不含乐器和伴奏。再次点击返回翻页表盘。" : mode.title)
        .disabled(controller.isBusy || controller.backendError != nil)
    }

    // MARK: - Panel controls

    private var panelControlSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("屏幕与亮度")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
                Spacer()
                if let muted = controller.status.muted {
                    Label(
                        muted ? "已静音" : "音量 \(controller.status.volume ?? 0)/\(controller.status.maxVolume)",
                        systemImage: muted ? "speaker.slash.fill" : "speaker.wave.2.fill"
                    )
                    .font(.caption2)
                    .foregroundStyle(muted ? .green : .orange)
                }
            }

            HStack(spacing: 8) {
                Image(systemName: "sun.min")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                Slider(
                    value: $controller.brightnessSlider,
                    in: 0...100,
                    step: 5
                ) { editing in
                    if !editing {
                        controller.applyBrightness(Int(controller.brightnessSlider.rounded()))
                    }
                }
                .disabled(controller.isBusy || controller.backendError != nil)
                Text("\(Int(controller.brightnessSlider.rounded()))%")
                    .font(.caption.monospacedDigit())
                    .frame(width: 34, alignment: .trailing)
            }

            HStack(spacing: 8) {
                Button {
                    controller.setScreen(on: true)
                } label: {
                    Label("亮屏", systemImage: "sun.max")
                        .frame(maxWidth: .infinity)
                }
                .controlSize(.small)

                Button {
                    controller.setScreen(on: false)
                } label: {
                    Label("息屏", systemImage: "moon")
                        .frame(maxWidth: .infinity)
                }
                .controlSize(.small)
            }
            .disabled(controller.isBusy || controller.backendError != nil)
        }
    }

    // MARK: - Safety & quick actions

    private var quickActionsSection: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("安全与快捷操作")
                .font(.caption.weight(.semibold))
                .foregroundStyle(.secondary)

            HStack(spacing: 8) {
                Button {
                    controller.mute()
                } label: {
                    Label("硬静音", systemImage: "speaker.slash")
                        .frame(maxWidth: .infinity)
                }
                .controlSize(.small)
                .help("发送 0x08 00 并用 0x09 回读校验")

                Button {
                    controller.stopAllTools()
                } label: {
                    Label("停工具", systemImage: "stop.circle")
                        .frame(maxWidth: .infinity)
                }
                .controlSize(.small)
                .help("停止全部 8 个工具槽（含记分板/噪音检测）")
            }

            HStack(spacing: 8) {
                Button {
                    controller.restoreClock()
                } label: {
                    Label("恢复表盘", systemImage: "arrow.uturn.backward")
                        .frame(maxWidth: .infinity)
                }
                .controlSize(.small)

                Button {
                    controller.uploadCustomAnimation()
                } label: {
                    Label("写入动画槽", systemImage: "square.and.arrow.up")
                        .frame(maxWidth: .infinity)
                }
                .controlSize(.small)
                .help("绕开云端写入 64x64 动画到槽位 984")
            }
        }
        .disabled(controller.isBusy || controller.backendError != nil)
    }

    // MARK: - Logs

    private var logSection: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("运行日志")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
                Spacer()
                Button("清空") {
                    controller.clearLogs()
                }
                .buttonStyle(.borderless)
                .font(.caption)
            }

            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 3) {
                        ForEach(controller.logs) { entry in
                            Text("[\(entry.timestamp)] \(entry.text)")
                                .font(.system(size: 10, design: .monospaced))
                                .foregroundStyle(entry.isError ? .red : .secondary)
                                .textSelection(.enabled)
                                .id(entry.id)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .frame(height: 110)
                .padding(6)
                .background(Color.primary.opacity(0.04), in: RoundedRectangle(cornerRadius: 6))
                .onChange(of: controller.logs.count) { _ in
                    if let last = controller.logs.last {
                        proxy.scrollTo(last.id, anchor: .bottom)
                    }
                }
            }
        }
    }

    // MARK: - Footer

    private var footerSection: some View {
        HStack {
            Text(controller.deviceAddress)
                .font(.caption2.monospaced())
                .foregroundStyle(.tertiary)

            Spacer()

            Button(controller.showLogs ? "隐藏日志" : "日志") {
                controller.showLogs.toggle()
            }
            .buttonStyle(.borderless)
            .font(.caption)

            Button("退出") {
                controller.shutdownForQuit()
                NSApplication.shared.terminate(nil)
            }
            .buttonStyle(.borderless)
            .font(.caption)
            .keyboardShortcut("q")
        }
    }
}
