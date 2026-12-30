import WebKit

/// Non-persistent `WKWebView` with JavaScript disabled by default and a stripped context menu.
package final class PreviewWebView: WKWebView {
    private let editable: Bool

    package init(configuration: WKWebViewConfiguration, editable: Bool) {
        self.editable = editable
        configuration.websiteDataStore = .nonPersistent()
        configuration.defaultWebpagePreferences.allowsContentJavaScript = false
        // WebKit hides the setter at compile time when the deployment target is macOS 14.
        if #available(macOS 15, *), configuration.responds(to: NSSelectorFromString("setWritingToolsBehavior:")) {
            configuration.setValue(NSWritingToolsBehavior.none.rawValue, forKey: "writingToolsBehavior")
        }
        super.init(frame: .zero, configuration: configuration)
    }

    required init?(coder: NSCoder) { fatalError() }

    package override func willOpenMenu(_ menu: NSMenu, with event: NSEvent) {
        super.willOpenMenu(menu, with: event)
        menu.disableSystemAdditions()
        // Keep WebKit's original targets for the clicked link or image.
        var allowed = ["Copy", "CopyLink", "CopyImage", "OpenLink", "SelectAll"]
        if editable { allowed += ["Cut", "Paste"] }
        let identifiers = Set(allowed.map { "WKMenuItemIdentifier" + $0 })
        menu.items = menu.items.filter {
            // WebKit still uses the legacy WebMenuItemTagCut for editable HTML.
            (editable && $0.tag == 13) || identifiers.contains($0.identifier?.rawValue ?? "")
        }
        if menu.items.isEmpty {
            menu.bind("全选", #selector(NSText.selectAll(_:)), "a", target: self)
        }
    }
}
