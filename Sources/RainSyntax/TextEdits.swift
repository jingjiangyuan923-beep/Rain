import Foundation

// The prefix and suffix are unchanged relative to the last save or paint.
// Length-changing edits shift the suffix but do not change its length.
package struct TextEdits: Sendable {
    package private(set) var prefix = Int.max
    package private(set) var suffix = Int.max
    private var latest = NSRange()

    package init() {}

    package mutating func include(_ range: NSRange, length: Int) {
        prefix = min(prefix, range.location)
        suffix = min(suffix, length - NSMaxRange(range))
        latest = range
    }

    package func differs(_ current: NSString, from saved: NSString) -> Bool {
        guard current.length == saved.length else { return true }
        guard prefix != Int.max else { return false }
        let changed = NSRange(location: prefix, length: current.length - suffix - prefix)
        func identical(_ range: NSRange) -> Bool {
            current.substring(with: range).utf16.elementsEqual(saved.substring(with: range).utf16)
        }
        if latest != changed && latest.length > 0 && !identical(latest) { return true }
        return !identical(changed)
    }
}
