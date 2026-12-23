import AppKit
import Testing
@testable import Line

// This integration test presents real windows and starts login shells.
@MainActor
@Test(.enabled(if: ProcessInfo.processInfo.environment["LINE_TEST_DOCK"] == "1"))
func dockReusesWindowsUntilNewWindowIsSelected() throws {
    let app = NSApplication.shared
    let delegate = AppDelegate()
    let existing = Set(app.windows)
    func terminals() -> [TerminalWindow] {
        app.windows.compactMap { $0 as? TerminalWindow }.filter { !existing.contains($0) }
    }
    defer { terminals().forEach { $0.close() } }

    delegate.newWindow()
    let original = try #require(terminals().first)
    #expect(original.isVisible)
    for _ in 0..<3 {
        #expect(delegate.applicationShouldHandleReopen(app, hasVisibleWindows: true))
    }
    #expect(terminals() == [original])
    original.orderOut(nil)
    #expect(delegate.applicationShouldHandleReopen(app, hasVisibleWindows: false))
    #expect(terminals() == [original])
    original.makeKeyAndOrderFront(nil)

    let menu = try #require(delegate.applicationDockMenu(app))
    let item = try #require(menu.item(withTitle: "新建窗口"))
    #expect(terminals() == [original])
    menu.performActionForItem(at: menu.index(of: item))
    #expect(terminals().count == 2)
    #expect(terminals().contains(original))
}
