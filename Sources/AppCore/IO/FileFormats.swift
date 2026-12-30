import Foundation

/// Extension-based file format predicates for document previews.
package enum FileFormats {
    package static let markdownExtensions: [String] = ["md", "markdown", "mdown", "mkd"]
    package static let imageExtensions: [String] = [
        "png", "jpg", "jpeg", "jpe", "jfif", "gif", "webp", "avif",
        "bmp", "tiff", "tif", "heic", "heif", "ico", "icns"
    ]
    package static let htmlExtensions: [String] = ["html", "htm"]
    package static let officeExtensions: [String] = ["doc", "docx", "ppt", "pptx"]
    package static let editableOfficeExtensions: [String] = ["docx", "pptx"]
    package static let pdfExtensions: [String] = ["pdf"]

    private static let markdownSet = Set(markdownExtensions)
    private static let imageSet = Set(imageExtensions)
    private static let htmlSet = Set(htmlExtensions)
    private static let officeSet = Set(officeExtensions)
    private static let editableOfficeSet = Set(editableOfficeExtensions)

    package static func isMarkdown(_ url: URL) -> Bool {
        !url.hasDirectoryPath && markdownSet.contains(url.pathExtension.lowercased())
    }

    package static func isImage(_ url: URL) -> Bool {
        !url.hasDirectoryPath && imageSet.contains(url.pathExtension.lowercased())
    }

    package static func isHTML(_ url: URL) -> Bool {
        !url.hasDirectoryPath && htmlSet.contains(url.pathExtension.lowercased())
    }

    package static func isOffice(_ url: URL) -> Bool {
        !url.hasDirectoryPath && officeSet.contains(url.pathExtension.lowercased())
    }

    package static func isEditableOffice(_ url: URL) -> Bool {
        !url.hasDirectoryPath && editableOfficeSet.contains(url.pathExtension.lowercased())
    }

    package static func isPDF(_ url: URL) -> Bool {
        !url.hasDirectoryPath && url.pathExtension.lowercased() == "pdf"
    }
}
