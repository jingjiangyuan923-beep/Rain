import AppKit
import PDFKit
import UniformTypeIdentifiers
import WebKit

enum PreviewKind {
    case office, pdf, image, html, markdown

    init?(_ url: URL) {
        switch url.pathExtension.lowercased() {
        case "doc", "docx", "ppt", "pptx": self = .office
        case "pdf": self = .pdf
        case "jpg", "jpeg", "jpe", "jfif", "png", "gif", "bmp", "tif", "tiff",
             "heic", "heif", "webp", "avif", "ico", "icns": self = .image
        case "html", "htm": self = .html
        case "md", "markdown": self = .markdown
        default: return nil
        }
    }

    /// True when the backing file is UTF-8 text edited via `NSTextView`.
    var isTextBacked: Bool { self == .markdown || self == .html }

    /// True when the user can switch between edit and preview modes.
    func isEditable(for url: URL) -> Bool {
        switch self {
        case .markdown, .html: return true
        case .office: return ["docx", "pptx"].contains(url.pathExtension.lowercased())
        case .pdf, .image: return false
        }
    }
}

private final class MarkdownBridge: NSObject, WKScriptMessageHandler {
    weak var preview: Preview?

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard message.frameInfo.isMainFrame, let value = message.body as? [String: Any] else { return }
        preview?.receiveMarkdown(value)
    }
}

private enum MarkdownView {
    static func render(_ source: String, version: Int) -> String {
        """
        <style>
        :root { color-scheme:dark }
        body { max-width:860px; margin:auto; padding:20px 36px 60px; background:#1b1d21; color:#d7dce3;
               font:17px/1.75 -apple-system,system-ui; overflow-wrap:anywhere }
        h1,h2,h3,h4 { line-height:1.35; color:#edf1f5; margin:1.25em 0 .6em }
        h1:first-child,h2:first-child { margin-top:.2em }
        h1,h2 { padding-bottom:.36em; border-bottom:1px solid #373b41 }
        h1 { font-size:1.85em } h2 { font-size:1.45em }
        code,pre { font:15px/1.65 ui-monospace,monospace; background:#292e35; border-radius:5px }
        code { padding:2px 5px; color:#9ecbff } pre { padding:14px 18px; overflow:auto; background:#131619 }
        pre code { padding:0; color:#e0e6ed; background:transparent }
        table { display:block; overflow:auto; border-collapse:collapse }
        th,td { border:1px solid #3e424b; padding:6px 15px } th,tr:nth-child(even) { background:#23272d }
        img { max-width:100% } blockquote { border-left:3px solid #6cb6ff; padding-left:16px; margin-left:0; color:#afb7c6 }
        a { color:#79c4f8 } hr { border:0; border-top:1px solid #3e424b } input { accent-color:#6cb6ff }
        .ProseMirror { outline:none; white-space:pre-wrap; white-space:break-spaces; caret-color:#6cb6ff; min-height:calc(100vh - 90px); overflow-wrap:anywhere }
        .ProseMirror > :first-child { margin-top:0 }
        .ProseMirror li > p { margin:.1em 0 }
        .ProseMirror pre { white-space:pre }
        .ProseMirror-selectednode { outline:2px solid #6cb6ff }
        .ProseMirror:has(>p:only-child>br:only-child) p:before { content:"点击开始编辑…"; pointer-events:none; position:absolute; color:#828791 }
        </style>
        <div hidden id="rain-source" data-version="\(version)">\(Data(source.utf8).base64EncodedString())</div>
        """
    }
}

// Serve only allowlisted local images, stylesheets, and fonts from the document's directory.
private final class LocalAssets: NSObject, WKURLSchemeHandler {
    private nonisolated static let allowedExtensions: Set<String> = [
        "png", "jpg", "jpeg", "gif", "svg", "webp", "avif", "bmp", "ico",
        "css", "woff", "woff2", "ttf", "otf"
    ]
    private static let chartsQueue: OperationQueue = {
        let q = OperationQueue()
        q.qualityOfService = .userInitiated
        q.maxConcurrentOperationCount = 2
        return q
    }()

