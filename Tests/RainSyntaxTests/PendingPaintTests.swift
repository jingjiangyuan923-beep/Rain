import Foundation
import RainSyntax
import Testing

private func span(_ location: Int, _ length: Int, _ rgb: Int = 1) -> Syntax.Span {
    Syntax.Span(range: NSRange(location: location, length: length), rgb: rgb)
}

@Suite struct PendingPaintTests {
    @Test func takesOnlyIntersectingSpansOnce() {
        var pending = Syntax.PendingPaint()
        pending.replace(NSRange(location: 0, length: 100), with: [span(0, 5), span(40, 5), span(90, 5)])
        let hit = pending.take(NSRange(location: 38, length: 10))
        let again = pending.take(NSRange(location: 38, length: 10))
        let rest = pending.takeAll()
        #expect(hit == [span(40, 5)])
        #expect(again.isEmpty)
        #expect(rest == [span(0, 5), span(90, 5)])
        #expect(pending.isEmpty)
    }

    @Test func replaceKeepsOlderSpanPartsOutsideTheRange() {
        var pending = Syntax.PendingPaint()
        pending.replace(NSRange(location: 0, length: 100), with: [span(10, 30, 7)])
        pending.replace(NSRange(location: 20, length: 10), with: [span(22, 3, 9)])
        #expect(pending.spans == [span(10, 10, 7), span(30, 10, 7), span(22, 3, 9)])
    }

    @Test func shiftFollowsInsertionsAndDeletions() {
        var pending = Syntax.PendingPaint()
        pending.replace(NSRange(location: 0, length: 100), with: [span(0, 5), span(10, 10), span(50, 5)])
        // Insert 3 characters at 15, inside the second span.
        pending.shift(edited: NSRange(location: 15, length: 3), delta: 3)
        #expect(pending.spans == [span(0, 5), span(10, 13), span(53, 5)])
        // Delete 6 characters 2..<8: clips the first span and shifts the rest.
        pending.shift(edited: NSRange(location: 2, length: 0), delta: -6)
        #expect(pending.spans == [span(0, 2), span(4, 13), span(47, 5)])
    }

    @Test func shiftDropsSpansFullyReplaced() {
        var pending = Syntax.PendingPaint()
        pending.replace(NSRange(location: 0, length: 20), with: [span(5, 3)])
        pending.shift(edited: NSRange(location: 4, length: 1), delta: -4)
        #expect(pending.isEmpty)
    }

    @Test func typedTextBorrowsTheNeighbouringColor() {
        let text = "let value = 1" as NSString
        #expect(Syntax.colorSource(forInsertion: NSRange(location: 5, length: 1), in: text) == 4)
        #expect(Syntax.colorSource(forInsertion: NSRange(location: 4, length: 1), in: text) == 5)
        #expect(Syntax.colorSource(forInsertion: NSRange(location: 0, length: 0), in: text) == nil)
        let pasted = "a\nb c" as NSString
        #expect(Syntax.colorSource(forInsertion: NSRange(location: 0, length: 3), in: pasted) == nil)
    }
}
