import AppCore
import AppKit
import WebKit

@MainActor
final class OfficePreview: NSObject, PreviewRenderer, WKNavigationDelegate {
    private static let editorScript = try? Bundle.module.script("main", in: "Office")
    private static let quirksStyle = """
        <style>
        html { background:\(NSColor.bg.cssHex) }
        body { margin:12px auto!important; background:white; width:max-content; min-height:100%; color:black }
        body:has(.slide) { background:none }
        </style>
        """

    private let url: URL
    private let baseCaption: String
    private weak var host: PreviewHost?
    private var webHost: RainWebHost?
    private var editorView: PreviewWebView?
    private var copy: OfficeCopy?
    private var session: OfficeSession?
    private var generation = 0

    var editingOffice: Bool { session != nil }
    var focusView: NSView? { editorView ?? webHost?.webView }
    var sessionNotice: String? { session?.message }
    var sessionWarning: Bool { session?.failed == true }
    var sessionDirty: Bool { session?.dirty ?? false }
    var sessionConflict: Bool { session?.conflict ?? false }

    init(url: URL, baseCaption: String, host: PreviewHost) {
        self.url = url
        self.baseCaption = baseCaption
        self.host = host
    }

    func refresh(source: String?) {
        if let session {
            session.externalChange()
            return
        }
        generation += 1
        let ticket = generation
        let file = url
        if webHost == nil { host?.rendererDidShowNotice("正在本机生成预览…") }
        copy?.cancel()
        let snapshot = OfficeCopy()
        copy = snapshot
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let result = try? snapshot.convert(file)
            DispatchQueue.main.async { [weak self] in
                guard let self, ticket == self.generation else { return }
                guard let (htmlFile, html) = result else {
                    self.host?.rendererDidShowNotice("无法生成文档预览，请用右上角的按钮在默认应用中打开。")
                    return
                }
                let container = self.webHost ?? RainWebHost(rootFile: htmlFile, editable: false, officeExport: true)
                self.webHost = container
                self.host?.rendererDidUpdateCaption(self.baseCaption)
                self.host?.rendererDidDisplay(container.webView)
                // Office exports use unitless CSS lengths that require WebKit's quirks layout mode.
                container.load(html: html + Self.quirksStyle, assetFile: htmlFile, quirksMode: true)
            }
        }
    }

    func setOfficeEditing(_ editing: Bool) -> Bool {
        if editing {
            if session != nil { return true }
            return startEditing()
        }
        if let session, !session.mayClose() { return false }
        session?.invalidate()
        session = nil
        editorView?.removeFromSuperview()
        editorView = nil
        host?.rendererDidChangeSession()
        host?.rendererDidShowNotice("正在更新预览…")
        refresh(source: "")
        return true
    }

    private func startEditing() -> Bool {
        guard let script = Self.editorScript else { return false }
        generation += 1
        copy?.cancel()
        copy = nil
        webHost?.teardown()
        webHost = nil

        let task = OfficeSession(url)
        session = task
        task.changed = { [weak self] in self?.host?.rendererDidChangeSession() }
        task.didWrite = { [weak self] in self?.host?.rendererDidSaveSession() }

        let config = WKWebViewConfiguration()
        config.userContentController.add(task, contentWorld: .defaultClient, name: "rainOffice")
        config.userContentController.addUserScript(
            WKUserScript(source: script, injectionTime: .atDocumentEnd, forMainFrameOnly: true, in: .defaultClient)
        )

        let view = PreviewWebView(configuration: config, editable: true)
        view.navigationDelegate = self
        view.underPageBackgroundColor = .bg
        view.pageZoom = 1.15
        editorView = view
        host?.rendererDidDisplay(view)
        task.begin(view)
        host?.rendererDidUpdateCaption("正文编辑")
        host?.rendererDidChangeSession()
        return true
    }

    func zoom(factor: CGFloat) {
        guard !editingOffice else { return }
        webHost?.zoom(factor: factor)
    }

    func resetZoom() {
        guard !editingOffice else { return }
        webHost?.resetZoom()
    }

    func command(_ name: String) {
        session?.command(name)
    }

    func handleExternalDiskChange(exists: Bool) {
        if let session {
            session.externalChange(exists: exists)
            return
        }
        if !exists {
            generation += 1
            copy?.cancel()
            copy = nil
            host?.rendererDidShowNotice("磁盘上的文件已移除或无法访问。")
            return
        }
        refresh(source: "")
    }

    func flushSession(force: Bool) -> Bool {
        guard let session else { return true }
        session.flush(force: force)
        return !session.dirty
    }

    func mayCloseSession() -> Bool {
        session?.mayClose() ?? true
    }

    func teardown() {
        generation += 1
        session?.invalidate()
        session = nil
        copy?.cancel()
        copy = nil
        editorView?.stopLoading()
        editorView?.removeFromSuperview()
        editorView = nil
        webHost?.teardown()
        webHost = nil
    }

    func webView(
        _ webView: WKWebView,
        decidePolicyFor action: WKNavigationAction,
        decisionHandler: @escaping @MainActor @Sendable (WKNavigationActionPolicy) -> Void
    ) {
        let allow = action.request.url?.absoluteString == "about:blank" && action.targetFrame?.isMainFrame == true
        decisionHandler(allow ? .allow : .cancel)
    }
}
