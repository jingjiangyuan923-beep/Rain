import Foundation
import TreeSitter

/// Runs a grammar's highlight queries on an updated tree, keeping matches that
/// start outside the repaint region (for example a multiline comment).
///
/// Instances are confined to the serial highlighting queue in `Syntax`.
package final class HighlightQuery {
    /// The `.scm` query files are copied into the app bundle by the build script.
    package static let directory = Bundle.main.resourceURL?.appendingPathComponent("NativeSyntax")
    private let query: OpaquePointer
    private var colors = [UInt32: Int]()
    private var genericString: UInt32?
    private var conditions = [UInt16: NSRegularExpression]()

    private static func color(_ name: String) -> Int? {
        switch name {
        case "string.special.key", "property", "variable.member": return 0x86c7ff
        case "variable.builtin", "function.builtin", "escape", "string.escape", "string.regexp": return 0x70d0d9
        case "embedded": return 0xe2e6ed
        case "punctuation.special": return 0x7ddbcf
        default: break
        }
        switch name.split(separator: ".").first {
        case "keyword", "attribute": return 0xc79af4
        case "type", "constructor": return 0xf2cc88
        case "number", "constant", "boolean": return 0xf4b77f
        case "operator": return 0x7ddbcf
        case "function": return 0x79baff
        case "comment": return 0x8e99a8
        case "string": return 0xa2d48b
        case "tag": return 0xf08088
        default: return nil
        }
    }

    package init?(_ grammar: Grammar) {
        var rules = ""
        for name in grammar.queries {
            guard let url = Self.directory?.appendingPathComponent(name + ".scm"),
                  let text = try? String(contentsOf: url, encoding: .utf8) else { return nil }
            rules += text + "\n"
        }
        var offset: UInt32 = 0, error = TSQueryErrorNone
        guard let query = ts_query_new(grammar.language, rules, UInt32(rules.utf8.count), &offset, &error) else {
            NSLog("Rain: invalid %@ highlight query at byte %u", grammar.rawValue, offset)
            return nil
        }
        self.query = query
        var size: UInt32 = 0
        for id in 0..<ts_query_capture_count(query) {
            let name = String(cString: ts_query_capture_name_for_id(query, id, &size))
            if name == "string" { genericString = id }
            colors[id] = Self.color(name)
        }

        // The C query cursor leaves text predicates to the caller. These grammars
        // use match? and eq? on single captures for builtins and type names.
        for pattern in 0..<ts_query_pattern_count(query) {
            guard let steps = ts_query_predicates_for_pattern(query, pattern, &size), size >= 4 else { continue }
            func string(_ index: Int) -> String {
                var length: UInt32 = 0
                return String(cString: ts_query_string_value_for_id(query, steps[index].value_id, &length))
            }
            let op = string(0)
            guard op == "match?" || op == "eq?" else { continue }
            let value = string(2)
            let regex = op == "match?" ? value : "^" + NSRegularExpression.escapedPattern(for: value) + "$"
            conditions[UInt16(pattern)] = try? NSRegularExpression(pattern: regex)
        }
    }

    deinit { ts_query_delete(query) }

    package func captures(in range: NSRange, tree: OpaquePointer, source: NSString) -> [Syntax.Span] {
        guard range.length > 0, let cursor = ts_query_cursor_new() else { return [] }
        defer { ts_query_cursor_delete(cursor) }
        ts_query_cursor_set_byte_range(cursor, UInt32(range.location * 2), UInt32(NSMaxRange(range) * 2))
        ts_query_cursor_exec(cursor, query, ts_tree_root_node(tree))
        var spans = [Syntax.Span]()
        let text = source as String
        var match = TSQueryMatch()
        var index: UInt32 = 0
        while ts_query_cursor_next_capture(cursor, &match, &index) {
            let capture = match.captures[Int(index)]
            guard let rgb = colors[capture.index] else { continue }
            let start = Int(ts_node_start_byte(capture.node) / 2)
            let end = Int(ts_node_end_byte(capture.node) / 2)
            let full = NSRange(location: start, length: end - start)
            let clipped = NSIntersectionRange(full, range)
            guard clipped.length > 0 else { continue }
            if let condition = conditions[match.pattern_index],
               condition.firstMatch(in: text, range: full) == nil { continue }
            // A JSON key is captured both as a key and as a generic string.
            if spans.last?.range == clipped {
                if capture.index == genericString { continue }
                spans.removeLast()
            }
            spans.append(Syntax.Span(range: clipped, rgb: rgb))
        }
        return spans
    }
}
