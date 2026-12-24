import AppCore
import AppKit
import SwiftTerm

final class Console: Pane, NSTextFieldDelegate {
    private struct TabKey: Equatable {
        let id: ObjectIdentifier
        let name: String
        let active: Bool
        let selected: Bool
    }

    let strip = Strip()
    let rightStrip = Strip()
    let header = Pane(.bar)
    let leftHandle = ResizeDivider(orientation: .vertical)
    let rightHandle = ResizeDivider(orientation: .vertical)
    let empty = Action("plus", "新建终端")
    let create = Action("plus", "新建终端  ⌘T", 14)
    let split = Action("rectangle.split.2x1", "左右分屏  ⌘D", 14)
    let divider = ResizeDivider(orientation: .horizontal)
    private let dividerLine = Pane(.border)
    private let focusLine = Pane(.accent)
    let zoom = Action("chevron.up", "最大化 / 还原终端  ⇧⌘J")
    let hide = Action("xmark", "隐藏终端  ⌘J", 11)
    let line = Pane(.border)

    private var consoleLayout = ConsoleLayout<Shell>()
    private let reaper = ProcessReaper()
    private var splitRatio: CGFloat = 0.5
    var update: () -> Void = {}
    var folder: URL?

    var shells: [Shell] { consoleLayout.items }
    var current: Shell? { consoleLayout.current }
    var hasRunningTasks: Bool { shells.contains { $0.hasChildProcesses } }

    private var sequence = 0
    private var titleTimer: Timer?
    private var lastLeftKeys = [TabKey]()
    private var lastRightKeys = [TabKey]()
    private var editing: (shell: Shell, field: NSTextField, original: String)?

    init() {
        super.init(.console)
        add(header, strip, rightStrip, leftHandle, rightHandle, create, split, zoom, hide, line, empty, dividerLine, divider, focusLine)
        rightStrip.isHidden = true
        divider.isHidden = true
        dividerLine.isHidden = true
        focusLine.isHidden = true
        divider.dragX = { [weak self] x in
            guard let self, bounds.width > 0 else { return }
            splitRatio = splitPosition(x) / bounds.width
            needsLayout = true
        }
        split.run = { [weak self] in self?.toggleSplit() }
        empty.title = "  新建终端"
        empty.font = .systemFont(ofSize: FontSize.ui)
        empty.imagePosition = .imageLeading
        create.run = { [weak self] in self?.start() }
        empty.run = create.run
    }

    required init?(coder: NSCoder) { fatalError() }

    deinit { titleTimer?.invalidate() }

    private func monitorPrograms() {
        guard titleTimer == nil else { return }
        let timer = Timer(timeInterval: 0.8, repeats: true) { [weak self] _ in
            guard let self, !self.isHidden else { return }
            var changed = false
            for shell in self.shells {
                if let program = shell.foregroundProgram(), program != shell.program {
                    shell.program = program
                    changed = true
                }
            }
            if changed {
                self.refreshTabs()
                self.update()
            }
        }
        timer.tolerance = 0.15
        RunLoop.main.add(timer, forMode: .default)
        titleTimer = timer
    }

    private func splitPosition(_ x: CGFloat) -> CGFloat {
        let leftMin = min(220, bounds.width / 2)
        let rightMin = min(250, bounds.width / 2)
        return min(max(leftMin, x), bounds.width - rightMin).rounded()
    }

