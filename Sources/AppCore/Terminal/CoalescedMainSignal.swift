import Foundation
import os

/// Hops notifications from a background thread (the PTY reader) to the main actor. At most one
/// hop is pending at a time, so a burst of output batches schedules a single main-queue block.
package final class CoalescedMainSignal: Sendable {
    private let pending = OSAllocatedUnfairLock(initialState: false)
    private let action: @MainActor @Sendable () -> Void

    package init(_ action: @escaping @MainActor @Sendable () -> Void) {
        self.action = action
    }

    /// Safe from any thread.
    package func signal() {
        let schedule = pending.withLock { pending -> Bool in
            if pending { return false }
            pending = true
            return true
        }
        guard schedule else { return }
        DispatchQueue.main.async { [self] in
            pending.withLock { $0 = false }
            MainActor.assumeIsolated { action() }
        }
    }
}
