import AppCore
import AppKit
import RainKit
import SwiftTerm

@MainActor
final class TerminalTab: NSObject {
    let canvas: Canvas
    private var naming: TerminalName
    var number: Int { naming.number }
    var program: String {
        get { naming.program }
        set { naming.program = newValue }
    }
    var name: String { naming.display }
    var hasRunningTasks: Bool {
        canvas.terminals.values.contains { $0.hasChildProcesses || $0.hasForegroundJob }
    }

    init(canvas: Canvas, number: Int, program: String) {
        self.canvas = canvas
        naming = TerminalName(program: program, number: number)
    }

    func rename(to value: String) { naming.rename(to: value) }
}

final class Console: Pane, NSTextFieldDelegate {
    let strip = Strip()
    private let header = Pane(.bar)
    let heightHandle = ResizeDivider(orientation: .vertical)
    let empty = Action("plus", "新建终端")
    let create = Action("plus", "新建终端  ⌘T", 14)
    let split = Action("rectangle.split.2x1", "左右分屏  ⌘D", 14)
    let below = Action("rectangle.split.1x2", "上下分屏  ⇧⌘D", 14)
    var requestHeight: (CGFloat) -> Void = { _ in }
    var toggleMaximized: () -> Void = {}
    private let line = Pane(.border)
    private var actions: [Action] { [create, split, below] }

    private var consoleLayout = ConsoleLayout<TerminalTab>()
    private let reaper = ProcessReaper()
    var update: () -> Void = {}
    var updateDetail: () -> Void = {}
    var becameEmpty: () -> Void = {}
    var folder: URL?

    var tabs: [TerminalTab] { consoleLayout.items }
    var selectedTab: TerminalTab? { consoleLayout.current }
    var current: TerminalPane? { selectedTab?.canvas.active }
    var sessionCount: Int { tabs.reduce(0) { $0 + $1.canvas.terminals.count } }
    var hasRunningTasks: Bool { tabs.contains { $0.hasRunningTasks } }
    var hasFocus: Bool {
        guard !isHidden, let view = window?.firstResponder as? NSView else { return false }
        return view.isDescendant(of: self)
    }

    private var sequence = 0
    private var programRefresh = ProgramRefreshSchedule()
    private var programTimer: Timer?
    private var refreshingPrograms = false
    private var editing: (item: TerminalTab, field: NSTextField, original: String)?

    init() {
        super.init(.console)
        add(header, line, empty)
        header.add(heightHandle, strip)
        actions.forEach { header.addSubview($0) }
        split.run = { [weak self] in self?.splitPane(.columns) }
        below.run = { [weak self] in self?.splitPane(.rows) }
        empty.title = "  新建终端"
        empty.font = .systemFont(ofSize: FontSize.ui)
        empty.imagePosition = .imageLeading
        create.run = { [weak self] in self?.start() }
        empty.run = create.run
    }

    required init?(coder: NSCoder) { fatalError() }

    // AppKit views are released on the main thread; assumeIsolated traps if that ever changes.
    deinit { MainActor.assumeIsolated { programTimer?.invalidate() } }

    /// Asks for a foreground-program check after terminal activity; bursts coalesce.
    private func requestProgramRefresh() {
        let now = ProcessInfo.processInfo.systemUptime
        guard let due = programRefresh.request(at: now) else { return }
        let timer = Timer(timeInterval: max(0, due - now), repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { self?.programTimerFired() }
        }
        timer.tolerance = 0.05
        RunLoop.main.add(timer, forMode: .common)
        programTimer = timer
    }

    private func programTimerFired() {
        programTimer = nil
        guard programRefresh.fire(at: ProcessInfo.processInfo.systemUptime) else { return }
        refreshPrograms()
    }

    private func refreshPrograms() {
        guard !isHidden, window?.occlusionState.contains(.visible) == true else { return }
        guard !refreshingPrograms else {
            requestProgramRefresh()
            return
        }
        refreshingPrograms = true
        Task { @MainActor [weak self] in
            guard let self else { return }
            defer { refreshingPrograms = false }
            var changed = false
            for item in tabs {
                guard let pane = item.canvas.active, let program = await pane.foregroundProgram(),
                      item.canvas.active === pane, program != item.program else { continue }
                item.program = program
                changed = true
            }
            if changed {
                refreshTabs()
                updateDetail()
            }
        }
    }

    private var expanded: Bool { header.isHidden }
    private var bodyInset: CGFloat { TerminalBarLayout.bodyInset(expanded: expanded) }

    func setExpanded(_ value: Bool, titleBar: Pane) {
        guard expanded != value else { return }
        header.isHidden = value
        // Only the controls change parents. Keep the live canvases in place.
        let destination = expanded ? titleBar : header
        destination.addSubview(strip)
        actions.forEach { destination.addSubview($0) }
        line.isHidden = expanded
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
        layoutBody()
    }

    private static let liveResizeInterval: TimeInterval = 0.06
    private var bodyThrottle = ResizeThrottle(interval: liveResizeInterval)
    private var trailingBodyLayout = false

    /// While the height divider is dragged, the terminals (and so their PTYs) resize at most every
    /// `liveResizeInterval`; the final size applies on release. Overflow is clipped meanwhile.
    var throttlesBodyResize = false {
        didSet {
            guard throttlesBodyResize != oldValue else { return }
            clipsToBounds = throttlesBodyResize
            bodyThrottle.reset()
            if !throttlesBodyResize { layoutBody() }
        }
    }

