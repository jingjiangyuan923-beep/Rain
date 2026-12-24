@testable import Rain
import Foundation
import Testing

@Test func gitStatusParsesPorcelainAndMergesIncrementally() {
    let root = URL(fileURLWithPath: "/repo", isDirectory: true)
    func porcelain(_ entries: [String]) -> Data {
        Data((entries.joined(separator: "\0") + "\0").utf8)
    }

    var status = GitStatus(
        data: porcelain([
            "## main...origin/main",
            " M src/a.swift",
            "UU src/b.swift",
            "R  src/new.swift", "src/old.swift",
            "!! build"
        ]),
        root: root
    )

    #expect(status.branch == "main")
    #expect(status.count == 3)
    #expect(status.change(at: "/repo/src/a.swift")?.badge == "M")
    #expect(status.change(at: "/repo/src/b.swift")?.badge == "!")
    #expect(status.change(at: "/repo/src/new.swift")?.badge == "R")
    // Conflict badge takes precedence on ancestor folder.
    #expect(status.change(at: "/repo/src")?.badge == "!")
    // Ignored directory applies to nested files.
    #expect(status.change(at: "/repo/build/output.o")?.isIgnored == true)

    // Resolving the conflict leaves src with the remaining modified/renamed badge.
    let delta = GitStatus(data: porcelain(["## main"]), root: root)
    let changed = status.merge(delta, paths: ["/repo/src/b.swift"], root: root)
    #expect(changed)
    #expect(status.count == 2)
    #expect(status.change(at: "/repo/src/b.swift") == nil)
    #expect(status.change(at: "/repo/src")?.badge != "!")
    #expect(status.change(at: "/repo/src") != nil)

    // Detached HEAD & initial branch normalization.
    let detached = GitStatus(data: porcelain(["## HEAD (no branch)"]), root: root)
    #expect(detached.branch == "HEAD")
    let initial = GitStatus(data: porcelain(["## No commits yet on dev"]), root: root)
    #expect(initial.branch == "dev")
}
