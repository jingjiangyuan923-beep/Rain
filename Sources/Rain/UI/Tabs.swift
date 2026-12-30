import AppCore
import AppKit
import RainKit

/// A title change can affect the tab width. The remaining presentation changes keep the button in place.
struct TabState: Equatable {
    enum CloseMark { case hidden, dot, cross }

    let id: ObjectIdentifier
    let title: String
    var active: Bool
    var dirty = false
    var titleColor: NSColor? = nil
    var toolTip: String? = nil

    func closeMark(hovered: Bool) -> CloseMark {
        if hovered { return .cross }
        if dirty { return .dot }
        return active ? .cross : .hidden
    }

    func matchesButton(_ other: TabState) -> Bool {
        id == other.id && title == other.title
    }
}

private final class TabButton: Action {
    // Inset the contents, keeping the entire tab clickable behind the close button.
    override func draw(_ dirtyRect: NSRect) {
        cell?.draw(withFrame: NSRect(x: 12, y: 0, width: bounds.width - 42, height: bounds.height), in: self)
    }
}

private final class TerminalName: EditingField {
    // Let the button underneath handle clicks until the name is being edited.
    override func hitTest(_ point: NSPoint) -> NSView? {
        isEditable ? super.hitTest(point) : nil
    }
}

final class Tab: Pane {
    static let height: CGFloat = 36
    private static let cross = symbol("xmark", 10)
    private static let dot = symbol("circle.fill", 7)

    let choose: Action
    let close: Action
    let terminalName: NSTextField?
    private let tint: NSColor
    private var state: TabState?
    private var hovered = false

    init(_ title: String, icon: (String, NSColor), terminal: Bool = false) {
        let height = terminal ? TerminalBarLayout.tabHeight : Self.height
        tint = icon.1
        choose = TabButton(icon.0, title, 13, icon.1)
        close = Action("xmark", "关闭 \(title)", 10)
        terminalName = terminal ? TerminalName(labelWithString: title) : nil
        super.init()
        layer?.cornerRadius = 6
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.activeInActiveApp, .inVisibleRect, .mouseEnteredAndExited],
                                        owner: self))

        let font = NSFont.systemFont(ofSize: FontSize.tab)
        choose.imagePosition = .imageLeading
        choose.alignment = .left
        add(choose, close)
        let width: CGFloat
        if let name = terminalName {
            name.font = font
            name.usesSingleLineMode = true
            name.lineBreakMode = .byTruncatingMiddle
            name.focusRingType = .none
            let x = choose.intrinsicContentSize.width + 17
            let size = name.intrinsicContentSize
            width = min(230, max(116, ceil(x + size.width + 42)))
            add(name)
            name.place(x, (height - size.height) / 2, width - x - 30, size.height)
        } else {
            choose.font = font
            choose.title = "  " + title
            choose.lineBreakMode = .byTruncatingMiddle
            width = min(230, max(100, choose.intrinsicContentSize.width + 45))
        }
        frame.size = NSSize(width: width, height: height)
        choose.frame = bounds
        close.place(width - 26, (height - 20) / 2, 20, 20)
    }

    required init?(coder: NSCoder) { fatalError() }

    func update(_ state: TabState) {
        self.state = state
        layer?.backgroundColor = state.active ? NSColor.raised.cgColor : nil
        choose.toolTip = state.toolTip ?? state.title
        choose.contentTintColor = state.active ? tint : .dim
        let color = state.titleColor ?? (state.active ? .fg : .muted)
        if let name = terminalName {
            name.textColor = color
        } else {
            choose.attributedTitle = NSAttributedString(
                string: "  " + state.title,
                attributes: [.foregroundColor: color, .font: NSFont.systemFont(ofSize: FontSize.tab)]
            )
        }
        updateCloseButton()
    }

    private func updateCloseButton() {
        guard let state else { return }
        let mark = state.closeMark(hovered: hovered)
        close.isHidden = mark == .hidden
        close.image = mark == .dot ? Self.dot : Self.cross
        close.contentTintColor = state.dirty ? .accent : .muted
    }

    override func mouseEntered(with event: NSEvent) { hovered = true; updateCloseButton() }
    override func mouseExited(with event: NSEvent) { hovered = false; updateCloseButton() }
}

final class Strip: NSScrollView {
    private let row = Pane(.bar)
    private var states = [TabState]()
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

    /// Selection alone leaves widths, titles and the scroll view's document unchanged.
    func selectTab(from previous: ObjectIdentifier, to next: ObjectIdentifier) -> Bool {
        guard let old = states.firstIndex(where: { $0.id == previous && $0.active }),
              let new = states.firstIndex(where: { $0.id == next }),
              let oldTab = tab(at: old), let newTab = tab(at: new) else { return false }
        states[old].active = false
        states[new].active = true
        oldTab.update(states[old])
        newTab.update(states[new])
        if !row.visibleRect.contains(newTab.frame) { row.scrollToVisible(newTab.frame) }
        return true
    }

    /// Only a change in the tab collection or its titles requires measuring the row again.
    @discardableResult
    func sync(_ next: [TabState], makeTab: (Int) -> Tab) -> Bool {
        guard next != states else { return false }
        defer { states = next }
        if next.elementsEqual(states, by: { $0.matchesButton($1) }) {
            for index in next.indices where next[index] != states[index] {
                guard let tab = tab(at: index) else { continue }
                tab.update(next[index])
                if next[index].active && !states[index].active {
                    row.scrollToVisible(tab.frame)
                }
            }
            return false
        }

        let priorOrigin = contentView.bounds.origin
        row.subviews = []
        var x: CGFloat = 0
        var selected = NSRect.zero
        for (index, state) in next.enumerated() {
            let tab = makeTab(index)
            tab.update(state)
            row.add(tab)
            tab.frame.origin.x = x
            x += tab.frame.width
            if state.active { selected = tab.frame }
        }
        row.frame.size = NSSize(width: x, height: row.subviews.first?.frame.height ?? 0)
        let maxScroll = max(0, x - contentView.bounds.width)
        contentView.scroll(to: NSPoint(x: min(priorOrigin.x, maxScroll), y: 0))
        if !selected.isEmpty { row.scrollToVisible(selected) }
        reflectScrolledClipView(contentView)
        return true
    }

    /// Points scrolled per line reported by a notched mouse wheel (about a third of a tab).
    static let wheelLineStep: CGFloat = 40

    /// New horizontal offset for a wheel delta, clamped to the scrollable range.
    static func scrolledOffset(_ current: CGFloat, delta: CGFloat, precise: Bool,
                               contentWidth: CGFloat, visibleWidth: CGFloat) -> CGFloat {
        let step = precise ? delta : delta * wheelLineStep
        return min(max(0, current - step), max(0, contentWidth - visibleWidth))
    }

    override func scrollWheel(with event: NSEvent) {
        let delta = abs(event.scrollingDeltaX) > abs(event.scrollingDeltaY) ? event.scrollingDeltaX : event.scrollingDeltaY
        var origin = contentView.bounds.origin
        origin.x = Self.scrolledOffset(origin.x, delta: delta, precise: event.hasPreciseScrollingDeltas,
                                       contentWidth: documentView?.frame.width ?? 0,
                                       visibleWidth: contentView.bounds.width)
        contentView.scroll(to: origin)
        reflectScrolledClipView(contentView)
    }
}
