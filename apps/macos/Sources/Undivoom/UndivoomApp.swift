import AppKit
import SwiftUI

final class AppDelegate: NSObject, NSApplicationDelegate {
    weak var controller: DeviceController?

    func applicationDidFinishLaunching(_ notification: Notification) {
        // Keep the app strictly in the menu bar (no Dock icon), even when
        // launched directly via `swift run`.
        NSApp.setActivationPolicy(.accessory)
    }

    func applicationWillTerminate(_ notification: Notification) {
        controller?.shutdownForQuit()
    }
}

@main
struct UndivoomApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var appDelegate
    @StateObject private var controller = DeviceController()

    var body: some Scene {
        MenuBarExtra {
            MenuBarView(controller: controller)
                .onAppear {
                    appDelegate.controller = controller
                }
        } label: {
            Image(systemName: controller.menuBarSymbol)
                .accessibilityLabel("Undivoom")
        }
        .menuBarExtraStyle(.window)
    }
}
