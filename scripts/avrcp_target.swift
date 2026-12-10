import Foundation
import IOBluetooth

/// Minimal macOS Classic Bluetooth L2CAP bridge, used to act as an AVRCP Target.
///
/// Protocol on stdin/stdout:
///   stdout: LISTENING psm=0x0017
///   stdout: READY mtu=<n> psm=0x0017 name=<str> address=<str> direction=<in|out>
///   stdout: RX <hex>
///   stdout: CLOSED
///   stdin:  TX <hex>
///   stdin:  QUIT
///
/// Usage:
///   avrcp_target [--psm 0x0017]                # wait for an incoming L2CAP channel
///   avrcp_target --connect "MiniToo" [--psm 0x0017]   # open an outgoing channel

func hexString(_ data: Data) -> String {
    data.map { String(format: "%02x", $0) }.joined()
}

func parseHex(_ s: String) -> Data? {
    let clean = s.filter { !$0.isWhitespace }
    guard clean.count % 2 == 0 else { return nil }
    var out = Data(capacity: clean.count / 2)
    var index = clean.startIndex
    while index < clean.endIndex {
        let next = clean.index(index, offsetBy: 2)
        guard let byte = UInt8(clean[index..<next], radix: 16) else { return nil }
        out.append(byte)
        index = next
    }
    return out
}

func emit(_ line: String) {
    FileHandle.standardOutput.write(Data((line + "\n").utf8))
}

func emitErr(_ line: String) {
    FileHandle.standardError.write(Data((line + "\n").utf8))
}

final class AVRCPBridge: NSObject, IOBluetoothL2CAPChannelDelegate {
    private var channel: IOBluetoothL2CAPChannel?
    private var notification: IOBluetoothUserNotification?
    private var shouldStop = false
    private let psm: UInt16

    init(psm: UInt16) {
        self.psm = psm
    }

    func startListening() {
        let selector = #selector(AVRCPBridge.channelOpened(_:channel:))
        notification = IOBluetoothL2CAPChannel.register(
            forChannelOpenNotifications: self,
            selector: selector,
            withPSM: psm,
            direction: kIOBluetoothUserNotificationChannelDirectionAny
        )
        if notification == nil {
            emitErr("registerForChannelOpenNotifications failed for psm=0x\(String(psm, radix: 16))")
            exit(2)
        }
        emit("LISTENING psm=0x\(String(psm, radix: 16))")
    }

    func connect(query: String) {
        guard let device = findDevice(query: query) else {
            emitErr("device not found: \(query)")
            exit(3)
        }
        var opened: IOBluetoothL2CAPChannel?
        let status = device.openL2CAPChannelSync(&opened, withPSM: psm, delegate: self)
        guard status == kIOReturnSuccess, let ch = opened else {
            emitErr("openL2CAPChannelSync(psm=0x\(String(psm, radix: 16))) failed with IOReturn=\(status)")
            exit(4)
        }
        let name = device.name ?? "(unnamed)"
        let addr = device.addressString ?? "unknown"
        adopt(ch, name: name, address: addr, direction: "out")
    }

    private func findDevice(query: String) -> IOBluetoothDevice? {
        let paired = IOBluetoothDevice.pairedDevices() as? [IOBluetoothDevice] ?? []
        let needle = query.lowercased()
        return paired.first { device in
            let name = (device.name ?? "").lowercased()
            let addr = (device.addressString ?? "").lowercased()
            return name.contains(needle) || addr.contains(needle)
        }
    }

    @objc func channelOpened(_ notification: IOBluetoothUserNotification!, channel opened: IOBluetoothL2CAPChannel!) {
        guard let ch = opened else { return }
        let device = ch.device
        let name = device?.name ?? "(unnamed)"
        let addr = device?.addressString ?? "unknown"
        adopt(ch, name: name, address: addr, direction: "in")
    }

    private func adopt(_ ch: IOBluetoothL2CAPChannel, name: String, address: String, direction: String) {
        channel = ch
        _ = ch.setDelegate(self)
        let mtu = ch.outgoingMTU
        emit("READY mtu=\(mtu) psm=0x\(String(psm, radix: 16)) name=\(name) address=\(address) direction=\(direction)")
        startStdinReader()
    }

    private func startStdinReader() {
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            while let line = readLine(strippingNewline: true) {
                let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)
                if trimmed.isEmpty { continue }
                if trimmed == "QUIT" {
                    DispatchQueue.main.async {
                        self?.channel?.close()
                        self?.shouldStop = true
                    }
                    return
                }
                if trimmed.hasPrefix("TX ") {
                    let hex = String(trimmed.dropFirst(3))
                    guard let data = parseHex(hex) else {
                        emitErr("bad hex: \(hex)")
                        continue
                    }
                    DispatchQueue.main.async { self?.writeData(data) }
                } else {
                    emitErr("unknown command: \(trimmed)")
                }
            }
        }
    }

    private func writeData(_ data: Data) {
        guard let ch = channel else {
            emitErr("Cannot write: channel not open")
            return
        }
        let mtu = max(1, Int(ch.outgoingMTU))
        var offset = 0
        while offset < data.count {
            let chunkLen = min(mtu, data.count - offset)
            var slice = Array(data[offset..<(offset + chunkLen)])
            let status = slice.withUnsafeMutableBytes { rawBuf -> IOReturn in
                guard let base = rawBuf.baseAddress else { return kIOReturnBadArgument }
                return ch.writeSync(base, length: UInt16(chunkLen))
            }
            if status != kIOReturnSuccess {
                emitErr("writeSync failed at offset=\(offset): IOReturn=\(status)")
                break
            }
            offset += chunkLen
        }
    }

    // MARK: IOBluetoothL2CAPChannelDelegate

    func l2capChannelData(_ channel: IOBluetoothL2CAPChannel!, data dataPointer: UnsafeMutableRawPointer!, length dataLength: Int) {
        guard let ptr = dataPointer else { return }
        let data = Data(bytes: ptr, count: dataLength)
        emit("RX \(hexString(data))")
    }

    func l2capChannelOpenComplete(_ channel: IOBluetoothL2CAPChannel!, status: IOReturn) {
        if status != kIOReturnSuccess {
            emitErr("l2capChannelOpenComplete status=\(status)")
        }
    }

    func l2capChannelClosed(_ channel: IOBluetoothL2CAPChannel!) {
        emit("CLOSED")
        shouldStop = true
    }

    func l2capChannelReconfigured(_ channel: IOBluetoothL2CAPChannel!) {}

    func l2capChannelWriteComplete(_ channel: IOBluetoothL2CAPChannel!, refcon: UnsafeMutableRawPointer!, status: IOReturn) {}

    func waitForever() {
        while !shouldStop {
            RunLoop.current.run(mode: .default, before: Date().addingTimeInterval(0.25))
        }
    }
}

let args = CommandLine.arguments
var psm: UInt16 = 0x0017
if let idx = args.firstIndex(of: "--psm"), idx + 1 < args.count {
    let raw = args[idx + 1].lowercased()
    let text = raw.hasPrefix("0x") ? String(raw.dropFirst(2)) : raw
    psm = UInt16(text, radix: 16) ?? 0x0017
}

let bridge = AVRCPBridge(psm: psm)
if let idx = args.firstIndex(of: "--connect"), idx + 1 < args.count {
    bridge.connect(query: args[idx + 1])
} else {
    bridge.startListening()
}
bridge.waitForever()
