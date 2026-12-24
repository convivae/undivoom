import Foundation

enum DisplayMode: String, CaseIterable, Identifiable {
    case clock
    case monitor
    case mascot
    case customAnim
    case mixer

    var id: String { rawValue }

    var title: String {
        switch self {
        case .clock: return "翻页表盘"
        case .monitor: return "硬件监控"
        case .mascot: return "猫鼠桌宠"
        case .customAnim: return "自定义动画"
        case .mixer: return "炫音工厂"
        }
    }

    var subtitle: String {
        switch self {
        case .clock: return "Clock 996"
        case .monitor: return "三端轮转"
        case .mascot: return "ASCII 追逐"
        case .customAnim: return "槽位 984"
        case .mixer: return "0x6A 声浪"
        }
    }

    var symbolName: String {
        switch self {
        case .clock: return "clock"
        case .monitor: return "gauge.with.dots.needle.67percent"
        case .mascot: return "pawprint.fill"
        case .customAnim: return "sparkles.rectangle.stack"
        case .mixer: return "waveform"
        }
    }

    var isLongRunning: Bool {
        self == .monitor || self == .mascot
    }
}

struct ClockPreset: Identifiable, Hashable {
    let id: Int
    let name: String

    static let presets: [ClockPreset] = [
        ClockPreset(id: 996, name: "翻页时钟 (996)"),
        ClockPreset(id: 984, name: "自定义动画 (984)"),
        ClockPreset(id: 1084, name: "Win00 (1084)"),
        ClockPreset(id: 993, name: "荧光绿 (993)"),
    ]
}

struct DeviceStatus: Equatable {
    var volume: Int?
    var maxVolume: Int = 15
    var muted: Bool?
    var brightness: Int?
    var screenOn: Bool?
    var lastSyncedAt: Date?
}

struct StatusPayload: Decodable {
    let volume: Int
    let max_volume: Int
    let muted: Bool
    let brightness: Int
    let screen: String
}

struct LogLine: Identifiable {
    let id = UUID()
    let timestamp: String
    let text: String
    let isError: Bool
}

enum ConnectionPhase: Equatable {
    case idle
    case connecting
    case running(DisplayMode)
    case reconnecting
    case error(String)

    var label: String {
        switch self {
        case .idle: return "就绪（按需连接）"
        case .connecting: return "连接 MiniToo 中…"
        case .running(let mode): return "运行中 · \(mode.title)"
        case .reconnecting: return "蓝牙断开，重连中…"
        case .error(let msg): return msg
        }
    }
}
