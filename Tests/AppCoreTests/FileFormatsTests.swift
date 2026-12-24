import Foundation
import Testing
@testable import AppCore

@Test func fileFormatClassification() {
    #expect(FileFormats.isMarkdown(URL(fileURLWithPath: "/doc.md")))
    #expect(FileFormats.isMarkdown(URL(fileURLWithPath: "/doc.MDOWN")))
    #expect(!FileFormats.isMarkdown(URL(fileURLWithPath: "/doc.md", isDirectory: true)))

    #expect(FileFormats.isImage(URL(fileURLWithPath: "/photo.heic"), webOnly: true))
    #expect(FileFormats.isImage(URL(fileURLWithPath: "/icon.icns"), webOnly: false))
    #expect(!FileFormats.isImage(URL(fileURLWithPath: "/icon.icns"), webOnly: true))

    #expect(FileFormats.isOffice(URL(fileURLWithPath: "/deck.ppt")))
    #expect(!FileFormats.isEditableOffice(URL(fileURLWithPath: "/deck.ppt")))
    #expect(FileFormats.isEditableOffice(URL(fileURLWithPath: "/deck.pptx")))
    #expect(FileFormats.isEditableOffice(URL(fileURLWithPath: "/report.docx")))
    #expect(FileFormats.isHTML(URL(fileURLWithPath: "/index.HTM")))
    #expect(FileFormats.isPDF(URL(fileURLWithPath: "/manual.pdf")))
}

@Test func previewHTMLAndContainment() {
    #expect(PreviewHTML.escape("<a href=\"x\">&</a>") == "&lt;a href=&quot;x&quot;&gt;&amp;&lt;/a&gt;")

    let root = URL(fileURLWithPath: "/nonexistent/project/docs", isDirectory: true)
    let insideRel = LocalAssetSchemeHandler.resolveContainedFile(
        requestPath: "/images/logo.png", root: root, mode: .relativeToRoot
    )
    #expect(insideRel?.path == "/nonexistent/project/docs/images/logo.png")

    let escapedRel = LocalAssetSchemeHandler.resolveContainedFile(
        requestPath: "/../secret.png", root: root, mode: .relativeToRoot
    )
    #expect(escapedRel == nil)

    let insideAbs = LocalAssetSchemeHandler.resolveContainedFile(
        requestPath: "/nonexistent/project/docs/sub/a.png", root: root, mode: .absolute
    )
    #expect(insideAbs?.path == "/nonexistent/project/docs/sub/a.png")

    // Prefix sibling directory (/docs2) must not match /docs.
    let siblingAbs = LocalAssetSchemeHandler.resolveContainedFile(
        requestPath: "/nonexistent/project/docs2/a.png", root: root, mode: .absolute
    )
    #expect(siblingAbs == nil)
}
