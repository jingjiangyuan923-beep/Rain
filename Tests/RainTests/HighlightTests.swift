@testable import Rain
import AppKit

private func awaitHighlight(_ ready: () -> Bool) {
    for _ in 0..<100 {
        if ready() { return }
        pump(0.05)
    }
    precondition(ready(), "Timed out waiting for highlighting")
}

func highlightTests(in directory: URL, preferences: UserDefaults) throws {
    let fm = FileManager.default
    let parent = directory.resolvingSymlinksInPath().appendingPathComponent("workspaces", isDirectory: true)
    let repo = parent.appendingPathComponent("示例 项目", isDirectory: true)
    let src = repo.appendingPathComponent("Sources", isDirectory: true)
    try fm.createDirectory(at: src, withIntermediateDirectories: true)
    defer { try? fm.removeItem(at: parent) }
    func git(_ args: String...) throws {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/git")
        process.arguments = ["-C", repo.path, "-c", "user.name=Test", "-c", "user.email=test@example.invalid",
                             "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null"] + args
        process.environment = ["PATH": "/usr/bin:/bin", "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_CONFIG_NOSYSTEM": "1"]
        try process.run()
        process.waitUntilExit()
        precondition(process.terminationStatus == 0)
    }
    let file = src.appendingPathComponent("main.swift")
    let added = repo.appendingPathComponent("new.py")
    let moved = repo.appendingPathComponent("文件 name.js")
    let modules = repo.appendingPathComponent("node_modules", isDirectory: true)
    let dependency = modules.appendingPathComponent("index.js")
    let log = repo.appendingPathComponent("debug.log")
    try git("init", "-q", "-b", "feature/highlight")
    try "node_modules/\n*.log\n".write(to: repo.appendingPathComponent(".gitignore"), atomically: true, encoding: .utf8)
    try fm.createDirectory(at: modules, withIntermediateDirectories: true)
    try "export default 42".write(to: dependency, atomically: true, encoding: .utf8)
    try "testing".write(to: log, atomically: true, encoding: .utf8)
    try "import AppKit\n".write(to: file, atomically: true, encoding: .utf8)
    try "const x = 1".write(to: repo.appendingPathComponent("a.js"), atomically: true, encoding: .utf8)
    try "temp".write(to: repo.appendingPathComponent("remove.txt"), atomically: true, encoding: .utf8)
    try git("add", ".")
    try git("commit", "-qm", "fixture")
    try git("mv", "a.js", moved.lastPathComponent)
    try fm.removeItem(at: repo.appendingPathComponent("remove.txt"))
    try "def greet():\n    return 42 # hi".write(to: added, atomically: true, encoding: .utf8)
    let source = """
    import Foundation

    /* 注释
       let count = 0 */
    struct Message {
        let text = "你好 🌧️ // Rain"
        let count: Int = 42
    }
    """
    try source.write(to: file, atomically: true, encoding: .utf8)
    let snapshot = GitStatus.read(at: repo)!
    precondition(snapshot.branch == "feature/highlight" && snapshot.count == 4)
    precondition(snapshot.change(at: modules.path)?.isIgnored == true)
    precondition(snapshot.change(at: dependency.path)?.isIgnored == true)
    precondition(snapshot.change(at: log.path)?.isIgnored == true)
    precondition(snapshot.change(at: modules.path + "-other") == nil)
    precondition(snapshot.changes[moved.path]?.badge == "R" && snapshot.changes[added.path]?.badge == "?")
    precondition(snapshot.changes[file.path]?.code == " M" && snapshot.changes[src.path]?.badge == "M")
    precondition(snapshot.changes[repo.appendingPathComponent("remove.txt").path]?.badge == "D")
    let conflict = GitStatus(data: Data("UU Sources/main.swift\0".utf8), root: repo)
    precondition(conflict.changes[src.path]?.badge == "!")

    let host = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1060, height: 540),
                        styleMask: [.titled], backing: .buffered, defer: false)
    let work = Workspace(preferences: preferences)
    host.contentView = work
    defer { work.shutdown() }
    work.changeProject(parent)
    work.console.isHidden = true
    let sidebar = work.sidebar, tree = sidebar.tree
    awaitHighlight { tree.numberOfRows == 1 }
    tree.expandItem(tree.item(atRow: 0))
    func row(_ url: URL) -> Int {
        (0..<tree.numberOfRows).first { (tree.item(atRow: $0) as? Entry)?.url.path == url.path }!
    }
    awaitHighlight { tree.numberOfRows == 7 && sidebar.git.change(for: file)?.badge == "M" }
    tree.expandItem(tree.item(atRow: row(src)))
    tree.expandItem(tree.item(atRow: row(modules)))
    awaitHighlight { tree.numberOfRows == 9 }
    func cell(_ index: Int) -> FileCell {
        tree.view(atColumn: 0, row: index, makeIfNecessary: true) as! FileCell
    }
    for item in [modules, dependency, log] {
        let ignored = cell(row(item))
        precondition(ignored.badge.isHidden && ignored.textField?.textColor == NSColor.dim)
        precondition(ignored.toolTip?.contains("已忽略") == true)
    }
    precondition(cell(row(src)).badge.stringValue == "●" && cell(row(file)).badge.stringValue == "M")
    let newRow = row(added)
    precondition(cell(newRow).badge.stringValue == "?" && cell(newRow).toolTip?.contains("未跟踪") == true)
    work.openFile(file)
    awaitHighlight { work.active != nil }
    let doc = work.active!
    func color(_ doc: Document, _ token: String) -> NSColor? {
        let index = (doc.text.string as NSString).range(of: token).location
        return doc.text.layoutManager!.temporaryAttribute(.foregroundColor, atCharacterIndex: index,
                                                          effectiveRange: nil) as? NSColor
    }
    awaitHighlight { color(doc, "import") != nil }
    precondition(color(doc, "let count = 0") == color(doc, "注释"))
    precondition(color(doc, "// Rain") != color(doc, "注释") && color(doc, "// Rain") != nil)
    precondition(color(doc, "42") != nil && color(doc, "42") != color(doc, "import"))
    precondition(!doc.dirty && doc.text.string == source && work.status.stringValue.contains("feature/highlight"))
    precondition(work.tabs.tab(at: 0)?.choose.toolTip?.contains("未暂存") == true)
    let py = Document(added, content: try String(contentsOf: added, encoding: .utf8))
    awaitHighlight { color(py, "def") != nil }
    precondition(color(py, "# hi") == color(doc, "注释") && color(py, "42") == color(doc, "42"))
    host.displayIfNeeded()
    let rep = work.bitmapImageRepForCachingDisplay(in: work.bounds)!
    work.cacheDisplay(in: work.bounds, to: rep)
    try rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: ".build/highlight.png"))

    try git("add", ".")
    awaitHighlight { sidebar.git.change(for: added)?.code == "A " && sidebar.git.change(for: file)?.code == "M " }
    precondition(cell(newRow).badge.stringValue == "A")
    try git("commit", "-qm", "clean")
    awaitHighlight { sidebar.git.status(for: file)?.count == 0 }
    precondition(cell(row(file)).badge.isHidden && cell(row(file)).textField?.textColor == NSColor.fg)
    precondition(cell(row(modules)).textField?.textColor == NSColor.dim && cell(0).badge.isHidden)
    precondition(work.tabs.tab(at: 0)?.choose.toolTip == file.path)
    let literal = src.appendingPathComponent("[1].txt")
    let sibling = src.appendingPathComponent("1.txt")
    try "test".write(to: literal, atomically: false, encoding: .utf8)
    try "other".write(to: sibling, atomically: false, encoding: .utf8)
    awaitHighlight { sidebar.git.status(for: file)?.count == 2 }
    let partial = GitStatus.read(at: repo, paths: ["Sources/[1].txt"])!
    precondition(partial.count == 1 && partial.changes[literal.path]?.badge == "?")
    try fm.removeItem(at: literal)
    awaitHighlight { sidebar.git.status(for: file)?.count == 1 }
    precondition(sidebar.git.change(for: src)?.badge == "?" && sidebar.git.change(for: sibling) != nil)
    try fm.removeItem(at: sibling)
    awaitHighlight { sidebar.git.status(for: file)?.count == 0 }
    precondition(sidebar.git.change(for: src) == nil)
    sidebar.show(parent)
    precondition(sidebar.git.status(for: file) == nil)
    print("Offline syntax colors, nested Git repositories, file badges and live staging/commit refresh OK")
}
