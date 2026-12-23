import AppCore
import AppKit

enum Syntax {
    struct Span {
        let range: NSRange
        let rgb: Int
    }

    struct Result {
        let range: NSRange
        let spans: [Span]
        let tree: SyntaxTree?
    }

    private static let queue = DispatchQueue(label: "rain.syntax", qos: .userInitiated)
    private static var engines: [Grammar: TreeSyntax] = [:]

    static let maximumLength = 1_000_000

    static func highlight(_ source: @autoclosure () -> String, file: URL, starts: LineIndex, previous: SyntaxTree?,
                          edits: TextEdits, apply: @escaping (Result) -> Void) -> DispatchWorkItem? {
        let length = starts.length
        let clear = Result(range: NSRange(location: 0, length: length), spans: [], tree: nil)
        guard length > 0, length <= maximumLength, let grammar = Grammar(file: file) else {
            apply(clear)
            return nil
        }
        let snapshot = source()
        let work = DispatchWorkItem {
            if engines[grammar] == nil { engines[grammar] = TreeSyntax(grammar) }
            let result = engines[grammar]?.highlight(snapshot, starts: starts, previous: previous, edits: edits)
            DispatchQueue.main.async { apply(result ?? clear) }
        }
        queue.async(execute: work)
        return work
    }

    static func paint(_ result: Result, on layout: NSLayoutManager) {
        layout.removeTemporaryAttribute(.foregroundColor, forCharacterRange: result.range)
        var palette: [Int: NSColor] = [:]
        for span in result.spans {
            let color = palette[span.rgb] ?? NSColor(span.rgb)
            palette[span.rgb] = color
            layout.addTemporaryAttribute(.foregroundColor, value: color, forCharacterRange: span.range)
        }
    }
}
