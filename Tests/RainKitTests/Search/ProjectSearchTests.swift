import AppCore
import Foundation
import os
import RainKit
import Testing

@Suite struct ProjectSearchTests {
    @Test func searchTextHandlesCaseSensitivityLineNumbersAndBoundedSnippets() {
        let url = URL(fileURLWithPath: "/project/Sources/Demo.swift", isDirectory: false)
        let longPrefix = String(repeating: "x", count: 45)
        let longSuffix = String(repeating: "y", count: 110)
        let source = "🧭Alpha\n\(longPrefix)alpha\(longSuffix)\nALPHA"

        let insensitive = ProjectSearch.searchText(source, url: url, query: "alpha", caseSensitive: false)
        #expect(insensitive.count == 3)
        #expect(insensitive.map(\.line) == [1, 2, 3])
        #expect(insensitive[0].matches(source))
        #expect(!insensitive[0].matches(source + "!"))

        // Second match sits inside a long line; snippet stays bounded to 28 prefix + match + 80 suffix UTF-16 units.
        let bounded = insensitive[1]
        #expect(bounded.snippet.utf16.count == 28 + 5 + 80)
        #expect((bounded.snippet as NSString).substring(with: bounded.highlight) == "alpha")

        let sensitive = ProjectSearch.searchText(source, url: url, query: "alpha", caseSensitive: true)
        #expect(sensitive.count == 1)
        #expect(sensitive[0].line == 2)
    }

    @Test func scanFilesPreservesTraversalOrderSkipsBinaryAndHonorsDirtyBuffers() {
        let root = URL(fileURLWithPath: "/project", isDirectory: true)
        let urls = (0..<24).map {
            URL(fileURLWithPath: String(format: "/project/file_%02d.swift", $0), isDirectory: false)
        }
        let binaryURL = urls[5]
        let hugeURL = urls[9]
        let brokenURL = urls[14]
        let dirtyURL = urls[3]

        var fixtures = [String: String]()
        for (i, url) in urls.enumerated() {
            fixtures[url.path] = "// header\nlet token = \"needle-\(i)\"\n"
        }
        let frozenFixtures = fixtures
        let search = ProjectSearch(root: root, query: "needle", caseSensitive: true)

        let results = search.scanFiles(
            urls,
            buffers: [dirtyURL.path: "needle\nneedle in unsaved buffer"],
            readFile: { url in
                if url == binaryURL { throw CocoaError(.fileReadInapplicableStringEncoding) }
                if url == hugeURL { throw CocoaError(.fileReadTooLarge) }
                if url == brokenURL { throw CocoaError(.fileReadNoPermission) }
                guard let text = frozenFixtures[url.path] else { throw CocoaError(.fileReadNoSuchFile) }
                return text
            }
        )

        #expect(results.unreadable == 1)
        #expect(!results.truncated)
        // 24 files minus binary, huge, and broken = 21 matching files; dirtyURL contributes 2 hits.
        #expect(results.files == 21)
        #expect(results.hits.count == 22)

        // Verify deterministic merge order across concurrent worker threads.
        var previousIndex = -1
        for hit in results.hits {
            let current = urls.firstIndex(of: hit.url) ?? -1
            #expect(current >= previousIndex)
            previousIndex = current
        }
        let dirtyHits = results.hits.filter { $0.url == dirtyURL }
        #expect(dirtyHits.map(\.line) == [1, 2])
    }

    @Test func replaceAppliesReviewedRangesBackToFrontAndSkipsChangedOrProtectedFiles() {
        let cleanURL = URL(fileURLWithPath: "/project/a.swift", isDirectory: false)
        let staleURL = URL(fileURLWithPath: "/project/b.swift", isDirectory: false)
        let dirtyURL = URL(fileURLWithPath: "/project/c.swift", isDirectory: false)

        var store: [String: String] = [
            cleanURL.path: "foo + foo * foo",
            staleURL.path: "foo",
            dirtyURL.path: "foo"
        ]
        let hits = ProjectSearch.searchText(store[cleanURL.path] ?? "", url: cleanURL, query: "foo", caseSensitive: true)
            + ProjectSearch.searchText("foo", url: staleURL, query: "foo", caseSensitive: true)
            + ProjectSearch.searchText("foo", url: dirtyURL, query: "foo", caseSensitive: true)

        // External edit invalidates staleURL's fingerprint before replacement runs.
        store[staleURL.path] = "foo // externally modified"

        let report = ProjectSearch.replace(
            hits,
            with: "barBaz",
            protected: [dirtyURL.path],
            isSymlink: { _ in false },
            isWritable: { _ in true },
            readFile: { url in
                guard let text = store[url.path] else { throw CocoaError(.fileReadNoSuchFile) }
                return text
            },
            writeFile: { updated, url in
                store[url.path] = updated
            }
        )

        #expect(report.count == 3)
        #expect(report.written == [cleanURL])
        #expect(report.skipped == [staleURL, dirtyURL])
        #expect(store[cleanURL.path] == "barBaz + barBaz * barBaz")
        #expect(store[staleURL.path] == "foo // externally modified")
        #expect(store[dirtyURL.path] == "foo")
    }
}
