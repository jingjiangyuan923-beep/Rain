import AppKit
import JavaScriptCore
import WebKit
import UniformTypeIdentifiers

private enum MarkdownRenderer {
    static let queue = DispatchQueue(label: "Line.markdown", qos: .userInitiated)

    // Evaluate only the bundled parser. Pass document contents as data, never script.
    static func load(_ url: URL) throws -> (source: String, body: String) {
        let info = try url.resourceValues(forKeys: [.fileSizeKey, .isRegularFileKey])
        guard info.isRegularFile == true else { throw CocoaError(.fileReadUnsupportedScheme) }
        guard (info.fileSize ?? 0) <= 4 * 1024 * 1024 else { throw CocoaError(.fileReadTooLarge) }
        let source = try String(contentsOf: url, encoding: .utf8)
        guard let script = Bundle.module.url(forResource: "markdown-it.min", withExtension: "js", subdirectory: "Markdown"),
              let context = JSContext() else { throw CocoaError(.fileNoSuchFile) }
        context.evaluateScript(try String(contentsOf: script, encoding: .utf8))
        guard let renderer = Bundle.module.url(forResource: "render", withExtension: "js", subdirectory: "Markdown")
        else { throw CocoaError(.fileNoSuchFile) }
        let parser = context.evaluateScript(try String(contentsOf: renderer, encoding: .utf8))
        guard let result = parser?.invokeMethod("render", withArguments: [source]),
              result.isString, let html = result.toString() else { throw CocoaError(.fileReadCorruptFile) }
        return (source, html)
    }
}

// The document may reference images below its directory, including after symlink resolution.
private final class LocalImages: NSObject, WKURLSchemeHandler {
    var directory: URL?

    func webView(_ webView: WKWebView, start task: WKURLSchemeTask) {
        guard let url = task.request.url, url.host == "local", let directory else {
            task.didFailWithError(URLError(.badURL))
            return
        }
        let file = URL(fileURLWithPath: url.path).standardizedFileURL.resolvingSymlinksInPath()
        guard file.pathComponents.starts(with: directory.pathComponents),
              LocalPath.isImage(file),
              let type = UTType(filenameExtension: file.pathExtension)?.preferredMIMEType,
              let info = try? file.resourceValues(forKeys: [.fileSizeKey, .isRegularFileKey]),
              info.isRegularFile == true, (info.fileSize ?? 0) <= 16 * 1024 * 1024,
              let data = try? Data(contentsOf: file, options: .mappedIfSafe) else {
            task.didFailWithError(URLError(.noPermissionsToReadFile))
            return
        }
        task.didReceive(URLResponse(url: url, mimeType: type, expectedContentLength: data.count, textEncodingName: nil))
        task.didReceive(data)
        task.didFinish()
    }

    func webView(_ webView: WKWebView, stop task: WKURLSchemeTask) {}
}

final class PreviewSidebar: NSView, WKNavigationDelegate {
    override var isFlipped: Bool { true }
    private let images = LocalImages()
    private let name = NSTextField(labelWithString: "")
    private let path = NSButton()
    private let mode = NSSegmentedControl(labels: ["预览", "源码"], trackingMode: .selectOne, target: nil, action: nil)
    private let copyButton = NSButton()
    private let backButton = NSButton()
    private let browserButton = NSButton()
    private var history = [URL]()
    private let reloadButton = NSButton()
    private let closeButton = NSButton()
    let web: WKWebView
    private(set) var url: URL
    private var rendered: (source: String, body: String)?
    private var generation = 0
    var showingSource: Bool { mode.selectedSegment == 1 }

