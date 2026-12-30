import AppKit
import SwiftTerm
import UniformTypeIdentifiers

@MainActor
package protocol TerminalLinkHost: AnyObject where Self: NSWindow {
    func openPreview(_ url: URL)
    func closePreview()
}

package extension TerminalLinkHost {
    func chooseSidePreview(directory: String?) {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = (LocalPath.markdownExtensions + LocalPath.imageExtensions)
            .compactMap { UTType(filenameExtension: $0) }
        panel.directoryURL = directory.map { URL(fileURLWithPath: $0, isDirectory: true) }
        panel.prompt = "在侧边打开"
        panel.beginSheetModal(for: self) { [weak self] result in
            if result == .OK, let url = panel.url { self?.openPreview(url) }
        }
    }

    func openLocal(_ url: URL) {
        guard url.isFileURL else { return }
        if LocalPath.canPreview(url) {
            openPreview(url)
        } else {
            let request = TerminalLinkRequest(link: url.absoluteString, params: [:], isExplicit: true)
            if request.isAllowedByDefaultPolicy() {
                request.openDefault()
            }
        }
    }

    func openBrowser(_ url: URL) {
        let workspace = NSWorkspace.shared
        if url.isFileURL {
            guard LocalPath.isImage(url),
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
