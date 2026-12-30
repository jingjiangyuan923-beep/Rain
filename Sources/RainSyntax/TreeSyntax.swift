import AppCore
import AppKit
import Foundation
import TreeSitter

/// An immutable parse result together with the line index it was computed from.
///
/// The tree is never mutated after creation: incremental parsing edits a `ts_tree_copy`,
/// which Tree-sitter documents as safe to use from another thread. This makes it
/// safe to hand a tree back to the highlighting queue for the next parse.
package final class SyntaxTree: @unchecked Sendable {
    package let grammar: Grammar
    package let pointer: OpaquePointer
    package let length: Int
    package let starts: LineIndex

    package init(_ grammar: Grammar, _ pointer: OpaquePointer, length: Int, starts: LineIndex) {
        self.grammar = grammar
        self.pointer = pointer
        self.length = length
        self.starts = starts
    }

    deinit { ts_tree_delete(pointer) }

    // AppKit uses UTF-16 code units. Tree-sitter uses bytes for both offsets and columns.
    package static func point(_ position: Int, starts: LineIndex) -> TSPoint {
        let low = starts.row(at: position)
        return TSPoint(row: UInt32(low), column: UInt32((position - starts[low]) * 2))
    }

    package func editedCopy(_ edits: TextEdits, length newLength: Int, starts newStarts: LineIndex) -> OpaquePointer? {
        guard edits.prefix >= 0, edits.suffix >= 0, edits.prefix <= min(length, newLength),
              edits.suffix <= min(length, newLength) - edits.prefix,
              let copy = ts_tree_copy(pointer) else { return nil }
        let oldEnd = length - edits.suffix, newEnd = newLength - edits.suffix
        var edit = TSInputEdit(
            start_byte: UInt32(edits.prefix * 2), old_end_byte: UInt32(oldEnd * 2), new_end_byte: UInt32(newEnd * 2),
            start_point: Self.point(edits.prefix, starts: starts), old_end_point: Self.point(oldEnd, starts: starts),
            new_end_point: Self.point(newEnd, starts: newStarts)
        )
        ts_tree_edit(copy, &edit)
        return copy
    }

    package func paintRange(after old: OpaquePointer?, edits: TextEdits) -> NSRange {
        guard let old else { return NSRange(location: 0, length: length) }
        // Include text edits even when the syntactic structure did not change.
        var lower = edits.prefix, upper = length - edits.suffix
        var count: UInt32 = 0
        if let ranges = ts_tree_get_changed_ranges(old, pointer, &count) {
            defer { free(ranges) }
            for range in UnsafeBufferPointer(start: ranges, count: Int(count)) {
                lower = min(lower, Int(range.start_byte / 2))
                upper = max(upper, Int(range.end_byte / 2))
            }
        }
        let first = max(0, Int(Self.point(lower, starts: starts).row) - 1)
        let end = Int(Self.point(upper, starts: starts).row) + 2
        return NSRange(location: starts[first], length: (end < starts.count ? starts[end] : length) - starts[first])
    }
}

/// A parser and highlight query for one grammar. Only accessed from the serial highlighting queue.
package final class TreeSyntax {
    private let parser: OpaquePointer
    private let query: HighlightQuery
    private let grammar: Grammar

    package init?(_ grammar: Grammar) {
        guard let query = HighlightQuery(grammar), let parser = ts_parser_new() else { return nil }
        guard ts_parser_set_language(parser, grammar.language) else {
            ts_parser_delete(parser)
            return nil
        }
        self.parser = parser
        self.query = query
        self.grammar = grammar
    }

    deinit { ts_parser_delete(parser) }

    package func highlight(_ source: NSString, starts: LineIndex, previous: SyntaxTree?, edits: TextEdits) -> Syntax.Result? {
        // Copy UTF-16 code units in one call. Iterating a bridged String's UTF-16 view
        // costs a call per character, which dominated parsing time for large files.
        var buffer = [UInt16](repeating: 0, count: source.length)
        buffer.withUnsafeMutableBufferPointer { units in
            guard let base = units.baseAddress else { return }
            source.getCharacters(base, range: NSRange(location: 0, length: units.count))
        }
        let old = previous?.grammar == grammar ? previous?.editedCopy(edits, length: buffer.count, starts: starts) : nil
        defer { if let old { ts_tree_delete(old) } }
        let parsed = buffer.withUnsafeBytes {
            ts_parser_parse_string_encoding(parser, old, $0.baseAddress?.assumingMemoryBound(to: CChar.self),
                                            UInt32($0.count), TSInputEncodingUTF16LE)
        }
        guard let parsed else { return nil }
        let tree = SyntaxTree(grammar, parsed, length: buffer.count, starts: starts)
        let range = tree.paintRange(after: old, edits: edits)
        let spans = query.captures(in: range, tree: parsed, source: source)
        return Syntax.Result(range: range, spans: spans, tree: tree)
    }
}

