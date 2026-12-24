import AppCore
import AppKit
import WebKit

private final class MarkdownBridge: NSObject, WKScriptMessageHandler {
    weak var owner: MarkdownPreview?

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard message.frameInfo.isMainFrame, let value = message.body as? [String: Any] else { return }
        owner?.receive(value)
    }
}

@MainActor
final class MarkdownPreview: PreviewRenderer {
    private static let editorScript = try? Bundle.module.script("editor", in: "Markdown")

    private let url: URL
    private weak var host: PreviewHost?
    private var webHost: RainWebHost?
    private var generation = 0
    private var latestSource = ""
    private(set) var composing = false

    var focusView: NSView? { webHost?.webView }

    init(url: URL, host: PreviewHost) {
        self.url = url
        self.host = host
    }

    func refresh(source: String?) {
        guard let source else { return }
        generation += 1
        composing = false
        latestSource = source
        if webHost == nil {
            guard let script = Self.editorScript else {
                host?.rendererDidShowNotice("缺少 Markdown 编辑组件。")
                return
            }
            let bridge = MarkdownBridge()
            bridge.owner = self
            webHost = RainWebHost(
                rootFile: url,
                editable: true,
                script: script,
                messageHandler: ("rainChange", bridge)
            )
        }
        guard let webHost else { return }
        host?.rendererDidDisplay(webHost.webView)
        webHost.load(html: Self.markup(for: source, version: generation))
    }

    func zoom(factor: CGFloat) { webHost?.zoom(factor: factor) }
    func resetZoom() { webHost?.resetZoom() }

    func command(_ name: String) {
        guard let web = webHost?.webView else { return }
        web.window?.makeFirstResponder(web)
        web.callAsyncJavaScript(
            "window.rainCommand(name)",
            arguments: ["name": name],
            in: nil,
            in: .defaultClient,
            completionHandler: nil
        )
    }

    fileprivate func receive(_ data: [String: Any]) {
        if let message = data["error"] as? String {
            NSLog("Markdown preview: %@", message)
            host?.rendererDidShowNotice("预览载入失败，请切换到源码编辑。")
            return
        }
        guard let version = data["version"] as? Int, generation == version else { return }
        if let marked = data["composing"] as? Bool { composing = marked }
        guard let value = data["text"] as? String, !latestSource.utf8.elementsEqual(value.utf8) else { return }
        latestSource = value
        host?.rendererDidEditMarkdown(value)
    }

    func teardown() {
        generation += 1
        composing = false
        webHost?.teardown()
        webHost = nil
    }

    private static func markup(for source: String, version: Int) -> String {
        """
        <style>
        :root { color-scheme:dark; --accent:\(NSColor.accent.cssHex); --rule:\(NSColor.border.cssHex);
                --inset:\(NSColor.bar.cssHex); --raised:\(NSColor.raised.cssHex) }
        body { max-width:860px; margin:auto; padding:20px 36px 60px; background:\(NSColor.bg.cssHex); color:\(NSColor.fg.cssHex);
               font:17px/1.75 -apple-system,system-ui; overflow-wrap:anywhere }
        h1,h2,h3,h4 { line-height:1.35; color:#f0f3f7; margin:1.25em 0 .6em }
        h1:first-child,h2:first-child { margin-top:.2em }
        h1,h2 { padding-bottom:.36em; border-bottom:1px solid var(--rule) }
        h1 { font-size:1.85em } h2 { font-size:1.45em }
        code,pre { font:15px/1.65 ui-monospace,monospace; background:var(--raised); border-radius:5px }
        code { padding:2px 5px; color:#9ecbff } pre { padding:14px 18px; overflow:auto; background:var(--inset) }
        pre code { padding:0; color:#e6ebf2; background:transparent }
        table { display:block; overflow:auto; border-collapse:collapse }
        th,td { border:1px solid var(--rule); padding:6px 15px } th,tr:nth-child(even) { background:var(--raised) }
        img { max-width:100% } blockquote { border-left:3px solid var(--accent); padding-left:16px; margin-left:0; color:#bac2d0 }
        a { color:var(--accent) } hr { border:0; border-top:1px solid var(--rule) } input { accent-color:var(--accent) }
        .ProseMirror { outline:none; white-space:pre-wrap; white-space:break-spaces; caret-color:var(--accent); min-height:calc(100vh - 90px); overflow-wrap:anywhere }
        .ProseMirror > :first-child { margin-top:0 }
        .ProseMirror li > p { margin:.1em 0 }
        .ProseMirror pre { white-space:pre }
        .ProseMirror-selectednode { outline:2px solid var(--accent) }
        .ProseMirror:has(>p:only-child>br:only-child) p:before { content:"点击开始编辑…"; pointer-events:none; position:absolute; color:#8d95a3 }
        </style>
        <div hidden id="rain-source" data-version="\(version)">\(Data(source.utf8).base64EncodedString())</div>
        """
    }
}
