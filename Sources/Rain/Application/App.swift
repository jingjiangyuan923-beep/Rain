import AppCore
import AppKit

@MainActor
final class App: NSObject, NSApplicationDelegate, NSWindowDelegate {
    private let preferences: UserDefaults
    private(set) var windows = [RainWindow]()
    private var menuBar: MenuBar?

    init(preferences: UserDefaults = .standard) {
        self.preferences = preferences
        super.init()
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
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
        WindowCascade.position(
            window,
            relativeTo: NSApp.keyWindow as? RainWindow ?? windows.last,
            autosaveName: "Rain.Main"
        )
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
        (notification.object as? RainWindow)?.space.store.flushAllAutosaves()
    }

    func windowDidBecomeKey(_ notification: Notification) {
        (notification.object as? RainWindow)?.space.store.checkAllDisk()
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
        let bar = MenuBar(accent: .accent)
        bar.application("Rain")

        let file = bar.menu("文件")
        file.bind("打开新项目…", #selector(RainWindow.chooseProject), "n")
        file.bind("打开文件夹…", #selector(RainWindow.chooseFolder), "o")
        file.bind("打开文件…", #selector(RainWindow.chooseFile), "o", [.shift, .command])
        file.bind("保存", #selector(RainWindow.save), "s")
        file.bind("关闭当前标签或分屏", #selector(RainWindow.closeTab), "w")
        file.bind("关闭窗口", #selector(NSWindow.performClose(_:)), "w", [.command, .shift])

        let edit = bar.menu("编辑")
        edit.bind("撤销", Selector(("undo:")), "z")
        edit.bind("重做", Selector(("redo:")), "z", [.command, .shift])
        edit.addItem(.separator())
        edit.addClipboardCommands(includeCut: true)
        edit.addItem(.separator())
        let local = #selector(RainWindow.fileSearch(_:))
        let project = #selector(RainWindow.projectSearch(_:))
        edit.bind("查找…", local, "f").tag = NSTextFinder.Action.showFindInterface.rawValue
        edit.bind("替换…", local, "r").tag = NSTextFinder.Action.showReplaceInterface.rawValue
        let f3 = "\u{F706}"
        edit.bind("查找下一个", local, f3, []).tag = NSTextFinder.Action.nextMatch.rawValue
        edit.bind("查找上一个", local, f3, .shift).tag = NSTextFinder.Action.previousMatch.rawValue
        edit.addItem(.separator())
        edit.bind("在项目中查找…", project, "f", .option).tag = NSTextFinder.Action.showFindInterface.rawValue
        edit.bind("在项目中替换…", project, "r", .option).tag = NSTextFinder.Action.showReplaceInterface.rawValue

        let view = bar.menu("显示")
        view.bind("切换编辑与预览", #selector(RainWindow.preview), "v", [.shift, .command])
        view.bind("切换侧边栏", #selector(RainWindow.sidebar), "b")
        view.bind("切换终端", #selector(RainWindow.toggle), "j")
        view.bind("最大化 / 还原终端", #selector(RainWindow.maximize), "j", [.command, .shift])
        bar.addStockSettings(to: view)
        view.bind("切换全屏", #selector(NSWindow.toggleFullScreen(_:)), "f", [.command, .control])
        let minimize = view.bind("最小化", #selector(NSWindow.performMiniaturize(_:)), "m")
        minimize.isHidden = true
        minimize.allowsKeyEquivalentWhenHidden = true

        let terminal = bar.menu("终端")
        terminal.bind("新建终端", #selector(RainWindow.newShell), "t")
        terminal.bind("重命名终端…", #selector(RainWindow.renameShell), "")
        terminal.bind("聚焦终端", #selector(RainWindow.focus), String(UnicodeScalar(96)), .control)
        terminal.addItem(.separator())
        terminal.bind("左右分屏", #selector(RainWindow.splitRight), "d")
        terminal.bind("上下分屏", #selector(RainWindow.splitBelow), "d", [.command, .shift])
        terminal.bind("放大或还原终端或当前分屏", #selector(RainWindow.zoomPane), "\r", [.command, .shift])
        let move: NSEvent.ModifierFlags = [.command, .option]
        terminal.bind("切换到左侧", #selector(RainWindow.focusLeft), "\u{F702}", move)
        terminal.bind("切换到右侧", #selector(RainWindow.focusRight), "\u{F703}", move)
        terminal.bind("切换到上方", #selector(RainWindow.focusUp), "\u{F700}", move)
        terminal.bind("切换到下方", #selector(RainWindow.focusDown), "\u{F701}", move)
        terminal.addItem(.separator())
        terminal.bind("侧边打开 Markdown 或图片…", #selector(RainWindow.choosePreview), "o", [.command, .option])
        terminal.bind("重新载入侧边预览", #selector(RainWindow.reloadPreview), "")
        terminal.bind("关闭侧边预览", #selector(RainWindow.closePreview), "b", [.command, .shift])
        bar.install()
        menuBar = bar
    }
}