    override func layout() {
        super.layout()
        let w = bounds.width
        let bar = Tab.terminalHeight
        let buttonY = (bar - 24) / 2
        header.place(0, 0, w, bar)
        create.place(w - 122, buttonY, 24, 24)
        split.place(w - 92, buttonY, 24, 24)
        zoom.place(w - 62, buttonY, 24, 24)
        hide.place(w - 32, buttonY, 24, 24)
        line.place(0, bar, w, 1)
        empty.place((w - 140) / 2, bounds.height / 2, 140, 32)
        guard !isHidden else { return }
        let y = bar + 11
        let height = bounds.height - bar - 17
        func placeStrip(_ tabs: Strip, _ handle: ResizeDivider, x: CGFloat, width: CGFloat) {
            tabs.place(x, 0, width, bar)
            let used = min(width, tabs.tabsWidth)
            handle.place(x + used, 0, width - used, bar)
        }
        rightHandle.isHidden = !consoleLayout.isSplit
        guard let state = consoleLayout.split else {
            placeStrip(strip, leftHandle, x: 0, width: w - 130)
            current?.place(14, y, w - 20, height)
            return
        }
        let x = splitPosition(w * splitRatio)
        placeStrip(strip, leftHandle, x: 0, width: x)
        placeStrip(rightStrip, rightHandle, x: x + 1, width: max(0, w - x - 131))
        state.left.place(14, y, x - 20, height)
        state.right.place(x + 14, y, w - x - 20, height)
        let top = bar + 1
        dividerLine.place(x, 0, 1, bounds.height)
        divider.place(x - 3, top, 7, bounds.height - top)
        let leftActive = current === state.left
        focusLine.place(leftActive ? 0 : x + 1, bar, leftActive ? x : w - x - 1, 1)
    }

    func toggleSplit() {
        consoleLayout.toggleSplit { makeAndLaunchShell() }
        applySelection(focus: true)
    }

    // Clicking either visible shell changes focus without moving the panes.
    private func focused(_ shell: Shell) {
        guard consoleLayout.focusVisible(shell) else { return }
        refreshTabs()
        needsLayout = true
        update()
    }

    private static func mergedPath(_ existing: String?) -> String {
        var entries = (existing ?? "/usr/bin:/bin:/usr/sbin:/sbin").split(separator: ":").map(String.init)
        for extra in ["/opt/homebrew/bin", "/usr/local/bin"] where !entries.contains(extra) {
            entries.append(extra)
        }
        return entries.joined(separator: ":")
    }

    private func makeAndLaunchShell() -> Shell {
        let cwd = (folder ?? FileManager.default.homeDirectoryForCurrentUser).path
        sequence += 1
        let shell = Shell(
            frame: NSRect(
                x: 14, y: Tab.terminalHeight + 11,
                width: max(500, bounds.width - 20),
                height: max(100, bounds.height - Tab.terminalHeight - 17)
            ),
            font: .monospacedSystemFont(ofSize: FontSize.terminal, weight: .regular),
            options: TerminalOptions(scrollback: 5000)
        )
        shell.number = sequence
        shell.registerForDraggedTypes(NSFilePromiseReceiver.readableDraggedTypes.map { NSPasteboard.PasteboardType($0) })
        let menu = NSMenu.toolContext()
        menu.addClipboardCommands(includeCut: false, target: shell)
        shell.menu = menu
        shell.nativeBackgroundColor = .console
        shell.nativeForegroundColor = .fg
        shell.caretColor = .fg
        shell.selectedTextBackgroundColor = .terminalSelection
        shell.onFocus = { [weak self, weak shell] in
            if let shell { self?.focused(shell) }
        }
        shell.onExit = { [weak self, weak shell] in
            if let shell { self?.remove(shell) }
        }
        monitorPrograms()
        add(shell)

        var env = ProcessInfo.processInfo.environment
        env["PATH"] = Self.mergedPath(env["PATH"])
        shell.startLoginShell("/bin/zsh", directory: cwd, program: "Rain", environment: env)
        return shell
    }

    func start() {
        let shell = makeAndLaunchShell()
        consoleLayout.append(shell)
        applySelection(focus: true)
    }

    func select(_ shell: Shell?, focus: Bool = true) {
        if editing != nil { window?.makeFirstResponder(nil) }
        consoleLayout.select(shell)
        applySelection(focus: focus)
    }

    private func applySelection(focus: Bool) {
        for item in shells {
            item.isHidden = !consoleLayout.isVisible(item)
        }
        let single = !consoleLayout.isSplit
        rightStrip.isHidden = single
        divider.isHidden = single
        dividerLine.isHidden = single
        focusLine.isHidden = single
        split.contentTintColor = single ? .muted : .accent
        let hint = single ? "左右分屏  ⌘D" : "取消分屏  ⌘D"
        split.toolTip = hint
        split.setAccessibilityLabel(hint)
        empty.isHidden = current != nil
        refreshTabs()
        needsLayout = true
        layoutSubtreeIfNeeded()
        if focus, !isHidden, let active = current { window?.makeFirstResponder(active) }
        update()
    }

