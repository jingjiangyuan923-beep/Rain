import AppKit
import JavaScriptCore

enum Syntax {
    private static let queue = DispatchQueue(label: "rain.syntax", qos: .userInitiated)
    private static var tokenize: JSValue?

    // Load shared resources on the main thread, then confine JavaScriptCore to the worker.
    static func highlight(_ source: String, file: URL, apply: @escaping ([Int]) -> Void) -> DispatchWorkItem? {
        guard !source.isEmpty, source.utf16.count <= 250_000,
              let script = AppResources.script(in: "Syntax", named: "highlight.js") else {
            apply([])
            return nil
        }
        let work = DispatchWorkItem {
            if tokenize == nil, let context = JSContext() {
                context.evaluateScript(script)
                tokenize = context.objectForKeyedSubscript("rainHighlight")
            }
            let args = [source, file.lastPathComponent.lowercased(), file.pathExtension.lowercased()]
            let spans = tokenize?.call(withArguments: args)?.toArray() as? [Int] ?? []
            DispatchQueue.main.async { apply(spans) }
        }
        queue.asyncAfter(deadline: .now() + 0.09, execute: work)
        return work
    }

    static func paint(_ spans: [Int], on layout: NSLayoutManager, length: Int) {
        layout.removeTemporaryAttribute(.foregroundColor, forCharacterRange: NSRange(location: 0, length: length))
        var palette: [Int: NSColor] = [:]
        for i in stride(from: 0, to: spans.count - 2, by: 3) {
            let range = NSRange(location: spans[i], length: spans[i + 1])
            let rgb = spans[i + 2]
            guard NSMaxRange(range) <= length else { continue }
            if palette[rgb] == nil { palette[rgb] = NSColor(rgb) }
            layout.addTemporaryAttribute(.foregroundColor, value: palette[rgb]!, forCharacterRange: range)
        }
    }
}
