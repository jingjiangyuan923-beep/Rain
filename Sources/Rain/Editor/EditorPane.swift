import AppCore
import AppKit

final class EditorPane: Pane {
    var openFile: (URL) -> Void = { _ in }
    private var hasFile = false

    init() {
        super.init(.bg)
        registerForDraggedTypes([.fileURL])
        layer?.borderColor = NSColor.accent.cgColor
    }

    required init?(coder: NSCoder) { fatalError() }

    // A nested text or web view would otherwise consume Finder drops before the pane.
    static func deferFileDrops(in view: NSView) {
        let fileTypes: Set<NSPasteboard.PasteboardType> = [.fileURL, .URL, .init("NSFilenamesPboardType")]
        let types = view.registeredDraggedTypes.filter { !fileTypes.contains($0) }
        guard types.count != view.registeredDraggedTypes.count else { return }
        view.unregisterDraggedTypes()
        if !types.isEmpty { view.registerForDraggedTypes(types) }
    }

    static func droppedFile(from board: NSPasteboard) -> URL? {
        guard board.pasteboardItems?.count == 1,
              let urls = board.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL],
              let url = urls.first, !url.hasDirectoryPath else { return nil }
        return url
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        hasFile = Self.droppedFile(from: sender.draggingPasteboard) != nil
        return draggingUpdated(sender)
    }

    override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation {
        let accepted = hasFile && sender.draggingSourceOperationMask.contains(.copy)
        layer?.borderWidth = accepted ? 2 : 0
        return accepted ? .copy : []
    }

    override func draggingExited(_ sender: NSDraggingInfo?) {
        hasFile = false
        layer?.borderWidth = 0
    }

    override func draggingEnded(_ sender: NSDraggingInfo) {
        draggingExited(sender)
    }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        defer { draggingExited(sender) }
        guard sender.draggingSourceOperationMask.contains(.copy),
              let url = Self.droppedFile(from: sender.draggingPasteboard) else { return false }
        openFile(url)
        return true
    }
}
