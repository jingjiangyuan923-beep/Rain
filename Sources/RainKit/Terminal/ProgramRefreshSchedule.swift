import Foundation

/// Decides when to re-read a terminal's foreground program. Activity (output, input, a tab
/// switch) requests a check; requests coalesce so a burst of output costs one process-table
/// read, and consecutive checks stay at least `minimumInterval` apart.
package struct ProgramRefreshSchedule: Sendable {
    package let delay: TimeInterval
    package let minimumInterval: TimeInterval
    package private(set) var due: TimeInterval?
    private var lastCheck: TimeInterval?

    package init(delay: TimeInterval = 0.25, minimumInterval: TimeInterval = 1) {
        self.delay = delay
        self.minimumInterval = minimumInterval
    }

    /// Returns the uptime at which to run the check, or `nil` when one is already scheduled.
    package mutating func request(at now: TimeInterval) -> TimeInterval? {
        guard due == nil else { return nil }
        var at = now + delay
        if let lastCheck { at = max(at, lastCheck + minimumInterval) }
        due = at
        return at
    }

    /// Call when the scheduled timer fires; returns whether the check should run now.
    package mutating func fire(at now: TimeInterval) -> Bool {
        guard let due, now + 0.001 >= due else { return false }
        self.due = nil
        lastCheck = now
        return true
    }

    /// Drops a pending check (the console closed its last tab).
    package mutating func cancel() {
        due = nil
    }
}
