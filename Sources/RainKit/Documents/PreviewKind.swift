import AppCore
import Foundation

/// The renderer Rain uses for a file, decided by its extension. Files without a kind open
/// directly in the plain-text editor.
package enum PreviewKind: Sendable {
    case office, pdf, image, html, markdown, video

    package static let videoExtensions: Set<String> = ["mp4", "m4v", "mov"]

    package init?(_ url: URL) {
        if FileFormats.isOffice(url) { self = .office }
        else if FileFormats.isPDF(url) { self = .pdf }
        else if FileFormats.isImage(url) { self = .image }
        else if FileFormats.isHTML(url) { self = .html }
        else if FileFormats.isMarkdown(url) { self = .markdown }
        else if !url.hasDirectoryPath, Self.videoExtensions.contains(url.pathExtension.lowercased()) { self = .video }
        else { return nil }
    }

    /// True when the backing file is UTF-8 text edited via `NSTextView`.
    package var isTextBacked: Bool { self == .markdown || self == .html }

    /// True when the renderer reads the file itself, so opening it needs no text snapshot.
    package var usesFilePreview: Bool { self != .markdown }

    /// True when the user can switch between edit and preview modes.
    package func isEditable(for url: URL) -> Bool {
        switch self {
        case .markdown, .html: return true
        case .office: return FileFormats.isEditableOffice(url)
        case .pdf, .image, .video: return false
        }
    }
}

package extension Optional where Wrapped == PreviewKind {
    /// Plain text files (no preview kind) and Markdown/HTML sources can be searched and edited as text.
    var isTextEditable: Bool { self?.isTextBacked != false }
}
