import AppKit
import Testing
@testable import Line

@MainActor
private final class FileDrag: NSObject, NSDraggingInfo {
    let draggingPasteboard = NSPasteboard.withUniqueName()
    var draggingLocation = NSPoint.zero
    var draggingSourceOperationMask: NSDragOperation = .copy
    var draggingDestinationWindow: NSWindow?
    var draggingSource: Any?
    let draggingSequenceNumber = 1
    nonisolated var draggedImage: NSImage? { nil }
    var draggedImageLocation = NSPoint.zero
    var draggingFormation: NSDraggingFormation = .default
    var animatesToDestination = false
    var numberOfValidItemsForDrop = 0
    var springLoadingHighlight: NSSpringLoadingHighlight = .none
    func resetSpringLoading() {}
    func slideDraggedImage(to screenPoint: NSPoint) {}
    func enumerateDraggingItems(options: NSDraggingItemEnumerationOptions, for view: NSView?,
        classes: [AnyClass], searchOptions: [NSPasteboard.ReadingOptionKey: Any],
        using block: (NSDraggingItem, Int, UnsafeMutablePointer<ObjCBool>) -> Void) {}
}

@MainActor
@Test func fileDropRejectsNonFilesAndControlCharacters() {
    let board = NSPasteboard.withUniqueName()
    defer { board.releaseGlobally() }
    board.setString("file:///tmp/text", forType: .string)
    #expect(FileDrop.shellText(from: board) == nil)
    board.clearContents()
    board.writeObjects([NSURL(string: "https://example.org/file")!])
    #expect(FileDrop.shellText(from: board) == nil)
    for control in ["\n", "\r", "\t", "\u{1b}"] {
        board.clearContents()
        board.writeObjects([NSURL(fileURLWithPath: "/tmp/good"), NSURL(fileURLWithPath: "/tmp/a\(control)b")])
        #expect(FileDrop.shellText(from: board) == nil)
    }
}

@MainActor
@Test func fileDropPastesIntoTargetShell() async throws {
    _ = NSApplication.shared
    let window = TerminalWindow(style: TextStyle())
    defer { window.close() }
    let canvas = window.canvas
    canvas.startShell = { pane, _ in
        if pane.paneID == 1 { pane.startProcess(executable: "/bin/zsh", args: ["-f"]) }
    }
    canvas.openInitialPane()
    window.splitBelow()
    let top = try #require(canvas.terminals[1])
    let bottom = try #require(canvas.terminals[2])
    let drag = FileDrag()
    defer { drag.draggingPasteboard.releaseGlobally() }
    drag.draggingPasteboard.writeObjects([
        NSURL(fileURLWithPath: "/tmp/文档", isDirectory: true),
        NSURL(fileURLWithPath: "/tmp/a b's $HOME;*.txt")
    ])
    #expect(canvas.registeredDraggedTypes.contains(.fileURL))
    drag.draggingLocation = canvas.convert(NSPoint(x: 50, y: canvas.bounds.midY), to: nil)
    #expect(canvas.draggingEntered(drag).isEmpty)
    drag.draggingLocation = canvas.convert(NSPoint(x: 50, y: top.frame.midY), to: nil)
    #expect(canvas.draggingUpdated(drag) == .copy)
    #expect(canvas.active === bottom)

    func output() -> String { String(decoding: top.getBufferAsData(), as: UTF8.self) }
    top.process.send(data: Array("PS1='dr''op> '\r".utf8)[...])
    try #require(await waitFor { output().contains("drop>") })
    top.process.send(data: Array("printf '<%s>\\n' ".utf8)[...])
    #expect(canvas.prepareForDragOperation(drag))
    #expect(canvas.performDragOperation(drag))
    #expect(window.firstResponder === top)
    #expect(canvas.active === top)
    try #require(await waitFor { output().contains("*.txt") })
    // The final argument must still be part of the same command.
    top.process.send(data: Array(" end\r".utf8)[...])
    let pasted = try await waitFor {
        output().contains("</tmp/文档>") && output().contains("</tmp/a b's $HOME;*.txt>") && output().contains("<end>")
    }
    #expect(pasted, "\(output())")

    window.zoomPane()
    drag.draggingLocation = canvas.convert(NSPoint(x: 50, y: bottom.frame.midY), to: nil)
    #expect(canvas.draggingEntered(drag) == .copy)
    #expect(canvas.performDragOperation(drag))
    #expect(canvas.active === top)
    drag.draggingSourceOperationMask = .move
    #expect(canvas.draggingUpdated(drag).isEmpty)
    #expect(!canvas.performDragOperation(drag))
}
