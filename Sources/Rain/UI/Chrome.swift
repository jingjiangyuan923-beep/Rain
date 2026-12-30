import AppCore
import AppKit
import RainKit

extension NSColor {
    static let bg = NSColor(0x1d1f23)
    static let bar = NSColor(0x1a1c20)
    static let side = bar
    static let console = NSColor.terminalBackground
    static let border = NSColor(0x303339)
    static let fg = NSColor(0xdce0e5)
    static let secondaryText = NSColor(0xbfc5ce)
    static let muted = NSColor(0xa4abb6)
    static let dim = NSColor(0x858e9c)
    static let accent = NSColor(0x91b6f0)
    static let selected = NSColor(0x2c394c)
    /// Selection fill while the window is not key, so focus is obvious at a glance.
    static let selectedInactive = NSColor(0x2a2e35)
    static let textSelection = NSColor(0x344b67)
    static let raised = NSColor(0x2a2e35)
    static let hover = NSColor.white.withAlphaComponent(0.06)
    static let warning = NSColor(0xefb986)

    var cssHex: String { String(format: "#%06x", rgb ?? 0) }
}

enum FontSize {
    static let code: CGFloat = 16
    static let gutter: CGFloat = 13.5
    static let terminal: CGFloat = 15
    static let tree: CGFloat = 14
    static let ui: CGFloat = 14.5
    static let tab: CGFloat = 13.5
    static let header: CGFloat = 13
    static let status: CGFloat = 12
    static let notice: CGFloat = 15
}

@MainActor
func label(_ value: String, _ size: CGFloat = 12, _ color: NSColor = .fg, _ weight: NSFont.Weight = .regular) -> NSTextField {
    makeLabel(value, size: size, color: color, weight: weight)
}

func symbol(_ name: String, _ size: CGFloat = 13) -> NSImage? {
    symbolImage(name, size: size)
}

class Action: NSButton {
    var run: () -> Void = {}
    var doubleClick: (() -> Void)?

    init(_ name: String, _ hint: String, _ size: CGFloat = 13, _ color: NSColor = .muted) {
        super.init(frame: .zero)
        isBordered = false
        title = ""
        image = symbol(name, size)
        imagePosition = .imageOnly
        contentTintColor = color
        toolTip = hint
        setAccessibilityLabel(hint)
        target = self
        action = #selector(fire)
        wantsLayer = true
        layer?.cornerRadius = 5
        focusRingType = .none
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.activeInActiveApp, .inVisibleRect, .mouseEnteredAndExited],
                                        owner: self))
    }

    required init?(coder: NSCoder) { fatalError() }

    @objc func fire() { run() }

    override func mouseDown(with event: NSEvent) {
        if event.clickCount == 2, let doubleClick { doubleClick() }
        else { super.mouseDown(with: event) }
    }

    override func mouseEntered(with event: NSEvent) { layer?.backgroundColor = NSColor.hover.cgColor }
    override func mouseExited(with event: NSEvent) { layer?.backgroundColor = nil }
}

extension GitChange {
    var color: NSColor {
        switch badge {
        case "": return .dim
        case "?", "A", "C": return NSColor(0x87ce91)
        case "!", "D": return NSColor(0xff8188)
        case "R": return NSColor(0x82bdff)
        default: return NSColor(0xe9bd78)
        }
    }
}

func fileStyle(_ url: URL) -> (String, NSColor) {
    if FileFormats.isImage(url) { return ("photo", NSColor(0xc19aed)) }
    if PreviewKind(url) == .video { return ("film", NSColor(0xb3a1d9)) }
    switch url.pathExtension.lowercased() {
    case "swift": return ("swift", NSColor(0xff926d))
    case "ts", "tsx", "py", "go", "css": return ("chevron.left.forwardslash.chevron.right", NSColor(0x76b8ff))
    case "js", "jsx", "json", "yaml", "yml", "toml": return ("curlybraces", NSColor(0xe5bf77))
    case "html", "htm", "rs", "java", "cpp", "c": return ("chevron.left.forwardslash.chevron.right", NSColor(0xe9947a))
    case "pdf": return ("doc.richtext", NSColor(0xfa837b))
    case "ppt", "pptx": return ("rectangle.on.rectangle", NSColor(0xf89a6e))
    case "doc", "docx": return ("doc.text.fill", NSColor(0x74abff))
    case "xls", "xlsx", "csv": return ("tablecells", NSColor(0x87ce91))
    case "md", "markdown", "mdown", "mkd": return ("doc.text", NSColor(0x87b6ec))
    case "txt", "log": return ("doc.plaintext", NSColor(0x9aa4b4))
    case "svg": return ("photo", NSColor(0xc19aed))
    case "sh", "zsh": return ("terminal", .accent)
    default: return ("doc", .muted)
    }
}
