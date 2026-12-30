import Foundation

/// Rate-limits a live resize. A call inside `interval` of the last applied one is deferred;
/// the caller applies the final size once the interval passes or the drag ends.
package struct ResizeThrottle: Sendable {
    package let interval: TimeInterval
    private var lastApplied: TimeInterval?
    package private(set) var hasDeferred = false

    package init(interval: TimeInterval) {
        self.interval = interval
    }

    package mutating func shouldApply(at now: TimeInterval) -> Bool {
        if let lastApplied, now - lastApplied < interval {
            hasDeferred = true
            return false
        }
        lastApplied = now
        hasDeferred = false
        return true
    }

    package mutating func reset() {
        lastApplied = nil
        hasDeferred = false
    }
}