    var root: URL
    let officeExport: Bool
    var activeRequests = Set<ObjectIdentifier>()

    init(_ file: URL, officeExport: Bool) {
        self.officeExport = officeExport
        self.root = file.deletingLastPathComponent().resolvingSymlinksInPath()
    }

    func webView(_ webView: WKWebView, start task: WKURLSchemeTask) {
        guard let url = task.request.url, url.host == "local" else {
            task.didFailWithError(URLError(.unsupportedURL))
            return
        }
        let id = ObjectIdentifier(task)
        activeRequests.insert(id)
        let directory = root
        let isChart = officeExport
            && url.path.range(of: #"^/Attachment[0-9]+\.pdf$"#, options: [.regularExpression, .caseInsensitive]) != nil
        let work: @Sendable () -> Void = { [weak self] in
            let file = directory.appendingPathComponent(url.path).standardizedFileURL.resolvingSymlinksInPath()
            let ext = file.pathExtension.lowercased()
            var data: Data?
            if file.pathComponents.starts(with: directory.pathComponents),
               Self.allowedExtensions.contains(ext) || isChart,
               let info = try? file.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]),
               info.isRegularFile == true,
               (info.fileSize ?? Int.max) < 32 * 1024 * 1024 {
                data = isChart ? OfficeCopy.chartImage(file) : (try? Data(contentsOf: file))
            }
            let bytes = data
            DispatchQueue.main.async { [weak self] in
                guard self?.activeRequests.remove(id) != nil else { return }
                guard let bytes else {
                    task.didFailWithError(URLError(.fileDoesNotExist))
                    return
                }
                let mime = isChart ? "image/png"
                    : ext == "css" ? "text/css"
                    : UTType(filenameExtension: ext)?.preferredMIMEType ?? "application/octet-stream"
                task.didReceive(URLResponse(url: url, mimeType: mime, expectedContentLength: bytes.count, textEncodingName: nil))
                task.didReceive(bytes)
                task.didFinish()
            }
        }
        if isChart { Self.chartsQueue.addOperation(work) }
        else { DispatchQueue.global(qos: .userInitiated).async(execute: work) }
    }

    func webView(_ webView: WKWebView, stop task: WKURLSchemeTask) {
        activeRequests.remove(ObjectIdentifier(task))
    }
}

final class Preview: Pane, WKNavigationDelegate {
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

    private(set) var composing = false
    private(set) var showing = true
    private(set) var web: WKWebView?
    private(set) var pdf: PageScroll?
    private(set) var session: OfficeSession?

    var edited: (String) -> Void = { _ in }
    var modeChanged: () -> Void = {}
    var sessionChanged: () -> Void = {}
    var sessionSaved: () -> Void = {}

    private var office: OfficeCopy?
    private var assets: LocalAssets?
    private var body: NSView?
    var image: ImageScroll? { body as? ImageScroll }
    private var generation = 0
    private var started = false
    private var source = ""

    var editingOffice: Bool { session != nil }
    var focusView: NSView { pdf?.selectionView ?? body ?? self }

    // Unified session facade so Document doesn't reach into OfficeSession internals directly.
    var sessionNotice: String? { session?.message }
    var sessionWarning: Bool { session?.failed == true }
    var sessionDirty: Bool { session?.dirty ?? false }
    var sessionConflict: Bool { session?.conflict ?? false }

    var statusLabel: String {
        let ext = url.pathExtension.uppercased()
        if editingOffice { return "\(ext)     正文编辑" }
        return ext + (kind == .markdown ? "     可编辑预览" : "     预览")
    }

