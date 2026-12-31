import AppCore
import AppKit

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    private var windows: [TerminalWindow] = []
    private var menuBar: MenuBar?
    private let fonts = TerminalFonts()
    private let login = Task.detached(priority: .userInitiated) {
        let env = ProcessInfo.processInfo.environment
        return ShellConfiguration(shell: LoginShell.resolve(environment: env), environment: env,
                                  home: NSHomeDirectory(), user: NSUserName())
    }

    override init() {
        super.init()
        fonts.onChange = { [weak self] style in
            self?.windows.forEach { $0.apply(style) }
        }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        installMenus()
        if windows.isEmpty { newWindow() }
    }

    func application(_ application: NSApplication, open urls: [URL]) {
        for url in urls where PreviewFile.canPreview(url) {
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
        let menu = NSMenu.toolContext()
        menu.bind("新建窗口", #selector(newWindow), "", target: self)
        return menu
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    func applicationDidResignActive(_ notification: Notification) {
        fonts.close()
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        if windows.contains(where: { $0.hasJobs }) && !TerminalWindow.confirm("退出 Line") {
            return .terminateCancel
        }
        return .terminateNow
    }

    func applicationWillTerminate(_ notification: Notification) {
        windows.forEach { $0.canvas.shutdown(quitting: true) }
    }

    @objc func newWindow() {
        let window = TerminalWindow(fonts: fonts, login: login)
        window.onClose = { [weak self] closed in
            self?.windows.removeAll { $0 === closed }
            if self?.windows.isEmpty == true { self?.fonts.close() }
        }
        window.onSettings = { [weak self] in self?.fonts.toggleFonts() }
        WindowCascade.position(window, relativeTo: NSApp.mainWindow, autosaveName: "Line.main")
        windows.append(window)
        window.makeKeyAndOrderFront(nil)
        NSApp.activate()
        window.canvas.openInitialPane(directory: NSHomeDirectory())
    }

    @objc func larger() { fonts.larger() }

    func installMenus() {
        let bar = MenuBar(accent: .terminalAccent)
        bar.application("Line") { app in
            app.bind("字体设置…", #selector(TerminalFonts.showFonts), ",", target: self.fonts)
        }

        let file = bar.menu("终端")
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

        let edit = bar.menu("编辑")
        edit.addClipboardCommands(includeCut: false)

        let view = bar.menu("显示")
        view.bind("增大字号", #selector(TerminalFonts.larger), "=", target: fonts)
        view.bind("减小字号", #selector(TerminalFonts.smaller), "-", target: fonts)
        view.bind("默认字号", #selector(TerminalFonts.actualSize), "0", target: fonts)
        bar.addStockSettings(to: view)
        view.bind("切换全屏", #selector(NSWindow.toggleFullScreen(_:)), "f", [.control, .command])

        let window = bar.menu("窗口")
        window.bind("最小化", #selector(NSWindow.performMiniaturize(_:)), "m")
        window.bind("关闭窗口", #selector(NSWindow.performClose(_:)), "w", [.command, .shift])
        bar.install(windows: window) { $0 is TerminalWindow }
        menuBar = bar
    }
}
