import Foundation
import IOBluetooth

/// Disconnect the Mac from a paired Bluetooth device (name or address substring).
///
/// Build:  swiftc scripts/bt_disconnect.swift -o scripts/bin/bt_disconnect
/// Usage:  bt_disconnect "MiniToo"
///         bt_disconnect --list

let args = Array(CommandLine.arguments.dropFirst())
guard !args.isEmpty else {
    FileHandle.standardError.write(Data("usage: bt_disconnect <name-substring> | --list\n".utf8))
    exit(2)
}

guard let paired = IOBluetoothDevice.pairedDevices() as? [IOBluetoothDevice] else {
    FileHandle.standardError.write(Data("cannot read paired devices\n".utf8))
    exit(3)
}

if args[0] == "--list" {
    for device in paired {
        print("name=\(device.name ?? "?") address=\(device.addressString ?? "?") connected=\(device.isConnected())")
    }
    exit(0)
}

let needle = args[0].lowercased()
let matches = paired.filter {
    ($0.name ?? "").lowercased().contains(needle) || ($0.addressString ?? "").lowercased().contains(needle)
}

guard !matches.isEmpty else {
    FileHandle.standardError.write(Data("no paired device matching \(args[0])\n".utf8))
    exit(4)
}

for device in matches {
    let before = device.isConnected()
    let status = device.closeConnection()
    print("name=\(device.name ?? "?") was_connected=\(before) close_status=\(status) now_connected=\(device.isConnected())")
}
