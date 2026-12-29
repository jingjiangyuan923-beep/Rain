import AppCore
import Foundation
import WebKit

/// Read at most one chunk ahead of WebKit. Edited text takes precedence over the on-disk version.
actor HTMLStream {
    static let chunkSize = 256 * 1024
    private let file: URL
    private let source: String?
    private var offset: String.UTF8View.Index?
    private var handle: FileHandle?

    init(file: URL, source: String?) {
        self.file = file
        self.source = source
    }

    func next() throws -> Data? {
        try Task.checkCancellation()
        if let source {
            let bytes = source.utf8
            let start = offset ?? bytes.startIndex
            guard start < bytes.endIndex else { return nil }
            let end = bytes.index(start, offsetBy: Self.chunkSize, limitedBy: bytes.endIndex) ?? bytes.endIndex
            offset = end
            return Data(bytes[start..<end])
        }
        if handle == nil {
            let info = try file.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey])
            guard info.isRegularFile == true, info.isSymbolicLink != true else { throw URLError(.noPermissionsToReadFile) }
            handle = try FileHandle(forReadingFrom: file)
        }
        return try handle?.read(upToCount: Self.chunkSize)
    }

    static func prefix(interactive: Bool) -> Data {
        let policy = interactive
            ? "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; media-src data: blob:; font-src data:; base-uri 'none'; form-action 'none'"
            : "default-src 'none'; style-src 'unsafe-inline' rain-local:; img-src data: rain-local:; media-src data:; font-src data: rain-local:; base-uri 'none'; form-action 'none'"
        return Data("<!doctype html><meta charset=\"utf-8\">\(PreviewHTML.cspMeta(policy))".utf8)
    }
}

@MainActor
final class HTMLPageHandler: NSObject, WKURLSchemeHandler {
    static let scheme = "rain-local"
    static let root = URL(string: "rain-local://local/")

    let interactive: Bool
    private let file: URL
    private let source: String?
    private let assets: LocalAssetSchemeHandler?
    private var loads = [ObjectIdentifier: Task<Void, Never>]()

    init(file: URL, source: String?, interactive: Bool) {
        self.file = file
        self.source = source
        self.interactive = interactive
        // Interactive works are self-contained. Only static pages may request companion files.
        assets = interactive ? nil : LocalAssetSchemeHandler(
            root: file.deletingLastPathComponent(), pathMode: .relativeToRoot,
            allowedExtensions: RainWebHost.allowedAssetExtensions
        )
    }

    func webView(_ webView: WKWebView, start task: WKURLSchemeTask) {
        guard let root = Self.root, task.request.url == root else {
            if let assets { assets.webView(webView, start: task) }
            else { task.didFailWithError(URLError(.noPermissionsToReadFile)) }
            return
        }
        let id = ObjectIdentifier(task)
        let stream = HTMLStream(file: file, source: source)
        let prefix = HTMLStream.prefix(interactive: interactive)
        loads[id] = Task { [weak self] in
            defer { self?.loads[id] = nil }
            do {
                try Task.checkCancellation()
                task.didReceive(URLResponse(url: root, mimeType: "text/html",
                                            expectedContentLength: -1, textEncodingName: "utf-8"))
                try Task.checkCancellation()
                task.didReceive(prefix)
                while let bytes = try await stream.next(), !bytes.isEmpty {
                    try Task.checkCancellation()
                    task.didReceive(bytes)
                }
                if !Task.isCancelled { task.didFinish() }
            } catch {
                if !Task.isCancelled { task.didFailWithError(error) }
            }
        }
    }

    func webView(_ webView: WKWebView, stop task: WKURLSchemeTask) {
        if let load = loads.removeValue(forKey: ObjectIdentifier(task)) { load.cancel() }
        else { assets?.webView(webView, stop: task) }
    }

    func cancel() {
        for load in loads.values { load.cancel() }
        loads.removeAll()
    }
}