    private func layoutBody() {
        let top = bodyInset
        let height = max(0, bounds.height - top)
        let width = bounds.width
        if let canvas = selectedTab?.canvas {
            let heightOnly = canvas.frame.width == width.rounded() && canvas.frame.height != height.rounded()
            if throttlesBodyResize, heightOnly,
               !bodyThrottle.shouldApply(at: ProcessInfo.processInfo.systemUptime) {
                scheduleTrailingBodyLayout()
            } else {
                canvas.place(0, top, width, height)
            }
        }
        empty.place((width - 140) / 2, top + (height - 32) / 2, 140, 32)
    }

    private func scheduleTrailingBodyLayout() {
        guard !trailingBodyLayout else { return }
        trailingBodyLayout = true
        Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: UInt64(Self.liveResizeInterval * 1_000_000_000))
            guard let self else { return }
            trailingBodyLayout = false
            layoutBody()
        }
    }

    func splitPane(_ axis: Axis) {
        if selectedTab == nil { start() }
        selectedTab?.canvas.split(axis) { required in
            requestHeight(required.height + bodyInset)
            layoutBody()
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
        else { toggleMaximized() }
    }

    func focusPane(_ direction: Direction) { selectedTab?.canvas.focus(direction) }

    func pane(at point: NSPoint) -> TerminalPane? {
        selectedTab?.canvas.pane(atWindowPoint: point)
    }

    /// The login shell and its environment, resolved once per window instead of for every tab.
    private lazy var shellEnvironment: (environment: [String: String], shell: String) = {
        var env = ProcessInfo.processInfo.environment
        env["PATH"] = ShellPath.merged(env["PATH"])
        let shell = LoginShell.resolve(environment: env)
        env["SHELL"] = shell
        return (env, shell)
    }()

    private func makeTab() -> TerminalTab {
        let cwd = (folder ?? FileManager.default.homeDirectoryForCurrentUser).path
        sequence += 1
        let frame = NSRect(x: 0, y: bodyInset, width: max(420, bounds.width),
                           height: max(120, bounds.height - bodyInset))
        let (env, loginShell) = shellEnvironment
        let canvas = Canvas(frame: frame, reaper: reaper, makePane: { id in
            Shell(id: id, fontSize: FontSize.terminal)
        }) { shell, directory in
            shell.registerForDraggedTypes(Shell.draggedTypes)
            let menu = NSMenu.toolContext()
            menu.addClipboardCommands(includeCut: false, target: shell)
            shell.menu = menu
            shell.startLoginShell(loginShell, directory: directory, environment: env)
        }
        let tab = TerminalTab(canvas: canvas, number: sequence, program: LoginShell.displayName(for: loginShell))
        addSubview(canvas)
        canvas.openInitialPane(directory: cwd)
        canvas.didCloseLast = { [weak self, weak tab] hadFocus in
            if let tab { self?.remove(tab, focus: hadFocus) }
        }
        canvas.didChangeLayout = { [weak self] in
            self?.needsLayout = true
            self?.refreshTabs()
            self?.update()
        }
        canvas.onActivity = { [weak self] in self?.requestProgramRefresh() }
        requestProgramRefresh()
        return tab
    }

    func start() {
        let previous = selectedTab
        let item = makeTab()
        consoleLayout.append(item)
        previous?.canvas.isHidden = true
        refreshCollection(focus: true)
    }

    private func select(_ item: TerminalTab) {
        if editing != nil { window?.makeFirstResponder(nil) }
        guard let previous = selectedTab else { return }
        if consoleLayout.select(item) {
            previous.canvas.isHidden = true
            showSelectedCanvas()
            if !strip.selectTab(from: ObjectIdentifier(previous), to: ObjectIdentifier(item)) {
                refreshTabs()
            }
            updateDetail()
            requestProgramRefresh()
        }
        if selectedTab === item { focusCurrentPane() }
    }

    private func showSelectedCanvas() {
        guard let canvas = selectedTab?.canvas, canvas.isHidden else { return }
        // SwiftTerm draws synchronously on unhide. Resize the hidden tab first so
        // returning to it after maximizing never draws the old terminal grid.
        if !isHidden {
            layoutBody()
            if canvas.needsLayout { canvas.layoutSubtreeIfNeeded() }
        }
        canvas.isHidden = false
    }

    private func focusCurrentPane() {
        guard !isHidden, let active = current, let window, window.firstResponder !== active else { return }
        window.makeFirstResponder(active)
    }

    private func refreshCollection(focus: Bool) {
        showSelectedCanvas()
        empty.isHidden = current != nil
        refreshTabs()
        needsLayout = true
        if focus { focusCurrentPane() }
        update()
    }

    private func refreshTabs() {
        // Rebuilding the strip would discard the field editor during a process change.
        guard editing == nil else { return }
        if tabs.isEmpty {
            programTimer?.invalidate()
            programTimer = nil
            programRefresh.cancel()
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
        refreshCollection(focus: focus)
        if tabs.isEmpty { becameEmpty() }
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
        sequence = 0
        refreshCollection(focus: false)
    }
}
