import Foundation
import RainKit
import Testing

@Suite struct PreviewKindTests {
    private func kind(_ path: String, directory: Bool = false) -> PreviewKind? {
        PreviewKind(URL(fileURLWithPath: "/project/" + path, isDirectory: directory))
    }

    @Test func previewAndEditingHaveSeparateLoadingPolicies() {
        #expect(kind("activity.HTML") == .html)
        #expect(kind("activity.HTML")?.usesFilePreview == true)
        #expect(kind("activity.HTML")?.isTextBacked == true)

        #expect(kind("notes.md") == .markdown)
        #expect(kind("notes.md")?.usesFilePreview == false)
        #expect(kind("notes.md")?.isTextBacked == true)

        #expect(kind("main.swift") == nil)
        #expect(kind("clip.mp4", directory: true) == nil)

        for file in ["movie.mp4", "movie.MOV", "movie.m4v"] {
            #expect(kind(file) == .video)
            #expect(kind(file)?.isTextBacked == false)
            #expect(kind(file)?.usesFilePreview == true)
        }
    }

    @Test func editabilityMatchesFormatCapabilities() {
        for editable in ["notes.md", "page.html", "report.docx", "slides.PPTX"] {
            let url = URL(fileURLWithPath: "/project/" + editable, isDirectory: false)
            #expect(PreviewKind(url)?.isEditable(for: url) == true)
        }
        for readOnly in ["legacy.doc", "legacy.ppt", "manual.pdf", "photo.png", "demo.mp4"] {
            let url = URL(fileURLWithPath: "/project/" + readOnly, isDirectory: false)
            #expect(PreviewKind(url)?.isEditable(for: url) == false)
        }

        #expect(kind("main.swift").isTextEditable)
        #expect(kind("notes.md").isTextEditable)
        #expect(kind("index.html").isTextEditable)
        #expect(!kind("report.docx").isTextEditable)
        #expect(!kind("manual.pdf").isTextEditable)
        #expect(!kind("photo.png").isTextEditable)
        #expect(!kind("clip.mov").isTextEditable)
    }
}
