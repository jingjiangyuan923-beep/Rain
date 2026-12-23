import Foundation

enum PreviewKind {
    case office, pdf, image, html, markdown

    init?(_ url: URL) {
        switch url.pathExtension.lowercased() {
        case "doc", "docx", "ppt", "pptx": self = .office
        case "pdf": self = .pdf
        case "jpg", "jpeg", "jpe", "jfif", "png", "gif", "bmp", "tif", "tiff",
             "heic", "heif", "webp", "avif", "ico", "icns": self = .image
        case "html", "htm": self = .html
        case "md", "markdown": self = .markdown
        default: return nil
        }
    }

    /// True when the backing file is UTF-8 text edited via `NSTextView`.
    var isTextBacked: Bool { self == .markdown || self == .html }

    /// True when the user can switch between edit and preview modes.
    func isEditable(for url: URL) -> Bool {
        switch self {
        case .markdown, .html: return true
        case .office: return ["docx", "pptx"].contains(url.pathExtension.lowercased())
        case .pdf, .image: return false
        }
    }
}
