import AppKit
import SwiftTerm

// SwiftTerm uses one sensitivity for scrollback, mouse reports and arrow keys.
// Scope the multiplier to the local history event, including trackpad momentum.
open class TerminalHostWindow: NSWindow {
    open override func sendEvent(_ event: NSEvent) {
        guard event.type == .scrollWheel, event.scrollingDeltaY != 0,
              let terminal = terminalUnderPointer(event),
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

    private func terminalUnderPointer(_ event: NSEvent) -> LocalProcessTerminalView? {
        guard let root = contentView else { return nil }
        // hitTest takes a point in the superview's coordinates. The hit can be
        // the terminal's Metal surface, and focus may belong to a different split.
        let point = root.superview?.convert(event.locationInWindow, from: nil) ?? event.locationInWindow
        var view = root.hitTest(point)
        while let current = view {
            if let terminal = current as? LocalProcessTerminalView { return terminal }
            view = current.superview
        }
        return nil
    }
}

package extension LocalProcessTerminalView {
    // Each app chooses the shell and inherited environment. Keep PTY setup consistent.
    func startLoginShell(_ shell: String, directory: String, program: String, environment: [String: String]) {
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

    var foregroundProcessGroup: pid_t? {
        guard process.running, case .success(let fd?) = process.duplicatePrimaryDescriptor() else { return nil }
        defer { Darwin.close(fd) }
        let group = tcgetpgrp(fd)
        return group > 0 ? group : nil
    }
}