    init(url: URL) {
        self.url = url
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.defaultWebpagePreferences.allowsContentJavaScript = false
        config.setURLSchemeHandler(images, forURLScheme: "line-file")
        web = WKWebView(frame: .zero, configuration: config)
        super.init(frame: .zero)
        wantsLayer = true
        layer?.backgroundColor = NSColor(rgb: 0x191F28).cgColor
        web.underPageBackgroundColor = .canvas
        web.navigationDelegate = self
        name.font = .systemFont(ofSize: 14, weight: .semibold)
        name.lineBreakMode = .byTruncatingMiddle
        mode.target = self
        mode.action = #selector(render)
        mode.controlSize = .small
        mode.selectedSegment = 0
        path.isBordered = false
        path.alignment = .left
        path.lineBreakMode = .byTruncatingMiddle
        path.target = self
        path.action = #selector(reveal)
        func tool(_ button: NSButton, _ image: String, _ title: String, _ action: Selector) {
            button.bezelStyle = .recessed
            button.showsBorderOnlyWhileMouseInside = true
            button.image = NSImage(systemSymbolName: image, accessibilityDescription: title)
            button.imagePosition = .imageOnly
            button.toolTip = title
            button.setAccessibilityLabel(title)
            button.target = self
            button.action = action
        }
        tool(copyButton, "doc.on.doc", "复制完整路径", #selector(copyPath))
        tool(backButton, "chevron.left", "返回上一个预览", #selector(goBack))
        tool(browserButton, "safari", "在浏览器中打开图片", #selector(openImageInBrowser))
        tool(reloadButton, "arrow.clockwise", "重新载入  ⌘R", #selector(reload))
        tool(closeButton, "xmark", "关闭侧栏", #selector(closeSidebar))
        for view in [web, name, mode, path, reloadButton, closeButton, copyButton, backButton, browserButton] {
            addSubview(view)
        }
        load(url)
    }

    required init?(coder: NSCoder) { fatalError() }

    override func layout() {
        super.layout()
        let w = bounds.width
        backButton.frame = NSRect(x: 6, y: 7, width: 27, height: 27)
        let left: CGFloat = backButton.isHidden ? 16 : 36
        name.frame = NSRect(x: left, y: 11, width: max(0, w - left - (mode.isHidden ? 110 : 176)), height: 21)
        mode.frame = NSRect(x: w - 172, y: 8, width: 98, height: 26)
        browserButton.frame = NSRect(x: w - 102, y: 7, width: 29, height: 27)
        reloadButton.frame = NSRect(x: w - 70, y: 7, width: 29, height: 27)
        closeButton.frame = NSRect(x: w - 38, y: 7, width: 29, height: 27)
        path.frame = NSRect(x: 16, y: 36, width: max(0, w - 65), height: 23)
        copyButton.frame = NSRect(x: w - 38, y: 34, width: 29, height: 26)
        web.frame = NSRect(x: 0, y: 66, width: w, height: max(0, bounds.height - 66))
    }

    func load(_ file: URL, preserveMode: Bool = false, remember: Bool = true) {
        generation += 1
        let ticket = generation
        if remember, url != file {
            history.append(url)
            if history.count > 40 { history.removeFirst() }
        }
        url = file
        backButton.isHidden = history.isEmpty
        mode.isHidden = LocalPath.isImage(file)
        browserButton.isHidden = !mode.isHidden
        needsLayout = true
        images.directory = file.deletingLastPathComponent().resolvingSymlinksInPath()
        name.stringValue = file.lastPathComponent
        name.toolTip = file.path
        path.attributedTitle = NSAttributedString(string: file.path, attributes: [
            .foregroundColor: NSColor.mintAccent, .font: NSFont.systemFont(ofSize: 12)])
        path.toolTip = file.path + "\n在访达中显示"
        if !preserveMode { mode.selectedSegment = 0 }
        rendered = nil
        if LocalPath.isImage(file) {
            web.isHidden = false
            let src = Self.escape(file.lastPathComponent.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? "")
            display("""
            <div class="photo"><a href="\(src)" title="在浏览器中打开图片">
            <img src="\(src)" alt="无法显示图片，点击用浏览器打开"></a></div>
            """)
            return
        }
        web.isHidden = true
        MarkdownRenderer.queue.async { [weak self] in
            let content = Result { try MarkdownRenderer.load(file) }
            DispatchQueue.main.async {
                guard let self, self.generation == ticket else { return }
                self.web.isHidden = false
                switch content {
                case .success(let value):
                    self.rendered = value
                    self.render()
                case .failure(let error):
                    self.display("<p>无法打开文档</p><p>\(Self.escape(error.localizedDescription))</p>")
                }
            }
        }
    }

    @objc func reload() { load(url, preserveMode: true) }
    @objc func goBack() {
        if let previous = history.popLast() { load(previous, remember: false) }
    }
    @objc private func openImageInBrowser() {
        (window as? TerminalWindow)?.openBrowser(url)
    }
    @objc private func copyPath() { LocalPath.copy(url) }
    @objc private func reveal() { NSWorkspace.shared.activateFileViewerSelecting([url]) }
    @objc private func closeSidebar() { (window as? TerminalWindow)?.closePreview() }

    func toggleMode() {
        guard !mode.isHidden else { return }
        mode.selectedSegment = showingSource ? 0 : 1
        render()
    }

    private static func escape(_ value: String) -> String {
        value.replacingOccurrences(of: "&", with: "&amp;")
            .replacingOccurrences(of: "<", with: "&lt;").replacingOccurrences(of: ">", with: "&gt;")
    }

    @objc private func render() {
        guard let rendered else { return }
        display(showingSource ? "<pre class='source'>\(Self.escape(rendered.source))</pre>" : rendered.body)
    }

    private func display(_ body: String) {
        var base = URLComponents()
        base.scheme = "line-file"
        base.host = "local"
        base.path = url.path
        web.loadHTMLString("""
        <!doctype html><html><head><meta charset="utf-8">
        <meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src line-file:; base-uri 'none'; form-action 'none'">
        <style>
        :root{color-scheme:dark;background:#11151c;color:#e1e6ee;font:15px/1.72 -apple-system,sans-serif}
        body{max-width:760px;margin:auto;padding:20px 24px 60px;overflow-wrap:anywhere}
        h1,h2,h3,h4{line-height:1.35;margin:1.35em 0 .65em}h1{font-size:1.7em}h2{font-size:1.35em}
        h1,h2{border-bottom:1px solid #323e4e;padding-bottom:.35em}body>:first-child{margin-top:0}
        a{color:#71dec6}pre,code{font:13px/1.65 ui-monospace,monospace;background:#202833;border-radius:5px}
        code{padding:2px 4px}pre{overflow:auto;padding:14px}pre code{padding:0}
        pre.source{background:none;padding:0;white-space:pre-wrap}blockquote{margin:1em 0;padding-left:14px;border-left:3px solid #71dec6;color:#b5c3d1}
        table{border-collapse:collapse;display:block;overflow:auto}th,td{border:1px solid #344052;padding:5px 10px}
        th{background:#202833}img{max-width:100%}ul,ol{padding-left:1.5em}hr{border:0;border-top:1px solid #344052}
        a img{cursor:zoom-in;border-radius:5px}.remote{display:inline-block;background:#202833;padding:3px 10px;border-radius:6px}
        body:has(.photo){padding:0;max-width:none}.photo{display:grid;place-items:center;min-height:100vh}
        .photo img{display:block;max-width:calc(100vw - 28px);max-height:calc(100vh - 28px);cursor:pointer}
        </style></head><body>\(body)</body></html>
        """, baseURL: base.url)
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        guard action.navigationType == .linkActivated else {
            decisionHandler(action.navigationType == .other ? .allow : .cancel)
            return
        }
        decisionHandler(.cancel)
        guard let target = action.request.url else { return }
        follow(target, copyOnly: action.modifierFlags.contains(.option))
    }

    func follow(_ target: URL, copyOnly: Bool = false) {
        guard let host = window as? TerminalWindow else { return }
        if target.scheme == "line-file", target.host == "local", !target.path.isEmpty {
            let folder = url.deletingLastPathComponent().path
            let homePrefix = folder + "/~/"
            let path = target.path.hasPrefix(homePrefix) ? "~/" + target.path.dropFirst(homePrefix.count) : target.path
            guard let file = LocalPath.resolve(path, directory: folder) else {
                let alert = NSAlert()
                alert.messageText = "找不到本地文件"
                alert.informativeText = path
                alert.beginSheetModal(for: host)
                return
            }
            if copyOnly {
                LocalPath.copy(file)
            } else if LocalPath.isImage(url) && file.path == url.path {
                host.openBrowser(file)
            } else {
                host.openLocal(file)
            }
        } else if ["https", "http"].contains(target.scheme) {
            host.openBrowser(target)
        }
    }
}
