@testable import Rain
import AppCore
import AppKit

func syntaxTests(in dir: URL) {
    let examples = [
        ("swift", "struct Demo { let n = 42 }", "struct"),
        ("py", "def twice(x): return 2 * x", "def"),
        ("js", "const x = 42", "const"),
        ("jsx", "const view = <div />", "div"),
        ("ts", "interface Point { x: number }", "interface"),
        ("tsx", "const view: JSX.Element = <div />", "div"),
        ("c", "int main(void) { return 42; }", "return"),
        ("cpp", "class Sample {};", "class"),
        ("go", "package main\nfunc main() {}", "func"),
        ("rs", "fn main() { let x = 42; }", "fn"),
        ("sh", "if true; then echo ok; fi", "then"),
        ("json", "{\"text\":true}", "text")
    ]
    func ready(_ doc: Document) {
        let end = Date().addingTimeInterval(4)
        while doc.lastPaintRange == nil && Date() < end { pump(0.005) }
        precondition(doc.lastPaintRange != nil)
    }
    func color(_ doc: Document, _ token: String) -> NSColor? {
        let index = (doc.text.string as NSString).range(of: token).location
        return doc.text.layoutManager!.temporaryAttribute(.foregroundColor, atCharacterIndex: index,
                                                          effectiveRange: nil) as? NSColor
    }
    for (ext, source, token) in examples {
        let doc = Document(dir.appendingPathComponent("syntax." + ext), content: source)
        ready(doc)
        precondition(color(doc, token) != nil, "Missing \(ext) highlighting")
        if ext == "json" { precondition(color(doc, token) == NSColor(0x86c7ff)) }
    }
    for ext in ["txt", "yaml", "css", "unknown"] {
        let doc = Document(dir.appendingPathComponent("syntax." + ext), content: "import var = 42")
        ready(doc)
        precondition(color(doc, "import") == nil && color(doc, "42") == nil)
    }

    let script = Document(dir.appendingPathComponent("same-node.js"), content: "const value = alpha;")
    ready(script)
    precondition(color(script, "alpha") == nil)
    script.text.insertText("UPPER", replacementRange: (script.text.string as NSString).range(of: "alpha"))
    ready(script)
    precondition(color(script, "UPPER") == NSColor(0xf4b77f))
    script.text.insertText("", replacementRange: NSRange(location: 0, length: script.text.string.utf16.count))
    ready(script)
    precondition(script.text.string.isEmpty)
    script.teardown()

    let source = (0..<5000).map { "export const fn\($0) = x => x + \($0);" }.joined(separator: "\n")
    let doc = Document(dir.appendingPathComponent("incremental.js"), content: source)
    defer { doc.teardown() }
    ready(doc)
    let marker = "export const fn2500"
    let middle = (source as NSString).range(of: marker).location
    let start = ProcessInfo.processInfo.systemUptime
    doc.text.insertText("// 中文🌧️\n", replacementRange: NSRange(location: middle, length: 0))
    ready(doc)
    let elapsed = ProcessInfo.processInfo.systemUptime - start
    precondition(doc.lastPaintRange!.length < 500 && doc.lastPaintRange!.location > 0)
    precondition(color(doc, "中文") == NSColor(0x8e99a8))
    precondition(color(doc, marker) == color(doc, "export const fn4999") && color(doc, marker) != nil)
    print("5,000-line edit: \(doc.lastPaintRange!) in \(Int(elapsed * 1000)) ms")

    // A burst of edits must use the last painted tree as its baseline.
    doc.text.insertText("/*", replacementRange: NSRange(location: middle, length: 0))
    let end = (doc.text.string as NSString).range(of: "export const fn3000").location
    doc.text.insertText("*/", replacementRange: NSRange(location: end, length: 0))
    ready(doc)
    precondition(color(doc, "export const fn2900") == NSColor(0x8e99a8))
    precondition(color(doc, "export const fn3000") == NSColor(0xc79af4))
    doc.text.insertText("", replacementRange: NSRange(location: end, length: 2))
    doc.text.insertText("", replacementRange: NSRange(location: middle, length: 2))
    ready(doc)
    precondition(color(doc, "export const fn2900") == NSColor(0xc79af4))
    precondition(color(doc, "中文") == NSColor(0x8e99a8))
    print("Native grammars, plain text, UTF-16 offsets, incremental paint and multiline edits OK")
}
