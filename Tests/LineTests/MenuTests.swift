import AppKit
@testable import Line
import Testing

@Suite struct MenuTests {
    @MainActor
    @Test func menusKeepOnlyTerminalCommands() throws {
        let app = NSApplication.shared
        let original = app.mainMenu, windows = app.windowsMenu
        defer { app.mainMenu = original; app.windowsMenu = windows }
        let delegate = AppDelegate()
        delegate.installMenus()
        let view = try #require(app.mainMenu?.items.compactMap(\.submenu).first { $0.title == "显示" })
        #expect(view.item(withTitle: "微指标…")?.action != nil)
        let edit = try #require(app.mainMenu?.items.compactMap(\.submenu).first { $0.title == "编辑" })
        #expect(edit.items.map(\.title) == ["复制", "粘贴", "全选"])
        edit.addItem(.separator())
        edit.addItem(withTitle: "系统附加项", action: nil, keyEquivalent: "").submenu = NSMenu()
        edit.delegate?.menuNeedsUpdate?(edit)
        #expect(edit.items.map(\.title) == ["复制", "粘贴", "全选"])
    }
}
