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
        menuBar = installMenus()
        let window = makeWindow()
        window.space.restoreLastProject()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    @objc func newTerminalWindow() {
        let window = makeWindow()
        window.space.startWithTerminal()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate()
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
        window.openProject = { [weak self] url in self?.openProjects([url], revealFolder: true) }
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

    private func openProjects(_ urls: [URL], revealFolder: Bool = false) {
        for url in urls where Workspace.accessibleDirectory(url) {
            let path = url.resolvingSymlinksInPath().path
            if let existing = windows.first(where: { $0.space.folder?.resolvingSymlinksInPath().path == path }) {
                if existing.isMiniaturized { existing.deminiaturize(nil) }
                if revealFolder { existing.space.revealProjectFolder() }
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
}
