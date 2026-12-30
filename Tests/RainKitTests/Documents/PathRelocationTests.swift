import Foundation
import RainKit
import Testing

@Suite struct PathRelocationTests {
    private let folder = URL(fileURLWithPath: "/work/project/src").pathComponents

    @Test func movesNestedItemsUnderTheDestination() {
        let file = URL(fileURLWithPath: "/work/project/src/ui/view.swift")
        let moved = PathRelocation.relocated(file, from: folder, to: URL(fileURLWithPath: "/work/project/lib"))
        #expect(moved?.path == "/work/project/lib/ui/view.swift")
    }

    @Test func renamingTheFolderItselfMapsToTheDestination() {
        let moved = PathRelocation.relocated(
            URL(fileURLWithPath: "/work/project/src"), from: folder, to: URL(fileURLWithPath: "/work/project/source"))
        #expect(moved?.path == "/work/project/source")
    }

    @Test func removedItemsAndSiblingPrefixesDoNotRelocate() {
        let file = URL(fileURLWithPath: "/work/project/src/main.swift")
        #expect(PathRelocation.relocated(file, from: folder, to: nil) == nil)
        let sibling = URL(fileURLWithPath: "/work/project/srcx/main.swift")
        #expect(!PathRelocation.contains(sibling, prefix: folder))
        #expect(PathRelocation.relocated(sibling, from: folder, to: URL(fileURLWithPath: "/tmp")) == nil)
    }
}
