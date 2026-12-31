import AppCore
import Foundation

enum PreviewFile {
    static let imageExtensions = [
        "png", "jpg", "jpeg", "gif", "webp", "avif", "bmp", "tiff", "tif", "heic", "heif"
    ]

    static func canPreview(_ url: URL) -> Bool {
        guard case .document = TerminalPath(url) else { return false }
        return FileFormats.isMarkdown(url) || isImage(url)
    }

    static func isImage(_ url: URL) -> Bool {
        !url.hasDirectoryPath && imageExtensions.contains(url.pathExtension.lowercased())
    }
}
