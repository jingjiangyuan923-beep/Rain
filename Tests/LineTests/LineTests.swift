import AppCore
import AppKit
import Testing
@testable import Line

private let bounds = CGRect(x: 0, y: 0, width: 1009, height: 609)
private let layout = PaneLayout.pane(1).inserting(2, after: 1, axis: .columns)
    .inserting(3, after: 2, axis: .rows)

@Test func nestedPanesAndFocus() {
    let grid = layout.geometry(in: bounds)
    #expect(grid.panes[1] == CGRect(x: 0, y: 0, width: 500, height: 609))
    #expect(grid.panes[2] == CGRect(x: 509, y: 0, width: 500, height: 300))
    #expect(grid.panes[3] == CGRect(x: 509, y: 309, width: 500, height: 300))
    #expect(grid.neighbor(of: 1, toward: .right) == 2)
    #expect(grid.neighbor(of: 2, toward: .down) == 3)
    #expect(grid.neighbor(of: 3, toward: .up) == 2)
    #expect(grid.neighbor(of: 3, toward: .left) == 1)
    #expect(grid.neighbor(of: 1, toward: .down) == nil)
}

@Test func draggingNestedSplit() throws {
    let grid = layout.geometry(in: bounds)
    let inner = try #require(grid.dividers[3])
    let fraction = inner.ratio(at: CGPoint(x: 750, y: 244.5))
    let moved = layout.moving(3, to: fraction).geometry(in: bounds)
    #expect(moved.panes[2]?.height == 240)
    #expect(moved.panes[3]?.height == 360)
    #expect(moved.panes[1] == grid.panes[1])
    let clamped = layout.moving(2, to: -0.2).moving(3, to: 1.3).geometry(in: bounds)
    #expect(clamped.panes[1]?.width == PaneLayout.minimum.width)
    #expect(clamped.panes[3]?.height == PaneLayout.minimum.height)
}

@Test func closingDoesNotRecreateSurvivors() throws {
    let right = try #require(layout.removing(1))
    #expect(right.ids == [2, 3])
    #expect(right.geometry(in: bounds).panes[2]?.width == bounds.width)
    let last = try #require(right.removing(2))
    #expect(last.geometry(in: bounds).panes[3] == bounds)
    #expect(last.removing(3) == nil)
}

@Test func textStyleRoundTrip() throws {
    let suite = "Line.tests." + UUID().uuidString
    let defaults = try #require(UserDefaults(suiteName: suite))
    defer { defaults.removePersistentDomain(forName: suite) }
    var style = TextStyle(defaults: defaults)
    style.size = -1
    #expect(style.size == TextStyle.sizes.lowerBound)
    style.size = 500
    #expect(style.size == TextStyle.sizes.upperBound)
    style.size = 22
    style.rgb = 0xAFD9CC
    style.save(to: defaults)
    #expect(TextStyle(defaults: defaults) == style)
    #expect(style.color.rgb == style.rgb)
}

@MainActor
func waitFor(_ condition: @MainActor () -> Bool) async throws -> Bool {
    let clock = ContinuousClock()
    let limit = clock.now + .seconds(4)
    while !condition() {
        if clock.now >= limit { return false }
        try await Task.sleep(for: .milliseconds(30))
    }
    return true
}

@MainActor
@Test func terminalRunsInteractiveShell() async throws {
    _ = NSApplication.shared
    let pane = TerminalPane(id: 1, appearance: TextStyle())
    defer { pane.stop() }
    let directory = FileManager.default.temporaryDirectory.resolvingSymlinksInPath()
    pane.startProcess(executable: "/bin/zsh", args: ["-f"], currentDirectory: directory.path)
    #expect(pane.process.running)

    func submit(_ command: String) {
        pane.process.send(data: Array((command + "\r").utf8)[...])
    }

    // Split the literal so an echoed command cannot produce a false positive.
    submit("printf '终端%s\\n' 正常")
    let outputOK = try await waitFor {
        String(decoding: pane.getBufferAsData(), as: UTF8.self).contains("终端正常")
    }
    #expect(outputOK)
    #expect(URL(fileURLWithPath: pane.directory).standardizedFileURL.path == directory.standardizedFileURL.path)
    let started = pane.getWindowSize()
    pane.frame = CGRect(x: 0, y: 0, width: 440, height: 240)
    let resized = pane.getWindowSize()
    #expect(resized.ws_col < started.ws_col)
    #expect(resized.ws_row < started.ws_row)
    submit("stty size")
    let sizeOK = try await waitFor {
        String(decoding: pane.getBufferAsData(), as: UTF8.self)
            .contains("\(resized.ws_row) \(resized.ws_col)")
    }
    #expect(sizeOK)
    submit("cat")
    let jobVisible = try await waitFor { pane.hasForegroundJob }
    #expect(jobVisible)
    pane.process.send(data: [4])
    let jobDone = try await waitFor { !pane.hasForegroundJob }
    #expect(jobDone)
    var exited = false
    pane.onExit = { _ in exited = true }
    submit("exit")
    let finished = try await waitFor { exited }
    #expect(finished)
}

