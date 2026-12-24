import AppKit
import SwiftTerm

open class TerminalHostWindow: NSWindow {
    private weak var previousTerminal: ShellView?

    // Mixed workspaces only restore a terminal that actually had keyboard focus.
    open var terminalToRestore: ShellView? { previousTerminal }

    open override func resignKey() {
        previousTerminal = firstResponder as? ShellView
        super.resignKey()
    }

    open override func becomeKey() {
        super.becomeKey()
        defer { previousTerminal = nil }
        guard let terminal = terminalToRestore,
              Self.canRestoreFocus(to: terminal, in: contentView, hasSheet: attachedSheet != nil,
                                   hasFocusedControl: firstResponder != nil && firstResponder !== self) else { return }
        makeFirstResponder(terminal)
    }

    static func canRestoreFocus(to terminal: NSView, in content: NSView?,
                                hasSheet: Bool, hasFocusedControl: Bool) -> Bool {
        guard !hasSheet, !hasFocusedControl, let content else { return false }
        return terminal.isDescendant(of: content) && !terminal.isHiddenOrHasHiddenAncestor
    }

    @discardableResult
    open override func makeFirstResponder(_ responder: NSResponder?) -> Bool {
        let accepted = super.makeFirstResponder(responder)
        if accepted, let terminal = firstResponder as? ShellView { terminal.onFocus?() }
        return accepted
    }

    open func terminalForClick(at point: NSPoint) -> ShellView? {
        terminalUnderPointer(at: point)
    }

    open override func sendEvent(_ event: NSEvent) {
        // Set focus before AppKit delivers the original click to SwiftTerm or its Metal surface.
        if event.type == .leftMouseDown, attachedSheet == nil,
           let terminal = terminalForClick(at: event.locationInWindow), firstResponder !== terminal {
            makeFirstResponder(terminal)
        }

        // Only accelerate local history, never mouse reports or alternate-screen keys.
        guard event.type == .scrollWheel, event.scrollingDeltaY != 0,
              let terminal = terminalUnderPointer(at: event.locationInWindow),
              let input = terminal.terminalInputStateSnapshot(),
              !input.isAlternateBuffer, input.mouseMode == .off else {
            super.sendEvent(event)
            return
        }

        let original = terminal.scrollSensitivity
        terminal.scrollSensitivity = 2
        defer { terminal.scrollSensitivity = original }
        super.sendEvent(event)
    }

    private func terminalUnderPointer(at location: NSPoint) -> ShellView? {
        guard let root = contentView else { return nil }
        // hitTest takes a point in the superview's coordinates. The hit can be
        // the terminal's Metal surface, and focus may belong to a different split.
        let point = root.superview?.convert(location, from: nil) ?? location
        var view = root.hitTest(point)
        while let current = view {
            if let terminal = current as? ShellView { return terminal }
            view = current.superview
        }
        return nil
    }
}

open class ShellView: LocalProcessTerminalView {
    package var onFocus: (() -> Void)?
    package var onExit: (() -> Void)?

    public override func processTerminated(_ source: LocalProcess, exitCode: Int32?) {
        super.processTerminated(source, exitCode: exitCode)
        onExit?()
    }

    package func pasteDroppedText(_ text: String) -> Bool {
        guard let window, window.makeFirstResponder(self), window.firstResponder === self else { return false }
        pasteText(text)
        return true
    }

    // Each app chooses the shell and inherited environment. Keep PTY setup consistent.
    package func startLoginShell(_ shell: String, directory: String, program: String, environment: [String: String]) {
        var env = environment
        env["TERM"] = "xterm-256color"
        env["COLORTERM"] = "truecolor"
        env["TERM_PROGRAM"] = program
        env["LANG"] = env["LANG"] ?? "en_US.UTF-8"
        env["PWD"] = directory
        adaptRenderingToOutput()
        startProcess(executable: shell, args: ["-l"], environment: env.map { "\($0)=\($1)" },
                     currentDirectory: directory)
    }

    package var foregroundProcessGroup: pid_t? {
        guard process.running, case .success(let fd?) = process.duplicatePrimaryDescriptor() else { return nil }
        defer { Darwin.close(fd) }
        let group = tcgetpgrp(fd)
        return group > 0 ? group : nil
    }

    /// Read the local shell's real working directory. Remote OSC titles are not filesystem paths.
    package var workingDirectory: String {
        guard process.running else { return NSHomeDirectory() }
        return ProcessNode.workingDirectory(for: process.shellPid) ?? NSHomeDirectory()
    }

    package var hasForegroundJob: Bool {
        guard let group = foregroundProcessGroup else { return false }
        return group != process.shellPid
    }

    package var hasChildProcesses: Bool {
        ProcessNode(process.shellPid)?.descendants.isEmpty == false
    }

    /// Read only the foreground process name, never command arguments or input.
    package func foregroundProgram() -> String? {
        guard let group = foregroundProcessGroup, group > 1 else { return nil }
        if let leader = ProcessNode(group), !leader.zombie, let name = ProcessNode.processName(for: group) {
            return name
        }
        // In pipelines where the group leader already exited (or became a zombie), pick a live member of the same group.
        guard let root = ProcessNode(process.shellPid),
              let active = root.descendants.first(where: { !$0.zombie && getpgid($0.pid) == group }) else { return nil }
        return ProcessNode.processName(for: active.pid)
    }
}
