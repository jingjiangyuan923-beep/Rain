import AppCore
import Foundation
import RainSyntax

/// HTML and binary previews consume the file URL. Only the editor needs a text snapshot and line index.
enum DocumentContent: Sendable {
    case filePreview
    case text(String, LineIndex)

    @concurrent
    static func load(_ url: URL, forEditing: Bool = false) async -> Self? {
        if !forEditing, PreviewKind(url)?.usesFilePreview == true {
            guard (try? url.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true,
                  FileManager.default.isReadableFile(atPath: url.path) else { return nil }
            return .filePreview
        }
        guard !Task.isCancelled, let value = try? readUTF8File(url, limit: nil), !Task.isCancelled else { return nil }
        return .text(value, LineIndex(value))
    }
}
