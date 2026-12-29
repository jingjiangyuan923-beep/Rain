import AppCore
import Foundation
import Testing

@Suite struct PreviewSecurityTests {
    @Test func escapesHTMLAndBuildsCSPGuardedDocuments() {
        #expect(PreviewHTML.escape("<a href=\"x\">&</a>") == "&lt;a href=&quot;x&quot;&gt;&amp;&lt;/a&gt;")

        let standard = PreviewHTML.document(policy: "default-src 'none'", body: "<p>ok</p>")
        #expect(standard.hasPrefix("<!doctype html>"))
        #expect(standard.contains("Content-Security-Policy"))

        let quirks = PreviewHTML.document(policy: "default-src 'none'", body: "<p>ok</p>", quirksMode: true)
        #expect(!quirks.hasPrefix("<!doctype html>"))
    }

    @Test func localAssetSchemeEnforcesDirectoryContainment() {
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
}
