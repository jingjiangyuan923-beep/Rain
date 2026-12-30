import AppKit
import SwiftTerm

@MainActor
open class TerminalPane: ShellView {
    package let paneID: Int
    private let relay = PaneDelegate()
    private var allowsLocalPathClick = false
    private var handledLink = false

    package init(id: Int, appearance: TextStyle) {
        paneID = id
        let options = ShellView.terminalOptions(cursorStyle: .steadyBar, scrollback: 10_000)
        super.init(frame: NSRect(x: 0, y: 0, width: 740, height: 420),
                   font: appearance.font, options: options)
        terminalDelegate = relay
        linkHighlightMode = .hover
        linkUnderlineColor = .mintAccent
        nativeBackgroundColor = .canvas
        nativeForegroundColor = appearance.color
        caretColor = .mintAccent
        caretTextColor = .canvas
        selectedTextBackgroundColor = .terminalSelection
        selectedTextForegroundColor = .white
        optionAsMetaKey = false
        setAccessibilityLabel("终端 \(id)")
    }

    public required init?(coder: NSCoder) { fatalError() }

    public override func resolveLocalLink(_ link: String, shellDirectory: URL?) -> TerminalLocalLinkResolution {
        guard let url = LocalPath.resolve(link, directory: workingDirectory) else { return .blocked }
        return .file(url)
    }

    public override func requestOpenLink(source: TerminalView, request: TerminalLinkRequest) {
        guard allowsLinkActivation else { return }
        handledLink = true
        let local = LocalPath.resolve(request.link, directory: workingDirectory)
        if !request.isExplicit,
           !request.link.contains("://") || request.link.hasPrefix("file:"),
           local == nil,
           let origin = linkClickOrigin, let url = path(at: origin) {
            (window as? any TerminalLinkHost)?.openLocal(url)
            return
        }
        guard request.isAllowedByDefaultPolicy() else { return }
        if let local, LocalPath.canPreview(local), let host = window as? any TerminalLinkHost {
            host.openPreview(local)
        } else {
            request.openDefault()
        }
    }

    // SwiftTerm's characterIndex uses window coordinates. Its column counts
    // display cells, including both halves of a wide character.
    func path(at point: NSPoint) -> URL? {
        let state = terminalStateSnapshot()
        let cols = state.dimensions.cols
        guard cols > 0, bounds.contains(convert(point, from: nil)) else { return nil }
        let index = characterIndex(for: point)
        let row = index / cols, col = index % cols
        let rows = state.visibleRows
        guard rows.indices.contains(row) else { return nil }
        var first = row, last = row
        while first > 0 && rows[first].isWrapped { first -= 1 }
        while last + 1 < rows.count && rows[last + 1].isWrapped { last += 1 }
        var line = ""
        for n in first..<row { line += rows[n].text }
        var cells = 0, offset = line.utf16.count
        let widths = rows[row].cellWidths
        for character in rows[row].text {
            let width = cells < widths.count ? max(1, widths[cells]) : 1
            if cells + width > col { break }
            offset += character.utf16.count
            cells += width
        }
        for n in row...last { line += rows[n].text }
        return LocalPath.find(in: line, offset: offset, directory: workingDirectory)
    }

    public override func mouseDown(with event: NSEvent) {
        allowsLocalPathClick = event.modifierFlags.contains(.command)
            || terminalInputStateSnapshot()?.mouseMode == .off
        super.mouseDown(with: event)
    }

    public override func mouseUp(with event: NSEvent) {
        let allowBarePath = allowsLocalPathClick
        let origin = linkClickOrigin
        defer { allowsLocalPathClick = false }
        handledLink = false
        super.mouseUp(with: event)
        // SwiftTerm skips bare names such as README.md. Never open a drag selection.
        let p = event.locationInWindow
        guard !handledLink, allowBarePath,
              Self.shouldActivateLink(origin: origin, release: p, clickCount: event.clickCount,
                                      modifiers: event.modifierFlags, hasSelection: selectionActive),
              let url = path(at: p) else { return }
        (window as? any TerminalLinkHost)?.openLocal(url)
    }

    public override func menu(for event: NSEvent) -> NSMenu? {
        guard let url = path(at: event.locationInWindow) ?? getSelection().flatMap({
            LocalPath.resolve($0, directory: workingDirectory)
        }) else { return super.menu(for: event) }
        let menu = NSMenu.toolContext()
        menu.autoenablesItems = false
        var items = [(LocalPath.canPreview(url) ? "在侧边打开" : "打开", #selector(openPath(_:)))]
        if LocalPath.isImage(url) { items.append(("在浏览器中打开", #selector(browseImage(_:)))) }
        items += [("复制路径", #selector(copyPath(_:))), ("在访达中显示", #selector(revealPath(_:)))]
        for (title, action) in items {
            let item = menu.addItem(withTitle: title, action: action, keyEquivalent: "")
            item.target = self
            item.representedObject = url
            item.toolTip = url.path
        }
        menu.addItem(.separator())
        menu.addClipboardCommands(includeCut: false, target: self)
        return menu
    }

    @objc private func browseImage(_ sender: NSMenuItem) {
        if let url = sender.representedObject as? URL { (window as? any TerminalLinkHost)?.openBrowser(url) }
    }

    @objc private func openPath(_ sender: NSMenuItem) {
        if let url = sender.representedObject as? URL { (window as? any TerminalLinkHost)?.openLocal(url) }
    }

    @objc private func copyPath(_ sender: NSMenuItem) {
        if let url = sender.representedObject as? URL { LocalPath.copy(url) }
    }

    @objc private func revealPath(_ sender: NSMenuItem) {
        if let url = sender.representedObject as? URL { NSWorkspace.shared.activateFileViewerSelecting([url]) }
    }

    func apply(_ style: TextStyle) {
        if font.pointSize != CGFloat(style.size) { font = style.font }
        nativeForegroundColor = style.color
        needsDisplay = true
    }
}

// The view normally answers OSC 52 requests using the system pasteboard.
// Relay PTY input and resize, keeping clipboard access exclusive to user actions.
@MainActor private final class PaneDelegate: @MainActor TerminalViewDelegate {
    func requestOpenLink(source: TerminalView, request: TerminalLinkRequest) {
        (source as? TerminalPane)?.requestOpenLink(source: source, request: request)
    }

    func send(source: TerminalView, data: ArraySlice<UInt8>) {
        (source as? TerminalPane)?.send(source: source, data: data)
    }

    func sizeChanged(source: TerminalView, newCols: Int, newRows: Int) {
        (source as? TerminalPane)?.sizeChanged(source: source, newCols: newCols, newRows: newRows)
    }

    func clipboardRead(source: TerminalView) -> Data? { nil }
    func clipboardCopy(source: TerminalView, content: Data) {}
    func hostCurrentDirectoryUpdate(source: TerminalView, directory: String?) {}
    func setTerminalTitle(source: TerminalView, title: String) {}
    func scrolled(source: TerminalView, position: Double) {}
    func rangeChanged(source: TerminalView, startY: Int, endY: Int) {}
}
