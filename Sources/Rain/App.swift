import AppKit

final class RainWindow: NSWindow {
    let space: Workspace

    init(preferences: UserDefaults) {
        space = Workspace(preferences: preferences)
        let visible = NSScreen.main?.visibleFrame.size ?? NSSize(width: 1400, height: 900)
        let size = NSSize(width: min(1380, visible.width * 0.90), height: min(940, visible.height * 0.91))
        super.init(
            contentRect: NSRect(origin: .zero, size: size),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        titleVisibility = .hidden
        titlebarAppearsTransparent = true
        titlebarSeparatorStyle = .none
        backgroundColor = .bar
        isReleasedWhenClosed = false
        minSize = NSSize(width: 790, height: 510)
        contentView = space
    }

    required init?(coder: NSCoder) { fatalError() }

    // The transparent system title bar overlaps the custom toolbar.
    func isTitleBarBackground(_ point: NSPoint) -> Bool {
        guard space.top.hitTest(space.convert(point, from: nil)) === space.top else { return false }
        for kind in [NSWindow.ButtonType.closeButton, .miniaturizeButton, .zoomButton] {
            if let button = standardWindowButton(kind), button.bounds.contains(button.convert(point, from: nil)) {
                return false
            }
        }
        return true
    }

    override func sendEvent(_ event: NSEvent) {
        if event.type == .leftMouseDown, event.clickCount == 2,
           !styleMask.contains(.fullScreen), attachedSheet == nil,
           isTitleBarBackground(event.locationInWindow) {
            performZoom(nil)
            return
        }
        super.sendEvent(event)
    }

    @discardableResult
    override func makeFirstResponder(_ responder: NSResponder?) -> Bool {
        let accepted = super.makeFirstResponder(responder)
        if accepted, let shell = firstResponder as? Shell { space.console.focused(shell) }
        return accepted
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if let preview = space.active?.preview,
           let responder = firstResponder as? NSView,
           responder.isDescendant(of: preview),
           event.modifierFlags.contains(.command),
           event.modifierFlags.intersection([.option, .control]).isEmpty {
            let shift = event.modifierFlags.contains(.shift)
            let key = event.charactersIgnoringModifiers?.lowercased()

            if preview.kind == .markdown, preview.showing {
                switch key {
                case "z": preview.command(shift ? "redo" : "undo"); return true
                case "i" where !shift: preview.command("em"); return true
                case "b" where !shift: preview.command("strong"); return true
                default: break
                }
            } else if preview.editingOffice {
                switch key {
                case "z": preview.command(shift ? "redo" : "undo"); return true
                case "b" where !shift: preview.command("bold"); return true
                case "i" where !shift: preview.command("italic"); return true
                case "u" where !shift: preview.command("underline"); return true
                default: break
                }
            }
        }
        return super.performKeyEquivalent(with: event)
    }

    // The responder chain delivers menu commands to the window that owns the focus.
    @objc func chooseFolder() { space.openPanel(.currentWindow) }
    @objc func chooseProject() { space.openPanel(.newWindow) }

    @objc func chooseFile() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        panel.directoryURL = space.folder
        panel.prompt = "打开文件"
        panel.beginSheetModal(for: self) { [weak self] result in
            if result == .OK, let url = panel.url { self?.space.openFile(url) }
        }
    }

    @objc func preview() { space.active?.preview?.toggle() }
    @objc func save() { space.active?.save() }
    @objc func closeTab() { space.closeTab() }
    @objc func newShell() { space.newShell() }
    @objc func toggleSplit() {
        if space.console.isHidden { space.toggleTerminal() }
        space.console.toggleSplit()
    }
    @objc func sidebar() { space.toggleSidebar() }
    @objc func toggle() { space.toggleTerminal() }
    @objc func maximize() { space.maximize() }

    @objc func renameShell() {
        guard let shell = space.console.current else { return }
        if space.console.isHidden { space.toggleTerminal() }
        space.console.beginRename(shell)
    }

    @objc func focus() {
        if space.console.isHidden { space.toggleTerminal() }
        else if let current = space.console.current { makeFirstResponder(current) }
        else { space.newShell() }
    }

    @objc func number(_ sender: NSMenuItem) {
        let panel = space.console
        if panel.shells.indices.contains(sender.tag) {
            if panel.isHidden { space.toggleTerminal() }
            panel.select(panel.shells[sender.tag])
        }
    }
}

final class App: NSObject, NSApplicationDelegate, NSWindowDelegate {
    private let preferences: UserDefaults
    private(set) var windows = [RainWindow]()

