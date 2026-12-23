@testable import Rain
import AppKit
import SwiftTerm
import Testing

private weak var testWindow: NSWindow?

func pump(_ time:TimeInterval = 0.5) {
    RunLoop.main.run(until:Date().addingTimeInterval(time))
    testWindow?.contentView?.layoutSubtreeIfNeeded()
    testWindow?.displayIfNeeded()
}

// Enter from a run-loop callback, outside the main dispatch queue. The UI
// fixtures spin the run loop while waiting for main-queue file completions.
@Test func workspaceIntegration() async throws {
    try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
        RunLoop.main.perform {
            continuation.resume(with: Result { try runWorkspaceTests() })
        }
    }
}

private func runWorkspaceTests() throws {
    setbuf(stdout,nil)
    let app = NSApplication.shared
    app.setActivationPolicy(.prohibited)
    app.appearance = NSAppearance(named:.darkAqua)
    let window = NSWindow(contentRect:NSRect(x:0,y:0,width:1220,height:760),styleMask:[.titled],backing:.buffered,defer:false)
    testWindow = window
    if let suite = ProcessInfo.processInfo.environment["RAIN_TEST_SUITE"] {
        let expected = ProcessInfo.processInfo.environment["RAIN_EXPECTED_FOLDER"] ?? ""
        let restored = Workspace(preferences:UserDefaults(suiteName:suite)!)
        window.contentView = restored
        restored.restoreLastProject()
        RunLoop.main.run(until:Date().addingTimeInterval(0.5))
        precondition((restored.folder?.path ?? "") == expected)
        precondition((restored.console.folder?.path ?? "") == expected)
        precondition(restored.console.shells.count == 1 && restored.documents.isEmpty)
        restored.console.stopAll(quitting:true)
        return
    }
    let suite = "local.fan.rain.tests." + UUID().uuidString
    let preferences = UserDefaults(suiteName: suite)!
    defer { preferences.removePersistentDomain(forName: suite) }
    let space = Workspace(preferences: preferences)
    window.contentView = space
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString,isDirectory:true)
    let file = dir.appendingPathComponent("main.swift")
    let sub = dir.appendingPathComponent("Sources",isDirectory:true)
    try FileManager.default.createDirectory(at:sub,withIntermediateDirectories:true)
    defer { try? FileManager.default.removeItem(at:dir) }
    try "import AppKit\n".write(to:file,atomically:true,encoding:.utf8)
    try "Hello".write(to:sub.appendingPathComponent("README.md"),atomically:true,encoding:.utf8)
    // Exercise the same native queries that the release script ships.
    let syntax = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
    defer { try? FileManager.default.removeItem(at: syntax) }
    let prepare = Process()
    prepare.executableURL = URL(fileURLWithPath: "scripts/syntax-resources.sh")
    prepare.arguments = [syntax.path]
    try prepare.run()
    prepare.waitUntilExit()
    precondition(prepare.terminationStatus == 0)
    let previousDirectory = HighlightQuery.directory
    HighlightQuery.directory = syntax
    OfficeSession.backupDirectory = dir.appendingPathComponent(".rain-backups")
    defer {
        HighlightQuery.directory = previousDirectory
        OfficeSession.backupDirectory = nil
    }
    try optimizationTests(in: dir)
    try searchTests(in: dir)
    syntaxTests(in: dir)
    try highlightTests(in: dir, preferences: preferences)
    space.changeProject(dir)
    pump()
    func verifyToolbar() {
        let side = space.sideButton.frame, terminal = space.panelButton.frame
        precondition(side.maxX == space.bounds.width - 14 && terminal.maxX < side.minX)
        precondition(terminal.minX > space.folderButton.frame.maxX && side.midY == terminal.midY)
        precondition(space.sidebar.scroll.frame.minY == 39)
    }
    verifyToolbar()
    let tree = space.sidebar.tree
    tree.expandItem(tree.item(atRow:0))
    pump()
    print("tree",tree.frame,tree.tableColumns[0].width,tree.numberOfRows)
    for i in 0..<tree.numberOfRows {
        let v = tree.view(atColumn:0,row:i,makeIfNecessary:true)!
        precondition((v as? FileCell)?.textField?.frame.width ?? 0 > 100)
    }
    precondition(tree.numberOfRows == 3)
    precondition(tree.tableColumns[0].width >= 200)
    space.sideWidth = 175
    space.needsLayout = true
    pump()
    precondition(tree.tableColumns[0].width == 165)
    space.sideButton.performClick(nil)
    space.panelButton.performClick(nil)
    pump()
    space.sideButton.performClick(nil)
    space.panelButton.performClick(nil)
    pump()
    verifyToolbar()
    precondition(!space.sidebar.isHidden && !space.console.isHidden)
    space.openFile(file)
    pump()
    let doc = space.active!
    precondition(doc.base == "import AppKit\n")
    doc.text.insertText("// 保存测试",replacementRange:NSRange(location:0,length:0))
    precondition(doc.dirty)
    pump(1.3)
    precondition(!doc.dirty && doc.saveNotice == "已自动保存")
    print("automatic save completed")
    precondition((try? String(contentsOf:file,encoding:.utf8)) == "// 保存测试import AppKit\n")
    try "let version = 2".write(to:file,atomically:true,encoding:.utf8)
    pump()
    precondition(doc.text.string == "let version = 2" && !doc.dirty)
    doc.text.insertText("a",replacementRange:NSRange(location:0,length:0))
    try "let version = 3".write(to:file,atomically:true,encoding:.utf8)
    pump()
    pump(0.9)
    precondition(doc.conflict && doc.dirty && doc.text.string == "alet version = 2")
    precondition((try? String(contentsOf:file,encoding:.utf8)) == "let version = 3")
    print("saved, reloaded, conflict preserved")
    for _ in 1...3 { space.newShell() }
    pump(1)
    let shells = space.console.shells
    precondition(shells.count == 4)
    let pids = shells.compactMap { Child($0.process.shellPid) }
    precondition(pids.count == 4)
    for _ in 0..<20 {
        if shells.allSatisfy({ $0.foregroundProgram() == "zsh" }) { break }
        pump(0.2)
    }
    precondition(shells.allSatisfy { $0.foregroundProgram() == "zsh" })
    print("normal startup", shells.map { $0.name })
    terminalRenameTests(in: space.console)
    // Verify pipeline foreground detection after the group leader exits.
    shells[1].send(txt:"(true) | sleep 2\r")
    pump(0.9)
    precondition(shells[1].foregroundProgram() == "sleep")
    pump(1.6)
    precondition(shells[1].foregroundProgram() == "zsh")
    print("pipeline foreground OK")
    for (i,s) in shells.enumerated() {
        s.send(txt:"seq 1 12000; printf ok > rain-\(i).txt; sleep 30\r")
    }
    pump(2)
    for _ in 0..<30 {
        if tree.numberOfRows >= 7 { break }
        pump(0.2)
    }
    for i in 0...3 { precondition((try? String(contentsOf:dir.appendingPathComponent("rain-\(i).txt"),encoding:.utf8)) == "ok") }
    pump(1)
    precondition(shells.allSatisfy { $0.program == "sleep" })
    precondition(shells[0].name == "sleep 1")
    let children = pids.flatMap { $0.descendants }
    print("running",pids.count,"children",children.count,"files",tree.numberOfRows)
    precondition(children.count >= 4 && tree.numberOfRows >= 6)
    space.console.stopAll(quitting:true)
    pump()
    precondition((pids+children).allSatisfy { !$0.alive })
    print("four terminals in project, file changes, process cleanup OK")

    // Check project selection and restoration in distinct processes and an isolated preferences domain.
    let projectB = dir.appendingPathComponent("项目 B", isDirectory:true)
    try FileManager.default.createDirectory(at:projectB,withIntermediateDirectories:true)
    precondition(preferences.string(forKey:"lastFolder") == dir.path)
    // Finish the deliberate conflict fixture without invoking an interactive alert.
    doc.text.insertText(doc.base, replacementRange:NSRange(location:0,length:doc.text.string.utf16.count))
    precondition(!doc.dirty)
    space.close(doc)
    try projectWindowTests(in: dir, projectB: projectB, preferences: preferences)
    precondition(preferences.persistentDomain(forName:suite) as? [String:String] == ["lastFolder":projectB.path])
    preferences.synchronize()
    func verifyRelaunch(_ expected: String) throws {
        let child = Process()
        child.executableURL = URL(fileURLWithPath: CommandLine.arguments[0])
        child.arguments = Array(CommandLine.arguments.dropFirst())
        var env = ProcessInfo.processInfo.environment
        env["RAIN_TEST_SUITE"] = suite
        env["RAIN_EXPECTED_FOLDER"] = expected
        child.environment = env
        try child.run()
        child.waitUntilExit()
        precondition(child.terminationStatus == 0)
    }
    try verifyRelaunch(projectB.path)
    try FileManager.default.removeItem(at:projectB)
    try "regular file".write(to:projectB.deletingLastPathComponent().appendingPathComponent("项目 B"),atomically:true,encoding:.utf8)
    try verifyRelaunch("")
    print("A → B, relaunch B only, inaccessible directory → welcome OK")
    try previewTests(in:space,directory:dir)
    try explorerTests(in:space,directory:dir)

    try fileManagementTests(in: space, directory: dir)
}
