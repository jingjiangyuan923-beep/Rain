import AppCore
import AppKit
import SwiftTerm
import UniformTypeIdentifiers

private final class SidebarDivider: NSView {
    var resize: ((CGFloat) -> Void)?
    override func resetCursorRects() { addCursorRect(bounds, cursor: .resizeLeftRight) }
    override func mouseDragged(with event: NSEvent) { resize?(event.locationInWindow.x) }
    override func draw(_ dirtyRect: NSRect) {
        NSColor.panelDivider.setFill()
        NSRect(x: 3, y: 0, width: 1, height: bounds.height).fill()
    }
}

private final class TerminalContent: NSView {
    let divider = SidebarDivider()
    var sidebarWidth: CGFloat?

    override func layout() {
        super.layout()
        guard let host = window as? TerminalWindow else { return }
        let canvas = host.canvas
        guard let sidebar = host.preview else {
            divider.isHidden = true
            canvas.frame = bounds
            return
        }
        let available = bounds.width - 7
        let width = min(max(320, sidebarWidth ?? round(available * 0.42)), max(0, available - canvas.minimum.width))
        canvas.frame = NSRect(x: 0, y: 0, width: available - width, height: bounds.height)
        divider.isHidden = false
        divider.frame = NSRect(x: canvas.frame.maxX, y: 0, width: 7, height: bounds.height)
        sidebar.frame = NSRect(x: divider.frame.maxX, y: 0, width: width, height: bounds.height)
    }
}

final class TerminalWindow: TerminalHostWindow, NSWindowDelegate {
    let canvas: Canvas
    private let root = TerminalContent()
    private(set) var preview: PreviewSidebar?
    var onClose: ((TerminalWindow) -> Void)?
    var onSettings: (() -> Void)?
    var openBrowser: (URL) -> Void = { url in
        let workspace = NSWorkspace.shared
        if url.isFileURL {
            guard LocalPath.isImage(url),
                  let browser = workspace.urlForApplication(toOpen: URL(string: "https://example.com")!) else { return }
            workspace.open([url], withApplicationAt: browser, configuration: .init()) { _, error in
                if let error { NSApp.presentError(error) }
            }
        } else if ["https", "http"].contains(url.scheme?.lowercased()), url.host != nil {
            workspace.open(url)
        }
    }
    private let restore = NSButton()
    private let settings = NSButton()
    private let stocks = StockStrip()
    private let titlebarTools = NSView(frame: NSRect(x: 0, y: 0, width: 145, height: 28))

    init(style: TextStyle) {
        let rect = NSRect(x: 0, y: 0, width: 1000, height: 620)
        canvas = Canvas(frame: rect, style: style)
        super.init(contentRect: rect, styleMask: [.titled, .closable, .resizable, .miniaturizable],
                   backing: .buffered, defer: false)
        title = "Line"
        isReleasedWhenClosed = false
        isRestorable = false
        backgroundColor = .canvas
        contentView = root
        root.addSubview(canvas)
        root.addSubview(root.divider)
        root.divider.resize = { [weak self] x in
            guard let self else { return }
            root.sidebarWidth = root.bounds.width - x - 4
            root.needsLayout = true
        }
        delegate = self
        center()
        setUpTitlebar()
        canvas.didCloseLast = { [weak self] in self?.close() }
        canvas.didChangeLayout = { [weak self] in
            guard let self else { return }
            self.restore.isHidden = !self.canvas.zoomed
            self.updateMinimumSize()
        }
        updateMinimumSize()
    }

    private func updateMinimumSize() {
        let size = canvas.minimum
        contentMinSize = NSSize(width: size.width + (preview == nil ? 0 : 327), height: size.height)
        if root.bounds.width < contentMinSize.width {
            setContentSize(NSSize(width: contentMinSize.width, height: root.bounds.height))
            setFrame(constrainFrameRect(frame, to: screen), display: true)
        }
        root.needsLayout = true
        root.layoutSubtreeIfNeeded()
    }

