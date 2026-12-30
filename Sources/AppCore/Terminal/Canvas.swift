import AppKit

private final class SplitHandle: NSView {
    let axis: Axis
    private var hovered = false { didSet { needsDisplay = true } }
    private var offset = CGPoint.zero
    var move: ((CGPoint?) -> Void)?

    init(axis: Axis) {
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

@MainActor
package final class Canvas: NSView {
    package override var isFlipped: Bool { true }
    private var tree = PaneLayout.pane(1)
    private var nextID = 2
    private var handles: [Int: SplitHandle] = [:]
    private var geometry = PaneLayout.Geometry(bounds: .zero)
    private let reaper: ProcessReaper
    private var dropFrame: NSRect? {
        didSet { if oldValue != dropFrame { needsDisplay = true } }
    }
    package private(set) var terminals: [Int: TerminalPane] = [:]
    private(set) var activeID = 1
    package private(set) var zoomed = false
    private var showingSinglePane: Bool { zoomed || !tree.canDisplayAll(in: bounds.size) }
    private var style: TextStyle
    private let makePane: (Int, TextStyle) -> TerminalPane
    private let startShell: (TerminalPane, String) -> Void
    package var didCloseLast: ((Bool) -> Void)?
    package var didChangeLayout: (() -> Void)?

    package var active: TerminalPane? { terminals[activeID] }
    package var hasJobs: Bool { terminals.values.contains { $0.hasForegroundJob } }
    package var paneMinimum: NSSize { tree.minimumSize }

    package var minimum: NSSize {
        let size = tree.minimumSize
        return NSSize(width: max(420, size.width), height: max(240, size.height))
    }

    package init(
        frame: NSRect,
        style: TextStyle,
        reaper: ProcessReaper = ProcessReaper(),
        makePane: @escaping (Int, TextStyle) -> TerminalPane = { TerminalPane(id: $0, appearance: $1) },
        startShell: @escaping (TerminalPane, String) -> Void
    ) {
        self.reaper = reaper
        self.makePane = makePane
        self.startShell = startShell
        self.style = style
        super.init(frame: frame)
        wantsLayer = true
        layer?.backgroundColor = NSColor.canvas.cgColor
        registerForDraggedTypes([.fileURL])
    }

    package required init?(coder: NSCoder) { fatalError() }

    package func openInitialPane(directory: String = NSHomeDirectory()) {
        addTerminal(id: activeID, directory: directory)
    }

    private func addTerminal(id: Int, directory: String) {
        let terminal = makePane(id, style)
        terminals[id] = terminal
        terminal.onFocus = { [weak self] in self?.focused(id) }
        terminal.onExit = { [weak self] in self?.remove(id: id) }
        addSubview(terminal)
        activeID = id
        updateLayout()
        startShell(terminal, directory)
        window?.makeFirstResponder(terminal)
    }

    package func split(_ axis: Axis, prepare: (NSSize) -> Void = { _ in }) {
        guard let current = active else { return }
        let id = nextID
        let candidate = tree.inserting(id, after: activeID, axis: axis)
        if !candidate.fits(in: bounds.size) { prepare(candidate.minimumSize) }
        guard candidate.canDisplayAll(in: bounds.size) else {
            NSSound.beep()
            return
        }
        zoomed = false
        nextID += 1
        tree = candidate
        addTerminal(id: id, directory: current.workingDirectory)
    }

    package func remove(id: Int) {
        guard let pane = terminals.removeValue(forKey: id) else { return }
        let hadFocus = window?.firstResponder === pane
        let ids = tree.ids
        reaper.stop([pane], quitting: false)
        pane.removeFromSuperview()
        guard let next = tree.removing(id) else { didCloseLast?(hadFocus); return }
        tree = next
        if activeID == id {
            let index = ids.firstIndex(of: id) ?? 0
            activeID = next.ids[min(index, next.ids.count - 1)]
            zoomed = false
        }
        if terminals.count == 1 { zoomed = false }
        updateLayout()
        if hadFocus { window?.makeFirstResponder(active) }
    }

    package func shutdown(quitting: Bool = false) {
        let all = Array(terminals.values)
        reaper.stop(all, quitting: quitting)
        terminals.removeAll()
    }

    private func focused(_ id: Int) {
        guard activeID != id, terminals[id] != nil else { return }
        activeID = id
        needsDisplay = true
    }

    package func focus(_ direction: Direction) {
        guard let id = geometry.neighbor(of: activeID, toward: direction) else { return }
        if showingSinglePane { activeID = id; updateLayout() }
        window?.makeFirstResponder(terminals[id])
    }

    package func toggleZoom() {
        guard terminals.count > 1 else { return }
        zoomed.toggle()
        updateLayout()
        window?.makeFirstResponder(active)
    }

    package func apply(_ newStyle: TextStyle) {
        style = newStyle
        for pane in terminals.values { pane.apply(style) }
    }

    private func updateLayout() {
        needsLayout = true
        layoutSubtreeIfNeeded()
        didChangeLayout?()
    }

    package override func layout() {
        super.layout()
        geometry = tree.geometry(in: bounds)
        let single = showingSinglePane
        for (id, pane) in terminals {
            pane.isHidden = single && id != activeID
            if let rect = geometry.panes[id], !pane.isHidden {
                let padded = (single ? bounds : rect).insetBy(dx: 12, dy: 10)
                if pane.frame != padded { pane.frame = padded }
            }
        }
        for id in Array(handles.keys) where geometry.dividers[id] == nil {
            handles.removeValue(forKey: id)?.removeFromSuperview()
        }
        for (id, divider) in geometry.dividers {
            let handle = handles[id] ?? makeHandle(id: id, axis: divider.axis)
            handle.frame = divider.frame
            handle.isHidden = single
        }
        needsDisplay = true
    }

    private func makeHandle(id: Int, axis: Axis) -> SplitHandle {
        let handle = SplitHandle(axis: axis)
        handle.move = { [weak self] point in
            guard let self, let divider = self.geometry.dividers[id] else { return }
            self.tree = self.tree.moving(id, to: point.map(divider.ratio) ?? 0.5)
            self.needsLayout = true
        }
        handles[id] = handle
        addSubview(handle)
        return handle
    }

    package override func draw(_ dirtyRect: NSRect) {
        NSColor.canvas.setFill()
        bounds.fill()
        if let dropFrame {
            NSColor.mintAccent.setStroke()
            let outline = NSBezierPath(roundedRect: dropFrame.insetBy(dx: -6, dy: -5),
                                       xRadius: 5, yRadius: 5)
            outline.lineWidth = 2
            outline.stroke()
        }
        guard terminals.count > 1, !showingSinglePane, let frame = geometry.panes[activeID] else { return }
        NSColor.mintAccent.withAlphaComponent(0.8).setFill()
        NSBezierPath(roundedRect: NSRect(x: frame.minX + 1, y: frame.minY + 11,
                                        width: 3, height: 21), xRadius: 1.5, yRadius: 1.5).fill()
    }

    package func pane(atWindowPoint point: NSPoint) -> TerminalPane? {
        let location = convert(point, from: nil)
        guard let id = geometry.pane(at: location, zoomedPane: showingSinglePane ? activeID : nil) else { return nil }
        return terminals[id]
    }

    private func dropTarget(_ sender: NSDraggingInfo) -> TerminalPane? {
        guard sender.draggingSourceOperationMask.contains(.copy),
              sender.draggingPasteboard.availableType(from: [.fileURL]) != nil else { return nil }
        return pane(atWindowPoint: sender.draggingLocation)
    }

    package override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        draggingUpdated(sender)
    }

    package override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation {
        dropFrame = dropTarget(sender)?.frame
        return dropFrame == nil ? [] : .copy
    }

    package override func draggingExited(_ sender: NSDraggingInfo?) {
        dropFrame = nil
    }

    package override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        defer { dropFrame = nil }
        guard let target = dropTarget(sender),
              let text = FileDrop.shellText(from: sender.draggingPasteboard) else { return false }
        return target.pasteDroppedText(text)
    }
}
