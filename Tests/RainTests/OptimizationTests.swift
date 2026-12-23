@testable import Rain
import AppCore
import AppKit

func optimizationTests(in parent: URL) throws {
    let fm = FileManager.default
    let dir = parent.appendingPathComponent("perf-tests", isDirectory: true)
    try fm.createDirectory(at: dir, withIntermediateDirectories: true)
    defer { try? fm.removeItem(at: dir) }

    // Compare an edited index against a fresh scan across block boundaries.
    let data = NSMutableString(string: String(repeating: "abc\r\n", count: 2800))
    var index = LineIndex(data as String)
    var seed: UInt64 = 139
    func random(_ limit: Int) -> Int {
        seed = seed &* 6364136223846793005 &+ 1
        return Int(seed >> 32) % limit
    }
    for i in 0..<300 {
        let start = i == 0 ? 2560 : random(data.length + 1)
        let length = min(random(64), data.length - start)
        let part = ["", "\n", "a\nb", String(repeating: "x\n", count: 26), "汉字", "xyz"][random(6)]
        let added = part.utf16.count
        data.replaceCharacters(in: NSRange(location: start, length: length), with: part)
        index.update(data, range: NSRange(location: start, length: added), delta: added - length)
        let fresh = LineIndex(data as String)
        precondition(index.length == data.length && index.count == fresh.count)
        for row in 0..<fresh.count {
            precondition(index[row] == fresh[row] && index.row(at: fresh[row]) == row)
        }
    }
    let doc = Document(dir.appendingPathComponent("check.txt"), content: "🧭中文\nline\ntail")
    defer { doc.teardown() }
    func replace(_ old: String, _ new: String) {
        doc.text.insertText(new, replacementRange: (doc.text.string as NSString).range(of: old))
    }
    replace("中文", "汉字")
    precondition(doc.dirty)
    replace("tail", "last")
    replace("汉字", "中文")
    precondition(doc.dirty)
    replace("last", "tail")
    precondition(!doc.dirty)
    replace("🧭", "🌧️\n")
    precondition(doc.dirty && doc.starts.count == 4)
    replace("🌧️\n", "🧭")
    precondition(!doc.dirty && doc.starts.count == 3)

    let big = dir.appendingPathComponent("large.md")
    let content = String(repeating: "1234567890 abcdefghijklmnopqrstuvwxyz\n", count: 140000)
    try content.write(to: big, atomically: false, encoding: .utf8)
    precondition((try? readUTF8File(big)) == nil)
    var opened: Document?
    Document.open(big) { opened = $0 }
    for _ in 0..<100 where opened == nil { pump(0.05) }
    let large = opened!
    defer { large.teardown() }
    precondition(large.preview == nil && large.starts.count == 140001)
    precondition(large.text.layoutManager!.allowsNonContiguousLayout)
    large.text.insertText("修改\n", replacementRange: NSRange(location: large.starts[70000], length: 0))
    precondition(large.dirty && large.starts.count == 140002)
    for _ in 0..<100 where large.dirty { pump(0.05) }
    let saved = try readUTF8File(big, limit: TextLimits.source)
    precondition(!large.dirty && saved == large.text.string && saved.contains("修改\n"))
    large.text.insertText("draft", replacementRange: NSRange(location: 0, length: 0))
    try "external".write(to: big, atomically: true, encoding: .utf8)
    pump(1.3)
    precondition(large.dirty && large.conflict && large.text.string.hasPrefix("draft"))
    precondition((try? readUTF8File(big)) == "external")

    for i in 0..<220 {
        try "a\n中文 rain 🌧️ rain".write(to: dir.appendingPathComponent("\(i).txt"), atomically: false, encoding: .utf8)
    }
    let search = ProjectSearch(root: dir, query: "rain", caseSensitive: false)
    var batches = [Int]()
    let found = search.scan(buffers: [:], cancelled: { false }) { batches.append($0.hits.count) }
    precondition(found.files == 220 && found.hits.count == 440 && !found.truncated)
    precondition(!batches.isEmpty && batches[0] < found.hits.count && batches == batches.sorted())
    let paths = found.hits.map { $0.url.lastPathComponent }
    precondition(paths == paths.sorted() && found.hits.allSatisfy { $0.line == 2 })
    let limited = search.scan(buffers: [dir.appendingPathComponent("0.txt").path: String(repeating: "rain ", count: 4999)], cancelled: { false })
    precondition(limited.truncated && limited.hits.count == 5000 && limited.hits.last?.url.lastPathComponent == "1.txt")
    print("Incremental line offsets, dirty tracking, large file save/conflicts and ordered parallel search OK")
}
