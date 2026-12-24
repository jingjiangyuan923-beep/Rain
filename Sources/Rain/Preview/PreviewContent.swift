import AppCore
import AppKit
import WebKit

enum PreviewKind {
    case office, pdf, image, html, markdown

    init?(_ url: URL) {
        if FileFormats.isOffice(url) { self = .office }
        else if FileFormats.isPDF(url) { self = .pdf }
        else if FileFormats.isImage(url) { self = .image }
        else if FileFormats.isHTML(url) { self = .html }
        else if FileFormats.isMarkdown(url) { self = .markdown }
        else { return nil }
    }

    /// True when the backing file is UTF-8 text edited via `NSTextView`.
    var isTextBacked: Bool { self == .markdown || self == .html }

    /// True when the user can switch between edit and preview modes.
    func isEditable(for url: URL) -> Bool {
        switch self {
        case .markdown, .html: return true
        case .office: return FileFormats.isEditableOffice(url)
        case .pdf, .image: return false
        }
    }
}

@MainActor
protocol PreviewHost: AnyObject {
    func rendererDidDisplay(_ view: NSView)
    func rendererDidShowNotice(_ message: String)
    func rendererDidUpdateCaption(_ text: String)
    func rendererDidChangeControls()
    func rendererDidEditMarkdown(_ text: String)
    func rendererDidChangeSession()
    func rendererDidSaveSession()
    func rendererDidRequestFocus(_ view: NSView)
}

@MainActor
protocol PreviewRenderer: AnyObject {
    var focusView: NSView? { get }
    var editingOffice: Bool { get }
    var composing: Bool { get }
    var sessionNotice: String? { get }
    var sessionWarning: Bool { get }
    var sessionDirty: Bool { get }
    var sessionConflict: Bool { get }

    func refresh(source: String)
    func zoom(factor: CGFloat)
    func resetZoom()
    func command(_ name: String)
    func setOfficeEditing(_ editing: Bool) -> Bool
    func handleExternalDiskChange(exists: Bool)
    func flushSession(force: Bool) -> Bool
    func mayCloseSession() -> Bool
    func teardown()
}

extension PreviewRenderer {
    var editingOffice: Bool { false }
    var composing: Bool { false }
    var sessionNotice: String? { nil }
    var sessionWarning: Bool { false }
    var sessionDirty: Bool { false }
    var sessionConflict: Bool { false }

    func command(_ name: String) {}
    func setOfficeEditing(_ editing: Bool) -> Bool { true }
    func handleExternalDiskChange(exists: Bool) {
        if !exists { teardown() }
    }
    func flushSession(force: Bool) -> Bool { true }
    func mayCloseSession() -> Bool { true }
}

/// Shared WebKit container for HTML, Markdown, and Office static previews using `rain-local://local/`.
@MainActor
final class RainWebHost: NSObject, WKNavigationDelegate {
    private static let allowedAssetExtensions: Set<String> = [
        "png", "jpg", "jpeg", "gif", "svg", "webp", "avif", "bmp", "ico",
        "css", "woff", "woff2", "ttf", "otf"
    ]
    private static let policy = "default-src 'none'; style-src 'unsafe-inline' rain-local:; img-src data: rain-local:; font-src data: rain-local:; base-uri 'none'; form-action 'none'"

    let webView: PreviewWebView
    let assets: LocalAssetSchemeHandler
    private let messageName: String?

    private nonisolated static let officeChartRule = LocalAssetSchemeHandler.CustomRule(
        matches: { path in
            path.range(of: #"^/Attachment[0-9]+\.pdf$"#, options: [.regularExpression, .caseInsensitive]) != nil
        },
        load: { file in
            OfficeCopy.chartImage(file).map { LocalAssetSchemeHandler.AssetPayload(data: $0, mimeType: "image/png") }
        }
    )

    init(
        rootFile: URL,
        editable: Bool,
        officeExport: Bool = false,
        script: String? = nil,
        messageHandler: (name: String, handler: WKScriptMessageHandler)? = nil
    ) {
        let config = WKWebViewConfiguration()
        if let script {
            config.userContentController.addUserScript(
                WKUserScript(source: script, injectionTime: .atDocumentEnd, forMainFrameOnly: true, in: .defaultClient)
            )
        }
        if let messageHandler {
            config.userContentController.add(messageHandler.handler, contentWorld: .defaultClient, name: messageHandler.name)
            self.messageName = messageHandler.name
        } else {
            self.messageName = nil
        }

        let handler = LocalAssetSchemeHandler(
            root: rootFile.deletingLastPathComponent(),
            pathMode: .relativeToRoot,
            allowedExtensions: Self.allowedAssetExtensions,
            customRule: officeExport ? Self.officeChartRule : nil
        )
        assets = handler
        config.setURLSchemeHandler(handler, forURLScheme: "rain-local")

        webView = PreviewWebView(configuration: config, editable: editable)
        webView.underPageBackgroundColor = .bg
        super.init()
        webView.navigationDelegate = self
    }

    func load(html: String, assetFile: URL? = nil, quirksMode: Bool = false) {
        if let assetFile {
            assets.root = assetFile.deletingLastPathComponent().resolvingSymlinksInPath()
        }
        let meta = "<meta charset=\"utf-8\">\(PreviewHTML.cspMeta(Self.policy))"
        let page = quirksMode ? meta + html : "<!doctype html>" + meta + html
        webView.loadHTMLString(page, baseURL: URL(string: "rain-local://local/")!)
    }

    func zoom(factor: CGFloat) {
        webView.pageZoom = min(4, max(0.3, webView.pageZoom * factor))
    }

    func resetZoom() {
        webView.pageZoom = 1
    }

    func teardown() {
        webView.stopLoading()
        if let messageName {
            webView.configuration.userContentController.removeScriptMessageHandler(forName: messageName, contentWorld: .defaultClient)
        }
        webView.removeFromSuperview()
    }

    func webView(
        _ webView: WKWebView,
        decidePolicyFor action: WKNavigationAction,
        decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
    ) {
        let url = action.request.url
        let isLocal = url?.scheme == "rain-local" && url?.host == "local" && url?.path == "/"
        let allow = (isLocal || url?.absoluteString == "about:blank") && action.targetFrame?.isMainFrame == true
        decisionHandler(allow ? .allow : .cancel)
    }
}

@MainActor
final class HTMLPreview: PreviewRenderer {
    private let url: URL
    private weak var host: PreviewHost?
    private var webHost: RainWebHost?

    var focusView: NSView? { webHost?.webView }

    init(url: URL, host: PreviewHost) {
        self.url = url
        self.host = host
    }

    func refresh(source: String) {
        let container = webHost ?? RainWebHost(rootFile: url, editable: false)
        webHost = container
        host?.rendererDidDisplay(container.webView)
        container.load(html: source)
    }

    func zoom(factor: CGFloat) { webHost?.zoom(factor: factor) }
    func resetZoom() { webHost?.resetZoom() }

    func teardown() {
        webHost?.teardown()
        webHost = nil
    }
}
