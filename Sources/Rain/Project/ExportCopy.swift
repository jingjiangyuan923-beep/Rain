import AppKit
import UniformTypeIdentifiers

// Offer a new file at the drop location, never the original URL as a movable item.
final class ExportCopy: NSObject, NSFilePromiseProviderDelegate {
    private let queue: OperationQueue = {
        let q = OperationQueue()
        q.name = "Rain file copies"
        q.qualityOfService = .userInitiated
        q.maxConcurrentOperationCount = 2
        return q
    }()

    func provider(_ item: Entry) -> NSFilePromiseProvider {
        let type = item.folder ? UTType.folder : UTType(filenameExtension: item.url.pathExtension) ?? .data
        let validType = type.conforms(to: .data) || type.conforms(to: .directory) ? type : .data
        let promise = NSFilePromiseProvider(fileType: validType.identifier, delegate: self)
        promise.userInfo = item.url
        return promise
    }

    func filePromiseProvider(_ provider: NSFilePromiseProvider, fileNameForType type: String) -> String {
        (provider.userInfo as? URL)?.lastPathComponent ?? "untitled"
    }

    func operationQueue(for provider: NSFilePromiseProvider) -> OperationQueue { queue }

    nonisolated func filePromiseProvider(
        _ provider: NSFilePromiseProvider,
        writePromiseTo url: URL,
        completionHandler finish: @escaping (Error?) -> Void
    ) {
        guard let source = provider.userInfo as? URL else {
            finish(CocoaError(.fileNoSuchFile))
            return
        }
        let parent = url.deletingLastPathComponent().resolvingSymlinksInPath()
        guard !parent.pathComponents.starts(with: source.resolvingSymlinksInPath().pathComponents) else {
            finish(CocoaError(.fileWriteInvalidFileName))
            return
        }
        do {
            try FileManager.default.copyItem(at: source, to: url)
            finish(nil)
        } catch {
            finish(error)
        }
    }
}
