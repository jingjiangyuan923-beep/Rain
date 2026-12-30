import Foundation
import RainKit
import Testing

@Suite struct ResizeThrottleTests {
    @Test func defersCallsInsideTheInterval() {
        var throttle = ResizeThrottle(interval: 0.06)
        let first = throttle.shouldApply(at: 1.0)
        let second = throttle.shouldApply(at: 1.03)
        let deferred = throttle.hasDeferred
        let third = throttle.shouldApply(at: 1.07)
        #expect(first)
        #expect(!second)
        #expect(deferred)
        #expect(third)
        #expect(!throttle.hasDeferred)
    }

    @Test func resetAppliesImmediately() {
        var throttle = ResizeThrottle(interval: 0.06)
        let first = throttle.shouldApply(at: 5)
        throttle.reset()
        let afterReset = throttle.shouldApply(at: 5.01)
        #expect(first)
        #expect(afterReset)
    }
}