    @objc func choosePreview() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = (LocalPath.markdownExtensions + LocalPath.imageExtensions)
            .compactMap { UTType(filenameExtension: $0) }
        panel.directoryURL = canvas.active.map { URL(fileURLWithPath: $0.directory, isDirectory: true) }
        panel.prompt = "在侧边打开"
        panel.beginSheetModal(for: self) { [weak self] result in
            if result == .OK, let url = panel.url { self?.openPreview(url) }
        }
    }

    func openLocal(_ url: URL) {
        guard url.isFileURL else { return }
        if LocalPath.canPreview(url) {
            openPreview(url)
        } else {
            TerminalLinkRequest(link: url.absoluteString, params: [:], isExplicit: true).openDefault()
        }
    }

    func openPreview(_ url: URL) {
        guard LocalPath.canPreview(url) else { return }
        if let preview {
            preview.load(url)
        } else {
            let sidebar = PreviewSidebar(url: url)
            preview = sidebar
            root.addSubview(sidebar)
            updateMinimumSize()
        }
    }

    @objc func switchMarkdownMode() { preview?.toggleMode() }
    @objc func reloadPreview() { preview?.reload() }
    @objc func closePreview() {
        guard let preview else { return }
        preview.removeFromSuperview()
        self.preview = nil
        updateMinimumSize()
        _ = makeFirstResponder(canvas.active)
    }

    private func setUpTitlebar() {
        let accessory = NSTitlebarAccessoryViewController()
        accessory.layoutAttribute = .right
        let tools = NSView(frame: titlebarTools.bounds)
        tools.autoresizingMask = .minXMargin
        titlebarTools.addSubview(tools)
        titlebarTools.addSubview(stocks)
        stocks.countChanged = { [weak self] in self?.layoutTitlebar() }
        func add(_ button: NSButton, _ x: CGFloat, _ symbol: String, _ tip: String, _ action: Selector) {
            button.frame = NSRect(x: x, y: 1, width: 32, height: 26)
            button.title = ""
            button.bezelStyle = .recessed
            button.showsBorderOnlyWhileMouseInside = true
            button.image = NSImage(systemSymbolName: symbol, accessibilityDescription: tip)
            button.imagePosition = .imageOnly
            button.contentTintColor = NSColor(0xBDCAD8)
            button.toolTip = tip
            button.setAccessibilityLabel(tip)
            button.target = self
            button.action = action
            tools.addSubview(button)
        }
        add(restore, 0, "arrow.down.right.and.arrow.up.left", "恢复分屏  ⇧⌘↩", #selector(zoomPane))
        add(NSButton(), 34, "rectangle.split.2x1", "左右分屏  ⌘D", #selector(splitRight))
        add(NSButton(), 68, "rectangle.split.1x2", "上下分屏  ⇧⌘D", #selector(splitBelow))
        add(settings, 102, "slider.horizontal.3", "字体设置  ⌘,", #selector(fontSettings))
        layoutTitlebar()
        accessory.view = titlebarTools
        addTitlebarAccessoryViewController(accessory)
    }

    private func layoutTitlebar() {
        let width = stocks.width(available: frame.width - 340)
        titlebarTools.setFrameSize(NSSize(width: 145 + width, height: titlebarTools.frame.height))
        stocks.frame = NSRect(x: 0, y: 1, width: width, height: 26)
    }

    func windowDidResize(_ notification: Notification) { layoutTitlebar() }

    func isSettingsControl(at windowPoint: NSPoint) -> Bool {
        settings.bounds.contains(settings.convert(windowPoint, from: nil))
    }

    override func makeFirstResponder(_ responder: NSResponder?) -> Bool {
        let accepted = super.makeFirstResponder(responder)
        if accepted, let pane = firstResponder as? TerminalPane { canvas.focused(pane) }
        return accepted
    }

    @objc func splitRight() { canvas.split(.columns) }
    @objc func splitBelow() { canvas.split(.rows) }
    @objc func zoomPane() { canvas.toggleZoom() }
    @objc func fontSettings() { onSettings?() }
    @objc func focusLeft() { canvas.focus(.left) }
    @objc func focusRight() { canvas.focus(.right) }
    @objc func focusUp() { canvas.focus(.up) }
    @objc func focusDown() { canvas.focus(.down) }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        // A physical + key on a US keyboard is shift-equals.
        if event.modifierFlags.intersection([.command, .control, .shift, .option]) == [.command, .shift],
           event.charactersIgnoringModifiers == "+" {
            return NSApp.sendAction(#selector(AppDelegate.larger), to: NSApp.delegate, from: self)
        }
        return super.performKeyEquivalent(with: event)
    }

    @objc func closePane() {
        if let preview, let view = firstResponder as? NSView, view.isDescendant(of: preview) {
            closePreview()
            return
        }
        guard let pane = canvas.active else { return }
        guard canvas.terminals.count > 1 else { performClose(nil); return }
        if !pane.hasForegroundJob || Self.confirm("关闭这个分屏") {
            canvas.remove(id: pane.paneID)
        }
    }

    static func confirm(_ action: String) -> Bool {
        let alert = NSAlert()
        alert.messageText = "仍有命令正在运行"
        alert.informativeText = "\(action)可能中断命令或 SSH 连接。"
        alert.addButton(withTitle: "取消")
        alert.addButton(withTitle: action)
        return alert.runModal() == .alertSecondButtonReturn
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool {
        !canvas.hasJobs || Self.confirm("关闭窗口")
    }

    func windowWillClose(_ notification: Notification) {
        canvas.shutdown()
        onClose?(self)
    }
}
