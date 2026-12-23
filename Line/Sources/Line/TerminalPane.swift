import AppKit
import SwiftTerm

final class TerminalPane: LocalProcessTerminalView {
    let paneID: Int
    private let relay = PaneDelegate()
    var onExit: ((Int) -> Void)?
    private var clickOrigin: NSPoint?
    private var handledLink = false

    init(id: Int, appearance: TextStyle) {
        paneID = id
        let options = TerminalOptions(cursorStyle: .steadyBar, scrollback: 10_000)
        super.init(frame: NSRect(x: 0, y: 0, width: 740, height: 420),
                   font: appearance.font, options: options)
        terminalDelegate = relay
        linkHighlightMode = .hover
        linkUnderlineColor = .mintAccent
        nativeBackgroundColor = .canvas
        nativeForegroundColor = appearance.color
        caretColor = .mintAccent
        caretTextColor = .canvas
        selectedTextBackgroundColor = NSColor(rgb: 0x314A61)
        selectedTextForegroundColor = .white
        optionAsMetaKey = false
        setAccessibilityLabel("终端 \(id)")
    }

    required init?(coder: NSCoder) { fatalError() }

    override func resolveLocalLink(_ link: String, shellDirectory: URL?) -> TerminalLocalLinkResolution {
        guard let url = LocalPath.resolve(link, directory: directory) else { return .blocked }
        return .file(url)
    }

    fileprivate func follow(_ request: TerminalLinkRequest) {
        handledLink = true
        if !request.isExplicit, !request.link.contains("://"),
           LocalPath.resolve(request.link, directory: directory) == nil,
           let clickOrigin, let url = path(at: clickOrigin) {
            (window as? TerminalWindow)?.openLocal(url)
            return
        }
        if let url = LocalPath.resolve(request.link, directory: directory),
           LocalPath.canPreview(url), request.isAllowedByDefaultPolicy(),
           let host = window as? TerminalWindow {
            host.openPreview(url)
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
        return LocalPath.find(in: line, offset: offset, directory: directory)
    }

    override func mouseDown(with event: NSEvent) {
        clickOrigin = event.clickCount == 1 && event.modifierFlags.intersection([.shift, .option, .control]).isEmpty
            && (event.modifierFlags.contains(.command) || terminalInputStateSnapshot()?.mouseMode == .off)
            ? event.locationInWindow : nil
        super.mouseDown(with: event)
    }

    override func mouseUp(with event: NSEvent) {
        let start = clickOrigin
        defer { clickOrigin = nil }
        handledLink = false
        super.mouseUp(with: event)
        // SwiftTerm skips bare names such as README.md. Never open a drag selection.
        let p = event.locationInWindow
        guard !handledLink, let start, hypot(start.x - p.x, start.y - p.y) < 3,
              getSelection()?.isEmpty != false, let url = path(at: p) else { return }
        (window as? TerminalWindow)?.openLocal(url)
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        guard let url = path(at: event.locationInWindow) ?? getSelection().flatMap({
            LocalPath.resolve($0, directory: directory)
        }) else { return super.menu(for: event) }
        let menu = NSMenu()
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
        return menu
    }

    @objc private func browseImage(_ sender: NSMenuItem) {
        if let url = sender.representedObject as? URL { (window as? TerminalWindow)?.openBrowser(url) }
    }

    @objc private func openPath(_ sender: NSMenuItem) {
        if let url = sender.representedObject as? URL { (window as? TerminalWindow)?.openLocal(url) }
    }

    @objc private func copyPath(_ sender: NSMenuItem) {
        if let url = sender.representedObject as? URL { LocalPath.copy(url) }
    }

    @objc private func revealPath(_ sender: NSMenuItem) {
        if let url = sender.representedObject as? URL { NSWorkspace.shared.activateFileViewerSelecting([url]) }
    }

    func launch(directory: String) {
        let env = ProcessInfo.processInfo.environment
        let shell = getpwuid(getuid()).flatMap { $0.pointee.pw_shell }.map { String(cString: $0) } ?? "/bin/zsh"
        var variables = [
            "HOME": NSHomeDirectory(), "USER": NSUserName(), "LOGNAME": NSUserName(),
            "SHELL": shell, "PWD": directory, "PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
            "TERM": "xterm-256color", "COLORTERM": "truecolor", "TERM_PROGRAM": "Line",
            "LANG": env["LANG"] ?? "en_US.UTF-8"
        ]
        for key in ["TMPDIR", "SSH_AUTH_SOCK", "LC_CTYPE", "LANGUAGE", "XDG_CONFIG_HOME", "ZDOTDIR"] {
            variables[key] = env[key]
        }
        startProcess(executable: shell, args: ["-l"], environment: variables.map { "\($0)=\($1)" },
                     currentDirectory: directory)
    }

    /// Read the local shell's real directory. Remote OSC titles are not filesystem paths.
    var directory: String {
        var info = proc_vnodepathinfo()
        let size = Int32(MemoryLayout.size(ofValue: info))
        guard process.running,
              proc_pidinfo(process.shellPid, PROC_PIDVNODEPATHINFO, 0, &info, size) == size else {
            return NSHomeDirectory()
        }
        let path = withUnsafeBytes(of: info.pvi_cdir.vip_path) {
            String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self)
        }
        return FileManager.default.isExecutableFile(atPath: path) ? path : NSHomeDirectory()
    }

    var hasForegroundJob: Bool {
        guard process.running, case let .success(fd?) = process.duplicatePrimaryDescriptor() else { return false }
        defer { close(fd) }
        let group = tcgetpgrp(fd)
        return group > 0 && group != process.shellPid
    }

    func apply(_ style: TextStyle) {
        if font.pointSize != CGFloat(style.size) { font = style.font }
        nativeForegroundColor = style.color
        needsDisplay = true
    }

    override func processTerminated(_ source: LocalProcess, exitCode: Int32?) {
        super.processTerminated(source, exitCode: exitCode)
        onExit?(paneID)
    }

    func stop() {
        onExit = nil
        if process.running { terminate() }
    }
}

// The view normally answers OSC 52 requests using the system pasteboard.
// Relay PTY input and resize, keeping clipboard access exclusive to user actions.
@MainActor private final class PaneDelegate: TerminalViewDelegate {
    func requestOpenLink(source: TerminalView, request: TerminalLinkRequest) {
        (source as? TerminalPane)?.follow(request)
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
