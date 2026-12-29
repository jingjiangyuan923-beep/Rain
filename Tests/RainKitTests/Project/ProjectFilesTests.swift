import Foundation
import RainKit
import Testing

@Suite struct ProjectFilesTests {
    @Test func projectFileDestinationValidation() throws {
        let parent = URL(fileURLWithPath: "/project", isDirectory: true)
        let valid = try ProjectFiles.destination(in: parent, name: "Note.md", folder: false)
        #expect(valid.path == "/project/Note.md")

        for bad in ["", "   ", ".", "..", "a/b", "a\0b"] {
            #expect(throws: ProjectFiles.Failure.self) {
                _ = try ProjectFiles.destination(in: parent, name: bad, folder: false)
            }
        }
        for hidden in [".git", ".build", ".DS_Store"] {
            #expect(throws: ProjectFiles.Failure.self) {
                _ = try ProjectFiles.destination(in: parent, name: hidden, folder: true)
            }
        }
    }

    @Test func copyDestinationIncrementsSuffixPreservingFileExtensions() throws {
        let parent = URL(fileURLWithPath: "/project", isDirectory: true)
        let file = URL(fileURLWithPath: "/incoming/笔记.md", isDirectory: false)
        var taken: Set<String> = ["/project/笔记.md"]

        let firstCopy = try ProjectFiles.copyDestination(for: file, folder: false, in: parent) {
            taken.contains($0.path)
        }
        #expect(firstCopy.path == "/project/笔记 副本.md")

        taken.insert(firstCopy.path)
        let secondCopy = try ProjectFiles.copyDestination(for: file, folder: false, in: parent) {
            taken.contains($0.path)
        }
        #expect(secondCopy.path == "/project/笔记 副本 2.md")

        // Dotted directory names keep their full name rather than splitting a fake extension.
        let dottedFolder = URL(fileURLWithPath: "/incoming/release-1.0", isDirectory: true)
        taken.insert("/project/release-1.0")
        let folderCopy = try ProjectFiles.copyDestination(for: dottedFolder, folder: true, in: parent) {
            taken.contains($0.path)
        }
        #expect(folderCopy.path == "/project/release-1.0 副本")
    }

    @Test func importPreviewsOnlyTheLatestSingleFileCopy() throws {
        let parent = URL(fileURLWithPath: "/project", isDirectory: true)
        let file = try ProjectFiles.destination(in: parent, name: "笔记 副本.md", folder: false)
        let folder = try ProjectFiles.destination(in: parent, name: "folder.pdf", folder: true)
        var imports = PendingImports()

        imports.begin(itemCount: 1)
        imports.begin(itemCount: 1)
        #expect(imports.finish(lastCopy: parent.appendingPathComponent("first.txt", isDirectory: false)) == nil)
        #expect(imports.isCopying)
        #expect(imports.finish(lastCopy: file) == file)
        #expect(!imports.isCopying)

        imports.begin(itemCount: 1)
        #expect(imports.finish(lastCopy: folder) == nil)
        imports.begin(itemCount: 2)
        #expect(imports.finish(lastCopy: file) == nil)
        imports.begin(itemCount: 1)
        #expect(imports.finish(lastCopy: nil) == nil)

        imports.begin(itemCount: 1)
        imports.cancelPreview()
        #expect(imports.finish(lastCopy: file) == nil)
        #expect(!imports.isCopying)
    }
}
