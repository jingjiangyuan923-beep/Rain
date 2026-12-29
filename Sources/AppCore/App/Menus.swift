import AppKit

/// Builds an app's main menu from explicit commands and strips the items AppKit injects later.
@MainActor
package final class MenuBar: NSObject, NSMenuDelegate {
    private let bar = NSMenu()
    private let accent: NSColor
    private lazy var aboutPanel = AboutPanel(accent: accent)
    private var commands = Set<NSMenuItem>()
    private var isWindow: (AnyObject?) -> Bool = { _ in false }

    package init(accent: NSColor) {
        self.accent = accent
        super.init()
    }

    package func menu(_ name: String) -> NSMenu {
        let menu = NSMenu(title: name)
        bar.addItem(withTitle: name, action: nil, keyEquivalent: "").submenu = menu
        return menu
    }

    package func application(_ name: String, settings: ((NSMenu) -> Void)? = nil) {
        let app = menu(name)
        app.bind("关于 " + name, #selector(showAbout), "", target: self)
        if let settings {
            app.addItem(.separator())
            settings(app)
            app.addItem(.separator())
        }
        app.bind("隐藏 " + name, #selector(NSApplication.hide(_:)), "h")
        app.bind("退出 " + name, #selector(NSApplication.terminate(_:)), "q")
    }

    @objc private func showAbout() {
        if !aboutPanel.isVisible { aboutPanel.center() }
        aboutPanel.makeKeyAndOrderFront(nil)
    }

    package func addStockSettings(to menu: NSMenu) {
        menu.addItem(.separator())
        menu.bind("微指标…", #selector(editStocks), "", target: self)
        menu.addItem(.separator())
    }

    @objc private func editStocks() { StockList.shared.edit() }

    package func install(windows: NSMenu? = nil, isWindow: @escaping (AnyObject?) -> Bool = { _ in false }) {
        // Snapshot before AppKit injects system commands. Window targets are dynamic.
        let menus = bar.items.compactMap(\.submenu)
        commands = Set(menus.flatMap(\.items))
        self.isWindow = isWindow
        NSApp.windowsMenu = windows
        NSApp.mainMenu = bar
        for menu in menus {
            menu.delegate = self
            menuNeedsUpdate(menu)
        }
    }

    package func menuNeedsUpdate(_ menu: NSMenu) {
        let items = menu.items
        for (index, item) in items.enumerated() where !commands.contains(item) {
            if menu === NSApp.windowsMenu {
                if isWindow(item.target) { continue }
                if item.isSeparatorItem, index + 1 < items.count, isWindow(items[index + 1].target) { continue }
            }
            menu.removeItem(item)
        }
    }
}

package extension NSMenu {
    @discardableResult
    func bind(_ title: String, _ action: Selector, _ key: String,
              _ modifiers: NSEvent.ModifierFlags = .command, target: AnyObject? = nil) -> NSMenuItem {
        let item = addItem(withTitle: title, action: action, keyEquivalent: key)
        item.keyEquivalentModifierMask = modifiers
        item.target = target
        return item
    }

    func addClipboardCommands(includeCut: Bool, target: AnyObject? = nil) {
        if includeCut { bind("剪切", #selector(NSText.cut(_:)), "x", target: target) }
        bind("复制", #selector(NSText.copy(_:)), "c", target: target)
        bind("粘贴", #selector(NSText.paste(_:)), "v", target: target)
        bind("全选", #selector(NSText.selectAll(_:)), "a", target: target)
    }

    static func toolContext() -> NSMenu {
        let menu = NSMenu()
        menu.disableSystemAdditions()
        return menu
    }

    func disableSystemAdditions() {
        allowsContextMenuPlugIns = false
        if #available(macOS 15.2, *) { automaticallyInsertsWritingToolsItems = false }
    }
}
