import AppKit
import Testing
@testable import Line

@MainActor
@Test func menusKeepOnlyTerminalCommands() throws {
    let app = NSApplication.shared
    let original = app.mainMenu, windows = app.windowsMenu
    defer { app.mainMenu = original; app.windowsMenu = windows }
    let delegate = AppDelegate()
    delegate.installMenus()
    let edit = try #require(app.mainMenu?.items.compactMap(\.submenu).first { $0.title == "编辑" })
    #expect(edit.items.map(\.title) == ["复制", "粘贴", "全选"])
    edit.addItem(.separator())
    edit.addItem(withTitle: "系统附加项", action: nil, keyEquivalent: "").submenu = NSMenu()
    edit.delegate?.menuNeedsUpdate?(edit)
    #expect(edit.items.map(\.title) == ["复制", "粘贴", "全选"])

    let window = TerminalWindow(style: TextStyle())
    defer { window.close() }
    let menu = try #require(app.windowsMenu)
    app.addWindowsItem(window, title: "Line", filename: false)
    menu.delegate?.menuNeedsUpdate?(menu)
    #expect(menu.items.contains { $0.target === window })
    #expect(menu.items.prefix(2).map(\.title) == ["最小化", "关闭窗口"])
}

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
