import AppCore
import AppKit
import SwiftTerm

// Signal only processes descended from a shell launched by this app.
// Remember the birth time to avoid signaling a recycled PID on escalation.
struct Child {
    let pid: pid_t
    let birth: UInt64
    let zombie: Bool

    init?(_ pid: pid_t) {
        guard pid > 1 else { return nil }
        var info = proc_bsdinfo()
        let size = Int32(MemoryLayout.size(ofValue: info))
        guard proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, size) == size else { return nil }
        self.pid = pid
        birth = info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec
        zombie = info.pbi_status == 5 // SZOMB
    }

    var alive: Bool { Child(pid)?.birth == birth }

    var descendants: [Child] {
        guard alive else { return [] }
        var ids = [pid_t](repeating: 0, count: 1024)
        // proc_listchildpids returns the number of PIDs written (not bytes).
        let count = ids.withUnsafeMutableBytes { proc_listchildpids(pid, $0.baseAddress, Int32($0.count)) }
        guard count > 0 else { return [] }
        return ids.prefix(min(ids.count, Int(count))).compactMap(Child.init).flatMap { $0.descendants + [$0] }
    }

    func signal(_ sig: Int32) {
        if alive { kill(pid, sig) }
    }
}

final class Shell: LocalProcessTerminalView {
    var number = 0
    var program = "zsh"
    var ended: (() -> Void)?
    private var customName: String?
    var name: String { customName ?? "\(program) \(number)" }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    override func mouseDown(with event: NSEvent) {
        if window?.firstResponder !== self { window?.makeFirstResponder(self) }
        super.mouseDown(with: event)
    }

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
        guard let text = droppedText(sender), let window, window.makeFirstResponder(self) else { return false }
        pasteText(text)
        return true
    }

    func rename(to value: String) {
        let name = value.trimmingCharacters(in: .whitespacesAndNewlines)
        customName = name.isEmpty ? nil : name
    }

    private static func processName(_ pid: pid_t) -> String? {
        var bytes = [CChar](repeating: 0, count: 256)
        let count = bytes.withUnsafeMutableBytes { proc_name(pid, $0.baseAddress, UInt32($0.count)) }
        guard count > 0 else { return nil }
        return String(cString: bytes)
    }

    // Read only the foreground process name, never command arguments or input.
    func foregroundProgram() -> String? {
        guard let group = foregroundProcessGroup, group > 1 else { return nil }
        if let leader = Child(group), !leader.zombie, let name = Self.processName(group) { return name }
        // In pipelines where the group leader already exited (or became a zombie), pick a live member of the same group.
        guard let root = Child(process.shellPid),
              let active = root.descendants.first(where: { !$0.zombie && getpgid($0.pid) == group }) else { return nil }
        return Self.processName(active.pid)
    }

    override func processTerminated(_ source: LocalProcess, exitCode: Int32?) {
        super.processTerminated(source, exitCode: exitCode)
        ended?()
    }

    override func processFailedToStart(_ source: LocalProcess, error: LocalProcessError) {
        super.processFailedToStart(source, error: error)
        feed(text: "终端启动失败 \(error)")
    }
}
