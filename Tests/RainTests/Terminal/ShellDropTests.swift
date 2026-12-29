import AppKit
@testable import Rain
import Testing

@Suite struct ShellDropTests {
    @MainActor
    @Test func shellAcceptsDesktopFileURLsAndProjectTreeDrops() throws {
        #expect(Shell.draggedTypes.contains(.fileURL))
        for promiseType in NSFilePromiseReceiver.readableDraggedTypes {
            #expect(Shell.draggedTypes.contains(NSPasteboard.PasteboardType(promiseType)))
        }

        let board = NSPasteboard.withUniqueName()
        defer { board.releaseGlobally() }
        board.writeObjects([
            URL(fileURLWithPath: "/Users/test/Desktop/notes.md") as NSURL,
            URL(fileURLWithPath: "/Users/test/Desktop/my screenshot.png") as NSURL
        ])

        let external = Shell.droppedText(source: nil, pasteboard: board, operationMask: .copy, running: true)
        #expect(external == "/Users/test/Desktop/notes.md '/Users/test/Desktop/my screenshot.png'")
        #expect(Shell.droppedText(source: nil, pasteboard: board, operationMask: .move, running: true) == nil)
        #expect(Shell.droppedText(source: nil, pasteboard: board, operationMask: .copy, running: false) == nil)

        let tree = ProjectTree()
        tree.draggedText = "/project/Sources/App.swift"
        #expect(Shell.droppedText(source: tree, pasteboard: board, operationMask: .copy, running: true) == "/project/Sources/App.swift")

        // A rejected ProjectTree drag must not fall through to pasteboard URLs.
        tree.draggedText = nil
        #expect(Shell.droppedText(source: tree, pasteboard: board, operationMask: .copy, running: true) == nil)

        board.clearContents()
        let remote = try #require(URL(string: "https://example.com/report.pdf"))
        board.writeObjects([remote as NSURL])
        #expect(Shell.droppedText(source: nil, pasteboard: board, operationMask: .copy, running: true) == nil)
    }
}