    init(_ kind: PreviewKind, url: URL) {
        self.kind = kind
        self.url = url
        self.editable = kind.isEditable(for: url)
        super.init(.bg)

        add(bar, edge, caption, mode, external, reload, smaller, larger, fit, notice)
        if kind == .markdown {
            mode.setLabel("源码", forSegment: 0)
            add(bold, italic, inlineCode)
            for (button, name) in [(bold, "strong"), (italic, "em"), (inlineCode, "code")] {
                button.run = { [weak self] in self?.command(name) }
            }
        }

        notice.alignment = .center
        mode.controlSize = .small
        mode.selectedSegment = 1
        mode.target = self
        mode.action = #selector(switchMode)
        mode.isHidden = !editable
        caption.stringValue = defaultCaption()

        external.run = {
            if !NSWorkspace.shared.open(url) { _ = prompt("无法打开文件", url.path, ["好"]) }
        }
        reload.run = { [weak self] in self?.refresh() }
        smaller.run = { [weak self] in self?.zoom(1 / 1.15) }
        larger.run = { [weak self] in self?.zoom(1.15) }
        fit.run = { [weak self] in
            self?.pdf?.scale(1)
            self?.image?.scale(1)
            self?.web?.pageZoom = 1
        }
        updateControls()
    }

    required init?(coder: NSCoder) { fatalError() }

    deinit { teardown() }

    private func defaultCaption() -> String {
        let ext = url.pathExtension.uppercased()
        return editable ? ext : "\(ext)   ·   只读"
    }

    override func layout() {
        super.layout()
        let w = bounds.width
        bar.place(0, 0, w, Self.barHeight)
        edge.place(0, Self.barHeight - 1, w, 1)
        mode.place(12, 5, 112, 26)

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

        let captionX: CGFloat = editable ? 137 : 16
        caption.place(captionX, 9, max(0, rightX - captionX - 8), 19)
        notice.place(10, max(Self.barHeight + 1, (bounds.height + 12) / 2), w - 20, 24)
        if showing {
            body?.place(0, Self.barHeight, w, bounds.height - Self.barHeight)
        }
    }

    private func updateControls() {
        for button in [fit, larger, smaller] { button.isHidden = !showing || editingOffice }
        if kind == .markdown {
            caption.stringValue = showing ? "可直接编辑" : "Markdown"
            for button in [bold, italic, inlineCode] { button.isHidden = !showing }
        }
        external.isHidden = editingOffice
        reload.isHidden = !showing || editingOffice
        body?.isHidden = !showing
        notice.isHidden = !showing || body != nil
        needsLayout = true
    }

    // MARK: - Session & lifecycle

    func flushSession(force: Bool = false) -> Bool {
        guard let session else { return true }
        session.flush(force: force)
        return !session.dirty
    }

    func mayCloseSession() -> Bool {
        session?.mayClose() ?? true
    }

    func handleExternalDiskChange(exists: Bool) {
        if let session {
            session.externalChange(exists: exists)
            return
        }
        if !exists {
            generation += 1
            showError("磁盘上的文件已移除或无法访问。")
            return
        }
        update("", force: true)
    }

    func teardown() {
        generation += 1
        session?.invalidate()
        session = nil
        office?.cancel()
        office = nil
        if let web {
            web.stopLoading()
            if kind == .markdown {
                web.configuration.userContentController.removeScriptMessageHandler(forName: "rainChange", contentWorld: .defaultClient)
            }
            web.removeFromSuperview()
        }
        web = nil
        body?.removeFromSuperview()
        body = nil
    }

    // MARK: - Commands & mode switching

    func command(_ name: String) {
        if let session {
            session.command(name)
            return
        }
        guard kind == .markdown, showing, let web else { return }
        window?.makeFirstResponder(web)
        web.callAsyncJavaScript("window.rainCommand(name)", arguments: ["name": name], in: nil, in: .defaultClient, completionHandler: nil)
    }