@MainActor
@Test func fontPanelDismissesOnTerminalClick() throws {
    let app = NSApplication.shared
    let window = TerminalWindow(style: TextStyle())
    let panel = FontPanel(style: TextStyle())
    defer { panel.close(); window.close() }
    window.makeKeyAndOrderFront(nil)
    func click(_ target: NSWindow, at point: NSPoint) throws {
        for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
            let event = try #require(NSEvent.mouseEvent(with: type, location: point, modifierFlags: [],
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: target.windowNumber,
                context: nil, eventNumber: 1, clickCount: 1, pressure: 1))
            app.sendEvent(event)
        }
    }
    panel.makeKeyAndOrderFront(nil)
    try click(panel, at: NSPoint(x: 12, y: 12))
    #expect(panel.isVisible)
    try click(window, at: NSPoint(x: 100, y: 100))
    #expect(!panel.isVisible)
    panel.makeKeyAndOrderFront(nil)
    func colorWell(in view: NSView) -> NSColorWell? {
        if let well = view as? NSColorWell { return well }
        return view.subviews.lazy.compactMap { colorWell(in: $0) }.first
    }
    let well = try #require(colorWell(in: panel.contentView!))
    well.activate(true)
    #expect(well.isActive)
    #expect(panel.isVisible)
    try click(window, at: NSPoint(x: 100, y: 100))
    #expect(!panel.isVisible)
    #expect(!well.isActive && !NSColorPanel.shared.isVisible)

    // Clicking the titlebar settings control should toggle cleanly without closing on mouseDown and reopening.
    panel.makeKeyAndOrderFront(nil)
    var visibleWhenClicked = false
    window.onSettings = {
        visibleWhenClicked = panel.isVisible
        panel.close()
    }
    func settingsButton(in view: NSView) -> NSButton? {
        if let button = view as? NSButton, button.action == #selector(TerminalWindow.fontSettings) { return button }
        return view.subviews.lazy.compactMap { settingsButton(in: $0) }.first
    }
    let button = try #require(settingsButton(in: window.contentView!.superview!))
    let center = button.convert(NSPoint(x: button.bounds.midX, y: button.bounds.midY), to: nil)
    #expect(window.isSettingsControl(at: center))
    let up = try #require(NSEvent.mouseEvent(with: .leftMouseUp, location: center, modifierFlags: [],
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
        context: nil, eventNumber: 1, clickCount: 1, pressure: 0))
    let down = try #require(NSEvent.mouseEvent(with: .leftMouseDown, location: center, modifierFlags: [],
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
        context: nil, eventNumber: 1, clickCount: 1, pressure: 1))
    app.postEvent(up, atStart: false)
    app.sendEvent(down)
    #expect(visibleWhenClicked)
    #expect(!panel.isVisible)
}

@MainActor
@Test func windowSplitsZoomAndTextSettings() async throws {
    _ = NSApplication.shared
    var style = TextStyle()
    let window = TerminalWindow(style: style)
    window.appearance = NSAppearance(named: .darkAqua)
    defer { window.close() }
    let canvas = window.canvas
    canvas.startShell = { pane, _ in
        pane.suspendsRenderingWhenNotVisible = false
        pane.feed(text: "Line  \(pane.paneID)\r\n终端测试\r\n$ ")
    }
    canvas.openInitialPane()
    window.splitRight()
    window.splitBelow()
    let first = try #require(canvas.terminals[1])
    let right = try #require(canvas.terminals[2])
    let bottom = try #require(canvas.terminals[3])
    #expect(first.frame.maxX < right.frame.minX)
    #expect(right.frame.maxY < bottom.frame.minY)
    #expect(canvas.active === bottom)
    #expect(window.firstResponder === bottom)
    window.focusUp()
    #expect(canvas.active === right)
    let oldFrame = right.frame
    window.zoomPane()
    #expect(first.isHidden && bottom.isHidden)
    #expect(right.frame.width > oldFrame.width)
    window.zoomPane()
    #expect(!first.isHidden && !bottom.isHidden)
    #expect(right.frame == oldFrame)
    window.focusLeft()
    #expect(window.firstResponder === first)
    style.size = 19
    style.rgb = 0x85CAFF
    let panel = FontPanel(style: style)
    panel.appearance = window.appearance
    defer { panel.close() }
    panel.contentView?.layoutSubtreeIfNeeded()
    canvas.apply(style)
    // SwiftTerm applies native colors on the next main-thread rendering pass.
    try await Task.sleep(for: .milliseconds(120))
    for pane in canvas.terminals.values {
        #expect(pane.nativeForegroundColor.rgb == style.rgb)
        #expect(pane.font.pointSize == 19)
        let background = try #require(pane.layer?.backgroundColor)
        #expect(NSColor(cgColor: background)?.rgb == NSColor.canvas.rgb)
    }
    if let path = ProcessInfo.processInfo.environment["LINE_PREVIEW_DIR"] {
        for (name, root) in [("window", window.contentView?.superview), ("font", panel.contentView?.superview)] {
            let view = try #require(root)
            view.layoutSubtreeIfNeeded()
            let bitmap = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
            view.cacheDisplay(in: view.bounds, to: bitmap)
            let data = try #require(bitmap.representation(using: .png, properties: [:]))
            try data.write(to: URL(fileURLWithPath: path).appendingPathComponent(name + ".png"))
        }
    }
    window.closePane()
    #expect(canvas.terminals.count == 2)
    #expect(canvas.active === right)
    #expect(right.frame.width > oldFrame.width)
}
