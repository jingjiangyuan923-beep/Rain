import Foundation
import RainSyntax
import Testing

@Suite struct TextIndexTests {
    @Test func incrementalLineIndexMatchesFreshScanAcrossBlockBoundaries() {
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
            guard index.length == data.length, index.count == fresh.count else {
                Issue.record("Line index size diverged on edit \(i)")
                return
            }
            for row in 0..<fresh.count {
                guard index[row] == fresh[row], index.row(at: fresh[row]) == row else {
                    Issue.record("Line \(row) diverged on edit \(i)")
                    return
                }
            }
        }
    }

    @Test func textEditsTrackAndDetectRevertedChanges() {
        let saved: NSString = "🧭中文\nline\ntail"
        let current = NSMutableString(string: saved as String)
        var edits = TextEdits()
        func replace(_ old: String, _ new: String) {
            let range = current.range(of: old)
            current.replaceCharacters(in: range, with: new)
            edits.include(NSRange(location: range.location, length: new.utf16.count), length: current.length)
        }
        replace("中文", "汉字")
        #expect(edits.differs(current, from: saved))
        replace("tail", "last")
        replace("汉字", "中文")
        #expect(edits.differs(current, from: saved))
        replace("last", "tail")
        #expect(!edits.differs(current, from: saved))
        replace("🧭", "🌧️\n")
        #expect(edits.differs(current, from: saved))
        replace("🌧️\n", "🧭")
        #expect(!edits.differs(current, from: saved))
    }

    @Test func syntaxTreePointConvertsUTF16OffsetsToByteColumns() {
        let index = LineIndex("ab\n🧭x")
        let point = SyntaxTree.point(5, starts: index) // line 1: "🧭" (2 UTF-16 units) -> "x" at unit 2 -> byte 4
        #expect(point.row == 1)
        #expect(point.column == 4)
    }
}
