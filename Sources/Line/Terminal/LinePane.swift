import AppCore
import AppKit
import SwiftTerm

final class LinePane: TerminalPane {
    override func pathActions(for url: URL) -> [(String, Selector)] {
        var items = [(PreviewFile.canPreview(url) ? "在侧边打开" : "打开", #selector(openPath(_:)))]
        if PreviewFile.isImage(url) { items.append(("在浏览器中打开", #selector(browseImage(_:)))) }
        items += [("复制路径", #selector(copyPath(_:))), ("在访达中显示", #selector(revealPath(_:)))]
        return items
    }

    @objc private func browseImage(_ sender: NSMenuItem) {
        if let url = sender.representedObject as? URL { (window as? TerminalWindow)?.openBrowser(url) }
    }

    @objc private func revealPath(_ sender: NSMenuItem) {
        if let url = sender.representedObject as? URL { NSWorkspace.shared.activateFileViewerSelecting([url]) }
    }

    override func processFailedToStart(_ source: LocalProcess, error: LocalProcessError) {
        super.processFailedToStart(source, error: error)
        feed(text: "终端启动失败 \(error)")
    }
}
