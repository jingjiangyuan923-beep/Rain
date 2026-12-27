import AppKit
@testable import Rain
import Testing

@MainActor
@Test func nestedEditorKeepsTextDragsAndDefersFileDrops() {
    let view = NSView()
    view.registerForDraggedTypes([.string, .html, .fileURL, .URL])
    EditorPane.deferFileDrops(in: view)
    #expect(view.registeredDraggedTypes.contains(.string))
    #expect(view.registeredDraggedTypes.contains(.html))
    #expect(!view.registeredDraggedTypes.contains(.fileURL))
    #expect(!view.registeredDraggedTypes.contains(.URL))
}

@MainActor
@Test func editorAcceptsOneLocalFile() {
    let board = NSPasteboard.withUniqueName()
    defer { board.releaseGlobally() }
    let file = URL(fileURLWithPath: "/Users/test/Desktop/项目 说明.md", isDirectory: false)
    board.writeObjects([file as NSURL])
    #expect(EditorPane.droppedFile(from: board) == file)

    board.clearContents()
    board.writeObjects([file as NSURL, URL(fileURLWithPath: "/other.png", isDirectory: false) as NSURL])
    #expect(EditorPane.droppedFile(from: board) == nil)

    board.clearContents()
    board.writeObjects([URL(fileURLWithPath: "/folder.pdf", isDirectory: true) as NSURL])
    #expect(EditorPane.droppedFile(from: board) == nil)

    board.clearContents()
    board.writeObjects([URL(string: "https://example.com/file.pdf")! as NSURL])
    #expect(EditorPane.droppedFile(from: board) == nil)

    board.clearContents()
    board.setString(file.path, forType: .string)
    #expect(EditorPane.droppedFile(from: board) == nil)
}
