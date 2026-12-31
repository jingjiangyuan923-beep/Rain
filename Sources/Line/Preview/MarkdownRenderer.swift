import AppCore
import Foundation
import JavaScriptCore

enum MarkdownRenderer {
    private static let parserScript = try? Bundle.module.script("markdown-it.min", in: "Markdown")
    private static let renderScript = try? Bundle.module.script("render", in: "Markdown")
    static let queue = DispatchQueue(label: "Line.markdown", qos: .userInitiated)

    static func load(_ url: URL) throws -> (source: String, body: String) {
        let source = try readUTF8File(url)
        return (source, try render(source))
    }

    // Evaluate only the bundled parser. Pass document contents as data, never script.
    static func render(_ source: String) throws -> String {
        guard let parserScript, let renderScript, let context = JSContext() else { throw CocoaError(.fileNoSuchFile) }
        context.evaluateScript(parserScript)
        let parser = context.evaluateScript(renderScript)
        guard let result = parser?.invokeMethod("render", withArguments: [source]),
              result.isString, let html = result.toString() else { throw CocoaError(.fileReadCorruptFile) }
        return html
    }
}
