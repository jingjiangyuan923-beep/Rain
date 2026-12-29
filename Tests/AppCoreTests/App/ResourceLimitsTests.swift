import AppCore
import Darwin
import Testing

@Suite struct ResourceLimitsTests {
    @Test func raisesLowSoftLimitUpToPreferredTargetUnderUnlimitedOrHighHardLimit() {
        let raisedUnlimited = ResourceLimits.targetOpenFileLimit(
            softLimit: 256,
            hardLimit: ResourceLimits.unlimited,
            desired: 8192,
            openMax: 10240
        )
        #expect(raisedUnlimited == 8192)

        // When desired exceeds Darwin's OPEN_MAX and hardLimit is unlimited/above OPEN_MAX, cap at OPEN_MAX.
        let cappedAtOpenMax = ResourceLimits.targetOpenFileLimit(
            softLimit: 256,
            hardLimit: ResourceLimits.unlimited,
            desired: 16384,
            openMax: 10240
        )
        #expect(cappedAtOpenMax == 10240)
    }

    @Test func respectsLowerHardLimitAndNeverLowersExistingSoftLimit() {
        let clampedToHard = ResourceLimits.targetOpenFileLimit(
            softLimit: 256,
            hardLimit: 4096,
            desired: 8192,
            openMax: 10240
        )
        #expect(clampedToHard == 4096)

        // Already equal or higher soft limits are left untouched.
        #expect(ResourceLimits.targetOpenFileLimit(softLimit: 8192, hardLimit: ResourceLimits.unlimited) == nil)
        #expect(ResourceLimits.targetOpenFileLimit(softLimit: 10240, hardLimit: ResourceLimits.unlimited) == nil)
        #expect(ResourceLimits.targetOpenFileLimit(softLimit: 4096, hardLimit: 4096) == nil)
    }
}
