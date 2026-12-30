import AppCore
import AppKit
import RainKit

final class RainWindow: TerminalHostWindow, TerminalLinkHost {
    let space: Workspace

    init(preferences: UserDefaults) {
        space = Workspace(preferences: preferences)
        let visible = NSScreen.main?.visibleFrame.size ?? NSSize(width: 1400, height: 900)
        let size = NSSize(width: min(1380, visible.width * 0.90), height: min(940, visible.height * 0.91))
        super.init(
            contentRect: NSRect(origin: .zero, size: size),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        titleVisibility = .hidden
        titlebarAppearsTransparent = true
        titlebarSeparatorStyle = .none
        backgroundColor = .bar
        isReleasedWhenClosed = false
        minSize = NSSize(width: 790, height: 510)
        contentView = space
    }

    required init?(coder: NSCoder) { fatalError() }

    // The transparent system title bar overlaps the custom toolbar.
    func isTitleBarBackground(_ point: NSPoint) -> Bool {
        guard space.top.hitTest(space.convert(point, from: nil)) === space.top else { return false }
        for kind in [NSWindow.ButtonType.closeButton, .miniaturizeButton, .zoomButton] {
            if let button = standardWindowButton(kind), button.bounds.contains(button.convert(point, from: nil)) {
                return false
            }
        }
        return true
    }

    override func sendEvent(_ event: NSEvent) {
        // AppKit owns the find bar's field delegate and adds lookup actions to
        // its generated menu. Use the field's own edit commands for a selection.
        if event.type == .rightMouseDown || (event.type == .leftMouseDown && event.modifierFlags.contains(.control)),
           let editor = firstResponder as? NSTextView, editor.isFieldEditor,
           let bar = space.active?.scroll.findBarView, editor.isDescendant(of: bar),
           editor.visibleRect.contains(editor.convert(event.locationInWindow, from: nil)),
           let menu = editor.menu {
            NSMenu.popUpContextMenu(menu, with: event, for: editor)
            return
        }
        if event.type == .leftMouseDown, event.clickCount == 2,
           !styleMask.contains(.fullScreen), attachedSheet == nil,
           isTitleBarBackground(event.locationInWindow) {
            performZoom(nil)
            return
        }
        super.sendEvent(event)
    }

    @discardableResult
    override func makeFirstResponder(_ responder: NSResponder?) -> Bool {
        let accepted = super.makeFirstResponder(responder)
        if accepted, let field = firstResponder as? NSTextView, field.isFieldEditor {
            field.useEditingMenu()
        }
        return accepted
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        let modifiers = event.modifierFlags.intersection([.command, .control, .shift, .option])
        if space.console.hasFocus, let sidebar = space.console.sidebar, modifiers == .command,
           event.charactersIgnoringModifiers?.lowercased() == "r" {
            sidebar.reload()
            return true
        }
        if let preview = space.active?.preview,
           let responder = firstResponder as? NSView,
           responder.isDescendant(of: preview),
           event.modifierFlags.contains(.command),
           event.modifierFlags.intersection([.option, .control]).isEmpty {
            let shift = event.modifierFlags.contains(.shift)
            let key = event.charactersIgnoringModifiers?.lowercased()

            if preview.kind == .markdown, preview.showing {
                switch key {
                case "z": preview.command(shift ? "redo" : "undo"); return true
                case "i" where !shift: preview.command("em"); return true
                case "b" where !shift: preview.command("strong"); return true
                default: break
                }
            } else if preview.editingOffice {
                switch key {
                case "z": preview.command(shift ? "redo" : "undo"); return true
                case "b" where !shift: preview.command("bold"); return true
                case "i" where !shift: preview.command("italic"); return true
                case "u" where !shift: preview.command("underline"); return true
                default: break
                }
            }
        }
        return super.performKeyEquivalent(with: event)
    }

    // The responder chain delivers menu commands to the window that owns the focus.
    override func validateUserInterfaceItem(_ item: NSValidatedUserInterfaceItem) -> Bool {
        switch item.action {
        case #selector(reloadPreview), #selector(closePreview):
            return !space.console.isHidden && space.console.sidebar != nil
        case #selector(zoomPane):
            return !space.console.isHidden
        case #selector(focusLeft), #selector(focusRight), #selector(focusUp), #selector(focusDown):
            return space.console.hasFocus
        case #selector(fileSearch(_:)):
            return space.active.map { $0.preview?.kind.isTextBacked != false } ?? false
        case #selector(projectSearch(_:)):
            return space.folder != nil
        default:
            return super.validateUserInterfaceItem(item)
        }
    }

    @objc func fileSearch(_ sender: NSMenuItem) {
        guard let doc = space.active, doc.preview?.kind.isTextBacked != false else { return }
        space.showSource(doc) { $0.text.performTextFinderAction(sender) }
    }

    @objc func projectSearch(_ sender: NSMenuItem) {
        space.showProjectSearch(replacing: sender.tag == NSTextFinder.Action.showReplaceInterface.rawValue)
    }

    @objc func chooseFolder() { space.openPanel(.currentWindow) }
    @objc func chooseProject() { space.openPanel(.newWindow) }

    @objc func chooseFile() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        panel.directoryURL = space.folder
        panel.prompt = "打开文件"
        panel.beginSheetModal(for: self) { [weak self] result in
            if result == .OK, let url = panel.url { self?.space.openFile(url) }
        }
    }

    override func terminalForClick(at point: NSPoint) -> ShellView? {
        guard !space.console.isHidden else { return nil }
        return space.console.pane(at: point)
    }

    @objc func choosePreview() {
        chooseSidePreview(directory: space.console.current?.workingDirectory ?? space.folder?.path)
    }

    func openPreview(_ url: URL) {
        guard LocalPath.canPreview(url) else { return }
        space.revealConsole()
        space.console.openPreview(url)
        makeFirstResponder(space.console.current)
    }

    @objc func closePreview() { space.console.closePreview() }
    @objc func reloadPreview() { space.console.sidebar?.reload() }
    @objc func preview() {
        if space.console.hasFocus, let sidebar = space.console.sidebar { sidebar.toggleMode() }
        else if !space.expanded { space.active?.preview?.toggle() }
    }

    @objc func splitRight() {
        space.revealConsole()
        space.console.splitPane(.columns)
    }

    @objc func splitBelow() {
        space.revealConsole()
        space.console.splitPane(.rows)
    }

    @objc func zoomPane() { space.console.togglePaneZoom() }
    @objc func focusLeft() { space.console.focusPane(.left) }
    @objc func focusRight() { space.console.focusPane(.right) }
    @objc func focusUp() { space.console.focusPane(.up) }
    @objc func focusDown() { space.console.focusPane(.down) }

    @objc func save() { space.active?.save() }
    @objc func closeTab() { space.closeTab() }
    @objc func newShell() { space.newShell() }
    @objc func sidebar() { space.toggleSidebar() }
    @objc func toggle() { space.toggleTerminal() }
    @objc func maximize() { space.maximize() }

    @objc func renameShell() {
        guard let shell = space.console.selectedTab else { return }
        if space.console.isHidden { space.toggleTerminal() }
        space.console.beginRename(shell)
    }

    @objc func focus() {
        space.revealConsole()
        makeFirstResponder(space.console.current)
    }
}
