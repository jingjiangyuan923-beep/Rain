import AppKit

final class AboutPanel: NSPanel {
    private static let repository = "github.com/jingjiangyuan923/Rain"
    private static let url = URL(string: "https://" + repository)

    init(accent: NSColor) {
        let bundle = Bundle.main
        let name = bundle.object(forInfoDictionaryKey: "CFBundleDisplayName") as? String
            ?? ProcessInfo.processInfo.processName
        let version = bundle.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String

        let icon = NSImageView(image: NSApp.applicationIconImage)
        icon.imageScaling = .scaleProportionallyUpOrDown
        let heading = NSTextField(labelWithString: name)
        heading.font = .systemFont(ofSize: 25, weight: .semibold)
        let release = NSTextField(labelWithString: version.map { "版本 \($0)" } ?? "开发版")
        release.font = .monospacedDigitSystemFont(ofSize: 13, weight: .regular)
        release.textColor = .secondaryLabelColor

        let rule = NSBox()
        rule.boxType = .separator
        let link = NSButton(title: Self.repository, target: nil, action: nil)
        link.isBordered = false
        link.image = NSImage(systemSymbolName: "arrow.up.right", accessibilityDescription: nil)?
            .withSymbolConfiguration(.init(pointSize: 11, weight: .medium))
        link.imagePosition = .imageTrailing
        link.imageHugsTitle = true
        link.contentTintColor = accent
        link.attributedTitle = NSAttributedString(string: Self.repository, attributes: [
            .font: NSFont.systemFont(ofSize: 13, weight: .medium), .foregroundColor: accent
        ])
        link.cell?.wraps = false
        link.toolTip = Self.url?.absoluteString
        link.setAccessibilityLabel("在浏览器打开 \(Self.repository)")

        // Size the panel to the widest line before placing any of the rows.
        let widest = [heading, release, link].map { $0.intrinsicContentSize.width }.max() ?? 0
        let width = max(344, ceil(widest) + 72)
        let rowWidth = width - 48
        link.frame = NSRect(x: 24, y: 12, width: rowWidth, height: 30)
        rule.frame = NSRect(x: 24, y: link.frame.maxY + 12, width: rowWidth, height: 1)
        func place(_ label: NSTextField, above view: NSView, gap: CGFloat) {
            label.alignment = .center
            label.frame = NSRect(x: 24, y: view.frame.maxY + gap, width: rowWidth,
                                 height: ceil(label.intrinsicContentSize.height))
        }
        place(release, above: rule, gap: 20)
        place(heading, above: release, gap: 4)
        icon.frame = NSRect(x: (width - 92) / 2, y: heading.frame.maxY + 8, width: 92, height: 92)

        super.init(contentRect: NSRect(x: 0, y: 0, width: width, height: icon.frame.maxY + 30),
                   styleMask: [.titled, .closable, .fullSizeContentView], backing: .buffered, defer: false)
        title = "关于 " + name
        titleVisibility = .hidden
        titlebarAppearsTransparent = true
        titlebarSeparatorStyle = .none
        backgroundColor = .panelBackground
        isMovableByWindowBackground = true
        isReleasedWhenClosed = false
        isExcludedFromWindowsMenu = true
        standardWindowButton(.miniaturizeButton)?.isHidden = true
        standardWindowButton(.zoomButton)?.isHidden = true
        link.target = self
        link.action = #selector(openRepository)
        for view in [icon, heading, release, rule, link] { contentView?.addSubview(view) }
    }

    @objc private func openRepository() {
        if let url = Self.url { NSWorkspace.shared.open(url) }
    }

    override func cancelOperation(_ sender: Any?) { close() }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if event.modifierFlags.intersection(.deviceIndependentFlagsMask) == .command,
           event.charactersIgnoringModifiers == "w" {
            close()
            return true
        }
        return super.performKeyEquivalent(with: event)
    }
}
