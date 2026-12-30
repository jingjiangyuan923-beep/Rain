import AppCore
import AppKit
import WebKit

/// Each explicit switch creates a fresh, nonpersistent view without a native script bridge.
@MainActor
final class HTMLPreview: NSObject, PreviewRenderer, WKNavigationDelegate {
    private let url: URL
    private weak var host: PreviewHost?
    private var view: PreviewWebView?
    private var page: HTMLPageHandler?

    var focusView: NSView? { view }

    init(url: URL, host: PreviewHost) {
        self.url = url
        self.host = host
    }

    func refresh(source: String?) {
        let zoom = view?.pageZoom ?? 1
        teardown()
        let page = HTMLPageHandler(file: url, source: source, interactive: host?.interactive == true)
        let config = WKWebViewConfiguration()
        config.mediaTypesRequiringUserActionForPlayback = .all
        config.setURLSchemeHandler(page, forURLScheme: HTMLPageHandler.scheme)
        let view = PreviewWebView(configuration: config, editable: false)
        self.page = page
        self.view = view
        view.navigationDelegate = self
        view.underPageBackgroundColor = .bg
        view.pageZoom = zoom
        host?.rendererDidDisplay(view)
        if let root = HTMLPageHandler.root {
            view.load(URLRequest(url: root, cachePolicy: .reloadIgnoringLocalCacheData))
        }
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 preferences: WKWebpagePreferences,
                 decisionHandler: @escaping @MainActor @Sendable (WKNavigationActionPolicy, WKWebpagePreferences) -> Void) {
        let main = action.targetFrame?.isMainFrame == true
        let allowed = main && action.request.url != nil && action.request.url == HTMLPageHandler.root && webView === view
        if main { preferences.allowsContentJavaScript = allowed && page?.interactive == true }
        decisionHandler(allowed ? .allow : .cancel, preferences)
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation?, withError error: Error) {
        failed(webView, error: error)
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation?, withError error: Error) {
        failed(webView, error: error)
    }

    private func failed(_ webView: WKWebView, error: Error) {
        guard webView === view, (error as? URLError)?.code != .cancelled else { return }
        host?.rendererDidShowNotice("HTML 载入失败，可刷新或在默认浏览器中打开。")
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        guard webView === view else { return }
        host?.rendererDidShowNotice("页面进程已停止，可刷新或在默认浏览器中打开。")
    }

    func zoom(factor: CGFloat) {
        guard let view else { return }
        view.pageZoom = min(4, max(0.3, view.pageZoom * factor))
    }

    func resetZoom() { view?.pageZoom = 1 }
    func pause() { view?.pauseAllMediaPlayback(completionHandler: nil) }

    func teardown() {
        view?.navigationDelegate = nil
        view?.stopLoading()
        page?.cancel()
        page = nil
        view?.removeFromSuperview()
        view = nil
    }
}
