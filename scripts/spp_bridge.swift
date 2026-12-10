import Foundation
import IOBluetooth

/// Minimal macOS Classic Bluetooth RFCOMM/SPP CLI bridge.
///
/// Protocol on stdin/stdout when connected:
///   stdout: READY mtu=<n> channel=<n> name=<str> address=<str>
///   stdout: RX <hex>
///   stdout: CLOSED
///   stdin:  TX <hex>
///   stdin:  QUIT

func hexString(_ data: Data) -> String {
    data.map { String(format: "%02x", $0) }.joined()
}

func parseHex(_ s: String) -> Data? {
    let clean = s.filter { !$0.isWhitespace }
    guard clean.count % 2 == 0 else { return nil }
    var out = Data(capacity: clean.count / 2)
    var idx = clean.startIndex
    while idx < clean.endIndex {
        let next = clean.index(idx, offsetBy: 2)
        guard let b = UInt8(clean[idx..<next], radix: 16) else { return nil }
        out.append(b)
        idx = next
    }
    return out
}

func normalizeMac(_ s: String) -> String {
    s.lowercased().replacingOccurrences(of: ":", with: "").replacingOccurrences(of: "-", with: "")
}

func emit(_ line: String) {
    print(line)
    fflush(stdout)
}

func emitErr(_ line: String) {
    fputs("\(line)\n", stderr)
    fflush(stderr)
}

final class InquiryWatcher: NSObject, IOBluetoothDeviceInquiryDelegate {
    var done = false
    var seen = Set<String>()

    func deviceInquiryDeviceFound(_ sender: IOBluetoothDeviceInquiry!, device: IOBluetoothDevice!) {
        let addr = device.addressString ?? "unknown"
        let name = device.name ?? "(unnamed)"
        if !seen.contains(addr) {
            seen.insert(addr)
            emit("FOUND address=\(addr) name=\(name) paired=\(device.isPaired())")
        }
    }

    func deviceInquiryComplete(_ sender: IOBluetoothDeviceInquiry!, error: IOReturn, aborted: Bool) {
        if error != kIOReturnSuccess && !aborted {
            emitErr("Inquiry error: \(error)")
        }
        done = true
    }
}

final class SPPController: NSObject, IOBluetoothRFCOMMChannelDelegate {
    var channel: IOBluetoothRFCOMMChannel?
    var shouldStop = false
    private let sppUUID = IOBluetoothSDPUUID.uuid16(0x1101)

    func listPaired() {
        let devices = (IOBluetoothDevice.pairedDevices() as? [IOBluetoothDevice]) ?? []
        if devices.isEmpty {
            emit("NO_PAIRED_DEVICES")
            return
        }
        for d in devices {
            let name = d.name ?? "(unnamed)"
            let addr = d.addressString ?? "unknown"
            var ch: BluetoothRFCOMMChannelID = 0
            let hasSpp = d.getServiceRecord(for: sppUUID)?.getRFCOMMChannelID(&ch) == kIOReturnSuccess
            let chStr = hasSpp ? "\(ch)" : "unknown"
            emit("PAIRED address=\(addr) connected=\(d.isConnected()) spp_channel=\(chStr) name=\(name)")
        }
    }

    func scan(seconds: Double) {
        let watcher = InquiryWatcher()
        guard let inquiry = IOBluetoothDeviceInquiry(delegate: watcher) else {
            emitErr("Failed to create IOBluetoothDeviceInquiry")
            exit(1)
        }
        inquiry.inquiryLength = UInt8(clamping: Int(seconds))
        inquiry.updateNewDeviceNames = true
        let status = inquiry.start()
        if status != kIOReturnSuccess {
            emitErr("Inquiry start failed: \(status) (check macOS Bluetooth permission)")
            exit(1)
        }
        let deadline = Date().addingTimeInterval(seconds + 2.0)
        while !watcher.done && Date() < deadline {
            RunLoop.current.run(mode: .default, before: Date().addingTimeInterval(0.1))
        }
        inquiry.stop()
        emit("SCAN_DONE")
    }

    func findDevice(query: String) -> IOBluetoothDevice? {
        let paired = (IOBluetoothDevice.pairedDevices() as? [IOBluetoothDevice]) ?? []
        let qLower = query.lowercased()
        let qMac = normalizeMac(query)
        for d in paired {
            let name = (d.name ?? "").lowercased()
            let addr = normalizeMac(d.addressString ?? "")
            if name.contains(qLower) || (!qMac.isEmpty && addr == qMac) {
                return d
            }
        }
        if qMac.count == 12 {
            return IOBluetoothDevice(addressString: query.replacingOccurrences(of: ":", with: "-"))
        }
        return nil
    }

