import Foundation

extension Syntax {
    /// Highlight spans received but not yet painted. Large results are painted as their text
    /// scrolls into view; edits shift the remaining spans so they stay on the right characters.
    package struct PendingPaint: Sendable {
        package private(set) var spans: [Span] = []

        package init() {}

        package var isEmpty: Bool { spans.isEmpty }

        /// Replaces everything inside `range` with `newSpans`, keeping the parts of older spans outside it.
        package mutating func replace(_ range: NSRange, with newSpans: [Span]) {
            let lower = range.location, upper = NSMaxRange(range)
            spans = spans.flatMap { span -> [Span] in
                let s = span.range.location, e = NSMaxRange(span.range)
                guard s < upper, e > lower else { return [span] }
                var kept: [Span] = []
                if s < lower { kept.append(Span(range: NSRange(location: s, length: lower - s), rgb: span.rgb)) }
                if e > upper { kept.append(Span(range: NSRange(location: upper, length: e - upper), rgb: span.rgb)) }
                return kept
            }
            spans.append(contentsOf: newSpans.filter { $0.range.length > 0 })
        }

        /// Removes and returns the spans that intersect `range`.
        package mutating func take(_ range: NSRange) -> [Span] {
            let lower = range.location, upper = NSMaxRange(range)
            var taken: [Span] = []
            spans.removeAll { span in
                let hit = span.range.location < upper && NSMaxRange(span.range) > lower
                if hit { taken.append(span) }
                return hit
            }
            return taken
        }

        package mutating func takeAll() -> [Span] {
            defer { spans = [] }
            return spans
        }

        /// Applies a text edit. `edited` is the changed range in the new text, `delta` its change in length.
        /// A span that encloses the edit grows or shrinks with it; spans cut by the edit are clipped.
        package mutating func shift(edited: NSRange, delta: Int) {
            guard !spans.isEmpty else { return }
            let start = edited.location, newEnd = NSMaxRange(edited), oldEnd = newEnd - delta
            spans = spans.compactMap { span in
                let s = span.range.location, e = NSMaxRange(span.range)
                if e <= start { return span }
                if s >= oldEnd { return Span(range: NSRange(location: s + delta, length: e - s), rgb: span.rgb) }
                let lower = s < start ? s : newEnd
                let upper = e > oldEnd ? e + delta : (s < start ? start : newEnd)
                guard upper > lower else { return nil }
                return Span(range: NSRange(location: lower, length: upper - lower), rgb: span.rgb)
            }
        }
    }

    /// The character whose color freshly typed text borrows until the next highlight pass:
    /// the one before the insertion, else the one after it. Multi-line or long inserts (pastes)
    /// wait for the parser instead.
    package static func colorSource(forInsertion range: NSRange, in text: NSString) -> Int? {
        guard range.length > 0, range.length <= 64, NSMaxRange(range) <= text.length else { return nil }
        guard !text.substring(with: range).contains(where: \.isNewline) else { return nil }
        func isInk(_ index: Int) -> Bool {
            guard index >= 0, index < text.length, let scalar = Unicode.Scalar(text.character(at: index)) else {
                return false
            }
            return !CharacterSet.whitespacesAndNewlines.contains(scalar)
        }
        if isInk(range.location - 1) { return range.location - 1 }
        if isInk(NSMaxRange(range)) { return NSMaxRange(range) }
        return nil
    }
}
