import CoreAudio
import Foundation

/// List macOS audio devices, select the default output device, and set its volume.
///
/// Build:  swiftc scripts/set_audio_output.swift -o scripts/bin/set_audio_output
/// Usage:  set_audio_output --list
///         set_audio_output --set "MiniToo"
///         set_audio_output --set "MiniToo" --volume 0.02
///         set_audio_output --volume 0.02

func propertyAddress(_ selector: AudioObjectPropertySelector,
                     _ scope: AudioObjectPropertyScope) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress(mSelector: selector, mScope: scope, mElement: 0)
}

func allDevices() -> [AudioDeviceID] {
    var address = propertyAddress(kAudioHardwarePropertyDevices, kAudioObjectPropertyScopeGlobal)
    var size: UInt32 = 0
    guard AudioObjectGetPropertyDataSize(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size) == noErr,
          size > 0 else { return [] }
    let count = Int(size) / MemoryLayout<AudioDeviceID>.size
    var ids = [AudioDeviceID](repeating: 0, count: count)
    let status = ids.withUnsafeMutableBytes { raw -> OSStatus in
        guard let base = raw.baseAddress else { return kAudioHardwareBadObjectError }
        return AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size, base)
    }
    return status == noErr ? ids : []
}

func stringProperty(_ id: AudioDeviceID, _ selector: AudioObjectPropertySelector) -> String {
    var address = propertyAddress(selector, kAudioObjectPropertyScopeGlobal)
    var size = UInt32(MemoryLayout<Unmanaged<CFString>?>.size)
    var value: Unmanaged<CFString>?
    let status = AudioObjectGetPropertyData(id, &address, 0, nil, &size, &value)
    guard status == noErr, let unmanaged = value else { return "" }
    return unmanaged.takeUnretainedValue() as String
}

func fourCC(_ id: AudioDeviceID, _ selector: AudioObjectPropertySelector) -> String {
    var address = propertyAddress(selector, kAudioObjectPropertyScopeGlobal)
    var size = UInt32(MemoryLayout<UInt32>.size)
    var value: UInt32 = 0
    guard AudioObjectGetPropertyData(id, &address, 0, nil, &size, &value) == noErr else { return "?" }
    let bytes = withUnsafeBytes(of: value.bigEndian) { Array($0) }
    return String(bytes: bytes, encoding: .ascii) ?? "?"
}

func streamCount(_ id: AudioDeviceID, _ scope: AudioObjectPropertyScope) -> Int {
    var address = propertyAddress(kAudioDevicePropertyStreams, scope)
    var size: UInt32 = 0
    guard AudioObjectGetPropertyDataSize(id, &address, 0, nil, &size) == noErr, size > 0 else { return 0 }
    let count = Int(size) / MemoryLayout<AudioStreamID>.size
    var streams = [AudioStreamID](repeating: 0, count: count)
    let status = streams.withUnsafeMutableBytes { raw -> OSStatus in
        guard let base = raw.baseAddress else { return kAudioHardwareBadObjectError }
        return AudioObjectGetPropertyData(id, &address, 0, nil, &size, base)
    }
    return status == noErr ? count : 0
}

func defaultOutput() -> AudioDeviceID {
    var address = propertyAddress(kAudioHardwarePropertyDefaultOutputDevice, kAudioObjectPropertyScopeGlobal)
    var size = UInt32(MemoryLayout<AudioDeviceID>.size)
    var id: AudioDeviceID = 0
    guard AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size, &id) == noErr else {
        return 0
    }
    return id
}

func setDefaultOutput(_ id: AudioDeviceID) -> OSStatus {
    var address = propertyAddress(kAudioHardwarePropertyDefaultOutputDevice, kAudioObjectPropertyScopeGlobal)
    var device = id
    return AudioObjectSetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil,
                                      UInt32(MemoryLayout<AudioDeviceID>.size), &device)
}

func setVolume(_ id: AudioDeviceID, _ volume: Float32) -> OSStatus {
    let virtualMain: AudioObjectPropertySelector = 0x766d766c  // 'vmvl'
    var address = propertyAddress(virtualMain, kAudioDevicePropertyScopeOutput)
    var value = volume
    let status = AudioObjectSetPropertyData(id, &address, 0, nil, UInt32(MemoryLayout<Float32>.size), &value)
    if status == noErr { return status }
    address = propertyAddress(kAudioDevicePropertyVolumeScalar, kAudioDevicePropertyScopeOutput)
    return AudioObjectSetPropertyData(id, &address, 0, nil, UInt32(MemoryLayout<Float32>.size), &value)
}

let args = Array(CommandLine.arguments.dropFirst())

if args.contains("--list") {
    let current = defaultOutput()
    for id in allDevices() {
        let name = stringProperty(id, kAudioObjectPropertyName)
        let transport = fourCC(id, kAudioDevicePropertyTransportType)
        let outStreams = streamCount(id, kAudioDevicePropertyScopeOutput)
        let inStreams = streamCount(id, kAudioDevicePropertyScopeInput)
        let mark = id == current ? "  <= default output" : ""
        print("id=\(id) name=\(name) transport=\(transport) out_streams=\(outStreams) in_streams=\(inStreams)\(mark)")
    }
    exit(0)
}

var target: AudioDeviceID = 0
if let idx = args.firstIndex(of: "--set"), idx + 1 < args.count {
    let needle = args[idx + 1].lowercased()
    let candidates = allDevices().filter {
        stringProperty($0, kAudioObjectPropertyName).lowercased().contains(needle)
            && streamCount($0, kAudioDevicePropertyScopeOutput) > 0
    }
    guard let found = candidates.first else {
        FileHandle.standardError.write(Data("no output-capable audio device matching \(args[idx + 1])\n".utf8))
        exit(2)
    }
    target = found
    let status = setDefaultOutput(found)
    if status != noErr {
        FileHandle.standardError.write(Data("setDefaultOutput failed status=\(status)\n".utf8))
        exit(3)
    }
    print("default output set to id=\(found) name=\(stringProperty(found, kAudioObjectPropertyName))")
} else {
    target = defaultOutput()
}

if let idx = args.firstIndex(of: "--volume"), idx + 1 < args.count, let volume = Float32(args[idx + 1]) {
    let status = setVolume(target, volume)
    print("volume=\(volume) on id=\(target) status=\(status)")
}
