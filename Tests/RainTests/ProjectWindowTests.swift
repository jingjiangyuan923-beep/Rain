@testable import Rain
import AppKit

private func checkTitleBarZoom(_ window: RainWindow) {
    let space = window.space
    let visible = window.screen!.visibleFrame
    window.setFrame(visible.insetBy(dx: 75, dy: 65), display: true)
    let original = window.frame
    precondition(space.top.subviews.compactMap { $0 as? Action }.count == 3)
    for button in [space.folderButton, space.sideButton, space.panelButton,
                   window.standardWindowButton(.closeButton)!, window.standardWindowButton(.zoomButton)!] {
        let center = NSPoint(x: button.bounds.midX, y: button.bounds.midY)
        precondition(!window.isTitleBarBackground(button.convert(center, to: nil)))
    }
    precondition(!window.isTitleBarBackground(space.console.convert(NSPoint(x: 45, y: 15), to: nil)))
    func doubleClick(_ y: CGFloat) {
        let point = space.top.convert(NSPoint(x: 170, y: y), to: nil)
        for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
            window.sendEvent(NSEvent.mouseEvent(with: type, location: point, modifierFlags: [],
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                context: nil, eventNumber: 1, clickCount: 2, pressure: 1)!)
        }
        pump(0.4)
    }
    doubleClick(12)
    precondition(window.isZoomed && window.frame == visible)
    doubleClick(37)
    precondition(window.frame == original)
    print("Title bar double-click zoom and restore OK")
}

func projectWindowTests(in directory: URL, projectB: URL, preferences: UserDefaults) throws {
    let app = App(preferences: preferences)
    app.menus()
    precondition(!NSApp.mainMenu!.items.contains { $0.submenu?.title == "窗口" })
    let fm = FileManager.default
    let projectA = directory.appendingPathComponent("项目 A", isDirectory: true)
    try fm.createDirectory(at: projectA, withIntermediateDirectories: true)
    let noteA = projectA.appendingPathComponent("note.txt")
    let noteB = projectB.appendingPathComponent("note.txt")
    try "A".write(to: noteA, atomically: true, encoding: .utf8)
    try "B".write(to: noteB, atomically: true, encoding: .utf8)

    app.openProjects([projectA])
    let a = app.windows[0]
    a.space.openFile(noteA)
    pump(0.6)
    let docA = a.space.active!
    let shellA = a.space.console.current!
    let processA = Child(shellA.process.shellPid)!
    shellA.send(txt: "pwd > cwd.txt; sleep 30\r")
    for _ in 0..<50 {
        if shellA.foregroundProgram() == "sleep" { break }
        pump(0.1)
    }
    precondition(shellA.foregroundProgram() == "sleep")
    let jobs = processA.descendants
    precondition(!jobs.isEmpty)

    app.openProjects([projectB, noteA])
    precondition(app.windows.count == 2 && a.space.active === docA)
    let b = app.windows[1]
    let processB = Child(b.space.console.current!.process.shellPid)!
    b.space.openFile(noteB)
    b.space.console.current!.send(txt: "pwd > cwd.txt\r")
    pump(0.8)
    let frameA = a.frame
    checkTitleBarZoom(b)
    precondition(a.frame == frameA)
    precondition(b.space.path.stringValue == "项目 B   ›   note.txt")
    precondition(a.space.folder == projectA && b.space.folder == projectB)
    precondition(a.space.console.current === shellA && jobs.allSatisfy { $0.alive })
    for project in [projectA, projectB] {
        let cwd = try String(contentsOf: project.appendingPathComponent("cwd.txt"), encoding: .utf8)
        precondition(cwd.trimmingCharacters(in: .newlines) == project.path)
    }

    let alias = directory.appendingPathComponent("linked-project")
    try fm.createSymbolicLink(at: alias, withDestinationURL: projectB)
    app.openProjects([projectA, alias, projectB])
    precondition(app.windows.count == 2 && b.space.console.shells.count == 1)
    try fm.removeItem(at: alias)
    b.space.active!.text.insertText("!", replacementRange: NSRange(location: 1, length: 0))
    b.performClose(nil)
    pump()
    precondition(app.windows == [a] && !processB.alive)
    precondition((try? String(contentsOf: noteB, encoding: .utf8)) == "B!")
    precondition(docA.text.string == "A" && a.space.active === docA)
    precondition(processA.alive && jobs.allSatisfy { $0.alive })

    app.openProjects([projectB])
    precondition(app.windows.count == 2)
    let reopened = app.windows[1]
    let panel = reopened.space.openPanel
    var destinations = [Workspace.ProjectDestination]()
    reopened.space.openPanel = { destinations.append($0) }
    reopened.chooseFolder()
    reopened.chooseProject()
    reopened.space.folderButton.run()
    precondition(destinations == [.currentWindow, .newWindow, .currentWindow])
    let welcome = reopened.space.welcome
    welcome.layoutSubtreeIfNeeded()
    precondition(welcome.project.frame.maxY < welcome.open.frame.minY)
    precondition(welcome.open.frame.maxY < welcome.terminal.frame.minY)
    welcome.project.performClick(nil)
    welcome.open.performClick(nil)
    precondition(destinations.suffix(2) == [.newWindow, .currentWindow])
    reopened.space.openPanel = panel
    try terminalSplitTests(in: reopened)

    let projectC = directory.appendingPathComponent("项目 C", isDirectory: true)
    try fm.createDirectory(at: projectC, withIntermediateDirectories: true)
    reopened.space.openFile(noteB)
    pump(0.8)
    let beforeSwitch = Child(reopened.space.console.current!.process.shellPid)!
    precondition(reopened.space.active != nil)
    reopened.space.changeProject(projectC)
    pump(0.6)
    precondition(app.windows == [a, reopened] && reopened.space.folder == projectC)
    precondition(reopened.space.documents.isEmpty && reopened.space.console.folder == projectC)
    precondition(!beforeSwitch.alive && reopened.space.console.shells.count == 1)
    precondition(a.space.active === docA && jobs.allSatisfy { $0.alive })
    reopened.space.changeProject(projectB)
    print("Open folder switches only the current project, new project opens a separate window OK")
    let other = Child(reopened.space.console.current!.process.shellPid)!
    precondition(app.applicationShouldTerminate(NSApp) == .terminateNow)
    pump()
    precondition(([processA, other] + jobs).allSatisfy { !$0.alive })
    for window in app.windows { window.close() }
    precondition(app.windows.isEmpty)
    print("Independent project windows, terminal directories, duplicate folders, close and quit OK")
}
