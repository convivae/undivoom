import Foundation

struct BackendPaths {
    let minitoo: URL
    let bridge: URL
    let deviceAddress: String
}

enum BackendLocator {
    static let defaultAddress = "b1-21-81-3e-da-a2"

    static func locate() -> Result<BackendPaths, BackendError> {
        let env = ProcessInfo.processInfo.environment
        let address = env["DIVOOM_ADDRESS"].flatMap { $0.isEmpty ? nil : $0 } ?? defaultAddress

        guard let minitoo = findMinitoo(env: env) else {
            return .failure(.missingMinitoo)
        }
        guard let bridge = findBridge(env: env, minitoo: minitoo) else {
            return .failure(.missingBridge)
        }
        return .success(BackendPaths(minitoo: minitoo, bridge: bridge, deviceAddress: address))
    }

    private static func findMinitoo(env: [String: String]) -> URL? {
        if let explicit = env["MINITOO_BIN"], !explicit.isEmpty {
            let url = URL(fileURLWithPath: explicit)
            if isExecutable(url) { return url }
        }

        var candidates: [URL] = []
        if let res = Bundle.main.resourceURL {
            candidates.append(res.appendingPathComponent("bin/minitoo"))
            candidates.append(res.appendingPathComponent("minitoo"))
        }
        if let execDir = Bundle.main.executableURL?.deletingLastPathComponent() {
            candidates.append(execDir.appendingPathComponent("minitoo"))
            // Walk up to find repo root (`target/release/minitoo` or `target/debug/minitoo`).
            for root in ancestorDirectories(startingAt: execDir, maxDepth: 8) {
                candidates.append(root.appendingPathComponent("target/release/minitoo"))
                candidates.append(root.appendingPathComponent("target/debug/minitoo"))
            }
        }
        let cwd = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
        for root in ancestorDirectories(startingAt: cwd, maxDepth: 5) {
            candidates.append(root.appendingPathComponent("target/release/minitoo"))
            candidates.append(root.appendingPathComponent("target/debug/minitoo"))
        }

        return candidates.first(where: isExecutable)
    }

    private static func findBridge(env: [String: String], minitoo: URL) -> URL? {
        if let explicit = env["DIVOOM_BRIDGE"], !explicit.isEmpty {
            let url = URL(fileURLWithPath: explicit)
            if isExecutable(url) { return url }
        }

        var candidates: [URL] = [
            minitoo.deletingLastPathComponent().appendingPathComponent("spp_bridge"),
        ]
        if let res = Bundle.main.resourceURL {
            candidates.append(res.appendingPathComponent("bin/spp_bridge"))
            candidates.append(res.appendingPathComponent("spp_bridge"))
        }
        for root in ancestorDirectories(startingAt: minitoo.deletingLastPathComponent(), maxDepth: 6) {
            candidates.append(root.appendingPathComponent("scripts/bin/spp_bridge"))
        }
        let cwd = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
        for root in ancestorDirectories(startingAt: cwd, maxDepth: 5) {
            candidates.append(root.appendingPathComponent("scripts/bin/spp_bridge"))
        }

        return candidates.first(where: isExecutable)
    }

    private static func ancestorDirectories(startingAt url: URL, maxDepth: Int) -> [URL] {
        var result: [URL] = []
        var current = url.standardizedFileURL
        for _ in 0..<maxDepth {
            result.append(current)
            let parent = current.deletingLastPathComponent()
            if parent.path == current.path { break }
            current = parent
        }
        return result
    }

    private static func isExecutable(_ url: URL) -> Bool {
        FileManager.default.isExecutableFile(atPath: url.path)
    }
}

enum BackendError: LocalizedError {
    case missingMinitoo
    case missingBridge

    var errorDescription: String? {
        switch self {
        case .missingMinitoo:
            return "未找到 minitoo 二进制，请先运行 cargo build -p minitoo-cli"
        case .missingBridge:
            return "蓝牙桥 spp_bridge 缺失或不可执行。请重新打包 App；开发模式下在仓库根目录运行 python3 scripts/minitoo.py build-bridge。"
        }
    }
}
