import AppCore
import AppKit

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
        let width = TerminalPreviewLayout.width(available: available, preferred: sidebarWidth,
                                                canvasMinimum: host.minimumCanvasSize.width)
        canvas.frame = NSRect(x: 0, y: 0, width: available - width, height: bounds.height)
        divider.isHidden = false
        divider.frame = NSRect(x: canvas.frame.maxX, y: 0, width: 7, height: bounds.height)
        sidebar.frame = NSRect(x: divider.frame.maxX, y: 0, width: width, height: bounds.height)
    }
}

final class TerminalWindow: TerminalHostWindow, TerminalPathOpening, NSWindowDelegate {
    let canvas: Canvas
    private let root = TerminalContent()
    private(set) var preview: PreviewSidebar?
    var onClose: ((TerminalWindow) -> Void)?
    var onSettings: (() -> Void)?
    private let restore = NSButton()
    private let settings = NSButton()

    var hasJobs: Bool { canvas.terminals.values.contains { $0.hasForegroundJob } }

    var minimumCanvasSize: NSSize {
        let size = canvas.paneMinimum
        return NSSize(width: max(420, size.width), height: max(240, size.height))
    }

    func apply(_ style: TextStyle) {
        for pane in canvas.terminals.values {
            if pane.font.pointSize != CGFloat(style.size) { pane.font = style.font }
            pane.nativeForegroundColor = style.color
            pane.needsDisplay = true
        }
    }

    init(fonts: TerminalFonts, login: Task<ShellConfiguration, Never>) {
        let rect = NSRect(x: 0, y: 0, width: 1000, height: 620)
        canvas = Canvas(frame: rect, reaper: ProcessReaper(), makePane: { id in
            let pane = LinePane(id: id, fontSize: CGFloat(fonts.style.size))
            pane.nativeForegroundColor = fonts.style.color
            return pane
        }) { pane, directory in
            Task { @MainActor [weak pane] in
                let config = await login.value
                guard let pane, let host = pane.window as? TerminalWindow,
                      host.canvas.terminals[pane.paneID] === pane else { return }
                pane.startLoginShell(config.shell, directory: directory, environment: config.variables)
            }
        }
        super.init(contentRect: rect, styleMask: [.titled, .closable, .resizable, .miniaturizable],
                   backing: .buffered, defer: false)
        title = "Line"
        isReleasedWhenClosed = false
        isRestorable = false
        backgroundColor = .terminalBackground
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
        canvas.didCloseLast = { [weak self] _ in self?.close() }
        canvas.didChangeLayout = { [weak self] in
            guard let self else { return }
            self.restore.isHidden = !self.canvas.zoomed
            self.updateMinimumSize()
        }
        updateMinimumSize()
    }

    private func updateMinimumSize() {
        let size = minimumCanvasSize
        contentMinSize = NSSize(width: size.width + (preview == nil ? 0 : 327), height: size.height)
        if root.bounds.width < contentMinSize.width {
            setContentSize(NSSize(width: contentMinSize.width, height: root.bounds.height))
            setFrame(constrainFrameRect(frame, to: screen), display: true)
        }
        root.needsLayout = true
        root.layoutSubtreeIfNeeded()
    }

    @objc func choosePreview() { chooseSidePreview(directory: canvas.active?.workingDirectory) }

    func openPreview(_ url: URL) {
        guard PreviewFile.canPreview(url) else { return }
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

    override func terminalForClick(at point: NSPoint) -> ShellView? {
        canvas.pane(atWindowPoint: point)
    }

    func isSettingsControl(at windowPoint: NSPoint) -> Bool {
        settings.bounds.contains(settings.convert(windowPoint, from: nil))
    }

    private func prepareSplit(_ required: NSSize) {
        guard let preview, root.bounds.width >= required.width + 327,
              root.bounds.height >= required.height else { return }
        root.sidebarWidth = min(preview.frame.width, root.bounds.width - required.width - 7)
        root.needsLayout = true
        root.layoutSubtreeIfNeeded()
    }

    @objc func splitRight() { canvas.split(.columns, prepare: prepareSplit) }
    @objc func splitBelow() { canvas.split(.rows, prepare: prepareSplit) }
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
        !hasJobs || Self.confirm("关闭窗口")
    }

    func windowWillClose(_ notification: Notification) {
        canvas.shutdown()
        onClose?(self)
    }
}
