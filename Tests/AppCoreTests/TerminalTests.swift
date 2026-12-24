import AppKit
import Testing
@testable import AppCore

@MainActor
@Test func restoreFocusOnlyToVisibleTerminalInSameWorkspace() {
    let workspace = NSView(), console = NSView(), terminal = NSView()
    workspace.addSubview(console)
    console.addSubview(terminal)

    func canRestore(in root: NSView, sheet: Bool = false, focused: Bool = false) -> Bool {
        TerminalHostWindow.canRestoreFocus(to: terminal, in: root, hasSheet: sheet, hasFocusedControl: focused)
    }

    #expect(canRestore(in: workspace))
    #expect(!canRestore(in: NSView()))
    #expect(!canRestore(in: workspace, sheet: true))
    #expect(!canRestore(in: workspace, focused: true))
    console.isHidden = true
    #expect(!canRestore(in: workspace))
    console.isHidden = false
    terminal.isHidden = true
    #expect(!canRestore(in: workspace))
    terminal.isHidden = false
    terminal.removeFromSuperview()
    #expect(!canRestore(in: workspace))
}

@Test func terminalPathText() {
    #expect(FileDrop.shellText(paths: ["/项目/Rain.swift"]) == "/项目/Rain.swift")
    #expect(FileDrop.shellText(paths: ["/a b", "/it's/$x"]) == "'/a b' '/it'\\''s/$x'")
    #expect(FileDrop.shellText(paths: []) == nil)
    #expect(FileDrop.shellText(paths: ["relative"]) == nil)
    for control in ["\n", "\r", "\t", "\u{1B}"] {
        #expect(FileDrop.shellText(paths: ["/ok", "/bad\(control)name"]) == nil)
    }
}
