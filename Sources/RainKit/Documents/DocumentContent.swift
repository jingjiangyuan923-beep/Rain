import AppCore
import Foundation
import RainSyntax

/// What a document needs when it opens. HTML and binary previews consume the file URL;
/// only the text editor needs a UTF-8 snapshot and its line index.
package enum DocumentContent: Sendable {
    case filePreview
    case text(String, LineIndex)

    /// Reads the file off the main actor. Returns nil when the file is missing, unreadable,
    /// not UTF-8 text, or the task was cancelled.
    @concurrent
    package static func load(_ url: URL, forEditing: Bool = false) async -> Self? {
        if !forEditing, PreviewKind(url)?.usesFilePreview == true {
            guard (try? url.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true,
                  FileManager.default.isReadableFile(atPath: url.path) else { return nil }
            return .filePreview
        }
        guard !Task.isCancelled, let value = try? readUTF8File(url, limit: nil), !Task.isCancelled else { return nil }
        return .text(value, LineIndex(value))
    }
}
