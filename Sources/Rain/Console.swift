import AppKit
import SwiftTerm

// Signal only processes descended from a shell launched by this app.
// Remember the birth time to avoid signaling a recycled PID on escalation.
struct Child {
    let pid: pid_t
    let birth: UInt64
    let zombie: Bool

    init?(_ pid: pid_t) {
        guard pid > 1 else { return nil }
        var info = proc_bsdinfo()
        let size = Int32(MemoryLayout.size(ofValue: info))
        guard proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, size) == size else { return nil }
        self.pid = pid
        birth = info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec
        zombie = info.pbi_status == 5 // SZOMB
    }

    var alive: Bool { Child(pid)?.birth == birth }

    var descendants: [Child] {
        guard alive else { return [] }
        var ids = [pid_t](repeating: 0, count: 1024)
        // proc_listchildpids returns the number of PIDs written (not bytes).
        let count = ids.withUnsafeMutableBytes { proc_listchildpids(pid, $0.baseAddress, Int32($0.count)) }
        guard count > 0 else { return [] }
        return ids.prefix(min(ids.count, Int(count))).compactMap(Child.init).flatMap { $0.descendants + [$0] }
    }

    func signal(_ sig: Int32) {
        if alive { kill(pid, sig) }
    }
}

final class Shell: LocalProcessTerminalView {
    var number = 0
    var program = "zsh"
    var ended: (() -> Void)?
    fileprivate var customName: String?
    var name: String { customName ?? "\(program) \(number)" }

    private static func processName(_ pid: pid_t) -> String? {
        var bytes = [CChar](repeating: 0, count: 256)
        let count = bytes.withUnsafeMutableBytes { proc_name(pid, $0.baseAddress, UInt32($0.count)) }
        guard count > 0 else { return nil }
        return String(cString: bytes)
    }

    // Read only the foreground process name, never command arguments or input.
    func foregroundProgram() -> String? {
        guard case .success(let fd?) = process.duplicatePrimaryDescriptor() else { return nil }
        defer { Darwin.close(fd) }
        let group = tcgetpgrp(fd)
        guard group > 1 else { return nil }
        if let leader = Child(group), !leader.zombie, let name = Self.processName(group) { return name }
        // In pipelines where the group leader already exited (or became a zombie), pick a live member of the same group.
        guard let root = Child(process.shellPid),
              let active = root.descendants.first(where: { !$0.zombie && getpgid($0.pid) == group }) else { return nil }
        return Self.processName(active.pid)
    }

    override func processTerminated(_ source: LocalProcess, exitCode: Int32?) {
        super.processTerminated(source, exitCode: exitCode)
        ended?()
    }

    override func processFailedToStart(_ source: LocalProcess, error: LocalProcessError) {
        super.processFailedToStart(source, error: error)
        feed(text: "终端启动失败 \(error)")
    }
}

final class Console: Pane, NSTextFieldDelegate {
    private struct TabKey: Equatable {
        let id: ObjectIdentifier
        let name: String
        let active: Bool
        let selected: Bool
    }

    private struct Split {
        var leftShells: [Shell]
        var rightShells: [Shell]
        var left: Shell
        var right: Shell
    }

    let strip = Strip()
    let rightStrip = Strip()
    let header = Pane(.bar)
    let empty = Action("plus", "新建终端")
    let create = Action("plus", "新建终端  ⌘T", 14)
    let split = Action("rectangle.split.2x1", "左右分屏  ⌘D", 14)
    let divider = Divider()
    private let dividerLine = Pane(.border)
    private let focusLine = Pane(.accent)
    let zoom = Action("chevron.up", "最大化 / 还原终端  ⇧⌘J")
    let hide = Action("xmark", "隐藏终端  ⌘J", 11)
    let line = Pane(.border)

    private(set) var shells = [Shell]()
    private(set) var current: Shell?
    private var splitState: Split?
    private var splitRatio: CGFloat = 0.5
    var update: () -> Void = {}
    var folder: URL?

    private var sequence = 0
    private var titleTimer: Timer?
    private var stopping = [Child]()
    private var lastLeftKeys = [TabKey]()
    private var lastRightKeys = [TabKey]()
    private var editing: (shell: Shell, field: NSTextField, original: String)?

