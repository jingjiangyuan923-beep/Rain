@testable import AppCore
import Testing

@Suite struct ShellPathTests {
    @Test func missingPathUsesTheSystemFallback() {
        #expect(ShellPath.merged(nil) == "/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin:/usr/local/bin")
    }

    @Test func keepsOrderAndDoesNotDuplicate() {
        let merged = ShellPath.merged("/usr/local/bin:/Users/me/bin:/usr/bin")
        #expect(merged == "/usr/local/bin:/Users/me/bin:/usr/bin:/opt/homebrew/bin")
    }

    @Test func dropsEmptyEntries() {
        #expect(ShellPath.merged("/usr/bin::/bin:") == "/usr/bin:/bin:/opt/homebrew/bin:/usr/local/bin")
    }
}
