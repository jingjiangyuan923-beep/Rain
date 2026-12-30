@testable import AppCore
import Foundation
import Testing

@MainActor private final class Counter {
    var value = 0
}

/// Waits until every block already queued on the main queue has run.
@MainActor private func drainMainQueue() async {
    await withCheckedContinuation { continuation in
        DispatchQueue.main.async { continuation.resume() }
    }
}

@Suite @MainActor struct CoalescedMainSignalTests {
    @Test func burstFromBackgroundRunsOnce() async {
        let counter = Counter()
        let signal = CoalescedMainSignal { counter.value += 1 }
        await Task.detached {
            for _ in 0..<50 { signal.signal() }
        }.value
        await drainMainQueue()
        #expect(counter.value == 1)
    }

    @Test func signalsAfterDeliveryRunAgain() async {
        let counter = Counter()
        let signal = CoalescedMainSignal { counter.value += 1 }
        signal.signal()
        await drainMainQueue()
        signal.signal()
        signal.signal()
        await drainMainQueue()
        #expect(counter.value == 2)
    }
}
