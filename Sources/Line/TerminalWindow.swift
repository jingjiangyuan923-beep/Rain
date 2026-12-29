import AppCore
import AppKit
import SwiftTerm
import UniformTypeIdentifiers

final class StockOverlay: NSView {
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}

private final class TerminalContent: NSView {
    let divider = ResizeDivider(orientation: .horizontal, drawLine: true)
    private let overlay = StockOverlay()
    private let stocks = StockStrip()
    var sidebarWidth: CGFloat?

    func installOverlay() {
        overlay.wantsLayer = true
        overlay.addSubview(stocks)
        addSubview(overlay)
        stocks.countChanged = { [weak self] in self?.needsLayout = true }
    }

    override func layout() {
        super.layout()
        guard let host = window as? TerminalWindow else { return }
        layoutPanes(in: host)
        let canvas = host.canvas.frame
        let width = stocks.width(available: canvas.width - 24)
        overlay.frame = NSRect(x: canvas.maxX - 12 - width, y: canvas.minY, width: width, height: 20)
        stocks.frame = overlay.bounds
    }

    private func layoutPanes(in host: TerminalWindow) {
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
                  let probe = URL(string: "https://example.com"),
                  let browser = workspace.urlForApplication(toOpen: probe) else { return }
            workspace.open([url], withApplicationAt: browser, configuration: .init()) { _, error in
                if let error { NSApp.presentError(error) }
            }
        } else if ["https", "http"].contains(url.scheme?.lowercased()), url.host != nil {
            workspace.open(url)
        }
    }
    private let restore = NSButton()
    private let settings = NSButton()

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
        root.installOverlay()
        root.divider.dragX = { [weak self] x in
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
        panel.directoryURL = canvas.active.map { URL(fileURLWithPath: $0.workingDirectory, isDirectory: true) }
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
            let request = TerminalLinkRequest(link: url.absoluteString, params: [:], isExplicit: true)
            if request.isAllowedByDefaultPolicy() {
                request.openDefault()
            }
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
        let tools = NSView(frame: NSRect(x: 0, y: 0, width: 145, height: 28))
        let tint = NSColor(0xBDCAD8)
        func add(_ button: NSButton, _ x: CGFloat, _ symbol: String, _ tip: String, _ action: Selector) {
            button.frame = NSRect(x: x, y: 1, width: 32, height: 26)
            button.configureIconButton(symbol: symbol, toolTip: tip, target: self, action: action, tint: tint)
            tools.addSubview(button)
        }
        add(restore, 0, "arrow.down.right.and.arrow.up.left", "恢复分屏  ⇧⌘↩", #selector(zoomPane))
        add(NSButton(), 34, "rectangle.split.2x1", "左右分屏  ⌘D", #selector(splitRight))
        add(NSButton(), 68, "rectangle.split.1x2", "上下分屏  ⇧⌘D", #selector(splitBelow))
        add(settings, 102, "slider.horizontal.3", "字体设置  ⌘,", #selector(fontSettings))
        accessory.view = tools
        addTitlebarAccessoryViewController(accessory)
    }

    override var terminalToRestore: ShellView? { canvas.active }

    override func terminalForClick(at point: NSPoint) -> ShellView? {
        canvas.pane(atWindowPoint: point)
    }

    func isSettingsControl(at windowPoint: NSPoint) -> Bool {
        settings.bounds.contains(settings.convert(windowPoint, from: nil))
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
        Alerts.confirm("仍有命令正在运行", detail: "\(action)可能中断命令或 SSH 连接。", action: action)
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool {
        !canvas.hasJobs || Self.confirm("关闭窗口")
    }

    func windowWillClose(_ notification: Notification) {
        canvas.shutdown()
        onClose?(self)
    }
}
