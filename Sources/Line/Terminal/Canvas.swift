import AppCore
import AppKit

private final class SplitHandle: NSView {
    let id: Int
    let axis: Axis
    private var hovered = false { didSet { needsDisplay = true } }
    private var offset = CGPoint.zero
    var move: ((CGPoint?) -> Void)?

    init(id: Int, axis: Axis) {
        self.id = id
        self.axis = axis
        super.init(frame: .zero)
        addTrackingArea(NSTrackingArea(rect: .zero,
            options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
    }

    required init?(coder: NSCoder) { fatalError() }

    override func resetCursorRects() {
        addCursorRect(bounds, cursor: axis == .columns ? .resizeLeftRight : .resizeUpDown)
    }

    override func mouseEntered(with event: NSEvent) { hovered = true }
    override func mouseExited(with event: NSEvent) { hovered = false }

    override func mouseDown(with event: NSEvent) {
        if event.clickCount == 2 { move?(nil); return }
        guard let p = superview?.convert(event.locationInWindow, from: nil) else { return }
        offset = CGPoint(x: p.x - frame.midX, y: p.y - frame.midY)
    }

    override func mouseDragged(with event: NSEvent) {
        guard let p = superview?.convert(event.locationInWindow, from: nil) else { return }
        move?(CGPoint(x: p.x - offset.x, y: p.y - offset.y))
    }

    override func draw(_ dirtyRect: NSRect) {
        let thickness: CGFloat = hovered ? 3 : 1
        let inset = (PaneLayout.gap - thickness) / 2
        let bar = axis == .columns ? bounds.insetBy(dx: inset, dy: 0) : bounds.insetBy(dx: 0, dy: inset)
        (hovered ? NSColor.mintAccent : NSColor.panelDivider).setFill()
        bar.fill()
    }
}

final class Canvas: NSView {
    override var isFlipped: Bool { true }
    private var tree = PaneLayout.pane(1)
    private var nextID = 2
    private var handles: [Int: SplitHandle] = [:]
    private var geometry = PaneLayout.Geometry()
    private var dropFrame: NSRect? {
        didSet { if oldValue != dropFrame { needsDisplay = true } }
    }
    private(set) var terminals: [Int: TerminalPane] = [:]
    private(set) var activeID = 1
    private(set) var zoomed = false
    private var style: TextStyle
    var startShell: (TerminalPane, String) -> Void = { $0.launch(directory: $1) }
    var didCloseLast: (() -> Void)?
    var didChangeLayout: (() -> Void)?

    var active: TerminalPane? { terminals[activeID] }
    var hasJobs: Bool { terminals.values.contains { $0.hasForegroundJob } }
    var minimum: NSSize {
        let size = tree.minimumSize
        return NSSize(width: max(420, size.width), height: max(240, size.height))
    }

    init(frame: NSRect, style: TextStyle) {
        self.style = style
        super.init(frame: frame)
        wantsLayer = true
        layer?.backgroundColor = NSColor.canvas.cgColor
        registerForDraggedTypes([.fileURL])
    }

    required init?(coder: NSCoder) { fatalError() }

    func openInitialPane() {
        addTerminal(id: activeID, directory: NSHomeDirectory())
    }

    private func addTerminal(id: Int, directory: String) {
        let terminal = TerminalPane(id: id, appearance: style)
        terminals[id] = terminal
        terminal.onExit = { [weak self] in self?.remove(id: $0) }
        addSubview(terminal)
        activeID = id
        updateLayout()
        startShell(terminal, directory)
        window?.makeFirstResponder(terminal)
    }

    func split(_ axis: Axis) {
        guard let current = active else { return }
        let id = nextID
        let candidate = tree.inserting(id, after: activeID, axis: axis)
        guard bounds.width >= candidate.minimumSize.width, bounds.height >= candidate.minimumSize.height else {
            NSSound.beep()
            return
        }
        zoomed = false
        nextID += 1
        tree = candidate
        addTerminal(id: id, directory: current.directory)
    }

    func remove(id: Int) {
        guard let pane = terminals.removeValue(forKey: id) else { return }
        let ids = tree.ids
        pane.stop()
        pane.removeFromSuperview()
        guard let next = tree.removing(id) else { didCloseLast?(); return }
        tree = next
        if activeID == id {
            let index = ids.firstIndex(of: id) ?? 0
            activeID = next.ids[min(index, next.ids.count - 1)]
            zoomed = false
        }
        if terminals.count == 1 { zoomed = false }
        updateLayout()
        window?.makeFirstResponder(active)
    }

    func shutdown() {
        for pane in terminals.values { pane.stop() }
        terminals.removeAll()
    }

    func focused(_ pane: TerminalPane) {
        guard activeID != pane.paneID, terminals[pane.paneID] != nil else { return }
        activeID = pane.paneID
        needsDisplay = true
    }

    func focus(_ direction: Direction) {
        guard let id = geometry.neighbor(of: activeID, toward: direction) else { return }
        if zoomed { activeID = id; updateLayout() }
        window?.makeFirstResponder(terminals[id])
    }

    func toggleZoom() {
        guard terminals.count > 1 else { return }
        zoomed.toggle()
        updateLayout()
        window?.makeFirstResponder(active)
    }

    func apply(_ newStyle: TextStyle) {
        style = newStyle
        for pane in terminals.values { pane.apply(style) }
    }

    private func updateLayout() {
        needsLayout = true
        layoutSubtreeIfNeeded()
        didChangeLayout?()
    }

    override func layout() {
        super.layout()
        geometry = tree.geometry(in: bounds)
        for (id, pane) in terminals {
            pane.isHidden = zoomed && id != activeID
            if let rect = geometry.panes[id], !pane.isHidden {
                let padded = (zoomed ? bounds : rect).insetBy(dx: 12, dy: 10)
                if pane.frame != padded { pane.frame = padded }
            }
        }
        for id in Array(handles.keys) where geometry.dividers[id] == nil {
            handles.removeValue(forKey: id)?.removeFromSuperview()
        }
        for (id, divider) in geometry.dividers {
            let handle = handles[id] ?? makeHandle(id: id, axis: divider.axis)
            handle.frame = divider.frame
            handle.isHidden = zoomed
        }
        needsDisplay = true
    }

    private func makeHandle(id: Int, axis: Axis) -> SplitHandle {
        let handle = SplitHandle(id: id, axis: axis)
        handle.move = { [weak self] point in
            guard let self, let divider = self.geometry.dividers[id] else { return }
            self.tree = self.tree.moving(id, to: point.map(divider.ratio) ?? 0.5)
            self.needsLayout = true
        }
        handles[id] = handle
        addSubview(handle)
        return handle
    }

    override func draw(_ dirtyRect: NSRect) {
        NSColor.canvas.setFill()
        bounds.fill()
        if let dropFrame {
            NSColor.mintAccent.setStroke()
            let outline = NSBezierPath(roundedRect: dropFrame.insetBy(dx: -6, dy: -5),
                                       xRadius: 5, yRadius: 5)
            outline.lineWidth = 2
            outline.stroke()
        }
        guard terminals.count > 1, !zoomed, let frame = geometry.panes[activeID] else { return }
        NSColor.mintAccent.withAlphaComponent(0.8).setFill()
        NSBezierPath(roundedRect: NSRect(x: frame.minX + 1, y: frame.minY + 11,
                                        width: 3, height: 21), xRadius: 1.5, yRadius: 1.5).fill()
    }

    private func pane(atWindowPoint point: NSPoint) -> TerminalPane? {
        let location = convert(point, from: nil)
        guard bounds.contains(location) else { return nil }
        if zoomed { return active }
        guard let id = geometry.panes.first(where: { $0.value.contains(location) })?.key else { return nil }
        return terminals[id]
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(pane(atWindowPoint: event.locationInWindow) ?? active)
    }

    private func dropTarget(_ sender: NSDraggingInfo) -> TerminalPane? {
        guard sender.draggingSourceOperationMask.contains(.copy),
              sender.draggingPasteboard.availableType(from: [.fileURL]) != nil else { return nil }
        return pane(atWindowPoint: sender.draggingLocation)
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        draggingUpdated(sender)
    }

    override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation {
        dropFrame = dropTarget(sender)?.frame
        return dropFrame == nil ? [] : .copy
    }

    override func draggingExited(_ sender: NSDraggingInfo?) {
        dropFrame = nil
    }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        defer { dropFrame = nil }
        guard let target = dropTarget(sender),
              let text = FileDrop.shellText(from: sender.draggingPasteboard) else { return false }
        window?.makeFirstResponder(target)
        target.pasteText(text)
        if let window, window.isVisible, !window.isKeyWindow {
            window.makeKeyAndOrderFront(nil)
            NSApp.activate()
        }
        return true
    }
}
