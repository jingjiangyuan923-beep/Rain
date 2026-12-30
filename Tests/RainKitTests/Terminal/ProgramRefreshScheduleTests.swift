import Foundation
import RainKit
import Testing

@Suite struct ProgramRefreshScheduleTests {
    @Test func firstRequestWaitsForTheDelay() {
        var schedule = ProgramRefreshSchedule(delay: 0.25, minimumInterval: 1)
        let due = schedule.request(at: 10)
        let early = schedule.fire(at: 10.1)
        let onTime = schedule.fire(at: 10.25)
        #expect(due == 10.25)
        #expect(!early)
        #expect(onTime)
        #expect(schedule.due == nil)
    }

    @Test func burstsCoalesceIntoOneCheck() {
        var schedule = ProgramRefreshSchedule(delay: 0.25, minimumInterval: 1)
        let first = schedule.request(at: 0)
        let second = schedule.request(at: 0.1)
        let third = schedule.request(at: 0.2)
        #expect(first == 0.25)
        #expect(second == nil)
        #expect(third == nil)
    }

    @Test func checksStayAMinimumIntervalApart() {
        var schedule = ProgramRefreshSchedule(delay: 0.25, minimumInterval: 1)
        _ = schedule.request(at: 0)
        let fired = schedule.fire(at: 0.25)
        let next = schedule.request(at: 0.3)
        let later = schedule.request(at: 5)
        #expect(fired)
        #expect(next == 1.25)
        #expect(later == nil)
    }

    @Test func cancelAllowsAFreshRequest() {
        var schedule = ProgramRefreshSchedule(delay: 0.25, minimumInterval: 1)
        _ = schedule.request(at: 0)
        schedule.cancel()
        let stale = schedule.fire(at: 1)
        let fresh = schedule.request(at: 2)
        #expect(!stale)
        #expect(fresh == 2.25)
    }
}