    fileprivate func receiveMarkdown(_ data: [String: Any]) {
        guard kind == .markdown else { return }
        if let message = data["error"] as? String {
            NSLog("Markdown preview: %@", message)
            showError("预览载入失败，请切换到源码编辑。")
            return
        }
        guard let version = data["version"] as? Int, generation == version else { return }
        if let marked = data["composing"] as? Bool { composing = marked }
        guard let value = data["text"] as? String, !source.utf8.elementsEqual(value.utf8) else { return }
        source = value
        edited(value)
    }

    private func zoom(_ factor: CGFloat) {
        guard !editingOffice else { return }
        if let pdf {
            pdf.scale(pdf.zoom * factor)
            return
        }
        if let image {
            image.scale(image.zoom * factor)
            return
        }
        if body === web, let web {
            web.pageZoom = min(4, max(0.3, web.pageZoom * factor))
        }
    }

    private func startOfficeEdit() {
        guard let script = AppResources.script(in: "Office", named: "main.js") else {
            mode.selectedSegment = 1
            return
        }
        generation += 1
        office?.cancel()
        office = nil
        web?.stopLoading()
        web?.removeFromSuperview()
        web = nil

        let task = OfficeSession(url)
        session = task
        task.changed = { [weak self] in self?.sessionChanged() }
        task.didWrite = { [weak self] in self?.sessionSaved() }

        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.defaultWebpagePreferences.allowsContentJavaScript = false
        let user = config.userContentController
        user.add(task, contentWorld: .defaultClient, name: "rainOffice")
        user.addUserScript(WKUserScript(source: script, injectionTime: .atDocumentEnd, forMainFrameOnly: true, in: .defaultClient))

        let view = WKWebView(frame: .zero, configuration: config)
        view.navigationDelegate = self
        view.underPageBackgroundColor = .bg
        view.pageZoom = 1.15
        display(view)
        task.begin(view)
        caption.stringValue = "正文编辑"
        sessionChanged()
    }

    @objc private func switchMode() {
        guard editable else { return }
        if kind == .office {
            if mode.selectedSegment == 0 {
                if session == nil { startOfficeEdit() }
            } else {
                if let session, !session.mayClose() {
                    mode.selectedSegment = 0
                    return
                }
                session?.invalidate()
                session = nil
                sessionChanged()
                body?.removeFromSuperview()
                body = nil
                notice.stringValue = "正在更新预览…"
                updateControls()
                refresh()
            }
            return
        }
        showing = mode.selectedSegment == 1
        updateControls()
        modeChanged()
    }

    func toggle() {
        guard editable else { return }
        mode.selectedSegment = mode.selectedSegment == 1 ? 0 : 1
        switchMode()
    }

    func update(_ value: String, force: Bool = false) {
        guard showing, !started || force || !value.utf8.elementsEqual(source.utf8) else { return }
        source = value
        started = true
        refresh()
    }

    private func display(_ view: NSView) {
        if body !== view {
            body?.removeFromSuperview()
            body = view
            add(view)
        }
        updateControls()
    }

    private func showError(_ message: String) {
        body?.removeFromSuperview()
        body = nil
        notice.stringValue = message
        updateControls()
    }

    private func refresh() {
        generation += 1
        composing = false
        let request = generation
        let file = url

        switch kind {
        case .image:
            notice.stringValue = "正在载入图片…"
            DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                let result = ImageScroll.decode(file)
                DispatchQueue.main.async { [weak self] in
                    guard let self, request == generation else { return }
                    guard let result else {
                        caption.stringValue = defaultCaption()
                        showError("无法读取图片，请检查文件格式和读取权限。")
                        return
                    }
                    caption.stringValue = "\(defaultCaption())   ·   \(result.width) × \(result.height)"
                    display(ImageScroll(result.image))
                }
            }

        case .office:
            if let session {
                session.externalChange()
                return
            }
            if body == nil { notice.stringValue = "正在本机生成预览…" }
            office?.cancel()
            let snapshot = OfficeCopy()
            office = snapshot
            DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                let result = try? snapshot.convert(file)
                DispatchQueue.main.async { [weak self] in
                    guard let self, request == generation else { return }
                    guard let (htmlFile, html) = result else {
                        showError("无法生成文档预览，请用右上角的按钮在默认应用中打开。")
                        return
                    }
                    pdf = nil
                    caption.stringValue = defaultCaption()
                    renderHTML(html, assetFile: htmlFile)
                }
            }

