import Foundation
import TreeSitter
import TreeSitterSwift
import TreeSitterPython
import TreeSitterJavaScript
import TreeSitterTypeScript
import TreeSitterTSX
import TreeSitterC
import TreeSitterCPP
import TreeSitterGo
import TreeSitterRust
import TreeSitterBash
import TreeSitterJSON

enum Grammar: String {
    case swift, python, javascript, typescript, tsx, c, cpp, go, rust, bash, json

    init?(file: URL) {
        switch file.pathExtension.lowercased() {
        case "swift": self = .swift
        case "py", "pyw", "pyi": self = .python
        case "js", "jsx", "mjs", "cjs": self = .javascript
        case "ts", "mts", "cts": self = .typescript
        case "tsx": self = .tsx
        case "c": self = .c
        case "cpp", "cc", "cxx", "h", "hpp", "hh", "hxx": self = .cpp
        case "go": self = .go
        case "rs": self = .rust
        case "bash", "sh", "zsh": self = .bash
        case "json", "jsonc", "jsonl": self = .json
        default:
            guard [".bashrc", ".bash_profile", ".zshrc", ".zprofile"].contains(file.lastPathComponent) else { return nil }
            self = .bash
        }
    }

    var language: OpaquePointer {
        switch self {
        case .swift: tree_sitter_swift()
        case .python: tree_sitter_python()
        case .javascript: tree_sitter_javascript()
        case .typescript: tree_sitter_typescript()
        case .tsx: tree_sitter_tsx()
        case .c: tree_sitter_c()
        case .cpp: tree_sitter_cpp()
        case .go: tree_sitter_go()
        case .rust: tree_sitter_rust()
        case .bash: tree_sitter_bash()
        case .json: tree_sitter_json()
        }
    }

    var queries: [String] {
        switch self {
        case .javascript: ["javascript", "jsx"]
        case .typescript: ["javascript", "typescript"]
        case .tsx: ["javascript", "typescript", "jsx"]
        case .cpp: ["c", "cpp"]
        default: [rawValue]
        }
    }
}

final class SyntaxTree {
    let grammar: Grammar
    let pointer: OpaquePointer
    let length: Int
    let starts: LineIndex

    init(_ grammar: Grammar, _ pointer: OpaquePointer, length: Int, starts: LineIndex) {
        self.grammar = grammar
        self.pointer = pointer
        self.length = length
        self.starts = starts
    }

    deinit { ts_tree_delete(pointer) }

    // AppKit uses UTF-16 code units. Tree-sitter uses bytes for both offsets and columns.
    static func point(_ position: Int, starts: LineIndex) -> TSPoint {
        let low = starts.row(at: position)
        return TSPoint(row: UInt32(low), column: UInt32((position - starts[low]) * 2))
    }

    func editedCopy(_ edits: TextEdits, length newLength: Int, starts newStarts: LineIndex) -> OpaquePointer? {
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

    func paintRange(after old: OpaquePointer?, edits: TextEdits) -> NSRange {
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

// Only accessed from the serial native highlighting queue.
final class TreeSyntax {
    private let parser: OpaquePointer
    private let query: HighlightQuery
    private let grammar: Grammar

    init?(_ grammar: Grammar) {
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

    func highlight(_ source: String, starts: LineIndex, previous: SyntaxTree?, edits: TextEdits) -> Syntax.Result? {
        let buffer = Array(source.utf16)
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
