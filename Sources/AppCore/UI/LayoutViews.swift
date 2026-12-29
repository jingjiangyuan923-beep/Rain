import AppKit

/// A layer-backed, flipped container view with a solid background. All app layouts use top-left origins.
open class Pane: NSView {
    open override var isFlipped: Bool { true }

    public init(_ color: NSColor = .clear) {
        super.init(frame: .zero)
        wantsLayer = true
        layer?.backgroundColor = color.cgColor
    }

    public required init?(coder: NSCoder) { fatalError() }

    package func add(_ views: NSView...) { views.forEach(addSubview) }
}

package extension NSView {
    /// Sets the frame in the superview's (usually flipped) coordinates, rounded to whole points.
    /// Skips the assignment when nothing changed, avoiding redundant layout passes.
    func place(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat) {
        let rect = NSRect(x: x.rounded(), y: y.rounded(), width: max(0, w.rounded()), height: max(0, h.rounded()))
        if frame != rect { frame = rect }
    }

    /// Places the view using `rect`'s origin and size, rounded and clamped like `place(_:_:_:_:)`.
    func place(_ rect: CGRect) {
        place(rect.minX, rect.minY, rect.width, rect.height)
    }
}

@MainActor
package func makeLabel(
    _ value: String,
    size: CGFloat = 12,
    color: NSColor = .labelColor,
    weight: NSFont.Weight = .regular
) -> NSTextField {
    let field = NSTextField(labelWithString: value)
    field.font = .systemFont(ofSize: size, weight: weight)
    field.textColor = color
    field.lineBreakMode = .byTruncatingTail
    return field
}

package func symbolImage(_ name: String, size: CGFloat = 13, weight: NSFont.Weight = .regular) -> NSImage? {
    NSImage(systemSymbolName: name, accessibilityDescription: nil)?
        .withSymbolConfiguration(.init(pointSize: size, weight: weight))
}

/// An invisible drag handle. Horizontal dividers report absolute x positions; vertical ones report
/// the vertical distance from the mouse-down point, so callers can apply it to a pre-drag layout.
package final class ResizeDivider: Pane {
    package enum Orientation { case horizontal, vertical }

    private let orientation: Orientation
    private let drawLine: Bool
    private var startWindowY: CGFloat = 0
    package var begin: () -> Void = {}
    package var dragX: (CGFloat) -> Void = { _ in }
    package var dragDeltaY: (CGFloat) -> Void = { _ in }

    package init(orientation: Orientation = .horizontal, drawLine: Bool = false) {
        self.orientation = orientation
        self.drawLine = drawLine
        super.init(.clear)
    }

    package required init?(coder: NSCoder) { fatalError() }

    package override func resetCursorRects() {
        addCursorRect(bounds, cursor: orientation == .horizontal ? .resizeLeftRight : .resizeUpDown)
    }

    package override func mouseDown(with event: NSEvent) {
        startWindowY = event.locationInWindow.y
        begin()
    }

    package override func mouseDragged(with event: NSEvent) {
        switch orientation {
        case .horizontal:
            guard let superview else { return }
            dragX(superview.convert(event.locationInWindow, from: nil).x)
        case .vertical:
            dragDeltaY(event.locationInWindow.y - startWindowY)
        }
    }

    package override func draw(_ dirtyRect: NSRect) {
        guard drawLine else { return }
        NSColor.panelDivider.setFill()
        if orientation == .horizontal {
            NSRect(x: floor(bounds.midX), y: 0, width: 1, height: bounds.height).fill()
        } else {
            NSRect(x: 0, y: floor(bounds.midY), width: bounds.width, height: 1).fill()
        }
    }
}

package extension NSButton {
    static func iconButton(
        symbol: String,
        toolTip: String,
        target: AnyObject?,
        action: Selector,
        tint: NSColor? = nil
    ) -> NSButton {
        let button = NSButton()
        button.configureIconButton(symbol: symbol, toolTip: toolTip, target: target, action: action, tint: tint)
        return button
    }

    func configureIconButton(
        symbol: String,
        toolTip: String,
        target: AnyObject?,
        action: Selector,
        tint: NSColor? = nil
    ) {
        title = ""
        bezelStyle = .recessed
        showsBorderOnlyWhileMouseInside = true
        image = NSImage(systemSymbolName: symbol, accessibilityDescription: toolTip)
        imagePosition = .imageOnly
        if let tint { contentTintColor = tint }
        self.toolTip = toolTip
        setAccessibilityLabel(toolTip)
        self.target = target
        self.action = action
    }
}
