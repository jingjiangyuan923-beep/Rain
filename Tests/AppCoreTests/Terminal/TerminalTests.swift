import AppKit
import Testing
@testable import AppCore

@Suite struct TerminalTests {
    @Test func terminalPaletteUsesTheRainDefaults() {
        #expect(NSColor.terminalForeground.rgb == 0xe1e6ee)
        #expect(NSColor.terminalBackground.rgb == 0x22262e)
        #expect(NSColor.terminalAccent.rgb == 0x71dec6)
    }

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

    @Test func terminalPathTextQuotesAndRejectsControlCharacters() {
        #expect(FileDrop.shellText(paths: ["/项目/Rain.swift"]) == "/项目/Rain.swift")
        #expect(FileDrop.shellText(paths: ["/a b", "/it's/$x"]) == "'/a b' '/it'\\''s/$x'")
        #expect(FileDrop.shellText(paths: []) == nil)
        #expect(FileDrop.shellText(paths: ["relative"]) == nil)
        for control in ["\n", "\r", "\t", "\u{1B}"] {
            #expect(FileDrop.shellText(paths: ["/ok", "/bad\(control)name"]) == nil)
        }
    }

    @MainActor
    @Test func fileDropReadsOnlyFileURLsFromPasteboard() throws {
        let board = NSPasteboard.withUniqueName()
        defer { board.releaseGlobally() }

        let first = URL(fileURLWithPath: "/Users/test/Desktop/demo.png") as NSURL
        let second = URL(fileURLWithPath: "/Users/test/Desktop/截屏 2026.png") as NSURL
        board.writeObjects([first, second])
        #expect(FileDrop.shellText(from: board) == "/Users/test/Desktop/demo.png '/Users/test/Desktop/截屏 2026.png'")

        board.clearContents()
        let web = try #require(URL(string: "https://example.com/file.png"))
        board.writeObjects([web as NSURL])
        #expect(FileDrop.shellText(from: board) == nil)
    }

    @MainActor
    @Test func shellEnvironmentAdvertisesKittyCompatibleTerminalWithoutInheritedWrappers() {
        let base: [String: String] = [
            "PATH": "/opt/homebrew/bin:/usr/bin",
            "LANG": "zh_CN.UTF-8",
            "TERM": "screen-256color",
            "TERM_PROGRAM": "Apple_Terminal",
            "TERM_PROGRAM_VERSION": "453",
            "TMUX": "/tmp/tmux-501/default,123,0",
            "TMUX_PANE": "%1",
            "ZELLIJ": "0",
            "ITERM_SESSION_ID": "w0t0p0",
            "KITTY_WINDOW_ID": "1",
            "WEZTERM_PANE": "2",
            "GHOSTTY_RESOURCES_DIR": "/Applications/Ghostty.app/Contents/Resources/ghostty"
        ]
        let env = ShellView.shellEnvironment(base: base, directory: "/work")

        #expect(env["TERM"] == "xterm-256color")
        #expect(env["COLORTERM"] == "truecolor")
        #expect(env["TERM_PROGRAM"] == "ghostty")
        #expect(env["LANG"] == "zh_CN.UTF-8")
        #expect(env["PWD"] == "/work")
        #expect(env["PATH"] == "/opt/homebrew/bin:/usr/bin")
        for stripped in [
            "TERM_PROGRAM_VERSION", "TMUX", "TMUX_PANE", "ZELLIJ",
            "ITERM_SESSION_ID", "KITTY_WINDOW_ID", "WEZTERM_PANE", "GHOSTTY_RESOURCES_DIR"
        ] {
            #expect(env[stripped] == nil)
        }

        let defaults = ShellView.shellEnvironment(base: [:], directory: "/tmp")
        #expect(defaults["LANG"] == "en_US.UTF-8")
    }

    @MainActor
    @Test func terminalOptionsRaiseKittyStorageWithoutEnablingLocalMedia() {
        let options = ShellView.terminalOptions(cursorStyle: .steadyBar, scrollback: 10_000)
        #expect(options.cursorStyle == .steadyBar)
        #expect(options.scrollback == 10_000)
        #expect(options.kittyGraphics.storageLimitBytesPerScreen == ShellView.kittyStorageLimitBytes)
        #expect(options.kittyGraphics.localMediaPolicy.isEmpty)
    }

    @MainActor
    @Test func linkClickGuardIgnoresSelectionAndDragGestures() {
        let start = NSPoint(x: 100, y: 100)

        #expect(ShellView.shouldStartLinkClick(clickCount: 1, modifiers: [], hasSelection: false))
        #expect(ShellView.shouldStartLinkClick(clickCount: 1, modifiers: [.command], hasSelection: false))
        #expect(!ShellView.shouldStartLinkClick(clickCount: 2, modifiers: [], hasSelection: false))
        #expect(!ShellView.shouldStartLinkClick(clickCount: 3, modifiers: [], hasSelection: false))
        #expect(!ShellView.shouldStartLinkClick(clickCount: 1, modifiers: [], hasSelection: true))
        #expect(!ShellView.shouldStartLinkClick(clickCount: 1, modifiers: [.shift], hasSelection: false))
        #expect(!ShellView.shouldStartLinkClick(clickCount: 1, modifiers: [.option], hasSelection: false))
        #expect(!ShellView.shouldStartLinkClick(clickCount: 1, modifiers: [.control], hasSelection: false))

        #expect(ShellView.shouldActivateLink(origin: start, release: NSPoint(x: 101, y: 101),
                                             clickCount: 1, modifiers: [], hasSelection: false))
        #expect(ShellView.shouldActivateLink(origin: start, release: NSPoint(x: 100, y: 100),
                                             clickCount: 1, modifiers: [.command], hasSelection: false))
        #expect(!ShellView.shouldActivateLink(origin: nil, release: start,
                                              clickCount: 1, modifiers: [], hasSelection: false))
        #expect(!ShellView.shouldActivateLink(origin: start, release: NSPoint(x: 104, y: 100),
                                              clickCount: 1, modifiers: [], hasSelection: false))
        #expect(!ShellView.shouldActivateLink(origin: start, release: start,
                                              clickCount: 1, modifiers: [], hasSelection: true))
        #expect(!ShellView.shouldActivateLink(origin: start, release: start,
                                              clickCount: 2, modifiers: [], hasSelection: false))
        #expect(!ShellView.shouldActivateLink(origin: start, release: start,
                                              clickCount: 1, modifiers: [.shift], hasSelection: false))
    }
}
