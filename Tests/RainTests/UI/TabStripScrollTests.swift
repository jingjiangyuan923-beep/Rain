@testable import Rain
import Testing

@MainActor @Suite struct TabStripScrollTests {
    @Test func notchedWheelLinesAreScaledToPoints() {
        let offset = Strip.scrolledOffset(0, delta: -1, precise: false, contentWidth: 1_000, visibleWidth: 400)
        #expect(offset == Strip.wheelLineStep)
    }

    @Test func trackpadDeltasAreUsedAsIs() {
        #expect(Strip.scrolledOffset(100, delta: 12, precise: true, contentWidth: 1_000, visibleWidth: 400) == 88)
    }

    @Test func offsetStaysWithinScrollableRange() {
        #expect(Strip.scrolledOffset(10, delta: 50, precise: true, contentWidth: 1_000, visibleWidth: 400) == 0)
        #expect(Strip.scrolledOffset(550, delta: -9, precise: false, contentWidth: 1_000, visibleWidth: 400) == 600)
        #expect(Strip.scrolledOffset(0, delta: -9, precise: false, contentWidth: 300, visibleWidth: 400) == 0)
    }
}