    init() {
        super.init(.console)
        add(header, strip, rightStrip, create, split, zoom, hide, line, empty, dividerLine, divider, focusLine)
        rightStrip.isHidden = true
        divider.isHidden = true
        dividerLine.isHidden = true
        focusLine.isHidden = true
        divider.drag = { [weak self] x in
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

    var hasRunningTasks: Bool {
        shells.contains { Child($0.process.shellPid)?.descendants.isEmpty == false }
    }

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
        header.place(0, 0, w, Tab.height)
        create.place(w - 122, 7, 24, 24)
        split.place(w - 92, 7, 24, 24)
        zoom.place(w - 62, 7, 24, 24)
        hide.place(w - 32, 7, 24, 24)
        line.place(0, Tab.height, w, 1)
        empty.place((w - 140) / 2, bounds.height / 2, 140, 32)
        guard !isHidden else { return }
        let y = Tab.height + 11
        let height = bounds.height - Tab.height - 17
        guard let state = splitState else {
            strip.place(0, 0, w - 130, Tab.height)
            current?.place(14, y, w - 20, height)
            return
        }
        let x = splitPosition(w * splitRatio)
        strip.place(0, 0, x, Tab.height)
        rightStrip.place(x + 1, 0, max(0, w - x - 131), Tab.height)
        state.left.place(14, y, x - 20, height)
        state.right.place(x + 14, y, w - x - 20, height)
        let top = Tab.height + 1
        dividerLine.place(x, 0, 1, bounds.height)
        divider.place(x - 3, top, 7, bounds.height - top)
        let leftActive = current === state.left
        focusLine.place(leftActive ? 0 : x + 1, Tab.height, leftActive ? x : w - x - 1, 1)
    }

    func toggleSplit() {
        if splitState != nil {
            splitState = nil
        } else {
            if shells.isEmpty { start() }
            if shells.count == 1 { start() }
            guard let current, let index = shells.firstIndex(of: current) else { return }
            let splitAt = min(index + 1, shells.count - 1)
            let leftShells = Array(shells[..<splitAt])
            let rightShells = Array(shells[splitAt...])
            let left = leftShells.contains(current) ? current : leftShells.last!
            let right = rightShells.contains(current) ? current : rightShells.first!
            splitState = Split(leftShells: leftShells, rightShells: rightShells, left: left, right: right)
        }
        select(current)
    }

    // Clicking either visible shell changes focus without moving the panes.
    func focused(_ shell: Shell) {
        guard let state = splitState, current !== shell, shell === state.left || shell === state.right else { return }
        current = shell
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

    func start() {
        let cwd = (folder ?? FileManager.default.homeDirectoryForCurrentUser).path
        sequence += 1
        let shell = Shell(
            frame: NSRect(
                x: 14, y: Tab.height + 11,
                width: max(500, bounds.width - 20),
                height: max(100, bounds.height - Tab.height - 17)
            ),
            font: .monospacedSystemFont(ofSize: FontSize.terminal, weight: .regular),
            options: TerminalOptions(scrollback: 5000)
        )
        shell.number = sequence
        shell.nativeBackgroundColor = .console
        shell.nativeForegroundColor = .fg
        shell.caretColor = .fg
        shell.selectedTextBackgroundColor = NSColor(0x3e4a5b)
        shell.ended = { [weak self, weak shell] in
            guard let shell else { return }
            self?.remove(shell)
        }
        if var state = splitState {
            if current === state.left {
                state.leftShells.append(shell)
                state.left = shell
            } else {
                state.rightShells.append(shell)
                state.right = shell
            }
            splitState = state
            shells = state.leftShells + state.rightShells
        } else {
            shells.append(shell)
        }
        monitorPrograms()
        add(shell)
        select(shell)

        var env = ProcessInfo.processInfo.environment
        env["TERM"] = "xterm-256color"
        env["COLORTERM"] = "truecolor"
        env["TERM_PROGRAM"] = "Rain"
        env["LANG"] = env["LANG"] ?? "en_US.UTF-8"
        env["PWD"] = cwd
        env["PATH"] = Self.mergedPath(env["PATH"])
        shell.startProcess(
            executable: "/bin/zsh",
            args: ["-l"],
            environment: env.map { "\($0)=\($1)" },
            currentDirectory: cwd
        )
    }

    func select(_ shell: Shell?, focus: Bool = true) {
        if editing != nil { window?.makeFirstResponder(nil) }
        if let shell, var state = splitState {
            if state.leftShells.contains(shell) {
                state.left = shell
            } else if state.rightShells.contains(shell) {
                state.right = shell
            }
            splitState = state
        }
        current = shell
        for item in shells {
            item.isHidden = item !== shell && item !== splitState?.left && item !== splitState?.right
        }
        let single = splitState == nil
        rightStrip.isHidden = single
        divider.isHidden = single
        dividerLine.isHidden = single
        focusLine.isHidden = single
        split.contentTintColor = single ? .muted : .accent
        let hint = single ? "左右分屏  ⌘D" : "取消分屏  ⌘D"
        split.toolTip = hint
        split.setAccessibilityLabel(hint)
        empty.isHidden = shell != nil
        refreshTabs()
        needsLayout = true
        layoutSubtreeIfNeeded()
        if focus, !isHidden, let shell { window?.makeFirstResponder(shell) }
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
            let menu = NSMenu()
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
    }

    private func refreshTabs() {
        // Rebuilding the strip would discard the field editor during a process change.
        guard editing == nil else { return }
        if shells.isEmpty {
            titleTimer?.invalidate()
            titleTimer = nil
        }
        if let state = splitState {
            updateStrip(strip, items: state.leftShells, selected: state.left, cache: &lastLeftKeys)
            updateStrip(rightStrip, items: state.rightShells, selected: state.right, cache: &lastRightKeys)
        } else {
            updateStrip(strip, items: shells, selected: current, cache: &lastLeftKeys)
            updateStrip(rightStrip, items: [], selected: nil, cache: &lastRightKeys)
        }
    }

    func tab(for shell: Shell) -> Tab? {
        if let state = splitState {
            if let index = state.leftShells.firstIndex(of: shell) { return strip.tab(at: index) }
            if let index = state.rightShells.firstIndex(of: shell) { return rightStrip.tab(at: index) }
            return nil
        }
        guard let index = shells.firstIndex(of: shell) else { return nil }
        return strip.tab(at: index)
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
        let name = value.trimmingCharacters(in: .whitespacesAndNewlines)
        shell.customName = name.isEmpty ? nil : name
        refreshTabs()
    }

    func remove(_ shell: Shell) {
        guard let index = shells.firstIndex(of: shell) else { return }
        let focused = window?.firstResponder === shell
        shell.ended = nil
        shell.removeFromSuperview()
        shells.remove(at: index)
        var next = current
        if var state = splitState {
            if let i = state.leftShells.firstIndex(of: shell) {
                state.leftShells.remove(at: i)
                if state.leftShells.isEmpty {
                    splitState = nil
                    next = state.right
                } else {
                    if state.left === shell {
                        state.left = state.leftShells[min(i, state.leftShells.count - 1)]
                    }
                    splitState = state
                    if current === shell { next = state.left }
                }
            } else if let i = state.rightShells.firstIndex(of: shell) {
                state.rightShells.remove(at: i)
                if state.rightShells.isEmpty {
                    splitState = nil
                    next = state.left
                } else {
                    if state.right === shell {
                        state.right = state.rightShells[min(i, state.rightShells.count - 1)]
                    }
                    splitState = state
                    if current === shell { next = state.right }
                }
            }
        } else if current === shell {
            next = shells.isEmpty ? nil : shells[min(index, shells.count - 1)]
        }
        select(next, focus: focused)
    }

    func close(_ shell: Shell) {
        if let root = Child(shell.process.shellPid), !root.descendants.isEmpty,
           prompt("关闭 \(shell.name)？", "终端中正在运行的任务会停止。", ["停止并关闭", "取消"]) != 0 {
            return
        }
        stop([shell], quitting: false)
        remove(shell)
    }

    func stopAll(quitting: Bool = false) {
        stop(shells, quitting: quitting)
        shells.forEach { $0.removeFromSuperview() }
        shells = []
        splitState = nil
        splitRatio = 0.5
        sequence = 0
        select(nil)
    }

    private func stop(_ items: [Shell], quitting: Bool) {
        var batch = [Child]()
        for shell in items {
            shell.ended = nil
            if let root = Child(shell.process.shellPid) {
                let children = root.descendants
                children.forEach { $0.signal(SIGTERM) }
                batch += children + [root]
                root.signal(SIGHUP)
            }
            shell.terminate()
        }
        stopping += batch
        let pending = quitting ? stopping : batch
        let escalate = { [weak self] in
            pending.forEach { $0.signal(SIGKILL) }
            self?.stopping.removeAll { !$0.alive }
        }
        if quitting {
            for _ in 0..<35 where pending.contains(where: { $0.alive }) { usleep(10_000) }
            escalate()
        } else if !pending.isEmpty {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.7, execute: escalate)
        }
    }
}
