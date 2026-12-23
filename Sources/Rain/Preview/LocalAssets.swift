import UniformTypeIdentifiers
import WebKit

// Serve only allowlisted local images, stylesheets, and fonts from the document's directory.
final class LocalAssets: NSObject, WKURLSchemeHandler {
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
