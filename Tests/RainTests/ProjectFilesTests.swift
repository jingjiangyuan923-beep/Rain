@testable import Rain
import Foundation
import Testing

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
