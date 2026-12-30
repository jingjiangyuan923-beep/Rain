import AppCore
import AppKit
import RainKit

final class Preview: Pane, PreviewHost {
    static let barHeight: CGFloat = 36

    let url: URL
    let kind: PreviewKind
    let editable: Bool

    let bar = Pane(.bar)
    let edge = Pane(.border)
    let caption = label("", FontSize.status, .muted, .medium)
    let notice = label("正在载入…", FontSize.notice, .muted)
    let mode = NSSegmentedControl(labels: ["编辑", "预览"], trackingMode: .selectOne, target: nil, action: nil)
    let external = Action("arrow.up.forward.app", "用默认应用打开磁盘文件")
    let reload = Action("arrow.clockwise", "刷新预览")
    let smaller = Action("minus.magnifyingglass", "缩小")
    let larger = Action("plus.magnifyingglass", "放大")
    let fit = Action("arrow.up.left.and.arrow.down.right", "适合窗口")
    let bold = Action("bold", "加粗")
    let italic = Action("italic", "斜体")
    let inlineCode = Action("chevron.left.forwardslash.chevron.right", "行内代码")

    private(set) var showing = true
    private let baseCaption: String
    private lazy var renderer: any PreviewRenderer = makeRenderer()
    private var body: NSView?
    private var started = false
    private var source: String?
    private(set) var interactive = false

    var edited: (String) -> Void = { _ in }
    var sourceRequested: () -> Void = {}
    var modeChanged: () -> Void = {}
    var sessionChanged: () -> Void = {}
    var sessionSaved: () -> Void = {}

    var editingOffice: Bool { renderer.editingOffice }
    var composing: Bool { renderer.composing }
    var focusView: NSView { renderer.focusView ?? body ?? self }
    var sessionNotice: String? { renderer.sessionNotice }
    var sessionWarning: Bool { renderer.sessionWarning }
    var sessionDirty: Bool { renderer.sessionDirty }
    var sessionConflict: Bool { renderer.sessionConflict }

    var statusLabel: String {
        let ext = url.pathExtension.uppercased()
        if editingOffice { return "\(ext)     正文编辑" }
        return ext + (kind == .markdown ? "     可编辑预览" : "     预览")
    }

    init(_ kind: PreviewKind, url: URL) {
        self.kind = kind
        self.url = url
        let isEditable = kind.isEditable(for: url)
        self.editable = isEditable
        self.baseCaption = isEditable ? url.pathExtension.uppercased() : "\(url.pathExtension.uppercased())   ·   只读"
        super.init(.bg)

        add(bar, edge, caption, mode, external, reload, smaller, larger, fit, notice)
        if kind == .markdown {
            mode.setLabel("源码", forSegment: 0)
            add(bold, italic, inlineCode)
            for (button, name) in [(bold, "strong"), (italic, "em"), (inlineCode, "code")] {
                button.run = { [weak self] in self?.command(name) }
            }
        }
        if kind == .html {
            mode.segmentCount = 3
            mode.setLabel("源码", forSegment: 0)
            mode.setLabel("静态预览", forSegment: 1)
            mode.setLabel("交互预览", forSegment: 2)
            mode.setToolTip("运行当前 HTML 的内嵌脚本，仅用于可信文件", forSegment: 2)
        }

        notice.alignment = .center
        mode.controlSize = .small
        mode.selectedSegment = 1
        mode.target = self
        mode.action = #selector(switchMode)
        mode.isHidden = !editable
        caption.stringValue = baseCaption

        external.run = {
            if !NSWorkspace.shared.open(url) { _ = Alerts.choose("无法打开文件", detail: url.path, choices: ["好"]) }
        }
        reload.run = { [weak self] in self?.refresh() }
        smaller.run = { [weak self] in self?.renderer.zoom(factor: 1 / 1.15) }
        larger.run = { [weak self] in self?.renderer.zoom(factor: 1.15) }
        fit.run = { [weak self] in self?.renderer.resetZoom() }
        updateControls()
    }

    required init?(coder: NSCoder) { fatalError() }

    private func makeRenderer() -> any PreviewRenderer {
        switch kind {
        case .image: ImagePreview(url: url, baseCaption: baseCaption, host: self)
        case .pdf: PDFPreview(url: url, host: self)
        case .html: HTMLPreview(url: url, host: self)
        case .markdown: MarkdownPreview(url: url, host: self)
        case .office: OfficePreview(url: url, baseCaption: baseCaption, host: self)
        case .video: VideoPreview(url: url, host: self)
        }
    }

    // AppKit views are released on the main thread; assumeIsolated traps if that ever changes.
    deinit { MainActor.assumeIsolated { teardown() } }

