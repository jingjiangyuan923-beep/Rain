import AppCore
import AppKit
import SwiftTerm

final class Shell: ShellView {
    static let draggedTypes: [NSPasteboard.PasteboardType] =
        [.fileURL] + NSFilePromiseReceiver.readableDraggedTypes.map { NSPasteboard.PasteboardType($0) }

    var number = 0
    var program = LoginShell.displayName(for: LoginShell.fallback)
    private var customName: String?
    private var validatedDrop: (sequence: Int, text: String?)?
    var name: String { customName ?? "\(program) \(number)" }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    override func paste(_ sender: Any) {
        if window?.firstResponder !== self { window?.makeFirstResponder(self) }
        // Use the same quoting and control-character checks as a drop, only for tree paths.
        let board = NSPasteboard.general
        guard board.availableType(from: [ProjectTree.pathType]) != nil,
              let path = board.string(forType: .string) else {
            super.paste(sender)
            return
        }
        guard let text = FileDrop.shellText(paths: [path]) else { NSSound.beep(); return }
        pasteText(text)
    }

    static func droppedText(
        source: Any?,
        pasteboard: NSPasteboard,
        operationMask: NSDragOperation,
        running: Bool
    ) -> String? {
        guard running, operationMask.contains(.copy) else { return nil }
        return droppedContent(source: source, pasteboard: pasteboard)
    }

    private static func droppedContent(source: Any?, pasteboard: NSPasteboard) -> String? {
        if let tree = source as? ProjectTree { return tree.draggedText }
        return FileDrop.shellText(from: pasteboard)
    }

    private func resolvedDropText(_ sender: NSDraggingInfo) -> String? {
        if let cached = validatedDrop, cached.sequence == sender.draggingSequenceNumber {
            return cached.text
        }
        let text = Self.droppedContent(source: sender.draggingSource, pasteboard: sender.draggingPasteboard)
        validatedDrop = (sender.draggingSequenceNumber, text)
        return text
    }

    private func setDropHighlight(_ active: Bool) {
        if active {
            layer?.borderColor = NSColor.accent.cgColor
            layer?.borderWidth = 2
        } else {
            layer?.borderWidth = 0
        }
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        draggingUpdated(sender)
    }

    override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation {
        let accepted = process.running
            && sender.draggingSourceOperationMask.contains(.copy)
            && resolvedDropText(sender) != nil
        setDropHighlight(accepted)
        return accepted ? .copy : []
    }

    override func draggingExited(_ sender: NSDraggingInfo?) {
        validatedDrop = nil
        setDropHighlight(false)
    }

    override func draggingEnded(_ sender: NSDraggingInfo) {
        validatedDrop = nil
        setDropHighlight(false)
    }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        defer {
            validatedDrop = nil
            setDropHighlight(false)
        }
        guard let text = Self.droppedText(
            source: sender.draggingSource,
            pasteboard: sender.draggingPasteboard,
            operationMask: sender.draggingSourceOperationMask,
            running: process.running
        ) else { return false }
        return pasteDroppedText(text)
    }

    func rename(to value: String) {
        let trimmed = value.trimmingCharacters(in: .whitespacesAndNewlines)
        customName = trimmed.isEmpty ? nil : trimmed
    }

    override func processFailedToStart(_ source: LocalProcess, error: LocalProcessError) {
        super.processFailedToStart(source, error: error)
        feed(text: "终端启动失败 \(error)")
    }
}
