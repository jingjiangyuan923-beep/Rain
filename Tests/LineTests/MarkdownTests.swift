import AppKit
import Testing
import WebKit
@testable import Line

private func temporaryFolder() throws -> URL {
    let folder = FileManager.default.temporaryDirectory.resolvingSymlinksInPath()
        .appendingPathComponent(UUID().uuidString, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    return folder
}

@MainActor
@Test func pathsWithSpacesAndLineNumbers() throws {
    let folder = try temporaryFolder()
    defer { try? FileManager.default.removeItem(at: folder) }
    let file = folder.appendingPathComponent("项目 计划.md")
    try "# Hello".write(to: file, atomically: true, encoding: .utf8)
    for text in [file.path, "./项目 计划.md:12:3", "'项目 计划.md'", "项目\\ 计划.md", file.absoluteString] {
        #expect(LocalPath.resolve(text, directory: folder.path)?.path == file.path)
    }
    let line = "see \(file.path) here"
    #expect(LocalPath.find(in: line, offset: (line as NSString).range(of: "计划").location,
                           directory: folder.path)?.path == file.path)
    #expect(LocalPath.resolve("https://example.com/a.md", directory: folder.path) == nil)
    #expect(LocalPath.resolve("file://remote/tmp/a.md", directory: folder.path) == nil)
    #expect(LocalPath.resolve("项目 计划.md:13:42", directory: folder.path)?.path == file.path)
    let board = NSPasteboard.withUniqueName()
    defer { board.releaseGlobally() }
    LocalPath.copy(file, to: board)
    #expect(board.string(forType: .string) == file.path)
}