    func connect(query: String, forcedChannel: UInt8?) {
        guard let device = findDevice(query: query) else {
            emitErr("Device not found in paired devices: \(query)")
            exit(2)
        }

        var chID: BluetoothRFCOMMChannelID = forcedChannel ?? 0
        if chID == 0 {
            if let record = device.getServiceRecord(for: sppUUID) {
                var cid: BluetoothRFCOMMChannelID = 0
                if record.getRFCOMMChannelID(&cid) == kIOReturnSuccess {
                    chID = cid
                }
            }
            if chID == 0 {
                emitErr("Performing SDP query on \(device.name ?? query)...")
                let sdpStatus = device.performSDPQuery(nil)
                if sdpStatus == kIOReturnSuccess, let record = device.getServiceRecord(for: sppUUID) {
                    var cid: BluetoothRFCOMMChannelID = 0
                    if record.getRFCOMMChannelID(&cid) == kIOReturnSuccess {
                        chID = cid
                    }
                }
            }
        }
        if chID == 0 {
            emitErr("Could not determine SPP RFCOMM channel ID (try --channel 1 or pair device first)")
            exit(3)
        }

        var ch: IOBluetoothRFCOMMChannel?
        let status = device.openRFCOMMChannelSync(&ch, withChannelID: chID, delegate: self)
        guard status == kIOReturnSuccess, let opened = ch else {
            emitErr("openRFCOMMChannelSync(channel=\(chID)) failed with IOReturn=\(status)")
            exit(4)
        }
        self.channel = opened
        let mtu = opened.getMTU()
        let name = device.name ?? "(unnamed)"
        let addr = device.addressString ?? "unknown"
        emit("READY mtu=\(mtu) channel=\(chID) name=\(name) address=\(addr)")

        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            while let line = readLine(strippingNewline: true) {
                let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)
                if trimmed.isEmpty { continue }
                if trimmed == "QUIT" {
                    DispatchQueue.main.async {
                        self?.channel?.close()
                        self?.shouldStop = true
                    }
                    break
                }
                if trimmed.hasPrefix("TX ") {
                    let hex = String(trimmed.dropFirst(3))
                    guard let payload = parseHex(hex) else {
                        emitErr("Invalid hex payload")
                        continue
                    }
                    let sem = DispatchSemaphore(value: 0)
                    DispatchQueue.main.async {
                        self?.writeData(payload)
                        sem.signal()
                    }
                    sem.wait()
                }
            }
            DispatchQueue.main.async {
                self?.channel?.close()
                self?.shouldStop = true
            }
        }

        while !shouldStop {
            RunLoop.current.run(mode: .default, before: Date().addingTimeInterval(0.05))
        }
    }

    private func writeData(_ data: Data) {
        guard let ch = channel else {
            emitErr("Cannot write: channel not open")
            return
        }
        let mtu = max(1, Int(ch.getMTU()))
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

    func rfcommChannelData(_ rfcommChannel: IOBluetoothRFCOMMChannel!, data dataPointer: UnsafeMutableRawPointer!, length dataLength: Int) {
        let data = Data(bytes: dataPointer, count: dataLength)
        emit("RX \(hexString(data))")
    }

    func rfcommChannelClosed(_ rfcommChannel: IOBluetoothRFCOMMChannel!) {
        emit("CLOSED")
        shouldStop = true
    }
}

let args = CommandLine.arguments
let ctrl = SPPController()

if args.contains("--list") {
    ctrl.listPaired()
    exit(0)
}

if let idx = args.firstIndex(of: "--scan") {
    let secs = (idx + 1 < args.count ? Double(args[idx + 1]) : nil) ?? 8.0
    ctrl.scan(seconds: secs)
    exit(0)
}

if let idx = args.firstIndex(of: "--connect"), idx + 1 < args.count {
    let query = args[idx + 1]
    var forcedCh: UInt8? = nil
    if let cIdx = args.firstIndex(of: "--channel"), cIdx + 1 < args.count {
        forcedCh = UInt8(args[cIdx + 1])
    }
    ctrl.connect(query: query, forcedChannel: forcedCh)
    exit(0)
}

emitErr("Usage: spp_bridge --list | --scan [seconds] | --connect <name_or_mac> [--channel <id>]")
exit(1)
