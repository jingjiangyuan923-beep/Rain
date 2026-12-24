import AppCore
import AppKit
import SwiftTerm

final class Shell: ShellView {
    var number = 0
    var program = "zsh"
    private var customName: String?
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

    private func droppedText(_ sender: NSDraggingInfo) -> String? {
        guard process.running, sender.draggingSourceOperationMask.contains(.copy),
              let tree = sender.draggingSource as? ProjectTree else { return nil }
        return tree.draggedText
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        guard droppedText(sender) != nil else { return [] }
        layer?.borderColor = NSColor.accent.cgColor
        layer?.borderWidth = 2
        return .copy
    }

    override func draggingExited(_ sender: NSDraggingInfo?) {
        layer?.borderWidth = 0
    }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        layer?.borderWidth = 0
        guard let text = droppedText(sender) else { return false }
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