        case .pdf:
            DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                var pages = [CGPDFPage]()
                if let document = CGPDFDocument(file as CFURL), document.isUnlocked, document.numberOfPages > 0 {
                    pages = (1...document.numberOfPages).compactMap { document.page(at: $0) }
                }
                let selectable = PDFDocument(url: file)
                DispatchQueue.main.async { [weak self] in
                    guard let self, request == generation else { return }
                    guard !pages.isEmpty else {
                        showError("PDF 已加密或无法读取，请用右上角的按钮在默认应用中打开。")
                        return
                    }
                    let view = PageScroll(pages, textDocument: selectable)
                    pdf = view
                    caption.stringValue = "PDF   ·   \(view.count) 页"
                    display(view)
                    if !isHiddenOrHasHiddenAncestor && window?.firstResponder === window {
                        window?.makeFirstResponder(view.selectionView)
                    }
                }
            }

        case .html:
            renderHTML(source)

        case .markdown:
            renderHTML(MarkdownView.render(source, version: request))
        }
    }

    private func renderHTML(_ html: String, assetFile: URL? = nil) {
        if web == nil {
            let config = WKWebViewConfiguration()
            config.websiteDataStore = .nonPersistent()
            if kind == .markdown {
                guard let script = AppResources.script(in: "Markdown", named: "editor.js") else {
                    showError("缺少 Markdown 编辑组件。")
                    return
                }
                let bridge = MarkdownBridge()
                bridge.preview = self
                let user = config.userContentController
                user.add(bridge, contentWorld: .defaultClient, name: "rainChange")
                user.addUserScript(WKUserScript(source: script, injectionTime: .atDocumentEnd, forMainFrameOnly: true, in: .defaultClient))
            }
            config.defaultWebpagePreferences.allowsContentJavaScript = false
            let handler = LocalAssets(assetFile ?? url, officeExport: kind == .office)
            assets = handler
            config.setURLSchemeHandler(handler, forURLScheme: "rain-local")

            let view = WKWebView(frame: .zero, configuration: config)
            view.navigationDelegate = self
            view.underPageBackgroundColor = .bg
            web = view
            display(view)
        }

        if let assetFile {
            assets?.root = assetFile.deletingLastPathComponent().resolvingSymlinksInPath()
        }
        let policy = "default-src 'none'; style-src 'unsafe-inline' rain-local:; img-src data: rain-local:; font-src data: rain-local:; base-uri 'none'; form-action 'none'"
        let header = "<!doctype html><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"\(policy)\">"
        // Office exports use unitless CSS lengths that require WebKit's quirks layout mode.
        let page = kind == .office
            ? header.replacingOccurrences(of: "<!doctype html>", with: "")
                + html
                + "<style>html{background:#25282d}body{margin:12px auto!important;background:white;width:max-content;min-height:100%;color:black}body:has(.slide){background:none}</style>"
            : header + html
        if let web { display(web) }
        web?.loadHTMLString(page, baseURL: URL(string: "rain-local://local/")!)
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        let url = action.request.url
        let isLocal = url?.scheme == "rain-local" && url?.host == "local" && url?.path == "/"
        let allow = (isLocal || url?.absoluteString == "about:blank") && action.targetFrame?.isMainFrame == true
        decisionHandler(allow ? .allow : .cancel)
    }
}
