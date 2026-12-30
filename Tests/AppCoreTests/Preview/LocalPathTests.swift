@testable import AppCore
import Foundation
import Testing

@Suite struct LocalPathTests {
    @Test func resolvesRelativeQuotedAndLineSuffixedPaths() {
        let existing: Set<String> = [
            "/work/README.md",
            "/work/docs/my notes.md",
            "/work/Sources/App.swift"
        ]
        let check: (String) -> Bool = { existing.contains($0) }

        #expect(LocalPath.resolve("README.md", directory: "/work", exists: check)?.path == "/work/README.md")
        #expect(LocalPath.resolve("'docs/my notes.md'", directory: "/work", exists: check)?.path == "/work/docs/my notes.md")
        #expect(LocalPath.resolve("docs/my\\ notes.md", directory: "/work", exists: check)?.path == "/work/docs/my notes.md")
        #expect(LocalPath.resolve("Sources/App.swift:42:10,", directory: "/work", exists: check)?.path == "/work/Sources/App.swift")
        #expect(LocalPath.resolve("file:///work/README.md", directory: "/tmp", exists: check)?.path == "/work/README.md")
        #expect(LocalPath.resolve("https://example.com/README.md", directory: "/work", exists: check) == nil)
        #expect(LocalPath.resolve("README.md\n", directory: "/work", exists: check)?.path == "/work/README.md")
        #expect(LocalPath.resolve("bad\u{0007}name", directory: "/work", exists: check) == nil)

        // Unquoted multi-word path found inside a terminal output line.
        let line = "open docs/my notes.md now"
        let offset = (line as NSString).range(of: "notes.md").location + 2
        #expect(LocalPath.find(in: line, offset: offset, directory: "/work", exists: check)?.path == "/work/docs/my notes.md")
    }
}
