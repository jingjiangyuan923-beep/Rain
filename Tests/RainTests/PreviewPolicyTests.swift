@testable import Rain
import Foundation
import Testing

@Test func previewAndEditingHaveSeparateLoadingPolicies() {
    func kind(_ path: String) -> PreviewKind? {
        PreviewKind(URL(fileURLWithPath: "/project/" + path, isDirectory: false))
    }
    #expect(kind("activity.HTML")?.usesFilePreview == true)
    #expect(kind("activity.HTML")?.isTextBacked == true)
    #expect(kind("notes.md")?.usesFilePreview == false)
    #expect(kind("main.swift") == nil)
    for file in ["movie.mp4", "movie.MOV", "movie.m4v"] {
        #expect(kind(file) == .video)
        #expect(kind(file)?.isTextBacked == false)
        #expect(kind(file)?.usesFilePreview == true)
    }
}

@Test func onlyInteractiveHTMLAllowsEmbeddedScripts() {
    let plain = String(decoding: HTMLStream.prefix(interactive: false), as: UTF8.self)
    let interactive = String(decoding: HTMLStream.prefix(interactive: true), as: UTF8.self)
    #expect(plain.contains("default-src 'none'"))
    #expect(!plain.contains("script-src 'unsafe-inline'"))
    #expect(plain.contains("rain-local:"))
    #expect(interactive.contains("default-src 'none'"))
    #expect(interactive.contains("script-src 'unsafe-inline'"))
    #expect(interactive.contains("media-src data: blob:"))
    #expect(!interactive.contains("rain-local:"))
    #expect(!interactive.contains("https:"))
}

@Test func htmlChunksPreserveUTF8AcrossBoundaries() async throws {
    // The first chunk ends in the middle of a four-byte scalar.
    let text = String(repeating: "a", count: HTMLStream.chunkSize - 1) + "🌧️中文"
    let stream = HTMLStream(file: URL(fileURLWithPath: "/unused", isDirectory: false), source: text)
    var bytes = Data()
    var chunks = 0
    while let chunk = try await stream.next() {
        #expect(chunk.count <= HTMLStream.chunkSize)
        bytes.append(chunk)
        chunks += 1
    }
    #expect(chunks == 2)
    #expect(bytes.elementsEqual(text.utf8))
}