/// Entry point for background syntax highlighting.
package enum Syntax {
    /// One colored range, in UTF-16 offsets of the highlighted text.
    package struct Span: Equatable, Sendable {
        package let range: NSRange
        package let rgb: Int

        package init(range: NSRange, rgb: Int) {
            self.range = range
            self.rgb = rgb
        }
    }

    /// The repaint range, its colored spans and the tree to reuse for the next incremental parse.
    package struct Result: Sendable {
        package let range: NSRange
        package let spans: [Span]
        package let tree: SyntaxTree?
    }

    /// An immutable copy of the editor text, handed to the highlighting queue. `NSString` is not
    /// `Sendable`, but callers pass a fresh immutable copy (see `highlight`) that nothing mutates.
    private struct Snapshot: @unchecked Sendable {
        let text: NSString
    }

    private static let queue = DispatchQueue(label: "rain.syntax", qos: .userInitiated)
    /// Parsers keep per-grammar state between runs. Confined to the serial `queue`, which is the
    /// only synchronization it needs; every access asserts that confinement.
    nonisolated(unsafe) private static var engines: [Grammar: TreeSyntax] = [:]

    /// Larger files are shown without highlighting.
    package static let maximumLength = 1_000_000

    /// Parses `source` on a serial background queue and delivers the result on the main actor.
    ///
    /// The autoclosure is only evaluated when the file is highlightable, so plain text and
    /// oversized files never pay for a snapshot. Pass an immutable copy of the editor text.
    /// The returned work item can be cancelled before it starts.
    @MainActor
    package static func highlight(
        _ source: @autoclosure () -> NSString,
        file: URL,
        starts: LineIndex,
        previous: SyntaxTree?,
        edits: TextEdits,
        apply: @escaping @MainActor (Result) -> Void
    ) -> DispatchWorkItem? {
        let length = starts.length
        let clear = Result(range: NSRange(location: 0, length: length), spans: [], tree: nil)
        guard length > 0, length <= maximumLength, let grammar = Grammar(file: file) else {
            apply(clear)
            return nil
        }
        let snapshot = Snapshot(text: source())
        let work = DispatchWorkItem {
            dispatchPrecondition(condition: .onQueue(queue))
            if engines[grammar] == nil { engines[grammar] = TreeSyntax(grammar) }
            let result = engines[grammar]?.highlight(snapshot.text, starts: starts, previous: previous, edits: edits)
            DispatchQueue.main.async { apply(result ?? clear) }
        }
        queue.async(execute: work)
        return work
    }

    /// Replaces the temporary foreground colors in `result.range`. Temporary attributes
    /// never touch the text storage, so painting does not register undo or edit events.
    @MainActor
    package static func paint(_ result: Result, on layout: NSLayoutManager) {
        layout.removeTemporaryAttribute(.foregroundColor, forCharacterRange: result.range)
        paint(result.spans, on: layout)
    }

    /// Adds the spans' colors without clearing first. Spans past the end of the text are skipped.
    @MainActor
    package static func paint(_ spans: [Span], on layout: NSLayoutManager) {
        let length = layout.textStorage?.length ?? 0
        var palette: [Int: NSColor] = [:]
        for span in spans where NSMaxRange(span.range) <= length {
            let color = palette[span.rgb] ?? NSColor(span.rgb)
            palette[span.rgb] = color
            layout.addTemporaryAttribute(.foregroundColor, value: color, forCharacterRange: span.range)
        }
    }
}
