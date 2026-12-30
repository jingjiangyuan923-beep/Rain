import AppCore
import AppKit
import RainKit
import SwiftTerm

@MainActor
final class TerminalTab: NSObject {
    let canvas: Canvas
    let number: Int
    var program: String
    private var customName: String?
    var name: String { customName ?? "\(program) \(number)" }
    var hasRunningTasks: Bool {
        canvas.terminals.values.contains { $0.hasChildProcesses || $0.hasForegroundJob }
    }

    init(canvas: Canvas, number: Int, program: String) {
        self.canvas = canvas
        self.number = number
        self.program = program
    }

    func rename(to value: String) {
        let trimmed = value.trimmingCharacters(in: .whitespacesAndNewlines)
        customName = trimmed.isEmpty ? nil : trimmed
    }
}

final class Console: Pane, NSTextFieldDelegate {
    let strip = Strip()
    private let header = Pane(.bar)
    let heightHandle = ResizeDivider(orientation: .vertical)
    let empty = Action("plus", "新建终端")
    let create = Action("plus", "新建终端  ⌘T", 14)
    let split = Action("rectangle.split.2x1", "左右分屏  ⌘D", 14)
    let below = Action("rectangle.split.1x2", "上下分屏  ⇧⌘D", 14)
    let paneZoom = Action("arrow.up.left.and.arrow.down.right", "放大或恢复分屏  ⇧⌘↩")
    private let previewDivider = ResizeDivider(orientation: .horizontal, drawLine: true)
    private var previewWidth: CGFloat?
    private(set) var sidebar: PreviewSidebar?
    var requestHeight: (CGFloat) -> Void = { _ in }
    let zoom = Action("chevron.up", "最大化 / 还原终端  ⇧⌘J")
    let hide = Action("xmark", "隐藏终端  ⌘J", 11)
    private let line = Pane(.border)
    private var actions: [Action] { [create, split, below, paneZoom, zoom, hide] }

    private var consoleLayout = ConsoleLayout<TerminalTab>()
    private let reaper = ProcessReaper()
    private let style = TextStyle(size: Int(FontSize.terminal))
    var update: () -> Void = {}
    var folder: URL?

    var tabs: [TerminalTab] { consoleLayout.items }
    var selectedTab: TerminalTab? { consoleLayout.current }
    var current: TerminalPane? { selectedTab?.canvas.active }
    var sessionCount: Int { tabs.reduce(0) { $0 + $1.canvas.terminals.count } }
    var hasRunningTasks: Bool { tabs.contains { $0.hasRunningTasks } }
    var sidebarFocused: Bool {
        guard !isHidden, let sidebar, let view = window?.firstResponder as? NSView else { return false }
        return view.isDescendant(of: sidebar)
    }
    var hasFocus: Bool {
        guard !isHidden, let view = window?.firstResponder as? NSView else { return false }
        return view.isDescendant(of: self)
    }

    private var sequence = 0
    private var titleTimer: Timer?
    private var editing: (item: TerminalTab, field: NSTextField, original: String)?

    init() {
        super.init(.console)
        add(header, line, empty, previewDivider)
        header.add(heightHandle, strip)
        actions.forEach { header.addSubview($0) }
        split.run = { [weak self] in self?.splitPane(.columns) }
        below.run = { [weak self] in self?.splitPane(.rows) }
        paneZoom.run = { [weak self] in self?.togglePaneZoom() }
        previewDivider.isHidden = true
        previewDivider.dragX = { [weak self] x in
            guard let self else { return }
            previewWidth = bounds.width - x - 4
            needsLayout = true
        }
        empty.title = "  新建终端"
        empty.font = .systemFont(ofSize: FontSize.ui)
        empty.imagePosition = .imageLeading
        create.run = { [weak self] in self?.start() }
        empty.run = create.run
        updatePaneControls()
    }

    required init?(coder: NSCoder) { fatalError() }

    deinit { titleTimer?.invalidate() }

