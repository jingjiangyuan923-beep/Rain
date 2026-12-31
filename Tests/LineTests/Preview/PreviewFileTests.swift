import Foundation
@testable import Line
import Testing

@Suite struct PreviewFileTests {
    @Test func previewsOnlyLocalMarkdownAndSupportedImages() throws {
        for name in ["readme.MD", "guide.MDOWN", "图 片.HEIC", "photo.Jpeg", "chart.webp"] {
            #expect(PreviewFile.canPreview(URL(fileURLWithPath: "/work/" + name, isDirectory: false)))
        }
        for name in ["main.swift", "icon.icns", "index.html", "file.pdf", "notes.md.txt"] {
            #expect(!PreviewFile.canPreview(URL(fileURLWithPath: "/work/" + name, isDirectory: false)))
        }
        #expect(!PreviewFile.canPreview(URL(fileURLWithPath: "/work/docs.md", isDirectory: true)))
        for value in ["https://example.com/notes.md", "file://example.com/chart.png"] {
            let remote = try #require(URL(string: value))
            #expect(!PreviewFile.canPreview(remote))
        }
    }
}
