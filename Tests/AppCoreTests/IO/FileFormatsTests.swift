import AppCore
import Foundation
import Testing

@Suite struct FileFormatsTests {
    @Test func classifiesSupportedExtensionsAndRejectsDirectories() {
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

    @Test func fingerprintTracksSizeAndDigest() {
        let a = FileFingerprint.of(Data("hello".utf8))
        let b = FileFingerprint.of(Data("hello".utf8))
        let c = FileFingerprint.of(Data("hello!".utf8))

        #expect(a == b)
        #expect(a != c)
        #expect(a.size == 5)
        #expect(c.size == 6)
    }
}
