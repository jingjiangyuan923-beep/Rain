import Foundation
import UniformTypeIdentifiers
import WebKit

/// Serves allowlisted local files below a root directory for a custom WKWebView URL scheme.
/// Enforces symlink containment, regular-file checks, optional byte limits, and safe task cancellation.
///
/// WebKit calls the handler on the main thread. Files load on a background queue, which only
/// sees Sendable values; the main actor then looks the still-active task up by identifier.
@MainActor
package final class LocalAssetSchemeHandler: NSObject, WKURLSchemeHandler {
    package enum PathMode: Sendable {
        /// Request path is relative to `root` (e.g. `rain-local://local/images/a.png`).
        case relativeToRoot
        /// Request path is an absolute filesystem path contained within `root` (e.g. `line-file://local/Users/.../a.png`).
        case absolute
    }

    package struct AssetPayload: Sendable {
        package let data: Data
        package let mimeType: String

        package init(data: Data, mimeType: String) {
            self.data = data
            self.mimeType = mimeType
        }
    }

    package struct CustomRule: Sendable {
        package let matches: @Sendable (String) -> Bool
        package let load: @Sendable (URL) -> AssetPayload?

        package init(
            matches: @escaping @Sendable (String) -> Bool,
            load: @escaping @Sendable (URL) -> AssetPayload?
        ) {
            self.matches = matches
            self.load = load
        }
    }

    private nonisolated static let customQueue: OperationQueue = {
        let queue = OperationQueue()
        queue.qualityOfService = .userInitiated
        queue.maxConcurrentOperationCount = 2
        return queue
    }()

    package var root: URL?
    private let pathMode: PathMode
    private let allowedExtensions: Set<String>
    private let maxFileSize: Int?
    private let customRule: CustomRule?
    private var activeRequests = [ObjectIdentifier: any WKURLSchemeTask]()

    package init(
        root: URL? = nil,
        pathMode: PathMode,
        allowedExtensions: Set<String>,
        maxFileSize: Int? = nil,
        customRule: CustomRule? = nil
    ) {
        self.root = root?.resolvingSymlinksInPath()
        self.pathMode = pathMode
        self.allowedExtensions = allowedExtensions
        self.maxFileSize = maxFileSize
        self.customRule = customRule
    }

    /// Resolve a request path against `root`, returning `nil` if it escapes `root`.
    nonisolated package static func resolveContainedFile(
        requestPath: String,
        root: URL,
        mode: PathMode
    ) -> URL? {
        let resolvedRoot = root.standardizedFileURL.resolvingSymlinksInPath()
        let candidate: URL
        switch mode {
        case .relativeToRoot:
            candidate = resolvedRoot.appendingPathComponent(requestPath)
        case .absolute:
            guard requestPath.hasPrefix("/") else { return nil }
            candidate = URL(fileURLWithPath: requestPath)
        }
        let resolvedFile = candidate.standardizedFileURL.resolvingSymlinksInPath()
        guard resolvedFile.pathComponents.starts(with: resolvedRoot.pathComponents) else { return nil }
        return resolvedFile
    }

    package func webView(_ webView: WKWebView, start task: WKURLSchemeTask) {
        guard let url = task.request.url, url.host == "local", let directory = root else {
            task.didFailWithError(URLError(.unsupportedURL))
            return
        }
        let id = ObjectIdentifier(task)
        activeRequests[id] = task
        let mode = pathMode
        let allowed = allowedExtensions
        let limit = maxFileSize
        let rule = customRule
        let isCustom = rule?.matches(url.path) == true

        let work: @Sendable () -> Void = { [weak self] in
            let payload = Self.loadPayload(
                url: url, root: directory, mode: mode, allowed: allowed, limit: limit, rule: isCustom ? rule : nil
            )
            Task { @MainActor [weak self] in
                guard let task = self?.activeRequests.removeValue(forKey: id) else { return }
                guard let payload else {
                    task.didFailWithError(URLError(.noPermissionsToReadFile))
                    return
                }
                task.didReceive(
                    URLResponse(
                        url: url,
                        mimeType: payload.mimeType,
                        expectedContentLength: payload.data.count,
                        textEncodingName: nil
                    )
                )
                task.didReceive(payload.data)
                task.didFinish()
            }
        }

        if isCustom {
            Self.customQueue.addOperation(work)
        } else {
            DispatchQueue.global(qos: .userInitiated).async(execute: work)
        }
    }

    package func webView(_ webView: WKWebView, stop task: WKURLSchemeTask) {
        activeRequests.removeValue(forKey: ObjectIdentifier(task))
    }

    private nonisolated static func loadPayload(
        url: URL,
        root directory: URL,
        mode: PathMode,
        allowed: Set<String>,
        limit: Int?,
        rule: CustomRule?
    ) -> AssetPayload? {
        guard let file = resolveContainedFile(requestPath: url.path, root: directory, mode: mode),
              let info = try? file.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]),
              info.isRegularFile == true else { return nil }
        if let rule { return rule.load(file) }
        let ext = file.pathExtension.lowercased()
        guard allowed.contains(ext),
              limit.map({ (info.fileSize ?? 0) <= $0 }) ?? true,
              let data = try? Data(contentsOf: file, options: .mappedIfSafe),
              limit.map({ data.count <= $0 }) ?? true else { return nil }
        let mime = ext == "css"
            ? "text/css"
            : UTType(filenameExtension: ext)?.preferredMIMEType ?? "application/octet-stream"
        return AssetPayload(data: data, mimeType: mime)
    }
}