@MainActor
@Test func sidePreviewAndTerminalClick() async throws {
    _ = NSApplication.shared
    let folder = try temporaryFolder()
    defer { try? FileManager.default.removeItem(at: folder) }
    let file = folder.appendingPathComponent("说明.md")
    let next = folder.appendingPathComponent("next.md")
    try "# Next".write(to: next, atomically: true, encoding: .utf8)
    let text = "# Hello\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n<script>document.title='bad'</script>\n\n[Next](next.md)"
    try text.write(to: file, atomically: true, encoding: .utf8)
    let window = TerminalWindow(style: TextStyle())
    defer { window.close() }
    window.canvas.startShell = { pane, _ in
        pane.startProcess(executable: "/bin/zsh", args: ["-f"], currentDirectory: folder.path)
    }
    window.canvas.openInitialPane()
    let pane = try #require(window.canvas.active)
    try #require(await waitFor { URL(fileURLWithPath: pane.directory).resolvingSymlinksInPath().path == folder.path }, "cwd \(pane.directory) expected \(folder.path)")
    pane.send(txt: "printf '\\r\\n文档 说明.md\\r\\n'\r")
    try #require(await waitFor { pane.terminalStateSnapshot().visibleRows.contains { $0.text.hasPrefix("文档 说明.md") } })
    let state = pane.terminalStateSnapshot()
    let row = try #require(state.visibleRows.first { $0.text.hasPrefix("文档 说明.md") }?.row)
    let expected = row * state.dimensions.cols + 6
    var point = NSPoint.zero
    for y in stride(from: pane.bounds.height - 1, through: 0, by: -2) {
        let candidate = pane.convert(NSPoint(x: 1, y: y), to: nil)
        if pane.characterIndex(for: candidate) / state.dimensions.cols == row {
            point = candidate
            break
        }
    }
    for x in 0..<Int(pane.bounds.width) {
        let candidate = NSPoint(x: CGFloat(x), y: point.y)
        if pane.characterIndex(for: candidate) == expected { point = candidate; break }
    }
    func event(_ type: NSEvent.EventType) -> NSEvent {
        NSEvent.mouseEvent(with: type, location: point, modifierFlags: [], timestamp: 0,
            windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
    }
    #expect(pane.path(at: point)?.path == file.path)
    let pathMenu = try #require(pane.menu(for: event(.rightMouseDown)))
    #expect(pathMenu.items.map(\.title) == ["在侧边打开", "复制路径", "在访达中显示"])
    #expect(!pathMenu.allowsContextMenuPlugIns)
    let oldWidth = window.canvas.frame.width
    pane.mouseDown(with: event(.leftMouseDown))
    pane.mouseUp(with: event(.leftMouseUp))
    let sidebar = try #require(window.preview)
    let context = NSMenu()
    let copy = context.addItem(withTitle: "复制", action: nil, keyEquivalent: "")
    copy.identifier = .init("WKMenuItemIdentifierCopy")
    context.addItem(withTitle: "分享", action: nil, keyEquivalent: "").submenu = NSMenu()
    sidebar.web.willOpenMenu(context, with: event(.rightMouseDown))
    #expect(context.items == [copy])
    #expect(!context.allowsContextMenuPlugIns)
    #expect(sidebar.url.path == file.path)
    #expect(sidebar.frame.minX > window.canvas.frame.maxX && sidebar.frame.width >= 320)
    #expect(window.canvas.active === pane && pane.process.running)
    func query(_ expression: String) async throws -> String {
        try #require(await waitFor { !sidebar.web.isHidden && !sidebar.web.isLoading && sidebar.web.url != nil })
        return try await sidebar.web.evaluateJavaScript(expression) as? String ?? ""
    }
    #expect(try await query("document.querySelector('h1').textContent + document.querySelector('td').textContent + document.title") == "Hello1")
    #expect(try await query("decodeURIComponent(document.querySelector('a').pathname)") == next.path)
    window.switchMarkdownMode()
    #expect(try await query("document.querySelector('pre').textContent") == text)
    #expect(try String(contentsOf: file, encoding: .utf8) == text)
    window.openLocal(next)
    #expect(try await query("document.querySelector('h1').innerText") == "Next")
    #expect(sidebar === window.preview && !sidebar.showingSource)
    try "# Changed".write(to: next, atomically: true, encoding: .utf8)
    window.reloadPreview()
    #expect(try await query("document.querySelector('h1').innerText") == "Changed")
    window.closePreview()
    #expect(window.preview == nil && window.canvas.frame.width == oldWidth && window.firstResponder === pane)

    // An absolute path wraps onto a second row. The click lands in that continuation.
    let long = folder.appendingPathComponent(String(repeating: "x", count: state.dimensions.cols) + ".md")
    try text.write(to: long, atomically: true, encoding: .utf8)
    pane.feed(text: "\r\n" + long.path + "\r\n")
    try #require(await waitFor { pane.terminalStateSnapshot().visibleRows.contains { $0.isWrapped && $0.text.contains(".md") } })
    let wrapped = try #require(pane.terminalStateSnapshot().visibleRows.first { $0.isWrapped && $0.text.contains(".md") })
    for y in stride(from: pane.bounds.height - 1, through: 0, by: -2) {
        let candidate = pane.convert(NSPoint(x: 20, y: y), to: nil)
        if pane.characterIndex(for: candidate) / state.dimensions.cols == wrapped.row {
            point = candidate
            break
        }
    }
    #expect(pane.path(at: point)?.path == long.path)
    pane.mouseDown(with: event(.leftMouseDown))
    pane.mouseUp(with: event(.leftMouseUp))
    #expect(window.preview?.url.path == long.path)
}

@MainActor
@Test func previewImagesPathsAndBrowserLinks() async throws {
    _ = NSApplication.shared
    let folder = try temporaryFolder()
    defer { try? FileManager.default.removeItem(at: folder) }
    let file = folder.appendingPathComponent("文档.md")
    let image = folder.appendingPathComponent("产品 1.png")
    let next = folder.appendingPathComponent("下一页.md")
    let png = try #require(Data(base64Encoded: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="))
    try png.write(to: image)
    try "# Next".write(to: next, atomically: true, encoding: .utf8)
    let document = """
    # 文档

    ![预览](<产品 1.png>)

    继续：./下一页.md

    [Web](https://example.com/test?q=1)

    ![Network](https://example.com/image.png)

    [File](\(image.absoluteString))

    `\(image.path)`
    """
    try document.write(to: file, atomically: true, encoding: .utf8)
    let window = TerminalWindow(style: TextStyle())
    defer { window.close() }
    var opened = [URL]()
    window.openBrowser = { opened.append($0) }
    window.openLocal(file)
    let reader = try #require(window.preview)
    func query(_ js: String) async throws -> String {
        try #require(await waitFor { !reader.web.isHidden && !reader.web.isLoading && reader.web.url != nil })
        return try await reader.web.evaluateJavaScript(js) as? String ?? ""
    }
    #expect(try await query("Array.from(document.images,i=>i.naturalWidth).join(',')") == "1")
    let links = try await query("Array.from(document.links,a=>a.href).join('\\n')").split(separator: "\n")
        .compactMap { URL(string: String($0)) }
    try #require(links.count == 6)
    for i in [0, 4, 5] { #expect(links[i].path == image.path) }
    #expect(links[1].path == next.path)
    #expect(opened.isEmpty)
    reader.follow(links[2])
    reader.follow(links[3])
    reader.follow(URL(string: "javascript:alert(1)")!)
    #expect(opened == [links[2], links[3]])
    reader.follow(links[0])
    #expect(reader.url.path == image.path)
    #expect(try await query("String(document.querySelector('.photo img').naturalWidth)") == "1")
    window.switchMarkdownMode()
    #expect(!reader.showingSource)
    reader.follow(links[0])
    #expect(opened.last?.path == image.path)
    reader.goBack()
    #expect(reader.url.path == file.path)
    reader.follow(links[1])
    #expect(try await query("document.querySelector('h1').textContent") == "Next")
    window.openLocal(image)
    #expect(try await query("String(document.images[0].naturalWidth)") == "1")
    window.closePreview()
    #expect(window.preview == nil)
}
