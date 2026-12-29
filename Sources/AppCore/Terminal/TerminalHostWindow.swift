import AppKit
import SwiftTerm

/// Base window that restores terminal keyboard focus across key transitions and accelerates scrollback.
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

/// Shared `SwiftTerm` view configured with Kitty graphics, sanitized shell environment, and safe link clicks.
open class ShellView: LocalProcessTerminalView {
    package static let compatibleTermProgram = "ghostty"
    package static let kittyStorageLimitBytes: UInt32 = 128 * 1024 * 1024

    private static let inheritedTerminalVariables: Set<String> = [
        "TERM_PROGRAM_VERSION",
        "TMUX", "TMUX_PANE", "STY",
        "ZELLIJ", "ZELLIJ_SESSION_NAME",
        "ITERM_SESSION_ID", "ITERM_PROFILE",
        "LC_TERMINAL", "LC_TERMINAL_VERSION",
        "KITTY_WINDOW_ID", "KITTY_PID",
        "WEZTERM_EXECUTABLE", "WEZTERM_PANE", "WEZTERM_UNIX_SOCKET",
        "GHOSTTY_RESOURCES_DIR", "GHOSTTY_BIN_DIR",
        "ALACRITTY_WINDOW_ID", "WT_SESSION"
    ]

    package var onFocus: (() -> Void)?
    package var onExit: (() -> Void)?
    package private(set) var linkClickOrigin: NSPoint?
    package private(set) var allowsLinkActivation = false

    package static func terminalOptions(
        cursorStyle: CursorStyle = .blinkBlock,
        scrollback: Int
    ) -> TerminalOptions {
        TerminalOptions(
            cursorStyle: cursorStyle,
            scrollback: scrollback,
            kittyGraphics: KittyGraphicsConfiguration(
                storageLimitBytesPerScreen: kittyStorageLimitBytes
            )
        )
    }

    package static func shellEnvironment(
        base: [String: String],
        directory: String
    ) -> [String: String] {
        var env = base
        for key in inheritedTerminalVariables {
            env.removeValue(forKey: key)
        }
        env["TERM"] = "xterm-256color"
        env["COLORTERM"] = "truecolor"
        // SwiftTerm implements Ghostty-parity Kitty graphics; advertise a known
        // Kitty-capable TERM_PROGRAM so TUIs that allowlist terminals enable inline images.
        env["TERM_PROGRAM"] = compatibleTermProgram
        env["LANG"] = env["LANG"] ?? "en_US.UTF-8"
        env["PWD"] = directory
        return env
    }

    package static func shouldStartLinkClick(
        clickCount: Int,
        modifiers: NSEvent.ModifierFlags,
        hasSelection: Bool
    ) -> Bool {
        clickCount == 1
            && !hasSelection
            && modifiers.intersection([.shift, .option, .control]).isEmpty
    }

    package static func shouldActivateLink(
        origin: NSPoint?,
        release: NSPoint,
        clickCount: Int,
        modifiers: NSEvent.ModifierFlags,
        hasSelection: Bool
    ) -> Bool {
        guard let origin,
              shouldStartLinkClick(clickCount: clickCount, modifiers: modifiers, hasSelection: hasSelection) else {
            return false
        }
        return hypot(origin.x - release.x, origin.y - release.y) < 3
    }

    open override func mouseDown(with event: NSEvent) {
        linkClickOrigin = Self.shouldStartLinkClick(
            clickCount: event.clickCount,
            modifiers: event.modifierFlags,
            hasSelection: selectionActive
        ) ? event.locationInWindow : nil
        super.mouseDown(with: event)
    }

    open override func mouseDragged(with event: NSEvent) {
        if let origin = linkClickOrigin,
           hypot(origin.x - event.locationInWindow.x, origin.y - event.locationInWindow.y) >= 3 {
            linkClickOrigin = nil
        }
        super.mouseDragged(with: event)
    }

    open override func mouseUp(with event: NSEvent) {
        allowsLinkActivation = Self.shouldActivateLink(
            origin: linkClickOrigin,
            release: event.locationInWindow,
            clickCount: event.clickCount,
            modifiers: event.modifierFlags,
            hasSelection: selectionActive
        )
        defer {
            allowsLinkActivation = false
            linkClickOrigin = nil
        }
        super.mouseUp(with: event)
    }

    open override func requestOpenLink(source: TerminalView, request: TerminalLinkRequest) {
        guard allowsLinkActivation, request.isAllowedByDefaultPolicy() else { return }
        request.openDefault()
    }

    public override func processTerminated(_ source: LocalProcess, exitCode: Int32?) {
        super.processTerminated(source, exitCode: exitCode)
        onExit?()
    }

    package func pasteDroppedText(_ text: String) -> Bool {
        guard let window, window.makeFirstResponder(self), window.firstResponder === self else { return false }
        pasteText(text)
        if window.isVisible, !window.isKeyWindow {
            window.makeKeyAndOrderFront(nil)
            NSApp.activate()
        }
        return true
    }

    // Each app chooses the shell and inherited environment. Keep PTY setup consistent.
    package func startLoginShell(_ shell: String, directory: String, environment: [String: String]) {
        let env = Self.shellEnvironment(base: environment, directory: directory)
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