    init(preferences: UserDefaults = .standard) {
        self.preferences = preferences
        super.init()
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.appearance = NSAppearance(named: .darkAqua)
        NSWindow.allowsAutomaticWindowTabbing = false
        menus()
        let window = makeWindow()
        window.space.restoreLastProject()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    private func makeWindow() -> RainWindow {
        let window = RainWindow(preferences: preferences)
        window.delegate = self
        window.center()
        if let prior = NSApp.keyWindow as? RainWindow ?? windows.last {
            let topLeft = NSPoint(x: prior.frame.minX + 24, y: prior.frame.maxY - 24)
            window.setFrameTopLeftPoint(topLeft)
            window.setFrame(window.constrainFrameRect(window.frame, to: prior.screen), display: false)
        } else {
            window.setFrameAutosaveName("Rain.Main")
        }
        window.space.openPanel = { [weak self, weak window] destination in
            guard let window else { return }
            self?.chooseProjects(in: window, destination: destination)
        }
        windows.append(window)
        return window
    }

    private func chooseProjects(in window: RainWindow, destination: Workspace.ProjectDestination) {
        let panel = NSOpenPanel()
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = destination == .newWindow
        panel.prompt = destination == .newWindow ? "打开新项目" : "打开文件夹"
        panel.beginSheetModal(for: window) { [weak self, weak window] result in
            guard result == .OK, let window else { return }
            switch destination {
            case .currentWindow:
                if let url = panel.url { window.space.changeProject(url) }
            case .newWindow:
                self?.openProjects(panel.urls)
            }
        }
    }

    func openProjects(_ urls: [URL]) {
        for url in urls where Workspace.accessibleDirectory(url) {
            let path = url.resolvingSymlinksInPath().path
            if let existing = windows.first(where: { $0.space.folder?.resolvingSymlinksInPath().path == path }) {
                if existing.isMiniaturized { existing.deminiaturize(nil) }
                existing.makeKeyAndOrderFront(nil)
                continue
            }
            let window = makeWindow()
            window.space.changeProject(url)
            window.makeKeyAndOrderFront(nil)
        }
    }

    func windowDidEnterFullScreen(_ notification: Notification) {
        (notification.object as? RainWindow)?.space.needsLayout = true
    }

    func windowDidExitFullScreen(_ notification: Notification) {
        (notification.object as? RainWindow)?.space.needsLayout = true
    }

    func windowDidResignKey(_ notification: Notification) {
        (notification.object as? RainWindow)?.space.documents.forEach { $0.flushAutosave() }
    }

    func windowDidBecomeKey(_ notification: Notification) {
        (notification.object as? RainWindow)?.space.documents.forEach { $0.checkDisk() }
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool {
        (sender as? RainWindow)?.space.mayClose() ?? true
    }

    func windowWillClose(_ notification: Notification) {
        guard let window = notification.object as? RainWindow else { return }
        windows.removeAll { $0 === window }
        window.space.shutdown()
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        // A cancellation in any window must leave all other projects running.
        guard windows.allSatisfy({ $0.space.mayClose() }) else { return .terminateCancel }
        windows.forEach { $0.space.shutdown() }
        return .terminateNow
    }

    func menus() {
        let bar = NSMenu()
        func menu(_ name: String) -> NSMenu {
            let holder = NSMenuItem()
            let sub = NSMenu(title: name)
            bar.addItem(holder)
            holder.submenu = sub
            return sub
        }
        @discardableResult
        func item(
            _ menu: NSMenu,
            _ title: String,
            _ key: String,
            _ action: Selector,
            _ mods: NSEvent.ModifierFlags = .command
        ) -> NSMenuItem {
            let entry = menu.addItem(withTitle: title, action: action, keyEquivalent: key)
            entry.keyEquivalentModifierMask = mods
            return entry
        }

        let app = menu("Rain")
        item(app, "关于 Rain", "", #selector(NSApplication.orderFrontStandardAboutPanel(_:)))
        item(app, "隐藏 Rain", "h", #selector(NSApplication.hide(_:)))
        item(app, "退出 Rain", "q", #selector(NSApplication.terminate(_:)))

        let file = menu("文件")
        item(file, "打开新项目…", "n", #selector(RainWindow.chooseProject))
        item(file, "打开文件夹…", "o", #selector(RainWindow.chooseFolder))
        item(file, "打开文件…", "o", #selector(RainWindow.chooseFile), [.shift, .command])
        item(file, "保存", "s", #selector(RainWindow.save))
        item(file, "关闭当前标签", "w", #selector(RainWindow.closeTab))

        let edit = menu("编辑")
        item(edit, "撤销", "z", Selector(("undo:")))
        item(edit, "重做", "z", Selector(("redo:")), [.command, .shift])
        edit.addItem(.separator())
        item(edit, "剪切", "x", #selector(NSText.cut(_:)))
        item(edit, "复制", "c", #selector(NSText.copy(_:)))
        item(edit, "粘贴", "v", #selector(NSText.paste(_:)))
        item(edit, "全选", "a", #selector(NSText.selectAll(_:)))
        item(edit, "查找…", "f", #selector(NSTextView.performFindPanelAction(_:))).tag = 1

        let view = menu("显示")
        item(view, "切换编辑与预览", "v", #selector(RainWindow.preview), [.shift, .command])
        item(view, "切换侧边栏", "b", #selector(RainWindow.sidebar))
        item(view, "切换终端", "j", #selector(RainWindow.toggle))
        item(view, "最大化 / 还原终端", "j", #selector(RainWindow.maximize), [.command, .shift])
        item(view, "切换全屏", "f", #selector(NSWindow.toggleFullScreen(_:)), [.command, .control])
        let minimize = item(view, "最小化", "m", #selector(NSWindow.performMiniaturize(_:)))
        minimize.isHidden = true
        minimize.allowsKeyEquivalentWhenHidden = true

        let terminal = menu("终端")
        item(terminal, "新建终端", "t", #selector(RainWindow.newShell))
        item(terminal, "切换左右分屏", "d", #selector(RainWindow.toggleSplit))
        item(terminal, "重命名终端…", "", #selector(RainWindow.renameShell))
        item(terminal, "聚焦终端", String(UnicodeScalar(96)), #selector(RainWindow.focus), .control)
        for n in 1...9 {
            let shortcut = item(terminal, "", String(n), #selector(RainWindow.number(_:)))
            shortcut.tag = n - 1
            shortcut.isHidden = true
            shortcut.allowsKeyEquivalentWhenHidden = true
        }
        NSApp.mainMenu = bar
    }
}
