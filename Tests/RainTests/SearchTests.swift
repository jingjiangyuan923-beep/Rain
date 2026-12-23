@testable import Rain
import AppKit

func searchTests(in directory: URL) throws {
    let fm = FileManager.default
    let root = directory.resolvingSymlinksInPath().appendingPathComponent("搜索 项目", isDirectory: true)
    try fm.createDirectory(at: root, withIntermediateDirectories: true)
    defer { try? fm.removeItem(at: root) }
    let git = Process()
    git.executableURL = URL(fileURLWithPath: "/usr/bin/git")
    git.arguments = ["-C", root.path, "init", "-q"]
    try git.run()
    git.waitUntilExit()
    precondition(git.terminationStatus == 0)
    let file = root.appendingPathComponent("file.js")
    let note = root.appendingPathComponent("说明.md")
    let source = "const rain = 2\n// 🌧️ Rain 与 rain\n"
    try source.write(to: file, atomically: true, encoding: .utf8)
    try "# 雨 ☔️ rain\n".write(to: note, atomically: true, encoding: .utf8)
    try "*.log\n".write(to: root.appendingPathComponent(".gitignore"), atomically: true, encoding: .utf8)
    try "rain".write(to: root.appendingPathComponent("ignored.log"), atomically: true, encoding: .utf8)
    try Data("rain\0".utf8).write(to: root.appendingPathComponent("binary"))
    try fm.createSymbolicLink(at: root.appendingPathComponent("link"), withDestinationURL: file)
    let search = ProjectSearch(root: root, query: "rain", caseSensitive: false)
    let exact = ProjectSearch(root: root, query: "rain", caseSensitive: true)
    let matches = search.scan(buffers: [:], cancelled: { false })
    precondition(matches.files == 2 && matches.hits.map(\.line) == [1, 2, 2, 1])
    precondition(exact.scan(buffers: [:], cancelled: { false }).hits.count == 3)
    precondition(search.scan(buffers: [file.path: "nothing here"], cancelled: { false }).hits.count == 1)
    precondition(search.scan(buffers: [:], cancelled: { true }).hits.isEmpty)
    precondition((source as NSString).substring(with: matches.hits[1].range) == "Rain")
    let suite = "local.rain.search.tests." + UUID().uuidString
    let preferences = UserDefaults(suiteName: suite)!
    defer { preferences.removePersistentDomain(forName: suite) }
    let delegate = App(preferences: preferences)
    delegate.menus()
    let win = RainWindow(preferences: preferences)
    defer { win.space.shutdown(); win.close() }
    let space = win.space
    space.sidebar.show(root)
    space.console.isHidden = true
    win.makeKeyAndOrderFront(nil)
    space.openFile(file)
    pump(0.5)
    let doc = space.active!
    let menu = NSApp.mainMenu!.items.first { $0.submenu?.title == "编辑" }!.submenu!
    let commands = menu.items
    precondition(commands.filter { !$0.isSeparatorItem }.count == 12 && commands.allSatisfy { !$0.hasSubmenu })
    menu.addItem(.separator())
    menu.addItem(withTitle: "系统附加项", action: nil, keyEquivalent: "").submenu = NSMenu()
    menu.delegate?.menuNeedsUpdate?(menu)
    precondition(menu.items == commands)
    func verifyContext(_ editor: NSTextView) {
        editor.selectAll(nil)
        let event = NSEvent.mouseEvent(with: .rightMouseDown, location: .zero, modifierFlags: [], timestamp: 0,
            windowNumber: win.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
        let context = editor.menu(for: event)!
        precondition(context.items.map(\.title) == ["剪切", "复制", "粘贴", "全选"])
        precondition(!context.allowsContextMenuPlugIns)
        if #available(macOS 15.2, *) { precondition(!context.automaticallyInsertsWritingToolsItems) }
        editor.setSelectedRange(NSRange(location: 0, length: 0))
    }
    verifyContext(doc.text)
    // The headless test host uses the prohibited activation policy and has no key window.
    for item in menu.items where item.action == #selector(RainWindow.fileSearch(_:))
        || item.action == #selector(RainWindow.projectSearch(_:)) { item.target = win }
    func shortcut(_ key: String, _ modifiers: NSEvent.ModifierFlags) {
        let characters = modifiers == .option ? (key == "f" ? "ƒ" : "®") : key
        let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: modifiers,
            timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: win.windowNumber, context: nil,
            characters: characters, charactersIgnoringModifiers: key, isARepeat: false, keyCode: key == "f" ? 3 : 15)!
        precondition(NSApp.mainMenu!.performKeyEquivalent(with: event))
        pump(0.25)
    }
    shortcut("f", .command)
    precondition(doc.scroll.isFindBarVisible)
    shortcut("r", .command)
    precondition(doc.scroll.isFindBarVisible && (doc.scroll.findBarView?.frame.height ?? 0) > 40)
    let pane = space.search
    pane.query.stringValue = "rain"
    shortcut("f", .option)
    precondition(!pane.isHidden && pane.replacement.isHidden && space.sidebar.isHidden)
    verifyContext(pane.query.currentEditor() as! NSTextView)
    shortcut("r", .option)
    for _ in 0..<40 where pane.results.hits.isEmpty { pump(0.05) }
    precondition(!pane.replacement.isHidden && pane.results.hits.count == 4)
    pane.table.selectRowIndexes(IndexSet(integer: 3), byExtendingSelection: false)
    pane.openSelected()
    pump(0.55)
    let selected = space.active!
    precondition(selected.url == note && selected.preview?.showing == false)
    precondition((selected.text.string as NSString).substring(with: selected.text.selectedRange()) == "rain")
    pane.dismiss()
    precondition(pane.isHidden && !space.sidebar.isHidden)
    try "改动后 rain".write(to: note, atomically: true, encoding: .utf8)
    let blocked = ProjectSearch.replace(matches.hits, with: "sun", protected: [file.path])
    precondition(blocked.skipped.count == 2 && blocked.count == 0)
    let report = ProjectSearch.replace(matches.hits, with: "sun", protected: [])
    precondition(report.written == [file] && report.count == 3 && report.skipped == [note])
    let saved = try String(contentsOf: file, encoding: .utf8)
    let untouched = try String(contentsOf: note, encoding: .utf8)
    precondition(saved == "const sun = 2\n// 🌧️ sun 与 sun\n" && untouched == "改动后 rain")
    pump(0.5)
    precondition(doc.text.string == saved && !doc.dirty)
    let huge = String(repeating: "rain ", count: 5001)
    let limited = search.scan(buffers: [file.path: huge], cancelled: { false })
    precondition(limited.truncated && limited.hits.count == 5000)
    print("Edit shortcuts, search scope, source navigation, replacement and conflict checks OK")
}
