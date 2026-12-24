import AppCore
import AppKit

extension NSColor {
    static let bg = NSColor(0x292e37)
    static let bar = NSColor(0x242931)
    static let side = NSColor.panelBackground
    static let console = NSColor.terminalBackground
    static let border = NSColor.panelDivider
    static let fg = NSColor(0xe2e6ed)
    static let muted = NSColor(0xa7afbd)
    static let dim = NSColor(0x7e8796)
    static let accent = NSColor(0x6cb6ff)
    static let selected = NSColor(0x36465c)
}

enum FontSize {
    static let code: CGFloat = 16
    static let gutter: CGFloat = 13.5
    static let terminal: CGFloat = 15
    static let tree: CGFloat = 14.5
    static let ui: CGFloat = 14.5
    static let tab: CGFloat = 13.5
    static let header: CGFloat = 13.5
    static let status: CGFloat = 12.5
    static let notice: CGFloat = 15
}

class Pane: NSView {
    override var isFlipped: Bool { true }

    init(_ color: NSColor = .clear) {
        super.init(frame: .zero)
        wantsLayer = true
        layer?.backgroundColor = color.cgColor
    }

    required init?(coder: NSCoder) { fatalError() }

    func add(_ views: NSView...) { views.forEach(addSubview) }
}

extension NSView {
    func place(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat) {
        let rect = NSRect(x: x.rounded(), y: y.rounded(), width: max(0, w.rounded()), height: max(0, h.rounded()))
        if frame != rect { frame = rect }
    }
}

func label(_ value: String, _ size: CGFloat = 12, _ color: NSColor = .fg, _ weight: NSFont.Weight = .regular) -> NSTextField {
    let field = NSTextField(labelWithString: value)
    field.font = .systemFont(ofSize: size, weight: weight)
    field.textColor = color
    field.lineBreakMode = .byTruncatingTail
    return field
}

func symbol(_ name: String, _ size: CGFloat = 13) -> NSImage? {
    NSImage(systemSymbolName: name, accessibilityDescription: nil)?
        .withSymbolConfiguration(.init(pointSize: size, weight: .regular))
}

class Action: NSButton {
    var run: () -> Void = {}
    var doubleClick: (() -> Void)?
    var resting: NSColor = .clear { didSet { layer?.backgroundColor = resting.cgColor } }
    private var tracking: NSTrackingArea?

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
    }

    required init?(coder: NSCoder) { fatalError() }

    @objc func fire() { run() }

    override func mouseDown(with event: NSEvent) {
        if event.clickCount == 2, let doubleClick { doubleClick() }
        else { super.mouseDown(with: event) }
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking { removeTrackingArea(tracking) }
        let area = NSTrackingArea(
            rect: .zero,
            options: [.activeInActiveApp, .inVisibleRect, .mouseEnteredAndExited],
            owner: self
        )
        addTrackingArea(area)
        tracking = area
    }

    override func mouseEntered(with event: NSEvent) { layer?.backgroundColor = NSColor(0x3d4452).cgColor }
    override func mouseExited(with event: NSEvent) { layer?.backgroundColor = resting.cgColor }
}

func fileStyle(_ url: URL) -> (String, NSColor) {
    if PreviewKind(url) == .image { return ("photo", NSColor(0xc19aed)) }
    switch url.pathExtension.lowercased() {
    case "swift": return ("swift", NSColor(0xff926d))
    case "ts", "tsx", "py", "go", "css": return ("chevron.left.forwardslash.chevron.right", NSColor(0x76b8ff))
    case "js", "jsx", "json", "yaml", "yml", "toml": return ("curlybraces", NSColor(0xe5bf77))
    case "html", "htm", "rs", "java", "cpp", "c": return ("chevron.left.forwardslash.chevron.right", NSColor(0xe9947a))
    case "pdf": return ("doc.richtext", NSColor(0xfa837b))
    case "ppt", "pptx": return ("rectangle.on.rectangle", NSColor(0xf89a6e))
    case "doc", "docx": return ("doc.text.fill", NSColor(0x74abff))
    case "md", "markdown", "txt": return ("doc.text", NSColor(0x87b6ec))
    case "svg": return ("photo", NSColor(0xc19aed))
    case "sh", "zsh": return ("terminal", .accent)
    default: return ("doc", .muted)
    }
}

final class Divider: Pane {
    var begin: () -> Void = {}
    var drag: (CGFloat) -> Void = { _ in }

    override func mouseDown(with event: NSEvent) {
        begin()
    }

    override func resetCursorRects() {
        addCursorRect(bounds, cursor: .resizeLeftRight)
    }

    override func mouseDragged(with event: NSEvent) {
        guard let superview else { return }
        drag(superview.convert(event.locationInWindow, from: nil).x)
    }
}

func prompt(_ message: String, _ detail: String, _ choices: [String]) -> Int {
    let alert = NSAlert()
    alert.messageText = message
    alert.informativeText = detail
    for choice in choices { alert.addButton(withTitle: choice) }
    return alert.runModal().rawValue - NSApplication.ModalResponse.alertFirstButtonReturn.rawValue
}

func askName(_ message: String, detail: String, initial: String, confirm: String) -> String? {
    let alert = NSAlert()
    alert.messageText = message
    alert.informativeText = detail
    let field = EditingField(frame: NSRect(x: 0, y: 0, width: 320, height: 24))
    field.usesSingleLineMode = true
    field.stringValue = initial
    alert.accessoryView = field
    alert.addButton(withTitle: confirm)
    alert.addButton(withTitle: "取消")
    alert.window.initialFirstResponder = field
    field.selectText(nil)
    (field.currentEditor() as? NSTextView)?.useEditingMenu()
    guard alert.runModal() == .alertFirstButtonReturn else { return nil }
    return field.stringValue
}
