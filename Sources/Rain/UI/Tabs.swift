import AppCore
import AppKit

private final class TerminalName: EditingField {
    // Let the button underneath handle clicks until the name is being edited.
    override func hitTest(_ point: NSPoint) -> NSView? {
        isEditable ? super.hitTest(point) : nil
    }
}

final class Tab: Pane {
    static let height: CGFloat = 38
    static let terminalHeight: CGFloat = 30

    let choose: Action
    let close: Action
    let terminalName: NSTextField?

    init(_ title: String, icon: (String, NSColor), active: Bool, terminal: Bool = false,
         selected: Bool? = nil, titleColor: NSColor? = nil) {
        let highlighted = selected ?? active
        let height = terminal ? Self.terminalHeight : Self.height
        choose = Action(icon.0, title, 13, icon.1)
        close = Action("xmark", "关闭", 10)
        terminalName = terminal ? TerminalName(labelWithString: title) : nil
        super.init(highlighted ? (terminal ? .console : .bg) : .bar)

        let font = NSFont.systemFont(ofSize: FontSize.tab)
        let color = titleColor ?? (active ? NSColor.fg : NSColor.muted)
        choose.imagePosition = .imageLeading
        add(choose, close)
        let width: CGFloat
        if let name = terminalName {
            choose.alignment = .left
            name.font = font
            name.textColor = color
            name.usesSingleLineMode = true
            name.lineBreakMode = .byTruncatingMiddle
            name.focusRingType = .none
            let x = choose.intrinsicContentSize.width + 17
            let size = name.intrinsicContentSize
            width = min(230, max(116, ceil(x + size.width + 42)))
            add(name)
            name.place(x, (height - size.height) / 2, width - x - 30, size.height)
        } else {
            choose.attributedTitle = NSAttributedString(
                string: "  " + title, attributes: [.foregroundColor: color, .font: font]
            )
            choose.lineBreakMode = .byTruncatingMiddle
            width = min(230, max(100, choose.intrinsicContentSize.width + 45))
        }
        frame.size = NSSize(width: width, height: height)
        choose.place(5, 4, width - 33, height - 8)
        close.place(width - 26, (height - 18) / 2, 18, 18)

        let edge = Pane(.border)
        add(edge)
        edge.place(width - 1, 0, 1, height)
        if active {
            let indicator = Pane(.accent)
            add(indicator)
            indicator.place(0, 0, width - 1, 2)
        }
    }

    required init?(coder: NSCoder) { fatalError() }
}

final class Strip: NSScrollView {
    private let row = Pane(.bar)
    var tabsWidth: CGFloat { row.frame.width }

    init() {
        super.init(frame: .zero)
        drawsBackground = false
        documentView = row
        horizontalScrollElasticity = .none
        verticalScrollElasticity = .none
    }

    required init?(coder: NSCoder) { fatalError() }

    func tab(at index: Int) -> Tab? {
        guard row.subviews.indices.contains(index) else { return nil }
        return row.subviews[index] as? Tab
    }

    func show(_ tabs: [Tab], active: Int) {
        let priorOrigin = contentView.bounds.origin
        row.subviews = []
        var x: CGFloat = 0
        var selected = NSRect.zero
        for (index, tab) in tabs.enumerated() {
            row.add(tab)
            tab.frame.origin.x = x
            x += tab.frame.width
            if index == active { selected = tab.frame }
        }
        row.frame.size = NSSize(width: x, height: tabs.first?.frame.height ?? 0)
        let maxScroll = max(0, x - contentView.bounds.width)
        contentView.scroll(to: NSPoint(x: min(priorOrigin.x, maxScroll), y: 0))
        if !selected.isEmpty { row.scrollToVisible(selected) }
        reflectScrolledClipView(contentView)
    }

    override func scrollWheel(with event: NSEvent) {
        var origin = contentView.bounds.origin
        let delta = abs(event.scrollingDeltaX) > abs(event.scrollingDeltaY) ? event.scrollingDeltaX : event.scrollingDeltaY
        origin.x -= delta
        contentView.scroll(to: origin)
        reflectScrolledClipView(contentView)
    }
}
