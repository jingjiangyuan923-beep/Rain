import AppKit

final class AppDelegate: NSObject, NSApplicationDelegate {
    private var windows: [TerminalWindow] = []
    private var panel: FontPanel?
    private var style = TextStyle() {
        didSet {
            style.save()
            panel?.reflect(style)
            windows.forEach { $0.canvas.apply(style) }
        }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSWindow.allowsAutomaticWindowTabbing = false
        NSApp.appearance = NSAppearance(named: .darkAqua)
        NSApp.mainMenu = makeMenu()
        if windows.isEmpty { newWindow() }
    }

    func application(_ application: NSApplication, open urls: [URL]) {
        for url in urls where LocalPath.canPreview(url) {
            if windows.isEmpty { newWindow() }
            guard let window = NSApp.mainWindow as? TerminalWindow ?? windows.last else { return }
            window.makeKeyAndOrderFront(nil)
            window.openPreview(url)
        }
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows: Bool) -> Bool {
        // Let AppKit bring existing windows forward, including minimized ones.
        guard windows.isEmpty else { return true }
        newWindow()
        return false
    }

    func applicationDockMenu(_ sender: NSApplication) -> NSMenu? {
        let menu = NSMenu()
        menu.bind("新建窗口", #selector(newWindow), "", target: self)
        return menu
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    func applicationDidResignActive(_ notification: Notification) {
        panel?.close()
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        if windows.contains(where: { $0.canvas.hasJobs }) && !TerminalWindow.confirm("退出 Line") {
            return .terminateCancel
        }
        return .terminateNow
    }

    func applicationWillTerminate(_ notification: Notification) {
        windows.forEach { $0.canvas.shutdown() }
    }

    @objc func newWindow() {
        let window = TerminalWindow(style: style)
        window.onClose = { [weak self] closed in
            self?.windows.removeAll { $0 === closed }
            if self?.windows.isEmpty == true { self?.panel?.close() }
        }
        window.onSettings = { [weak self] in self?.toggleFonts() }
        if let other = NSApp.mainWindow {
            _ = window.cascadeTopLeft(from: NSPoint(x: other.frame.minX + 24, y: other.frame.maxY - 24))
        } else {
            window.setFrameAutosaveName("Line.main")
        }
        windows.append(window)
        window.makeKeyAndOrderFront(nil)
        NSApp.activate()
        window.canvas.openInitialPane()
    }

    private func toggleFonts() {
        if panel?.isVisible == true {
            panel?.close()
        } else {
            showFonts()
        }
    }

    @objc func showFonts() {
        if panel == nil {
            let p = FontPanel(style: style)
            p.onChange = { [weak self] newStyle in self?.style = newStyle }
            panel = p
        }
        if let panel, !panel.isVisible, let window = NSApp.mainWindow {
            let frame = window.frame
            let point = NSPoint(x: frame.maxX - panel.frame.width - 14, y: frame.maxY - 46)
            panel.setFrameTopLeftPoint(point)
            panel.setFrame(panel.constrainFrameRect(panel.frame, to: window.screen), display: false)
        }
        panel?.makeKeyAndOrderFront(nil)
    }

    @objc func larger() { style.size += 1 }
    @objc func smaller() { style.size -= 1 }
    @objc func actualSize() { style.size = TextStyle.defaultSize }

    private func makeMenu() -> NSMenu {
        let bar = NSMenu()
        func menu(_ name: String) -> NSMenu {
            let item = NSMenuItem()
            bar.addItem(item)
            let menu = NSMenu(title: name)
            item.submenu = menu
            return menu
        }
        let app = menu("Line")
        app.bind("关于 Line", #selector(NSApplication.orderFrontStandardAboutPanel(_:)), "")
        app.addItem(.separator())
        app.bind("字体设置…", #selector(showFonts), ",", target: self)
        app.addItem(.separator())
        app.bind("隐藏 Line", #selector(NSApplication.hide(_:)), "h")
        app.bind("退出 Line", #selector(NSApplication.terminate(_:)), "q")

        let file = menu("终端")
        file.bind("新建窗口", #selector(newWindow), "n", target: self)
        file.bind("侧边打开 Markdown 或图片…", #selector(TerminalWindow.choosePreview), "o")
        file.bind("切换预览与源码", #selector(TerminalWindow.switchMarkdownMode), "v", [.shift, .command])
        file.bind("重新载入预览", #selector(TerminalWindow.reloadPreview), "r")
        file.bind("关闭预览侧栏", #selector(TerminalWindow.closePreview), "b", [.shift, .command])
        file.addItem(.separator())
        file.bind("左右分屏", #selector(TerminalWindow.splitRight), "d")
        file.bind("上下分屏", #selector(TerminalWindow.splitBelow), "d", [.command, .shift])
        file.bind("放大或恢复分屏", #selector(TerminalWindow.zoomPane), "\r", [.command, .shift])
        file.addItem(.separator())
        let move: NSEvent.ModifierFlags = [.command, .option]
        file.bind("切换到左侧", #selector(TerminalWindow.focusLeft), "\u{F702}", move)
        file.bind("切换到右侧", #selector(TerminalWindow.focusRight), "\u{F703}", move)
        file.bind("切换到上方", #selector(TerminalWindow.focusUp), "\u{F700}", move)
        file.bind("切换到下方", #selector(TerminalWindow.focusDown), "\u{F701}", move)
        file.addItem(.separator())
        file.bind("关闭当前分屏", #selector(TerminalWindow.closePane), "w")

        let edit = menu("编辑")
        edit.bind("复制", #selector(NSText.copy(_:)), "c")
        edit.bind("粘贴", #selector(NSText.paste(_:)), "v")
        edit.bind("全选", #selector(NSText.selectAll(_:)), "a")

        let view = menu("显示")
        view.bind("增大字号", #selector(larger), "=", target: self)
        view.bind("减小字号", #selector(smaller), "-", target: self)
        view.bind("默认字号", #selector(actualSize), "0", target: self)
        view.addItem(.separator())
        view.bind("切换全屏", #selector(NSWindow.toggleFullScreen(_:)), "f", [.control, .command])

        let window = menu("窗口")
        window.bind("最小化", #selector(NSWindow.performMiniaturize(_:)), "m")
        window.bind("关闭窗口", #selector(NSWindow.performClose(_:)), "w", [.command, .shift])
        NSApp.windowsMenu = window
        return bar
    }
}

private extension NSMenu {
    func bind(_ label: String, _ action: Selector, _ key: String,
              _ modifiers: NSEvent.ModifierFlags = .command, target: AnyObject? = nil) {
        let item = addItem(withTitle: label, action: action, keyEquivalent: key)
        item.keyEquivalentModifierMask = modifiers
        item.target = target
    }
}
