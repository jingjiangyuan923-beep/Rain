@testable import Line
import Testing

@Suite struct MarkdownRendererTests {
    @Test func bundledParserEscapesRawHTMLAndKeepsRemoteImagesAsLinks() throws {
        let body = try MarkdownRenderer.render("""
        # 示例

        <script>alert(1)</script>

        ![外部图片](https://example.com/a.png)
        """)
        #expect(body.contains("<h1>示例</h1>"))
        #expect(body.contains("&lt;script&gt;"))
        #expect(!body.contains("<script>"))
        #expect(body.contains("href=\"https://example.com/a.png\""))
        #expect(!body.contains("<img"))
    }

    @Test func localImagesStayInThePreviewScheme() throws {
        let body = try MarkdownRenderer.render("![图](file:///work/picture.png)")
        #expect(body.contains("src=\"line-file://local/work/picture.png\""))
        #expect(!body.contains("src=\"file:"))
    }
}
