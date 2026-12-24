import Foundation
import SwiftUI

/// Single-connection controller for the Divoom MiniToo.
///
/// The hardware accepts only one active RFCOMM connection at a time. Every
/// command and long-running display mode (`monitor`, `mascot`) is serialized
/// through this actor: before running a new action, any active streaming child
/// is stopped cleanly with `SIGINT` so it restores the panel and releases the
/// link.
@MainActor
final class DeviceController: ObservableObject {
    @Published private(set) var phase: ConnectionPhase = .idle
    @Published private(set) var activeMode: DisplayMode = .clock
    @Published private(set) var status = DeviceStatus()
    @Published private(set) var isBusy = false
    @Published private(set) var liveDetail: String = ""
    @Published private(set) var logs: [LogLine] = []
    @Published private(set) var backendError: String?
    @Published var selectedClockId: Int = 996
    @Published var brightnessSlider: Double = 54
    @Published var showLogs = false

    private var paths: BackendPaths?
    private var liveProcess: Process?
    private var liveMode: DisplayMode?
    private var stopRequested = false
    private var lastProcessEndedAt: Date = .distantPast

    private static let timeFormatter: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "HH:mm:ss"
        return f
    }()

    init() {
        reloadBackendPaths()
    }

    var deviceAddress: String {
        paths?.deviceAddress ?? BackendLocator.defaultAddress
    }

    var menuBarSymbol: String {
        switch phase {
        case .reconnecting:
            return "exclamationmark.triangle"
        case .error:
            return "bolt.slash"
        case .connecting:
            return "dot.radiowaves.left.and.right"
        case .running(let mode):
            return mode.symbolName
        case .idle:
            return activeMode == .clock ? "square.grid.3x3.fill" : activeMode.symbolName
        }
    }

    func reloadBackendPaths() {
        switch BackendLocator.locate() {
        case .success(let resolved):
            paths = resolved
            backendError = nil
            appendLog("后端就绪: \(resolved.minitoo.lastPathComponent) (\(resolved.deviceAddress))")
        case .failure(let err):
            paths = nil
            backendError = err.localizedDescription
            appendLog(err.localizedDescription, isError: true)
        }
    }

    func clearLogs() {
        logs.removeAll()
    }

    // MARK: - Mode switching

    private func prepareDisplaySwitch() async -> Bool {
        await stopLiveProcessIfNeeded()
        guard activeMode == .mixer else { return true }
        guard await runOneShot(args: ["mixer", "off"], label: "退出混音画面") else { return false }
        activeMode = .clock
        return true
    }

    func selectMode(_ requested: DisplayMode) {
        guard !isBusy else { return }
        let mode: DisplayMode = requested == .mixer && activeMode == .mixer ? .clock : requested
        if mode.isLongRunning && liveMode == mode {
            // Clicking the active live mode stops it and restores the clock.
            Task { await stopLiveAndReturnToClock() }
            return
        }

        Task {
            isBusy = true
            defer { isBusy = false }

            guard await prepareDisplaySwitch() else { return }

            switch mode {
            case .clock, .customAnim:
                // These shortcuts have fixed IDs, independent of the preset picker.
                let id = mode == .clock ? 996 : 984
                if await runOneShot(args: ["clock", "\(id)"], label: "切换表盘 \(id)") {
                    selectedClockId = id
                    activeMode = mode
                }
            case .mixer:
                if await runOneShot(args: ["mixer", "on"], label: "请求混音画面") {
                    activeMode = .mixer
                    liveDetail = "已发送 · 仅切换画面"
                }
            case .monitor:
                await waitForRfcommCooldown()
                startLiveProcess(mode: .monitor, args: ["monitor"])
            case .mascot:
                await waitForRfcommCooldown()
                startLiveProcess(mode: .mascot, args: ["mascot", "forever"])
            }
        }
    }

    func selectClockPreset(_ clockId: Int) {
        selectedClockId = clockId
        guard !isBusy else { return }
        Task {
            isBusy = true
            defer { isBusy = false }
            guard await prepareDisplaySwitch() else { return }
            let ok = await runOneShot(args: ["clock", "\(clockId)"], label: "切换表盘 \(clockId)")
            if ok {
                activeMode = clockId == 984 ? .customAnim : .clock
                phase = .idle
            }
        }
    }

    // MARK: - One-shot device actions

    func refreshStatus() {
        runWithOptionalResume(label: "读取设备状态", args: ["status"])
    }

    func applyBrightness(_ value: Int) {
        let clamped = max(0, min(100, value))
        brightnessSlider = Double(clamped)
        runWithOptionalResume(label: "设置亮度 \(clamped)%", args: ["brightness", "\(clamped)"]) { [weak self] ok in
            if ok {
                self?.status.brightness = clamped
            }
        }
    }

    func setScreen(on: Bool) {
        let arg = on ? "on" : "off"
        runWithOptionalResume(label: on ? "打开屏幕" : "关闭屏幕", args: ["screen", arg]) { [weak self] ok in
            if ok {
                self?.status.screenOn = on
            }
        }
    }

    func mute() {
        runWithOptionalResume(label: "静音并回读确认", args: ["mute"]) { [weak self] ok in
            if ok {
                self?.status.volume = 0
                self?.status.muted = true
            }
        }
    }

    func stopAllTools() {
        runWithOptionalResume(label: "停止全部 8 个工具槽", args: ["stop-tools"])
    }

    func restoreClock() {
        guard !isBusy else { return }
        Task {
            isBusy = true
            defer { isBusy = false }
            guard await prepareDisplaySwitch() else { return }
            let ok = await runOneShot(args: ["restore-clock"], label: "恢复默认表盘 (996)")
            if ok {
                selectedClockId = 996
                activeMode = .clock
                phase = .idle
            }
        }
    }

    func uploadCustomAnimation() {
        guard !isBusy else { return }
        Task {
            isBusy = true
            defer { isBusy = false }
            guard await prepareDisplaySwitch() else { return }
            let ok = await runOneShot(args: ["custom-animation"], label: "本地写入自定义动画槽 984")
            if ok {
                activeMode = .customAnim
                phase = .idle
            }
        }
    }

    /// Runs a quick command; if a live stream (`monitor`/`mascot`) was active,
    /// cleanly pauses it first so RFCOMM isn't contested, then resumes it.
    private func runWithOptionalResume(
        label: String,
        args: [String],
        onComplete: ((Bool) -> Void)? = nil
    ) {
        guard !isBusy else { return }
        Task {
            isBusy = true
            defer { isBusy = false }

            let resumeMode = liveMode
            if resumeMode != nil {
                await stopLiveProcessIfNeeded()
            }

            let ok = await runOneShot(args: args, label: label)
            onComplete?(ok)

            if let mode = resumeMode {
                await waitForRfcommCooldown()
                switch mode {
                case .monitor:
                    startLiveProcess(mode: .monitor, args: ["monitor"])
                case .mascot:
                    startLiveProcess(mode: .mascot, args: ["mascot", "forever"])
                default:
                    break
                }
            }
        }
    }

    // MARK: - Shutdown hook (called on App Quit)

    func shutdownForQuit() {
        guard let proc = liveProcess, proc.isRunning else { return }
        stopRequested = true
        kill(proc.processIdentifier, SIGINT)
        let deadline = Date().addingTimeInterval(2.5)
        while proc.isRunning && Date() < deadline {
            Thread.sleep(forTimeInterval: 0.05)
        }
        if proc.isRunning {
            proc.terminate()
        }
        liveProcess = nil
        liveMode = nil
    }

    // MARK: - Subprocess plumbing

    private func stopLiveAndReturnToClock() async {
        isBusy = true
        defer { isBusy = false }
        await stopLiveProcessIfNeeded()
        activeMode = .clock
        phase = .idle
        liveDetail = ""
    }

    private func stopLiveProcessIfNeeded() async {
        guard let proc = liveProcess else {
            liveMode = nil
            return
        }
        stopRequested = true
        if proc.isRunning {
            appendLog("停止当前模式，释放蓝牙并恢复表盘…")
            kill(proc.processIdentifier, SIGINT)
            let deadline = Date().addingTimeInterval(4.5)
            while proc.isRunning && Date() < deadline {
                try? await Task.sleep(nanoseconds: 80_000_000)
            }
            if proc.isRunning {
                appendLog("进程未及时退出，强制终止", isError: true)
                proc.terminate()
                try? await Task.sleep(nanoseconds: 150_000_000)
            }
        }
        liveProcess = nil
        liveMode = nil
        liveDetail = ""
        lastProcessEndedAt = Date()
    }

    /// macOS IOBluetooth needs a brief cooldown after an RFCOMM channel closes
    /// before the next process opens channel 1 cleanly.
    private func waitForRfcommCooldown() async {
        let elapsed = Date().timeIntervalSince(lastProcessEndedAt)
        let cooldown = 0.45
        if elapsed < cooldown {
            let ns = UInt64((cooldown - elapsed) * 1_000_000_000)
            try? await Task.sleep(nanoseconds: ns)
        }
    }

    private func makeProcess(args: [String]) -> Process? {
        guard let resolved = paths else {
            reloadBackendPaths()
            return nil
        }
        let proc = Process()
        proc.executableURL = resolved.minitoo
        proc.arguments = args
        var env = ProcessInfo.processInfo.environment
        env["DIVOOM_ADDRESS"] = resolved.deviceAddress
        env["DIVOOM_BRIDGE"] = resolved.bridge.path
        proc.environment = env
        return proc
    }

    private func startLiveProcess(mode: DisplayMode, args: [String]) {
        guard let proc = makeProcess(args: args) else { return }

        let outPipe = Pipe()
        let errPipe = Pipe()
        proc.standardOutput = outPipe
        proc.standardError = errPipe

        stopRequested = false
        liveProcess = proc
        liveMode = mode
        activeMode = mode
        phase = .connecting
        liveDetail = "正在建立 RFCOMM 连接…"
        appendLog("启动 \(mode.title) (\(args.joined(separator: " ")))")

        attachLineReader(pipe: outPipe, isError: false) { [weak self] line in
            self?.handleLiveOutput(line: line, isError: false, mode: mode)
        }
        attachLineReader(pipe: errPipe, isError: true) { [weak self] line in
            self?.handleLiveOutput(line: line, isError: true, mode: mode)
        }

        proc.terminationHandler = { [weak self] terminated in
            Task { @MainActor [weak self] in
                guard let self else { return }
                outPipe.fileHandleForReading.readabilityHandler = nil
                errPipe.fileHandleForReading.readabilityHandler = nil
                guard self.liveProcess === terminated else { return }
                self.liveProcess = nil
                self.liveMode = nil
                if self.stopRequested {
                    self.phase = .idle
                    self.liveDetail = ""
                } else if terminated.terminationStatus == 0 {
                    self.phase = .idle
                    self.liveDetail = ""
                } else {
                    let msg = "\(mode.title) 异常退出 (code \(terminated.terminationStatus))"
                    self.phase = .error(msg)
                    self.appendLog(msg, isError: true)
                }
            }
        }

        do {
            try proc.run()
        } catch {
            liveProcess = nil
            liveMode = nil
            let msg = "启动失败: \(error.localizedDescription)"
            phase = .error(msg)
            appendLog(msg, isError: true)
        }
    }

    private func handleLiveOutput(line: String, isError: Bool, mode: DisplayMode) {
        appendLog(line, isError: isError)
        let lower = line.lowercased()
        if lower.contains("reconnecting") || lower.contains("retrying in") {
            phase = .reconnecting
            liveDetail = line
        } else if lower.contains("ready:") || lower.contains("connected:") || lower.contains("resuming monitor") {
            phase = .running(mode)
            liveDetail = "已连接 · \(mode.subtitle)"
        } else if line.hasPrefix("mood=") || lower.contains("pushed ") {
            phase = .running(mode)
            liveDetail = line
        }
    }

    private func runOneShot(args: [String], label: String) async -> Bool {
        await waitForRfcommCooldown()
        for attempt in 1...2 {
            let (code, stdout, stderr) = await runOneShotOnce(args: args, label: label)
            for raw in stdout.split(whereSeparator: \.isNewline) {
                let line = String(raw)
                parseStatusLineIfPresent(line)
                appendLog(line)
            }
            for raw in stderr.split(whereSeparator: \.isNewline) {
                appendLog(String(raw), isError: true)
            }
            lastProcessEndedAt = Date()

            if code == 0 {
                phase = .idle
                liveDetail = "\(label) 完成"
                return true
            }

            let combined = stdout + "\n" + stderr
            let transientRfcomm = combined.contains("openRFCOMMChannelSync")
                || combined.contains("timed out waiting for bridge READY")
            if attempt == 1 && transientRfcomm {
                appendLog("蓝牙信道释放中，稍候自动重试…")
                try? await Task.sleep(nanoseconds: 900_000_000)
                continue
            }

            let lastErr = stderr
                .split(whereSeparator: \.isNewline)
                .map(String.init)
                .first { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
                ?? "命令失败 (code \(code))"
            phase = .error(lastErr)
            liveDetail = lastErr
            return false
        }
        return false
    }

    private func runOneShotOnce(args: [String], label: String) async -> (Int32, String, String) {
        guard let proc = makeProcess(args: args) else { return (-1, "", "") }

        let outPipe = Pipe()
        let errPipe = Pipe()
        proc.standardOutput = outPipe
        proc.standardError = errPipe

        phase = .connecting
        liveDetail = label
        appendLog("执行: \(label)")

        return await withCheckedContinuation { continuation in
            DispatchQueue.global(qos: .userInitiated).async {
                do {
                    try proc.run()
                    let outData = outPipe.fileHandleForReading.readDataToEndOfFile()
                    let errData = errPipe.fileHandleForReading.readDataToEndOfFile()
                    proc.waitUntilExit()
                    let stdout = String(data: outData, encoding: .utf8) ?? ""
                    let stderr = String(data: errData, encoding: .utf8) ?? ""
                    continuation.resume(returning: (proc.terminationStatus, stdout, stderr))
                } catch {
                    continuation.resume(returning: (-1, "", error.localizedDescription))
                }
            }
        }
    }

    private func parseStatusLineIfPresent(_ line: String) {
        if line.hasPrefix("STATUS_JSON "),
           let data = line.dropFirst("STATUS_JSON ".count).data(using: .utf8),
           let payload = try? JSONDecoder().decode(StatusPayload.self, from: data)
        {
            status.volume = payload.volume
            status.maxVolume = payload.max_volume
            status.muted = payload.muted
            status.brightness = payload.brightness
            status.screenOn = (payload.screen == "on")
            status.lastSyncedAt = Date()
            brightnessSlider = Double(payload.brightness)
            return
        }
        if line.hasPrefix("brightness = "),
           let digits = line.dropFirst("brightness = ".count).split(separator: "%").first,
           let val = Int(digits.trimmingCharacters(in: .whitespaces))
        {
            status.brightness = val
            brightnessSlider = Double(val)
        } else if line == "screen = on" {
            status.screenOn = true
        } else if line == "screen = off" {
            status.screenOn = false
        } else if line.contains("MUTED (0x09 -> 00)") {
            status.volume = 0
            status.muted = true
        }
    }

    private func attachLineReader(
        pipe: Pipe,
        isError: Bool,
        onLine: @escaping @MainActor (String) -> Void
    ) {
        let lineBuffer = LockedLineBuffer()
        pipe.fileHandleForReading.readabilityHandler = { handle in
            let chunk = handle.availableData
            guard !chunk.isEmpty else {
                handle.readabilityHandler = nil
                return
            }
            let lines = lineBuffer.appendAndExtractLines(chunk)
            if !lines.isEmpty {
                Task { @MainActor in
                    for line in lines {
                        onLine(line)
                    }
                }
            }
        }
    }

    private func appendLog(_ text: String, isError: Bool = false) {
        let entry = LogLine(
            timestamp: Self.timeFormatter.string(from: Date()),
            text: text,
            isError: isError
        )
        logs.append(entry)
        if logs.count > 100 {
            logs.removeFirst(logs.count - 100)
        }
    }
}

private final class LockedLineBuffer: @unchecked Sendable {
    private let lock = NSLock()
    private var buffer = Data()

    func appendAndExtractLines(_ chunk: Data) -> [String] {
        lock.lock()
        defer { lock.unlock() }
        buffer.append(chunk)
        var lines: [String] = []
        while let newlineIndex = buffer.firstIndex(of: 0x0A) {
            let lineData = buffer.subdata(in: 0..<newlineIndex)
            buffer.removeSubrange(0...newlineIndex)
            if let str = String(data: lineData, encoding: .utf8) {
                let trimmed = str.trimmingCharacters(in: .whitespacesAndNewlines)
                if !trimmed.isEmpty {
                    lines.append(trimmed)
                }
            }
        }
        return lines
    }
}
