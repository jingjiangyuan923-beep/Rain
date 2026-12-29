import Foundation
import RainKit
import Testing

@Suite struct GitStatusTests {
    private static let root = URL(fileURLWithPath: "/repo", isDirectory: true)

    private func porcelain(_ entries: [String]) -> Data {
        Data((entries.joined(separator: "\0") + "\0").utf8)
    }

    @Test func parsesPorcelainAndMergesAncestorHistogramsIncrementally() {
        var status = GitStatus(
            data: porcelain([
                "## main...origin/main",
                " M src/a.swift",
                "UU src/b.swift",
                "R  src/new.swift", "src/old.swift",
                "!! build"
            ]),
            root: Self.root
        )

        #expect(status.branch == "main")
        #expect(status.count == 3)
        #expect(status.change(at: "/repo/src/a.swift")?.badge == "M")
        #expect(status.change(at: "/repo/src/b.swift")?.badge == "!")
        #expect(status.change(at: "/repo/src/new.swift")?.badge == "R")
        // Conflict badge takes precedence on the ancestor folder.
        #expect(status.change(at: "/repo/src")?.badge == "!")
        // Ignored directory applies to nested descendants.
        #expect(status.change(at: "/repo/build/output.o")?.isIgnored == true)

        // Resolving the conflict leaves src with the remaining modified/renamed badge.
        let delta = GitStatus(data: porcelain(["## main"]), root: Self.root)
        let changed = status.merge(delta, paths: ["/repo/src/b.swift"], root: Self.root)
        #expect(changed)
        #expect(status.count == 2)
        #expect(status.change(at: "/repo/src/b.swift") == nil)
        #expect(status.change(at: "/repo/src")?.badge != "!")
        #expect(status.change(at: "/repo/src") != nil)

        // Merging an unchanged path reports no visible difference.
        let unchanged = status.merge(delta, paths: ["/repo/src/b.swift"], root: Self.root)
        #expect(!unchanged)
    }

    @Test func normalizesDetachedAndUnbornBranchHeaders() {
        let detached = GitStatus(data: porcelain(["## HEAD (no branch)"]), root: Self.root)
        #expect(detached.branch == "HEAD")

        let noCommits = GitStatus(data: porcelain(["## No commits yet on dev"]), root: Self.root)
        #expect(noCommits.branch == "dev")

        let initial = GitStatus(data: porcelain(["## Initial commit on trunk...origin/trunk"]), root: Self.root)
        #expect(initial.branch == "trunk")
    }

    @Test func toleratesEmptyAndTruncatedPorcelainRecordsWithoutForceUnwraps() {
        let malformed = Data([0, 65, 0, 77, 32, 0, 63, 63, 32, 0]) // "", "A", "M ", "?? "
        let status = GitStatus(data: malformed, root: Self.root)
        #expect(status.count == 0)
        #expect(status.changes.isEmpty)

        // Unusual short or blank status codes never trap when computing badges or tooltips.
        for code in ["", " ", "  ", "M", "M ", " M", "MM", "AA", "??", "!!"] {
            let change = GitChange(code: code)
            _ = change.badge
            _ = change.detail
        }
    }

    @Test func formatsBadgesAndLocalizedChangeDetails() {
        #expect(GitChange.ignored.badge.isEmpty)
        #expect(GitChange.ignored.detail == "已忽略")

        let untracked = GitChange(code: "??")
        #expect(untracked.badge == "?")
        #expect(untracked.detail == "未跟踪")

        for conflict in ["DD", "AU", "UD", "UA", "DU", "AA", "UU"] {
            let change = GitChange(code: conflict)
            #expect(change.badge == "!")
            #expect(change.detail == "合并冲突")
        }

        let stagedOnly = GitChange(code: "A ")
        #expect(stagedOnly.badge == "A")
        #expect(stagedOnly.detail == "已暂存 · 新增")

        let both = GitChange(code: "MM")
        #expect(both.badge == "M")
        #expect(both.detail == "已暂存 · 修改，未暂存 · 修改")
    }
}