    override func layout() {
        super.layout()
        let w = bounds.width
        bar.place(0, 0, w, Self.barHeight)
        let rule = WorkspaceMetrics.rule
        edge.place(0, Self.barHeight - rule, w, rule)
        mode.place(12, 5, kind == .html ? 217 : 112, 26)

        var rightX = w - 11
        let trailing: [(Action, CGFloat, CGFloat)] = [
            (external, 26, 5), (reload, 26, 9),
            (fit, 26, 5), (larger, 26, 5), (smaller, 26, 10),
            (inlineCode, 25, 3), (italic, 25, 3), (bold, 25, 0)
        ]
        for (button, width, gap) in trailing where !button.isHidden {
            rightX -= width
            button.place(rightX, 5, width, 26)
            rightX -= gap
        }

        let captionX: CGFloat = editable ? mode.frame.maxX + 13 : 16
        caption.place(captionX, 9, max(0, rightX - captionX - 8), 19)
        notice.place(10, max(Self.barHeight + 1, (bounds.height + 12) / 2), w - 20, 24)
        if showing {
            body?.place(0, Self.barHeight, w, bounds.height - Self.barHeight)
        }
    }

    private func updateControls() {
        for button in [fit, larger, smaller] { button.isHidden = !showing || editingOffice || kind == .video }
        if kind == .markdown {
            caption.stringValue = showing ? "可直接编辑" : "Markdown"
            for button in [bold, italic, inlineCode] { button.isHidden = !showing }
        }
        if kind == .html {
            caption.stringValue = !showing ? "HTML" : (interactive ? "已启用内嵌脚本" : "动画请选交互预览")
        }
        external.isHidden = editingOffice
        reload.isHidden = !showing || editingOffice
        body?.isHidden = !showing
        notice.isHidden = !showing || body != nil
        needsLayout = true
    }

    // MARK: - Public facade

    func flushSession(force: Bool = false) -> Bool { renderer.flushSession(force: force) }
    func mayCloseSession() -> Bool { renderer.mayCloseSession() }

    func handleExternalDiskChange(exists: Bool) {
        if kind == .office {
            renderer.handleExternalDiskChange(exists: exists)
            return
        }
        if !exists {
            renderer.teardown()
            rendererDidShowNotice("磁盘上的文件已移除或无法访问。")
            return
        }
        update(nil, force: true)
    }

    func pause() { renderer.pause() }

    func teardown() {
        renderer.teardown()
        body?.removeFromSuperview()
        body = nil
    }

    func command(_ name: String) {
        guard showing || editingOffice else { return }
        renderer.command(name)
    }

    @objc private func switchMode() {
        guard editable else { return }
        if kind == .office {
            let enteringEdit = mode.selectedSegment == 0
            if !renderer.setOfficeEditing(enteringEdit) {
                mode.selectedSegment = enteringEdit ? 1 : 0
            }
            return
        }
        if mode.selectedSegment == 0 {
            mode.selectedSegment = interactive ? 2 : 1
            sourceRequested()
            return
        }
        let wasShowing = showing
        interactive = kind == .html && mode.selectedSegment == 2
        showing = true
        updateControls()
        if wasShowing { refresh() } else { modeChanged() }
    }

    func toggle() {
        guard editable else { return }
        mode.selectedSegment = mode.selectedSegment == 0 ? 1 : 0
        switchMode()
    }

    func setLoadingSource(_ loading: Bool) {
        mode.isEnabled = !loading
        if loading { caption.stringValue = "正在读取源码…" }
        else { updateControls() }
    }

    func displaySource() {
        guard showing, kind.isTextBacked else { return }
        mode.selectedSegment = 0
        showing = false
        interactive = false
        if kind == .html {
            teardown()
            source = nil
            started = false
        }
        updateControls()
        modeChanged()
    }

    func update(_ value: @autoclosure () -> String?, force: Bool = false) {
        guard showing, !started || force else { return }
        // Consent to run embedded scripts belongs to this version of the file only.
        if started && force && interactive {
            interactive = false
            mode.selectedSegment = 1
            updateControls()
        }
        source = value()
        started = true
        refresh()
    }

    private func refresh() {
        renderer.refresh(source: source)
    }

    // MARK: - PreviewHost

    func rendererDidDisplay(_ view: NSView) {
        if body !== view {
            body?.removeFromSuperview()
            body = view
            add(view)
            if view is PreviewWebView { EditorPane.deferFileDrops(in: view) }
        }
        updateControls()
    }

    func rendererDidShowNotice(_ message: String) {
        body?.removeFromSuperview()
        body = nil
        notice.stringValue = message
        updateControls()
    }

    func rendererDidUpdateCaption(_ text: String) { caption.stringValue = text }
    func rendererDidChangeControls() { updateControls() }

    func rendererDidEditMarkdown(_ text: String) {
        source = text
        edited(text)
    }

    func rendererDidChangeSession() { sessionChanged() }
    func rendererDidSaveSession() { sessionSaved() }

    func rendererDidRequestFocus(_ view: NSView) {
        if !isHiddenOrHasHiddenAncestor && window?.firstResponder === window {
            window?.makeFirstResponder(view)
        }
    }
}