    private func makeTabs(for items: [Shell], keys: [TabKey]) -> [Tab] {
        zip(items, keys).map { shell, key -> Tab in
            let tab = Tab(
                key.name,
                icon: ("terminal", key.active ? .fg : .muted),
                active: key.active,
                terminal: true,
                selected: key.selected
            )
            let menu = NSMenu.toolContext()
            let rename = menu.addItem(withTitle: "重命名终端…", action: #selector(renameFromMenu(_:)), keyEquivalent: "")
            rename.target = self
            rename.representedObject = shell
            tab.menu = menu
            tab.choose.menu = menu
            tab.choose.toolTip = "\(shell.name) · 双击或右键重命名"
            tab.choose.run = { [weak self, weak shell] in self?.select(shell) }
            tab.choose.doubleClick = { [weak self, weak shell] in
                if let shell { self?.beginRename(shell) }
            }
            tab.close.run = { [weak self, weak shell] in if let shell { self?.close(shell) } }
            return tab
        }
    }

    private func updateStrip(_ target: Strip, items: [Shell], selected: Shell?, cache: inout [TabKey]) {
        let active = current
        let keys = items.map { shell in
            TabKey(id: ObjectIdentifier(shell), name: shell.name, active: shell === active, selected: shell === selected)
        }
        guard keys != cache else { return }
        cache = keys
        let tabs = makeTabs(for: items, keys: keys)
        target.show(tabs, active: items.firstIndex { $0 === selected } ?? 0)
        needsLayout = true
    }

    private func refreshTabs() {
        // Rebuilding the strip would discard the field editor during a process change.
        guard editing == nil else { return }
        if shells.isEmpty {
            titleTimer?.invalidate()
            titleTimer = nil
        }
        if let state = consoleLayout.split {
            updateStrip(strip, items: state.leftItems, selected: state.left, cache: &lastLeftKeys)
            updateStrip(rightStrip, items: state.rightItems, selected: state.right, cache: &lastRightKeys)
        } else {
            updateStrip(strip, items: shells, selected: current, cache: &lastLeftKeys)
            updateStrip(rightStrip, items: [], selected: nil, cache: &lastRightKeys)
        }
    }

    func tab(for shell: Shell) -> Tab? {
        guard let loc = consoleLayout.location(of: shell) else { return nil }
        return (loc.side == .left ? strip : rightStrip).tab(at: loc.index)
    }

    @objc private func renameFromMenu(_ sender: NSMenuItem) {
        if let shell = sender.representedObject as? Shell { beginRename(shell) }
    }

    func beginRename(_ shell: Shell) {
        guard let window, shells.contains(shell) else { return }
        if let editing {
            if editing.shell === shell { editing.field.selectText(nil); return }
            window.makeFirstResponder(nil)
        }
        guard let tab = tab(for: shell), let field = tab.terminalName else { return }
        tab.scrollToVisible(tab.bounds)
        editing = (shell, field, field.stringValue)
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
            rename(editing.shell, to: value)
        } else {
            refreshTabs()
        }
    }

    func rename(_ shell: Shell, to value: String) {
        guard shells.contains(shell) else { return }
        shell.rename(to: value)
        refreshTabs()
    }

    func remove(_ shell: Shell) {
        let focused = window?.firstResponder === shell
        guard consoleLayout.remove(shell) else { return }
        shell.onExit = nil
        shell.removeFromSuperview()
        applySelection(focus: focused)
    }

    func close(_ shell: Shell) {
        if shell.hasChildProcesses,
           !Alerts.confirm("关闭 \(shell.name)？", detail: "终端中正在运行的任务会停止。", action: "停止并关闭") {
            return
        }
        reaper.stop([shell], quitting: false)
        remove(shell)
    }

    func stopAll(quitting: Bool = false) {
        let all = shells
        reaper.stop(all, quitting: quitting)
        all.forEach { $0.removeFromSuperview() }
        consoleLayout.reset()
        splitRatio = 0.5
        sequence = 0
        applySelection(focus: false)
    }
}
