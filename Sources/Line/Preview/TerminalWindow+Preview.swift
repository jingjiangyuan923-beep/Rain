import AppCore
import AppKit
import SwiftTerm
import UniformTypeIdentifiers

extension TerminalWindow {
    func chooseSidePreview(directory: String?) {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = (FileFormats.markdownExtensions + PreviewFile.imageExtensions)
            .compactMap { UTType(filenameExtension: $0) }
        panel.directoryURL = directory.map { URL(fileURLWithPath: $0, isDirectory: true) }
        panel.prompt = "在侧边打开"
        panel.beginSheetModal(for: self) { [weak self] result in
            if result == .OK, let url = panel.url { self?.openPreview(url) }
        }
    }

    func openTerminalPath(_ path: TerminalPath) {
        switch path {
        case .document(let url) where PreviewFile.canPreview(url):
            openPreview(url)
        case .document(let url), .directory(let url):
            TerminalLinkRequest(link: url.absoluteString, params: [:], isExplicit: true).openDefault()
        }
    }

    func openBrowser(_ url: URL) {
        let workspace = NSWorkspace.shared
        if url.isFileURL {
            guard PreviewFile.isImage(url),
                  let probe = URL(string: "https://example.com"),
                  let browser = workspace.urlForApplication(toOpen: probe) else { return }
            workspace.open([url], withApplicationAt: browser, configuration: .init()) { _, error in
                if let error { DispatchQueue.main.async { NSApp.presentError(error) } }
            }
        } else if ["https", "http"].contains(url.scheme?.lowercased()), url.host != nil {
            workspace.open(url)
        }
    }
}