    private func monitorPrograms() {
        guard titleTimer == nil else { return }
        let timer = Timer(timeInterval: 0.8, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.refreshPrograms() }
        }
        timer.tolerance = 0.15
        RunLoop.main.add(timer, forMode: .default)
        titleTimer = timer
    }

    private func refreshPrograms() {
        guard !isHidden else { return }
        var changed = false
        for item in tabs {
            if let program = item.canvas.active?.foregroundProgram(), program != item.program {
                item.program = program
                changed = true
            }
        }
        if changed {
            refreshTabs()
            update()
        }
    }

    private var expanded: Bool { header.isHidden }
    private var bodyInset: CGFloat { TerminalBarLayout.bodyInset(expanded: expanded) }

    func setExpanded(_ value: Bool, titleBar: Pane) {
        guard expanded != value else { return }
        header.isHidden = value
        // Only the controls change parents. Keep the live canvases and preview in place.
        let destination = expanded ? titleBar : header
        destination.addSubview(strip)
        actions.forEach { destination.addSubview($0) }
        line.isHidden = expanded
        updatePaneControls()
        needsLayout = true
    }

    @discardableResult
    func layoutControls(width: CGFloat, toolbar: ToolbarLayout? = nil, windowButtonsEnd: CGFloat = 0) -> TerminalBarLayout {
        let buttons = actions.filter { !$0.isHidden }
        let layout = TerminalBarLayout(width: width, tabsWidth: strip.tabsWidth, buttonCount: buttons.count,
                                       toolbar: toolbar, windowButtonsEnd: windowButtonsEnd)
        for (button, frame) in zip(buttons, layout.buttons) { button.place(frame) }
        let resized = strip.frame.width != layout.tabs.width
        strip.place(layout.tabs)
        if resized, let selectedTab, let index = tabs.firstIndex(of: selectedTab), let tab = strip.tab(at: index) {
            tab.scrollToVisible(tab.bounds)
        }
        if !expanded { heightHandle.place(layout.dragArea) }
        return layout
    }

    override func layout() {
        super.layout()
        guard !isHidden else { return }
        if !expanded {
            header.place(0, 0, bounds.width, TerminalBarLayout.tabHeight)
            layoutControls(width: bounds.width)
            line.place(0, TerminalBarLayout.tabHeight, bounds.width, WorkspaceMetrics.rule)
        }
        layoutBody(minimumWidth: selectedTab?.canvas.paneMinimum.width ?? 0)
    }

    private func layoutBody(minimumWidth: CGFloat) {
        let top = bodyInset
        let height = max(0, bounds.height - top)
        var width = bounds.width
        if let sidebar {
            let available = max(0, width - 7)
            let side = TerminalPreviewLayout.width(available: available, preferred: previewWidth,
                                                   canvasMinimum: minimumWidth)
            width = available - side
            previewDivider.place(width, top, 7, height)
            sidebar.place(width + 7, top, side, height)
        }
        selectedTab?.canvas.place(0, top, width, height)
        empty.place((width - 140) / 2, top + (height - 32) / 2, 140, 32)
    }

    func openPreview(_ url: URL) {
        if let sidebar {
            sidebar.load(url)
        } else {
            let view = PreviewSidebar(url: url)
            sidebar = view
            add(view)
            previewDivider.isHidden = false
        }
        requestHeight(230)
        needsLayout = true
    }

    func closePreview() {
        guard let sidebar else { return }
        let restoreFocus = hasFocus
        sidebar.removeFromSuperview()
        self.sidebar = nil
        previewDivider.isHidden = true
        needsLayout = true
        if restoreFocus { window?.makeFirstResponder(current) }
    }

    func splitPane(_ axis: Axis) {
        if selectedTab == nil { start() }
        selectedTab?.canvas.split(axis) { required in
            requestHeight(required.height + bodyInset)
            layoutBody(minimumWidth: required.width)
            needsLayout = true
        }
    }

    private var zoomState: ConsoleZoom {
        let canvas = selectedTab?.canvas
        return ConsoleZoom(paneCount: canvas?.terminals.count ?? 0, expanded: expanded,
                           paneZoomed: canvas?.zoomed == true)
    }

    func togglePaneZoom() {
        if zoomState.targetsPane { selectedTab?.canvas.toggleZoom() }
        else { zoom.run() }
    }

    func focusPane(_ direction: Direction) { selectedTab?.canvas.focus(direction) }

    func pane(at point: NSPoint) -> TerminalPane? {
        selectedTab?.canvas.pane(atWindowPoint: point)
    }

    private static func mergedPath(_ existing: String?) -> String {
        var entries = (existing ?? "/usr/bin:/bin:/usr/sbin:/sbin").split(separator: ":").map(String.init)
        for extra in ["/opt/homebrew/bin", "/usr/local/bin"] where !entries.contains(extra) {
            entries.append(extra)
        }
        return entries.joined(separator: ":")
    }

    private func makeTab() -> TerminalTab {
        let cwd = (folder ?? FileManager.default.homeDirectoryForCurrentUser).path
        sequence += 1
        let frame = NSRect(x: 0, y: bodyInset, width: max(420, bounds.width),
                           height: max(120, bounds.height - bodyInset))
        var env = ProcessInfo.processInfo.environment
        env["PATH"] = Self.mergedPath(env["PATH"])
        let loginShell = LoginShell.resolve(environment: env)
        env["SHELL"] = loginShell
        let canvas = Canvas(frame: frame, style: style, reaper: reaper,
                            makePane: { Shell(id: $0, appearance: $1) }) { shell, directory in
            shell.registerForDraggedTypes(Shell.draggedTypes)
            let menu = NSMenu.toolContext()
            menu.addClipboardCommands(includeCut: false, target: shell)
            shell.menu = menu
            shell.startLoginShell(loginShell, directory: directory, environment: env)
        }
        let tab = TerminalTab(canvas: canvas, number: sequence, program: LoginShell.displayName(for: loginShell))
        addSubview(canvas, positioned: .below, relativeTo: previewDivider)
        canvas.openInitialPane(directory: cwd)
        canvas.didCloseLast = { [weak self, weak tab] hadFocus in
            if let tab { self?.remove(tab, focus: hadFocus) }
        }
        canvas.didChangeLayout = { [weak self] in
            self?.needsLayout = true
            self?.updatePaneControls()
            self?.refreshTabs()
            self?.update()
        }
        monitorPrograms()
        return tab
    }

    private func updatePaneControls() {
        let state = zoomState
        if expanded && zoom.isHidden == state.targetsPane { superview?.needsLayout = true }
        zoom.isHidden = !state.targetsPane
        zoom.image = symbol(expanded ? "chevron.down" : "chevron.up")
        paneZoom.image = symbol(state.isZoomed ? "arrow.down.right.and.arrow.up.left" : "arrow.up.left.and.arrow.down.right")
        let action = state.isZoomed ? "还原" : "放大"
        let target = state.targetsPane ? "当前分屏" : "终端"
        let hint = "\(action)\(target)  ⇧⌘↩"
        paneZoom.toolTip = hint
        paneZoom.setAccessibilityLabel(hint)
    }

    func start() {
        let item = makeTab()
        consoleLayout.append(item)
        applySelection(focus: true)
    }

    private func select(_ item: TerminalTab) {
        if editing != nil { window?.makeFirstResponder(nil) }
        consoleLayout.select(item)
        applySelection(focus: true)
    }

    private func applySelection(focus: Bool) {
        for item in tabs {
            item.canvas.isHidden = item !== selectedTab
        }
        empty.isHidden = current != nil
        updatePaneControls()
        refreshTabs()
        needsLayout = true
        layoutSubtreeIfNeeded()
        if focus, !isHidden, let active = current { window?.makeFirstResponder(active) }
        update()
    }

    private func refreshTabs() {
        // Rebuilding the strip would discard the field editor during a process change.
        guard editing == nil else { return }
        if tabs.isEmpty {
            titleTimer?.invalidate()
            titleTimer = nil
        }
        let states = tabs.map { item in
            TabState(
                id: ObjectIdentifier(item), title: item.name,
                active: item === selectedTab,
                toolTip: "\(item.name) · \(item.canvas.terminals.count) 个分屏 · 双击或右键重命名"
            )
        }
        let resized = strip.sync(states) { index in
            let item = tabs[index]
            let tab = Tab(item.name, icon: ("terminal", .fg), terminal: true)
            let menu = NSMenu.toolContext()
            let rename = menu.addItem(withTitle: "重命名终端…", action: #selector(renameFromMenu(_:)), keyEquivalent: "")
            rename.target = self
            rename.representedObject = item
            tab.menu = menu
            tab.choose.menu = menu
            tab.choose.run = { [weak self, weak item] in if let item { self?.select(item) } }
            tab.choose.doubleClick = { [weak self, weak item] in
                if let item { self?.beginRename(item) }
            }
            tab.close.run = { [weak self, weak item] in if let item { self?.close(item) } }
            return tab
        }
        if resized {
            needsLayout = true
            if expanded { superview?.needsLayout = true }
        }
    }

    @objc private func renameFromMenu(_ sender: NSMenuItem) {
        if let item = sender.representedObject as? TerminalTab { beginRename(item) }
    }

    func beginRename(_ item: TerminalTab) {
        guard let window, tabs.contains(item) else { return }
        if let editing {
            if editing.item === item { editing.field.selectText(nil); return }
            window.makeFirstResponder(nil)
        }
        guard let index = tabs.firstIndex(of: item), let tab = strip.tab(at: index),
              let field = tab.terminalName else { return }
        tab.scrollToVisible(tab.bounds)
        editing = (item, field, field.stringValue)
        field.delegate = self
        field.isEditable = true
        field.selectText(nil)
    }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy command: Selector) -> Bool {
        guard let editing, control === editing.field else { return false }
        switch command {
        case #selector(NSResponder.cancelOperation(_:)): textView.string = editing.original
        case #selector(NSResponder.insertNewline(_:)): break
        default: return false
        }
        window?.makeFirstResponder(current)
        return true
    }

    func controlTextDidEndEditing(_ notification: Notification) {
        guard let editing, notification.object as? NSTextField === editing.field else { return }
        self.editing = nil
        let field = editing.field
        field.delegate = nil
        let value = field.stringValue
        field.isEditable = false
        field.isSelectable = false
        field.stringValue = editing.original
        if value != editing.original {
            rename(editing.item, to: value)
        } else {
            refreshTabs()
        }
    }

    func rename(_ item: TerminalTab, to value: String) {
        guard tabs.contains(item) else { return }
        item.rename(to: value)
        refreshTabs()
    }

    private func remove(_ item: TerminalTab, focus: Bool) {
        guard consoleLayout.remove(item) else { return }
        item.canvas.removeFromSuperview()
        applySelection(focus: focus)
    }

    func closeCurrentPane() {
        guard let item = selectedTab, let pane = current else { return }
        guard item.canvas.terminals.count > 1 else { close(item); return }
        if pane.hasChildProcesses || pane.hasForegroundJob,
           !Alerts.confirm("关闭当前分屏？", detail: "该分屏中正在运行的任务会停止。", action: "停止并关闭") {
            return
        }
        item.canvas.remove(id: pane.paneID)
    }

    private func close(_ item: TerminalTab) {
        if item.hasRunningTasks,
           !Alerts.confirm("关闭 \(item.name)？", detail: "此标签内所有分屏的任务都会停止。", action: "停止并关闭") {
            return
        }
        let focused = window?.firstResponder === item.canvas.active
        item.canvas.shutdown()
        remove(item, focus: focused)
    }

    func stopAll() {
        // Signal the whole window together so the grace period is paid only once.
        reaper.stop(tabs.flatMap { $0.canvas.terminals.values }, quitting: true)
        for tab in tabs { tab.canvas.removeFromSuperview() }
        consoleLayout.reset()
        closePreview()
        sequence = 0
        applySelection(focus: false)
    }
}
