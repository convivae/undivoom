// swift-tools-version: 5.10
import PackageDescription

let package = Package(
    name: "Undivoom",
    platforms: [
        .macOS(.v13),
    ],
    products: [
        .executable(name: "Undivoom", targets: ["Undivoom"]),
    ],
    targets: [
        .executableTarget(
            name: "Undivoom",
            path: "Sources/Undivoom"
        ),
    ]
)
