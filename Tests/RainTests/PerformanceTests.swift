@testable import Rain
import AppKit
import Testing
import AppCore

// Opt in so normal tests never measure wall time under load.
@Test(.enabled(if: ProcessInfo.processInfo.environment["RAIN_BENCHMARK"] == "1"))
func performanceSamples() async throws {
    try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
        RunLoop.main.perform { continuation.resume(with: Result { try measureWorkloads() }) }
    }
}

private func measureWorkloads() throws {
    _ = NSApplication.shared
    let fm = FileManager.default
    let dir = fm.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent(UUID().uuidString, isDirectory: true)
    try fm.createDirectory(at: dir, withIntermediateDirectories: true)
    defer { try? fm.removeItem(at: dir) }
    func ms() -> Double { ProcessInfo.processInfo.systemUptime * 1000 }
    func report(_ label: String, _ values: [Double]) {
        let sorted = values.sorted()
        print(String(format: "BENCH %@ median %.2f ms p95 %.2f ms", label, sorted[sorted.count/2], sorted[Int(Double(sorted.count - 1)*0.95)]))
    }
    let previous = HighlightQuery.directory
    defer { HighlightQuery.directory = previous }
    let queryDir = dir.appendingPathComponent("queries", isDirectory: true)
    let prep = Process()
    prep.executableURL = URL(fileURLWithPath: "scripts/syntax-resources.sh")
    prep.arguments = [queryDir.path]
    try prep.run()
    prep.waitUntilExit()
    HighlightQuery.directory = queryDir
    for n in [5000, 12000, 100000] {
        let content = (0..<n).map { "export const fn\($0) = x => x + \($0);" }.joined(separator: "\n")
        let doc = Document(dir.appendingPathComponent("bench.js"), content: content)
        defer { doc.teardown() }
        func ready() {
            let start = ms()
            while doc.lastPaintRange == nil && ms()-start < 5000 { pump(0.0005) }
            precondition(doc.lastPaintRange != nil)
        }
        ready()
        var input = [Double](), total = [Double]()
        for i in 0..<24 {
            let pos = doc.starts[n/2] + 13
            let t = ms()
            doc.text.insertText(String(i%10), replacementRange: NSRange(location: pos, length: 1))
            let delta = ms()-t
            ready()
            if i > 2 { input.append(delta); total.append(ms()-t) }
        }
        report("input \(n)", input)
        if doc.starts.length <= Syntax.maximumLength { report("colored \(n)", total) }
    }
    let repo = dir.appendingPathComponent("project", isDirectory: true)
    for i in 0..<32 {
        let folder = repo.appendingPathComponent("d\(i)", isDirectory: true)
        try fm.createDirectory(at: folder, withIntermediateDirectories: true)
        for j in 0..<64 {
            let text = String(repeating: "let value = 1\n", count: 600) + (j % 8 == 0 ? "needle" : "")
            try text.write(to: folder.appendingPathComponent("\(j).txt"), atomically: false, encoding: .utf8)
        }
    }
    let search = ProjectSearch(root: repo, query: "needle", caseSensitive: true)
    var scans = [Double]()
    for _ in 0..<7 {
        let t = ms()
        let result = search.scan(buffers: [:], cancelled: { false })
        precondition(result.hits.count == 256)
        scans.append(ms()-t)
    }
    report("search 2048 files", Array(scans.dropFirst()))
    let git = Process()
    git.executableURL = URL(fileURLWithPath: "/usr/bin/git")
    git.arguments = ["-C", repo.path, "init", "-q"]
    try git.run()
    git.waitUntilExit()
    var statuses = [Double]()
    for _ in 0..<8 {
        let t = ms()
        precondition(GitStatus.read(at: repo)?.count == 2048)
        statuses.append(ms()-t)
    }
    report("git full", Array(statuses.dropFirst()))
    var partial = [Double]()
    for i in 0..<10 {
        let t = ms()
        precondition(GitStatus.read(at: repo, paths: ["d0/\(i).txt"])?.count == 1)
        partial.append(ms()-t)
    }
    report("git one file", partial)

    let large = dir.appendingPathComponent("large.txt")
    let line = String(repeating: "a", count: 127) + "\n"
    try String(repeating: line, count: 31 * 8192).write(to: large, atomically: false, encoding: .utf8)
    let start = ms()
    var opened: Document?
    Document.open(large) { opened = $0 }
    while opened == nil && ms() - start < 15000 { pump(0.005) }
    let doc = opened!
    defer { doc.teardown() }
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1100, height: 720),
                          styleMask: [.titled], backing: .buffered, defer: false)
    window.contentView = doc
    window.layoutIfNeeded()
    precondition(doc.starts.count == 31 * 8192 + 1)
    print("BENCH 31 MiB open + layout", Int(ms() - start), "ms")
    var edits = [Double]()
    for i in 0..<12 {
        let t = ms()
        doc.text.insertText(String(i % 10), replacementRange: NSRange(location: doc.starts[10] + 2, length: 1))
        edits.append(ms() - t)
    }
    report("31 MiB visible edit", Array(edits.dropFirst()))
    for _ in 0..<120 where doc.dirty { pump(0.05) }
    let saved = try readUTF8File(large, limit: TextLimits.source)
    precondition(!doc.dirty && saved == doc.text.string)
}
